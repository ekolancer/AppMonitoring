use crate::{app::AppState, audit, auth::Principal, error::ApiError, network::NetworkChecker};
use axum::{
    Json, Router,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::Row;
use std::{collections::BTreeSet, time::Duration};
use uuid::Uuid;

const PATHS: &[&str] = &[
    "/.env",
    "/.git/HEAD",
    "/.git/config",
    "/phpinfo.php",
    "/wp-admin/",
    "/wp-login.php",
    "/admin/",
    "/admin",
    "/login",
    "/.htaccess",
    "/config.php",
    "/web.config",
    "/server-status",
    "/actuator/health",
    "/actuator/env",
    "/api/v1/",
    "/swagger-ui.html",
    "/api-docs",
    "/graphql",
];
const HEADERS: &[(&str, &str, &str, i64)] = &[
    ("strict-transport-security", "hsts", "high", 25),
    ("content-security-policy", "csp", "high", 25),
    ("x-frame-options", "xfo", "medium", 15),
    ("x-content-type-options", "xcto", "medium", 15),
    ("referrer-policy", "rp", "low", 5),
    ("permissions-policy", "pp", "low", 5),
    ("x-xss-protection", "xxp", "low", 5),
];
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Submit {
    pub domains: Vec<String>,
}
fn normalize(domains: Vec<String>) -> Result<Vec<String>, ApiError> {
    if domains.is_empty() || domains.len() > 50 {
        return Err(ApiError::validation());
    }
    domains
        .into_iter()
        .map(|d| crate::domains::canonicalize(&d).map_err(|_| ApiError::validation()))
        .collect::<Result<BTreeSet<_>, _>>()
        .map(|s| s.into_iter().collect())
}
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/jobs/security", post(submit))
        .route("/v1/webshield/scan/blackbox", post(blackbox))
        .route("/security/scan-all", post(scan_all))
        .route("/security/bulk-scan", post(submit))
        .route("/security/batch-status", get(batch))
        .route("/security/clear-batch", post(clear))
        .route("/security/{domain}/latest", get(latest))
        .route("/security/{domain}", get(legacy))
}
async fn submit(
    State(s): State<AppState>,
    p: Principal,
    h: HeaderMap,
    Json(input): Json<Submit>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    Ok((
        StatusCode::ACCEPTED,
        Json(admit(&s, &p, input.domains, &h, None).await?),
    ))
}
async fn scan_all(
    State(s): State<AppState>,
    p: Principal,
    h: HeaderMap,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    p.require_admin()?;
    let domains=sqlx::query_scalar("SELECT domain FROM monitored_domains WHERE managed AND is_active AND in_use AND retired_at IS NULL ORDER BY domain LIMIT 51").fetch_all(&s.pool).await.map_err(|_|ApiError::storage())?;
    Ok((
        StatusCode::ACCEPTED,
        Json(admit(&s, &p, domains, &h, None).await?),
    ))
}
async fn legacy(
    State(s): State<AppState>,
    p: Principal,
    Path(domain): Path<String>,
    h: HeaderMap,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    Ok((
        StatusCode::ACCEPTED,
        Json(admit(&s, &p, vec![domain], &h, None).await?),
    ))
}
async fn diagnostic_replay<'e>(
    conn: impl sqlx::PgExecutor<'e>,
    owner: Uuid,
    key: &str,
    hash: &str,
) -> Result<Option<Uuid>, ApiError> {
    let row: Option<(Uuid, String)> = sqlx::query_as(
        "SELECT job_id,payload_hash FROM jobs WHERE owner_id=$1 AND job_type='security' AND idempotency_key=$2",
    ).bind(owner).bind(key).fetch_optional(conn).await.map_err(ApiError::storage_from)?;
    match row {
        Some((_, previous)) if previous != hash => Err(ApiError::conflict(
            "IDEMPOTENCY_CONFLICT",
            "Key already used for a different payload",
        )),
        _ => Ok(row.map(|(id, _)| id)),
    }
}
async fn admit(
    s: &AppState,
    p: &Principal,
    domains: Vec<String>,
    h: &HeaderMap,
    blackbox_url: Option<String>,
) -> Result<Value, ApiError> {
    p.require_admin()?;
    let domains = normalize(domains)?;
    let key = h
        .get("idempotency-key")
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned)
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    if key.len() > 128 || key.is_empty() || !key.bytes().all(|c| c.is_ascii_graphic()) {
        return Err(ApiError::validation());
    }
    let hash = format!(
        "{:x}",
        Sha256::digest(
            crate::canonical::bytes(&json!({"domains":domains,"blackbox_url":blackbox_url}))
                .unwrap()
        )
    );
    let admission = s
        .operations
        .reserve(crate::rate_limit::Operation::Diagnostic)?;
    if let Some(id) = diagnostic_replay(&s.pool, p.user_id, &key, &hash).await? {
        return Ok(accepted(id));
    }
    admission.charge(p.user_id, 1)?;
    crate::storage_capacity::admit_workspace()?;
    let mut tx = s.pool.begin().await.map_err(|_| ApiError::storage())?;
    sqlx::query("SELECT pg_advisory_xact_lock(1396916558)")
        .execute(&mut *tx)
        .await
        .map_err(|_| ApiError::storage())?;
    if let Some(id) = diagnostic_replay(&mut *tx, p.user_id, &key, &hash).await? {
        return Ok(accepted(id));
    }
    let count:i64=sqlx::query_scalar("SELECT count(*) FROM jobs WHERE job_type='security' AND submitted_at>clock_timestamp()-interval '1 minute'").fetch_one(&mut *tx).await.map_err(|_|ApiError::storage())?;
    let queued: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM jobs WHERE job_type='security' AND status IN ('pending','running')",
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(|_| ApiError::storage())?;
    if count >= 5 || queued >= 4 {
        return Err(ApiError::new(
            StatusCode::TOO_MANY_REQUESTS,
            "SECURITY_RATE_LIMIT",
            "Security queue or rate limit reached",
        ));
    }
    let mut items = Vec::new();
    for d in &domains {
        let row=sqlx::query("SELECT domain_id,generation FROM monitored_domains WHERE domain=$1 AND managed AND is_active AND in_use AND retired_at IS NULL FOR SHARE").bind(d).fetch_optional(&mut *tx).await.map_err(|_|ApiError::storage())?.ok_or_else(||ApiError::conflict("TARGET_NOT_AUTHORIZED","Only active managed domains may be scanned"))?;
        items.push((
            d,
            row.get::<Uuid, _>("domain_id"),
            row.get::<i64, _>("generation"),
        ));
    }
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO jobs(job_id,job_role,job_type,source_kind,owner_id,owner_name,idempotency_key,payload_hash,domain,domain_id,generation,timeout_seconds,tls_port,status,security_auth_revision,security_url) VALUES($1,'standalone','security','manual',$2,$3,$4,$5,$6,$7,$8,20,443,'pending',$9,$10)").bind(id).bind(p.user_id).bind(&p.username).bind(key).bind(hash).bind(items[0].0).bind(items[0].1).bind(items[0].2).bind(p.auth_revision).bind(&blackbox_url).execute(&mut *tx).await.map_err(|_|ApiError::storage())?;
    for (d, did, generation) in items {
        sqlx::query("INSERT INTO security_job_items(job_id,domain,domain_id,generation) VALUES($1,$2,$3,$4)").bind(id).bind(d).bind(did).bind(generation).execute(&mut *tx).await.map_err(|_|ApiError::storage())?;
    }
    sqlx::query("INSERT INTO security_batch_views(owner_id,job_id) VALUES($1,$2) ON CONFLICT(owner_id) DO UPDATE SET job_id=excluded.job_id").bind(p.user_id).bind(id).execute(&mut *tx).await.map_err(|_|ApiError::storage())?;
    audit::record(
        &mut tx,
        &p.username,
        "security.submit",
        &id.to_string(),
        &json!({"domains":domains}),
    )
    .await?;
    tx.commit().await.map_err(|_| ApiError::storage())?;
    Ok(accepted(id))
}
fn accepted(id: Uuid) -> Value {
    json!({"job_id":id,"status":"pending","status_url":format!("/jobs/{id}")})
}
pub async fn get_job(s: &AppState, p: &Principal, id: Uuid) -> Result<Option<Value>, ApiError> {
    let row=sqlx::query("SELECT status,owner_id,error_code,submitted_at,claim_count,recovery_count FROM jobs WHERE job_id=$1 AND job_type='security'").bind(id).fetch_optional(&s.pool).await.map_err(|_|ApiError::storage())?;
    let Some(r) = row else { return Ok(None) };
    if p.role != "admin" && p.user_id != r.get::<Uuid, _>("owner_id") {
        return Err(ApiError::forbidden());
    }
    let items = sqlx::query(
        "SELECT domain,status,result FROM security_job_items WHERE job_id=$1 ORDER BY domain",
    )
    .bind(id)
    .fetch_all(&s.pool)
    .await
    .map_err(|_| ApiError::storage())?;
    let status: String = r.get("status");
    let completed = items
        .iter()
        .filter(|r| r.get::<String, _>("status") == "completed")
        .count();
    let failed = items
        .iter()
        .filter(|r| r.get::<String, _>("status") == "failed")
        .count();
    Ok(Some(
        json!({"job_id":id,"job_type":"security","status":status,"running":status=="pending"||status=="running","total":items.len(),"completed":completed,"failed":failed,"error_code":r.get::<Option<String>,_>("error_code"),"claim_count":r.get::<i32,_>("claim_count"),"recovery_count":r.get::<i32,_>("recovery_count"),"results":items.iter().filter_map(|r|r.get::<Option<Value>,_>("result")).map(|mut result| { crate::redaction::evidence(&mut result); result }).collect::<Vec<_>>()}),
    ))
}
async fn batch(State(s): State<AppState>, p: Principal) -> Result<Json<Value>, ApiError> {
    let id: Option<Uuid> =
        sqlx::query_scalar("SELECT job_id FROM security_batch_views WHERE owner_id=$1")
            .bind(p.user_id)
            .fetch_optional(&s.pool)
            .await
            .map_err(|_| ApiError::storage())?
            .flatten();
    match id {
        Some(id) => Ok(Json(
            get_job(&s, &p, id)
                .await?
                .unwrap_or(json!({"running":false})),
        )),
        None => Ok(Json(
            json!({"job_id":null,"running":false,"status":"idle","total":0,"completed":0,"failed":0,"results":[]}),
        )),
    }
}
async fn clear(State(s): State<AppState>, p: Principal) -> Result<Json<Value>, ApiError> {
    p.require_admin()?;
    let mut tx = s.pool.begin().await.map_err(|_| ApiError::storage())?;
    sqlx::query("SELECT pg_advisory_xact_lock(1396916558)")
        .execute(&mut *tx)
        .await
        .map_err(|_| ApiError::storage())?;
    let active:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM security_batch_views v JOIN jobs j USING(job_id) WHERE v.owner_id=$1 AND j.status IN ('pending','running'))").bind(p.user_id).fetch_one(&mut *tx).await.map_err(|_|ApiError::storage())?;
    if active {
        return Err(ApiError::conflict(
            "JOB_RUNNING",
            "Cannot clear an active view",
        ));
    }
    sqlx::query("DELETE FROM security_batch_views WHERE owner_id=$1")
        .bind(p.user_id)
        .execute(&mut *tx)
        .await
        .map_err(|_| ApiError::storage())?;
    audit::record(
        &mut tx,
        &p.username,
        "security.clear_view",
        &p.user_id.to_string(),
        &json!({}),
    )
    .await?;
    tx.commit().await.map_err(|_| ApiError::storage())?;
    Ok(Json(json!({"status":"ok"})))
}
async fn latest(
    State(s): State<AppState>,
    _p: Principal,
    Path(domain): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let domain = crate::domains::canonicalize(&domain).map_err(|_| ApiError::validation())?;
    let mut result=sqlx::query_scalar::<_, Value>("SELECT result_json FROM security_scans WHERE domain=$1 ORDER BY scanned_at DESC,id DESC LIMIT 1").bind(domain).fetch_optional(&s.pool).await.map_err(|_|ApiError::storage())?.ok_or_else(ApiError::not_found)?;
    crate::redaction::evidence(&mut result);
    Ok(Json(result))
}

