use crate::{app::AppState, auth::Principal, error::ApiError};
use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use sqlx::{PgPool, Postgres, Row, Transaction};
use std::time::Duration;
use uuid::Uuid;

/// Reconcile delivery separately from sender I/O and transactions holding outbox row locks.
pub async fn reconcile(pool: &PgPool) -> Result<(), ApiError> {
    sqlx::query("UPDATE alert_jobs j SET status=CASE WHEN EXISTS(SELECT 1 FROM alert_outbox o WHERE o.alert_job_id=j.id AND o.status='failed') THEN 'failed' ELSE 'completed' END,error_code=CASE WHEN EXISTS(SELECT 1 FROM alert_outbox o WHERE o.alert_job_id=j.id AND o.status='failed') THEN 'DELIVERY_FAILED' ELSE NULL END,finished_at=clock_timestamp(),lease_owner=NULL,lease_until=NULL WHERE j.status='running' AND EXISTS(SELECT 1 FROM alert_outbox o WHERE o.alert_job_id=j.id) AND (EXISTS(SELECT 1 FROM alert_outbox o WHERE o.alert_job_id=j.id AND o.status='failed') OR NOT EXISTS(SELECT 1 FROM alert_outbox o WHERE o.alert_job_id=j.id AND o.status NOT IN ('sent','cancelled')))").execute(pool).await.map_err(|_|ApiError::storage())?;
    Ok(())
}

pub async fn run(state: AppState) {
    loop {
        if state.cancel.is_cancelled() {
            break;
        }
        if reconcile(&state.pool).await.is_err() || process_one(&state.pool).await.is_err() {
            tracing::warn!(
                code = "ALERT_JOB_STORAGE_UNAVAILABLE",
                "alert job processing deferred"
            );
        }
        tokio::select! { _=state.cancel.cancelled()=>break, _=tokio::time::sleep(Duration::from_secs(1))=>{} }
    }
}

/// Dispatch contains only bounded database operations; outbox publication and claim commit together.
pub async fn process_one(pool: &PgPool) -> Result<bool, ApiError> {
    let mut tx = pool.begin().await.map_err(|_| ApiError::storage())?;
    crate::monitoring::queue_guard(&mut tx).await?;
    sqlx::query("UPDATE alert_jobs j SET status='pending',lease_owner=NULL,lease_until=NULL WHERE status='running' AND lease_until<clock_timestamp() AND NOT EXISTS(SELECT 1 FROM alert_outbox o WHERE o.alert_job_id=j.id)").execute(&mut *tx).await.map_err(|_|ApiError::storage())?;
    let enabled:bool=sqlx::query_scalar("SELECT COALESCE((SELECT value::jsonb='true'::jsonb FROM app_config WHERE key='telegram_alerts_enabled'),false)").fetch_one(&mut *tx).await.map_err(|_|ApiError::storage())?;
    if !enabled {
        tx.commit().await.map_err(|_| ApiError::storage())?;
        return Ok(false);
    }
    let row=sqlx::query("SELECT id,kind,payload FROM alert_jobs WHERE status='pending' ORDER BY submitted_at,id FOR UPDATE SKIP LOCKED LIMIT 1").fetch_optional(&mut *tx).await.map_err(|_|ApiError::storage())?;
    let Some(row) = row else {
        tx.commit().await.map_err(|_| ApiError::storage())?;
        return Ok(false);
    };
    let id: Uuid = row.get("id");
    let kind: String = row.get("kind");
    let payload: Value = row.get("payload");
    sqlx::query("UPDATE alert_jobs SET status='running',lease_owner=$2,lease_token=lease_token+1,lease_until=clock_timestamp()+interval '30 seconds' WHERE id=$1").bind(id).bind(Uuid::new_v4()).execute(&mut *tx).await.map_err(|_|ApiError::storage())?;
    sqlx::query("SAVEPOINT alert_dispatch")
        .execute(&mut *tx)
        .await
        .map_err(|_| ApiError::storage())?;
    let generated = match kind.as_str() {
        "test" => {
            enqueue(
                &mut tx,
                id,
                "test",
                "system",
                None,
                "AppMon test notification",
                None,
            )
            .await?;
            Ok(1)
        }
        "ssl_digest" => digest(&mut tx, id).await,
        "bot_command" => command(&mut tx, id, &payload).await,
        _ => Err(ApiError::validation()),
    };
    match generated {
        Ok(count) => {
            sqlx::query("RELEASE SAVEPOINT alert_dispatch")
                .execute(&mut *tx)
                .await
                .map_err(|_| ApiError::storage())?;
            sqlx::query("UPDATE alert_jobs SET status=CASE WHEN $2=0 THEN 'completed' ELSE 'running' END,finished_at=CASE WHEN $2=0 THEN clock_timestamp() ELSE NULL END,lease_owner=NULL,lease_until=NULL,error_code=NULL WHERE id=$1").bind(id).bind(count as i32).execute(&mut *tx).await.map_err(|_|ApiError::storage())?;
        }
        Err(error) if error.code != "STORAGE_UNAVAILABLE" => {
            sqlx::query("ROLLBACK TO SAVEPOINT alert_dispatch")
                .execute(&mut *tx)
                .await
                .map_err(|_| ApiError::storage())?;
            sqlx::query("RELEASE SAVEPOINT alert_dispatch")
                .execute(&mut *tx)
                .await
                .map_err(|_| ApiError::storage())?;
            sqlx::query("UPDATE alert_jobs SET status='failed',error_code=$2,finished_at=clock_timestamp(),lease_owner=NULL,lease_until=NULL WHERE id=$1").bind(id).bind(error.code).execute(&mut *tx).await.map_err(|_|ApiError::storage())?;
        }
        Err(error) => return Err(error),
    }
    tx.commit().await.map_err(|_| ApiError::storage())?;
    Ok(true)
}

