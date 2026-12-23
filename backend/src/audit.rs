use crate::{app::AppState, auth::Principal, error::ApiError};
use axum::{
    Json,
    extract::{Query, State},
};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use sqlx::{PgConnection, PgPool, Row};
pub async fn record(
    connection: &mut PgConnection,
    actor: &str,
    action: &str,
    object_id: &str,
    details: &Value,
) -> Result<(), ApiError> {
    let mut details = details.clone();
    crate::redaction::json(&mut details);
    sqlx::query("INSERT INTO audit_events(actor, action, object_id, details) VALUES($1,$2,$3,$4)")
        .bind(crate::redaction::text(actor).as_ref())
        .bind(action)
        .bind(crate::redaction::text(object_id).as_ref())
        .bind(&details)
        .execute(connection)
        .await
        .map_err(|_| ApiError::storage())?;
    Ok(())
}

/// Record an outcome outside the transaction that was rolled back.
pub(crate) async fn failure<T>(
    pool: &PgPool,
    actor: &str,
    action: &str,
    object_id: &str,
    result: &Result<T, ApiError>,
) {
    let Err(error) = result else { return };
    let outcome = match error.status.as_u16() {
        401 | 403 => "denied",
        400..=499 => "rejected",
        _ => "failed",
    };
    best_effort(
        pool,
        actor,
        action,
        object_id,
        &json!({
            "outcome":outcome, "error_code":error.code,
        }),
    )
    .await;
}

pub(crate) async fn standalone(
    pool: &PgPool,
    actor: &str,
    action: &str,
    object_id: &str,
    details: &Value,
) -> Result<(), ApiError> {
    let mut conn = pool.acquire().await.map_err(ApiError::storage_from)?;
    record(&mut conn, actor, action, object_id, details).await
}

pub(crate) async fn best_effort(
    pool: &PgPool,
    actor: &str,
    action: &str,
    object_id: &str,
    details: &Value,
) {
    if !matches!(
        tokio::time::timeout(
            std::time::Duration::from_secs(1),
            standalone(pool, actor, action, object_id, details),
        )
        .await,
        Ok(Ok(()))
    ) {
        tracing::warn!(
            event = "audit_persistence_failed",
            audit_action = action,
            "audit event could not be persisted"
        );
    }
}

/// Record a restore milestone once even when startup recovery repeats it.
pub(crate) async fn restore_milestone(
    pool: &PgPool,
    actor: &str,
    action: &str,
    job_id: uuid::Uuid,
    details: &Value,
) -> Result<(), ApiError> {
    let object_id = job_id.to_string();
    let mut tx = pool.begin().await.map_err(ApiError::storage_from)?;
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(&object_id)
        .execute(&mut *tx)
        .await
        .map_err(ApiError::storage_from)?;
    let exists: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM audit_events WHERE action=$1 AND object_id=$2)",
    )
    .bind(action)
    .bind(&object_id)
    .fetch_one(&mut *tx)
    .await
    .map_err(ApiError::storage_from)?;
    if !exists {
        record(&mut tx, actor, action, &object_id, details).await?;
    }
    tx.commit().await.map_err(ApiError::storage_from)?;
    Ok(())
}

// Configuration history exposes public policy values by field, never arbitrary text.
fn safe_config_value(field: &str, value: &Value) -> bool {
    let choices: &[&str] = match field {
        "environment" => crate::domains::DOMAIN_ENVIRONMENTS,
        "monitoring_profile" => &[
            "standard",
            "critical",
            "api",
            "slow_response",
            "low_priority",
            "custom",
        ],
        "criticality" => &["critical", "high", "normal", "low"],
        "health_policy" => &["legacy_lt500", "healthy_2xx3xx"],
        "latency_anomaly_method" => &["mad", "multiplier"],
        "latency_anomaly_severity" => &["info", "high", "critical"],
        "auto_backup_schedule_mode" => &["interval", "daily"],
        _ => &[],
    };
    if !choices.is_empty() {
        return value.is_null() || value.as_str().is_some_and(|value| choices.contains(&value));
    }
    match field {
        "is_active"
        | "in_use"
        | "is_public"
        | "allow_http_fallback"
        | "auto_backup_enabled"
        | "auto_backup_on_startup"
        | "telegram_alerts_enabled"
        | "flap_alert_enabled" => value.is_boolean(),
        "min_response_size_bytes" | "max_response_size_bytes" => {
            value.is_null()
                || value
                    .as_u64()
                    .is_some_and(|size| size <= crate::network::BODY_CAP as u64)
        }
        "scan_interval_override"
        | "check_timeout_override"
        | "ssl_warn_days_override"
        | "ssl_critical_days_override"
        | "latency_threshold_ms"
        | "failure_confirmations_override"
        | "scheduler_interval"
        | "scheduler_max_concurrent"
        | "scheduler_min_concurrent"
        | "scheduler_concurrency_divisor"
        | "bulk_max_concurrent"
        | "timeout"
        | "history_retention_days"
        | "backup_keep_days"
        | "auto_backup_interval_hours"
        | "ssl_warn_days"
        | "ssl_critical_days"
        | "telegram_digest_threshold"
        | "alert_failure_threshold"
        | "alert_recovery_threshold"
        | "alert_offline_cooldown_mins"
        | "incident_reminder_interval_mins"
        | "latency_alert_cooldown_mins"
        | "latency_spike_multiplier"
        | "latency_baseline_window"
        | "latency_mad_k"
        | "latency_min_floor_ms"
        | "latency_anomaly_consecutive"
        | "latency_recovery_grace_mins"
        | "flap_threshold"
        | "flap_window_mins"
        | "flap_cooldown_mins" => value.is_null() || value.is_number(),
        "accepted_http_status_codes" => {
            value.is_null()
                || value.as_array().is_some_and(|codes| {
                    codes.len() <= 500
                        && codes.iter().all(|code| {
                            code.as_u64()
                                .is_some_and(|status| (100..=599).contains(&status))
                        })
                })
        }
        _ => false,
    }
}