fn headers_analysis(observation: &Value) -> Value {
    let mut rows = serde_json::Map::new();
    let mut issues = Vec::new();
    let mut score = 0;
    let max: i64 = HEADERS.iter().map(|x| x.3).sum();
    for (name, key, severity, weight) in HEADERS {
        let value = observation["headers"][*name].clone();
        let present = !value.is_null();
        if present {
            score += weight
        } else {
            issues.push(json!({"category":"headers","severity":severity,"message":format!("Missing {name}"),"evidence_kind":"header_absent","malware_proven":false}));
        }
        rows.insert(
            (*key).into(),
            json!({"name":name,"present":present,"value":value,"severity":severity}),
        );
    }
    let pct = score * 100 / max;
    json!({"url":observation["url"],"status_code":observation["status_code"],"server":observation["headers"]["server"],"powered_by":observation["headers"]["x-powered-by"],"headers":rows,"score":pct,"grade":if pct>=80{"A"}else if pct>=60{"B"}else if pct>=40{"C"}else{"F"},"issues":issues,"assessment":"Presence heuristic; does not validate policy effectiveness"})
}
fn url(host: &str, path: &str) -> url::Url {
    let authority = if host.contains(':') {
        format!("[{host}]")
    } else {
        host.to_owned()
    };
    url::Url::parse(&format!("https://{authority}{path}")).expect("canonical host and fixed path")
}
async fn scan(
    checker: &NetworkChecker,
    host: &str,
    settings: &Value,
    cancel: tokio_util::sync::CancellationToken,
) -> Value {
    let mut policy = settings["network_policy"].clone();
    policy["settings"] = settings.clone();
    let started = chrono::Utc::now();
    let progress = std::sync::Mutex::new(
        json!({"domain":host,"started_at":started,"scanned_at":started,"overall_score":null,"overall_grade":null,"completeness":"partial","tls":{},"headers":{},"paths":{"scanned":0,"results":[],"exposed":[]},"ports":{"results":[],"open":[]},"issues":[],"evidence":{"body_bytes_read":0,"network_deadline_seconds":20}}),
    );
    let work = async {
        let tls = checker.security_tls(host, &policy).await;
        progress.lock().unwrap()["tls"] = tls.clone();
        tokio::time::sleep(Duration::from_millis(200)).await;
        let observation = checker.security_fetch(url(host, "/"), &policy).await;
        let headers = match &observation {
            Ok(v) => headers_analysis(v),
            Err(code) => {
                json!({"score":null,"grade":null,"headers":{},"issues":[],"error_code":code})
            }
        };
        progress.lock().unwrap()["headers"] = headers.clone();
        let mut paths = Vec::new();
        let mut complete = observation.is_ok();
        for path in PATHS {
            tokio::time::sleep(Duration::from_millis(200)).await;
            match checker.security_fetch(url(host,path),&policy).await{Ok(v)=>paths.push(json!({"path":path,"status":v["status_code"],"exposed":v["status_code"]==200,"risk":"unconfirmed","evidence_kind":"http_status_only","malware_proven":false,"redirect_followed":false})),Err(code)=>{complete=false;paths.push(json!({"path":path,"status":null,"error_code":code,"exposed":null,"risk":"unknown"}));}}
            progress.lock().unwrap()["paths"] = json!({"scanned":paths.len(),"results":paths,"exposed":paths.iter().filter(|p|p["exposed"]==true).collect::<Vec<_>>()});
        }
        let mut ports = Vec::new();
        if let Some(configured) = settings["security_scan_ports"].as_array() {
            for item in configured.iter().take(32) {
                let Some(port) = item["port"].as_u64().filter(|p| *p > 0 && *p <= 65535) else {
                    continue;
                };
                tokio::time::sleep(Duration::from_millis(200)).await;
                let result = checker.security_port(host, port as u16, &policy).await;
                match result{Ok(open)=>ports.push(json!({"port":port,"service":item["name"],"open":open,"risk":item["severity"],"evidence_kind":"tcp_connect_only","vulnerability_proven":false})),Err(code)=>{complete=false;ports.push(json!({"port":port,"service":item["name"],"open":null,"risk":"unknown","error_code":code}));}}
                progress.lock().unwrap()["ports"] = json!({"results":ports,"open":ports.iter().filter(|p|p["open"]==true).collect::<Vec<_>>()});
            }
        }
        let tls_known = tls["verified"].as_bool() == Some(true);
        complete &= tls_known;
        let high = ports
            .iter()
            .filter(|p| p["open"] == true && p["risk"] == "high")
            .count() as i64;
        let score = if complete {
            Some(
                (headers["score"].as_i64().unwrap_or(0) * 4
                    + if tls["valid"] == true { 300 } else { 0 }
                    + (100 - high * 25).max(0) * 3)
                    / 10,
            )
        } else {
            None
        };
        let mut issues = headers["issues"].as_array().cloned().unwrap_or_default();
        for item in &ports {
            if item["open"] == true && item["risk"] == "high" {
                issues.push(json!({"category":"ports","severity":"high","message":format!("TCP port {} accepted a connection",item["port"]),"evidence_kind":"tcp_connect_only","vulnerability_proven":false}));
            }
        }
        let exposed = paths
            .iter()
            .filter(|p| p["exposed"] == true)
            .cloned()
            .collect::<Vec<_>>();
        json!({"domain":host,"started_at":started,"scanned_at":started,"overall_score":score,"overall_grade":score.map(|s|if s>=85{"A"}else if s>=70{"B"}else{"C"}),"tls":tls,"headers":headers,"ports":{"results":ports,"open":ports.iter().filter(|p|p["open"]==true).collect::<Vec<_>>(),"issues":[]},"paths":{"scanned":paths.len(),"results":paths,"exposed":exposed,"issues":[]},"issues":issues,"summary":{"total":issues.len()},"completeness":if complete{"complete"}else{"partial"},"evidence":{"body_bytes_read":0,"path_assessment":"HTTP status only; existence, exposure and malware require operator verification","score_model":"legacy headers40/tls30/ports30; null on partial coverage","rate_limit_ms":200,"redirect_policy":"not followed","target_authorization":"active managed domain plus current network policy; nonstandard ports require explicit host/port/CIDR allowlist"}})
    };
    tokio::select! {_ = cancel.cancelled()=>json!({"domain":host,"error_code":"CANCELLED","completeness":"partial"}),value=tokio::time::timeout(Duration::from_secs(20),work)=>value.unwrap_or_else(|_|{let mut v=progress.lock().unwrap().clone();v["evidence"]["stop_reason"]=json!("SECURITY_DEADLINE");v})}
}

