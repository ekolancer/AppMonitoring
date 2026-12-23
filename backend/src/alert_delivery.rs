use crate::{app::AppState, error::ApiError};
use bytes::Bytes;
use http_body_util::{BodyExt, Full};
use hyper::{Request, client::conn::http1};
use hyper_util::rt::TokioIo;
#[cfg(not(test))]
use rustls::{ClientConfig, RootCertStore, pki_types::ServerName};
use serde_json::{Value, json};
use sqlx::{PgPool, Row};
use std::{sync::Arc, time::Duration};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    net::TcpStream,
};
#[cfg(not(test))]
use tokio_rustls::TlsConnector;
use uuid::Uuid;

const SEND_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_ATTEMPTS: i32 = 8;

struct Credentials {
    token: String,
    chat: String,
}
struct Claim {
    destination: Option<String>,
    subject: Option<Value>,
    id: i32,
    owner: Uuid,
    fence: i64,
    attempt: i32,
    event: Uuid,
    payload: String,
}
#[derive(Debug, PartialEq)]
enum Delivery {
    Sent(Option<String>),
    Retry(&'static str, Option<u64>),
    Unconfirmed(&'static str),
    Failed(&'static str),
}
trait Transport {
    async fn send(&self, credentials: &Credentials, text: &str) -> Delivery;
}
struct Telegram;
impl Transport for Telegram {
    async fn send(&self, credentials: &Credentials, text: &str) -> Delivery {
        #[cfg(test)]
        {
            let _ = (&credentials.token, &credentials.chat, text);
            Delivery::Failed("LIVE_PROVIDER_DISABLED_IN_TESTS")
        }
        #[cfg(not(test))]
        {
            send_telegram(credentials, text).await
        }
    }
}
#[cfg(not(test))]
async fn send_telegram(credentials: &Credentials, text: &str) -> Delivery {
    // Destination, TLS identity and port are fixed; no proxy or redirect path exists.
    if !credentials
        .token
        .bytes()
        .all(|c| c.is_ascii_alphanumeric() || c == b':' || c == b'_' || c == b'-')
    {
        return Delivery::Failed("INVALID_BOT_TOKEN");
    }
    let deadline = tokio::time::Instant::now() + SEND_TIMEOUT;
    let connect = async {
        let tcp = TcpStream::connect(("api.telegram.org", 443))
            .await
            .map_err(|_| ())?;
        let roots = RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        let config =
            ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
                .with_safe_default_protocol_versions()
                .map_err(|_| ())?
                .with_root_certificates(roots)
                .with_no_client_auth();
        let name = ServerName::try_from("api.telegram.org").map_err(|_| ())?;
        TlsConnector::from(Arc::new(config))
            .connect(name, tcp)
            .await
            .map_err(|_| ())
    };
    let tls = match tokio::time::timeout(Duration::from_secs(5), connect).await {
        Ok(Ok(tls)) => tls,
        Ok(Err(())) => return Delivery::Retry("TRANSPORT_ERROR", None),
        Err(_) => return Delivery::Retry("PROVIDER_TIMEOUT", None),
    };
    let path = format!("/bot{}/sendMessage", credentials.token);
    match tokio::time::timeout_at(deadline, exchange(tls, &path, &credentials.chat, text)).await {
        Ok(Ok(delivery)) => delivery,
        Ok(Err(())) => Delivery::Unconfirmed("TRANSPORT_ERROR"),
        Err(_) => Delivery::Unconfirmed("PROVIDER_TIMEOUT"),
    }
}

struct Connection(tokio::task::JoinHandle<()>);
impl Drop for Connection {
    fn drop(&mut self) {
        self.0.abort();
    }
}
async fn exchange<T>(io: T, path: &str, chat: &str, text: &str) -> Result<Delivery, ()>
where
    T: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let (mut sender, connection) = http1::Builder::new()
        .max_buf_size(16384)
        .max_headers(40)
        .handshake::<_, Full<Bytes>>(TokioIo::new(io))
        .await
        .map_err(|_| ())?;
    let _guard = Connection(tokio::spawn(async move {
        let _ = connection.await;
    }));
    let body = serde_json::to_vec(&json!({"chat_id":chat,"text":text})).map_err(|_| ())?;
    let request = Request::builder()
        .method("POST")
        .uri(path)
        .header("host", "api.telegram.org")
        .header("content-type", "application/json")
        .body(Full::new(Bytes::from(body)))
        .map_err(|_| ())?;
    let response = sender.send_request(request).await.map_err(|_| ())?;
    let status = response.status().as_u16();
    let retry_header = response
        .headers()
        .get("retry-after")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<u64>().ok());
    let mut body = response.into_body();
    let mut bytes = Vec::new();
    while let Some(frame) = body.frame().await {
        let frame = frame.map_err(|_| ())?;
        if let Some(data) = frame.data_ref() {
            if bytes.len() + data.len() > 16384 {
                return Ok(Delivery::Unconfirmed("PROVIDER_RESPONSE_LIMIT"));
            }
            bytes.extend_from_slice(data);
        }
    }
    let value = serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null);
    Ok(classify(status, &value, retry_header))
}
fn classify(status: u16, body: &Value, retry_header: Option<u64>) -> Delivery {
    if status == 200 && body["ok"] == true {
        return Delivery::Sent(body["result"]["message_id"].as_i64().map(|v| v.to_string()));
    }
    let code = body["error_code"]
        .as_u64()
        .filter(|v| *v <= 599)
        .map_or(status, |v| v as u16);
    if status == 429 {
        return Delivery::Retry(
            "PROVIDER_RATE_LIMIT",
            body["parameters"]["retry_after"]
                .as_u64()
                .or(retry_header)
                .map(|s| s.clamp(1, i32::MAX as u64)),
        );
    }
    if (500..=599).contains(&status) || (500..=599).contains(&code) || status == 408 {
        Delivery::Unconfirmed("PROVIDER_UNAVAILABLE")
    } else if (300..=399).contains(&status) {
        Delivery::Failed("PROVIDER_REDIRECT_REJECTED")
    } else if (400..=499).contains(&status) {
        Delivery::Failed("PROVIDER_REJECTED")
    } else {
        Delivery::Unconfirmed("PROVIDER_INVALID_RESPONSE")
    }
}
async fn credentials(state: &AppState) -> Result<Option<Credentials>, ApiError> {
    state.configuration.initialize(&state.pool).await?;
    if !state.configuration.snapshot().await.settings["telegram_alerts_enabled"]
        .as_bool()
        .unwrap_or(false)
    {
        return Ok(None);
    }
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT key,value FROM app_config WHERE key IN ('telegram_bot_token','telegram_chat_id')",
    )
    .fetch_all(&state.pool)
    .await
    .map_err(|_| ApiError::storage())?;
    let mut token = None;
    let mut chat = None;
    for (key, envelope) in rows {
        let value = state.configuration.decrypt_secret(&key, &envelope)?;
        if key == "telegram_bot_token" {
            token = Some(value)
        } else {
            chat = Some(value)
        }
    }
    match (token, chat) {
        (Some(token), Some(chat)) if !token.trim().is_empty() && !chat.trim().is_empty() => {
            Ok(Some(Credentials { token, chat }))
        }
        _ => Ok(None),
    }
}
async fn claim(pool: &PgPool) -> Result<Option<Claim>, ApiError> {
    let mut tx = pool.begin().await.map_err(|_| ApiError::storage())?;
    let ready:bool=sqlx::query_scalar("SELECT next_send_at<=clock_timestamp() FROM alert_delivery_clock WHERE singleton FOR UPDATE").fetch_one(&mut *tx).await.map_err(|_|ApiError::storage())?;
    if !ready {
        return Ok(None);
    }
    sqlx::query(
        "UPDATE alert_outbox o SET status='cancelled',terminal_reason='INCIDENT_RECOVERED',
            last_error_code=NULL,lease_owner=NULL,lease_until=NULL
         FROM monitor_incidents i
         WHERE o.reminder_incident_id=i.incident_id AND i.resolved
            AND o.status='pending' AND o.dispatch_started_at IS NULL",
    )
    .execute(&mut *tx)
    .await
    .map_err(ApiError::storage_from)?;
    let inflight:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM alert_outbox WHERE status='pending' AND import_hold=false AND lease_until>clock_timestamp())").fetch_one(&mut *tx).await.map_err(|_|ApiError::storage())?;
    if inflight {
        return Ok(None);
    }
    // An expired pre-dispatch claim can be retried. An expired dispatch may have reached Telegram.
    sqlx::query(
        "WITH expired AS (
             UPDATE alert_outbox SET status='failed',
                terminal_reason=CASE WHEN dispatch_started_at IS NOT NULL THEN 'DELIVERY_UNCONFIRMED' ELSE 'RETRY_EXHAUSTED' END,
                last_error_code=CASE WHEN dispatch_started_at IS NOT NULL THEN 'DELIVERY_UNCONFIRMED' ELSE last_error_code END,
                lease_owner=NULL,lease_until=NULL
             WHERE id IN (SELECT id FROM alert_outbox WHERE status='pending' AND import_hold=false
                 AND (dispatch_started_at IS NOT NULL OR attempts>=8)
                 AND (lease_until IS NULL OR lease_until<=clock_timestamp())
                 ORDER BY id FOR UPDATE SKIP LOCKED LIMIT 100)
             RETURNING id,lease_token,terminal_reason
         )
         UPDATE alert_delivery_attempts a SET status='unconfirmed',finished_at=clock_timestamp(),
             error_code='DELIVERY_UNCONFIRMED'
         FROM expired e WHERE a.outbox_id=e.id AND a.lease_token=e.lease_token
            AND a.status='started' AND e.terminal_reason='DELIVERY_UNCONFIRMED'",
    ).execute(&mut *tx).await.map_err(ApiError::storage_from)?;
    let row=sqlx::query("SELECT id,domain,event_type,payload,event_id,lease_token,attempts,destination_chat_id,transition_incident_id,source_observed_at,severity,(SELECT payload FROM alert_jobs j WHERE j.id=o.alert_job_id AND j.kind='bot_command') AS subject FROM alert_outbox o WHERE status='pending' AND import_hold=false AND dispatch_started_at IS NULL AND attempts<8 AND next_attempt_at<=clock_timestamp() AND (lease_until IS NULL OR lease_until<=clock_timestamp()) AND (o.alert_job_id IS NOT NULL OR (
        NOT maintenance_mutes(o.domain_id,statement_timestamp()) AND NOT EXISTS (
            SELECT 1 FROM alert_outbox member WHERE member.grouped_into_outbox_id=o.id
              AND maintenance_mutes(member.domain_id,statement_timestamp())
        )
    )) ORDER BY next_attempt_at,id FOR UPDATE SKIP LOCKED LIMIT 1").fetch_optional(&mut *tx).await.map_err(ApiError::storage_from)?;
    let Some(row) = row else {
        tx.commit().await.map_err(|_| ApiError::storage())?;
        return Ok(None);
    };
    let id: i32 = row.get("id");
    let mut payload: String = row.get("payload");
    let mut severity = None;
    if row.get::<Option<&str>, _>("event_type") == Some("ssl_digest")
        && let Some(cert) = sqlx::query(
            "SELECT s.ssl_certificate_state#>>'{certificate,not_after}' AS expiry,
                    p.ssl_warn_days_override,p.ssl_critical_days_override,
                    (SELECT COALESCE(jsonb_object_agg(key,value::jsonb),'{}') FROM app_config
                     WHERE key IN ('ssl_warn_days','ssl_critical_days')) AS config,
                    (clock_timestamp() AT TIME ZONE 'Asia/Jakarta')::date AS day
             FROM alert_outbox o JOIN monitored_domains d ON d.domain_id=o.domain_id
             JOIN monitor_domain_state s ON s.domain_id=d.domain_id
             JOIN monitor_domain_profile_settings p ON p.domain_id=d.domain_id
             WHERE o.id=$1 AND o.generation=d.generation
               AND s.ssl_certificate_state->>'generation'=d.generation::text
               AND EXISTS (SELECT 1 FROM monitor_ssl_renewals r
                           WHERE r.domain_id=d.domain_id AND r.generation=d.generation)",
        )
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|_| ApiError::storage())?
        && let Some(expiry) = cert
            .get::<Option<&str>, _>("expiry")
            .and_then(crate::alerts::ssl_expiry_date)
    {
        let day = cert.get("day");
        let days = expiry.signed_duration_since(day).num_days();
        let (warn, critical) = crate::alerts::ssl_expiry_thresholds(
            &cert.get("config"),
            cert.get("ssl_warn_days_override"),
            cert.get("ssl_critical_days_override"),
        );
        if days > warn {
            sqlx::query("UPDATE alert_outbox SET status='cancelled',terminal_reason='SSL_RENEWAL_SUPERSEDED',last_error_code=NULL,lease_owner=NULL,lease_until=NULL WHERE id=$1")
                .bind(id).execute(&mut *tx).await.map_err(|_| ApiError::storage())?;
            tx.commit().await.map_err(|_| ApiError::storage())?;
            return Ok(None);
        }
        payload = crate::alerts::ssl_digest_payload(row.get("domain"), day, expiry);
        severity = Some(if days <= critical { "critical" } else { "high" });
    }
    if row.get::<Option<&str>, _>("event_type") == Some("offline")
        && row.get::<i64, _>("lease_token") == 0
        && let Some(incident_id) = row.get("transition_incident_id")
        && let Some(observed_at) = row.get("source_observed_at")
        && let Some((group_payload, group_severity)) = crate::incident_alert_group::group(
            &mut tx,
            id,
            incident_id,
            row.get("domain"),
            observed_at,
            row.get("severity"),
        )
        .await?
    {
        payload = group_payload;
        severity = Some(group_severity);
    }
    let owner = Uuid::new_v4();
    let fence = row.get::<i64, _>("lease_token") + 1;
    let event = row
        .get::<Option<Uuid>, _>("event_id")
        .unwrap_or_else(Uuid::new_v4);
    let attempt = row.get::<i32, _>("attempts") + 1;
    sqlx::query("UPDATE alert_outbox SET event_id=$2,lease_owner=$3,lease_token=$4,lease_until=clock_timestamp()+interval '30 seconds',attempts=$5,payload=$6,severity=COALESCE($7,severity) WHERE id=$1").bind(id).bind(event).bind(owner).bind(fence).bind(attempt).bind(&payload).bind(severity).execute(&mut *tx).await.map_err(|_|ApiError::storage())?;
    sqlx::query("UPDATE alert_delivery_clock SET next_send_at=clock_timestamp()+interval '3 seconds' WHERE singleton").execute(&mut *tx).await.map_err(|_|ApiError::storage())?;
    tx.commit().await.map_err(|_| ApiError::storage())?;
    Ok(Some(Claim {
        destination: row.get("destination_chat_id"),
        subject: row.get("subject"),
        id,
        owner,
        fence,
        attempt,
        event,
        payload,
    }))
}
async fn begin_dispatch(pool: &PgPool, claim: &Claim) -> Result<bool, ApiError> {
    let result = sqlx::query(
        "WITH dispatched AS (
             UPDATE alert_outbox SET dispatch_started_at=clock_timestamp()
             WHERE id=$1 AND lease_owner=$2 AND lease_token=$3 AND lease_until>clock_timestamp()
                AND status='pending' AND import_hold=false AND dispatch_started_at IS NULL
                AND (alert_job_id IS NOT NULL OR (
                    NOT maintenance_mutes(domain_id,statement_timestamp()) AND NOT EXISTS (
                        SELECT 1 FROM alert_outbox member WHERE member.grouped_into_outbox_id=alert_outbox.id
                          AND maintenance_mutes(member.domain_id,statement_timestamp())
                    )
                ))
                AND (reminder_incident_id IS NULL OR EXISTS (
                    SELECT 1 FROM monitor_incidents i WHERE i.incident_id=reminder_incident_id AND NOT i.resolved
                ))
             RETURNING id,lease_token,dispatch_started_at
         )
         INSERT INTO alert_delivery_attempts(outbox_id,lease_token,started_at)
         SELECT id,lease_token,dispatch_started_at FROM dispatched",
    )
    .bind(claim.id)
    .bind(claim.owner)
    .bind(claim.fence)
    .execute(pool)
    .await
    .map_err(ApiError::storage_from)?;
    Ok(result.rows_affected() == 1)
}

