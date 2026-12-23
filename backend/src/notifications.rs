use crate::{app::AppState, auth::Principal, error::ApiError};
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::header,
    routing::{get, put},
};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct QueryFilters {
    domain: Option<String>,
    severity: Option<String>,
    from: Option<String>,
    to: Option<String>,
    incident_status: Option<String>,
    read: Option<bool>,
    limit: Option<i64>,
    offset: Option<i64>,
}

async fn list(
    State(state): State<AppState>,
    principal: Principal,
    Query(filters): Query<QueryFilters>,
) -> Result<([(header::HeaderName, &'static str); 1], Json<Value>), ApiError> {
    let domain = filters
        .domain
        .as_deref()
        .map(crate::domains::canonicalize)
        .transpose()?;
    let parse = |raw: String| {
        DateTime::parse_from_rfc3339(&raw)
            .map(|at| at.with_timezone(&Utc))
            .map_err(|_| ApiError::validation())
    };
    let from = filters.from.map(parse).transpose()?;
    let to = filters.to.map(parse).transpose()?;
    let limit = filters.limit.unwrap_or(25);
    let offset = filters.offset.unwrap_or(0);
    if from.zip(to).is_some_and(|(from, to)| from >= to)
        || !(1..=100).contains(&limit)
        || !(0..=100_000).contains(&offset)
        || filters
            .severity
            .as_deref()
            .is_some_and(|value| !matches!(value, "critical" | "high" | "medium" | "low" | "info"))
        || filters
            .incident_status
            .as_deref()
            .is_some_and(|value| !matches!(value, "open" | "resolved" | "unlinked"))
    {
        return Err(ApiError::validation());
    }

    let result = sqlx::query_scalar::<_, Value>(include_str!("notification-center.sql"))
        .bind(principal.user_id)
        .bind(domain)
        .bind(filters.severity)
        .bind(from)
        .bind(to)
        .bind(filters.incident_status)
        .bind(filters.read)
        .bind(limit)
        .bind(offset)
        .fetch_one(&state.pool)
        .await
        .map_err(ApiError::storage_from)?;
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(result)))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadUpdate {
    read: bool,
}

async fn update_read(
    State(state): State<AppState>,
    principal: Principal,
    Path(id): Path<i32>,
    Json(update): Json<ReadUpdate>,
) -> Result<([(header::HeaderName, &'static str); 1], Json<Value>), ApiError> {
    let mut tx = state.pool.begin().await.map_err(ApiError::storage_from)?;
    let exists: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM monitor_notifications WHERE id=$1)")
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(ApiError::storage_from)?;
    if !exists {
        return Err(ApiError::not_found());
    }
    let read_at: Option<DateTime<Utc>> = if update.read {
        Some(sqlx::query_scalar(
            "INSERT INTO monitor_notification_reads(user_id,notification_id) VALUES($1,$2)
             ON CONFLICT(user_id,notification_id) DO UPDATE SET read_at=monitor_notification_reads.read_at
             RETURNING read_at",
        ).bind(principal.user_id).bind(id).fetch_one(&mut *tx).await.map_err(ApiError::storage_from)?)
    } else {
        sqlx::query(
            "DELETE FROM monitor_notification_reads WHERE user_id=$1 AND notification_id=$2",
        )
        .bind(principal.user_id)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(ApiError::storage_from)?;
        None
    };
    tx.commit().await.map_err(ApiError::storage_from)?;
    Ok((
        [(header::CACHE_CONTROL, "no-store")],
        Json(json!({"id":id,"read_at":read_at})),
    ))
}

pub(crate) fn router() -> Router<AppState> {
    Router::new()
        .route("/notifications", get(list))
        .route("/notifications/{id}/read", put(update_read))
}
