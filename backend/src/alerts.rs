use crate::{app::AppState, auth::Principal, error::ApiError};
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    routing::{delete, get, post},
};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::Row;

#[derive(Deserialize)]
struct StateQuery {
    domain: Option<String>,
}

async fn states(
    State(state): State<AppState>,
    _principal: Principal,
    Query(query): Query<StateQuery>,
) -> Result<Json<Vec<Value>>, ApiError> {
    let domain = query
        .domain
        .as_deref()
        .map(crate::domains::canonicalize)
        .transpose()?;
    let rows=sqlx::query("SELECT domain,last_status,consecutive_failures,alerted_offline,is_flapping,muted_until,muted_until_resolved,last_alert_at,generation,last_applied_seq FROM alert_state WHERE ($1::text IS NULL OR domain=$1) ORDER BY domain LIMIT 1001").bind(domain).fetch_all(&state.pool).await.map_err(|_|ApiError::storage())?;
    if rows.len() > 1000 {
        return Err(ApiError::validation());
    }
    Ok(Json(rows.into_iter().map(|r|json!({"domain":r.get::<String,_>("domain"),"status":r.get::<Option<String>,_>("last_status"),"consecutive_failures":r.get::<Option<i32>,_>("consecutive_failures").unwrap_or(0),"offline":r.get::<Option<bool>,_>("alerted_offline").unwrap_or(false),"flapping":r.get::<Option<bool>,_>("is_flapping").unwrap_or(false),"muted_until":r.get::<Option<chrono::DateTime<chrono::Utc>>,_>("muted_until"),"muted_until_resolved":r.get::<Option<bool>,_>("muted_until_resolved").unwrap_or(false),"last_alert_at":r.get::<Option<chrono::DateTime<chrono::Utc>>,_>("last_alert_at"),"generation":r.get::<i64,_>("generation"),"last_applied_seq":r.get::<i64,_>("last_applied_seq")})).collect()))
}

async fn outbox(
    State(state): State<AppState>,
    _principal: Principal,
) -> Result<Json<Value>, ApiError> {
    let counts=sqlx::query("SELECT status,count(*)::bigint AS count FROM alert_outbox WHERE import_hold=false GROUP BY status").fetch_all(&state.pool).await.map_err(|_|ApiError::storage())?;
    let held: i64 = sqlx::query_scalar("SELECT count(*) FROM alert_outbox WHERE import_hold=true")
        .fetch_one(&state.pool)
        .await
        .map_err(|_| ApiError::storage())?;
    let rows=sqlx::query("SELECT id,domain,severity,event_type,status,attempts,created_at,next_attempt_at,last_error_code,terminal_reason FROM alert_outbox WHERE import_hold=false ORDER BY id DESC LIMIT 100").fetch_all(&state.pool).await.map_err(|_|ApiError::storage())?;
    Ok(Json(
        json!({"counts":counts.into_iter().map(|r|(r.get::<String,_>("status"),r.get::<i64,_>("count"))).collect::<std::collections::BTreeMap<_,_>>(),"held_import":held,"items":rows.into_iter().map(|r|json!({"id":r.get::<i32,_>("id"),"domain":r.get::<String,_>("domain"),"severity":r.get::<String,_>("severity"),"event_type":r.get::<Option<String>,_>("event_type"),"status":r.get::<String,_>("status"),"attempts":r.get::<i32,_>("attempts"),"created_at":r.get::<chrono::DateTime<chrono::Utc>,_>("created_at"),"next_attempt_at":r.get::<chrono::DateTime<chrono::Utc>,_>("next_attempt_at"),"last_error_code":r.get::<Option<String>,_>("last_error_code"),"terminal_reason":r.get::<Option<String>,_>("terminal_reason")})).collect::<Vec<_>>(),"delivery_enabled":crate::alert_delivery::enabled(&state).await,"limit":100}),
    ))
}

