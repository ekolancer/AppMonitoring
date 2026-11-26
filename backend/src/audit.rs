use crate::error::ApiError;
use serde_json::Value;
use sqlx::PgConnection;
pub async fn record(
    connection: &mut PgConnection,
    actor: &str,
    action: &str,
    object_id: &str,
    details: &Value,
) -> Result<(), ApiError> {
    sqlx::query("INSERT INTO audit_events(actor, action, object_id, details) VALUES($1,$2,$3,$4)")
        .bind(actor)
        .bind(action)
        .bind(object_id)
        .bind(details)
        .execute(connection)
        .await
        .map_err(|_| ApiError::storage())?;
    Ok(())
}
