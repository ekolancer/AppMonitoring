use crate::{app::AppState, audit, auth::Principal, error::ApiError};
use axum::http::{HeaderMap, StatusCode};
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    response::Response,
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use sqlx::{PgConnection, Row};
use std::{collections::BTreeSet, net::IpAddr};

pub fn canonicalize(raw: &str) -> Result<String, ApiError> {
    if raw.is_empty()
        || raw.len() > 2048
        || raw.chars().any(char::is_control)
        || raw.contains(['\\', '%', '@', '?', '#', '*'])
    {
        return Err(ApiError::validation());
    }
    let raw = raw.trim();
    let plain = raw
        .strip_prefix('[')
        .and_then(|v| v.strip_suffix(']'))
        .unwrap_or(raw);
    if let Ok(ip) = plain.parse::<IpAddr>() {
        return Ok(normalize_ip(ip));
    }
    let address = if raw.contains("://") {
        raw.to_string()
    } else {
        format!("https://{raw}")
    };
    let parsed = url::Url::parse(&address).map_err(|_| ApiError::validation())?;
    if !["http", "https"].contains(&parsed.scheme())
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
        || !["", "/"].contains(&parsed.path())
    {
        return Err(ApiError::validation());
    }
    let authority = address
        .split("://")
        .nth(1)
        .unwrap_or_default()
        .split('/')
        .next()
        .unwrap_or_default();
    if (authority.starts_with('[') && !authority.ends_with(']'))
        || (!authority.starts_with('[') && authority.contains(':'))
    {
        return Err(ApiError::validation());
    }
    let host = match parsed.host().ok_or_else(ApiError::validation)? {
        url::Host::Ipv4(ip) => normalize_ip(ip.into()),
        url::Host::Ipv6(ip) => normalize_ip(ip.into()),
        url::Host::Domain(host) => host.trim_end_matches('.').to_ascii_lowercase(),
    };
    if host.is_empty() || host.len() > 253 {
        return Err(ApiError::validation());
    }
    if host.parse::<IpAddr>().is_err()
        && host.split('.').any(|label| {
            label.is_empty()
                || label.len() > 63
                || label.starts_with('-')
                || label.ends_with('-')
                || !label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
    {
        return Err(ApiError::validation());
    }
    Ok(host)
}
fn normalize_ip(ip: IpAddr) -> String {
    match ip {
        IpAddr::V6(ip) => ip
            .to_ipv4_mapped()
            .map(|v| v.to_string())
            .unwrap_or_else(|| ip.to_string()),
        IpAddr::V4(ip) => ip.to_string(),
    }
}
fn view(mut value: Value) -> Value {
    if let Some(object) = value.as_object_mut() {
        object.remove("retired_at");
        if let Some(timestamp) = object
            .get("added_at")
            .and_then(Value::as_str)
            .and_then(|value| chrono::DateTime::parse_from_rfc3339(value).ok())
        {
            object.insert(
                "added_at".into(),
                json!(
                    timestamp
                        .with_timezone(&chrono::Utc)
                        .to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true)
                ),
            );
        }
        if object.get("tags").is_some_and(Value::is_null) {
            object.insert("tags".into(), json!(""));
        }
    }
    value
}
async fn list(
    State(state): State<AppState>,
    principal: Principal,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let rows = sqlx::query_scalar::<_, Value>(
        "SELECT jsonb_build_object('favorite', f.user_id IS NOT NULL) || to_jsonb(d) || (to_jsonb(c) - 'domain_id') || (SELECT jsonb_build_object('metadata_revision',metadata_revision,'monitoring_endpoints',monitoring_endpoints,'min_response_size_bytes',min_response_size_bytes,'max_response_size_bytes',max_response_size_bytes,'operational_note',operational_note,'operational_note_updated_at',operational_note_updated_at,'operational_note_updated_by',operational_note_updated_by,'http_title_tracking',http_title_tracking,'stable_html_selectors',stable_html_selectors) FROM monitored_domains WHERE domain_id=d.domain_id) FROM monitor_domain_metadata d JOIN monitor_domain_criticality c USING(domain_id)
         LEFT JOIN monitor_domain_favorites f ON f.domain_id=d.domain_id AND f.user_id=$1
         WHERE retired_at IS NULL AND managed=true ORDER BY domain LIMIT 1001",
    )
    .bind(principal.user_id)
    .fetch_all(&state.pool)
    .await
    .map_err(ApiError::storage_from)?;
    if rows.len() > 1000 {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "RESULT_SET_TOO_LARGE",
            "Domain list exceeds the configured response limit",
        ));
    }
    let value = rows.into_iter().map(view).collect::<Vec<_>>();
    crate::metadata_cache::json(&headers, state.instance_epoch, "monitor/domains", &value)
}
async fn detail(
    State(state): State<AppState>,
    _principal: Principal,
    Path(raw): Path<String>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let host = canonicalize(&raw)?;
    let row = sqlx::query_scalar::<_, Value>(
        "SELECT to_jsonb(d) || (to_jsonb(c) - 'domain_id') || (SELECT jsonb_build_object('metadata_revision',metadata_revision,'monitoring_endpoints',monitoring_endpoints,'min_response_size_bytes',min_response_size_bytes,'max_response_size_bytes',max_response_size_bytes,'operational_note',operational_note,'operational_note_updated_at',operational_note_updated_at,'operational_note_updated_by',operational_note_updated_by,'http_title_tracking',http_title_tracking,'stable_html_selectors',stable_html_selectors) FROM monitored_domains WHERE domain_id=d.domain_id) FROM monitor_domain_metadata d JOIN monitor_domain_criticality c USING(domain_id) WHERE domain=$1 AND retired_at IS NULL AND managed=true",
    )
    .bind(&host)
    .fetch_optional(&state.pool)
    .await
    .map_err(ApiError::storage_from)?
    .ok_or_else(ApiError::not_found)?;
    crate::metadata_cache::json(
        &headers,
        state.instance_epoch,
        &format!("monitor/domains/{host}"),
        &view(row),
    )
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ArchiveQuery {
    after: Option<String>,
    limit: Option<usize>,
}

async fn archived(
    State(state): State<AppState>,
    principal: Principal,
    Query(query): Query<ArchiveQuery>,
) -> Result<Json<Value>, ApiError> {
    principal.require_admin()?;
    let limit = query.limit.unwrap_or(25);
    if !(1..=100).contains(&limit) {
        return Err(ApiError::validation());
    }
    let after = query.after.as_deref().map(canonicalize).transpose()?;
    let mut rows: Vec<Value> = sqlx::query_scalar(
        "SELECT jsonb_build_object('domain',domain,'retired_at',retired_at)
         FROM monitored_domains
         WHERE managed AND retired_at IS NOT NULL AND ($1::text IS NULL OR domain>$1)
         ORDER BY domain LIMIT $2",
    )
    .bind(after)
    .bind(limit as i64 + 1)
    .fetch_all(&state.pool)
    .await
    .map_err(ApiError::storage_from)?;
    let more = rows.len() > limit;
    rows.truncate(limit);
    let next = more.then(|| rows[limit - 1]["domain"].clone());
    Ok(Json(json!({"domains":rows,"next_cursor":next})))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Add {
    domains: Vec<String>,
}
async fn add(
    State(state): State<AppState>,
    principal: Principal,
    Json(input): Json<Add>,
) -> Result<Json<Value>, ApiError> {
    principal.require_admin()?;
    if input.domains.is_empty() || input.domains.len() > 50 {
        return Err(ApiError::validation());
    }
    let domains = input
        .domains
        .iter()
        .map(|d| canonicalize(d))
        .collect::<Result<BTreeSet<_>, _>>()?;
    let mut tx = state.pool.begin().await.map_err(ApiError::storage_from)?;
    // Share lock order with config changes before domain rows so policy/generation changes serialize.
    let _: i64 =
        sqlx::query_scalar("SELECT revision FROM config_state WHERE singleton=true FOR UPDATE")
            .fetch_one(&mut *tx)
            .await
            .map_err(ApiError::storage_from)?;
    let mut total: i64 =
        sqlx::query_scalar("SELECT count(*) FROM monitored_domains WHERE retired_at IS NULL")
            .fetch_one(&mut *tx)
            .await
            .map_err(ApiError::storage_from)?;
    let mut added = Vec::new();
    let mut reactivated = Vec::new();
    for domain in domains {
        let row = sqlx::query_scalar::<_, Value>(
            "SELECT to_jsonb(d) FROM monitored_domains d WHERE domain=$1 FOR UPDATE",
        )
        .bind(&domain)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ApiError::storage_from)?;
        let was_archived = row.as_ref().is_some_and(|row| !row["retired_at"].is_null());
        match row {
            Some(row) if row["retired_at"].is_null() && row["managed"] == true => continue,
            Some(_) => {
                sqlx::query("UPDATE monitored_domains SET managed=true,retired_at=NULL,is_active=true,in_use=true,generation=generation+1,schedule_revision=schedule_revision+1 WHERE domain=$1").bind(&domain).execute(&mut *tx).await.map_err(ApiError::storage_from)?;
            }
            None => {
                sqlx::query("INSERT INTO monitored_domains(domain,added_at,tags,is_public,is_active,in_use) VALUES($1,now(),'',true,true,true)").bind(&domain).execute(&mut *tx).await.map_err(ApiError::storage_from)?;
            }
        }
        total += 1;
        if total > 1000 {
            return Err(ApiError::conflict(
                "DOMAIN_LIMIT_REACHED",
                "Domain capacity is limited to 1000 active identities",
            ));
        }
        let action = if was_archived {
            "domain.reactivate"
        } else {
            "domain.add"
        };
        lifecycle(&mut tx, &domain, &principal.username, action).await?;
        audit::record(
            &mut tx,
            &principal.username,
            "domain.add",
            &domain,
            &json!({"reactivated":was_archived}),
        )
        .await?;
        if was_archived {
            reactivated.push(domain.clone());
        }
        added.push(domain);
    }
    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM monitored_domains WHERE retired_at IS NULL AND managed=true",
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(ApiError::storage_from)?;
    tx.commit().await.map_err(ApiError::storage_from)?;
    state.monitoring.request_schedule_reconciliation();
    Ok(Json(
        json!({"added":added,"reactivated":reactivated,"total":total}),
    ))
}
pub(crate) const DOMAIN_ENVIRONMENTS: &[&str] =
    &["production", "staging", "development", "internal"];

fn validate_metadata(input: &Map<String, Value>) -> Result<(), ApiError> {
    for (key, value) in input {
        let range = match key.as_str() {
            "scan_interval_override" => Some(60..=86400),
            "check_timeout_override" => Some(1..=20),
            "latency_threshold_ms" => Some(1..=20000),
            "ssl_warn_days_override" | "ssl_critical_days_override" => Some(0..=36500),
            "failure_confirmations_override" => Some(1..=10000),
            _ => None,
        };
        if let Some(range) = range {
            if !value.is_null() && !value.as_i64().is_some_and(|n| range.contains(&n)) {
                return Err(ApiError::validation());
            }
            continue;
        }
        let maximum = match key.as_str() {
            "tags" => 500,
            "unit_owner" | "pic_name" | "pic_contact" => 255,
            "description" => 10000,
            "operational_note" => 4000,
            "environment" => 50,
            "public_label" | "service_type" => 100,
            "is_public" | "is_active" | "in_use" | "allow_http_fallback" => {
                if !value.is_boolean() {
                    return Err(ApiError::validation());
                }
                continue;
            }
            "accepted_http_status_codes" => {
                if !value.is_null()
                    && !value.as_array().is_some_and(|codes| {
                        (1..=500).contains(&codes.len())
                            && codes
                                .iter()
                                .all(|code| code.as_u64().is_some_and(|n| (100..=599).contains(&n)))
                    })
                {
                    return Err(ApiError::validation());
                }
                continue;
            }
            "criticality" => {
                if !value.is_null()
                    && !matches!(value.as_str(), Some("critical" | "high" | "normal" | "low"))
                {
                    return Err(ApiError::validation());
                }
                continue;
            }
            "monitoring_profile" => {
                if !matches!(
                    value.as_str(),
                    Some(
                        "standard"
                            | "critical"
                            | "api"
                            | "slow_response"
                            | "low_priority"
                            | "custom"
                    )
                ) {
                    return Err(ApiError::validation());
                }
                continue;
            }
            "health_policy" => {
                if !matches!(value.as_str(), Some("legacy_lt500" | "healthy_2xx3xx")) {
                    return Err(ApiError::validation());
                }
                continue;
            }
            "required_http_keyword" | "forbidden_http_keyword" => 256,
            "expected_http_title" => 512,
            "stable_html_selectors" => {
                if crate::html_elements::rules(value).is_none() {
                    return Err(ApiError::validation());
                }
                continue;
            }
            "http_title_tracking" => {
                if !value.is_null() && crate::html_title::tracking_rules(value).is_none() {
                    return Err(ApiError::validation());
                }
                continue;
            }
            "min_response_size_bytes" | "max_response_size_bytes" => {
                if !value.is_null()
                    && !value
                        .as_u64()
                        .is_some_and(|size| size <= crate::network::BODY_CAP as u64)
                {
                    return Err(ApiError::validation());
                }
                continue;
            }
            "monitoring_endpoints" => {
                if crate::monitoring_endpoints::parse(value).is_none() {
                    return Err(ApiError::validation());
                }
                continue;
            }
            "expected_http_final_url" => {
                if !value.is_null()
                    && !value.as_str().is_some_and(|url| {
                        crate::network::parse_expected_http_final_url(url).is_ok()
                    })
                {
                    return Err(ApiError::validation());
                }
                continue;
            }
            _ => return Err(ApiError::validation()),
        };
        if value.is_null() && key != "tags" {
            continue;
        }
        let text = value
            .as_str()
            .filter(|s| s.len() <= maximum && !s.chars().any(|c| c == '\0'))
            .ok_or_else(ApiError::validation)?;
        if matches!(
            key.as_str(),
            "required_http_keyword" | "forbidden_http_keyword" | "expected_http_title"
        ) && text.trim().is_empty()
        {
            return Err(ApiError::validation());
        }
        if key == "environment" && !DOMAIN_ENVIRONMENTS.contains(&text) {
            return Err(ApiError::validation());
        }
    }
    Ok(())
}
fn merge_metadata(before: &Value, input: &Map<String, Value>) -> Result<Value, ApiError> {
    let mut after = before.clone();
    for (key, value) in input {
        after[key] = value.clone();
    }
    if let Some(note) = input.get("operational_note") {
        after["operational_note"] =
            json!(note.as_str().map(str::trim).filter(|note| !note.is_empty()));
    }
    if let Some(codes) = after["accepted_http_status_codes"].as_array() {
        let mut codes: Vec<i16> = codes
            .iter()
            .map(|code| code.as_i64().unwrap() as i16)
            .collect();
        codes.sort_unstable();
        codes.dedup();
        after["accepted_http_status_codes"] = json!(codes);
    }
    if after["ssl_critical_days_override"]
        .as_i64()
        .zip(after["ssl_warn_days_override"].as_i64())
        .is_some_and(|(critical, warn)| critical > warn)
    {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "INVALID_SSL_THRESHOLDS",
            "The SSL critical threshold must not exceed the warning threshold",
        ));
    }
    if after["min_response_size_bytes"]
        .as_u64()
        .zip(after["max_response_size_bytes"].as_u64())
        .is_some_and(|(min, max)| min > max)
    {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "INVALID_RESPONSE_SIZE_LIMITS",
            "The minimum response size must not exceed the maximum",
        ));
    }
    Ok(after)
}