async fn retry(
    State(state): State<AppState>,
    principal: Principal,
    Path(id): Path<i32>,
) -> Result<Json<Value>, ApiError> {
    principal.require_admin()?;
    let mut tx = state.pool.begin().await.map_err(|_| ApiError::storage())?;
    let changed=sqlx::query("UPDATE alert_outbox SET status='pending',attempts=0,next_attempt_at=clock_timestamp(),terminal_reason=NULL,last_error_code=NULL,lease_owner=NULL,lease_until=NULL WHERE id=$1 AND status='failed' AND import_hold=false").bind(id).execute(&mut *tx).await.map_err(|_|ApiError::storage())?;
    if changed.rows_affected() != 1 {
        return Err(ApiError::not_found());
    }
    sqlx::query("UPDATE alert_jobs SET status='running',error_code=NULL,finished_at=NULL WHERE id=(SELECT alert_job_id FROM alert_outbox WHERE id=$1)").bind(id).execute(&mut *tx).await.map_err(|_|ApiError::storage())?;
    crate::audit::record(
        &mut tx,
        &principal.username,
        "alert.retry",
        &id.to_string(),
        &json!({"action":"retry_failed_outbox"}),
    )
    .await?;
    tx.commit().await.map_err(|_| ApiError::storage())?;
    Ok(Json(
        json!({"id":id,"status":"pending","delivery_enabled":crate::alert_delivery::enabled(&state).await}),
    ))
}

async fn reset(
    State(state): State<AppState>,
    principal: Principal,
    Path(domain): Path<String>,
) -> Result<Json<Value>, ApiError> {
    principal.require_admin()?;
    let domain = crate::domains::canonicalize(&domain)?;
    let mut tx = state.pool.begin().await.map_err(|_| ApiError::storage())?;
    sqlx::query("SELECT revision FROM config_state WHERE singleton FOR UPDATE")
        .execute(&mut *tx)
        .await
        .map_err(|_| ApiError::storage())?;
    let did: uuid::Uuid = sqlx::query_scalar(
        "SELECT domain_id FROM monitored_domains WHERE domain=$1 AND retired_at IS NULL FOR UPDATE",
    )
    .bind(&domain)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|_| ApiError::storage())?
    .ok_or_else(ApiError::not_found)?;
    // Preserve open-incident ownership so resetting notification controls cannot duplicate an incident.
    sqlx::query("UPDATE alert_state SET consecutive_failures=0,consecutive_anomalies=0,latency_spike_last_at=NULL,status_change_count=0,flap_window_start=NULL,flap_last_alert_at=NULL,is_flapping=false,muted_until=NULL,muted_until_resolved=false,alerted_offline=EXISTS(SELECT 1 FROM monitor_incidents WHERE domain_id=$2 AND NOT resolved),alert_revision=alert_revision+1 WHERE domain=$1").bind(&domain).bind(did).execute(&mut *tx).await.map_err(|_|ApiError::storage())?;
    crate::audit::record(
        &mut tx,
        &principal.username,
        "alert.reset",
        &domain,
        &json!({"open_incident_preserved":true}),
    )
    .await?;
    tx.commit().await.map_err(|_| ApiError::storage())?;
    Ok(Json(json!({"reset":domain})))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .merge(crate::alert_commands::router())
        .route("/alerts/state", get(states))
        .route("/alerts/state/{domain}", delete(reset))
        .route("/alerts/outbox", get(outbox))
        .route("/alerts/outbox/{id}/retry", post(retry))
}