async fn enqueue(
    tx: &mut Transaction<'_, Postgres>,
    id: Uuid,
    key: &str,
    domain: &str,
    identity: Option<(Uuid, i64)>,
    message: &str,
    chat: Option<&str>,
) -> Result<(), ApiError> {
    let (did, generation) = identity
        .map(|(d, g)| (Some(d), Some(g)))
        .unwrap_or_default();
    sqlx::query("INSERT INTO alert_outbox(event_id,event_key,domain_id,generation,domain,payload,severity,event_type,status,next_attempt_at,alert_job_id,destination_chat_id) VALUES($1,$2,$3,$4,$5,$6,'info','alert_job','pending',clock_timestamp(),$7,$8) ON CONFLICT(event_key) WHERE event_key IS NOT NULL DO NOTHING").bind(Uuid::new_v4()).bind(format!("alert-job:{id}:{key}")).bind(did).bind(generation).bind(domain).bind(message).bind(id).bind(chat).execute(&mut **tx).await.map_err(|_|ApiError::storage())?;
    Ok(())
}

async fn digest(tx: &mut Transaction<'_, Postgres>, id: Uuid) -> Result<usize, ApiError> {
    let cfg:Value=sqlx::query_scalar("SELECT COALESCE(jsonb_object_agg(key,value::jsonb),'{}') FROM app_config WHERE key IN ('ssl_warn_days','ssl_critical_days','alerts_maintenance_until')").fetch_one(&mut **tx).await.map_err(|_|ApiError::storage())?;
    let now: DateTime<Utc> = sqlx::query_scalar("SELECT clock_timestamp()")
        .fetch_one(&mut **tx)
        .await
        .map_err(|_| ApiError::storage())?;
    if cfg["alerts_maintenance_until"]
        .as_str()
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .is_some_and(|until| now < until)
    {
        return Ok(0);
    }
    let day = (now + chrono::Duration::hours(7)).date_naive();
    let rows=sqlx::query("SELECT d.domain,d.domain_id,d.generation,p.ssl_warn_days_override,p.ssl_critical_days_override,COALESCE(CASE WHEN s.ssl_certificate_state->>'generation'=d.generation::text THEN s.ssl_certificate_state#>>'{certificate,not_after}' END,l.result_json#>>'{ssl,expiry_date}') AS expiry FROM monitored_domains d JOIN monitor_domain_profile_settings p USING(domain_id) JOIN monitor_latest_results l USING(domain_id) LEFT JOIN monitor_domain_state s USING(domain_id) LEFT JOIN alert_state a ON a.domain=d.domain WHERE d.is_active AND d.in_use AND d.retired_at IS NULL AND l.generation=d.generation AND (a.muted_until IS NULL OR a.muted_until<=clock_timestamp()) AND NOT COALESCE(a.muted_until_resolved,false) ORDER BY d.domain LIMIT 1000").fetch_all(&mut **tx).await.map_err(|_|ApiError::storage())?;
    let mut count = 0;
    for row in rows {
        let raw: Option<String> = row.get("expiry");
        let Some(expiry) = raw.as_deref().and_then(crate::alerts::ssl_expiry_date) else {
            continue;
        };
        let days = expiry.signed_duration_since(day).num_days();
        let (warn, critical) = crate::alerts::ssl_expiry_thresholds(
            &cfg,
            row.get("ssl_warn_days_override"),
            row.get("ssl_critical_days_override"),
        );
        if days > warn {
            continue;
        }
        let domain: String = row.get("domain");
        let did: Uuid = row.get("domain_id");
        let generation: i64 = row.get("generation");
        let message = crate::alerts::ssl_digest_payload(&domain, day, expiry);
        enqueue(
            tx,
            id,
            &did.to_string(),
            &domain,
            Some((did, generation)),
            &message,
            None,
        )
        .await?;
        sqlx::query("UPDATE alert_outbox SET severity=$2,event_type='ssl_digest' WHERE alert_job_id=$1 AND event_key=$3").bind(id).bind(if days<=critical{"critical"}else{"high"}).bind(format!("alert-job:{id}:{did}")).execute(&mut **tx).await.map_err(|_|ApiError::storage())?;
        count += 1;
    }
    Ok(count)
}

