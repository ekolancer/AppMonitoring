use crate::{app::AppState, auth::Principal, error::ApiError};
use axum::{Json, Router, extract::State, routing::get};
use serde_json::{Value, json};
use std::{path::Path, time::Duration};
fn disk(path: &Path, scope: &str) -> Option<Value> {
    let capacity = crate::storage_capacity::probe(path).ok()?;
    Some(
        json!({"storage_total":capacity.total_bytes,"storage_used":capacity.used_bytes,"storage_free":capacity.available_bytes,"storage_pct":(capacity.used_bytes as f64 / capacity.total_bytes as f64 * 10000.).round()/100.,"storage_state":capacity.level,"scope":scope}),
    )
}
async fn health(State(s): State<AppState>, _: Principal) -> Result<Json<Value>, ApiError> {
    let q=sqlx::query_scalar::<_,Value>("SELECT jsonb_build_object('user_stats',jsonb_build_object('total_users',(SELECT count(*) FROM users),'active_now',NULL),'scheduler',jsonb_build_object('pending',(SELECT count(*) FROM jobs WHERE job_type='monitoring' AND status='pending'),'running',(SELECT count(*) FROM jobs WHERE job_type='monitoring' AND status='running'),'oldest_due_at',(SELECT min(scheduled_for) FROM jobs WHERE job_type='monitoring' AND status='pending')),'backup',jsonb_build_object('last_backup',(SELECT max(created_at) FROM (SELECT created_at FROM backup_artifacts WHERE status IN ('available','deleted') UNION ALL SELECT created_at FROM backup_log WHERE status='success') successful),'last_error_present',COALESCE((SELECT status='failed' FROM (SELECT CASE WHEN status='completed' THEN 'success' ELSE status END AS status,COALESCE(finished_at,submitted_at) AS recorded_at,1 AS priority FROM jobs WHERE job_type='backup' AND status IN ('completed','failed') UNION ALL SELECT status,created_at,0 FROM backup_log) outcomes ORDER BY recorded_at DESC,priority DESC LIMIT 1),false)))").fetch_one(&s.pool);
    let mut v = tokio::time::timeout(Duration::from_secs(2), q)
        .await
        .map_err(|_| ApiError::storage())?
        .map_err(|_| ApiError::storage())?;
    v["status"] = json!(if s.cancel.is_cancelled() {
        "degraded"
    } else {
        "healthy"
    });
    v["version"] = json!(env!("CARGO_PKG_VERSION"));
    v["timestamp"] = json!(chrono::Utc::now());
    v["db"] = json!("ok");
    v["system"] = disk(Path::new("/"), "backend_root_filesystem").unwrap_or(Value::Null);
    let mut storage = vec![v["system"].clone()];
    if let Some(path) = std::env::var_os("BACKUP_DIR") {
        storage.push(
            disk(Path::new(&path), "backup_filesystem")
                .unwrap_or(json!({"scope":"backup_filesystem","storage_state":"unavailable"})),
        );
    }
    let degraded = storage
        .iter()
        .any(|item| item.is_null() || item["storage_state"] != "healthy");
    if degraded {
        v["status"] = json!("degraded");
    }
    v["storage"] = json!(storage);
    v["storage_forecast"] = json!(
        &*s.storage_forecast
            .read()
            .unwrap_or_else(|error| error.into_inner())
    );
    v["storage_scope"] = json!(
        "Backend root and configured backup filesystem; remote database filesystem must be checked on its host"
    );
    v["user_stats"]["active_now_supported"] = json!(false);
    Ok(Json(v))
}
pub fn router() -> Router<AppState> {
    Router::new().route("/health", get(health))
}
