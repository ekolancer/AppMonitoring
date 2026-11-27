use crate::{app::AppState, audit, auth::Principal, error::ApiError};
use axum::http::StatusCode;
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    routing::get,
};
use serde::Deserialize;
use serde_json::{Map, Value, json};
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
    _principal: Principal,
) -> Result<Json<Vec<Value>>, ApiError> {
    let rows = sqlx::query_scalar::<_, Value>(
        "SELECT to_jsonb(d) FROM monitored_domains d WHERE retired_at IS NULL AND managed=true ORDER BY domain LIMIT 1001",
    )
    .fetch_all(&state.pool)
    .await
    .map_err(|_| ApiError::storage())?;
    if rows.len() > 1000 {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "RESULT_SET_TOO_LARGE",
            "Domain list exceeds the configured response limit",
        ));
    }
    Ok(Json(rows.into_iter().map(view).collect()))
}
async fn detail(
    State(state): State<AppState>,
    _principal: Principal,
    Path(raw): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let host = canonicalize(&raw)?;
    let row = sqlx::query_scalar::<_, Value>(
        "SELECT to_jsonb(d) FROM monitored_domains d WHERE domain=$1 AND retired_at IS NULL AND managed=true",
    )
    .bind(host)
    .fetch_optional(&state.pool)
    .await
    .map_err(|_| ApiError::storage())?
    .ok_or_else(ApiError::not_found)?;
    Ok(Json(view(row)))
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
    let mut tx = state.pool.begin().await.map_err(|_| ApiError::storage())?;
    // Share lock order with config changes before domain rows so policy/generation changes serialize.
    let _: i64 =
        sqlx::query_scalar("SELECT revision FROM config_state WHERE singleton=true FOR UPDATE")
            .fetch_one(&mut *tx)
            .await
            .map_err(|_| ApiError::storage())?;
    let mut total: i64 =
        sqlx::query_scalar("SELECT count(*) FROM monitored_domains WHERE retired_at IS NULL")
            .fetch_one(&mut *tx)
            .await
            .map_err(|_| ApiError::storage())?;
    let mut added = Vec::new();
    for domain in domains {
        let row = sqlx::query_scalar::<_, Value>(
            "SELECT to_jsonb(d) FROM monitored_domains d WHERE domain=$1 FOR UPDATE",
        )
        .bind(&domain)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|_| ApiError::storage())?;
        match row {
            Some(row) if row["retired_at"].is_null() && row["managed"] == true => continue,
            Some(_) => {
                sqlx::query("UPDATE monitored_domains SET managed=true,retired_at=NULL,is_active=true,in_use=true,generation=generation+1,schedule_revision=schedule_revision+1 WHERE domain=$1").bind(&domain).execute(&mut *tx).await.map_err(|_|ApiError::storage())?;
            }
            None => {
                sqlx::query("INSERT INTO monitored_domains(domain,added_at,tags,is_public,is_active,in_use) VALUES($1,now(),'',true,true,true)").bind(&domain).execute(&mut *tx).await.map_err(|_|ApiError::storage())?;
            }
        }
        total += 1;
        if total > 1000 {
            return Err(ApiError::conflict(
                "DOMAIN_LIMIT_REACHED",
                "Domain capacity is limited to 1000 active identities",
            ));
        }
        lifecycle(&mut tx, &domain, &principal.username, "domain.add").await?;
        let scheduling=sqlx::query("SELECT domain_id,generation,schedule_revision,COALESCE(scan_interval_override,(SELECT (value::jsonb)::integer FROM app_config WHERE key='scheduler_interval'),60)::integer AS interval_seconds FROM monitored_domains WHERE domain=$1")
            .bind(&domain).fetch_one(&mut *tx).await.map_err(|_|ApiError::storage())?;
        let domain_id: uuid::Uuid = scheduling.get("domain_id");
        let generation: i64 = scheduling.get("generation");
        let schedule_revision: i64 = scheduling.get("schedule_revision");
        let interval: i32 = scheduling.get("interval_seconds");
        sqlx::query("UPDATE jobs SET status='cancelled',error_code='DOMAIN_GENERATION_CHANGED',finished_at=clock_timestamp() WHERE domain_id=$1 AND status IN ('pending','running') AND generation<>$2").bind(domain_id).bind(generation).execute(&mut *tx).await.map_err(|_|ApiError::storage())?;
        sqlx::query("INSERT INTO monitor_domain_state(domain_id,generation) VALUES($1,$2) ON CONFLICT(domain_id) DO UPDATE SET generation=EXCLUDED.generation,last_applied_seq=0,latest_result=NULL,last_allocated_seq=0,last_allocated_observed_at=NULL,active_job_id=NULL,active_lease_owner=NULL,active_lease_token=NULL,active_lease_until=NULL,lease_fence_counter=monitor_domain_state.lease_fence_counter+1,updated_at=clock_timestamp()").bind(domain_id).bind(generation).execute(&mut *tx).await.map_err(|_|ApiError::storage())?;
        sqlx::query("INSERT INTO monitor_schedules(domain_id,generation,schedule_revision,enabled,anchor_at,interval_seconds,next_due_at) VALUES($1,$2,$3,true,date_trunc('day',clock_timestamp())+make_interval(secs=>(get_byte(uuid_send($1),0)*256+get_byte(uuid_send($1),1)+$3)%$4),$4,clock_timestamp()) ON CONFLICT(domain_id) DO UPDATE SET generation=EXCLUDED.generation,schedule_revision=EXCLUDED.schedule_revision,enabled=true,anchor_at=EXCLUDED.anchor_at,interval_seconds=EXCLUDED.interval_seconds,next_due_at=clock_timestamp(),updated_at=clock_timestamp()").bind(domain_id).bind(generation).bind(schedule_revision).bind(interval).execute(&mut *tx).await.map_err(|_|ApiError::storage())?;
        crate::monitoring::queue_capacity(&mut tx, 1, false).await?;
        let job_id = uuid::Uuid::new_v4();
        sqlx::query("INSERT INTO jobs(job_id,job_role,job_type,source_kind,owner_id,owner_name,payload_hash,domain,domain_id,generation,schedule_revision,scheduled_for,timeout_seconds,tls_port,status,submitted_at) VALUES($1,'standalone','monitoring','scheduled',$2,'scheduler',$3,$4,$5,$6,$7,clock_timestamp(),20,443,'pending',clock_timestamp())")
            .bind(job_id).bind(uuid::Uuid::nil()).bind(format!("domain-add:{domain_id}:{generation}" )).bind(&domain).bind(domain_id).bind(generation).bind(schedule_revision).execute(&mut *tx).await.map_err(|_|ApiError::storage())?;
        audit::record(
            &mut tx,
            &principal.username,
            "domain.add",
            &domain,
            &json!({}),
        )
        .await?;
        added.push(domain);
    }
    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM monitored_domains WHERE retired_at IS NULL AND managed=true",
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(|_| ApiError::storage())?;
    tx.commit().await.map_err(|_| ApiError::storage())?;
    Ok(Json(json!({"added":added,"total":total})))
}
fn validate_metadata(input: &Map<String, Value>) -> Result<(), ApiError> {
    for (key, value) in input {
        let maximum = match key.as_str() {
            "tags" => 500,
            "unit_owner" | "pic_name" | "pic_contact" => 255,
            "description" => 10000,
            "environment" => 50,
            "public_label" | "service_type" => 100,
            "is_public" | "is_active" | "in_use" | "allow_http_fallback" => {
                if !value.is_boolean() {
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
            "scan_interval_override" => {
                if !value.is_null() && !value.as_i64().is_some_and(|n| (60..=86400).contains(&n)) {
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
        if key == "environment" && !["production", "staging", "development"].contains(&text) {
            return Err(ApiError::validation());
        }
    }
    Ok(())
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
    let mut tx = state.pool.begin().await.map_err(|_| ApiError::storage())?;
    let _: i64 =
        sqlx::query_scalar("SELECT revision FROM config_state WHERE singleton=true FOR UPDATE")
            .fetch_one(&mut *tx)
            .await
            .map_err(|_| ApiError::storage())?;
    let before=sqlx::query_scalar::<_,Value>("SELECT to_jsonb(d) FROM monitored_domains d WHERE domain=$1 AND retired_at IS NULL AND managed=true FOR UPDATE").bind(&domain).fetch_optional(&mut *tx).await.map_err(|_|ApiError::storage())?.ok_or_else(ApiError::not_found)?;
    let mut after = before.clone();
    for (key, value) in input {
        after[key] = value;
    }
    let changed_generation = before["is_active"] != after["is_active"]
        || before["in_use"] != after["in_use"]
        || before["allow_http_fallback"] != after["allow_http_fallback"]
        || before["health_policy"] != after["health_policy"];
    let changed_schedule = before["scan_interval_override"] != after["scan_interval_override"];
    sqlx::query("UPDATE monitored_domains SET tags=$2,unit_owner=$3,pic_name=$4,pic_contact=$5,description=$6,environment=$7,is_public=$8,is_active=$9,in_use=$10,service_type=$11,scan_interval_override=$12,public_label=$13,generation=generation+$14,schedule_revision=schedule_revision+$15,allow_http_fallback=$16,health_policy=$17 WHERE domain=$1")
        .bind(&domain).bind(after["tags"].as_str().unwrap_or_default()).bind(after["unit_owner"].as_str()).bind(after["pic_name"].as_str()).bind(after["pic_contact"].as_str()).bind(after["description"].as_str()).bind(after["environment"].as_str()).bind(after["is_public"].as_bool().unwrap_or(true)).bind(after["is_active"].as_bool().unwrap_or(true)).bind(after["in_use"].as_bool().unwrap_or(true)).bind(after["service_type"].as_str()).bind(after["scan_interval_override"].as_i64().map(|v|v as i32)).bind(after["public_label"].as_str()).bind(i64::from(changed_generation)).bind(i64::from(changed_schedule)).bind(after["allow_http_fallback"].as_bool().unwrap_or(false)).bind(after["health_policy"].as_str().unwrap_or("legacy_lt500")).execute(&mut *tx).await.map_err(|_|ApiError::storage())?;
    if changed_generation || changed_schedule {
        lifecycle(&mut tx, &domain, &principal.username, "domain.update").await?;
    }
    audit::record(
        &mut tx,
        &principal.username,
        "domain.update",
        &domain,
        &json!({"generation_changed":changed_generation,"schedule_changed":changed_schedule}),
    )
    .await?;
    let row = sqlx::query_scalar::<_, Value>(
        "SELECT to_jsonb(d) FROM monitored_domains d WHERE domain=$1",
    )
    .bind(&domain)
    .fetch_one(&mut *tx)
    .await
    .map_err(|_| ApiError::storage())?;
    tx.commit().await.map_err(|_| ApiError::storage())?;
    Ok(Json(view(row)))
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
    let mut tx = state.pool.begin().await.map_err(|_| ApiError::storage())?;
    let _: i64 =
        sqlx::query_scalar("SELECT revision FROM config_state WHERE singleton=true FOR UPDATE")
            .fetch_one(&mut *tx)
            .await
            .map_err(|_| ApiError::storage())?;
    let updated=sqlx::query("UPDATE monitored_domains SET retired_at=now(),is_active=false,generation=generation+1,schedule_revision=schedule_revision+1 WHERE domain=$1 AND retired_at IS NULL AND managed=true").bind(&domain).execute(&mut *tx).await.map_err(|_|ApiError::storage())?;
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
    .map_err(|_| ApiError::storage())?;
    tx.commit().await.map_err(|_| ApiError::storage())?;
    Ok(Json(
        json!({"removed":domain,"total":total,"purged_history":0}),
    ))
}
pub(crate) async fn lifecycle(
    conn: &mut PgConnection,
    domain: &str,
    actor: &str,
    action: &str,
) -> Result<(), ApiError> {
    sqlx::query("INSERT INTO monitor_lifecycle_events(domain_id,generation,effective_at,is_active,in_use,retired,interval_seconds,schedule_revision,config_revision,action,actor) SELECT domain_id,generation,GREATEST(clock_timestamp(),COALESCE((SELECT max(effective_at)+interval '1 microsecond' FROM monitor_lifecycle_events e WHERE e.domain_id=d.domain_id),'-infinity'::timestamptz)),is_active,in_use,retired_at IS NOT NULL,COALESCE(scan_interval_override,(SELECT (value::jsonb)::integer FROM app_config WHERE key='scheduler_interval'),60),schedule_revision,(SELECT revision FROM config_state WHERE singleton=true),$3,$2 FROM monitored_domains d WHERE domain=$1")
        .bind(domain).bind(actor).bind(action).execute(conn).await.map_err(|_|ApiError::storage())?;
    Ok(())
}
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/monitor/domains", get(list).post(add))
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