async fn command(
    tx: &mut Transaction<'_, Postgres>,
    id: Uuid,
    payload: &Value,
) -> Result<usize, ApiError> {
    let chat = payload["chat_id"]
        .as_str()
        .ok_or_else(ApiError::validation)?;
    let user = payload["user_id"]
        .as_str()
        .ok_or_else(ApiError::validation)?;
    let verb = payload["command"]
        .as_str()
        .ok_or_else(ApiError::validation)?;
    let allowlist: Value = sqlx::query_scalar(
        "SELECT value::jsonb FROM app_config WHERE key='telegram_command_allowlist'",
    )
    .fetch_optional(&mut **tx)
    .await
    .map_err(|_| ApiError::storage())?
    .unwrap_or(json!([]));
    let allowed = allowlist
        .as_array()
        .and_then(|rows| {
            rows.iter().find(|entry| {
                entry["chat_id"].as_str() == Some(chat) && entry["user_id"].as_str() == Some(user)
            })
        })
        .ok_or_else(ApiError::forbidden)?;
    let role = allowed["role"].as_str().ok_or_else(ApiError::forbidden)?;
    if payload["role"].as_str() != Some(role) || !matches!(role, "user" | "admin") {
        return Err(ApiError::forbidden());
    }
    let actor = format!("telegram:{user}");
    let message = match verb {
        "/help" => {
            "AppMon: /status, /help; admin: /check domain, /pause domain, /resume domain".to_owned()
        }
        "/status" => {
            let row=sqlx::query("SELECT count(*) AS total,count(*) FILTER(WHERE is_active AND in_use) AS active FROM monitored_domains WHERE managed AND retired_at IS NULL").fetch_one(&mut **tx).await.map_err(|_|ApiError::storage())?;
            format!(
                "AppMon: {} domain; {} aktif",
                row.get::<i64, _>("total"),
                row.get::<i64, _>("active")
            )
        }
        "/pause" | "/resume" | "/check" => {
            if role != "admin" {
                return Err(ApiError::forbidden());
            }
            let domain = crate::domains::canonicalize(
                payload["domain"]
                    .as_str()
                    .ok_or_else(ApiError::validation)?,
            )?;
            let row=sqlx::query("SELECT domain_id,generation,is_active,in_use FROM monitored_domains WHERE domain=$1 AND managed AND retired_at IS NULL FOR UPDATE").bind(&domain).fetch_optional(&mut **tx).await.map_err(|_|ApiError::storage())?.ok_or_else(ApiError::not_found)?;
            if !row.get::<bool, _>("is_active") {
                return Err(ApiError::conflict(
                    "DOMAIN_NOT_ELIGIBLE",
                    "Domain is disabled",
                ));
            }
            if verb == "/check" {
                if !row.get::<bool, _>("in_use") {
                    return Err(ApiError::conflict(
                        "DOMAIN_NOT_ELIGIBLE",
                        "Domain is paused",
                    ));
                }
                crate::monitoring::queue_capacity(tx, 1, true).await?;
                let job_id = Uuid::new_v4();
                sqlx::query("INSERT INTO jobs(job_id,job_role,job_type,source_kind,owner_id,owner_name,payload_hash,domain,domain_id,generation,config_revision,timeout_seconds,tls_port,status) SELECT $1,'standalone','monitoring','manual',$2,$3,$4,$5,$6,$7,revision,20,443,'pending' FROM config_state WHERE singleton").bind(job_id).bind(Uuid::nil()).bind(&actor).bind(format!("telegram-check:{id}")).bind(&domain).bind(row.get::<Uuid,_>("domain_id")).bind(row.get::<i64,_>("generation")).execute(&mut **tx).await.map_err(|_|ApiError::storage())?;
                crate::audit::record(
                    tx,
                    &actor,
                    "monitoring.submit",
                    &job_id.to_string(),
                    &json!({"command_job_id":id,"domain":domain}),
                )
                .await?;
                format!("Check {domain} diterima: {job_id}")
            } else {
                let in_use = verb == "/resume";
                if row.get::<bool, _>("in_use") != in_use {
                    sqlx::query("UPDATE monitored_domains SET in_use=$2,generation=generation+1 WHERE domain=$1").bind(&domain).bind(in_use).execute(&mut **tx).await.map_err(|_|ApiError::storage())?;
                    crate::domains::lifecycle(
                        tx,
                        &domain,
                        &actor,
                        if in_use {
                            "domain.resume"
                        } else {
                            "domain.pause"
                        },
                    )
                    .await?;
                    crate::audit::record(
                        tx,
                        &actor,
                        "domain.update",
                        &domain,
                        &json!({"in_use":in_use,"command_job_id":id}),
                    )
                    .await?;
                }
                format!(
                    "{domain}: {}",
                    if in_use {
                        "monitoring aktif"
                    } else {
                        "monitoring dijeda"
                    }
                )
            }
        }
        _ => return Err(ApiError::validation()),
    };
    enqueue(
        tx,
        id,
        "command-reply",
        "system",
        None,
        &message,
        Some(chat),
    )
    .await?;
    Ok(1)
}