fn metadata_changes(
    before: &Value,
    after: &Value,
    input: &Map<String, Value>,
) -> Map<String, Value> {
    input
        .keys()
        .filter(|key| before[key.as_str()] != after[key.as_str()])
        .map(|key| {
            (
                key.clone(),
                json!({"before":before[key],"after":after[key]}),
            )
        })
        .collect()
}

fn metadata_version(
    epoch: uuid::Uuid,
    before: &Value,
    xmin: &str,
    changes: &Map<String, Value>,
    config_revision: i64,
) -> String {
    let profile_revision = changes
        .contains_key("monitoring_profile")
        .then_some(config_revision);
    let review = json!([epoch, before["domain_id"], xmin, changes, profile_revision]);
    format!(
        "{:x}",
        Sha256::digest(crate::canonical::bytes(&review).expect("serializable domain preview"))
    )
}

async fn update(
    State(state): State<AppState>,
    principal: Principal,
    Path(raw): Path<String>,
    Json(input): Json<Map<String, Value>>,
) -> Result<Json<Value>, ApiError> {
    principal.require_admin()?;
    let domain = canonicalize(&raw)?;
    validate_metadata(&input)?;
    let row = write_metadata(&state, &principal, &domain, &input, None).await?;
    state.monitoring.request_schedule_reconciliation();
    Ok(Json(row))
}