fn retry_delay(attempt: i32, after: Option<u64>) -> u64 {
    after.unwrap_or_else(|| {
        (3_u64.saturating_mul(1_u64 << attempt.clamp(0, 10) as u32)).min(900)
            + rand::random::<u64>() % 4
    })
}
async fn finish(pool: &PgPool, claim: &Claim, outcome: Delivery) -> Result<bool, ApiError> {
    let (status, code, reason, provider, delay) = match outcome {
        Delivery::Sent(provider) => ("sent", None, None, provider, 0),
        Delivery::Failed(code) => ("failed", Some(code), Some(code), None, 0),
        Delivery::Unconfirmed(code) => {
            ("failed", Some(code), Some("DELIVERY_UNCONFIRMED"), None, 0)
        }
        Delivery::Retry(code, after) if claim.attempt < MAX_ATTEMPTS => (
            "pending",
            Some(code),
            None,
            None,
            retry_delay(claim.attempt, after),
        ),
        Delivery::Retry(code, _) => ("failed", Some(code), Some("RETRY_EXHAUSTED"), None, 0),
    };
    let mut tx = pool.begin().await.map_err(|_| ApiError::storage())?;
    sqlx::query("SELECT next_send_at FROM alert_delivery_clock WHERE singleton FOR UPDATE")
        .execute(&mut *tx)
        .await
        .map_err(|_| ApiError::storage())?;
    let row=sqlx::query("UPDATE alert_outbox SET status=$4,last_error_code=$5,terminal_reason=$6,sent_provider_id=$7,sent_at=CASE WHEN $4='sent' THEN clock_timestamp() ELSE sent_at END,next_attempt_at=clock_timestamp()+make_interval(secs=>$8),dispatch_started_at=CASE WHEN $6::text='DELIVERY_UNCONFIRMED' THEN dispatch_started_at END,lease_owner=NULL,lease_until=NULL WHERE id=$1 AND lease_owner=$2 AND lease_token=$3 AND lease_until>clock_timestamp() AND status='pending' AND import_hold=false RETURNING alert_job_id").bind(claim.id).bind(claim.owner).bind(claim.fence).bind(status).bind(code).bind(reason).bind(provider).bind(delay as f64).fetch_optional(&mut *tx).await.map_err(|_|ApiError::storage())?;
    if row.is_none() {
        return Ok(false);
    }
    let attempt_status = match (status, reason) {
        ("sent", _) => "sent",
        ("pending", _) => "retry_scheduled",
        (_, Some("DELIVERY_UNCONFIRMED")) => "unconfirmed",
        _ => "failed",
    };
    sqlx::query(
        "UPDATE alert_delivery_attempts SET status=$3,finished_at=clock_timestamp(),error_code=$4
         WHERE outbox_id=$1 AND lease_token=$2 AND status='started'",
    )
    .bind(claim.id)
    .bind(claim.fence)
    .bind(attempt_status)
    .bind(code)
    .execute(&mut *tx)
    .await
    .map_err(ApiError::storage_from)?;
    sqlx::query("UPDATE alert_delivery_clock SET next_send_at=GREATEST(next_send_at,clock_timestamp()+interval '3 seconds') WHERE singleton").execute(&mut *tx).await.map_err(|_|ApiError::storage())?;
    tx.commit().await.map_err(|_| ApiError::storage())?;
    Ok(true)
}
async fn release_unsent_claim(pool: &PgPool, claim: &Claim) -> Result<(), ApiError> {
    sqlx::query(
        "UPDATE alert_outbox SET attempts=GREATEST(0,attempts-1),lease_owner=NULL,lease_until=NULL
         WHERE id=$1 AND lease_owner=$2 AND lease_token=$3 AND dispatch_started_at IS NULL",
    )
    .bind(claim.id)
    .bind(claim.owner)
    .bind(claim.fence)
    .execute(pool)
    .await
    .map_err(ApiError::storage_from)?;
    Ok(())
}

