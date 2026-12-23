use crate::{app::AppState, auth::Principal, error::ApiError};
use axum::{
    Json,
    extract::{Path, State},
    http::header,
};
use chrono::{DateTime, TimeDelta, Utc};
use serde_json::{Value, json};

use std::{cmp::Reverse, net::IpAddr};
use uuid::Uuid;

const WINDOW_MINUTES: i64 = 15;
const CANDIDATE_LIMIT: i64 = 1000;
const RESULT_LIMIT: usize = 20;

#[derive(sqlx::FromRow)]
struct Incident {
    incident_id: Uuid,
    domain_id: Uuid,
    domain: String,
    started_at: DateTime<Utc>,
    opening_service_type: Option<String>,
    signal: Option<Value>,
}

const SIGNAL_COLUMNS: &str =
    "incident_id,domain_id,domain,COALESCE(first_failed_at,opened_at) AS started_at,opening_service_type,
     CASE WHEN first_failure_evidence_expires_at>statement_timestamp() THEN jsonb_build_object(
        'error_code',first_failure_evidence->'error_code',
        'failure_kind',first_failure_evidence->'failure_kind',
        'failure_stage',first_failure_evidence->'failure_stage',
        'status',first_failure_evidence->'http_status_code',
        'ip',first_failure_evidence->'resolved_ip'
     ) END AS signal";

#[derive(Default)]
struct Signals<'a> {
    error: Option<&'a str>,
    kind: Option<&'a str>,
    status: Option<u64>,
    ip: Option<IpAddr>,
    category: Option<&'a str>,
}

impl Incident {
    fn signals(&self) -> Signals<'_> {
        let raw = self.signal.as_ref().unwrap_or(&Value::Null);
        let kind = raw["failure_kind"]
            .as_str()
            .filter(|kind| {
                *kind != "unavailable" && crate::incident_severity::FAILURE_KINDS.contains(kind)
            })
            .or_else(|| match raw["failure_stage"].as_str() {
                Some("dns") => Some("dns"),
                Some("connect") => Some("connection"),
                Some("tls") => Some("tls"),
                Some("policy") => Some("policy"),
                Some("deadline") => Some("timeout"),
                Some("body") => Some("response_body"),
                _ => None,
            });
        Signals {
            error: crate::incident_evidence::error_code(&raw["error_code"]),
            kind,
            status: raw["status"]
                .as_u64()
                .filter(|code| (100..=599).contains(code)),
            ip: raw["ip"]
                .as_str()
                .and_then(|ip| ip.parse::<IpAddr>().ok())
                .map(|ip| ip.to_canonical()),
            category: self
                .opening_service_type
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty()),
        }
    }
}

fn matches(target: &Signals<'_>, peer: &Signals<'_>) -> Vec<Value> {
    let mut reasons = Vec::new();
    if let Some(code) = target.error.filter(|code| Some(*code) == peer.error) {
        reasons.push(json!({"kind":"error_code","value":code}));
    } else if let Some(kind) = target.kind.filter(|kind| Some(*kind) == peer.kind) {
        reasons.push(json!({"kind":"failure_kind","value":kind}));
    }
    if let Some(status) = target.status.filter(|status| Some(*status) == peer.status) {
        reasons.push(json!({"kind":"http_status","value":status}));
    }
    if target.ip.is_some() && target.ip == peer.ip {
        reasons.push(json!({"kind":"observed_ip"}));
    }
    if let (Some(category), Some(peer_category)) = (target.category, peer.category)
        && category.to_lowercase() == peer_category.to_lowercase()
    {
        reasons.push(json!({"kind":"category","value":crate::redaction::text(category)}));
    }
    reasons
}

pub(crate) async fn grouped_matches(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    leader: Uuid,
    ids: &[Uuid],
) -> Result<Vec<Uuid>, ApiError> {
    let rows = sqlx::query_as::<_, Incident>(&format!(
        "SELECT {SIGNAL_COLUMNS} FROM monitor_incidents
         WHERE NOT resolved AND (incident_id=$1 OR incident_id=ANY($2)) ORDER BY started_at,incident_id"
    ))
    .bind(leader).bind(ids).fetch_all(&mut **tx).await.map_err(ApiError::storage_from)?;
    let Some(target) = rows.iter().find(|row| row.incident_id == leader) else {
        return Ok(Vec::new());
    };
    let mut domains = std::collections::HashSet::from([target.domain_id]);
    let signals = target.signals();
    let window = TimeDelta::minutes(WINDOW_MINUTES);
    Ok(rows
        .iter()
        .filter(|row| {
            (row.started_at - target.started_at).abs() <= window
                && matches(&signals, &row.signals()).len() >= 2
                && domains.insert(row.domain_id)
        })
        .map(|row| row.incident_id)
        .collect())
}

pub(crate) async fn list(
    State(state): State<AppState>,
    _principal: Principal,
    Path(incident_id): Path<Uuid>,
) -> Result<([(header::HeaderName, &'static str); 1], Json<Value>), ApiError> {
    let mut tx = state.pool.begin().await.map_err(ApiError::storage_from)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *tx)
        .await
        .map_err(ApiError::storage_from)?;
    let target = sqlx::query_as::<_, Incident>(&format!(
        "SELECT {SIGNAL_COLUMNS} FROM monitor_incidents WHERE incident_id=$1"
    ))
    .bind(incident_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(ApiError::storage_from)?
    .ok_or_else(ApiError::not_found)?;
    let window = TimeDelta::minutes(WINDOW_MINUTES);
    let peers = sqlx::query_as::<_, Incident>(&format!(
        "SELECT {SIGNAL_COLUMNS} FROM monitor_incidents
         WHERE domain_id<>$1 AND COALESCE(first_failed_at,opened_at) BETWEEN $2 AND $3
         ORDER BY ABS(EXTRACT(EPOCH FROM COALESCE(first_failed_at,opened_at)-$4::timestamptz)),incident_id
         LIMIT $5"
    )).bind(target.domain_id).bind(target.started_at-window).bind(target.started_at+window)
        .bind(target.started_at).bind(CANDIDATE_LIMIT+1)
        .fetch_all(&mut *tx).await.map_err(ApiError::storage_from)?;
    tx.commit().await.map_err(ApiError::storage_from)?;

    let signals = target.signals();
    let mut related: Vec<_> = peers.iter().take(CANDIDATE_LIMIT as usize).filter_map(|peer| {
        let mut reasons = matches(&signals, &peer.signals());
        if reasons.len() < 2 {
            return None;
        }
        let delta = (peer.started_at-target.started_at).num_milliseconds().unsigned_abs();
        let strength = reasons.len();
        reasons.insert(0, json!({"kind":"time","seconds":delta as f64 / 1000.0}));
        Some(((Reverse(strength), delta, peer.incident_id), json!({
            "incident_id":peer.incident_id,"domain":peer.domain,"started_at":peer.started_at,"reasons":reasons,
        })))
    }).collect();
    related.sort_unstable_by_key(|(key, _)| *key);
    let truncated = peers.len() > CANDIDATE_LIMIT as usize || related.len() > RESULT_LIMIT;
    let candidates: Vec<_> = related
        .into_iter()
        .take(RESULT_LIMIT)
        .map(|(_, peer)| peer)
        .collect();
    Ok((
        [(header::CACHE_CONTROL, "no-store")],
        Json(json!({
            "incident_id":incident_id,"window_minutes":WINDOW_MINUTES,"truncated":truncated,
            "candidates":candidates,
        })),
    ))
}