pub async fn run(s: AppState) {
    loop {
        if s.cancel.is_cancelled() {
            return;
        }
        if let Err(e) = tick(&s).await {
            tracing::warn!(code = e.code, "security worker iteration failed");
        }
        tokio::select! {_=s.cancel.cancelled()=>return,_=tokio::time::sleep(Duration::from_millis(500))=>{}}
    }
}
async fn renew_lease(
    c: &mut sqlx::PgConnection,
    id: Uuid,
    worker: Uuid,
    token: i64,
) -> Result<bool, ApiError> {
    Ok(sqlx::query("UPDATE jobs SET lease_until=clock_timestamp()+interval '180 seconds' WHERE job_id=$1 AND lease_owner=$2 AND lease_token=$3 AND status='running' AND lease_until>clock_timestamp()").bind(id).bind(worker).bind(token).execute(c).await.map_err(|_|ApiError::storage())?.rows_affected()==1)
}
async fn tick(s: &AppState) -> Result<(), ApiError> {
    let mut guard = s.pool.acquire().await.map_err(|_| ApiError::storage())?;
    guard.close_on_drop();
    let locked: bool = sqlx::query_scalar("SELECT pg_try_advisory_lock(1396916559)")
        .fetch_one(&mut *guard)
        .await
        .map_err(|_| ApiError::storage())?;
    if !locked {
        return Ok(());
    }
    let worker = Uuid::new_v4();
    let row=sqlx::query("UPDATE jobs SET status='running',started_at=COALESCE(started_at,clock_timestamp()),lease_owner=$1,lease_token=COALESCE(lease_token,0)+1,lease_until=clock_timestamp()+interval '180 seconds',claim_count=claim_count+1,recovery_count=recovery_count+CASE WHEN status='running' THEN 1 ELSE 0 END WHERE job_id=(SELECT job_id FROM jobs WHERE job_type='security' AND (status='pending' OR(status='running' AND lease_until<clock_timestamp())) ORDER BY submitted_at LIMIT 1 FOR UPDATE SKIP LOCKED) RETURNING job_id,lease_token,owner_id,security_auth_revision,security_url").bind(worker).fetch_optional(&s.pool).await.map_err(|_|ApiError::storage())?;
    let Some(r) = row else { return Ok(()) };
    let id: Uuid = r.get("job_id");
    let token: i64 = r.get("lease_token");
    let owner: Uuid = r.get("owner_id");
    let blackbox_url: Option<String> = r.get("security_url");
    let auth_revision: i64 = r
        .get::<Option<i64>, _>("security_auth_revision")
        .unwrap_or(-1);
    let items=sqlx::query("SELECT domain,domain_id,generation FROM security_job_items WHERE job_id=$1 AND status='pending' ORDER BY domain").bind(id).fetch_all(&s.pool).await.map_err(|_|ApiError::storage())?;
    for item in items {
        if s.cancel.is_cancelled() {
            return Ok(());
        }
        let domain: String = item.get("domain");
        let domain_id: Uuid = item.get("domain_id");
        let generation: i64 = item.get("generation");
        let authorized:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM users WHERE user_id=$1 AND role='admin' AND is_active=true AND auth_revision=$2)").bind(owner).bind(auth_revision).fetch_one(&s.pool).await.unwrap_or(false);
        let eligible:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM monitored_domains WHERE domain_id=$1 AND generation=$2 AND managed AND is_active AND in_use AND retired_at IS NULL)").bind(domain_id).bind(generation).fetch_one(&s.pool).await.map_err(|_|ApiError::storage())?;
        let snapshot = s.configuration.snapshot().await;
        let revision = snapshot.revision;
        let result = if !authorized {
            json!({"domain":domain,"error_code":"AUTHORIZATION_REVOKED","completeness":"partial"})
        } else if !eligible {
            json!({"domain":domain,"error_code":"STALE_TARGET","completeness":"partial"})
        } else {
            let cancel = s.cancel.child_token();
            let watchdog_cancel = cancel.clone();
            let watch_state = s.clone();
            let watchdog = tokio::spawn(async move {
                loop {
                    tokio::select! {_=watchdog_cancel.cancelled()=>break,_=tokio::time::sleep(Duration::from_millis(250))=>{}}
                    let current:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM monitored_domains d,users u WHERE d.domain_id=$1 AND d.generation=$2 AND d.managed AND d.is_active AND d.in_use AND d.retired_at IS NULL AND u.user_id=$3 AND u.role='admin' AND u.is_active AND u.auth_revision=$4)").bind(domain_id).bind(generation).bind(owner).bind(auth_revision).fetch_one(&watch_state.pool).await.unwrap_or(false);
                    if !current || watch_state.configuration.snapshot().await.revision != revision {
                        watchdog_cancel.cancel();
                        break;
                    }
                }
            });
            let result = if let Some(ref target) = blackbox_url {
                blackbox_scan(
                    &s.monitoring.checker,
                    target,
                    &json!(snapshot.settings),
                    cancel.clone(),
                )
                .await
            } else {
                scan(
                    &s.monitoring.checker,
                    &domain,
                    &json!(snapshot.settings),
                    cancel.clone(),
                )
                .await
            };
            cancel.cancel();
            watchdog.abort();
            result
        };
        if s.cancel.is_cancelled() {
            return Ok(());
        }
        let mut tx = s.pool.begin().await.map_err(|_| ApiError::storage())?;
        if !renew_lease(&mut tx, id, worker, token).await? {
            return Ok(());
        }
        let committed_revision: i64 =
            sqlx::query_scalar("SELECT revision FROM config_state WHERE singleton=true FOR SHARE")
                .fetch_one(&mut *tx)
                .await
                .map_err(|_| ApiError::storage())?;
        let auth_valid=sqlx::query("SELECT user_id FROM users WHERE user_id=$1 AND role='admin' AND is_active AND auth_revision=$2 FOR SHARE").bind(owner).bind(auth_revision).fetch_optional(&mut *tx).await.map_err(|_|ApiError::storage())?.is_some();
        sqlx::query("SELECT domain_id FROM monitored_domains WHERE domain_id=$1 FOR SHARE")
            .bind(domain_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|_| ApiError::storage())?;
        let valid:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM monitored_domains WHERE domain_id=$1 AND generation=$2 AND managed AND is_active AND in_use AND retired_at IS NULL)").bind(domain_id).bind(generation).fetch_one(&mut *tx).await.map_err(|_|ApiError::storage())?;
        let mut result = if valid && auth_valid && committed_revision == revision {
            result
        } else {
            json!({"domain":domain,"error_code":"STALE_TARGET","completeness":"partial"})
        };
        crate::redaction::evidence(&mut result);
        let failed = result["error_code"].is_string();
        if !failed && blackbox_url.is_some() {
            crate::webshield::persist_blackbox(
                &mut tx,
                id,
                blackbox_url.as_deref().unwrap(),
                &result,
            )
            .await?;
        }
        if !failed && blackbox_url.is_none() {
            sqlx::query("INSERT INTO security_scans(domain,overall_score,overall_grade,result_json,source_job_id) VALUES($1,$2,$3,$4,$5) ON CONFLICT(source_job_id,domain) WHERE source_job_id IS NOT NULL DO NOTHING").bind(&domain).bind(result["overall_score"].as_i64().map(|n|n as i32)).bind(result["overall_grade"].as_str()).bind(&result).bind(id).execute(&mut *tx).await.map_err(|_|ApiError::storage())?;
            sqlx::query("SELECT mark_monitor_result_change($1)")
                .bind(&domain)
                .execute(&mut *tx)
                .await
                .map_err(|_| ApiError::storage())?;
        }
        sqlx::query(
            "UPDATE security_job_items SET status=$3,result=$4 WHERE job_id=$1 AND domain=$2",
        )
        .bind(id)
        .bind(&domain)
        .bind(if failed { "failed" } else { "completed" })
        .bind(result)
        .execute(&mut *tx)
        .await
        .map_err(|_| ApiError::storage())?;
        tx.commit().await.map_err(|_| ApiError::storage())?;
    }
    sqlx::query("UPDATE jobs SET status=CASE WHEN EXISTS(SELECT 1 FROM security_job_items WHERE job_id=$1 AND status='failed') THEN 'failed' ELSE 'completed' END,finished_at=clock_timestamp(),lease_until=NULL WHERE job_id=$1 AND lease_owner=$2 AND lease_token=$3 AND status='running' AND lease_until>clock_timestamp()").bind(id).bind(worker).bind(token).execute(&s.pool).await.map_err(|_|ApiError::storage())?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn verified_fixture_scan_and_blackbox_are_bounded() {
        let (checker, requests, task) = NetworkChecker::test_fixture().await;
        let settings = json!({"network_policy":{},"security_scan_ports":[]});
        let result = scan(
            &checker,
            "fixture.example",
            &settings,
            tokio_util::sync::CancellationToken::new(),
        )
        .await;
        assert_eq!(result["completeness"], "complete");
        assert_eq!(result["paths"]["scanned"], 19);
        assert_eq!(result["evidence"]["body_bytes_read"], 0);
        assert_eq!(result["overall_score"], 60);
        let blackbox = blackbox_scan(
            &checker,
            "https://fixture.example/",
            &settings,
            tokio_util::sync::CancellationToken::new(),
        )
        .await;
        assert_eq!(blackbox["completeness"], "complete");
        assert_eq!(blackbox["evidence"]["body_bytes_read"], 2);
        assert!(blackbox["evidence"].get("body").is_none());
        assert!(requests.load(std::sync::atomic::Ordering::SeqCst) >= 21);
        task.abort();
    }
    #[tokio::test]
    #[ignore = "requires isolated phase3_ PostgreSQL database"]
    async fn durable_worker_resumes_expired_jobs_without_repeating_committed_items() {
        use crate::{
            auth::{AuthOptions, AuthService},
            configuration::ConfigurationService,
        };
        use std::{collections::BTreeMap, sync::Arc};
        let database_url = std::env::var("TEST_DATABASE_URL").expect("isolated database");
        assert!(
            url::Url::parse(&database_url)
                .unwrap()
                .path()
                .starts_with("/phase3_")
        );
        let admin = sqlx::postgres::PgPoolOptions::new()
            .max_connections(2)
            .connect(&database_url)
            .await
            .unwrap();
        let schema = format!("security_phase8_{}", Uuid::new_v4().simple());
        sqlx::query(&format!("CREATE SCHEMA {schema}"))
            .execute(&admin)
            .await
            .unwrap();
        let search = schema.clone();
        let pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(8)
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
            .connect(&database_url)
            .await
            .unwrap();
        crate::database::MIGRATOR.run(&pool).await.unwrap();
        let auth = Arc::new(
            AuthService::new(AuthOptions {
                signing_keys: BTreeMap::from([("test".into(), vec![17; 32])]),
                active_kid: "test".into(),
                issuer: "test".into(),
                audience: "test".into(),
                argon2_enabled: false,
                ttl_seconds: 3600,
            })
            .unwrap(),
        );
        crate::auth::bootstrap(
            &pool,
            &auth,
            "scanner-owner",
            "fixture-password-admin".into(),
        )
        .await
        .unwrap();
        let owner: Uuid =
            sqlx::query_scalar("SELECT user_id FROM users WHERE username='scanner-owner'")
                .fetch_one(&pool)
                .await
                .unwrap();
        let principal = Principal {
            user_id: owner,
            username: "scanner-owner".into(),
            role: "admin".into(),
            auth_revision: 1,
            session_id: None,
        };
        let config = Arc::new(ConfigurationService::new([22; 32], "test".into()).unwrap());
        config.initialize(&pool).await.unwrap();
        let mut state = AppState::new(pool.clone(), auth, config);
        let (checker, _, task) = NetworkChecker::test_fixture().await;
        Arc::get_mut(&mut state.monitoring).unwrap().checker = checker;
        for domain in ["fixture.example", "saved.example"] {
            sqlx::query("INSERT INTO monitored_domains(domain,added_at) VALUES($1,clock_timestamp()) ON CONFLICT DO NOTHING")
                .bind(domain)
                .execute(&pool)
                .await
                .unwrap();
        }
        let mut headers = HeaderMap::new();
        headers.insert("idempotency-key", "fixture-resume".parse().unwrap());
        let accepted = admit(
            &state,
            &principal,
            vec!["fixture.example".into(), "saved.example".into()],
            &headers,
            None,
        )
        .await
        .unwrap();
        let id: Uuid = serde_json::from_value(accepted["job_id"].clone()).unwrap();
        assert_eq!(
            admit(
                &state,
                &principal,
                vec!["fixture.example".into(), "saved.example".into()],
                &headers,
                None
            )
            .await
            .unwrap()["job_id"],
            accepted["job_id"]
        );
        assert_eq!(
            admit(
                &state,
                &principal,
                vec!["fixture.example".into()],
                &headers,
                None
            )
            .await
            .unwrap_err()
            .code,
            "IDEMPOTENCY_CONFLICT"
        );
        sqlx::query("UPDATE security_job_items SET status='completed',result='{\"domain\":\"saved.example\",\"sentinel\":true}' WHERE job_id=$1 AND domain='saved.example'").bind(id).execute(&pool).await.unwrap();
        sqlx::query("UPDATE jobs SET status='running',lease_token=7,lease_until=clock_timestamp()-interval '1 second' WHERE job_id=$1").bind(id).execute(&pool).await.unwrap();
        tick(&state).await.unwrap();
        let view = get_job(&state, &principal, id).await.unwrap().unwrap();
        assert_eq!(view["status"], "completed");
        assert_eq!(view["completed"], 2);
        assert_eq!(view["recovery_count"], 1);
        assert!(
            view["results"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["sentinel"] == true)
        );
        let token: i64 = sqlx::query_scalar("SELECT lease_token FROM jobs WHERE job_id=$1")
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(token, 8);
        let worker: Uuid = sqlx::query_scalar("SELECT lease_owner FROM jobs WHERE job_id=$1")
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap();
        let mut c = pool.acquire().await.unwrap();
        assert!(!renew_lease(&mut c, id, worker, 7).await.unwrap());
        assert!(!renew_lease(&mut c, id, worker, 8).await.unwrap());
        sqlx::query("UPDATE jobs SET status='running',lease_until=clock_timestamp()-interval '1 second' WHERE job_id=$1").bind(id).execute(&mut *c).await.unwrap();
        assert!(!renew_lease(&mut c, id, worker, 8).await.unwrap());
        sqlx::query(
            "UPDATE jobs SET lease_until=clock_timestamp()+interval '1 minute' WHERE job_id=$1",
        )
        .bind(id)
        .execute(&mut *c)
        .await
        .unwrap();
        assert!(!renew_lease(&mut c, id, Uuid::new_v4(), 8).await.unwrap());
        assert!(renew_lease(&mut c, id, worker, 8).await.unwrap());
        sqlx::query("UPDATE jobs SET status='completed',lease_until=NULL WHERE job_id=$1")
            .bind(id)
            .execute(&mut *c)
            .await
            .unwrap();
        drop(c);

        sqlx::query("UPDATE users SET auth_revision=auth_revision+1 WHERE user_id=$1")
            .bind(owner)
            .execute(&pool)
            .await
            .unwrap();
        headers.insert("idempotency-key", "fixture-revoked".parse().unwrap());
        let revoked = admit(
            &state,
            &principal,
            vec!["fixture.example".into()],
            &headers,
            None,
        )
        .await
        .unwrap();
        let revoked_id: Uuid = serde_json::from_value(revoked["job_id"].clone()).unwrap();
        tick(&state).await.unwrap();
        let revoked = get_job(&state, &principal, revoked_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(revoked["status"], "failed");
        assert_eq!(revoked["failed"], 1);
        task.abort();
        pool.close().await;
        sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
            .execute(&admin)
            .await
            .unwrap();
        admin.close().await;
    }
    #[test]
    fn target_normalization_and_bounds() {
        assert!(normalize(vec![]).is_err());
        assert!(normalize(vec!["https://a.example/x".into()]).is_err());
        assert_eq!(
            normalize(vec!["EXAMPLE.com".into(), "example.com".into()]).unwrap(),
            vec!["example.com"]
        );
        assert!(normalize(vec!["a.example".into(); 51]).is_err());
    }
    #[test]
    fn heuristic_preserves_evidence() {
        let empty = headers_analysis(&json!({"headers":{}}));
        assert_eq!(empty["score"], 0);
        assert_eq!(empty["issues"].as_array().unwrap().len(), 7);
        let mut h = serde_json::Map::new();
        for (name, _, _, _) in HEADERS {
            h.insert((*name).into(), json!("fixture"));
        }
        let full = headers_analysis(&json!({"headers":h}));
        assert_eq!(full["score"], 100);
        assert_eq!(full["issues"].as_array().unwrap().len(), 0);
        assert_eq!(empty["issues"][0]["malware_proven"], false);
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BlackboxInput {
    url: String,
}
async fn blackbox(
    State(s): State<AppState>,
    p: Principal,
    h: HeaderMap,
    Json(input): Json<BlackboxInput>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    p.require_admin()?;
    let parsed = url::Url::parse(&input.url).map_err(|_| ApiError::validation())?;
    if parsed.scheme() != "https"
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.fragment().is_some()
        || parsed.query().is_some()
        || input.url.len() > 2048
        || parsed.port_or_known_default() != Some(443)
    {
        return Err(ApiError::validation());
    }
    let host = crate::domains::canonicalize(parsed.host_str().ok_or_else(ApiError::validation)?)
        .map_err(|_| ApiError::validation())?;
    Ok((
        StatusCode::ACCEPTED,
        Json(admit(&s, &p, vec![host], &h, Some(parsed.to_string())).await?),
    ))
}
async fn blackbox_scan(
    checker: &NetworkChecker,
    target: &str,
    settings: &Value,
    cancel: tokio_util::sync::CancellationToken,
) -> Value {
    let host = url::Url::parse(target)
        .unwrap()
        .host_str()
        .unwrap()
        .to_owned();
    let work = async {
        match checker
            .security_content(
                url::Url::parse(target).unwrap(),
                &settings["network_policy"],
            )
            .await
        {
            Ok(mut fetched) => {
                let body = fetched["body"].as_str().unwrap_or("").to_owned();
                fetched.as_object_mut().unwrap().remove("body");
                let analysis = crate::webshield::detect_blackbox(&body, target);
                let mut result = json!({"domain":host,"scan_type":"blackbox","url":crate::redaction::origin(target),"scanned_at":chrono::Utc::now(),"completeness":if fetched["body_truncated"]==true||fetched["status_code"]!=200{"partial"}else{"complete"},"evidence":fetched,"analysis":analysis,"overall_score":null,"overall_grade":null});
                crate::redaction::evidence(&mut result);
                result
            }
            Err(code) => {
                json!({"domain":host,"scan_type":"blackbox","error_code":code,"completeness":"partial"})
            }
        }
    };
    tokio::select! {_=cancel.cancelled()=>json!({"domain":host,"error_code":"CANCELLED","completeness":"partial"}),v=tokio::time::timeout(Duration::from_secs(20),work)=>v.unwrap_or(json!({"domain":host,"error_code":"SECURITY_DEADLINE","completeness":"partial"}))}
}