async fn process_next(state: &AppState, transport: &impl Transport) -> Result<bool, ApiError> {
    if credentials(state).await?.is_none() {
        return Ok(false);
    }
    if state.cancel.is_cancelled() {
        return Ok(false);
    }
    let Some(claim) = claim(&state.pool).await? else {
        return Ok(false);
    };
    let Some(mut credentials) = credentials(state).await? else {
        release_unsent_claim(&state.pool, &claim).await?;
        return Ok(false);
    };
    if let Some(chat) = &claim.destination {
        let snapshot = state.configuration.snapshot().await;
        let authorized = claim.subject.as_ref().is_some_and(|subject| {
            subject["chat_id"].as_str() == Some(chat)
                && snapshot.settings["telegram_command_allowlist"]
                    .as_array()
                    .is_some_and(|entries| {
                        entries.iter().any(|entry| {
                            entry["chat_id"].as_str() == Some(chat)
                                && entry["user_id"] == subject["user_id"]
                                && entry["role"] == subject["role"]
                        })
                    })
        });
        if !authorized {
            return finish(
                &state.pool,
                &claim,
                Delivery::Failed("BOT_DESTINATION_REVOKED"),
            )
            .await;
        }
        credentials.chat = chat.clone();
    }
    let text = notification_text(&claim.payload, &credentials, claim.event);
    if text.encode_utf16().count() > 4000 {
        return finish(&state.pool, &claim, Delivery::Failed("MESSAGE_TOO_LONG")).await;
    }
    if state.cancel.is_cancelled() || !begin_dispatch(&state.pool, &claim).await? {
        release_unsent_claim(&state.pool, &claim).await?;
        return Ok(false);
    }
    let outcome = tokio::select! {
        biased;
        _=state.cancel.cancelled()=>return Ok(false),
        outcome=tokio::time::timeout(SEND_TIMEOUT,transport.send(&credentials,&text))=>outcome.unwrap_or(Delivery::Unconfirmed("PROVIDER_TIMEOUT")),
    };
    finish(&state.pool, &claim, outcome).await
}
fn notification_text(payload: &str, credentials: &Credentials, event: Uuid) -> String {
    let mut message = crate::redaction::text(payload).into_owned();
    for secret in [&credentials.token, &credentials.chat] {
        if !secret.is_empty() {
            message = message.replace(secret.as_str(), crate::redaction::MASK);
        }
    }
    format!("{message}\n[event:{event}]")
}

