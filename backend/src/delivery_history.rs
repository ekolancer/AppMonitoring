use crate::{alerts::safe_delivery_code, app::AppState, auth::Principal, error::ApiError};
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::header,
    routing::get,
};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::{PgPool, Postgres, Row, Transaction};

type Response = ([(header::HeaderName, &'static str); 1], Json<Value>);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HistoryQuery {
    channel: Option<String>,
    limit: Option<i64>,
    offset: Option<i64>,
}

impl HistoryQuery {
    fn pagination(&self) -> Result<(i64, i64), ApiError> {
        let limit = self.limit.unwrap_or(25);
        let offset = self.offset.unwrap_or(0);
        if !(1..=100).contains(&limit)
            || !(0..=100_000).contains(&offset)
            || self
                .channel
                .as_deref()
                .is_some_and(|channel| channel != "telegram")
        {
            return Err(ApiError::validation());
        }
        Ok((limit, offset))
    }
}

async fn snapshot(pool: &PgPool) -> Result<Transaction<'_, Postgres>, ApiError> {
    let mut tx = pool.begin().await.map_err(ApiError::storage_from)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *tx)
        .await
        .map_err(ApiError::storage_from)?;
    Ok(tx)
}

async fn list(
    State(state): State<AppState>,
    _principal: Principal,
    Query(query): Query<HistoryQuery>,
) -> Result<Response, ApiError> {
    let (limit, offset) = query.pagination()?;
    let mut tx = snapshot(&state.pool).await?;
    let total = sqlx::query_scalar::<_, i64>(
        "SELECT count(*) FROM alert_outbox WHERE NOT import_hold AND ($1::text IS NULL OR channel=$1)",
    )
    .bind(&query.channel).fetch_one(&mut *tx).await.map_err(ApiError::storage_from)?;
    let rows = sqlx::query(
        "SELECT o.id,o.channel,o.domain,o.event_type,o.status,o.created_at,o.sent_at,o.next_attempt_at,o.report_month,
            o.grouped_into_outbox_id,o.legacy_attempt_count,o.last_error_code,o.terminal_reason,
            (SELECT count(*) FROM alert_delivery_attempts a WHERE a.outbox_id=o.id) AS recorded_attempts
         FROM alert_outbox o WHERE NOT o.import_hold AND ($1::text IS NULL OR o.channel=$1)
         ORDER BY o.created_at DESC,o.id DESC LIMIT $2 OFFSET $3",
    ).bind(query.channel).bind(limit).bind(offset)
        .fetch_all(&mut *tx).await.map_err(ApiError::storage_from)?;
    tx.commit().await.map_err(ApiError::storage_from)?;
    let items: Vec<_> = rows.into_iter().map(|row| {
        let historical = row.get::<i32,_>("legacy_attempt_count");
        let recorded = row.get::<i64,_>("recorded_attempts");
        json!({
            "id":row.get::<i32,_>("id"),"channel":row.get::<String,_>("channel"),
            "domain":row.get::<String,_>("domain"),"event_type":row.get::<Option<String>,_>("event_type"),
            "report_month":row.get::<Option<chrono::NaiveDate>,_>("report_month"),
            "status":row.get::<String,_>("status"),"created_at":row.get::<DateTime<Utc>,_>("created_at"),
            "sent_at":row.get::<Option<DateTime<Utc>>,_>("sent_at"),
            "next_attempt_at":row.get::<DateTime<Utc>,_>("next_attempt_at"),
            "attempt_count":i64::from(historical)+recorded,"recorded_attempts":recorded,
            "historical_attempts":historical,"grouped_into_outbox_id":row.get::<Option<i32>,_>("grouped_into_outbox_id"),
            "last_error_code":safe_delivery_code(row.get("last_error_code")),
            "terminal_reason":safe_delivery_code(row.get("terminal_reason")),
        })
    }).collect();
    Ok((
        [(header::CACHE_CONTROL, "no-store")],
        Json(json!({"items":items,"total":total})),
    ))
}

async fn attempts(
    State(state): State<AppState>,
    _principal: Principal,
    Path(id): Path<i32>,
    Query(query): Query<HistoryQuery>,
) -> Result<Response, ApiError> {
    let (limit, offset) = query.pagination()?;
    let mut tx = snapshot(&state.pool).await?;
    let exists: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM alert_outbox WHERE id=$1 AND NOT import_hold AND ($2::text IS NULL OR channel=$2))",
    ).bind(id).bind(query.channel).fetch_one(&mut *tx).await.map_err(ApiError::storage_from)?;
    if !exists {
        return Err(ApiError::not_found());
    }
    let total = sqlx::query_scalar::<_, i64>(
        "SELECT count(*) FROM alert_delivery_attempts WHERE outbox_id=$1",
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await
    .map_err(ApiError::storage_from)?;
    let rows = sqlx::query(
        "SELECT lease_token,started_at,finished_at,status,error_code FROM alert_delivery_attempts
         WHERE outbox_id=$1 ORDER BY lease_token DESC LIMIT $2 OFFSET $3",
    )
    .bind(id)
    .bind(limit)
    .bind(offset)
    .fetch_all(&mut *tx)
    .await
    .map_err(ApiError::storage_from)?;
    tx.commit().await.map_err(ApiError::storage_from)?;
    let items: Vec<_> = rows
        .into_iter()
        .map(|row| {
            json!({
                "id":row.get::<i64,_>("lease_token"),
                "started_at":row.get::<DateTime<Utc>,_>("started_at"),
                "finished_at":row.get::<Option<DateTime<Utc>>,_>("finished_at"),
                "status":row.get::<String,_>("status"),
                "error_code":safe_delivery_code(row.get("error_code")),
            })
        })
        .collect();
    Ok((
        [(header::CACHE_CONTROL, "no-store")],
        Json(json!({"items":items,"total":total})),
    ))
}

pub(crate) fn router() -> Router<AppState> {
    Router::new()
        .route("/alerts/delivery-history", get(list))
        .route("/alerts/delivery-history/{id}/attempts", get(attempts))
}
