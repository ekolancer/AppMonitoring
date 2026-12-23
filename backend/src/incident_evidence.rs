use crate::{app::AppState, error::ApiError};
use chrono::{DateTime, NaiveDate, Utc};
use serde_json::{Value, json};
use sqlx::PgPool;
use std::{net::IpAddr, time::Duration};

pub(crate) const RETENTION: chrono::TimeDelta = chrono::TimeDelta::days(30);

fn allowed<'a>(value: &'a Value, values: &[&str]) -> Option<&'a str> {
    value.as_str().filter(|value| values.contains(value))
}

pub(crate) fn error_code(value: &Value) -> Option<&str> {
    allowed(
        value,
        &[
            "BODY_LIMIT_OR_ENCODING",
            "BODY_READ_FAILED",
            "BODY_TIMEOUT",
            "BODY_TOO_LARGE",
            "CANCELLED",
            "CONNECT_FAILED",
            "CONNECT_TIMEOUT",
            "DEADLINE_EXCEEDED",
            "DNS_FAILED",
            "DNS_TIMEOUT",
            "ENDPOINT_BUDGET_EXHAUSTED",
            "ENDPOINT_TIMEOUT",
            "HEADER_LIMIT_OR_PROTOCOL",
            "HEADER_TIMEOUT",
            "HTTPS_DOWNGRADE_DENIED",
            "HTTP_PROTOCOL_ERROR",
            "HTTP_STATUS_UNEXPECTED",
            "INVALID_REDIRECT",
            "INVALID_TARGET",
            "JSON_BODY_INCOMPLETE",
            "JSON_BODY_LIMIT",
            "JSON_CONTENT_TYPE",
            "JSON_FIELD_MISSING",
            "JSON_INVALID",
            "JSON_UNSUPPORTED_ENCODING",
            "JSON_VALUE_MISMATCH",
            "PRIMARY_CHECK_INCOMPLETE",
            "REDIRECT_LIMIT",
            "REDIRECT_LOOP",
            "TARGET_NOT_ALLOWED",
            "TLS_DIAGNOSTIC_FAILED",
            "TLS_TIMEOUT",
            "TLS_VERIFICATION_FAILED",
            "UNSUPPORTED_ENCODING",
        ],
    )
}