pub async fn enabled(state: &AppState) -> bool {
    matches!(credentials(state).await, Ok(Some(_)))
}
/// Independent from monitor cycles. A crash after provider acceptance can duplicate an event.
pub async fn run(state: AppState) {
    loop {
        if state.cancel.is_cancelled() {
            break;
        }
        if crate::alert_jobs::reconcile(&state.pool).await.is_err()
            || process_next(&state, &Telegram).await.is_err()
        {
            tracing::warn!(
                code = "ALERT_DELIVERY_STORAGE_UNAVAILABLE",
                "alert delivery deferred"
            );
        }
        tokio::select! {_=state.cancel.cancelled()=>break,_=tokio::time::sleep(Duration::from_secs(1))=>{}}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::postgres::PgPoolOptions;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    #[tokio::test]
    async fn live_provider_is_hard_disabled_in_unit_tests() {
        assert_eq!(
            Telegram
                .send(
                    &Credentials {
                        token: "never-live".into(),
                        chat: "never-live".into()
                    },
                    "never send"
                )
                .await,
            Delivery::Failed("LIVE_PROVIDER_DISABLED_IN_TESTS")
        );
    }
    #[test]
    fn provider_errors_and_retry_budgets() {
        assert_eq!(
            classify(200, &json!({"ok":true,"result":{"message_id":9}}), None),
            Delivery::Sent(Some("9".into()))
        );
        assert_eq!(
            classify(429, &json!({"parameters":{"retry_after":41}}), None),
            Delivery::Retry("PROVIDER_RATE_LIMIT", Some(41))
        );
        assert_eq!(
            classify(429, &Value::Null, Some(17)),
            Delivery::Retry("PROVIDER_RATE_LIMIT", Some(17))
        );
        assert_eq!(
            classify(503, &Value::Null, None),
            Delivery::Unconfirmed("PROVIDER_UNAVAILABLE")
        );
        assert_eq!(
            classify(401, &json!({"description":"SECRET"}), None),
            Delivery::Failed("PROVIDER_REJECTED")
        );
        assert_eq!(
            classify(302, &Value::Null, None),
            Delivery::Failed("PROVIDER_REDIRECT_REJECTED")
        );
        assert_eq!(retry_delay(2, Some(41)), 41);
        assert!((900..=903).contains(&retry_delay(9, None)));
    }
    #[test]
    fn notification_masks_provider_credentials_and_secrets_in_the_message() {
        let credentials = Credentials {
            token: "fixture-provider-token".into(),
            chat: "-9012345678".into(),
        };
        let id = Uuid::new_v4();
        let text = notification_text(
            "HTTP unavailable: password='synth pass'; fixture-provider-token -9012345678 ops@example.test",
            &credentials,
            id,
        );
        for marker in [
            "synth pass",
            &credentials.token,
            &credentials.chat,
            "ops@example.test",
        ] {
            assert!(!text.contains(marker));
        }
        assert!(text.contains("HTTP unavailable"));
        assert!(text.contains(&format!("[event:{id}]")));
    }

    #[tokio::test]
    async fn local_http_sink_checks_payload_caps_and_redirect_refusal() {
        for (response,expected) in [
            ("HTTP/1.1 200 OK\r\nContent-Length: 37\r\n\r\n{\"ok\":true,\"result\":{\"message_id\":4}}".to_owned(),Delivery::Sent(Some("4".into()))),
            ("HTTP/1.1 429 Too Many Requests\r\nRetry-After: 33\r\nContent-Length: 2\r\n\r\n{}".to_owned(),Delivery::Retry("PROVIDER_RATE_LIMIT",Some(33))),
            ("HTTP/1.1 302 Found\r\nLocation: https://example.invalid/\r\nContent-Length: 0\r\n\r\n".to_owned(),Delivery::Failed("PROVIDER_REDIRECT_REJECTED")),
            (format!("HTTP/1.1 200 OK\r\nContent-Length: 17000\r\n\r\n{}","x".repeat(17000)),Delivery::Unconfirmed("PROVIDER_RESPONSE_LIMIT")),
        ] {
            let listener=tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();let addr=listener.local_addr().unwrap();
            let server=tokio::spawn(async move{let(mut stream,_)=listener.accept().await.unwrap();let mut data=[0u8;8192];let n=stream.read(&mut data).await.unwrap();let request=String::from_utf8_lossy(&data[..n]);assert!(request.contains("chat_id"));assert!(request.contains("event:test"));let _=stream.write_all(response.as_bytes()).await;});
            let tcp=TcpStream::connect(addr).await.unwrap();
            let result=tokio::time::timeout(Duration::from_secs(2),exchange(tcp,"/mock/sendMessage","fixture-chat","message [event:test]")).await.unwrap().unwrap();
            assert_eq!(result,expected);server.await.unwrap();
        }
    }
    async fn isolated() -> (PgPool, PgPool, String) {
        let url = std::env::var("TEST_DATABASE_URL").unwrap();
        assert!(
            url::Url::parse(&url)
                .unwrap()
                .path()
                .starts_with("/phase3_")
        );
        let admin = PgPoolOptions::new()
            .max_connections(2)
            .connect(&url)
            .await
            .unwrap();
        let schema = format!("delivery_{}", Uuid::new_v4().simple());
        sqlx::query(&format!("CREATE SCHEMA {schema}"))
            .execute(&admin)
            .await
            .unwrap();
        let search = schema.clone();
        let pool = PgPoolOptions::new()
            .max_connections(5)
            .after_connect(move |conn, _| {
                let search = search.clone();
                Box::pin(async move {
                    sqlx::query("SELECT set_config('search_path',$1,false)")
                        .bind(format!("{search},public"))
                        .execute(conn)
                        .await?;
                    Ok(())
                })
            })
            .connect(&url)
            .await
            .unwrap();
        crate::database::MIGRATOR.run(&pool).await.unwrap();
        (pool, admin, schema)
    }
    async fn ready(pool: &PgPool) {
        sqlx::query(
            "UPDATE alert_delivery_clock SET next_send_at=clock_timestamp()-interval '1 second'",
        )
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "UPDATE alert_outbox SET next_attempt_at=clock_timestamp()-interval '1 second'",
        )
        .execute(pool)
        .await
        .unwrap();
    }
    #[tokio::test]
    #[ignore = "requires isolated phase3_ PostgreSQL database"]
    async fn queued_ssl_digest_uses_renewed_expiry_or_is_cancelled() {
        let (pool, admin, schema) = isolated().await;
        let domain = "renewal.example";
        let did: Uuid = sqlx::query_scalar(
            "INSERT INTO monitored_domains(domain,added_at,ssl_warn_days_override,ssl_critical_days_override)
             VALUES($1,clock_timestamp(),4,1) RETURNING domain_id",
        ).bind(domain).fetch_one(&pool).await.unwrap();
        let today: chrono::NaiveDate =
            sqlx::query_scalar("SELECT (clock_timestamp() AT TIME ZONE 'Asia/Jakarta')::date")
                .fetch_one(&pool)
                .await
                .unwrap();
        let expiry = today + chrono::Duration::days(3);
        sqlx::query("INSERT INTO monitor_domain_state(domain_id,generation,ssl_certificate_state) VALUES($1,1,$2)")
            .bind(did).bind(json!({"generation":1,"certificate":{"not_after":format!("{expiry}T12:00:00Z")}}))
            .execute(&pool).await.unwrap();
        sqlx::query(
            "INSERT INTO monitor_ssl_renewals
             (domain_id,generation,observation_seq,observed_at,previous_fingerprint,fingerprint,
              previous_not_before,previous_not_after,not_before,not_after)
             VALUES($1,1,1,clock_timestamp(),'previous','current',
                    clock_timestamp()-interval '60 days',clock_timestamp(),
                    clock_timestamp()-interval '1 day',clock_timestamp()+interval '3 days')",
        )
        .bind(did)
        .execute(&pool)
        .await
        .unwrap();
        let enqueue =
            || {
                sqlx::query_scalar::<_,i32>(
            "INSERT INTO alert_outbox(domain,domain_id,generation,event_type,payload,severity)
             VALUES($1,$2,1,'ssl_digest','old expiry','critical') RETURNING id",
        ).bind(domain).bind(did).fetch_one(&pool)
            };
        let first = enqueue().await.unwrap();
        let reminder = claim(&pool).await.unwrap().unwrap();
        assert_eq!(reminder.id, first);
        assert!(
            reminder
                .payload
                .contains(&format!("3 hari; expiry {expiry}"))
        );
        assert_eq!(
            sqlx::query_scalar::<_, String>("SELECT severity FROM alert_outbox WHERE id=$1")
                .bind(first)
                .fetch_one(&pool)
                .await
                .unwrap(),
            "high"
        );
        assert!(
            finish(&pool, &reminder, Delivery::Sent(None))
                .await
                .unwrap()
        );

        let second = enqueue().await.unwrap();
        let expiry = today + chrono::Duration::days(60);
        sqlx::query("UPDATE monitor_domain_state SET ssl_certificate_state=$2 WHERE domain_id=$1")
            .bind(did)
            .bind(json!({"generation":1,"certificate":{"not_after":format!("{expiry}T12:00:00Z")}}))
            .execute(&pool)
            .await
            .unwrap();
        ready(&pool).await;
        assert!(claim(&pool).await.unwrap().is_none());
        let state: (String, String, i32) =
            sqlx::query_as("SELECT status,terminal_reason,attempts FROM alert_outbox WHERE id=$1")
                .bind(second)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(
            state,
            ("cancelled".into(), "SSL_RENEWAL_SUPERSEDED".into(), 0)
        );
        assert_eq!(
            sqlx::query_scalar::<_, String>("SELECT status FROM alert_outbox WHERE id=$1")
                .bind(first)
                .fetch_one(&pool)
                .await
                .unwrap(),
            "sent"
        );
        pool.close().await;
        sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
            .execute(&admin)
            .await
            .unwrap();
        admin.close().await;
    }

    #[tokio::test]
    #[ignore = "requires isolated phase3_ PostgreSQL database"]
    async fn durable_sender_claim_retry_fencing_dead_letter_and_ambiguous_acceptance() {
        let (pool, admin, schema) = isolated().await;
        sqlx::query("INSERT INTO alert_outbox(domain,payload,severity,status,import_hold) VALUES('held.invalid','held','info','pending',true),('send.invalid','test event','info','pending',false)").execute(&pool).await.unwrap();
        let (a, b) = tokio::join!(claim(&pool), claim(&pool));
        let claims: Vec<_> = [a.unwrap(), b.unwrap()].into_iter().flatten().collect();
        assert_eq!(claims.len(), 1);
        let first = &claims[0];
        assert_eq!(first.attempt, 1);
        assert!(
            !finish(
                &pool,
                &Claim {
                    id: first.id,
                    destination: None,
                    subject: None,
                    owner: Uuid::new_v4(),
                    fence: first.fence,
                    attempt: 1,
                    event: first.event,
                    payload: String::new()
                },
                Delivery::Sent(None)
            )
            .await
            .unwrap()
        );
        assert!(begin_dispatch(&pool, first).await.unwrap());
        assert!(
            finish(
                &pool,
                first,
                Delivery::Retry("PROVIDER_RATE_LIMIT", Some(41))
            )
            .await
            .unwrap()
        );
        let remaining:f64=sqlx::query_scalar("SELECT EXTRACT(EPOCH FROM(next_attempt_at-clock_timestamp()))::double precision FROM alert_outbox WHERE id=$1").bind(first.id).fetch_one(&pool).await.unwrap();
        assert!(remaining > 39.0 && remaining <= 41.0);
        ready(&pool).await;
        let second = claim(&pool).await.unwrap().unwrap();
        assert_eq!(second.event, first.event);
        assert_eq!(second.attempt, 2);
        assert!(begin_dispatch(&pool, &second).await.unwrap());
        finish(&pool, &second, Delivery::Retry("TRANSPORT_ERROR", None))
            .await
            .unwrap();
        ready(&pool).await;
        let accepted = claim(&pool).await.unwrap().unwrap();
        assert_eq!(accepted.event, first.event);
        assert!(begin_dispatch(&pool, &accepted).await.unwrap());
        assert!(!begin_dispatch(&pool, &accepted).await.unwrap());
        // The provider accepted this event, then the process crashed before finish().
        ready(&pool).await;
        assert!(claim(&pool).await.unwrap().is_none());
        sqlx::query(
            "UPDATE alert_outbox SET lease_until=clock_timestamp()-interval '1 second' WHERE id=$1",
        )
        .bind(accepted.id)
        .execute(&pool)
        .await
        .unwrap();
        ready(&pool).await;
        assert!(claim(&pool).await.unwrap().is_none());
        assert!(
            !finish(&pool, &accepted, Delivery::Sent(Some("stale".into())))
                .await
                .unwrap()
        );
        let terminal: (String, String, Uuid, i32) = sqlx::query_as(
            "SELECT status,terminal_reason,event_id,attempts FROM alert_outbox WHERE id=$1",
        )
        .bind(first.id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(
            terminal,
            (
                "failed".into(),
                "DELIVERY_UNCONFIRMED".into(),
                accepted.event,
                3
            )
        );
        let history: Vec<(String, Option<String>, bool)> = sqlx::query_as(
            "SELECT status,error_code,finished_at>=started_at FROM alert_delivery_attempts WHERE outbox_id=$1 ORDER BY lease_token",
        ).bind(first.id).fetch_all(&pool).await.unwrap();
        assert_eq!(
            history,
            [
                (
                    "retry_scheduled".into(),
                    Some("PROVIDER_RATE_LIMIT".into()),
                    true
                ),
                (
                    "retry_scheduled".into(),
                    Some("TRANSPORT_ERROR".into()),
                    true
                ),
                (
                    "unconfirmed".into(),
                    Some("DELIVERY_UNCONFIRMED".into()),
                    true
                ),
            ]
        );
        sqlx::query("INSERT INTO alert_outbox(domain,payload,severity,status,attempts,import_hold) VALUES('exhaust.invalid','test','info','pending',7,false),('reject.invalid','test','info','pending',0,false)").execute(&pool).await.unwrap();
        ready(&pool).await;
        let last = claim(&pool).await.unwrap().unwrap();
        assert_eq!(last.attempt, 8);
        finish(&pool, &last, Delivery::Retry("TRANSPORT_ERROR", None))
            .await
            .unwrap();
        let reason: String =
            sqlx::query_scalar("SELECT terminal_reason FROM alert_outbox WHERE id=$1")
                .bind(last.id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(reason, "RETRY_EXHAUSTED");
        ready(&pool).await;
        let reject = claim(&pool).await.unwrap().unwrap();
        finish(&pool, &reject, Delivery::Failed("PROVIDER_REJECTED"))
            .await
            .unwrap();
        let held: i32 =
            sqlx::query_scalar("SELECT attempts FROM alert_outbox WHERE import_hold=true")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(held, 0);
        pool.close().await;
        sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
            .execute(&admin)
            .await
            .unwrap();
        admin.close().await;
    }
    struct AcceptedThenInterrupted {
        calls: std::sync::atomic::AtomicUsize,
        cancel: tokio_util::sync::CancellationToken,
    }
    impl Transport for AcceptedThenInterrupted {
        async fn send(&self, _credentials: &Credentials, text: &str) -> Delivery {
            assert!(text.contains("[event:"));
            self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            self.cancel.cancel();
            std::future::pending().await
        }
    }
    struct ReceiptSink(std::sync::atomic::AtomicUsize);
    impl Transport for ReceiptSink {
        async fn send(&self, _credentials: &Credentials, text: &str) -> Delivery {
            assert!(text.contains("[event:"));
            self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Delivery::Sent(Some("local-receipt".into()))
        }
    }
    #[tokio::test]
    #[ignore = "requires isolated phase3_ PostgreSQL database"]
    async fn telegram_summaries_schedule_by_wib_period_and_deliver_through_outbox() {
        let (pool, admin, schema) = isolated().await;
        let auth = Arc::new(
            crate::auth::AuthService::new(crate::auth::AuthOptions {
                signing_keys: std::collections::BTreeMap::from([("test".into(), vec![17; 32])]),
                active_kid: "test".into(),
                issuer: "test".into(),
                audience: "test".into(),
                argon2_enabled: false,
                ttl_seconds: 3600,
            })
            .unwrap(),
        );
        let configuration = Arc::new(
            crate::configuration::ConfigurationService::new([23; 32], "test".into()).unwrap(),
        );
        let state = AppState::new(pool.clone(), auth.clone(), configuration.clone());
        let at = |value: &str| value.parse::<chrono::DateTime<chrono::Utc>>().unwrap();
        let due = at("2026-11-27T00:00:00Z");
        assert!(!crate::daily_summary::enqueue(&state, due).await.unwrap());
        sqlx::query(
            "INSERT INTO app_config(key,value) VALUES
                ('telegram_alerts_enabled','true'),('telegram_daily_summary_enabled','true')
             ON CONFLICT(key) DO UPDATE SET value=EXCLUDED.value",
        )
        .execute(&pool)
        .await
        .unwrap();
        assert!(!crate::daily_summary::enqueue(&state, due).await.unwrap());
        for (key, secret) in [
            ("telegram_bot_token", "fixture-bot-token"),
            ("telegram_chat_id", "fixture-chat-id"),
        ] {
            sqlx::query("INSERT INTO app_config(key,value) VALUES($1,$2)")
                .bind(key)
                .bind(configuration.encrypt_secret(key, secret).unwrap())
                .execute(&pool)
                .await
                .unwrap();
        }
        assert!(
            !crate::daily_summary::enqueue(&state, at("2026-11-26T23:59:59Z"))
                .await
                .unwrap()
        );
        sqlx::query(
            "INSERT INTO monitored_domains(domain,added_at,in_use) VALUES
                ('online.example',now(),true),('offline.example',now(),true),
                ('stale.example',now(),true),('paused.example',now(),false)",
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO monitor_latest_results(domain_id,generation,history_id,checked_at,result_json)
             SELECT d.domain_id,d.generation,v.history_id,v.checked_at::timestamptz,
                jsonb_build_object('http', jsonb_build_object('online',v.online,'body','private-body'),
                    'ssl',jsonb_build_object('expiry_date',v.expiry))
             FROM (VALUES
                ('online.example',1,'2026-11-26T23:59:50Z',true,'2026-12-12'),
                ('offline.example',2,'2026-11-27T00:00:00Z',false,'2026-11-26'),
                ('stale.example',3,'2026-11-26T22:00:00Z',true,NULL)
             ) v(domain,history_id,checked_at,online,expiry)
             JOIN monitored_domains d USING(domain)",
        ).execute(&pool).await.unwrap();
        sqlx::query(
            "INSERT INTO monitor_incidents(incident_id,domain_id,domain,opening_generation,opening_seq,
                opened_at,trigger_reason,resolved,resolved_at)
             SELECT gen_random_uuid(),domain_id,domain,1,v.seq,v.opened::timestamptz,'private-reason',
                v.recovered IS NOT NULL,v.recovered::timestamptz
             FROM monitored_domains CROSS JOIN (VALUES
                (1,'2026-11-25T17:00:00Z','2026-11-26T16:59:59Z'),
                (2,'2026-11-26T17:00:00Z','2026-11-26T18:00:00Z'),
                (3,'2026-11-26T22:00:00Z',NULL)
             ) v(seq,opened,recovered) WHERE domain='offline.example'",
        ).execute(&pool).await.unwrap();
        let (first, concurrent) = tokio::join!(
            crate::daily_summary::enqueue(&state, due),
            crate::daily_summary::enqueue(&state, due)
        );
        assert_ne!(first.unwrap(), concurrent.unwrap());
        let (key, payload): (String, String) = sqlx::query_as(
            "SELECT event_key,payload FROM alert_outbox WHERE event_type='daily_summary'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(key, "appmon:daily_summary:2026-11-27");
        for line in [
            "1 online, 1 offline, 1 tanpa observasi terkini, 1 dijeda/nonaktif",
            "1 terbuka saat ini. Pada 2026-11-26 WIB: 1 baru, 1 pulih",
            "1 kedaluwarsa, 0 kritis, 1 peringatan, 0 di luar ambang, 1 belum diketahui",
            "Kesehatan AppMon: basis data merespons",
        ] {
            assert!(payload.contains(line), "{payload}");
        }
        assert!(!payload.contains(".example") && !payload.contains("private-"));

        let receipt = ReceiptSink(std::sync::atomic::AtomicUsize::new(0));
        ready(&pool).await;
        assert!(process_next(&state, &receipt).await.unwrap());
        let restarted = AppState::new(pool.clone(), auth, configuration);
        assert!(
            !crate::daily_summary::enqueue(&restarted, due)
                .await
                .unwrap()
        );
        ready(&pool).await;
        assert!(!process_next(&restarted, &receipt).await.unwrap());
        assert_eq!(receipt.0.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert!(
            crate::daily_summary::enqueue(&restarted, at("2026-11-28T06:00:00Z"))
                .await
                .unwrap()
        );
        let events: Vec<(String, String)> = sqlx::query_as(
            "SELECT event_key,status FROM alert_outbox WHERE event_type='daily_summary' ORDER BY event_key",
        ).fetch_all(&pool).await.unwrap();
        assert_eq!(
            events,
            [
                ("appmon:daily_summary:2026-11-27".into(), "sent".into()),
                ("appmon:daily_summary:2026-11-28".into(), "pending".into()),
            ]
        );
        sqlx::query(
            "INSERT INTO app_config(key,value) VALUES
                ('telegram_weekly_summary_enabled','true'),('telegram_monthly_summary_enabled','true')
             ON CONFLICT(key) DO UPDATE SET value=EXCLUDED.value",
        ).execute(&pool).await.unwrap();
        sqlx::query(
            "UPDATE app_config SET value='false' WHERE key='telegram_daily_summary_enabled'",
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO monitor_incidents(incident_id,domain_id,domain,opening_generation,opening_seq,
                opened_at,trigger_reason,resolved,resolved_at)
             SELECT gen_random_uuid(),domain_id,domain,1,v.seq,v.opened::timestamptz,'fixture',true,v.recovered::timestamptz
             FROM monitored_domains CROSS JOIN (VALUES
                (4,'2026-12-31T17:00:00Z','2027-01-01T01:00:00Z'),
                (5,'2027-01-24T16:59:59Z','2027-01-24T17:00:00Z'),
                (6,'2027-01-24T17:00:00Z','2027-01-31T16:59:59Z'),
                (7,'2027-01-31T17:00:00Z','2027-02-01T01:00:00Z')
             ) v(seq,opened,recovered) WHERE domain='online.example'",
        ).execute(&pool).await.unwrap();
        assert!(
            !crate::daily_summary::enqueue(&restarted, at("2027-01-31T23:59:59Z"))
                .await
                .unwrap()
        );
        let overlap = at("2027-02-01T00:00:00Z");
        let (first, concurrent) = tokio::join!(
            crate::daily_summary::enqueue(&state, overlap),
            crate::daily_summary::enqueue(&restarted, overlap)
        );
        assert_ne!(first.unwrap(), concurrent.unwrap());
        assert!(
            !crate::daily_summary::enqueue(&restarted, at("2027-02-02T00:00:00Z"))
                .await
                .unwrap()
        );
        let summaries: Vec<(String, String, String)> = sqlx::query_as(
            "SELECT event_type,event_key,payload FROM alert_outbox
             WHERE event_type IN ('weekly_summary','monthly_summary') ORDER BY event_type",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(summaries.len(), 2);
        for ((kind, key, text), (expected_kind, range, counts)) in summaries.iter().zip([
            (
                "monthly_summary",
                "2027-01-01 s.d. 2027-01-31",
                "3 baru dan 3 pulih",
            ),
            (
                "weekly_summary",
                "2027-01-25 s.d. 2027-01-31",
                "1 baru dan 2 pulih",
            ),
        ]) {
            assert_eq!(kind, expected_kind);
            assert_eq!(key, &format!("appmon:{kind}:2027-02-01"));
            assert!(text.contains(range) && text.contains(counts), "{text}");
            assert!(text.contains("Asia/Jakarta (WIB, UTC+07:00)"));
            assert!(text.contains("2027-02-01 07:00 WIB"));
        }
        for _ in 0..3 {
            ready(&pool).await;
            assert!(process_next(&restarted, &receipt).await.unwrap());
        }
        assert_eq!(receipt.0.load(std::sync::atomic::Ordering::SeqCst), 4);
        let sent: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM alert_outbox WHERE status='sent'
                AND event_type IN ('weekly_summary','monthly_summary')",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(sent, 2);
        pool.close().await;
        sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
            .execute(&admin)
            .await
            .unwrap();
        admin.close().await;
    }

    #[tokio::test]
    #[ignore = "requires isolated phase3_ PostgreSQL database"]
    async fn sender_restart_retries_only_before_dispatch_and_preserves_sent_receipt() {
        let (pool, admin, schema) = isolated().await;
        let auth = Arc::new(
            crate::auth::AuthService::new(crate::auth::AuthOptions {
                signing_keys: std::collections::BTreeMap::from([("test".into(), vec![17; 32])]),
                active_kid: "test".into(),
                issuer: "test".into(),
                audience: "test".into(),
                argon2_enabled: false,
                ttl_seconds: 3600,
            })
            .unwrap(),
        );
        let configuration = Arc::new(
            crate::configuration::ConfigurationService::new([23; 32], "test".into()).unwrap(),
        );
        configuration.initialize(&pool).await.unwrap();
        let state = AppState::new(pool.clone(), auth, configuration.clone());
        sqlx::query("INSERT INTO alert_outbox(domain,payload,severity,status,import_hold) VALUES('gate.invalid','message','info','pending',false)").execute(&pool).await.unwrap();
        let receipt = ReceiptSink(std::sync::atomic::AtomicUsize::new(0));
        assert!(!process_next(&state, &receipt).await.unwrap());
        assert!(!enabled(&state).await);
        sqlx::query("INSERT INTO app_config(key,value) VALUES('telegram_alerts_enabled','true') ON CONFLICT(key) DO UPDATE SET value='true'").execute(&pool).await.unwrap();
        assert!(!process_next(&state, &receipt).await.unwrap());
        for (key, secret) in [
            ("telegram_bot_token", "fixture-bot-token"),
            ("telegram_chat_id", "fixture-chat-id"),
        ] {
            sqlx::query("INSERT INTO app_config(key,value) VALUES($1,$2)")
                .bind(key)
                .bind(configuration.encrypt_secret(key, secret).unwrap())
                .execute(&pool)
                .await
                .unwrap();
        }
        assert!(enabled(&state).await);
        assert!(process_next(&state, &receipt).await.unwrap());
        assert_eq!(receipt.0.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM jobs")
                .fetch_one(&pool)
                .await
                .unwrap(),
            0
        );
        let command_job = Uuid::new_v4();
        sqlx::query("INSERT INTO alert_jobs(id,owner_id,kind,status,payload) VALUES($1,$2,'bot_command','running',$3)").bind(command_job).bind(Uuid::nil()).bind(json!({"chat_id":"revoked-chat","user_id":"revoked-user","role":"admin"})).execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO alert_outbox(domain,payload,severity,status,import_hold,alert_job_id,destination_chat_id) VALUES('revoked.invalid','reply','info','pending',false,$1,'revoked-chat')").bind(command_job).execute(&pool).await.unwrap();
        ready(&pool).await;
        assert!(process_next(&state, &receipt).await.unwrap());
        assert_eq!(receipt.0.load(std::sync::atomic::Ordering::SeqCst), 1);
        let reason: String = sqlx::query_scalar(
            "SELECT terminal_reason FROM alert_outbox WHERE domain='revoked.invalid'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(reason, "BOT_DESTINATION_REVOKED");
        sqlx::query("INSERT INTO alert_outbox(domain,payload,severity,status,import_hold) VALUES('cancel.invalid','message','info','pending',false)").execute(&pool).await.unwrap();
        ready(&pool).await;
        let provider = AcceptedThenInterrupted {
            calls: std::sync::atomic::AtomicUsize::new(0),
            cancel: state.cancel.clone(),
        };
        assert!(!process_next(&state, &provider).await.unwrap());
        assert_eq!(provider.calls.load(std::sync::atomic::Ordering::SeqCst), 1);
        let leased:bool=sqlx::query_scalar("SELECT status='pending' AND attempts=1 AND lease_owner IS NOT NULL AND lease_until>clock_timestamp() FROM alert_outbox WHERE domain='cancel.invalid'").fetch_one(&pool).await.unwrap();
        assert!(leased);
        sqlx::query("UPDATE alert_outbox SET lease_until=clock_timestamp()-interval '1 second' WHERE domain='cancel.invalid'").execute(&pool).await.unwrap();
        ready(&pool).await;
        let restarted = AppState::new(pool.clone(), state.auth.clone(), configuration);
        assert!(!process_next(&restarted, &provider).await.unwrap());
        assert_eq!(provider.calls.load(std::sync::atomic::Ordering::SeqCst), 1);
        let terminal: String = sqlx::query_scalar(
            "SELECT terminal_reason FROM alert_outbox WHERE domain='cancel.invalid'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(terminal, "DELIVERY_UNCONFIRMED");

        sqlx::query(
            "INSERT INTO alert_outbox(domain,payload) VALUES('before-dispatch.invalid','message')",
        )
        .execute(&pool)
        .await
        .unwrap();
        let interrupted = claim(&pool).await.unwrap().unwrap();
        sqlx::query(
            "UPDATE alert_outbox SET lease_until=clock_timestamp()-interval '1 second' WHERE id=$1",
        )
        .bind(interrupted.id)
        .execute(&pool)
        .await
        .unwrap();
        ready(&pool).await;
        assert!(process_next(&restarted, &receipt).await.unwrap());
        assert_eq!(receipt.0.load(std::sync::atomic::Ordering::SeqCst), 2);
        ready(&pool).await;
        assert!(!process_next(&restarted, &receipt).await.unwrap());
        let persisted: (Uuid, String) =
            sqlx::query_as("SELECT event_id,status FROM alert_outbox WHERE id=$1")
                .bind(interrupted.id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(persisted, (interrupted.event, "sent".into()));
        let attempts: Vec<String> = sqlx::query_scalar(
            "SELECT status FROM alert_delivery_attempts WHERE outbox_id=$1 ORDER BY lease_token",
        )
        .bind(interrupted.id)
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(attempts, ["sent"]);
        pool.close().await;
        sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
            .execute(&admin)
            .await
            .unwrap();
        admin.close().await;
    }

    #[tokio::test]
    #[ignore = "requires isolated phase3_ PostgreSQL database"]
    async fn downtime_reminders_send_periodically_and_stop_at_recovery() {
        use crate::incident_reminders::enqueue_due;
        use chrono::{TimeDelta, Utc};
        let (pool, admin, schema) = isolated().await;
        let opened = Utc::now() - TimeDelta::hours(6);
        let did: Uuid = sqlx::query_scalar(
            "INSERT INTO monitored_domains(domain,added_at) VALUES('long-down.example',$1) RETURNING domain_id",
        ).bind(opened).fetch_one(&pool).await.unwrap();
        let incident: Uuid = sqlx::query_scalar(
            "INSERT INTO monitor_incidents(incident_id,domain_id,domain,opening_generation,opening_seq,opened_at,trigger_reason)
             VALUES(gen_random_uuid(),$1,'long-down.example',1,1,$2,'HTTP unavailable') RETURNING incident_id",
        ).bind(did).bind(opened).fetch_one(&pool).await.unwrap();
        assert_eq!(
            enqueue_due(&pool, Some(opened + TimeDelta::minutes(59)))
                .await
                .unwrap(),
            0
        );
        let due = opened + TimeDelta::hours(1);
        let (a, b) = tokio::join!(enqueue_due(&pool, Some(due)), enqueue_due(&pool, Some(due)));
        assert_eq!(a.unwrap() + b.unwrap(), 1);

        let delayed = opened + TimeDelta::hours(4);
        assert_eq!(enqueue_due(&pool, Some(delayed)).await.unwrap(), 0);
        ready(&pool).await;
        let first = claim(&pool).await.unwrap().unwrap();
        assert!(first.payload.contains("long-down.example"));
        let receipt = ReceiptSink(std::sync::atomic::AtomicUsize::new(0));
        let credentials = Credentials {
            token: "fixture-token".into(),
            chat: "fixture-chat".into(),
        };
        assert!(begin_dispatch(&pool, &first).await.unwrap());
        let text = notification_text(&first.payload, &credentials, first.event);
        assert!(
            finish(&pool, &first, receipt.send(&credentials, &text).await)
                .await
                .unwrap()
        );

        assert_eq!(enqueue_due(&pool, Some(delayed)).await.unwrap(), 1);
        assert_eq!(enqueue_due(&pool, Some(delayed)).await.unwrap(), 0);
        ready(&pool).await;
        let second = claim(&pool).await.unwrap().unwrap();
        assert_ne!(first.event, second.event);
        sqlx::query(
            "UPDATE monitor_incidents SET resolved=true,resolved_at=$2 WHERE incident_id=$1",
        )
        .bind(incident)
        .bind(delayed)
        .execute(&pool)
        .await
        .unwrap();
        assert!(!begin_dispatch(&pool, &second).await.unwrap());
        ready(&pool).await;
        assert!(claim(&pool).await.unwrap().is_none());
        assert_eq!(
            enqueue_due(&pool, Some(delayed + TimeDelta::hours(1)))
                .await
                .unwrap(),
            0
        );
        assert_eq!(receipt.0.load(std::sync::atomic::Ordering::SeqCst), 1);
        let states: Vec<(String, Option<String>)> = sqlx::query_as(
            "SELECT status,terminal_reason FROM alert_outbox WHERE reminder_incident_id=$1 ORDER BY id",
        ).bind(incident).fetch_all(&pool).await.unwrap();
        assert_eq!(
            states,
            [
                ("sent".into(), None),
                ("cancelled".into(), Some("INCIDENT_RECOVERED".into()))
            ]
        );

        pool.close().await;
        sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
            .execute(&admin)
            .await
            .unwrap();
        admin.close().await;
    }

    #[tokio::test]
    #[ignore = "requires isolated phase3_ PostgreSQL database"]
    async fn correlated_outages_group_once_with_links_that_survive_retry_and_redaction() {
        let (pool, admin, schema) = isolated().await;
        sqlx::query("INSERT INTO app_config(key,value) VALUES('incident_link_base_url',$1)")
            .bind(json!("https://monitor.example").to_string())
            .execute(&pool)
            .await
            .unwrap();
        let start = chrono::Utc::now() - chrono::TimeDelta::minutes(5);
        let mut rows = Vec::new();
        for (domain, delay, status, severity) in [
            ("leader.example", 0, 503, "medium"),
            ("peer.example", 10, 503, "critical"),
            ("noise.example", 20, 404, "high"),
            ("late.example", 91, 503, "medium"),
        ] {
            let at = start + chrono::TimeDelta::seconds(delay);
            let did: Uuid = sqlx::query_scalar(
                "INSERT INTO monitored_domains(domain,added_at) VALUES($1,$2) RETURNING domain_id",
            )
            .bind(domain)
            .bind(at)
            .fetch_one(&pool)
            .await
            .unwrap();
            let incident: Uuid = sqlx::query_scalar(
                "INSERT INTO monitor_incidents(incident_id,domain_id,domain,opening_generation,opening_seq,opened_at,
                    trigger_reason,first_failure_evidence,first_failure_evidence_expires_at,opening_service_type)
                 VALUES(gen_random_uuid(),$1,$2,1,1,$3,'HTTP unavailable',$4,now()+interval '1 day','payments')
                 RETURNING incident_id",
            ).bind(did).bind(domain).bind(at).bind(json!({"http_status_code":status}))
                .fetch_one(&pool).await.unwrap();
            let id: i32 = sqlx::query_scalar(
                "INSERT INTO alert_outbox(domain_id,domain,event_type,payload,severity,transition_incident_id,source_observed_at,next_attempt_at)
                 VALUES($1,$2,'offline',$2,$3,$4,$5,$5+interval '90 seconds') RETURNING id",
            ).bind(did).bind(domain).bind(severity).bind(incident).bind(at).fetch_one(&pool).await.unwrap();
            rows.push((id, incident, domain));
        }
        let recovery: i32 = sqlx::query_scalar(
            "INSERT INTO alert_outbox(domain,event_type,payload) VALUES('different.example','recovery','Recovery') RETURNING id",
        ).fetch_one(&pool).await.unwrap();

        let leader = claim(&pool).await.unwrap().unwrap();
        assert_eq!(leader.id, rows[0].0);
        let credentials = Credentials {
            token: "fixture-token".into(),
            chat: "fixture-chat".into(),
        };
        let message = notification_text(&leader.payload, &credentials, leader.event);
        for (_, incident, domain) in &rows[..2] {
            assert!(message.contains(&format!(
                "{domain} — https://monitor.example/incidents/{incident}"
            )));
        }
        for (_, _, domain) in &rows[2..] {
            assert!(!message.contains(domain));
        }
        let states: Vec<(String, Option<i32>)> =
            sqlx::query_as("SELECT status,grouped_into_outbox_id FROM alert_outbox ORDER BY id")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(
            states,
            [
                ("pending".into(), None),
                ("grouped".into(), Some(leader.id)),
                ("pending".into(), None),
                ("pending".into(), None),
                ("pending".into(), None)
            ]
        );
        let highest: String = sqlx::query_scalar("SELECT severity FROM alert_outbox WHERE id=$1")
            .bind(leader.id)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(highest, "critical");

        assert!(begin_dispatch(&pool, &leader).await.unwrap());
        assert!(
            finish(
                &pool,
                &leader,
                Delivery::Retry("PROVIDER_RATE_LIMIT", Some(1))
            )
            .await
            .unwrap()
        );
        sqlx::query("UPDATE alert_delivery_clock SET next_send_at=now()-interval '1 second'")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("UPDATE alert_outbox SET next_attempt_at=now()-interval '1 day' WHERE id=$1")
            .bind(leader.id)
            .execute(&pool)
            .await
            .unwrap();
        let retry = claim(&pool).await.unwrap().unwrap();
        assert_eq!(
            (retry.id, retry.event, &retry.payload),
            (leader.id, leader.event, &leader.payload)
        );
        assert!(begin_dispatch(&pool, &retry).await.unwrap());
        assert!(
            finish(
                &pool,
                &retry,
                Delivery::Sent(Some("fixture-receipt".into()))
            )
            .await
            .unwrap()
        );
        let pending_recovery: String =
            sqlx::query_scalar("SELECT status FROM alert_outbox WHERE id=$1")
                .bind(recovery)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(pending_recovery, "pending");

        pool.close().await;
        sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
            .execute(&admin)
            .await
            .unwrap();
        admin.close().await;
    }

    #[tokio::test]
    #[ignore = "requires isolated phase3_ PostgreSQL database"]
    async fn scheduled_maintenance_holds_alerts_and_summarizes_once_after_ending() {
        let (pool, admin, schema) = isolated().await;
        let did: Uuid = sqlx::query_scalar(
            "INSERT INTO monitored_domains(domain,added_at) VALUES('maintenance.example',now()) RETURNING domain_id",
        ).fetch_one(&pool).await.unwrap();
        let schedule: Uuid = sqlx::query_scalar(
            "INSERT INTO monitor_maintenance_schedules(id,scope,target,reason,mute,exclude_sla,recurrence,created_by)
             VALUES(gen_random_uuid(),'domain','maintenance.example','Fixture',true,false,'once','fixture') RETURNING id",
        ).fetch_one(&pool).await.unwrap();
        sqlx::query("INSERT INTO monitor_maintenance_targets(schedule_id,domain_id) VALUES($1,$2)")
            .bind(schedule)
            .bind(did)
            .execute(&pool)
            .await
            .unwrap();
        let window: i64 = sqlx::query_scalar(
            "INSERT INTO monitor_maintenance_windows(schedule_id,starts_at,ends_at)
             VALUES($1,now()-interval '2 minutes',now()+interval '2 minutes') RETURNING id",
        )
        .bind(schedule)
        .fetch_one(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO check_history(domain,domain_id,checked_at,http_online)
             VALUES('maintenance.example',$1,now()-interval '30 seconds',false)",
        )
        .bind(did)
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO monitor_incidents(incident_id,domain_id,domain,opening_generation,opening_seq,opened_at,trigger_reason)
             VALUES(gen_random_uuid(),$1,'maintenance.example',1,1,now()-interval '30 seconds','HTTP unavailable')",
        ).bind(did).execute(&pool).await.unwrap();
        let outbox: i32 = sqlx::query_scalar(
            "INSERT INTO alert_outbox(domain,domain_id,event_type,payload) VALUES('maintenance.example',$1,'offline','message') RETURNING id",
        ).bind(did).fetch_one(&pool).await.unwrap();
        assert!(claim(&pool).await.unwrap().is_none());
        assert_eq!(crate::maintenance::summarize_ended(&pool).await.unwrap(), 0);
        sqlx::query(
            "UPDATE monitor_maintenance_windows SET ends_at=now()-interval '1 second' WHERE id=$1",
        )
        .bind(window)
        .execute(&pool)
        .await
        .unwrap();

        let (a, b) = tokio::join!(
            crate::maintenance::summarize_ended(&pool),
            crate::maintenance::summarize_ended(&pool)
        );
        assert_eq!(a.unwrap() + b.unwrap(), 1);
        let summary: Value =
            sqlx::query_scalar("SELECT summary FROM monitor_maintenance_windows WHERE id=$1")
                .bind(window)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(
            summary,
            json!({"online":0,"offline":1,"unknown":0,"open_incidents_at_end":1})
        );
        assert_eq!(claim(&pool).await.unwrap().unwrap().id, outbox);

        pool.close().await;
        sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
            .execute(&admin)
            .await
            .unwrap();
        admin.close().await;
    }
}
