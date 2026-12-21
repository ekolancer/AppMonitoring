use crate::error::ApiError;
use serde_json::{Value, json};
use sqlx::{PgConnection, PgPool};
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
