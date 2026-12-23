use crate::error::ApiError;
use chrono::{DateTime, TimeDelta, Utc};
use sqlx::{Postgres, Transaction};
use url::Url;
use uuid::Uuid;

pub(crate) const WINDOW_SECONDS: i32 = 90;

pub(crate) fn origin(value: &str) -> Option<Url> {
    let url = Url::parse(value).ok()?;
    (value.len() <= 255
        && matches!(url.scheme(), "http" | "https")
        && url.host_str().is_some()
        && url.username().is_empty()
        && url.password().is_none()
        && url.path() == "/"
        && url.query().is_none()
        && url.fragment().is_none())
    .then_some(url)
}

pub(crate) async fn group(
    tx: &mut Transaction<'_, Postgres>,
    id: i32,
    incident_id: Uuid,
    domain: &str,
    observed_at: DateTime<Utc>,
    severity: &str,
) -> Result<Option<(String, &'static str)>, ApiError> {
    let configured: Option<String> = sqlx::query_scalar(
        "SELECT value::jsonb #>> '{}' FROM app_config WHERE key='incident_link_base_url'",
    )
    .fetch_optional(&mut **tx)
    .await
    .map_err(ApiError::storage_from)?;
    let Some(base) = configured.as_deref().and_then(origin) else {
        return Ok(None);
    };
    // The sender holds its delivery clock lock. Only untouched outage rows can join this message.
    let candidates: Vec<(i32, Uuid, String, String)> = sqlx::query_as(
        "SELECT id,transition_incident_id,domain,severity FROM alert_outbox
         WHERE id<>$1 AND transition_incident_id IS NOT NULL AND event_type='offline'
            AND status='pending' AND NOT import_hold AND lease_token=0 AND dispatch_started_at IS NULL
            AND source_observed_at BETWEEN $2 AND $3
            AND NOT maintenance_mutes(domain_id,statement_timestamp())
         ORDER BY source_observed_at,id LIMIT 100 FOR UPDATE SKIP LOCKED",
    )
    .bind(id).bind(observed_at-TimeDelta::seconds(i64::from(WINDOW_SECONDS)))
    .bind(observed_at+TimeDelta::seconds(i64::from(WINDOW_SECONDS)))
    .fetch_all(&mut **tx).await.map_err(ApiError::storage_from)?;
    if candidates.is_empty() {
        return Ok(None);
    }
    let ids: Vec<_> = candidates
        .iter()
        .map(|(_, incident, _, _)| *incident)
        .collect();
    let matches = crate::incident_correlation::grouped_matches(tx, incident_id, &ids).await?;
    if matches.is_empty() {
        return Ok(None);
    }

    let mut selected = Vec::new();
    let mut payload = "Indikasi gangguan terkait\n".to_owned();
    let mut highest = severity_rank(severity);
    append_link(&mut payload, &base, domain, incident_id);
    for (row, incident, domain, severity) in candidates {
        if !matches.contains(&incident) {
            continue;
        }
        let mut line = String::new();
        append_link(&mut line, &base, &domain, incident);
        // Leave room for the sender's event identifier.
        if payload.encode_utf16().count() + line.encode_utf16().count() > 3900 {
            break;
        }
        selected.push(row);
        highest = highest.max(severity_rank(&severity));
        payload.push_str(&line);
    }
    if selected.is_empty() {
        return Ok(None);
    }
    sqlx::query(
        "UPDATE alert_outbox SET status='grouped',grouped_into_outbox_id=$1
         WHERE id=ANY($2)",
    )
    .bind(id)
    .bind(selected)
    .execute(&mut **tx)
    .await
    .map_err(ApiError::storage_from)?;
    Ok(Some((
        payload,
        ["low", "medium", "high", "critical"][highest],
    )))
}

fn severity_rank(severity: &str) -> usize {
    match severity {
        "critical" => 3,
        "high" => 2,
        "medium" => 1,
        _ => 0,
    }
}

fn append_link(payload: &mut String, base: &Url, domain: &str, incident: Uuid) {
    let mut link = base.clone();
    link.set_path(&format!("/incidents/{incident}"));
    payload.push_str(&format!("• {domain} — {link}\n"));
}
