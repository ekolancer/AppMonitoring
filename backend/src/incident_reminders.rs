use crate::{app::AppState, error::ApiError};
use chrono::{DateTime, Utc};
use serde_json::Value;
use sqlx::{PgPool, Postgres, Transaction};
use std::time::Duration;
use uuid::Uuid;

pub(crate) async fn enqueue_due(pool: &PgPool, at: Option<DateTime<Utc>>) -> Result<u64, ApiError> {
    let mut tx = pool.begin().await.map_err(ApiError::storage_from)?;
    // Match the lock order used by monitoring commits and configuration edits.
    sqlx::query("SELECT revision FROM config_state WHERE singleton FOR SHARE")
        .execute(&mut *tx)
        .await
        .map_err(ApiError::storage_from)?;
    let config: Value = sqlx::query_scalar(
        "SELECT COALESCE(jsonb_object_agg(key,value::jsonb),'{}') FROM app_config
         WHERE key IN ('incident_reminder_interval_mins','alerts_maintenance_until')",
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(ApiError::storage_from)?;
    let minutes = config["incident_reminder_interval_mins"]
        .as_i64()
        .unwrap_or(60)
        .clamp(0, 10_000) as i32;
    let now = at.unwrap_or(Utc::now());
    let maintenance = config["alerts_maintenance_until"]
        .as_str()
        .and_then(|value| DateTime::parse_from_rfc3339(value).ok())
        .is_some_and(|until| now < until);
    if minutes == 0 || maintenance {
        return Ok(0);
    }

    let result = sqlx::query(
        "WITH eligible AS (
            SELECT i.incident_id,d.generation FROM monitor_incidents i
            JOIN monitored_domains d ON d.domain_id=i.domain_id
            LEFT JOIN alert_state a ON a.domain=d.domain AND a.domain_id=d.domain_id
            WHERE NOT i.resolved AND d.managed AND d.is_active AND d.in_use AND d.retired_at IS NULL
              AND COALESCE(i.last_reminder_at,i.opened_at)<=$1::timestamptz-make_interval(mins=>$2)
              AND NOT maintenance_mutes(i.domain_id,$1)
              AND NOT COALESCE(a.muted_until_resolved,false)
              AND (a.muted_until IS NULL OR a.muted_until<=$1)
              AND NOT EXISTS(SELECT 1 FROM alert_outbox o WHERE o.reminder_incident_id=i.incident_id
                    AND o.status='pending')
            ORDER BY COALESCE(i.last_reminder_at,i.opened_at),i.incident_id
            LIMIT 100 FOR UPDATE OF i SKIP LOCKED
         ), reserved AS (
            UPDATE monitor_incidents i
            SET last_reminder_at=$1,reminder_sequence=i.reminder_sequence+1
            FROM eligible e WHERE i.incident_id=e.incident_id AND NOT i.resolved
            RETURNING i.incident_id,i.domain_id,i.domain,i.severity,i.reminder_sequence,e.generation
         )
         INSERT INTO alert_outbox(event_id,event_key,domain_id,generation,domain,payload,
             severity,event_type,status,next_attempt_at,reminder_incident_id)
         SELECT gen_random_uuid(),'incident:'||incident_id||':reminder:'||reminder_sequence,
             domain_id,generation,domain,domain||' masih mengalami gangguan (insiden '||incident_id||')',
             severity,'downtime_reminder','pending',$1,incident_id
         FROM reserved ON CONFLICT(event_key) WHERE event_key IS NOT NULL DO NOTHING",
    )
    .bind(now)
    .bind(minutes)
    .execute(&mut *tx)
    .await
    .map_err(ApiError::storage_from)?;
    tx.commit().await.map_err(ApiError::storage_from)?;
    Ok(result.rows_affected())
}

pub(crate) async fn cancel_pending(
    tx: &mut Transaction<'_, Postgres>,
    incident_id: Uuid,
) -> Result<(), ApiError> {
    sqlx::query(
        "UPDATE alert_outbox SET status='cancelled',terminal_reason='INCIDENT_RECOVERED',
             last_error_code=NULL,lease_owner=NULL,lease_until=NULL
         WHERE reminder_incident_id=$1 AND status='pending' AND dispatch_started_at IS NULL",
    )
    .bind(incident_id)
    .execute(&mut **tx)
    .await
    .map_err(ApiError::storage_from)?;
    Ok(())
}

pub(crate) async fn run(state: &AppState) {
    let mut tick = tokio::time::interval(Duration::from_secs(30));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            _ = state.cancel.cancelled() => return,
            _ = tick.tick() => {}
        }
        tokio::select! {
            _ = state.cancel.cancelled() => return,
            result = enqueue_due(&state.pool, None) => {
                if let Err(error) = result {
                    tracing::warn!(code = error.code, "Downtime reminder cycle failed");
                }
            }
        }
    }
}