fn config_change(field: &str, before: &Value, after: &Value) -> Value {
    if safe_config_value(field, before) && safe_config_value(field, after) {
        json!({"field":field,"before":before,"after":after})
    } else {
        json!({"field":field,"redacted":true})
    }
}

pub(crate) fn config_changes(
    before: &Map<String, Value>,
    after: &Map<String, Value>,
) -> Vec<Value> {
    after
        .iter()
        .filter_map(|(field, value)| {
            let previous = before.get(field).unwrap_or(&Value::Null);
            (previous != value).then(|| config_change(field, previous, value))
        })
        .collect()
}

pub(crate) fn safe_config_changes(details: &Value) -> Vec<Value> {
    details["config_changes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|change| {
            let field = change["field"].as_str()?;
            if field.is_empty()
                || field.len() > 100
                || !field
                    .bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
            {
                return None;
            }
            if change["redacted"] == true {
                return Some(json!({"field":field,"redacted":true}));
            }
            Some(config_change(
                field,
                change.get("before")?,
                change.get("after")?,
            ))
        })
        .collect::<Vec<_>>()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RevisionQuery {
    domain: Option<String>,
    before_id: Option<i64>,
    limit: Option<u32>,
}

pub(crate) async fn configuration_revisions(
    State(state): State<AppState>,
    principal: Principal,
    Query(query): Query<RevisionQuery>,
) -> Result<Json<Value>, ApiError> {
    principal.require_admin()?;
    let (action, object) = match query.domain {
        Some(domain) => ("domain.update", crate::domains::canonicalize(&domain)?),
        None => ("config.update", "config".to_owned()),
    };
    let limit = i64::from(query.limit.unwrap_or(25));
    if !(1..=100).contains(&limit) || query.before_id.is_some_and(|id| id <= 0) {
        return Err(ApiError::validation());
    }
    let rows = sqlx::query(
        "SELECT id,actor,created_at,details FROM audit_events
         WHERE action=$1 AND object_id=$2 AND details ? 'revision'
           AND ($3::bigint IS NULL OR id<$3)
         ORDER BY id DESC LIMIT $4",
    )
    .bind(action)
    .bind(object)
    .bind(query.before_id)
    .bind(limit + 1)
    .fetch_all(&state.pool)
    .await
    .map_err(ApiError::storage_from)?;
    let revisions = rows
        .iter()
        .take(limit as usize)
        .map(|row| {
            let details: Value = row.get("details");
            let changes = safe_config_changes(&details);
            let changed_secrets = details["secret_names"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .filter(|name| crate::configuration::SECRET_KEYS.contains(name))
                .collect::<Vec<_>>();
            json!({
                "id": row.get::<i64,_>("id"),
                "actor": crate::redaction::text(row.get::<&str,_>("actor")),
                "created_at": row.get::<chrono::DateTime<chrono::Utc>,_>("created_at"),
                "revision": details["revision"].as_i64(),
                "previous_revision": details["previous_revision"].as_i64(),
                "global_revision": details["global_revision"].as_i64(),
                "changes": changes,
                "changed_secrets": changed_secrets,
            })
        })
        .collect::<Vec<_>>();
    let next_before_id =
        (rows.len() > limit as usize).then(|| rows[limit as usize - 1].get::<i64, _>("id"));
    Ok(Json(
        json!({"revisions":revisions,"next_before_id":next_before_id}),
    ))
}
