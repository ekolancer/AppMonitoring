use crate::{app::AppState, auth::Principal, error::ApiError};
use axum::{Json, Router, extract::State, routing::get};
use serde_json::{Value, json};
use sqlx::Row;

async fn status(
    State(state): State<AppState>,
    _principal: Principal,
) -> Result<Json<Value>, ApiError> {
    let row=sqlx::query("SELECT (SELECT count(*) FROM monitored_domains WHERE managed AND is_active AND in_use AND retired_at IS NULL) AS active_domains,(SELECT count(*) FROM jobs WHERE job_type='monitoring' AND status='pending') AS pending_jobs,(SELECT count(*) FROM jobs WHERE job_type='monitoring' AND status='running') AS running_jobs,(SELECT min(s.next_due_at) FROM monitor_schedules s JOIN monitored_domains d USING(domain_id) WHERE s.enabled AND s.generation=d.generation AND d.is_active AND d.in_use AND d.retired_at IS NULL) AS next_due_at,COALESCE((SELECT (value::jsonb)::integer FROM app_config WHERE key='scheduler_interval'),60) AS interval,clock_timestamp() AS observed_at").fetch_one(&state.pool).await.map_err(|_|ApiError::storage())?;
    let interval: i32 = row.get("interval");
    let active: i64 = row.get("active_domains");
    Ok(Json(
        json!({"worker":state.monitoring.worker_health(),"enabled":active>0,"active_domains":active,"pending_jobs":row.get::<i64,_>("pending_jobs"),"running_jobs":row.get::<i64,_>("running_jobs"),"next_due_at":row.get::<Option<chrono::DateTime<chrono::Utc>>,_>("next_due_at"),"interval":interval,"interval_label":format!("{}s",interval),"observed_at":row.get::<chrono::DateTime<chrono::Utc>,_>("observed_at"),"status_meaning":"schedule_eligibility","limits":{"monitoring":8,"manual":2,"queue":100}}),
    ))
}
pub fn router() -> Router<AppState> {
    Router::new().route("/monitor/status", get(status))
}