async fn write_metadata(
    state: &AppState,
    principal: &Principal,
    domain: &str,
    input: &Map<String, Value>,
    expected_version: Option<&str>,
) -> Result<Value, ApiError> {
    let mut tx = state.pool.begin().await.map_err(ApiError::storage_from)?;
    let config_revision = sqlx::query_scalar::<_, i64>(
        "SELECT revision FROM config_state WHERE singleton=true FOR UPDATE",
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(ApiError::storage_from)?;
    let row = sqlx::query("SELECT to_jsonb(d) AS metadata,xmin::text AS version FROM monitored_domains d WHERE domain=$1 AND retired_at IS NULL AND managed=true FOR UPDATE")
        .bind(domain).fetch_optional(&mut *tx).await.map_err(ApiError::storage_from)?.ok_or_else(ApiError::not_found)?;
    let before: Value = row.get("metadata");
    if expected_version.is_some_and(|expected| {
        expected
            != metadata_version(
                state.instance_epoch,
                &before,
                row.get("version"),
                input,
                config_revision,
            )
    }) {
        return Err(ApiError::conflict(
            "STALE_DOMAIN_PREVIEW",
            "Domain metadata changed after preview",
        ));
    }
    let after = merge_metadata(&before, input)?;
    let requested_after = input
        .keys()
        .map(|key| (key.clone(), after[key].clone()))
        .collect();
    let config_changes = audit::config_changes(before.as_object().unwrap(), &requested_after);
    let previous_revision = before["metadata_revision"]
        .as_i64()
        .ok_or_else(ApiError::storage)?;
    let revision_changed = !config_changes.is_empty();
    let integer = |key: &str| after[key].as_i64().map(|value| value as i32);
    let accepted_codes = after["accepted_http_status_codes"].as_array().map(|codes| {
        codes
            .iter()
            .map(|code| code.as_i64().unwrap() as i16)
            .collect::<Vec<_>>()
    });
    let profile_changed = before["monitoring_profile"] != after["monitoring_profile"];
    let latency_changed =
        profile_changed || before["latency_threshold_ms"] != after["latency_threshold_ms"];
    let confirmations_changed = profile_changed
        || before["failure_confirmations_override"] != after["failure_confirmations_override"];
    let changed_generation = before["is_active"] != after["is_active"]
        || before["in_use"] != after["in_use"]
        || before["allow_http_fallback"] != after["allow_http_fallback"]
        || before["health_policy"] != after["health_policy"]
        || before["accepted_http_status_codes"] != after["accepted_http_status_codes"]
        || before["required_http_keyword"] != after["required_http_keyword"]
        || before["forbidden_http_keyword"] != after["forbidden_http_keyword"]
        || before["expected_http_title"] != after["expected_http_title"]
        || before["http_title_tracking"] != after["http_title_tracking"]
        || before["stable_html_selectors"] != after["stable_html_selectors"]
        || before["expected_http_final_url"] != after["expected_http_final_url"]
        || before["monitoring_endpoints"] != after["monitoring_endpoints"]
        || before["min_response_size_bytes"] != after["min_response_size_bytes"]
        || before["max_response_size_bytes"] != after["max_response_size_bytes"]
        || before["check_timeout_override"] != after["check_timeout_override"]
        || before["ssl_warn_days_override"] != after["ssl_warn_days_override"]
        || before["ssl_critical_days_override"] != after["ssl_critical_days_override"]
        || latency_changed
        || confirmations_changed;
    let changed_schedule =
        profile_changed || before["scan_interval_override"] != after["scan_interval_override"];
    sqlx::query("UPDATE monitored_domains SET tags=$2,unit_owner=$3,pic_name=$4,pic_contact=$5,description=$6,environment=$7,is_public=$8,is_active=$9,in_use=$10,service_type=$11,scan_interval_override=$12,public_label=$13,generation=generation+$14,schedule_revision=schedule_revision+$15,allow_http_fallback=$16,health_policy=$17,accepted_http_status_codes=$18,required_http_keyword=$19,forbidden_http_keyword=$20,expected_http_title=$21,expected_http_final_url=$22,check_timeout_override=$23,latency_threshold_ms=$24,ssl_warn_days_override=$25,ssl_critical_days_override=$26,failure_confirmations_override=$27,monitoring_profile=$28,criticality=$29,metadata_revision=metadata_revision+$30,monitoring_endpoints=$31,min_response_size_bytes=$32,max_response_size_bytes=$33,
        operational_note=$34,
        operational_note_updated_at=CASE WHEN operational_note IS DISTINCT FROM $34 THEN clock_timestamp() ELSE operational_note_updated_at END,
        operational_note_updated_by=CASE WHEN operational_note IS DISTINCT FROM $34 THEN $35 ELSE operational_note_updated_by END,
        http_title_tracking=$36,stable_html_selectors=$37 WHERE domain=$1")
        .bind(domain).bind(after["tags"].as_str().unwrap_or_default()).bind(after["unit_owner"].as_str()).bind(after["pic_name"].as_str()).bind(after["pic_contact"].as_str()).bind(after["description"].as_str()).bind(after["environment"].as_str()).bind(after["is_public"].as_bool().unwrap_or(true)).bind(after["is_active"].as_bool().unwrap_or(true)).bind(after["in_use"].as_bool().unwrap_or(true)).bind(after["service_type"].as_str()).bind(after["scan_interval_override"].as_i64().map(|v|v as i32)).bind(after["public_label"].as_str()).bind(i64::from(changed_generation)).bind(i64::from(changed_schedule)).bind(after["allow_http_fallback"].as_bool().unwrap_or(false)).bind(after["health_policy"].as_str().unwrap_or("legacy_lt500")).bind(accepted_codes).bind(after["required_http_keyword"].as_str()).bind(after["forbidden_http_keyword"].as_str()).bind(after["expected_http_title"].as_str()).bind(after["expected_http_final_url"].as_str())
        .bind(integer("check_timeout_override"))
        .bind(integer("latency_threshold_ms"))
        .bind(integer("ssl_warn_days_override"))
        .bind(integer("ssl_critical_days_override"))
        .bind(integer("failure_confirmations_override"))
        .bind(after["monitoring_profile"].as_str())
        .bind(after["criticality"].as_str())
        .bind(i64::from(revision_changed))
        .bind(&after["monitoring_endpoints"])
        .bind(integer("min_response_size_bytes"))
        .bind(integer("max_response_size_bytes"))
        .bind(after["operational_note"].as_str())
        .bind(&principal.username)
        .bind(after.get("http_title_tracking").filter(|value| !value.is_null()))
        .bind(&after["stable_html_selectors"])
        .execute(&mut *tx).await.map_err(ApiError::storage_from)?;
    if latency_changed || confirmations_changed {
        sqlx::query("UPDATE alert_state SET consecutive_anomalies=CASE WHEN $2 THEN 0 ELSE consecutive_anomalies END, consecutive_failures=CASE WHEN $3 THEN 0 ELSE consecutive_failures END, offline_since=CASE WHEN $3 AND NOT COALESCE(alerted_offline,false) THEN NULL ELSE offline_since END WHERE domain=$1")
            .bind(domain).bind(latency_changed).bind(confirmations_changed)
            .execute(&mut *tx).await.map_err(ApiError::storage_from)?;
    }
    if changed_generation || changed_schedule {
        lifecycle(&mut tx, domain, &principal.username, "domain.update").await?;
    }
    let mut audit_details = json!({"generation_changed":changed_generation,"schedule_changed":changed_schedule,"criticality":after["criticality"]});
    if revision_changed {
        audit_details["revision"] = json!(previous_revision + 1);
        audit_details["previous_revision"] = json!(previous_revision);
        audit_details["global_revision"] = json!(config_revision);
        audit_details["config_changes"] = json!(config_changes);
    }
    audit::record(
        &mut tx,
        &principal.username,
        "domain.update",
        domain,
        &audit_details,
    )
    .await?;
    let row = sqlx::query_scalar::<_, Value>(
        "SELECT to_jsonb(d) || (to_jsonb(c) - 'domain_id') || (SELECT jsonb_build_object('metadata_revision',metadata_revision,'monitoring_endpoints',monitoring_endpoints,'min_response_size_bytes',min_response_size_bytes,'max_response_size_bytes',max_response_size_bytes,'operational_note',operational_note,'operational_note_updated_at',operational_note_updated_at,'operational_note_updated_by',operational_note_updated_by,'http_title_tracking',http_title_tracking,'stable_html_selectors',stable_html_selectors) FROM monitored_domains WHERE domain_id=d.domain_id) FROM monitor_domain_metadata d JOIN monitor_domain_criticality c USING(domain_id) WHERE domain=$1",
    )
    .bind(domain)
    .fetch_one(&mut *tx)
    .await
    .map_err(ApiError::storage_from)?;
    tx.commit().await.map_err(ApiError::storage_from)?;
    Ok(view(row))
}

const MAX_BULK_DOMAINS: usize = 50;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BulkPreview {
    domains: Vec<String>,
    changes: Map<String, Value>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BulkTarget {
    domain: String,
    version: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BulkApply {
    targets: Vec<BulkTarget>,
    changes: Map<String, Value>,
}

fn validate_bulk(
    domains: &[String],
    changes: &Map<String, Value>,
) -> Result<Vec<String>, ApiError> {
    if !(1..=MAX_BULK_DOMAINS).contains(&domains.len())
        || changes.is_empty()
        || changes.contains_key("operational_note")
    {
        return Err(ApiError::validation());
    }
    validate_metadata(changes)?;
    let domains = domains
        .iter()
        .map(|domain| canonicalize(domain))
        .collect::<Result<Vec<_>, _>>()?;
    if domains.iter().collect::<BTreeSet<_>>().len() != domains.len() {
        return Err(ApiError::validation());
    }
    Ok(domains)
}

fn bulk_failure(domain: &str, error: ApiError) -> Value {
    json!({"domain":domain,"status":"failed","code":error.code,"detail":error.detail})
}

async fn bulk_preview(
    State(state): State<AppState>,
    principal: Principal,
    Json(input): Json<BulkPreview>,
) -> Result<Json<Value>, ApiError> {
    principal.require_admin()?;
    let domains = validate_bulk(&input.domains, &input.changes)?;
    Ok(Json(
        preview_metadata(&state, &domains, &input.changes).await?,
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CopyPreview {
    source: String,
    domains: Vec<String>,
}

async fn copy_preview(
    State(state): State<AppState>,
    principal: Principal,
    Json(input): Json<CopyPreview>,
) -> Result<Json<Value>, ApiError> {
    principal.require_admin()?;
    let source = canonicalize(&input.source)?;
    // Project policy settings only. Free-form content rules can contain credentials.
    let snapshot: Value = sqlx::query_scalar(
        "SELECT to_jsonb(settings) FROM (
            SELECT monitoring_profile,scan_interval_override,check_timeout_override,
                   latency_threshold_ms,ssl_warn_days_override,ssl_critical_days_override,
                   failure_confirmations_override,health_policy,accepted_http_status_codes,
                   min_response_size_bytes,max_response_size_bytes,criticality
            FROM monitored_domains WHERE domain=$1 AND managed=true AND retired_at IS NULL
         ) settings",
    )
    .bind(&source)
    .fetch_optional(&state.pool)
    .await
    .map_err(ApiError::storage_from)?
    .ok_or_else(ApiError::not_found)?;
    let changes = snapshot.as_object().ok_or_else(ApiError::storage)?;
    let domains = validate_bulk(&input.domains, changes)?;
    if domains.contains(&source) {
        return Err(ApiError::validation());
    }
    let mut response = preview_metadata(&state, &domains, changes).await?;
    response["source"] = json!(source);
    response["changes"] = snapshot;
    Ok(Json(response))
}

async fn preview_metadata(
    state: &AppState,
    domains: &[String],
    changes: &Map<String, Value>,
) -> Result<Value, ApiError> {
    let rows = sqlx::query(
        "SELECT d.domain,to_jsonb(d) AS metadata,d.xmin::text AS version,c.revision,
                m.effective_monitoring,to_jsonb(projected) AS projected,g.settings
         FROM monitored_domains d
         CROSS JOIN config_state c
         LEFT JOIN monitor_domain_metadata m ON m.domain_id=d.domain_id AND $2::jsonb ? 'monitoring_profile'
         CROSS JOIN LATERAL jsonb_to_record(to_jsonb(d) || $2::jsonb) AS input(
             monitoring_profile TEXT,scan_interval_override INTEGER,check_timeout_override INTEGER,
             latency_threshold_ms INTEGER,ssl_warn_days_override INTEGER,ssl_critical_days_override INTEGER,
             failure_confirmations_override INTEGER)
         LEFT JOIN LATERAL monitor_profile_overrides(
             input.monitoring_profile,input.scan_interval_override,input.check_timeout_override,
             input.latency_threshold_ms,input.ssl_warn_days_override,input.ssl_critical_days_override,
             input.failure_confirmations_override
         ) projected ON $2::jsonb ? 'monitoring_profile'
         CROSS JOIN (
             SELECT COALESCE(jsonb_object_agg(key,value::jsonb),'{}'::jsonb) AS settings FROM app_config
             WHERE key IN ('scheduler_interval','ssl_warn_days','ssl_critical_days','alert_failure_threshold')
         ) g
         WHERE d.domain=ANY($1) AND d.retired_at IS NULL AND d.managed AND c.singleton",
    ).bind(domains).bind(json!(changes)).fetch_all(&state.pool).await.map_err(ApiError::storage_from)?;
    let profile_change = changes.contains_key("monitoring_profile");
    let results = domains.iter().map(|domain| {
        let Some(row) = rows.iter().find(|row| row.get::<&str, _>("domain") == domain) else {
            return bulk_failure(domain, ApiError::not_found());
        };
        let before: Value = row.get("metadata");
        match merge_metadata(&before, changes) {
            Ok(after) => {
                let diff = metadata_changes(&before, &after, changes);
                let mut result = json!({"domain":domain,"status":if diff.is_empty() {"unchanged"} else {"ready"},
                    "version":metadata_version(state.instance_epoch, &before, row.get("version"), changes, row.get("revision")),"changes":diff});
                if profile_change {
                    let previous: Value = row.get("effective_monitoring");
                    let projected: Value = row.get("projected");
                    let settings: Value = row.get("settings");
                    let effective = effective_profile_preview(&projected, &settings);
                    let diff = metadata_changes(&previous, &effective, effective.as_object().unwrap());
                    result["effective_changes"] = json!(diff);
                    result["overrides_kept"] = json!(PROFILE_OVERRIDE_KEYS.iter()
                        .filter(|key| !before[**key].is_null() && before[**key] == after[**key]).count());
                    result["overrides_cleared"] = json!(PROFILE_OVERRIDE_KEYS.iter()
                        .filter(|key| !before[**key].is_null() && after[**key].is_null()).count());
                }
                result
            }
            Err(error) => bulk_failure(domain, error),
        }
    }).collect::<Vec<_>>();
    let mut response = json!({"results":results});
    if profile_change {
        response["summary"] = json!({
            "ready": results.iter().filter(|row| row["status"]=="ready").count(),
            "unchanged": results.iter().filter(|row| row["status"]=="unchanged").count(),
            "failed": results.iter().filter(|row| row["status"]=="failed").count(),
            "effective_changed": results.iter().filter(|row| row["effective_changes"].as_object().is_some_and(|changes| !changes.is_empty())).count(),
            "overrides_kept": results.iter().filter_map(|row| row["overrides_kept"].as_u64()).sum::<u64>(),
            "overrides_cleared": results.iter().filter_map(|row| row["overrides_cleared"].as_u64()).sum::<u64>(),
        });
    }
    Ok(response)
}

const PROFILE_OVERRIDE_KEYS: [&str; 6] = [
    "scan_interval_override",
    "check_timeout_override",
    "latency_threshold_ms",
    "ssl_warn_days_override",
    "ssl_critical_days_override",
    "failure_confirmations_override",
];

fn effective_profile_preview(projected: &Value, settings: &Value) -> Value {
    let (warn, critical) = crate::alerts::ssl_expiry_thresholds(
        settings,
        projected["ssl_warn_days_override"]
            .as_i64()
            .map(|value| value as i32),
        projected["ssl_critical_days_override"]
            .as_i64()
            .map(|value| value as i32),
    );
    json!({
        "interval_seconds":projected["scan_interval_override"].as_i64().or_else(|| settings["scheduler_interval"].as_i64()).unwrap_or(60),
        "timeout_seconds":projected["check_timeout_override"].as_i64().unwrap_or(20),
        "latency_threshold_ms":projected["latency_threshold_ms"],
        "ssl_warn_days":warn,
        "ssl_critical_days":critical,
        "failure_confirmations":projected["failure_confirmations_override"].as_i64().or_else(|| settings["alert_failure_threshold"].as_i64()).unwrap_or(1),
    })
}

async fn bulk_apply(
    State(state): State<AppState>,
    principal: Principal,
    Json(input): Json<BulkApply>,
) -> Result<Json<Value>, ApiError> {
    principal.require_admin()?;
    let domains = input
        .targets
        .iter()
        .map(|target| target.domain.clone())
        .collect::<Vec<_>>();
    let domains = validate_bulk(&domains, &input.changes)?;
    if input
        .targets
        .iter()
        .any(|target| target.version.is_empty() || target.version.len() > 128)
    {
        return Err(ApiError::validation());
    }
    let mut results = Vec::with_capacity(domains.len());
    for (domain, target) in domains.iter().zip(input.targets) {
        let result = match write_metadata(
            &state,
            &principal,
            domain,
            &input.changes,
            Some(&target.version),
        )
        .await
        {
            Ok(metadata) => {
                state.monitoring.request_schedule_reconciliation();
                json!({"domain":domain,"status":"applied","metadata":metadata})
            }
            Err(error) => bulk_failure(domain, error),
        };
        results.push(result);
    }
    Ok(Json(json!({"results":results})))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Remove {
    #[serde(default)]
    purge_data: bool,
}
async fn remove(
    State(state): State<AppState>,
    principal: Principal,
    Path(raw): Path<String>,
    Query(query): Query<Remove>,
) -> Result<Json<Value>, ApiError> {
    principal.require_admin()?;
    if query.purge_data {
        return Err(ApiError::conflict(
            "PURGE_NOT_AVAILABLE",
            "Durable administrative purge is available after the job phase",
        ));
    }
    let domain = canonicalize(&raw)?;
    let mut tx = state.pool.begin().await.map_err(ApiError::storage_from)?;
    let _: i64 =
        sqlx::query_scalar("SELECT revision FROM config_state WHERE singleton=true FOR UPDATE")
            .fetch_one(&mut *tx)
            .await
            .map_err(ApiError::storage_from)?;
    let updated=sqlx::query("UPDATE monitored_domains SET retired_at=clock_timestamp(),is_active=false,generation=generation+1,schedule_revision=schedule_revision+1 WHERE domain=$1 AND retired_at IS NULL AND managed=true").bind(&domain).execute(&mut *tx).await.map_err(ApiError::storage_from)?;
    if updated.rows_affected() != 1 {
        return Err(ApiError::not_found());
    }
    lifecycle(&mut tx, &domain, &principal.username, "domain.remove").await?;
    audit::record(
        &mut tx,
        &principal.username,
        "domain.remove",
        &domain,
        &json!({"purge_data":false}),
    )
    .await?;
    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM monitored_domains WHERE retired_at IS NULL AND managed=true",
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(ApiError::storage_from)?;
    tx.commit().await.map_err(ApiError::storage_from)?;
    state.monitoring.request_schedule_reconciliation();
    Ok(Json(
        json!({"removed":domain,"archived":domain,"total":total,"purged_history":0}),
    ))
}
pub(crate) async fn lifecycle(
    conn: &mut PgConnection,
    domain: &str,
    actor: &str,
    action: &str,
) -> Result<(), ApiError> {
    sqlx::query("INSERT INTO monitor_lifecycle_events(domain_id,generation,effective_at,is_active,in_use,retired,interval_seconds,schedule_revision,config_revision,action,actor) SELECT domain_id,generation,GREATEST(clock_timestamp(),COALESCE((SELECT max(effective_at)+interval '1 microsecond' FROM monitor_lifecycle_events e WHERE e.domain_id=d.domain_id),'-infinity'::timestamptz)),is_active,in_use,retired_at IS NOT NULL,COALESCE((SELECT p.scan_interval_override FROM monitor_domain_profile_settings p WHERE p.domain_id=d.domain_id),(SELECT (value::jsonb)::integer FROM app_config WHERE key='scheduler_interval'),60),schedule_revision,(SELECT revision FROM config_state WHERE singleton=true),$3,$2 FROM monitored_domains d WHERE domain=$1")
        .bind(domain).bind(actor).bind(action).execute(conn).await.map_err(ApiError::storage_from)?;
    Ok(())
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FavoriteInput {
    favorite: bool,
}

async fn set_favorite(
    State(state): State<AppState>,
    principal: Principal,
    Path(raw): Path<String>,
    Json(input): Json<FavoriteInput>,
) -> Result<Json<Value>, ApiError> {
    let domain = canonicalize(&raw)?;
    let mut tx = state.pool.begin().await.map_err(ApiError::storage_from)?;
    let id = sqlx::query_scalar::<_, uuid::Uuid>(
        "SELECT domain_id FROM monitored_domains
         WHERE domain=$1 AND managed AND retired_at IS NULL FOR SHARE",
    )
    .bind(&domain)
    .fetch_optional(&mut *tx)
    .await
    .map_err(ApiError::storage_from)?
    .ok_or_else(ApiError::not_found)?;
    let statement = if input.favorite {
        "INSERT INTO monitor_domain_favorites(user_id,domain_id) VALUES ($1,$2) ON CONFLICT DO NOTHING"
    } else {
        "DELETE FROM monitor_domain_favorites WHERE user_id=$1 AND domain_id=$2"
    };
    sqlx::query(statement)
        .bind(principal.user_id)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(ApiError::storage_from)?;
    tx.commit().await.map_err(ApiError::storage_from)?;
    Ok(Json(json!({"domain":domain,"favorite":input.favorite})))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DashboardFilter {
    status: String,
    tag: Option<String>,
    domain_id: Option<uuid::Uuid>,
}

async fn dashboard_filter(
    State(state): State<AppState>,
    principal: Principal,
) -> Result<Json<Value>, ApiError> {
    let filter = sqlx::query_scalar::<_, Value>(
        "SELECT jsonb_build_object('status',status,'tag',tag,'domain_id',domain_id)
         FROM monitor_dashboard_filters WHERE user_id=$1",
    )
    .bind(principal.user_id)
    .fetch_optional(&state.pool)
    .await
    .map_err(ApiError::storage_from)?;
    Ok(Json(filter.unwrap_or(Value::Null)))
}

async fn save_dashboard_filter(
    State(state): State<AppState>,
    principal: Principal,
    Json(input): Json<DashboardFilter>,
) -> Result<Json<Value>, ApiError> {
    if !matches!(
        input.status.as_str(),
        "all"
            | "healthy"
            | "degraded"
            | "unstable"
            | "down"
            | "application_error"
            | "maintenance"
            | "unknown"
            | "stale"
            | "online"
            | "offline"
            | "ssl-warn"
    ) || input.tag.as_ref().is_some_and(|tag| {
        tag.trim().is_empty() || tag.len() > 4096 || tag.chars().any(char::is_control)
    }) {
        return Err(ApiError::validation());
    }
    let saved = sqlx::query_scalar::<_, Value>(
        "INSERT INTO monitor_dashboard_filters(user_id,status,tag,domain_id)
         SELECT $1,$2,$3,$4 WHERE $4::uuid IS NULL OR EXISTS (
             SELECT 1 FROM monitored_domains WHERE domain_id=$4
               AND managed AND is_active AND retired_at IS NULL)
         ON CONFLICT(user_id) DO UPDATE SET
             status=excluded.status,tag=excluded.tag,domain_id=excluded.domain_id
         RETURNING jsonb_build_object('status',status,'tag',tag,'domain_id',domain_id)",
    )
    .bind(principal.user_id)
    .bind(input.status)
    .bind(input.tag)
    .bind(input.domain_id)
    .fetch_optional(&state.pool)
    .await
    .map_err(ApiError::storage_from)?
    .ok_or_else(ApiError::not_found)?;
    Ok(Json(saved))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/monitor/dashboard-filter",
            get(dashboard_filter).put(save_dashboard_filter),
        )
        .route("/monitor/domains", get(list).post(add))
        .route(
            "/monitor/domains/{domain}/favorite",
            axum::routing::put(set_favorite),
        )
        .route("/monitor/domains/archive/list", get(archived))
        .route("/monitor/domains/bulk/preview", post(bulk_preview))
        .route("/monitor/domains/bulk/copy-preview", post(copy_preview))
        .route("/monitor/domains/bulk/apply", post(bulk_apply))
        .route(
            "/monitor/domains/{domain}",
            get(detail).put(update).delete(remove),
        )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn canonical_domains_support_idna_and_private_identity_without_network_access() {
        assert_eq!(
            canonicalize("https://ExAmPle.COM./").unwrap(),
            "example.com"
        );
        assert_eq!(
            canonicalize("bücher.example").unwrap(),
            "xn--bcher-kva.example"
        );
        assert_eq!(canonicalize("[2001:db8::1]").unwrap(), "2001:db8::1");
        assert_eq!(canonicalize("::ffff:10.0.0.1").unwrap(), "10.0.0.1");
        assert_eq!(
            canonicalize("private.internal").unwrap(),
            "private.internal"
        );
        for raw in [
            "https://u:p@example.com",
            "example.com/path",
            "example.com:443",
            "https://example.com:443",
            "example.com?x=1",
            "example.com#x",
            "[fe80::1%en0]",
            "https://example.com\\@evil.org",
            "*.example.com",
            "example.com\n",
            "file:///tmp/a",
        ] {
            assert!(canonicalize(raw).is_err(), "{raw}");
        }
    }
    #[test]
    fn partial_domain_metadata_keeps_false_and_accepts_nullable_clear() {
        let input = json!({"in_use":false,"pic_name":null,"scan_interval_override":null});
        assert!(validate_metadata(input.as_object().unwrap()).is_ok());
        for input in [
            json!({"in_use":null}),
            json!({"scan_interval_override":0}),
            json!({"domain":"changed"}),
            json!({"environment":"invalid"}),
        ] {
            assert!(validate_metadata(input.as_object().unwrap()).is_err());
        }
    }
}