/// Enqueue today's digest after 07:00 WIB, including restart catch-up, without outbound I/O.
pub async fn enqueue_ssl_digest(pool: &sqlx::PgPool) -> Result<(), ApiError> {
    enqueue_ssl_digest_at(pool, None).await
}
async fn enqueue_ssl_digest_at(
    pool: &sqlx::PgPool,
    clock: Option<chrono::DateTime<chrono::Utc>>,
) -> Result<(), ApiError> {
    let mut tx = pool.begin().await.map_err(|_| ApiError::storage())?;
    sqlx::query("SELECT pg_advisory_xact_lock(746521905)")
        .execute(&mut *tx)
        .await
        .map_err(|_| ApiError::storage())?;
    let now: chrono::DateTime<chrono::Utc> = sqlx::query_scalar("SELECT clock_timestamp()")
        .fetch_one(&mut *tx)
        .await
        .map_err(|_| ApiError::storage())?;
    let now = clock.unwrap_or(now);
    let wib = now + chrono::Duration::hours(7);
    use chrono::Timelike;
    if wib.hour() < 7 {
        return Ok(());
    }
    let day = wib.date_naive();
    let cfg:Value=sqlx::query_scalar("SELECT COALESCE(jsonb_object_agg(key,value::jsonb),'{}') FROM app_config WHERE key IN ('ssl_warn_days','ssl_critical_days','alerts_maintenance_until')").fetch_one(&mut *tx).await.map_err(|_|ApiError::storage())?;
    if cfg["alerts_maintenance_until"]
        .as_str()
        .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
        .is_some_and(|until| now < until)
    {
        return Ok(());
    }
    let warn = cfg["ssl_warn_days"].as_i64().unwrap_or(30);
    let critical = cfg["ssl_critical_days"].as_i64().unwrap_or(7);
    let rows=sqlx::query("SELECT d.domain,d.domain_id,d.generation,l.result_json FROM monitored_domains d JOIN monitor_latest_results l USING(domain_id) JOIN alert_state a ON a.domain=d.domain WHERE d.is_active AND d.in_use AND d.retired_at IS NULL AND l.generation=d.generation AND (a.muted_until IS NULL OR a.muted_until<=$1) AND NOT COALESCE(a.muted_until_resolved,false) AND a.ssl_digest_last_date IS DISTINCT FROM $2 ORDER BY d.domain LIMIT 1000 FOR UPDATE OF a").bind(now).bind(day).fetch_all(&mut *tx).await.map_err(|_|ApiError::storage())?;
    for row in rows {
        let result: Value = row.get("result_json");
        let Some(expiry) = result["ssl"]["expiry_date"].as_str().and_then(|raw| {
            chrono::NaiveDate::parse_from_str(raw.get(..10).unwrap_or(raw), "%Y-%m-%d").ok()
        }) else {
            continue;
        };
        let days = expiry.signed_duration_since(day).num_days();
        if days > warn {
            continue;
        }
        let domain: String = row.get("domain");
        let did: uuid::Uuid = row.get("domain_id");
        let generation: i64 = row.get("generation");
        let severity = if days <= critical { "critical" } else { "high" };
        let event_key = format!("{did}:{generation}:ssl_digest:{day}");
        let payload = format!("SSL DAILY DIGEST {day} WIB\n{domain}: {days} hari; expiry {expiry}");
        sqlx::query("INSERT INTO alert_outbox(event_id,event_key,domain_id,generation,domain,payload,severity,event_type,status,next_attempt_at) VALUES($1,$2,$3,$4,$5,$6,$7,'ssl_digest','pending',$8) ON CONFLICT(event_key) WHERE event_key IS NOT NULL DO NOTHING").bind(uuid::Uuid::new_v4()).bind(event_key).bind(did).bind(generation).bind(&domain).bind(payload).bind(severity).bind(now).execute(&mut *tx).await.map_err(|_|ApiError::storage())?;
        sqlx::query("UPDATE alert_state SET ssl_digest_last_date=$2 WHERE domain=$1")
            .bind(domain)
            .bind(day)
            .execute(&mut *tx)
            .await
            .map_err(|_| ApiError::storage())?;
    }
    tx.commit().await.map_err(|_| ApiError::storage())?;
    Ok(())
}

