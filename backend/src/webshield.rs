use crate::{app::AppState, audit, auth::Principal, error::ApiError};
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::{PgConnection, Row};
use std::time::{Duration, Instant};
use uuid::Uuid;

fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn bounded(s: &str, max: usize) -> bool {
    !s.trim().is_empty() && s.len() <= max && !s.chars().any(char::is_control)
}
fn paths(v: &[String]) -> bool {
    v.len() <= 32
        && v.iter()
            .all(|s| s.starts_with('/') && bounded(s, 1024) && !s.split('/').any(|p| p == ".."))
}
fn secret() -> String {
    use base64::Engine;
    use rand::RngCore;
    let mut b = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut b);
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b)
}
async fn agent(c: &mut PgConnection, h: &HeaderMap) -> Result<Uuid, ApiError> {
    let k = h
        .get("x-api-key")
        .and_then(|v| v.to_str().ok())
        .filter(|k| k.len() >= 32 && k.len() <= 128)
        .ok_or_else(ApiError::unauthorized)?;
    let id = sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM agents WHERE api_key_hash=$1 AND revoked_at IS NULL FOR SHARE",
    )
    .bind(hash(k.as_bytes()))
    .fetch_optional(&mut *c)
    .await
    .map_err(|_| ApiError::storage())?
    .ok_or_else(ApiError::unauthorized)?;
    let count=sqlx::query_scalar::<_,i32>("INSERT INTO webshield_rate_limits(agent_id,requests) VALUES($1,1) ON CONFLICT(agent_id) DO UPDATE SET requests=CASE WHEN webshield_rate_limits.window_at < now()-interval '1 minute' THEN 1 ELSE webshield_rate_limits.requests+1 END,window_at=CASE WHEN webshield_rate_limits.window_at < now()-interval '1 minute' THEN now() ELSE webshield_rate_limits.window_at END RETURNING requests").bind(id).fetch_one(c).await.map_err(|_|ApiError::storage())?;
    if count > 120 {
        return Err(ApiError::new(
            StatusCode::TOO_MANY_REQUESTS,
            "AGENT_RATE_LIMIT",
            "Agent request rate exceeded",
        ));
    }
    Ok(id)
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Register {
    name: String,
    server_hostname: Option<String>,
    server_ip: Option<String>,
    watch_dirs: Option<Vec<String>>,
}
async fn register(
    State(s): State<AppState>,
    u: Principal,
    Json(r): Json<Register>,
) -> Result<Response, ApiError> {
    u.require_admin()?;
    if !bounded(&r.name, 255)
        || r.server_hostname.as_ref().is_some_and(|x| !bounded(x, 255))
        || r.server_ip
            .as_ref()
            .is_some_and(|x| x.parse::<std::net::IpAddr>().is_err())
        || r.watch_dirs.as_ref().is_some_and(|v| !paths(v))
    {
        return Err(ApiError::validation());
    }
    let key = secret();
    let mut t = s.pool.begin().await.map_err(|_| ApiError::storage())?;
    let id=sqlx::query_scalar::<_,Uuid>("INSERT INTO agents(name,server_hostname,server_ip,watch_dirs,api_key_hash,status) VALUES($1,$2,$3,$4,$5,'pending') RETURNING id").bind(r.name).bind(r.server_hostname).bind(r.server_ip).bind(json!(r.watch_dirs.unwrap_or_default())).bind(hash(key.as_bytes())).fetch_one(&mut *t).await.map_err(|_|ApiError::storage())?;
    audit::record(
        &mut t,
        &u.username,
        "webshield.agent.register",
        &id.to_string(),
        &json!({}),
    )
    .await?;
    t.commit().await.map_err(|_| ApiError::storage())?;
    Ok((
        StatusCode::CREATED,
        [("cache-control", "no-store")],
        Json(json!({"agent_id":id,"api_key":key})),
    )
        .into_response())
}
fn agent_health_config(value: &Value) -> Value {
    let mut result = serde_json::Map::new();
    for key in ["rule_version", "spool_pending"] {
        if value
            .get(key)
            .and_then(Value::as_i64)
            .is_some_and(|n| n >= 0)
        {
            result.insert(key.into(), value[key].clone());
        }
    }
    for key in ["capabilities", "unsupported"] {
        if value
            .get(key)
            .and_then(Value::as_array)
            .is_some_and(|items| {
                items.len() <= 16
                    && items
                        .iter()
                        .all(|v| v.as_str().is_some_and(|s| bounded(s, 40)))
            })
        {
            result.insert(key.into(), value[key].clone());
        }
    }
    Value::Object(result)
}
fn valid_legacy_health_config(value: &Value) -> bool {
    value.as_object().is_some_and(|object| {
        object.iter().all(|(key, value)| {
            ["rule_version", "spool_pending"].contains(&key.as_str())
                && value.as_i64().is_some_and(|n| n >= 0)
        })
    })
}
async fn agents(State(s): State<AppState>, _: Principal) -> Result<Json<Value>, ApiError> {
    // Bound the SQL projection before materializing legacy JSON; stored config remains unchanged.
    let mut rows=sqlx::query_scalar::<_,Value>("SELECT jsonb_build_object('id',id,'name',name,'hostname',server_hostname,'ip',server_ip,'status',CASE WHEN revoked_at IS NOT NULL THEN 'revoked' WHEN last_heartbeat IS NULL THEN 'pending' WHEN last_heartbeat>=now()-interval '5 minutes' THEN 'online' ELSE 'offline' END,'last_heartbeat',last_heartbeat,'version',agent_version,'watch_dirs',coalesce(watch_dirs,'[]'),'config',jsonb_build_object('rule_version',CASE WHEN jsonb_typeof(config->'rule_version')='number' AND octet_length(config->>'rule_version')<=20 THEN config->'rule_version' ELSE NULL END,'spool_pending',CASE WHEN jsonb_typeof(config->'spool_pending')='number' AND octet_length(config->>'spool_pending')<=20 THEN config->'spool_pending' ELSE NULL END,'capabilities',CASE WHEN jsonb_typeof(config->'capabilities')='array' THEN CASE WHEN jsonb_array_length(config->'capabilities')<=16 AND NOT EXISTS(SELECT 1 FROM jsonb_array_elements(config->'capabilities') x WHERE jsonb_typeof(x)<>'string' OR octet_length(x#>>'{}') NOT BETWEEN 1 AND 40) THEN config->'capabilities' ELSE NULL END ELSE NULL END,'unsupported',CASE WHEN jsonb_typeof(config->'unsupported')='array' THEN CASE WHEN jsonb_array_length(config->'unsupported')<=16 AND NOT EXISTS(SELECT 1 FROM jsonb_array_elements(config->'unsupported') x WHERE jsonb_typeof(x)<>'string' OR octet_length(x#>>'{}') NOT BETWEEN 1 AND 40) THEN config->'unsupported' ELSE NULL END ELSE NULL END),'key_revision',key_revision) FROM agents ORDER BY created_at DESC LIMIT 1001").fetch_all(&s.pool).await.map_err(|_|ApiError::storage())?;
    if rows.len() > 1000 {
        return Err(ApiError::validation());
    }
    for row in &mut rows {
        row["config"] = agent_health_config(&row["config"]);
    }
    Ok(Json(json!(rows)))
}
async fn revoke(
    State(s): State<AppState>,
    u: Principal,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    u.require_admin()?;
    let mut t = s.pool.begin().await.map_err(|_| ApiError::storage())?;
    if sqlx::query("UPDATE agents SET revoked_at=now(),status='revoked',key_revision=key_revision+1 WHERE id=$1").bind(id).execute(&mut *t).await.map_err(|_|ApiError::storage())?.rows_affected()==0{return Err(ApiError::not_found());}
    audit::record(
        &mut t,
        &u.username,
        "webshield.agent.revoke",
        &id.to_string(),
        &json!({}),
    )
    .await?;
    t.commit().await.map_err(|_| ApiError::storage())?;
    Ok(Json(json!({"deleted":id,"revoked":true})))
}
async fn rotate(
    State(s): State<AppState>,
    u: Principal,
    Path(id): Path<Uuid>,
) -> Result<Response, ApiError> {
    u.require_admin()?;
    let k = secret();
    let mut t = s.pool.begin().await.map_err(|_| ApiError::storage())?;
    if sqlx::query("UPDATE agents SET api_key_hash=$2,key_revision=key_revision+1,revoked_at=NULL,last_heartbeat=NULL,status='pending' WHERE id=$1").bind(id).bind(hash(k.as_bytes())).execute(&mut *t).await.map_err(|_|ApiError::storage())?.rows_affected()==0{return Err(ApiError::not_found());}
    audit::record(
        &mut t,
        &u.username,
        "webshield.agent.rotate",
        &id.to_string(),
        &json!({}),
    )
    .await?;
    t.commit().await.map_err(|_| ApiError::storage())?;
    Ok((
        [("cache-control", "no-store")],
        Json(json!({"agent_id":id,"api_key":k})),
    )
        .into_response())
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Heartbeat {
    version: Option<String>,
    watch_dirs: Option<Vec<String>>,
    rule_version: Option<i64>,
    spool_pending: Option<i64>,
    capabilities: Option<Vec<String>>,
    unsupported: Option<Vec<String>>,
    id: Option<Uuid>,
    status: Option<String>,
    config: Option<Value>,
}
async fn heartbeat_inner(
    s: AppState,
    h: HeaderMap,
    r: Heartbeat,
    v2: bool,
) -> Result<Json<Value>, ApiError> {
    if (v2 && r.version.is_none())
        || r.version.as_ref().is_some_and(|v| !bounded(v, 20))
        || r.watch_dirs.as_ref().is_some_and(|v| !paths(v))
        || r.rule_version.is_some_and(|v| v < 0)
        || r.spool_pending.is_some_and(|v| v < 0)
        || r.capabilities
            .as_ref()
            .is_some_and(|v| v.len() > 16 || v.iter().any(|x| !bounded(x, 40)))
        || r.unsupported
            .as_ref()
            .is_some_and(|v| v.len() > 16 || v.iter().any(|x| !bounded(x, 40)))
        || (v2 && (r.id.is_some() || r.status.is_some() || r.config.is_some()))
    {
        return Err(ApiError::validation());
    }
    if r.config
        .as_ref()
        .is_some_and(|value| !valid_legacy_health_config(value))
    {
        return Err(ApiError::validation());
    }
    let mut t = s.pool.begin().await.map_err(|_| ApiError::storage())?;
    let id = agent(&mut t, &h).await?;
    if r.id.is_some_and(|x| x != id) {
        return Err(ApiError::forbidden());
    }
    let mut cfg = r.config.unwrap_or(json!({}));
    for (key, value) in [
        ("rule_version", json!(r.rule_version)),
        ("spool_pending", json!(r.spool_pending)),
        ("capabilities", json!(r.capabilities)),
        ("unsupported", json!(r.unsupported)),
    ] {
        if !value.is_null() {
            cfg[key] = value;
        }
    }

    let now=sqlx::query_scalar::<_,DateTime<Utc>>("UPDATE agents SET last_heartbeat=now(),status='online',agent_version=coalesce($2,agent_version),watch_dirs=coalesce($3,watch_dirs),config=coalesce(config,'{}')||$4 WHERE id=$1 RETURNING last_heartbeat").bind(id).bind(r.version).bind(r.watch_dirs.map(|v|json!(v))).bind(cfg).fetch_one(&mut *t).await.map_err(|_|ApiError::storage())?;
    t.commit().await.map_err(|_| ApiError::storage())?;
    Ok(Json(json!({"status":"ok","received_at":now})))
}
async fn heartbeat(
    State(s): State<AppState>,
    h: HeaderMap,
    Json(r): Json<Heartbeat>,
) -> Result<Json<Value>, ApiError> {
    heartbeat_inner(s, h, r, false).await
}
async fn heartbeat_v2(
    State(s): State<AppState>,
    h: HeaderMap,
    Json(r): Json<Heartbeat>,
) -> Result<Json<Value>, ApiError> {
    heartbeat_inner(s, h, r, true).await
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Event {
    event_id: Option<Uuid>,
    observed_at: Option<DateTime<Utc>>,
    event_type: Option<String>,
    file_path: String,
    file_hash: Option<String>,
    file_size: Option<i64>,
    risk_score: i32,
    risk_level: String,
    threat_type: Option<String>,
    yara_matches: Option<Vec<Value>>,
    ast_findings: Option<Vec<Value>>,
    entropy_score: Option<f64>,
    ml_confidence: Option<f64>,
    rule_version: Option<i64>,
    metadata: Option<Value>,
}
fn normalize_event(r: &Event, v2: bool) -> Result<(Value, String), ApiError> {
    let kind = r.event_type.as_deref().unwrap_or("file_content");
    let expected = match r.risk_score {
        0..=39 => "low",
        40..=59 => "medium",
        60..=79 => "high",
        80..=100 => "critical",
        _ => return Err(ApiError::validation()),
    };
    if !bounded(&r.file_path, 4096)
        || !r.file_path.starts_with('/')
        || r.file_path.split('/').any(|x| x == "..")
        || r.risk_level != expected
        || r.file_size.is_some_and(|n| n < 0 || n > i32::MAX as i64)
        || r.threat_type.as_ref().is_some_and(|x| !bounded(x, 50))
        || r.rule_version.is_some_and(|v| v < 0)
        || r.entropy_score
            .is_some_and(|v| !v.is_finite() || !(0.0..=8.0).contains(&v))
        || r.ml_confidence
            .is_some_and(|v| !v.is_finite() || !(0.0..=1.0).contains(&v))
        || !["file_content", "deleted", "unreadable"].contains(&kind)
    {
        return Err(ApiError::validation());
    }
    if v2
        && (r.event_id.is_none()
            || r.observed_at.is_none()
            || r.observed_at
                .is_some_and(|t| t > Utc::now() + chrono::Duration::minutes(5)))
    {
        return Err(ApiError::validation());
    }
    if kind == "file_content" && v2 && (r.file_size.is_none() || r.file_hash.is_none()) {
        return Err(ApiError::validation());
    }
    if r.file_hash.as_ref().is_some_and(|s| {
        s.len() != 64
            || !s
                .bytes()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
    }) || (kind != "file_content" && (r.file_hash.is_some() || r.risk_score != 0))
    {
        return Err(ApiError::validation());
    }
    let mut matches = r.yara_matches.clone().unwrap_or_default();
    let legacy = matches.iter().all(Value::is_string) && !matches.is_empty();
    if matches.len() > 128 || r.ast_findings.as_ref().is_some_and(|a| a.len() > 128) {
        return Err(ApiError::validation());
    }
    if legacy {
        if v2 {
            return Err(ApiError::validation());
        }
        for v in &mut matches {
            let n = v.as_str().unwrap();
            if !bounded(n, 128) {
                return Err(ApiError::validation());
            }
            *v = json!({"rule":n});
        }
    } else if matches.iter().any(|v| {
        !v.is_object()
            || !v
                .get("rule")
                .and_then(Value::as_str)
                .is_some_and(|x| bounded(x, 128))
    }) {
        return Err(ApiError::validation());
    }
    if r.ast_findings
        .as_ref()
        .is_some_and(|v| v.iter().any(|x| !x.is_object()))
    {
        return Err(ApiError::validation());
    }
    let metadata = r.metadata.clone().unwrap_or(json!({}));
    if !metadata.is_object()
        || metadata.as_object().unwrap().keys().any(|k| {
            ![
                "analyzers",
                "unsupported",
                "file_extension",
                "reason",
                "source",
            ]
            .contains(&k.as_str())
        })
        || serde_json::to_vec(&metadata).unwrap_or_default().len() > 8192
    {
        return Err(ApiError::validation());
    }
    let value = json!({"event_id":r.event_id,"observed_at":r.observed_at,"event_type":kind,"file_path":r.file_path,"file_hash":r.file_hash,"file_size":r.file_size,"risk_score":r.risk_score,"risk_level":r.risk_level,"threat_type":r.threat_type,"yara_matches":matches,"ast_findings":r.ast_findings.clone().unwrap_or_default(),"entropy_score":r.entropy_score,"ml_confidence":r.ml_confidence,"rule_version":r.rule_version,"metadata":metadata});
    if serde_json::to_vec(&value).unwrap_or_default().len() > 256 * 1024 {
        return Err(ApiError::new(
            StatusCode::PAYLOAD_TOO_LARGE,
            "PAYLOAD_TOO_LARGE",
            "Event exceeds limit",
        ));
    }
    Ok((
        value,
        if legacy {
            "name_only_legacy"
        } else if v2 {
            "agent_v2"
        } else {
            "agent_v1"
        }
        .into(),
    ))
}
async fn ingest_inner(s: AppState, h: HeaderMap, r: Event, v2: bool) -> Result<Response, ApiError> {
    let (mut v, detail) = normalize_event(&r, v2)?;
    let digest = hash(&crate::canonical::bytes(&v).map_err(|_| ApiError::validation())?);
    crate::redaction::evidence(&mut v);
    let mut t = s.pool.begin().await.map_err(|_| ApiError::storage())?;
    let aid = agent(&mut t, &h).await?;
    // Serialize each agent's event insertion so concurrent replay gets one durable ack identity.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 820))")
        .bind(aid.to_string())
        .execute(&mut *t)
        .await
        .map_err(|_| ApiError::storage())?;
    if let Some(eid) = r.event_id
        && let Some(row)=sqlx::query("SELECT id,payload_sha256,scanned_at FROM scan_results WHERE agent_id=$1 AND event_id=$2").bind(aid).bind(eid).fetch_optional(&mut *t).await.map_err(|_|ApiError::storage())?{if row.get::<Option<String>,_>("payload_sha256").as_deref()!=Some(&digest){return Err(ApiError::conflict("EVENT_PAYLOAD_CONFLICT","Event identity already has another payload"));}let id:Uuid=row.get("id");let at:DateTime<Utc>=row.get("scanned_at");t.commit().await.map_err(|_|ApiError::storage())?;return Ok(Json(json!({"id":id,"result_id":id,"event_id":eid,"status":"duplicate","received_at":at})).into_response());}
    let row=sqlx::query("INSERT INTO scan_results(agent_id,event_id,event_type,observed_at,payload_sha256,evidence_detail,rule_version,file_path,file_hash,file_size,risk_score,risk_level,threat_type,yara_matches,ast_findings,entropy_score,ml_confidence,metadata_json,status) VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,'pending') RETURNING id,scanned_at").bind(aid).bind(r.event_id).bind(v["event_type"].as_str()).bind(r.observed_at).bind(digest).bind(detail).bind(r.rule_version).bind(v["file_path"].as_str()).bind(r.file_hash).bind(r.file_size.map(|x|x as i32)).bind(r.risk_score).bind(&r.risk_level).bind(r.threat_type).bind(&v["yara_matches"]).bind(&v["ast_findings"]).bind(r.entropy_score).bind(r.ml_confidence).bind(&v["metadata"]).fetch_one(&mut *t).await.map_err(|_|ApiError::storage())?;
    let id: Uuid = row.get("id");
    let at: DateTime<Utc> = row.get("scanned_at");
    if r.risk_score >= 60 {
        sqlx::query("INSERT INTO alerts_webshield(scan_result_id,level,message) VALUES($1,$2,$3)")
            .bind(id)
            .bind(&r.risk_level)
            .bind("Agent evidence requires operator review; score is not proof of malware")
            .execute(&mut *t)
            .await
            .map_err(|_| ApiError::storage())?;
    }
    if r.risk_score >= 60 {
        sqlx::query("INSERT INTO alert_outbox(event_id,event_key,domain,payload,severity,event_type,status) VALUES($1,$2,'webshield',$3,$4,'webshield_evidence','pending') ON CONFLICT(event_key) WHERE event_key IS NOT NULL DO NOTHING").bind(Uuid::new_v4()).bind(format!("webshield:{id}")).bind(format!("WebShield agent evidence {} score {}. Result {} requires operator review; this is not proof of malware.",r.risk_level,r.risk_score,id)).bind(&r.risk_level).execute(&mut *t).await.map_err(|_|ApiError::storage())?;
    }
    t.commit().await.map_err(|_| ApiError::storage())?;
    Ok((StatusCode::CREATED,Json(json!({"id":id,"result_id":id,"event_id":r.event_id,"status":"stored","received_at":at}))).into_response())
}
async fn ingest(
    State(s): State<AppState>,
    h: HeaderMap,
    Json(r): Json<Event>,
) -> Result<Response, ApiError> {
    ingest_inner(s, h, r, false).await
}
async fn ingest_v2(
    State(s): State<AppState>,
    h: HeaderMap,
    Json(r): Json<Event>,
) -> Result<Response, ApiError> {
    ingest_inner(s, h, r, true).await
}
#[derive(Deserialize, Default)]
struct Filter {
    limit: Option<i64>,
    risk_level: Option<String>,
    agent_id: Option<Uuid>,
    threat_type: Option<String>,
}
async fn result_rows(
    s: &AppState,
    f: &Filter,
    detail: Option<Uuid>,
) -> Result<Vec<Value>, ApiError> {
    let limit = f.limit.unwrap_or(100);
    if !(1..=500).contains(&limit)
        || f.risk_level
            .as_ref()
            .is_some_and(|x| !["low", "medium", "high", "critical"].contains(&x.as_str()))
        || f.threat_type.as_ref().is_some_and(|x| !bounded(x, 50))
    {
        return Err(ApiError::validation());
    }
    let mut rows = sqlx::query_scalar::<_,Value>("SELECT (to_jsonb(r)-'payload_sha256') || jsonb_build_object('agent_name',coalesce(a.name,'Unknown'),'server_hostname',a.server_hostname,'metadata',r.metadata_json,'filesystem_action_confirmed',false) FROM scan_results r LEFT JOIN agents a ON a.id=r.agent_id WHERE ($1::uuid IS NULL OR r.agent_id=$1) AND ($2::text IS NULL OR r.risk_level=$2) AND ($3::text IS NULL OR r.threat_type=$3) AND ($4::uuid IS NULL OR r.id=$4) ORDER BY r.scanned_at DESC,r.id LIMIT $5").bind(f.agent_id).bind(&f.risk_level).bind(&f.threat_type).bind(detail).bind(limit).fetch_all(&s.pool).await.map_err(|_|ApiError::storage())?;
    rows.iter_mut().for_each(crate::redaction::evidence);
    Ok(rows)
}
async fn results(
    State(s): State<AppState>,
    _: Principal,
    Query(f): Query<Filter>,
) -> Result<Json<Value>, ApiError> {
    Ok(Json(json!(result_rows(&s, &f, None).await?)))
}
async fn result(
    State(s): State<AppState>,
    _: Principal,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    Ok(Json(
        result_rows(&s, &Filter::default(), Some(id))
            .await?
            .pop()
            .ok_or_else(ApiError::not_found)?,
    ))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Action {
    action: String,
    reason: String,
}
async fn action(
    State(s): State<AppState>,
    u: Principal,
    Path(id): Path<Uuid>,
    Json(r): Json<Action>,
) -> Result<Json<Value>, ApiError> {
    u.require_admin()?;
    if ["quarantine", "quarantined"].contains(&r.action.as_str()) {
        return Err(ApiError::conflict(
            "ACTION_NOT_AVAILABLE",
            "Filesystem actions require a verified agent command acknowledgement",
        ));
    }
    if !["fp", "whitelist", "acknowledge"].contains(&r.action.as_str()) || !bounded(&r.reason, 1000)
    {
        return Err(ApiError::validation());
    }
    let mut t = s.pool.begin().await.map_err(|_| ApiError::storage())?;
    let prev = sqlx::query_scalar::<_, Option<String>>(
        "SELECT status FROM scan_results WHERE id=$1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *t)
    .await
    .map_err(|_| ApiError::storage())?
    .ok_or_else(ApiError::not_found)?;
    sqlx::query("UPDATE scan_results SET status=$2 WHERE id=$1")
        .bind(id)
        .bind(&r.action)
        .execute(&mut *t)
        .await
        .map_err(|_| ApiError::storage())?;
    sqlx::query("UPDATE alerts_webshield SET acknowledged=true,acknowledged_by=$2,acknowledged_at=now() WHERE scan_result_id=$1").bind(id).bind(&u.username).execute(&mut *t).await.map_err(|_|ApiError::storage())?;
    audit::record(&mut t,&u.username,"webshield.result.triage",&id.to_string(),&json!({"previous":prev,"action":r.action,"reason_supplied":true,"filesystem_action_confirmed":false})).await?;
    t.commit().await.map_err(|_| ApiError::storage())?;
    Ok(Json(
        json!({"status":"updated","action":r.action,"filesystem_action_confirmed":false}),
    ))
}
async fn stats(State(s): State<AppState>, _: Principal) -> Result<Json<Value>, ApiError> {
    let v=sqlx::query_scalar::<_,Value>("SELECT jsonb_build_object('agents',jsonb_build_object('total',(SELECT count(*) FROM agents),'online',(SELECT count(*) FROM agents WHERE revoked_at IS NULL AND last_heartbeat>=now()-interval '5 minutes')),'scans',jsonb_build_object('total',(SELECT count(*) FROM scan_results),'critical_alerts',(SELECT count(*) FROM alerts_webshield WHERE NOT acknowledged AND level='critical'),'quarantined',0),'last_scan_time',(SELECT max(scanned_at) FROM scan_results),'filesystem_actions_available',false,'risk_map',(SELECT coalesce(jsonb_agg(v),'[]') FROM (SELECT jsonb_build_object('agent_id',a.id,'agent_name',a.name,'high_risks',count(r.id)) v FROM agents a LEFT JOIN scan_results r ON r.agent_id=a.id AND r.risk_score>=80 AND r.status<>'fp' GROUP BY a.id LIMIT 1000) q))").fetch_one(&s.pool).await.map_err(|_|ApiError::storage())?;
    Ok(Json(v))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Rule {
    name: Option<String>,
    content: Option<String>,
    category: Option<String>,
    is_active: Option<bool>,
}
async fn rules(State(s): State<AppState>, _: Principal) -> Result<Json<Value>, ApiError> {
    let rows = sqlx::query_scalar::<_, Value>(
        "SELECT to_jsonb(r) FROM yara_rules r ORDER BY name LIMIT 257",
    )
    .fetch_all(&s.pool)
    .await
    .map_err(|_| ApiError::storage())?;
    if rows.len() > 256 {
        return Err(ApiError::validation());
    }
    Ok(Json(json!(rows)))
}
fn compile_rules(rules: &Value) -> Result<(), ApiError> {
    static COMPILER: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _compiler = COMPILER.try_lock().map_err(|_| {
        ApiError::new(
            StatusCode::TOO_MANY_REQUESTS,
            "RULE_COMPILER_BUSY",
            "Another rule batch is compiling",
        )
    })?;
    let compiler = std::env::var("APPMON_RULE_CHECK_PATH")
        .unwrap_or_else(|_| "/usr/local/bin/appmon-rule-check".into());
    if !std::path::Path::new(&compiler).is_absolute() {
        return Err(ApiError::validation());
    }
    let dir = std::env::temp_dir().join(format!("appmon-yara-{}", Uuid::new_v4()));
    std::fs::create_dir(&dir).map_err(|_| ApiError::storage())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))
            .map_err(|_| ApiError::storage())?;
    }
    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(dir.clone());
    let sources = rules
        .as_array()
        .ok_or_else(ApiError::validation)?
        .iter()
        .map(|v| v["content"].as_str().ok_or_else(ApiError::validation))
        .collect::<Result<Vec<_>, _>>()?;
    if sources.len() > 256
        || sources.iter().map(|s| s.len()).sum::<usize>() > 1024 * 1024
        || sources.iter().any(|s| s.contains("include"))
    {
        return Err(ApiError::validation());
    }
    // Feed each source separately, exactly as the agent does. No compiled artifact.
    let input = dir.join("batch.json");
    let bytes = serde_json::to_vec(&sources).map_err(|_| ApiError::storage())?;
    std::fs::write(&input, bytes).map_err(|_| ApiError::storage())?;
    let file = std::fs::File::open(&input).map_err(|_| ApiError::storage())?;
    let mut child = std::process::Command::new(compiler)
        .env_clear()
        .stdin(file)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|_| {
            ApiError::new(
                StatusCode::SERVICE_UNAVAILABLE,
                "RULE_COMPILER_UNAVAILABLE",
                "Rule compiler is unavailable; manifest was not changed",
            )
        })?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                return if status.success() {
                    Ok(())
                } else {
                    Err(ApiError::new(
                        StatusCode::UNPROCESSABLE_ENTITY,
                        "RULE_COMPILE_FAILED",
                        "Rule batch failed compilation; manifest was not changed",
                    ))
                };
            }
            Ok(None) if start.elapsed() < Duration::from_secs(3) => {
                std::thread::sleep(Duration::from_millis(10))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(ApiError::new(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "RULE_COMPILE_TIMEOUT",
                    "Rule compilation exceeded budget",
                ));
            }
        }
    }
}
async fn publish(c: &mut PgConnection) -> Result<(), ApiError> {
    let rows=sqlx::query_scalar::<_,Value>("SELECT jsonb_build_object('name',name,'content',content) FROM yara_rules WHERE is_active ORDER BY name LIMIT 257").fetch_all(&mut *c).await.map_err(|_|ApiError::storage())?;
    if rows.len() > 256
        || rows
            .iter()
            .map(|v| v["content"].as_str().map_or(0, str::len))
            .sum::<usize>()
            > 1024 * 1024
    {
        return Err(ApiError::validation());
    }
    let rules = json!(rows);
    if !rows.is_empty() {
        let copy = rules.clone();
        tokio::task::spawn_blocking(move || compile_rules(&copy))
            .await
            .map_err(|_| ApiError::storage())??;
    }
    let version = sqlx::query_scalar::<_, i64>(
        "SELECT version+1 FROM webshield_rule_manifest WHERE singleton FOR UPDATE",
    )
    .fetch_one(&mut *c)
    .await
    .map_err(|_| ApiError::storage())?;
    let manifest = json!({"version":version,"rules":rules});
    let digest = hash(&crate::canonical::bytes(&manifest).map_err(|_| ApiError::storage())?);
    sqlx::query("UPDATE webshield_rule_manifest SET version=$1,sha256=$2,rules=$3 WHERE singleton")
        .bind(version)
        .bind(digest)
        .bind(&manifest["rules"])
        .execute(&mut *c)
        .await
        .map_err(|_| ApiError::storage())?;
    sqlx::query("UPDATE yara_rules SET validation_status=CASE WHEN is_active THEN 'compiled_yara' ELSE 'draft' END").execute(c).await.map_err(|_|ApiError::storage())?;
    Ok(())
}
async fn change_rule(
    s: AppState,
    u: Principal,
    id: Option<Uuid>,
    r: Option<Rule>,
) -> Result<Json<Value>, ApiError> {
    u.require_admin()?;
    if r.as_ref()
        .and_then(|rule| rule.content.as_ref())
        .is_some_and(|source| source.contains('\0'))
    {
        return Err(ApiError::validation());
    }
    let _rate = s
        .operations
        .admit(crate::rate_limit::Operation::RuleCompile, u.user_id, 1)?;
    let mut t = s.pool.begin().await.map_err(|_| ApiError::storage())?;
    sqlx::query("SELECT pg_advisory_xact_lock(8200011)")
        .execute(&mut *t)
        .await
        .map_err(|_| ApiError::storage())?;
    let id = if let Some(id) = id {
        if let Some(r) = r {
            if r.name.is_some()
                || r.content
                    .as_ref()
                    .is_some_and(|x| x.trim().is_empty() || x.len() > 64 * 1024)
                || r.category.as_ref().is_some_and(|x| !bounded(x, 50))
            {
                return Err(ApiError::validation());
            }
            if sqlx::query("UPDATE yara_rules SET content=coalesce($2,content),category=coalesce($3,category),is_active=coalesce($4,is_active),version=version+1,updated_at=now() WHERE id=$1").bind(id).bind(r.content).bind(r.category).bind(r.is_active).execute(&mut *t).await.map_err(|_|ApiError::storage())?.rows_affected()==0{return Err(ApiError::not_found());}
        } else if sqlx::query("DELETE FROM yara_rules WHERE id=$1")
            .bind(id)
            .execute(&mut *t)
            .await
            .map_err(|_| ApiError::storage())?
            .rows_affected()
            == 0
        {
            return Err(ApiError::not_found());
        }
        id
    } else {
        let r = r.ok_or_else(ApiError::validation)?;
        let name = r.name.ok_or_else(ApiError::validation)?;
        let content = r.content.ok_or_else(ApiError::validation)?;
        if !bounded(&name, 128)
            || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
            || content.trim().is_empty()
            || content.len() > 64 * 1024
            || r.category.as_ref().is_some_and(|x| !bounded(x, 50))
        {
            return Err(ApiError::validation());
        }
        sqlx::query_scalar::<_,Uuid>("INSERT INTO yara_rules(name,content,category,is_active,created_by) VALUES($1,$2,$3,$4,$5) RETURNING id").bind(name).bind(content).bind(r.category.unwrap_or_else(||"generic".into())).bind(r.is_active.unwrap_or(true)).bind(&u.username).fetch_one(&mut *t).await.map_err(|e|if e.as_database_error().is_some_and(|d|d.is_unique_violation()){ApiError::conflict("RULE_NAME_CONFLICT","Rule name already exists")}else{ApiError::storage()})?
    };
    if let Some(content) =
        sqlx::query_scalar::<_, String>("SELECT content FROM yara_rules WHERE id=$1")
            .bind(id)
            .fetch_optional(&mut *t)
            .await
            .map_err(|_| ApiError::storage())?
    {
        let batch = json!([{"content":content}]);
        tokio::task::spawn_blocking(move || compile_rules(&batch))
            .await
            .map_err(|_| ApiError::storage())??;
    }
    publish(&mut t).await?;
    audit::record(
        &mut t,
        &u.username,
        "webshield.rules.publish",
        &id.to_string(),
        &json!({}),
    )
    .await?;
    let version =
        sqlx::query_scalar::<_, i64>("SELECT version FROM webshield_rule_manifest WHERE singleton")
            .fetch_one(&mut *t)
            .await
            .map_err(|_| ApiError::storage())?;
    t.commit().await.map_err(|_| ApiError::storage())?;
    Ok(Json(json!({"id":id,"deleted":id,"version":version})))
}
async fn create_rule(
    State(s): State<AppState>,
    u: Principal,
    Json(r): Json<Rule>,
) -> Result<Json<Value>, ApiError> {
    let name = r.name.clone();
    let Json(mut response) = change_rule(s, u, None, Some(r)).await?;
    response["name"] = json!(name);
    Ok(Json(response))
}
async fn update_rule(
    State(s): State<AppState>,
    u: Principal,
    Path(id): Path<Uuid>,
    Json(r): Json<Rule>,
) -> Result<Json<Value>, ApiError> {
    change_rule(s, u, Some(id), Some(r)).await
}
async fn delete_rule(
    State(s): State<AppState>,
    u: Principal,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    change_rule(s, u, Some(id), None).await
}
#[derive(Deserialize)]
struct SyncQuery {
    version: Option<i64>,
}
async fn sync(
    State(s): State<AppState>,
    h: HeaderMap,
    Query(q): Query<SyncQuery>,
) -> Result<Response, ApiError> {
    if q.version.is_some_and(|v| v < 0) {
        return Err(ApiError::validation());
    }
    let mut t = s.pool.begin().await.map_err(|_| ApiError::storage())?;
    agent(&mut t, &h).await?;
    let row =
        sqlx::query("SELECT version,sha256,rules FROM webshield_rule_manifest WHERE singleton")
            .fetch_one(&mut *t)
            .await
            .map_err(|_| ApiError::storage())?;
    let version: i64 = row.get("version");
    let rules: Value = row.get("rules");
    let digest = if version == 0 {
        hash(&crate::canonical::bytes(&json!({"rules":rules,"version":version})).unwrap())
    } else {
        row.get("sha256")
    };
    let etag = format!("\"{digest}\"");
    t.commit().await.map_err(|_| ApiError::storage())?;
    if h.get("if-none-match").and_then(|v| v.to_str().ok()) == Some(&etag) {
        return Ok((StatusCode::NOT_MODIFIED, [("etag", etag)]).into_response());
    }
    Ok(([("etag",etag),("cache-control","no-store".into())],Json(json!({"version":version,"sha256":digest,"rules":rules,"compiler":"yara","yara_x_compatibility":"requires_phase9_validation"}))).into_response())
}
async fn report(
    State(s): State<AppState>,
    principal: Principal,
    Query(mut f): Query<Filter>,
) -> Result<Response, ApiError> {
    let _rate = s
        .operations
        .admit(crate::rate_limit::Operation::Report, principal.user_id, 1)?;
    f.limit = Some(f.limit.unwrap_or(100));
    let data = result_rows(&s, &f, None).await?;
    let rows = data
        .iter()
        .map(|v| {
            vec![
                v["id"].as_str().unwrap_or("unknown").to_owned(),
                format!(
                    "{} / {}",
                    v["risk_score"],
                    v["risk_level"].as_str().unwrap_or("unknown")
                ),
                v["status"].as_str().unwrap_or("unknown").to_owned(),
            ]
        })
        .collect();
    crate::reports::render("WebShield Evidence Report",vec![format!("Recent-N scope: at most {} committed records; not a complete lifetime report.",f.limit.unwrap_or(100)),"Agent evidence/score is not a malware verdict. Triage does not confirm filesystem actions.".into()],vec![("Result ID",49),("Score / level",20),("Triage",18)],rows,Utc::now(),"attachment; filename=\"AppMon-WebShield.pdf\"").await
}
async fn v2_response_id(request: axum::extract::Request, next: axum::middleware::Next) -> Response {
    let request_id = request.extensions().get::<String>().cloned();
    let response = next.run(request).await;
    if response.status() == StatusCode::NOT_MODIFIED || !response.status().is_success() {
        return response;
    }
    let Some(request_id) = request_id else {
        return response;
    };
    let (parts, body) = response.into_parts();
    let Ok(bytes) = axum::body::to_bytes(body, 8 * 1024 * 1024).await else {
        return ApiError::storage().into_response();
    };
    let Ok(mut value) = serde_json::from_slice::<Value>(&bytes) else {
        return Response::from_parts(parts, axum::body::Body::from(bytes));
    };
    if let Some(object) = value.as_object_mut() {
        object.insert("request_id".into(), json!(request_id));
    }
    let mut parts = parts;
    parts.headers.remove(axum::http::header::CONTENT_LENGTH);
    Response::from_parts(
        parts,
        axum::body::Body::from(serde_json::to_vec(&value).unwrap_or_default()),
    )
}
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/v1/webshield/agents", get(agents))
        .route("/v1/webshield/agents/register", post(register))
        .route("/v1/webshield/agents/{id}", axum::routing::delete(revoke))
        .route("/v1/webshield/agents/{id}/rotate", post(rotate))
        .route("/v1/webshield/agents/heartbeat", post(heartbeat))
        .route("/v1/webshield/results", get(results).post(ingest))
        .route("/v1/webshield/results/{id}", get(result))
        .route(
            "/v1/webshield/results/{id}/action",
            axum::routing::patch(action),
        )
        .route("/v1/webshield/rules", get(rules).post(create_rule))
        .route(
            "/v1/webshield/rules/{id}",
            axum::routing::put(update_rule).delete(delete_rule),
        )
        .route("/v1/webshield/dashboard/stats", get(stats))
        .route("/v1/webshield/reports/generate", post(report))
        .route("/webshield/report/generate", post(report))
        .merge(
            Router::new()
                .route("/v2/webshield/agents", post(register))
                .route("/v2/webshield/agents/heartbeat", post(heartbeat_v2))
                .route("/v2/webshield/results", post(ingest_v2))
                .route("/v2/webshield/rules/sync", get(sync))
                .layer(axum::middleware::from_fn(v2_response_id)),
        )
}
#[cfg(test)]
mod tests {
    use super::*;
    fn event() -> Event {
        serde_json::from_value(json!({"event_id":Uuid::new_v4(),"observed_at":"2026-11-28T00:00:00Z","file_path":"/var/www/a.php","file_hash":"a".repeat(64),"file_size":2,"risk_score":40,"risk_level":"medium","yara_matches":[{"rule":"Test"}]})).unwrap()
    }
    #[test]
    fn event_validation_and_legacy_evidence() {
        let mut r = event();
        assert!(normalize_event(&r, true).is_ok());
        r.risk_level = "critical".into();
        assert!(normalize_event(&r, true).is_err());
        r.risk_level = "medium".into();
        r.yara_matches = Some(vec![json!("Legacy")]);
        assert!(normalize_event(&r, true).is_err());
        let (v, d) = normalize_event(&r, false).unwrap();
        assert_eq!(d, "name_only_legacy");
        assert_eq!(v["yara_matches"][0]["rule"], "Legacy");
        r.metadata = Some(json!({"api_key":"secret"}));
        assert!(normalize_event(&r, false).is_err());
    }
    #[test]
    fn path_and_hash_limits() {
        assert!(paths(&["/var/www".into()]));
        assert!(!paths(&["/var/../etc".into()]));
        let mut r = event();
        r.file_hash = Some("G".repeat(64));
        assert!(normalize_event(&r, true).is_err());
        r = event();
        r.event_type = Some("deleted".into());
        assert!(normalize_event(&r, true).is_err());
        r.file_hash = None;
        r.risk_score = 0;
        r.risk_level = "low".into();
        assert!(normalize_event(&r, true).is_ok());
    }
    #[test]
    fn agent_health_projection_rejects_arbitrary_legacy_metadata() {
        let legacy = json!({"api_key":"synthetic-not-a-real-key","token":{"nested":"fixture"},"rule_version":{"nested":"fixture"},"spool_pending":7,"capabilities":["fim","yara_x"],"unsupported":["ml"]});
        assert_eq!(
            agent_health_config(&legacy),
            json!({"spool_pending":7,"capabilities":["fim","yara_x"],"unsupported":["ml"]})
        );
        for bad in [
            json!({"rule_version":-1}),
            json!({"rule_version":1.5}),
            json!({"spool_pending":"7"}),
            json!({"capabilities":[{}]}),
            json!({"unsupported":["x".repeat(41)]}),
            json!({"unsupported":vec!["ml";17]}),
            json!({"capabilities":[" "]}),
        ] {
            assert_eq!(agent_health_config(&bad), json!({}));
        }
        assert!(valid_legacy_health_config(
            &json!({"rule_version":0,"spool_pending":9})
        ));
        for bad in [
            json!({"rule_version":{"fixture":"nested"}}),
            json!({"spool_pending":"9"}),
            json!({"rule_version":-1}),
            json!({"rule_version":1.5}),
            json!({"unexpected":0}),
        ] {
            assert!(!valid_legacy_health_config(&bad));
        }
    }
    #[test]
    fn canonical_manifest_checksum() {
        assert_eq!(String::from_utf8(crate::canonical::bytes(&json!({"version":1,"rules":[{"name":"É","content":"rule A { condition: true }\\n"}]})).unwrap()).unwrap(),"{\"rules\":[{\"content\":\"rule A { condition: true }\\\\n\",\"name\":\"É\"}],\"version\":1}");
    }
}
/// Heuristics produce review evidence, never a malware or clean certification.
pub fn detect_blackbox(body: &str, url: &str) -> Value {
    let lower = body.to_ascii_lowercase();
    let mut findings = Vec::new();
    for keyword in [
        "slot gacor",
        "togel",
        "scatter hitam",
        "maxwin",
        "judi online",
    ] {
        if lower.contains(keyword) {
            findings.push(json!({"type":"gambling_keyword","keyword":keyword,"interpretation":"keyword occurrence requires context review"}));
        }
    }
    let mut offset = 0;
    while let Some(start) = lower[offset..].find("<iframe") {
        let begin = offset + start;
        let end = lower[begin..]
            .find('>')
            .map_or(lower.len(), |i| begin + i + 1);
        let tag = &lower[begin..end];
        let compact: String = tag
            .chars()
            .filter(|c| !c.is_whitespace() && *c != '\'' && *c != '"')
            .collect();
        if compact.contains("display:none")
            || compact.contains("visibility:hidden")
            || compact.contains("width=0")
        {
            findings.push(json!({"type":"hidden_iframe","byte_offset":begin,"interpretation":"hidden frame is suspicious context, not proof of compromise"}));
        }
        offset = end;
        if offset >= lower.len() || findings.len() >= 100 {
            break;
        }
    }
    let mut offset = 0;
    while let Some(start) = lower[offset..].find("<a ") {
        let begin = offset + start;
        let end = lower[begin..]
            .find('>')
            .map_or(lower.len(), |i| begin + i + 1);
        let tag = &lower[begin..end];
        if let Some(href) = tag.find("href") {
            let attr = &tag[href + 4..];
            if ["slot", "jackpot", "bet"].iter().any(|k| attr.contains(k)) {
                findings.push(json!({"type":"suspicious_link","byte_offset":begin,"interpretation":"link token may be benign; requires operator review"}));
            }
        }
        offset = end;
        if offset >= lower.len() || findings.len() >= 100 {
            break;
        }
    }
    let score = (findings.len() * 20).min(100);
    json!({"url":crate::redaction::origin(url),"findings_count":findings.len(),"findings":findings,"risk_score":score,"risk_level":if score>=80{"critical"}else if score>=60{"high"}else if score>=40{"medium"}else{"low"},"decision":"operator_review_required","analysis":"bounded_keyword_and_hidden_iframe_heuristics","malware_confirmed":false,"coverage":"HTML substring heuristics; script-generated or obfuscated content can evade detection"})
}
pub async fn persist_blackbox(
    c: &mut PgConnection,
    job_id: Uuid,
    url: &str,
    analysis: &Value,
) -> Result<Uuid, ApiError> {
    let full_result = analysis;
    let analysis = analysis.get("analysis").unwrap_or(analysis);
    let id=sqlx::query_scalar::<_,Uuid>("INSERT INTO scan_results(file_path,risk_score,risk_level,threat_type,metadata_json,evidence_detail,status,event_type) VALUES($1,$2,$3,'blackbox_heuristic',$4,'server_blackbox','pending','http_content') RETURNING id").bind(crate::redaction::origin(url)).bind(analysis["risk_score"].as_i64().unwrap_or(0) as i32).bind(analysis["risk_level"].as_str().unwrap_or("low")).bind(json!({"source":"security_job","job_id":job_id,"analysis":analysis,"scan":full_result})).fetch_one(&mut *c).await.map_err(|_|ApiError::storage())?;
    if analysis["risk_score"].as_i64().unwrap_or(0) >= 60 {
        sqlx::query("INSERT INTO alerts_webshield(scan_result_id,level,message) VALUES($1,$2,'Blackbox heuristic evidence requires operator review')").bind(id).bind(analysis["risk_level"].as_str().unwrap_or("high")).execute(&mut *c).await.map_err(|_|ApiError::storage())?;
        sqlx::query("INSERT INTO alert_outbox(event_id,event_key,domain,payload,severity,event_type,status) VALUES($1,$2,'webshield',$3,$4,'webshield_evidence','pending') ON CONFLICT(event_key) WHERE event_key IS NOT NULL DO NOTHING").bind(Uuid::new_v4()).bind(format!("webshield:{id}")).bind(format!("WebShield blackbox evidence result {id} requires operator review; not proof of malware.")).bind(analysis["risk_level"].as_str().unwrap_or("high")).execute(c).await.map_err(|_|ApiError::storage())?;
    }
    Ok(id)
}
#[cfg(test)]
mod corpus_tests {
    use super::*;
    #[test]
    fn blackbox_corpus_records_false_positive_and_negative_limits() {
        let cases = [
            ("<html>Hello world</html>", 0),
            ("İ<a href=\"/jackpot\">Test</a>", 1),
            ("<p>slot gacor</p>", 1),
            ("<iframe style='display: none' src='/frame'></iframe>", 1),
            ("<p>Security training discusses togel</p>", 1),
            ("<script>document.write(atob('dG9nZWw='))</script>", 0),
        ];
        for (body, n) in cases {
            assert_eq!(
                detect_blackbox(body, "https://fixture.invalid")["findings_count"],
                n
            );
        }
    }
    #[test]
    fn compile_rejects_include_before_process() {
        let e = compile_rules(&json!([{"content":"include \"/etc/passwd\""}])).unwrap_err();
        assert_eq!(e.status, StatusCode::UNPROCESSABLE_ENTITY);
    }
}
#[cfg(test)]
mod database_tests {
    use super::*;
    use crate::{
        auth::{AuthOptions, AuthService},
        configuration::ConfigurationService,
    };
    use std::{collections::BTreeMap, sync::Arc};
    #[tokio::test]
    #[ignore = "requires isolated phase3_ PostgreSQL database and appmon-rule-check"]
    async fn protocol_commit_replay_revoke_rules_and_triage() {
        let url = std::env::var("TEST_DATABASE_URL").unwrap();
        let db = url::Url::parse(&url).unwrap();
        assert!(db.path().starts_with("/phase3_"));
        assert!(matches!(db.host_str(), Some("127.0.0.1" | "localhost")));
        let admin_pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(2)
            .connect(&url)
            .await
            .unwrap();
        let schema = format!("webshield_{}", Uuid::new_v4().simple());
        sqlx::query(&format!("CREATE SCHEMA {schema}"))
            .execute(&admin_pool)
            .await
            .unwrap();
        let search = schema.clone();
        let pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(4)
            .after_connect(move |c, _| {
                let search = search.clone();
                Box::pin(async move {
                    sqlx::query("SELECT set_config('search_path',$1,false)")
                        .bind(format!("{search},public"))
                        .execute(c)
                        .await?;
                    Ok(())
                })
            })
            .connect(&url)
            .await
            .unwrap();
        crate::database::MIGRATOR.run(&pool).await.unwrap();
        let auth = Arc::new(
            AuthService::new(AuthOptions {
                signing_keys: BTreeMap::from([("test".into(), vec![19; 32])]),
                active_kid: "test".into(),
                issuer: "webshield".into(),
                audience: "webshield".into(),
                argon2_enabled: false,
                ttl_seconds: 3600,
            })
            .unwrap(),
        );
        let s = AppState::new(
            pool.clone(),
            auth,
            Arc::new(ConfigurationService::new([25; 32], "test".into()).unwrap()),
        );
        let admin = || Principal {
            user_id: Uuid::nil(),
            username: "fixture-admin".into(),
            role: "admin".into(),
            auth_revision: 1,
            session_id: None,
        };
        let key = secret();
        let aid: Uuid = sqlx::query_scalar(
            "INSERT INTO agents(name,api_key_hash) VALUES('fixture agent',$1) RETURNING id",
        )
        .bind(hash(key.as_bytes()))
        .fetch_one(&pool)
        .await
        .unwrap();
        let mut h = HeaderMap::new();
        h.insert("x-api-key", key.parse().unwrap());
        let legacy_config = json!({"api_key":"synthetic-never-return","nested":{"token":"fixture-only"},"rule_version":{"token":"fixture-only"},"spool_pending":7,"capabilities":["fim"],"unsupported":["ml"]});
        sqlx::query("UPDATE agents SET config=$2 WHERE id=$1")
            .bind(aid)
            .bind(&legacy_config)
            .execute(&pool)
            .await
            .unwrap();
        let registry = agents(State(s.clone()), admin()).await.unwrap().0;
        assert_eq!(
            registry[0]["config"],
            json!({"spool_pending":7,"capabilities":["fim"],"unsupported":["ml"]})
        );
        let retained: Value = sqlx::query_scalar("SELECT config FROM agents WHERE id=$1")
            .bind(aid)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(retained, legacy_config);
        let heartbeat_app = crate::app::router(s.clone());
        let valid = heartbeat_app
            .clone()
            .oneshot(
                axum::http::Request::post("/v1/webshield/agents/heartbeat")
                    .header("content-type", "application/json")
                    .header("x-api-key", &key)
                    .body(axum::body::Body::from(
                        r#"{"config":{"rule_version":3,"spool_pending":2}}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(valid.status(), StatusCode::OK);
        let stored: Value = sqlx::query_scalar("SELECT config FROM agents WHERE id=$1")
            .bind(aid)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(stored["rule_version"], 3);
        assert_eq!(stored["spool_pending"], 2);
        assert_eq!(stored["api_key"], "synthetic-never-return");
        for config in [
            json!({"rule_version":{"fixture":"nested"}}),
            json!({"spool_pending":"2"}),
            json!({"rule_version":-1}),
        ] {
            let bad = heartbeat_app
                .clone()
                .oneshot(
                    axum::http::Request::post("/v1/webshield/agents/heartbeat")
                        .header("content-type", "application/json")
                        .header("x-api-key", &key)
                        .body(axum::body::Body::from(json!({"config":config}).to_string()))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(bad.status(), StatusCode::UNPROCESSABLE_ENTITY);
        }
        let unchanged: Value = sqlx::query_scalar("SELECT config FROM agents WHERE id=$1")
            .bind(aid)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(unchanged, stored);
        let payload = json!({"event_id":Uuid::new_v4(),"observed_at":"2026-11-28T00:00:00Z","file_path":"/var/www/test.php","file_hash":"a".repeat(64),"file_size":123,"risk_score":80,"risk_level":"critical","yara_matches":[{"rule":"Synthetic"}]});
        let response = ingest_v2(
            State(s.clone()),
            h.clone(),
            Json(serde_json::from_value(payload.clone()).unwrap()),
        )
        .await
        .unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
        let response = ingest_v2(
            State(s.clone()),
            h.clone(),
            Json(serde_json::from_value(payload.clone()).unwrap()),
        )
        .await
        .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let mut changed = payload.clone();
        changed["file_size"] = json!(124);
        assert_eq!(
            ingest_v2(
                State(s.clone()),
                h.clone(),
                Json(serde_json::from_value(changed).unwrap())
            )
            .await
            .unwrap_err()
            .code,
            "EVENT_PAYLOAD_CONFLICT"
        );
        let id: Uuid = sqlx::query_scalar("SELECT id FROM scan_results WHERE agent_id=$1")
            .bind(aid)
            .fetch_one(&pool)
            .await
            .unwrap();
        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM alert_outbox WHERE event_key=$1")
            .bind(format!("webshield:{id}"))
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(count, 1);
        assert_eq!(
            action(
                State(s.clone()),
                admin(),
                Path(id),
                Json(Action {
                    action: "quarantine".into(),
                    reason: "fixture".into()
                })
            )
            .await
            .unwrap_err()
            .code,
            "ACTION_NOT_AVAILABLE"
        );
        let _ = action(
            State(s.clone()),
            admin(),
            Path(id),
            Json(Action {
                action: "fp".into(),
                reason: "synthetic test fixture".into(),
            }),
        )
        .await
        .unwrap();
        let audit:i64=sqlx::query_scalar("SELECT count(*) FROM audit_events WHERE object_id=$1 AND action='webshield.result.triage'").bind(id.to_string()).fetch_one(&pool).await.unwrap();
        assert_eq!(audit, 1);
        let rule_name = format!("Synthetic_{}", Uuid::new_v4().simple());
        let rule = create_rule(
            State(s.clone()),
            admin(),
            Json(Rule {
                name: Some(rule_name.clone()),
                content: Some(format!(
                    "rule {rule_name} {{ strings: $a = \"synthetic-webshell\" condition: $a }}"
                )),
                category: Some("fixture".into()),
                is_active: Some(true),
            }),
        )
        .await
        .unwrap()
        .0;
        let manifest = sync(
            State(s.clone()),
            h.clone(),
            Query(SyncQuery { version: None }),
        )
        .await
        .unwrap();
        assert_eq!(manifest.status(), StatusCode::OK);
        let etag = manifest.headers()["etag"].clone();
        let mut cache = h.clone();
        cache.insert("if-none-match", etag);
        assert_eq!(
            sync(State(s.clone()), cache, Query(SyncQuery { version: None }))
                .await
                .unwrap()
                .status(),
            StatusCode::NOT_MODIFIED
        );
        let before: i64 = sqlx::query_scalar("SELECT version FROM webshield_rule_manifest")
            .fetch_one(&pool)
            .await
            .unwrap();
        let rid = Uuid::parse_str(rule["id"].as_str().unwrap()).unwrap();
        assert_eq!(
            update_rule(
                State(s.clone()),
                admin(),
                Path(rid),
                Json(Rule {
                    name: None,
                    content: Some("rule broken { condition: }".into()),
                    category: None,
                    is_active: None
                })
            )
            .await
            .unwrap_err()
            .code,
            "RULE_COMPILE_FAILED"
        );
        let after: i64 = sqlx::query_scalar("SELECT version FROM webshield_rule_manifest")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(before, after);
        use tower::ServiceExt;
        let app = crate::app::router(s.clone());
        let response = app
            .oneshot(
                axum::http::Request::post("/v2/webshield/agents/heartbeat")
                    .header("content-type", "application/json")
                    .header("x-api-key", &key)
                    .body(axum::body::Body::from(r#"{"version":"0.1.0"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let expected = response.headers()["x-request-id"]
            .to_str()
            .unwrap()
            .to_owned();
        let body: Value = serde_json::from_slice(
            &axum::body::to_bytes(response.into_body(), 1024 * 1024)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(body["request_id"], expected);
        let _ = revoke(State(s.clone()), admin(), Path(aid)).await.unwrap();
        let mut t = pool.begin().await.unwrap();
        assert_eq!(
            agent(&mut t, &h).await.unwrap_err().status,
            StatusCode::UNAUTHORIZED
        );
        t.rollback().await.unwrap();
        let response = rotate(State(s.clone()), admin(), Path(aid)).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let mut t = pool.begin().await.unwrap();
        assert_eq!(
            agent(&mut t, &h).await.unwrap_err().status,
            StatusCode::UNAUTHORIZED
        );
        t.rollback().await.unwrap();
        let legacy: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM scan_results WHERE id=$1)")
                .bind(id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert!(legacy);
        pool.close().await;
        sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
            .execute(&admin_pool)
            .await
            .unwrap();
        admin_pool.close().await;
    }
}
