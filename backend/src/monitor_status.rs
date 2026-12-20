use crate::{app::AppState, auth::Principal, error::ApiError};
use axum::{Json, Router, extract::State, routing::get};
use serde_json::{Value, json};
use sqlx::Row;

pub(crate) async fn snapshot(state: &AppState) -> Result<Value, ApiError> {
    let row = sqlx::query(
        "WITH queue AS (
             SELECT count(*) FILTER (WHERE status='pending') AS pending_jobs,
                    count(*) FILTER (WHERE status='running') AS running_jobs,
                    min(submitted_at) FILTER (WHERE status='pending') AS oldest_pending_at
             FROM jobs WHERE job_type='monitoring' AND status IN ('pending','running')
         ), schedules AS (
             SELECT min(s.next_due_at) AS next_due_at,
                    count(*) FILTER (WHERE s.next_due_at<=statement_timestamp()) AS due_domains,
                    COALESCE(sum(GREATEST(0, floor(EXTRACT(EPOCH FROM
                        (statement_timestamp()-s.next_due_at))/s.interval_seconds))),0)::bigint AS overdue_slots,
                    COALESCE(sum(s.coalesced_slots_count),0)::bigint AS coalesced_slots
             FROM monitor_schedules s JOIN monitored_domains d USING(domain_id)
             WHERE s.enabled AND s.generation=d.generation AND d.is_active AND d.in_use
               AND d.retired_at IS NULL
         )
         SELECT queue.*, schedules.*,
                (SELECT count(*) FROM monitored_domains
                 WHERE managed AND is_active AND in_use AND retired_at IS NULL) AS active_domains,
                COALESCE((SELECT (value::jsonb)::integer FROM app_config
                          WHERE key='scheduler_interval'),60) AS interval,
                COALESCE((SELECT (value::jsonb)::bigint FROM app_config
                          WHERE key='scheduler_max_concurrent'),8) AS configured_total,
                COALESCE((SELECT (value::jsonb)::bigint FROM app_config
                          WHERE key='bulk_max_concurrent'),2) AS configured_manual,
                statement_timestamp() AS observed_at,
                EXTRACT(EPOCH FROM (statement_timestamp()-oldest_pending_at))::double precision
                    AS oldest_pending_seconds
         FROM queue CROSS JOIN schedules",
    )
    .fetch_one(&state.pool)
    .await
    .map_err(|_| ApiError::storage())?;
    let interval: i32 = row.get("interval");
    let active: i64 = row.get("active_domains");
    let running: i64 = row.get("running_jobs");
    let limits = crate::monitoring::ProbeLimits::from_config(
        row.get("configured_total"),
        row.get("configured_manual"),
    );
    let worker = state.monitoring.worker_health();
    let pools: std::collections::BTreeMap<_, _> = state.pool_usage().collect();
    Ok(json!({
        "worker": worker,
        "engine": {
            "scope": "process",
            "instance_id": state.instance_epoch,
            "workers": {
                "probe_scheduler": worker,
                "ssl_digest": state.monitoring.ssl_digest_health()
            },
            "observations": state.monitoring.observation_health(),
            "pools": pools
        },
        "enabled": active > 0,
        "active_domains": active,
        "pending_jobs": row.get::<i64, _>("pending_jobs"),
        "running_jobs": running,
        "next_due_at": row.get::<Option<chrono::DateTime<chrono::Utc>>, _>("next_due_at"),
        "interval": interval,
        "interval_label": format!("{interval}s"),
        "observed_at": row.get::<chrono::DateTime<chrono::Utc>, _>("observed_at"),
        "status_meaning": "schedule_eligibility",
        "limits": {"monitoring": limits.total, "manual": limits.manual, "queue": 100},
        "queue": {
            "oldest_pending_seconds": row.get::<Option<f64>, _>("oldest_pending_seconds")
                .map(|seconds| seconds.max(0.0)),
            "worker_utilization_ratio": running as f64 / limits.total as f64,
            "capacity_rejections_total": crate::monitoring::queue_capacity_rejections()
        },
        "schedule": {
            "due_domains": row.get::<i64, _>("due_domains"),
            "overdue_slots": row.get::<i64, _>("overdue_slots"),
            "coalesced_slots": row.get::<i64, _>("coalesced_slots")
        },
    }))
}

async fn status(State(state): State<AppState>, _: Principal) -> Result<Json<Value>, ApiError> {
    Ok(Json(snapshot(&state).await?))
}

pub fn router() -> Router<AppState> {
    Router::new().route("/monitor/status", get(status))
}
