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
) -> Result<Json<Value>, ApiError> {
    let domain = query
        .domain
        .as_deref()
        .map(crate::domains::canonicalize)
        .transpose()?;
    let rows=sqlx::query("SELECT domain,last_status,consecutive_failures,alerted_offline,
        COALESCE(a.is_flapping AND EXISTS(SELECT 1 FROM monitored_domains d
            WHERE d.domain_id=a.domain_id AND d.generation=a.generation AND d.is_active AND d.in_use
                AND d.retired_at IS NULL),false) AS is_flapping,muted_until,muted_until_resolved,last_alert_at,offline_since,last_escalation_at,last_escalation_step,last_days_remain,last_ssl_grade,ssl_warn_last_date,ssl_crit_last_date,ssl_exp_last_date,generation,last_applied_seq FROM alert_state a WHERE ($1::text IS NULL OR domain=$1) ORDER BY domain LIMIT 1001").bind(domain).fetch_all(&state.pool).await.map_err(|_|ApiError::storage())?;
    if rows.len() > 1000 {
        return Err(ApiError::validation());
    }
    let states: Vec<Value> = rows.into_iter().map(|r|json!({
        "domain":r.get::<String,_>("domain"),
        "last_status":r.get::<Option<String>,_>("last_status"),
        "alerted_offline":r.get::<Option<bool>,_>("alerted_offline"),
        "offline_since":r.get::<Option<chrono::DateTime<chrono::Utc>>,_>("offline_since"),
        "last_escalation_at":r.get::<Option<chrono::DateTime<chrono::Utc>>,_>("last_escalation_at"),
        "last_escalation_step":r.get::<Option<i32>,_>("last_escalation_step"),
        "last_days_remain":r.get::<Option<i32>,_>("last_days_remain"),
        "last_ssl_grade":r.get::<Option<String>,_>("last_ssl_grade"),
        "ssl_warn_last_date":r.get::<Option<chrono::NaiveDate>,_>("ssl_warn_last_date"),
        "ssl_crit_last_date":r.get::<Option<chrono::NaiveDate>,_>("ssl_crit_last_date"),
        "ssl_exp_last_date":r.get::<Option<chrono::NaiveDate>,_>("ssl_exp_last_date"),
        "status":r.get::<Option<String>,_>("last_status"),
        "consecutive_failures":r.get::<Option<i32>,_>("consecutive_failures").unwrap_or(0),
        "offline":r.get::<Option<bool>,_>("alerted_offline").unwrap_or(false),
        "flapping":r.get::<Option<bool>,_>("is_flapping").unwrap_or(false),
        "muted_until":r.get::<Option<chrono::DateTime<chrono::Utc>>,_>("muted_until"),
        "muted_until_resolved":r.get::<Option<bool>,_>("muted_until_resolved").unwrap_or(false),
        "last_alert_at":r.get::<Option<chrono::DateTime<chrono::Utc>>,_>("last_alert_at"),
        "generation":r.get::<i64,_>("generation"),"last_applied_seq":r.get::<i64,_>("last_applied_seq")
    })).collect();
    Ok(Json(json!({"states": states})))
}

pub(crate) fn safe_delivery_code(code: Option<String>) -> Option<String> {
    code.map(|code| match code.as_str() {
        "INVALID_BOT_TOKEN"
        | "TRANSPORT_ERROR"
        | "PROVIDER_TIMEOUT"
        | "PROVIDER_RESPONSE_LIMIT"
        | "PROVIDER_RATE_LIMIT"
        | "PROVIDER_UNAVAILABLE"
        | "PROVIDER_REDIRECT_REJECTED"
        | "PROVIDER_REJECTED"
        | "PROVIDER_INVALID_RESPONSE"
        | "BOT_DESTINATION_REVOKED"
        | "MESSAGE_TOO_LONG"
        | "REPORT_SCHEDULE_DISABLED"
        | "REPORT_TELEGRAM_UNAVAILABLE"
        | "REPORT_GENERATION_LIMIT"
        | "REPORT_GENERATION_TIMEOUT"
        | "REPORT_GENERATION_FAILED"
        | "REPORT_DOCUMENT_UNAVAILABLE"
        | "DELIVERY_UNCONFIRMED"
        | "RETRY_EXHAUSTED"
        | "INCIDENT_RECOVERED"
        | "SSL_RENEWAL_SUPERSEDED" => code,
        _ => "DELIVERY_ERROR".to_owned(),
    })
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
    let rows=sqlx::query("SELECT id,domain,severity,event_type,status,attempts,created_at,sent_at,next_attempt_at,last_error_code,terminal_reason,grouped_into_outbox_id,
        (status='failed' AND terminal_reason IS DISTINCT FROM 'DELIVERY_UNCONFIRMED' AND dispatch_started_at IS NULL
            AND (reminder_incident_id IS NULL OR (
                EXISTS(SELECT 1 FROM monitor_incidents i WHERE i.incident_id=o.reminder_incident_id AND NOT i.resolved)
                AND NOT EXISTS(SELECT 1 FROM alert_outbox p WHERE p.reminder_incident_id=o.reminder_incident_id AND p.status='pending')
            ))) AS retry_allowed FROM alert_outbox o WHERE import_hold=false ORDER BY created_at DESC,id DESC LIMIT 100").fetch_all(&state.pool).await.map_err(|_|ApiError::storage())?;
    let failed=sqlx::query("SELECT id,domain,severity,event_type,status,attempts,created_at,sent_at,next_attempt_at,last_error_code,terminal_reason,grouped_into_outbox_id,
        (status='failed' AND terminal_reason IS DISTINCT FROM 'DELIVERY_UNCONFIRMED' AND dispatch_started_at IS NULL
            AND (reminder_incident_id IS NULL OR (
                EXISTS(SELECT 1 FROM monitor_incidents i WHERE i.incident_id=o.reminder_incident_id AND NOT i.resolved)
                AND NOT EXISTS(SELECT 1 FROM alert_outbox p WHERE p.reminder_incident_id=o.reminder_incident_id AND p.status='pending')
            ))) AS retry_allowed FROM alert_outbox o WHERE import_hold=false AND status='failed' ORDER BY created_at DESC,id DESC LIMIT 20").fetch_all(&state.pool).await.map_err(|_|ApiError::storage())?;
    let row_view = |r: sqlx::postgres::PgRow| {
        json!({
            "id":r.get::<i32,_>("id"),"domain":r.get::<String,_>("domain"),"severity":r.get::<String,_>("severity"),
            "event_type":r.get::<Option<String>,_>("event_type"),"status":r.get::<String,_>("status"),
            "attempts":r.get::<i32,_>("attempts"),"created_at":r.get::<chrono::DateTime<chrono::Utc>,_>("created_at"),
            "sent_at":r.get::<Option<chrono::DateTime<chrono::Utc>>,_>("sent_at"),
            "next_attempt_at":r.get::<chrono::DateTime<chrono::Utc>,_>("next_attempt_at"),
            "retry_allowed":r.get::<bool,_>("retry_allowed"),
            "grouped_into_outbox_id":r.get::<Option<i32>,_>("grouped_into_outbox_id"),
            "last_error_code":safe_delivery_code(r.get::<Option<String>,_>("last_error_code")),"terminal_reason":safe_delivery_code(r.get::<Option<String>,_>("terminal_reason"))
        })
    };
    let items: Vec<Value> = rows.into_iter().map(row_view).collect();
    let dead_letter: Vec<Value> = failed.into_iter().map(row_view).collect();
    let mut counts: std::collections::BTreeMap<String, i64> = counts
        .into_iter()
        .map(|r| (r.get::<String, _>("status"), r.get::<i64, _>("count")))
        .collect();
    for status in ["pending", "sent", "failed"] {
        counts.entry(status.to_owned()).or_insert(0);
    }
    let failed_total = counts["failed"];
    Ok(Json(json!({
        "counts": counts,"failed_total":failed_total,"dead_letter":dead_letter,
        "recent":items.iter().take(50).collect::<Vec<_>>(),"items":items,"held_import":held,
        "delivery_enabled":crate::alert_delivery::enabled(&state).await,"limit":100
    })))
}

async fn retry(
    State(state): State<AppState>,
    principal: Principal,
    Path(id): Path<i32>,
) -> Result<Json<Value>, ApiError> {
    principal.require_admin()?;
    let mut tx = state.pool.begin().await.map_err(|_| ApiError::storage())?;
    // Serialize reminder retries with scheduling and recovery of the same incident.
    sqlx::query(
        "SELECT i.incident_id FROM monitor_incidents i JOIN alert_outbox o
            ON o.reminder_incident_id=i.incident_id WHERE o.id=$1 FOR UPDATE OF i",
    )
    .bind(id)
    .execute(&mut *tx)
    .await
    .map_err(ApiError::storage_from)?;
    let changed=sqlx::query("UPDATE alert_outbox o SET status='pending',attempts=0,report_generation_attempts=0,next_attempt_at=clock_timestamp(),terminal_reason=NULL,last_error_code=NULL,lease_owner=NULL,lease_until=NULL WHERE id=$1 AND status='failed' AND import_hold=false
        AND terminal_reason IS DISTINCT FROM 'DELIVERY_UNCONFIRMED' AND dispatch_started_at IS NULL
        AND (reminder_incident_id IS NULL OR (
            EXISTS(SELECT 1 FROM monitor_incidents i WHERE i.incident_id=o.reminder_incident_id AND NOT i.resolved)
            AND NOT EXISTS(SELECT 1 FROM alert_outbox p WHERE p.reminder_incident_id=o.reminder_incident_id AND p.status='pending')
        ))").bind(id).execute(&mut *tx).await.map_err(|_|ApiError::storage())?;
    if changed.rows_affected() != 1 {
        let uncertain: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM alert_outbox WHERE id=$1 AND NOT import_hold
                AND status='failed' AND terminal_reason='DELIVERY_UNCONFIRMED')",
        )
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(ApiError::storage_from)?;
        if uncertain {
            return Err(ApiError::conflict(
                "DELIVERY_UNCONFIRMED",
                "Delivery could not be confirmed",
            ));
        }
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
    sqlx::query("UPDATE alert_state SET consecutive_failures=0,first_failure_evidence=NULL,first_failure_evidence_expires_at=NULL,consecutive_anomalies=0,latency_spike_last_at=NULL,status_change_count=0,flap_transition_times='{}',flap_window_start=NULL,flap_last_alert_at=NULL,is_flapping=false,muted_until=NULL,muted_until_resolved=false,alerted_offline=EXISTS(SELECT 1 FROM monitor_incidents WHERE domain_id=$2 AND NOT resolved),alert_revision=alert_revision+1 WHERE domain=$1").bind(&domain).bind(did).execute(&mut *tx).await.map_err(|_|ApiError::storage())?;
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

pub(crate) fn ssl_expiry_thresholds(
    settings: &Value,
    warn_override: Option<i32>,
    critical_override: Option<i32>,
) -> (i64, i64) {
    let warn = warn_override.map(i64::from).unwrap_or_else(|| {
        settings["ssl_warn_days"]
            .as_i64()
            .unwrap_or(30)
            .max(i64::from(critical_override.unwrap_or(0)))
    });
    let critical = critical_override
        .map(i64::from)
        .unwrap_or_else(|| settings["ssl_critical_days"].as_i64().unwrap_or(7))
        .min(warn);
    (warn, critical)
}

pub(crate) fn ssl_expiry_date(raw: &str) -> Option<chrono::NaiveDate> {
    chrono::NaiveDate::parse_from_str(raw.get(..10).unwrap_or(raw), "%Y-%m-%d").ok()
}

pub(crate) fn ssl_digest_payload(
    domain: &str,
    day: chrono::NaiveDate,
    expiry: chrono::NaiveDate,
) -> String {
    let days = expiry.signed_duration_since(day).num_days();
    format!("SSL DAILY DIGEST {day} WIB\n{domain}: {days} hari; expiry {expiry}")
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
    let rows=sqlx::query("SELECT d.domain,d.domain_id,d.generation,p.ssl_warn_days_override,p.ssl_critical_days_override,COALESCE(CASE WHEN s.ssl_certificate_state->>'generation'=d.generation::text THEN s.ssl_certificate_state#>>'{certificate,not_after}' END,l.result_json#>>'{ssl,expiry_date}') AS expiry FROM monitored_domains d JOIN monitor_domain_profile_settings p USING(domain_id) JOIN monitor_latest_results l USING(domain_id) LEFT JOIN monitor_domain_state s USING(domain_id) JOIN alert_state a ON a.domain=d.domain WHERE d.is_active AND d.in_use AND d.retired_at IS NULL AND l.generation=d.generation AND (a.muted_until IS NULL OR a.muted_until<=$1) AND NOT COALESCE(a.muted_until_resolved,false) AND NOT maintenance_mutes(d.domain_id,$1) AND a.ssl_digest_last_date IS DISTINCT FROM $2 ORDER BY d.domain LIMIT 1000 FOR UPDATE OF a").bind(now).bind(day).fetch_all(&mut *tx).await.map_err(|_|ApiError::storage())?;
    for row in rows {
        let raw: Option<String> = row.get("expiry");
        let Some(expiry) = raw.as_deref().and_then(crate::alerts::ssl_expiry_date) else {
            continue;
        };
        let days = expiry.signed_duration_since(day).num_days();
        let (warn, critical) = ssl_expiry_thresholds(
            &cfg,
            row.get("ssl_warn_days_override"),
            row.get("ssl_critical_days_override"),
        );
        if days > warn {
            continue;
        }
        let domain: String = row.get("domain");
        let did: uuid::Uuid = row.get("domain_id");
        let generation: i64 = row.get("generation");
        let severity = if days <= critical { "critical" } else { "high" };
        let event_key = format!("{did}:{generation}:ssl_digest:{day}");
        let payload = crate::alerts::ssl_digest_payload(&domain, day, expiry);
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
        sqlx::query(
            "UPDATE monitored_domains SET ssl_warn_days_override=2, ssl_critical_days_override=0",
        )
        .execute(&pool)
        .await
        .unwrap();
        enqueue_ssl_digest_at(&pool, Some(at("2026-11-27T00:00:00Z")))
            .await
            .unwrap();
        assert_eq!(count().await.unwrap(), 0);
        sqlx::query("UPDATE monitored_domains SET ssl_warn_days_override=4")
            .execute(&pool)
            .await
            .unwrap();
        enqueue_ssl_digest_at(&pool, Some(at("2026-11-27T00:00:00Z")))
            .await
            .unwrap();
        assert_eq!(count().await.unwrap(), 1);
        let payload: String = sqlx::query_scalar("SELECT payload FROM alert_outbox")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert!(payload.contains("3 hari"));
        let severity: String = sqlx::query_scalar("SELECT severity FROM alert_outbox")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(severity, "high");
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
        sqlx::query("INSERT INTO monitor_domain_state(domain_id,generation,ssl_certificate_state) VALUES($1,1,$2)")
            .bind(did)
            .bind(json!({"generation":1,"certificate":{"not_after":"2027-01-20T07:00:00Z"}}))
            .execute(&pool).await.unwrap();
        enqueue_ssl_digest_at(&pool, Some(at("2026-11-30T05:00:00Z")))
            .await
            .unwrap();
        assert_eq!(count().await.unwrap(), 3);
        enqueue_ssl_digest_at(&pool, Some(at("2027-01-18T05:00:00Z")))
            .await
            .unwrap();
        let payload: String =
            sqlx::query_scalar("SELECT payload FROM alert_outbox ORDER BY id DESC LIMIT 1")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert!(payload.contains("2 hari; expiry 2027-01-20"));
        pool.close().await;
        sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
            .execute(&admin)
            .await
            .unwrap();
        admin.close().await;
    }
}

#[cfg(test)]
mod compatibility_read_tests {
    use super::*;
    #[tokio::test]
    #[ignore = "requires isolated phase3_ PostgreSQL database"]
    async fn legacy_fields_and_old_dead_letters_are_visible_without_raw_errors() {
        use std::{collections::BTreeMap, sync::Arc};
        let url = std::env::var("TEST_DATABASE_URL").unwrap();
        let parsed = url::Url::parse(&url).unwrap();
        assert!(
            parsed.path().starts_with("/phase3_")
                && matches!(parsed.host_str(), Some("127.0.0.1" | "localhost"))
        );
        let admin = sqlx::postgres::PgPoolOptions::new()
            .max_connections(2)
            .connect(&url)
            .await
            .unwrap();
        let schema = format!("alerts_compat_{}", uuid::Uuid::new_v4().simple());
        sqlx::query(&format!("CREATE SCHEMA {schema}"))
            .execute(&admin)
            .await
            .unwrap();
        let search = schema.clone();
        let pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(3)
            .after_connect(move |c, _| {
                let search = search.clone();
                Box::pin(async move {
                    sqlx::query("SELECT set_config('search_path',$1,false)")
                        .bind(format!("{search},public"))
                        .execute(c)
                        .await?;
                    Ok(())
                })
            })
            .connect(&url)
            .await
            .unwrap();
        crate::database::MIGRATOR.run(&pool).await.unwrap();
        let auth = crate::auth::AuthService::new(crate::auth::AuthOptions {
            signing_keys: BTreeMap::from([("test".into(), vec![17; 32])]),
            active_kid: "test".into(),
            issuer: "test".into(),
            audience: "test".into(),
            argon2_enabled: false,
            ttl_seconds: 3600,
        })
        .unwrap();
        let state = AppState::new(
            pool.clone(),
            Arc::new(auth),
            Arc::new(
                crate::configuration::ConfigurationService::new([23; 32], "test".into()).unwrap(),
            ),
        );
        let principal = || Principal {
            user_id: uuid::Uuid::new_v4(),
            username: "reader".into(),
            role: "user".into(),
            auth_revision: 1,
            session_id: None,
        };
        sqlx::query("INSERT INTO alert_state(domain,last_status,alerted_offline,offline_since,last_escalation_at,last_escalation_step,last_days_remain,last_ssl_grade,ssl_warn_last_date,ssl_crit_last_date,ssl_exp_last_date) VALUES('legacy.example','offline',true,'2026-11-28T00:00:00Z','2026-11-29T00:00:00Z',2,5,'F','2026-11-27','2026-11-28','2026-11-29')").execute(&pool).await.unwrap();
        let Json(v) = states(
            State(state.clone()),
            principal(),
            Query(StateQuery { domain: None }),
        )
        .await
        .unwrap();
        let item = &v["states"][0];
        for key in [
            "domain",
            "last_alert_at",
            "last_status",
            "alerted_offline",
            "offline_since",
            "last_escalation_at",
            "last_escalation_step",
            "last_days_remain",
            "last_ssl_grade",
            "ssl_warn_last_date",
            "ssl_crit_last_date",
            "ssl_exp_last_date",
        ] {
            assert!(item.get(key).is_some(), "missing {key}");
        }
        assert_eq!(item["last_status"], "offline");
        assert_eq!(item["alerted_offline"], true);
        assert_eq!(item["last_escalation_step"], 2);
        assert_eq!(item["ssl_warn_last_date"], "2026-11-27");
        assert_eq!(item["status"], item["last_status"]);
        sqlx::query("INSERT INTO alert_outbox(domain,payload,status,created_at,last_error_code,terminal_reason) SELECT 'legacy.example','private-outbox-payload','failed',clock_timestamp()-interval '1 day','SECRET_TOKEN_123','{nested:SECRET_TOKEN_123}' FROM generate_series(1,21)").execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO alert_outbox(domain,payload,status,created_at,sent_at) SELECT 'legacy.example','private-outbox-payload','sent',clock_timestamp(),clock_timestamp() FROM generate_series(1,100)").execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO alert_outbox(domain,payload,status,import_hold) VALUES('legacy.example','SECRET_TOKEN_123','failed',true)").execute(&pool).await.unwrap();
        let Json(v) = outbox(State(state), principal()).await.unwrap();
        assert_eq!(v["counts"]["pending"], 0);
        assert_eq!(v["counts"]["sent"], 100);
        assert_eq!(v["failed_total"], 21);
        assert_eq!(v["held_import"], 1);
        assert_eq!(v["items"].as_array().unwrap().len(), 100);
        assert_eq!(v["recent"].as_array().unwrap().len(), 50);
        assert_eq!(v["dead_letter"].as_array().unwrap().len(), 20);
        for row in v["dead_letter"].as_array().unwrap() {
            assert_eq!(row["status"], "failed");
            assert!(row.get("sent_at").is_some());
            assert_eq!(row["last_error_code"], "DELIVERY_ERROR");
        }
        assert!(!v.to_string().contains("SECRET_TOKEN_123"));
        assert!(!v.to_string().contains("private-outbox-payload"));
        pool.close().await;
        sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
            .execute(&admin)
            .await
            .unwrap();
        admin.close().await;
    }
}