pub(crate) fn capture(
    result: &Value,
    headers: Option<&Value>,
    checked_at: DateTime<Utc>,
    config_revision: i64,
) -> Value {
    let http = &result["http"];
    let tls = &result["ssl"];
    let evidence = &result["evidence"];
    let timings = &evidence["timings_ms"];
    let redirect_chain: Vec<_> = http["redirect_chain"]
        .as_array()
        .into_iter()
        .flatten()
        .take(crate::network::MAX_REDIRECTS)
        .filter_map(Value::as_str)
        .map(crate::redaction::origin)
        .collect();
    let endpoints: Vec<_> = result["endpoints"]
        .as_array()
        .into_iter()
        .flatten()
        .take(crate::monitoring_endpoints::MAX_PER_DOMAIN)
        .map(|endpoint| {
            json!({
                "required": endpoint["required"].as_bool(),
                "status_code": endpoint["status_code"].as_u64(),
                "status": allowed(&endpoint["status"], &["passed", "failed", "skipped"]),
                "json_checked": endpoint["json_checked"].as_bool(),
                "error_code": error_code(&endpoint["error"]),
            })
        })
        .collect();
    json!({
        "observed_at": checked_at,
        "observation_seq": result["observation_seq"].as_u64(),
        "config_revision": config_revision,
        "http_status_code": http["status_code"].as_u64(),
        "resolved_ip": http["resolved_ip"].as_str().or_else(|| evidence["approved_ip"].as_str())
            .and_then(|ip| ip.parse::<IpAddr>().ok()),
        "duration_ms": {
            "dns": timings["dns_ms"].as_f64(), "tcp": timings["tcp_ms"].as_f64(),
            "tls": timings["tls_ms"].as_f64(), "ttfb": timings["ttfb_ms"].as_f64(),
            "download": timings["download_ms"].as_f64(),
            "total": evidence["total_duration_ms"].as_f64(),
        },
        "tls": {
            "valid": tls["valid"].as_bool(), "verified": tls["verified"].as_bool(),
            "expiry_date": tls["expiry_date"].as_str().and_then(|date| NaiveDate::parse_from_str(date, "%Y-%m-%d").ok()),
            "version": allowed(&tls["tls_version"], &["TLS 1.0", "TLS 1.1", "TLS 1.2", "TLS 1.3", "TLSv1.0", "TLSv1.1", "TLSv1.2", "TLSv1.3"]),
            "error_code": error_code(&evidence["ssl_error_code"]),
        },
        "redirect": {
            "count": http["redirect_count"].as_u64(), "origins": redirect_chain,
            "final_origin": http["final_url"].as_str().map(crate::redaction::origin),
        },
        "response_size": {
            "actual_bytes": http["response_size_actual_bytes"].as_u64(),
            "read_bytes": http["response_size_read_bytes"].as_u64(),
            "truncated": evidence["body_truncated"].as_bool(),
        },
        "headers": headers.map(crate::http_header_changes::evidence_headers),
        "validation": {
            "status_mismatch": http["status_mismatch"].as_bool(),
            "required_keyword": allowed(&http["keyword_validation"], &["matched", "missing", "incomplete"]),
            "forbidden_keyword": allowed(&http["forbidden_keyword_validation"], &["clear", "detected", "incomplete"]),
            "title": allowed(&http["title_validation"], &["matched", "mismatch", "incomplete"]),
            "final_url": allowed(&http["final_url_validation"], &["matched", "mismatch", "incomplete"]),
            "response_size": allowed(&http["response_size_validation"], &["matched", "above_maximum", "below_minimum", "incomplete"]),
            "required_endpoint_failed": http["required_endpoint_failed"].as_bool(),
            "endpoints": endpoints,
        },
        "failure_kind": crate::incident_severity::failure_kind(result),
        "failure_stage": allowed(&evidence["failure_stage"], &["dns", "connect", "tls", "body", "policy", "deadline", "http"]),
        "error_code": error_code(&evidence["error_code"]).or_else(|| error_code(&http["error"])),
    })
}

pub(crate) async fn purge_expired(pool: &PgPool) -> Result<(), ApiError> {
    for statement in [
        "UPDATE alert_state SET first_failure_evidence=NULL, first_failure_evidence_expires_at=NULL
         WHERE domain IN (SELECT domain FROM alert_state WHERE first_failure_evidence IS NOT NULL
             AND first_failure_evidence_expires_at<=statement_timestamp()
             ORDER BY first_failure_evidence_expires_at LIMIT 500 FOR UPDATE SKIP LOCKED)",
        "UPDATE monitor_incidents SET first_failure_evidence=NULL, first_failure_evidence_expires_at=NULL
         WHERE incident_id IN (SELECT incident_id FROM monitor_incidents WHERE first_failure_evidence IS NOT NULL
             AND first_failure_evidence_expires_at<=statement_timestamp()
             ORDER BY first_failure_evidence_expires_at LIMIT 500 FOR UPDATE SKIP LOCKED)",
    ] {
        sqlx::query(statement).execute(pool).await.map_err(ApiError::storage_from)?;
    }
    Ok(())
}

pub(crate) async fn run_retention(state: &AppState) {
    let mut tick = tokio::time::interval(Duration::from_secs(60));
    loop {
        tokio::select! {
            _ = state.cancel.cancelled() => return,
            _ = tick.tick() => {}
        }
        tokio::select! {
            _ = state.cancel.cancelled() => return,
            result = purge_expired(&state.pool) => {
                if let Err(error) = result {
                    tracing::warn!(code = error.code, "Incident evidence cleanup failed");
                }
            }
        }
    }
}
