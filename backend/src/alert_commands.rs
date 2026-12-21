use crate::{app::AppState, audit, auth::Principal, error::ApiError};
use axum::{
    Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::post,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::Row;
use uuid::Uuid;

fn key(headers: &HeaderMap) -> Result<Option<String>, ApiError> {
    headers
        .get("idempotency-key")
        .map(|v| {
            v.to_str()
                .map_err(|_| ApiError::validation())
                .and_then(|s| {
                    if s.is_empty() || s.len() > 128 || !s.bytes().all(|b| b.is_ascii_graphic()) {
                        Err(ApiError::validation())
                    } else {
                        Ok(s.to_owned())
                    }
                })
        })
        .transpose()
}
fn empty_options(body: Bytes) -> Result<(), ApiError> {
    if body.is_empty() {
        return Ok(());
    }
    let value: Value = serde_json::from_slice(&body).map_err(|_| ApiError::validation())?;
    let object = value.as_object().ok_or_else(ApiError::validation)?;
    if object.contains_key("token")
        || object.contains_key("telegram_bot_token")
        || object.contains_key("chat_id")
    {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "UNSUPPORTED_SECRET_OVERRIDE",
            "Save configured credentials before submitting this job",
        ));
    }
    if !object.is_empty() {
        return Err(ApiError::validation());
    }
    Ok(())
}
async fn submit(
    state: &AppState,
    principal: &Principal,
    headers: HeaderMap,
    body: Bytes,
    kind: &str,
    request_id: &str,
) -> Result<Response, ApiError> {
    principal.require_admin()?;
    empty_options(body)?;
    let key = key(&headers)?;
    let _rate = state.operations.admit(
        crate::rate_limit::Operation::AlertDispatch,
        principal.user_id,
        1,
    )?;
    let mut tx = state.pool.begin().await.map_err(|_| ApiError::storage())?;
    sqlx::query("SELECT revision FROM config_state WHERE singleton FOR UPDATE")
        .execute(&mut *tx)
        .await
        .map_err(|_| ApiError::storage())?;
    let payload = json!({"credential_reference":"configured_telegram"});
    let (id, created) = enqueue(&mut tx, principal.user_id, kind, key.as_deref(), &payload).await?;
    if created {
        audit::record(
            &mut tx,
            &principal.username,
            "alert.job.submit",
            &id.to_string(),
            &json!({"kind":kind}),
        )
        .await?;
    }
    let (status, submitted_at): (String, chrono::DateTime<chrono::Utc>) =
        sqlx::query_as("SELECT status,submitted_at FROM alert_jobs WHERE id=$1")
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(|_| ApiError::storage())?;
    tx.commit().await.map_err(|_| ApiError::storage())?;
    Ok((
        StatusCode::ACCEPTED,
        [
            ("location", format!("/api/jobs/{id}")),
            ("cache-control", "no-store".into()),
        ],
        Json(
            json!({"job_id":id,"kind":if kind=="test"{"alert_test"}else{"alert_digest"},"status":status,"status_url":format!("/api/jobs/{id}"),"submitted_at":submitted_at,"request_id":request_id}),
        ),
    )
        .into_response())
}
async fn test(
    State(state): State<AppState>,
    principal: Principal,
    headers: HeaderMap,
    axum::Extension(request_id): axum::Extension<String>,
    body: Bytes,
) -> Result<Response, ApiError> {
    submit(&state, &principal, headers, body, "test", &request_id).await
}
async fn digest(
    State(state): State<AppState>,
    principal: Principal,
    headers: HeaderMap,
    axum::Extension(request_id): axum::Extension<String>,
    body: Bytes,
) -> Result<Response, ApiError> {
    submit(&state, &principal, headers, body, "ssl_digest", &request_id).await
}
async fn enqueue(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    owner: Uuid,
    kind: &str,
    key: Option<&str>,
    payload: &Value,
) -> Result<(Uuid, bool), ApiError> {
    if let Some(key) = key
        && let Some(row)=sqlx::query("SELECT id,payload FROM alert_jobs WHERE owner_id=$1 AND kind=$2 AND idempotency_key=$3").bind(owner).bind(kind).bind(key).fetch_optional(&mut **tx).await.map_err(|_|ApiError::storage())?{
            if row.get::<Value,_>("payload")!=*payload{return Err(ApiError::conflict("JOB_PAYLOAD_CONFLICT","Idempotency key has a different payload"));}
            return Ok((row.get("id"),false));
    }
    crate::monitoring::queue_capacity(tx, 1, true).await?;
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO alert_jobs(id,owner_id,kind,status,payload,idempotency_key) VALUES($1,$2,$3,'pending',$4,$5)").bind(id).bind(owner).bind(kind).bind(payload).bind(key).execute(&mut **tx).await.map_err(|_|ApiError::storage())?;
    Ok((id, true))
}
fn same_secret(left: &str, right: &str) -> bool {
    let left = Sha256::digest(left.as_bytes());
    let right = Sha256::digest(right.as_bytes());
    let mut mismatch = 0u8;
    for (a, b) in left.iter().zip(right.iter()) {
        mismatch |= a ^ b;
    }
    mismatch == 0
}
fn identity(value: &Value) -> Option<String> {
    value.as_i64().map(|v| v.to_string())
}
fn parse_command(text: &str, role: &str) -> Result<Option<(String, Option<String>)>, ApiError> {
    if text.len() > 512 {
        return Err(ApiError::validation());
    }
    let words: Vec<_> = text.split_whitespace().collect();
    let Some(first) = words.first() else {
        return Ok(None);
    };
    let command = first.split('@').next().unwrap_or(first);
    match command {
        "/status" | "/help" if words.len() == 1 => Ok(Some((command.into(), None))),
        "/check" | "/pause" | "/resume" => {
            if role != "admin" {
                return Err(ApiError::forbidden());
            }
            if words.len() != 2 {
                return Err(ApiError::validation());
            }
            Ok(Some((
                command.into(),
                Some(crate::domains::canonicalize(words[1])?),
            )))
        }
        "/status" | "/help" => Err(ApiError::validation()),
        _ => Ok(None),
    }
}
async fn webhook(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<Value>, ApiError> {
    let supplied = headers
        .get("x-telegram-bot-api-secret-token")
        .and_then(|v| v.to_str().ok())
        .ok_or_else(ApiError::unauthorized)?;
    let mut tx = state.pool.begin().await.map_err(|_| ApiError::storage())?;
    sqlx::query("SELECT revision FROM config_state WHERE singleton FOR UPDATE")
        .execute(&mut *tx)
        .await
        .map_err(|_| ApiError::storage())?;
    let rows:Vec<(String,String)>=sqlx::query_as("SELECT key,value FROM app_config WHERE key IN ('telegram_webhook_secret','telegram_alerts_enabled','telegram_command_allowlist')").fetch_all(&mut *tx).await.map_err(|_|ApiError::storage())?;
    let config: std::collections::BTreeMap<_, _> = rows.into_iter().collect();
    let enabled = config
        .get("telegram_alerts_enabled")
        .and_then(|v| serde_json::from_str::<bool>(v).ok())
        .unwrap_or(false);
    let secret = config.get("telegram_webhook_secret").ok_or_else(|| {
        ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "WEBHOOK_NOT_CONFIGURED",
            "Telegram webhook is not configured",
        )
    })?;
    let secret = state
        .configuration
        .decrypt_secret("telegram_webhook_secret", secret)?;
    if !enabled || secret.is_empty() {
        return Err(ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "WEBHOOK_NOT_CONFIGURED",
            "Telegram webhook is not configured",
        ));
    }
    if !same_secret(supplied, &secret) {
        return Err(ApiError::unauthorized());
    }
    let update: Value = serde_json::from_slice(&body).map_err(|_| ApiError::validation())?;
    let update_id = update["update_id"]
        .as_i64()
        .filter(|id| *id >= 0)
        .ok_or_else(ApiError::validation)?;
    let Some(message) = update.get("message") else {
        tx.commit().await.map_err(|_| ApiError::storage())?;
        return Ok(Json(json!({"ok":true,"ignored":true})));
    };
    let chat_id = identity(&message["chat"]["id"]).ok_or_else(ApiError::validation)?;
    let user_id = identity(&message["from"]["id"]).ok_or_else(ApiError::validation)?;
    let allowlist: Value = config
        .get("telegram_command_allowlist")
        .and_then(|v| serde_json::from_str(v).ok())
        .unwrap_or(json!([]));
    let role = allowlist
        .as_array()
        .and_then(|entries| {
            entries
                .iter()
                .find(|entry| entry["chat_id"] == chat_id && entry["user_id"] == user_id)
        })
        .and_then(|entry| entry["role"].as_str())
        .filter(|role| ["user", "admin"].contains(role))
        .ok_or_else(ApiError::forbidden)?;
    let Some(text) = message["text"].as_str() else {
        tx.commit().await.map_err(|_| ApiError::storage())?;
        return Ok(Json(json!({"ok":true,"ignored":true})));
    };
    let Some((command, domain)) = parse_command(text, role)? else {
        tx.commit().await.map_err(|_| ApiError::storage())?;
        return Ok(Json(json!({"ok":true,"ignored":true})));
    };
    let payload = json!({"command":command,"domain":domain,"chat_id":chat_id,"user_id":user_id,"role":role,"update_id":update_id});
    let key = format!("telegram:update:{update_id}");
    let (id, created) = enqueue(&mut tx, Uuid::nil(), "bot_command", Some(&key), &payload).await?;
    if created {
        audit::record(
            &mut tx,
            &format!("telegram:{chat_id}:{user_id}"),
            "alert.command.accept",
            &id.to_string(),
            &json!({"command":command,"domain":domain,"role":role}),
        )
        .await?;
    }
    tx.commit().await.map_err(|_| ApiError::storage())?;
    Ok(Json(json!({"ok":true,"job_id":id})))
}
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/alerts/test", post(test))
        .route("/alerts/ssl-digest/trigger", post(digest))
        .route("/alerts/telegram-webhook", post(webhook))
        .layer(DefaultBodyLimit::max(65536))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn secret_and_command_admission() {
        assert!(same_secret("secret", "secret"));
        assert!(!same_secret("secret", "secrex"));
        assert!(!same_secret("", "secret"));
        assert!(parse_command("/pause example.com", "user").is_err());
        assert_eq!(
            parse_command("/check@bot HTTPS://Example.COM", "admin").unwrap(),
            Some(("/check".into(), Some("example.com".into())))
        );
        assert!(parse_command("/check a b", "admin").is_err());
        assert_eq!(parse_command("/unknown", "user").unwrap(), None);
    }
}