#[cfg(test)]
mod digest_tests {
    use super::*;
    use sqlx::postgres::PgPoolOptions;
    #[tokio::test]
    #[ignore = "requires isolated phase3_ PostgreSQL database"]
    async fn digest_clock_boundary_dedup_restart_and_expiry_aging() {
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
        let schema = format!("digest_{}", uuid::Uuid::new_v4().simple());
        sqlx::query(&format!("CREATE SCHEMA {schema}"))
            .execute(&admin)
            .await
            .unwrap();
        let search = schema.clone();
        let pool = PgPoolOptions::new()
            .max_connections(3)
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
        let did = uuid::Uuid::new_v4();
        sqlx::query("INSERT INTO monitored_domains(domain,domain_id,added_at) VALUES('digest.example',$1,clock_timestamp())").bind(did).execute(&pool).await.unwrap();
        sqlx::query(
            "INSERT INTO alert_state(domain,domain_id,generation) VALUES('digest.example',$1,1)",
        )
        .bind(did)
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query("INSERT INTO monitor_latest_results(domain_id,generation,history_id,checked_at,result_json) VALUES($1,1,1,clock_timestamp(),$2)").bind(did).bind(json!({"ssl":{"expiry_date":"2026-11-30","days_remaining":999}})).execute(&pool).await.unwrap();
        let at = |s: &str| {
            chrono::DateTime::parse_from_rfc3339(s)
                .unwrap()
                .with_timezone(&chrono::Utc)
        };
        enqueue_ssl_digest_at(&pool, Some(at("2026-11-26T23:59:59Z")))
            .await
            .unwrap();
        let count =
            || sqlx::query_scalar::<_, i64>("SELECT count(*) FROM alert_outbox").fetch_one(&pool);
        assert_eq!(count().await.unwrap(), 0);
        enqueue_ssl_digest_at(&pool, Some(at("2026-11-27T00:00:00Z")))
            .await
            .unwrap();
        assert_eq!(count().await.unwrap(), 1);
        let payload: String = sqlx::query_scalar("SELECT payload FROM alert_outbox")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert!(payload.contains("3 hari"));
        let (a, b) = tokio::join!(
            enqueue_ssl_digest_at(&pool, Some(at("2026-11-27T08:00:00Z"))),
            enqueue_ssl_digest_at(&pool, Some(at("2026-11-27T08:00:00Z")))
        );
        a.unwrap();
        b.unwrap();
        assert_eq!(count().await.unwrap(), 1);
        enqueue_ssl_digest_at(&pool, Some(at("2026-11-28T05:00:00Z")))
            .await
            .unwrap();
        assert_eq!(count().await.unwrap(), 2);
        sqlx::query("UPDATE alert_state SET muted_until='2026-11-30T00:00:00Z'")
            .execute(&pool)
            .await
            .unwrap();
        enqueue_ssl_digest_at(&pool, Some(at("2026-11-29T05:00:00Z")))
            .await
            .unwrap();
        assert_eq!(count().await.unwrap(), 2);
        sqlx::raw_sql("UPDATE alert_state SET muted_until=NULL; INSERT INTO app_config(key,value) VALUES('alerts_maintenance_until','\"2026-11-30T00:00:00Z\"')").execute(&pool).await.unwrap();
        enqueue_ssl_digest_at(&pool, Some(at("2026-11-29T05:00:00Z")))
            .await
            .unwrap();
        assert_eq!(count().await.unwrap(), 2);
        sqlx::raw_sql("DELETE FROM app_config WHERE key='alerts_maintenance_until'; UPDATE monitored_domains SET in_use=false").execute(&pool).await.unwrap();
        enqueue_ssl_digest_at(&pool, Some(at("2026-11-29T05:00:00Z")))
            .await
            .unwrap();
        assert_eq!(count().await.unwrap(), 2);
        sqlx::query("UPDATE monitored_domains SET in_use=true")
            .execute(&pool)
            .await
            .unwrap();
        enqueue_ssl_digest_at(&pool, Some(at("2026-11-29T05:00:00Z")))
            .await
            .unwrap();
        assert_eq!(count().await.unwrap(), 3);
        pool.close().await;
        sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
            .execute(&admin)
            .await
            .unwrap();
        admin.close().await;
    }
}