pub async fn job_view(
    pool: &PgPool,
    id: Uuid,
    principal: &Principal,
    request_id: &str,
) -> Result<Option<Value>, ApiError> {
    let row=sqlx::query("SELECT id,owner_id,kind,status,submitted_at,finished_at,error_code,(SELECT count(*) FROM alert_outbox o WHERE o.alert_job_id=j.id) AS total,(SELECT count(*) FROM alert_outbox o WHERE o.alert_job_id=j.id AND o.status='sent') AS sent,(SELECT count(*) FROM alert_outbox o WHERE o.alert_job_id=j.id AND o.status='cancelled') AS skipped,(SELECT count(*) FROM alert_outbox o WHERE o.alert_job_id=j.id AND o.status='failed') AS failed FROM alert_jobs j WHERE id=$1 AND (owner_id=$2 OR $3)").bind(id).bind(principal.user_id).bind(principal.role=="admin").fetch_optional(pool).await.map_err(|_|ApiError::storage())?;
    Ok(row.map(|r|json!({"job_id":r.get::<Uuid,_>("id"),"kind":match r.get::<String,_>("kind").as_str(){"ssl_digest"=>"alert_digest","bot_command"=>"alert_command",_=>"alert_test"},"job_type":match r.get::<String,_>("kind").as_str(){"ssl_digest"=>"alert_digest","bot_command"=>"alert_command",_=>"alert_test"},"status":r.get::<String,_>("status"),"submitted_at":r.get::<DateTime<Utc>,_>("submitted_at"),"finished_at":r.get::<Option<DateTime<Utc>>,_>("finished_at"),"error_code":r.get::<Option<String>,_>("error_code"),"progress":{"total":r.get::<i64,_>("total"),"completed":r.get::<i64,_>("sent"),"skipped":r.get::<i64,_>("skipped"),"failed":r.get::<i64,_>("failed")},"request_id":request_id})))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::postgres::PgPoolOptions;

    async fn insert(pool: &PgPool, owner: Uuid, kind: &str, payload: Value) -> Uuid {
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO alert_jobs(id,owner_id,kind,payload) VALUES($1,$2,$3,$4)")
            .bind(id)
            .bind(owner)
            .bind(kind)
            .bind(payload)
            .execute(pool)
            .await
            .unwrap();
        id
    }
    async fn status(pool: &PgPool, id: Uuid) -> String {
        sqlx::query_scalar("SELECT status FROM alert_jobs WHERE id=$1")
            .bind(id)
            .fetch_one(pool)
            .await
            .unwrap()
    }
    async fn setting(pool: &PgPool, key: &str, value: Value) {
        sqlx::query("INSERT INTO app_config(key,value) VALUES($1,$2) ON CONFLICT(key) DO UPDATE SET value=EXCLUDED.value").bind(key).bind(value.to_string()).execute(pool).await.unwrap();
    }
    #[tokio::test]
    #[ignore = "requires isolated phase3_ PostgreSQL database"]
    async fn durable_alert_job_dispatch_delivery_leases_commands_and_owner_visibility() {
        let url = std::env::var("TEST_DATABASE_URL").unwrap();
        assert!(
            url::Url::parse(&url)
                .unwrap()
                .path()
                .starts_with("/phase3_")
        );
        let admin = PgPoolOptions::new()
            .max_connections(2)
            .connect(&url)
            .await
            .unwrap();
        let schema = format!("alertjobs_{}", Uuid::new_v4().simple());
        sqlx::query(&format!("CREATE SCHEMA {schema}"))
            .execute(&admin)
            .await
            .unwrap();
        let search = schema.clone();
        let pool = PgPoolOptions::new()
            .max_connections(5)
            .after_connect(move |conn, _| {
                let search = search.clone();
                Box::pin(async move {
                    sqlx::query("SELECT set_config('search_path',$1,false)")
                        .bind(format!("{search},public"))
                        .execute(conn)
                        .await?;
                    Ok(())
                })
            })
            .connect(&url)
            .await
            .unwrap();
        crate::database::MIGRATOR.run(&pool).await.unwrap();
        let owner = Uuid::new_v4();
        let principal = Principal {
            user_id: owner,
            username: "owner".into(),
            role: "user".into(),
            auth_revision: 1,
            session_id: None,
        };
        let test = insert(&pool, owner, "test", json!({})).await;
        assert!(!process_one(&pool).await.unwrap());
        assert_eq!(status(&pool, test).await, "pending");
        setting(&pool, "telegram_alerts_enabled", json!(true)).await;
        let (a, b) = tokio::join!(process_one(&pool), process_one(&pool));
        assert_eq!(usize::from(a.unwrap()) + usize::from(b.unwrap()), 1);
        assert_eq!(status(&pool, test).await, "running");
        let count: i64 =
            sqlx::query_scalar("SELECT count(*) FROM alert_outbox WHERE alert_job_id=$1")
                .bind(test)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(count, 1);
        reconcile(&pool).await.unwrap();
        assert_eq!(status(&pool, test).await, "running");
        let view = job_view(&pool, test, &principal, "request-id")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(view["status"], "running");
        assert_eq!(view["request_id"], "request-id");
        assert!(!view.to_string().contains("payload"));
        let stranger = Principal {
            user_id: Uuid::new_v4(),
            username: "other".into(),
            role: "user".into(),
            auth_revision: 1,
            session_id: None,
        };
        assert!(
            job_view(&pool, test, &stranger, "x")
                .await
                .unwrap()
                .is_none()
        );
        sqlx::query("UPDATE alert_outbox SET status='sent' WHERE alert_job_id=$1")
            .bind(test)
            .execute(&pool)
            .await
            .unwrap();
        reconcile(&pool).await.unwrap();
        assert_eq!(status(&pool, test).await, "completed");
        let recovered = insert(&pool, owner, "test", json!({})).await;
        sqlx::query("UPDATE alert_jobs SET status='running',lease_owner=$2,lease_token=3,lease_until=clock_timestamp()-interval '1 second' WHERE id=$1").bind(recovered).bind(Uuid::new_v4()).execute(&pool).await.unwrap();
        process_one(&pool).await.unwrap();
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT lease_token FROM alert_jobs WHERE id=$1")
                .bind(recovered)
                .fetch_one(&pool)
                .await
                .unwrap(),
            4
        );
        sqlx::query("UPDATE alert_outbox SET status='failed' WHERE alert_job_id=$1")
            .bind(recovered)
            .execute(&pool)
            .await
            .unwrap();
        reconcile(&pool).await.unwrap();
        assert_eq!(status(&pool, recovered).await, "failed");
        let empty = insert(&pool, owner, "ssl_digest", json!({})).await;
        process_one(&pool).await.unwrap();
        assert_eq!(status(&pool, empty).await, "completed");
        let did = Uuid::new_v4();
        sqlx::query("INSERT INTO monitored_domains(domain,domain_id,added_at) VALUES('command.example',$1,clock_timestamp())").bind(did).execute(&pool).await.unwrap();
        let day =
            (Utc::now() + chrono::Duration::hours(7)).date_naive() + chrono::Duration::days(2);
        sqlx::query("INSERT INTO monitor_latest_results(domain_id,generation,history_id,checked_at,result_json) VALUES($1,1,1,clock_timestamp(),$2)").bind(did).bind(json!({"ssl":{"expiry_date":day.to_string()}})).execute(&pool).await.unwrap();
        let digest = insert(&pool, owner, "ssl_digest", json!({})).await;
        process_one(&pool).await.unwrap();
        assert_eq!(status(&pool, digest).await, "running");
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM alert_outbox WHERE alert_job_id=$1")
                .bind(digest)
                .fetch_one(&pool)
                .await
                .unwrap(),
            1
        );
        assert_eq!(
            sqlx::query_scalar::<_, String>(
                "SELECT severity FROM alert_outbox WHERE alert_job_id=$1"
            )
            .bind(digest)
            .fetch_one(&pool)
            .await
            .unwrap(),
            "critical"
        );
        sqlx::query("UPDATE monitored_domains SET ssl_warn_days_override=2, ssl_critical_days_override=1 WHERE domain_id=$1")
            .bind(did).execute(&pool).await.unwrap();
        let overridden_digest = insert(&pool, owner, "ssl_digest", json!({})).await;
        process_one(&pool).await.unwrap();
        assert_eq!(
            sqlx::query_scalar::<_, String>(
                "SELECT severity FROM alert_outbox WHERE alert_job_id=$1"
            )
            .bind(overridden_digest)
            .fetch_one(&pool)
            .await
            .unwrap(),
            "high"
        );
        setting(
            &pool,
            "telegram_command_allowlist",
            json!([{"chat_id":"123","user_id":"456","role":"admin"}]),
        )
        .await;
        let renewed = day + chrono::Duration::days(60);
        sqlx::query("INSERT INTO monitor_domain_state(domain_id,generation,ssl_certificate_state) VALUES($1,1,$2)")
            .bind(did).bind(json!({"generation":1,"certificate":{"not_after":format!("{renewed}T12:00:00Z")}}))
            .execute(&pool).await.unwrap();
        let post_renewal = insert(&pool, owner, "ssl_digest", json!({})).await;
        process_one(&pool).await.unwrap();
        assert_eq!(status(&pool, post_renewal).await, "completed");
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM alert_outbox WHERE alert_job_id=$1")
                .bind(post_renewal)
                .fetch_one(&pool)
                .await
                .unwrap(),
            0
        );
        let payload = |command: &str| json!({"command":command,"domain":"command.example","chat_id":"123","user_id":"456","role":"admin"});
        let pause = insert(&pool, Uuid::nil(), "bot_command", payload("/pause")).await;
        process_one(&pool).await.unwrap();
        assert_eq!(status(&pool, pause).await, "running");
        assert!(
            !sqlx::query_scalar::<_, bool>(
                "SELECT in_use FROM monitored_domains WHERE domain_id=$1"
            )
            .bind(did)
            .fetch_one(&pool)
            .await
            .unwrap()
        );
        assert_eq!(
            sqlx::query_scalar::<_, String>(
                "SELECT destination_chat_id FROM alert_outbox WHERE alert_job_id=$1"
            )
            .bind(pause)
            .fetch_one(&pool)
            .await
            .unwrap(),
            "123"
        );
        let revoked = insert(&pool, Uuid::nil(), "bot_command", payload("/resume")).await;
        setting(&pool, "telegram_command_allowlist", json!([])).await;
        process_one(&pool).await.unwrap();
        assert_eq!(status(&pool, revoked).await, "failed");
        assert_eq!(
            sqlx::query_scalar::<_, String>("SELECT error_code FROM alert_jobs WHERE id=$1")
                .bind(revoked)
                .fetch_one(&pool)
                .await
                .unwrap(),
            "FORBIDDEN"
        );
        assert!(
            !sqlx::query_scalar::<_, bool>(
                "SELECT in_use FROM monitored_domains WHERE domain_id=$1"
            )
            .bind(did)
            .fetch_one(&pool)
            .await
            .unwrap()
        );
        setting(
            &pool,
            "telegram_command_allowlist",
            json!([{"chat_id":"123","user_id":"456","role":"admin"}]),
        )
        .await;
        let resume = insert(&pool, Uuid::nil(), "bot_command", payload("/resume")).await;
        process_one(&pool).await.unwrap();
        assert_eq!(status(&pool, resume).await, "running");
        let check = insert(&pool, Uuid::nil(), "bot_command", payload("/check")).await;
        process_one(&pool).await.unwrap();
        assert_eq!(status(&pool, check).await, "running");
        assert_eq!(sqlx::query_scalar::<_,i64>("SELECT count(*) FROM jobs WHERE domain='command.example' AND status='pending' AND source_kind='manual'").fetch_one(&pool).await.unwrap(),1);
        assert_eq!(
            sqlx::query_scalar::<_, i64>(
                "SELECT count(*) FROM monitor_lifecycle_events WHERE domain_id=$1"
            )
            .bind(did)
            .fetch_one(&pool)
            .await
            .unwrap(),
            2
        );
        // A reply persistence failure after a lifecycle mutation must roll back the whole dispatch.
        let rollback = insert(&pool, Uuid::nil(), "bot_command", payload("/pause")).await;
        sqlx::raw_sql(&format!("CREATE FUNCTION reject_alert_reply() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN IF NEW.alert_job_id='{rollback}'::uuid THEN RAISE EXCEPTION 'fixture reply failure'; END IF; RETURN NEW; END $$; CREATE TRIGGER reject_alert_reply BEFORE INSERT ON alert_outbox FOR EACH ROW EXECUTE FUNCTION reject_alert_reply()" )).execute(&pool).await.unwrap();
        assert_eq!(
            process_one(&pool).await.unwrap_err().code,
            "STORAGE_UNAVAILABLE"
        );
        assert_eq!(status(&pool, rollback).await, "pending");
        assert!(
            sqlx::query_scalar::<_, bool>(
                "SELECT in_use FROM monitored_domains WHERE domain_id=$1"
            )
            .bind(did)
            .fetch_one(&pool)
            .await
            .unwrap()
        );
        assert_eq!(
            sqlx::query_scalar::<_, i64>(
                "SELECT count(*) FROM monitor_lifecycle_events WHERE domain_id=$1"
            )
            .bind(did)
            .fetch_one(&pool)
            .await
            .unwrap(),
            2
        );
        sqlx::raw_sql(
            "DROP TRIGGER reject_alert_reply ON alert_outbox; DROP FUNCTION reject_alert_reply()",
        )
        .execute(&pool)
        .await
        .unwrap();
        process_one(&pool).await.unwrap();
        assert_eq!(status(&pool, rollback).await, "running");
        assert!(
            !sqlx::query_scalar::<_, bool>(
                "SELECT in_use FROM monitored_domains WHERE domain_id=$1"
            )
            .bind(did)
            .fetch_one(&pool)
            .await
            .unwrap()
        );
        pool.close().await;
        sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
            .execute(&admin)
            .await
            .unwrap();
        admin.close().await;
    }
}
