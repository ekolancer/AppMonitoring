use crate::{app::AppState, auth::Principal, error::ApiError};
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    routing::{get, post},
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
        json!({"counts":counts.into_iter().map(|r|(r.get::<String,_>("status"),r.get::<i64,_>("count"))).collect::<std::collections::BTreeMap<_,_>>(),"held_import":held,"items":rows.into_iter().map(|r|json!({"id":r.get::<i32,_>("id"),"domain":r.get::<String,_>("domain"),"severity":r.get::<String,_>("severity"),"event_type":r.get::<Option<String>,_>("event_type"),"status":r.get::<String,_>("status"),"attempts":r.get::<i32,_>("attempts"),"created_at":r.get::<chrono::DateTime<chrono::Utc>,_>("created_at"),"next_attempt_at":r.get::<chrono::DateTime<chrono::Utc>,_>("next_attempt_at"),"last_error_code":r.get::<Option<String>,_>("last_error_code"),"terminal_reason":r.get::<Option<String>,_>("terminal_reason")})).collect::<Vec<_>>(),"delivery_enabled":false,"limit":100}),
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
        json!({"id":id,"status":"pending","delivery_enabled":false}),
    ))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/alerts/state", get(states))
        .route("/alerts/outbox", get(outbox))
        .route("/alerts/outbox/{id}/retry", post(retry))
}
