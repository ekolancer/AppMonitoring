use crate::observation_metrics::FlowEvent;
use crate::{app::AppState, auth::Principal, domains::canonicalize, error::ApiError};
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
use sqlx::{PgPool, Row};
use std::{
    collections::BTreeSet,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};
use tokio::sync::{Notify, Semaphore};
use uuid::Uuid;

const MAX_MONITORING_SLOTS: i64 = 8;
const MAX_MANUAL_SLOTS: i64 = 2;
const JOB_QUEUE_CAPACITY: i64 = 100;
const SCHEDULED_QUEUE_RESERVE: i64 = MAX_MONITORING_SLOTS;
const MANUAL_QUEUE_RESERVE: i64 = 4;

pub(crate) struct ProbeLimits {
    pub total: i64,
    pub manual: i64,
}

impl ProbeLimits {
    pub(crate) fn from_config(total: i64, manual: i64) -> Self {
        let total = total.clamp(1, MAX_MONITORING_SLOTS);
        // Retain the supported legacy serial profile. FIFO serves both classes on its single slot.
        let manual = manual.clamp(1, MAX_MANUAL_SLOTS).min((total - 1).max(1));
        Self { total, manual }
    }
}

static QUEUE_CAPACITY_REJECTIONS: AtomicU64 = AtomicU64::new(0);

pub(crate) fn queue_capacity_rejections() -> u64 {
    QUEUE_CAPACITY_REJECTIONS.load(Ordering::Relaxed)
}

fn watchdog_cancellation_cause(renewal: bool, outcome: Result<bool, ()>) -> Option<u8> {
    match (renewal, outcome) {
        (_, Ok(true)) => None,
        (true, Ok(false)) => Some(1),
        (true, Err(())) => Some(2),
        (false, Ok(false)) => Some(3),
        (false, Err(())) => Some(4),
    }
}
fn cancellation_cause_name(cause: u8) -> &'static str {
    match cause {
        1 => "LEASE_LOST",
        2 => "LEASE_RENEW_STORAGE",
        3 => "CONFIG_OR_LIFECYCLE_CHANGED",
        4 => "VALIDITY_STORAGE",
        _ => "SHUTDOWN_OR_PARENT_CANCELLED",
    }
}

#[derive(Clone, Copy, serde::Serialize)]
struct WorkerFailure {
    at: DateTime<Utc>,
    stage: &'static str,
    code: &'static str,
}

#[derive(Default, serde::Serialize)]
struct WorkerHealth {
    #[serde(skip)]
    last_cycle_tick: Option<std::time::Instant>,
    last_attempt_at: Option<DateTime<Utc>>,
    last_success_at: Option<DateTime<Utc>>,
    failure_stage: Option<&'static str>,
    error_code: Option<&'static str>,
    last_failure: Option<WorkerFailure>,
    failed_cycles_total: u64,
}

impl WorkerHealth {
    fn snapshot(&self, responsive_for: Duration) -> Value {
        let mut value = json!(self);
        value["responsive"] = json!(
            self.last_cycle_tick
                .is_some_and(|at| at.elapsed() <= responsive_for)
        );
        value
    }

    fn record_cycle(&mut self, failure: Option<(&'static str, &'static str)>) {
        let now = Utc::now();
        self.last_cycle_tick = Some(std::time::Instant::now());
        self.last_attempt_at = Some(now);
        self.failure_stage = failure.map(|(stage, _)| stage);
        self.error_code = failure.map(|(_, code)| code);
        if let Some((stage, code)) = failure {
            self.last_failure = Some(WorkerFailure {
                at: now,
                stage,
                code,
            });
            self.failed_cycles_total += 1;
        } else {
            self.last_success_at = Some(now);
        }
    }
}

#[derive(Default, serde::Serialize)]
struct ObservationHealth {
    last_committed_observation_at: Option<DateTime<Utc>>,
    last_online_observation_at: Option<DateTime<Utc>>,
    committed_total: u64,
    offline_total: u64,
    failed_total: u64,
    last_failure: Option<WorkerFailure>,
}

pub struct MonitoringService {
    wake: Notify,
    schedule_changed: Notify,
    worker_health: std::sync::Mutex<WorkerHealth>,
    ssl_digest_health: std::sync::Mutex<WorkerHealth>,
    observation_health: std::sync::Mutex<ObservationHealth>,
    commit_success: crate::observation_metrics::Durations,
    commit_failure: crate::observation_metrics::Durations,
    logical_duration: crate::observation_metrics::Durations,
    schedule_lag: crate::observation_metrics::Durations,
    slots: Arc<Semaphore>,
    manual_slots: Arc<Semaphore>,
    pub(crate) checker: crate::network::NetworkChecker,
}
impl MonitoringService {
    #[cfg(test)]
    pub(crate) fn with_checker(checker: crate::network::NetworkChecker) -> Self {
        Self {
            checker,
            ..Self::new()
        }
    }
    pub fn metric_text(&self) -> String {
        let mut s = String::from("# TYPE app_mon_monitor_commit_seconds histogram\n");
        s += &self
            .commit_success
            .encode("app_mon_monitor_commit_seconds", "success");
        s += &self
            .commit_failure
            .encode("app_mon_monitor_commit_seconds", "failure");
        s += "# TYPE app_mon_monitor_logical_seconds histogram\n";
        s += &self
            .logical_duration
            .encode("app_mon_monitor_logical_seconds", "all");
        s += "# TYPE app_mon_scheduler_start_lag_seconds histogram\n";
        s += &self
            .schedule_lag
            .encode("app_mon_scheduler_start_lag_seconds", "scheduled");
        s + &format!(
            "# TYPE app_mon_job_queue_capacity_rejections_total counter\napp_mon_job_queue_capacity_rejections_total {}\n",
            queue_capacity_rejections()
        )
    }
    pub fn worker_health(&self) -> Value {
        self.worker_health
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .snapshot(Duration::from_secs(10))
    }

    pub(crate) fn ssl_digest_health(&self) -> Value {
        self.ssl_digest_health
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .snapshot(Duration::from_secs(45))
    }

    pub(crate) fn observation_health(&self) -> Value {
        json!(
            &*self
                .observation_health
                .lock()
                .unwrap_or_else(|e| e.into_inner())
        )
    }

    fn record_worker_cycle(&self, failure: Option<(&'static str, &'static str)>) {
        let mut health = self.worker_health.lock().unwrap_or_else(|e| e.into_inner());
        let previous = (health.failure_stage, health.error_code);
        health.record_cycle(failure);
        if previous != (health.failure_stage, health.error_code) {
            if let Some((stage, code)) = failure {
                tracing::warn!(stage, code, "Monitoring scheduler cycle deferred");
            } else {
                tracing::info!("Monitoring scheduler cycle recovered");
            }
        }
    }

    fn record_observation(&self, observation: &Value) {
        let mut health = self
            .observation_health
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let checked_at = observation["checked_at"]
            .as_str()
            .and_then(|value| value.parse::<DateTime<Utc>>().ok());
        health.committed_total += 1;
        health.last_committed_observation_at = health.last_committed_observation_at.max(checked_at);
        match observation["http"]["online"].as_bool() {
            Some(true) => {
                health.last_online_observation_at =
                    health.last_online_observation_at.max(checked_at)
            }
            Some(false) => health.offline_total += 1,
            None => {}
        }
    }

    fn record_observation_failure(&self, stage: &'static str, code: &'static str) {
        let mut health = self
            .observation_health
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        health.failed_total += 1;
        health.last_failure = Some(WorkerFailure {
            at: Utc::now(),
            stage,
            code,
        });
    }
    pub(crate) fn request_schedule_reconciliation(&self) {
        self.schedule_changed.notify_one();
    }
    pub fn active_probes(&self) -> usize {
        self.checker.active_probes()
    }
}
impl Default for MonitoringService {
    fn default() -> Self {
        Self::new()
    }
}
impl MonitoringService {
    pub fn new() -> Self {
        Self {
            wake: Notify::new(),
            schedule_changed: Notify::new(),
            worker_health: Default::default(),
            ssl_digest_health: Default::default(),
            observation_health: Default::default(),
            commit_success: Default::default(),
            commit_failure: Default::default(),
            logical_duration: Default::default(),
            schedule_lag: Default::default(),
            slots: Arc::new(Semaphore::new(MAX_MONITORING_SLOTS as usize)),
            manual_slots: Arc::new(Semaphore::new(MAX_MANUAL_SLOTS as usize)),
            checker: crate::network::NetworkChecker::new(),
        }
    }
}
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Submit {
    domains: Vec<String>,
    #[serde(default = "default_timeout")]
    timeout_seconds: u32,
    #[serde(default = "default_port")]
    tls_port: u16,
    #[serde(default)]
    override_pause: bool,
}
fn default_timeout() -> u32 {
    20
}
fn default_port() -> u16 {
    443
}
fn normalize(mut input: Submit) -> Result<Submit, ApiError> {
    if input.domains.is_empty()
        || input.domains.len() > 50
        || !(1..=20).contains(&input.timeout_seconds)
        || input.tls_port == 0
    {
        return Err(ApiError::validation());
    }
    input.domains = input
        .domains
        .iter()
        .map(|s| canonicalize(s))
        .collect::<Result<BTreeSet<_>, _>>()?
        .into_iter()
        .collect();
    Ok(input)
}
fn key(headers: &HeaderMap, required: bool) -> Result<String, ApiError> {
    match headers.get("idempotency-key") {
        Some(v) => {
            let v = v.to_str().map_err(|_| ApiError::validation())?;
            if v.is_empty() || v.len() > 128 || !v.bytes().all(|b| (33..=126).contains(&b)) {
                return Err(ApiError::validation());
            }
            Ok(v.to_owned())
        }
        None if required => Err(ApiError::validation()),
        None => Ok(Uuid::new_v4().to_string()),
    }
}
fn payload_hash(input: &Submit) -> String {
    format!("{:x}",Sha256::digest(crate::canonical::bytes(&json!({"domains":input.domains,"timeout":input.timeout_seconds,"port":input.tls_port,"override_pause":input.override_pause})).expect("serializable")))
}
fn accepted(id: Uuid, status: &str, time: Value, request_id: &str) -> Value {
    json!({"job_id":id,"kind":"monitoring","status":status,"submitted_at":time,"status_url":format!("/api/jobs/{id}"),"request_id":request_id})
}
fn admission_result(result: Result<(), &'static str>) -> Result<(), ApiError> {
    match result {
        Ok(()) | Err("DNS_FAILED" | "DNS_TIMEOUT") => Ok(()),
        Err(_) => Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "TARGET_NOT_ALLOWED",
            "Target is not allowed by network policy",
        )),
    }
}
pub(crate) async fn queue_guard(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
) -> Result<(), ApiError> {
    sqlx::query("SELECT revision FROM config_state WHERE singleton=true FOR UPDATE")
        .fetch_one(&mut **tx)
        .await
        .map_err(|_| ApiError::storage())?;
    Ok(())
}
const QUEUE_USAGE_SQL: &str = "WITH active AS MATERIALIZED (
             SELECT job_role,job_type,source_kind,parent_job_id
             FROM jobs WHERE status IN ('pending','running')
         ), outstanding AS (
             SELECT job_role,job_type,source_kind FROM active
             UNION ALL
             SELECT p.job_role,p.job_type,p.source_kind
             FROM (SELECT DISTINCT parent_job_id FROM active WHERE parent_job_id IS NOT NULL) children
             JOIN jobs p ON p.job_id=children.parent_job_id AND p.job_role='parent'
         )
         SELECT count(*) AS total,
                count(*) FILTER(WHERE source_kind='manual' AND job_role<>'child') AS manual,
                count(*) FILTER(WHERE job_type='monitoring' AND source_kind='manual') AS manual_probes,
                count(*) FILTER(WHERE job_type='monitoring' AND source_kind='scheduled') AS scheduled_probes
         FROM outstanding";

pub(crate) async fn queue_capacity(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    additional: i64,
    manual: bool,
) -> Result<(), ApiError> {
    check_queue_capacity(tx, additional, manual, false).await
}

async fn check_queue_capacity(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    additional: i64,
    manual: bool,
    manual_monitoring: bool,
) -> Result<(), ApiError> {
    let row = sqlx::query(QUEUE_USAGE_SQL)
        .fetch_one(&mut **tx)
        .await
        .map_err(|_| ApiError::storage())?;
    let exhausts_probe_headroom = manual_monitoring
        && row.get::<i64, _>("manual_probes") + additional
            > JOB_QUEUE_CAPACITY - SCHEDULED_QUEUE_RESERVE;
    if row.get::<i64, _>("total") + additional > JOB_QUEUE_CAPACITY
        || (manual && row.get::<i64, _>("manual") >= 20)
        || exhausts_probe_headroom
    {
        QUEUE_CAPACITY_REJECTIONS.fetch_add(1, Ordering::Relaxed);
        return Err(ApiError::new(
            StatusCode::TOO_MANY_REQUESTS,
            "QUEUE_FULL",
            "Monitoring queue is full",
        ));
    }
    Ok(())
}
pub(crate) async fn advance_schedule(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    job_id: Uuid,
) -> Result<(), ApiError> {
    sqlx::query("UPDATE monitor_schedules s SET last_completed_job_id=j.job_id,coalesced_slots_count=s.coalesced_slots_count+GREATEST(0,FLOOR(EXTRACT(EPOCH FROM (clock_timestamp()-j.scheduled_for))/s.interval_seconds)::bigint),next_due_at=s.anchor_at+(FLOOR(EXTRACT(EPOCH FROM (clock_timestamp()-s.anchor_at))/s.interval_seconds)::bigint+1)*make_interval(secs=>s.interval_seconds),updated_at=clock_timestamp() FROM jobs j WHERE j.job_id=$1 AND j.source_kind='scheduled' AND s.domain_id=j.domain_id AND s.generation=j.generation AND s.schedule_revision=j.schedule_revision").bind(job_id).execute(&mut **tx).await.map_err(|_|ApiError::storage())?;
    Ok(())
}
async fn existing_submission<'e>(
    conn: impl sqlx::PgExecutor<'e>,
    owner: Uuid,
    key: &str,
) -> Result<Option<(Uuid, String, Option<Uuid>)>, ApiError> {
    sqlx::query_as(
        "SELECT job_id,payload_hash,submission_request_id FROM jobs
         WHERE owner_id=$1 AND job_type='monitoring' AND idempotency_key=$2",
    )
    .bind(owner)
    .bind(key)
    .fetch_optional(conn)
    .await
    .map_err(ApiError::storage_from)
}

async fn replay_submission(
    state: &AppState,
    principal: &Principal,
    previous: (Uuid, String, Option<Uuid>),
    hash: &str,
    request_id: &str,
) -> Result<Value, ApiError> {
    let (id, previous_hash, original) = previous;
    if previous_hash != hash {
        return Err(ApiError::conflict(
            "JOB_PAYLOAD_CONFLICT",
            "Idempotency key has a different payload",
        ));
    }
    let view = job_view(&state.pool, id, principal, request_id).await?;
    FlowEvent::Replayed.record();
    tracing::info!(event = "monitoring_job_replayed", request_id, job_id = %id,
        original_request_id = original.as_ref().map(tracing::field::display), "monitoring job replayed");
    Ok(accepted(
        id,
        view["status"].as_str().unwrap_or("pending"),
        view["submitted_at"].clone(),
        request_id,
    ))
}

async fn submit(
    state: &AppState,
    principal: &Principal,
    input: Submit,
    key: String,
    request_id: &str,
) -> Result<Value, ApiError> {
    submit_with_mode(state, principal, input, key, request_id, false).await
}

async fn submit_with_mode(
    state: &AppState,
    principal: &Principal,
    input: Submit,
    key: String,
    request_id: &str,
    diagnostic_only: bool,
) -> Result<Value, ApiError> {
    principal.require_admin()?;
    let input = normalize(input)?;
    if diagnostic_only && input.domains.len() != 1 {
        return Err(ApiError::validation());
    }
    let hash = if diagnostic_only {
        format!("diagnostic:{}", payload_hash(&input))
    } else {
        payload_hash(&input)
    };
    let admission = state.operations.reserve(if diagnostic_only {
        crate::rate_limit::Operation::Diagnostic
    } else {
        crate::rate_limit::Operation::ManualMonitoring
    })?;
    if let Some(previous) = existing_submission(&state.pool, principal.user_id, &key).await? {
        return replay_submission(state, principal, previous, &hash, request_id).await;
    }
    admission.charge(
        principal.user_id,
        if diagnostic_only {
            1
        } else {
            input.domains.len().max(5) as u32
        },
    )?;
    let admission_timeout = if diagnostic_only {
        let seconds: i32 = sqlx::query_scalar(
            "SELECT COALESCE(p.check_timeout_override,20)
             FROM monitored_domains d JOIN monitor_domain_profile_settings p USING(domain_id)
             WHERE d.domain=$1 AND d.managed AND d.is_active AND d.in_use AND d.retired_at IS NULL",
        )
        .bind(&input.domains[0])
        .fetch_optional(&state.pool)
        .await
        .map_err(ApiError::storage_from)?
        .ok_or_else(ApiError::not_found)?;
        Duration::from_secs(seconds as u64)
    } else {
        Duration::from_secs(20)
    };
    let snapshot = state.configuration.snapshot().await;
    let policy = snapshot
        .settings
        .get("network_policy")
        .cloned()
        .unwrap_or_else(|| json!({"private_target_allowlist":[]}));
    tokio::time::timeout(admission_timeout, async {
        for host in &input.domains {
            admission_result(
                state
                    .monitoring
                    .checker
                    .admit(host, &policy, input.tls_port)
                    .await,
            )?;
        }

        Ok::<(), ApiError>(())
    })
    .await
    .map_err(|_| {
        ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "ADMISSION_TIMEOUT",
            "Target admission exceeded its deadline",
        )
    })??;
    let mut tx = state.pool.begin().await.map_err(|_| ApiError::storage())?;
    let revision: i64 =
        sqlx::query_scalar("SELECT revision FROM config_state WHERE singleton FOR UPDATE")
            .fetch_one(&mut *tx)
            .await
            .map_err(|_| ApiError::storage())?;
    if snapshot.revision != revision {
        return Err(ApiError::storage());
    }
    // Admission shares the configuration lock with lifecycle edits and all other submissions.
    let actor:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM users WHERE user_id=$1 AND role='admin' AND is_active AND auth_revision=$2)").bind(principal.user_id).bind(principal.auth_revision).fetch_one(&mut *tx).await.map_err(|_|ApiError::storage())?;
    if !actor {
        return Err(ApiError::forbidden());
    }
    let mut identities = Vec::new();
    for host in &input.domains {
        let found=sqlx::query("SELECT domain_id,generation,managed,is_active,in_use,retired_at IS NOT NULL AS retired FROM monitored_domains WHERE domain=$1 FOR UPDATE").bind(host).fetch_optional(&mut *tx).await.map_err(|_|ApiError::storage())?;
        if diagnostic_only
            && !found
                .as_ref()
                .is_some_and(|row| row.get::<bool, _>("managed"))
        {
            return Err(ApiError::not_found());
        }
        if let Some(row) = found {
            if !row.get::<bool, _>("is_active")
                || row.get::<bool, _>("retired")
                || (!row.get::<bool, _>("in_use") && !input.override_pause)
            {
                return Err(ApiError::conflict(
                    "DOMAIN_NOT_ELIGIBLE",
                    "Domain is disabled, retired or paused",
                ));
            }
            identities.push((
                host.clone(),
                row.get::<Uuid, _>("domain_id"),
                row.get::<i64, _>("generation"),
            ));
        } else {
            let count: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM monitored_domains WHERE retired_at IS NULL",
            )
            .fetch_one(&mut *tx)
            .await
            .map_err(|_| ApiError::storage())?;
            if count >= 1000 {
                return Err(ApiError::conflict(
                    "DOMAIN_LIMIT",
                    "Domain identity capacity is full",
                ));
            }
            let id = Uuid::new_v4();
            sqlx::query("INSERT INTO monitored_domains(domain,added_at,domain_id,managed) VALUES($1,clock_timestamp(),$2,false)").bind(host).bind(id).execute(&mut *tx).await.map_err(|_|ApiError::storage())?;
            identities.push((host.clone(), id, 1));
        }
    }
    if let Some(previous) = existing_submission(&mut *tx, principal.user_id, &key).await? {
        tx.rollback().await.map_err(ApiError::storage_from)?;
        return replay_submission(state, principal, previous, &hash, request_id).await;
    }
    let rows = input.domains.len() as i64 + i64::from(input.domains.len() > 1);
    check_queue_capacity(&mut tx, rows, true, true).await?;
    let id = Uuid::new_v4();
    let submission_request_id = Uuid::parse_str(request_id).ok();
    if identities.len() > 1 {
        sqlx::query("INSERT INTO jobs(job_id,job_role,job_type,source_kind,owner_id,owner_name,idempotency_key,payload_hash,timeout_seconds,tls_port,status,submission_request_id) VALUES($1,'parent','monitoring','manual',$2,$3,$4,$5,$6,$7,NULL,$8)").bind(id).bind(principal.user_id).bind(&principal.username).bind(&key).bind(&hash).bind(input.timeout_seconds as i32).bind(input.tls_port as i32).bind(submission_request_id).execute(&mut *tx).await.map_err(|_|ApiError::storage())?;
    }
    for (host, domain_id, generation) in identities {
        let child = if input.domains.len() == 1 {
            id
        } else {
            child_id(id, &host)
        };
        sqlx::query("INSERT INTO jobs(job_id,parent_job_id,job_role,job_type,source_kind,owner_id,owner_name,idempotency_key,payload_hash,domain,domain_id,generation,config_revision,timeout_seconds,tls_port,override_pause,status,submission_request_id,diagnostic_only) VALUES($1,$2,$3,'monitoring','manual',$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,'pending',$15,$16)").bind(child).bind((input.domains.len()>1).then_some(id)).bind(if input.domains.len()>1{"child"}else{"standalone"}).bind(principal.user_id).bind(&principal.username).bind((input.domains.len()==1).then_some(key.clone())).bind(&hash).bind(host).bind(domain_id).bind(generation).bind(revision).bind(input.timeout_seconds as i32).bind(input.tls_port as i32).bind(input.override_pause).bind(submission_request_id).bind(diagnostic_only).execute(&mut *tx).await.map_err(|_|ApiError::storage())?;
    }
    crate::audit::record(
        &mut tx,
        &principal.username,
        if diagnostic_only {
            "monitoring.diagnostic"
        } else {
            "monitoring.submit"
        },
        &id.to_string(),
        &json!({"domains":input.domains.len()}),
    )
    .await?;
    let time: chrono::DateTime<chrono::Utc> =
        sqlx::query_scalar("SELECT submitted_at FROM jobs WHERE job_id=$1")
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(|_| ApiError::storage())?;
    tx.commit().await.map_err(|_| ApiError::storage())?;
    FlowEvent::Submitted.record();
    tracing::info!(event = "monitoring_job_submitted", request_id, job_id = %id,
        target_count = input.domains.len(), "monitoring job submitted");
    state.monitoring.wake.notify_one();
    Ok(accepted(id, "pending", json!(time), request_id))
}
fn child_id(parent: Uuid, host: &str) -> Uuid {
    let mut hasher = Sha256::new();
    hasher.update(parent.as_bytes());
    hasher.update(host.as_bytes());
    let digest = hasher.finalize();
    let mut bytes = [0; 16];
    bytes.copy_from_slice(&digest[..16]);
    bytes[6] = (bytes[6] & 15) | 80;
    bytes[8] = (bytes[8] & 63) | 128;
    Uuid::from_bytes(bytes)
}
fn aggregate(statuses: &[&str]) -> &'static str {
    if statuses.iter().all(|s| *s == "completed") {
        "completed"
    } else if statuses.iter().all(|s| *s == "cancelled") {
        "cancelled"
    } else if statuses
        .iter()
        .all(|s| matches!(*s, "completed" | "failed" | "cancelled"))
    {
        "failed"
    } else if statuses.iter().all(|s| *s == "pending") {
        "pending"
    } else {
        "running"
    }
}
async fn job_view(
    pool: &PgPool,
    id: Uuid,
    principal: &Principal,
    request_id: &str,
) -> Result<Value, ApiError> {
    let rows=sqlx::query_scalar::<_,Value>("SELECT to_jsonb(j) FROM jobs j WHERE (job_id=$1 OR parent_job_id=$1) AND ((source_kind='manual' AND owner_id=$2) OR $3) ORDER BY (job_role='parent') DESC,domain LIMIT 51").bind(id).bind(principal.user_id).bind(principal.role=="admin").fetch_all(pool).await.map_err(|_|ApiError::storage())?;
    let top = rows
        .iter()
        .find(|r| r["job_id"] == id.to_string())
        .ok_or_else(ApiError::not_found)?;
    let children: Vec<_> = if top["job_role"] == "parent" {
        rows.iter().filter(|r| r["job_role"] == "child").collect()
    } else {
        vec![top]
    };
    let statuses: Vec<_> = children
        .iter()
        .filter_map(|r| r["status"].as_str())
        .collect();
    let status = aggregate(&statuses);
    let completed = statuses.iter().filter(|s| **s == "completed").count();
    let failed = statuses
        .iter()
        .filter(|s| matches!(**s, "failed" | "cancelled"))
        .count();
    let mut result = json!({"job_id":id,"kind":if top["diagnostic_only"]==true {"diagnostics"} else {"monitoring"},"status":status,"submitted_at":top["submitted_at"],"finished_at":if matches!(status,"pending"|"running"){Value::Null}else{children.iter().filter_map(|r|r["finished_at"].as_str()).max().map_or(Value::Null,|s|json!(s))},"progress":{"total":children.len(),"completed":completed,"failed":failed},"request_id":request_id,"results":children.iter().map(|r|json!({"domain":r["domain"],"status":r["status"],"error_code":r["error_code"],"result_url":if r["status"]=="completed" && r["diagnostic_only"]!=true{json!(format!("/api/history?job_id={}",r["job_id"].as_str().unwrap_or_default()))}else{Value::Null},"result":r["result"]})).collect::<Vec<_>>()});
    if top["job_role"] != "parent" {
        result["result"] = top["result"].clone();
        result["error_code"] = top["error_code"].clone();
    } else if status == "failed" {
        result["error_code"] = json!("PARTIAL_BATCH_FAILURE");
    }
    Ok(result)
}
async fn canonical(
    State(state): State<AppState>,
    principal: Principal,
    headers: HeaderMap,
    axum::Extension(request_id): axum::Extension<String>,
    Json(input): Json<Submit>,
) -> Result<Response, ApiError> {
    let result = submit(&state, &principal, input, key(&headers, true)?, &request_id).await?;
    Ok(job_response(result, false))
}
async fn quick_diagnostics(
    State(state): State<AppState>,
    principal: Principal,
    Path(domain): Path<String>,
    headers: HeaderMap,
    axum::Extension(request_id): axum::Extension<String>,
) -> Result<Response, ApiError> {
    let input = Submit {
        domains: vec![domain],
        timeout_seconds: default_timeout(),
        tls_port: default_port(),
        override_pause: false,
    };
    let mut result = submit_with_mode(
        &state,
        &principal,
        input,
        key(&headers, true)?,
        &request_id,
        true,
    )
    .await?;
    result["kind"] = json!("diagnostics");
    Ok(job_response(result, false))
}

fn job_response(result: Value, deprecated: bool) -> Response {
    let location = result["status_url"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    let mut r = (
        StatusCode::ACCEPTED,
        [("location", location), ("cache-control", "no-store".into())],
        Json(result),
    )
        .into_response();
    if deprecated {
        r.headers_mut()
            .insert("deprecation", "true".parse().unwrap());
    }
    r
}
async fn get_job(
    State(state): State<AppState>,
    principal: Principal,
    Path(id): Path<Uuid>,
    axum::Extension(request_id): axum::Extension<String>,
) -> Result<Json<Value>, ApiError> {
    if let Some(job) = crate::alert_jobs::job_view(&state.pool, id, &principal, &request_id).await?
    {
        return Ok(Json(job));
    }
    if let Some(job) = crate::backup::job_status(&state.pool, &principal, id, &request_id).await? {
        return Ok(Json(job));
    }
    if let Some(job) = crate::security_scanning::get_job(&state, &principal, id).await? {
        return Ok(Json(job));
    }
    Ok(Json(
        job_view(&state.pool, id, &principal, &request_id).await?,
    ))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LegacyQuery {
    port: Option<u16>,
    timeout: Option<f64>,
    #[serde(default)]
    override_pause: bool,
}
async fn single(
    State(state): State<AppState>,
    principal: Principal,
    Path(host): Path<String>,
    query: Result<Query<LegacyQuery>, axum::extract::rejection::QueryRejection>,
    headers: HeaderMap,
    axum::Extension(request_id): axum::Extension<String>,
    axum::Extension(ingress): axum::Extension<tokio::time::Instant>,
) -> Result<Response, ApiError> {
    let Query(q) = query.map_err(|_| ApiError::validation())?;
    let deadline = ingress + Duration::from_secs(20);
    let accepted = tokio::time::timeout_at(
        deadline,
        submit(
            &state,
            &principal,
            Submit {
                domains: vec![host],
                timeout_seconds: legacy_timeout(q.timeout.unwrap_or(20.0))?,
                tls_port: q.port.unwrap_or(443),
                override_pause: q.override_pause,
            },
            key(&headers, false)?,
            &request_id,
        ),
    )
    .await
    .map_err(|_| {
        ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "ADMISSION_TIMEOUT",
            "Admission deadline expired; retry with the same idempotency key",
        )
    })??;
    let id = Uuid::parse_str(accepted["job_id"].as_str().ok_or_else(ApiError::storage)?)
        .map_err(|_| ApiError::storage())?;
    while tokio::time::Instant::now() < deadline {
        let result = match tokio::time::timeout_at(
            deadline,
            job_view(&state.pool, id, &principal, &request_id),
        )
        .await
        {
            Ok(value) => value?,
            Err(_) => break,
        };
        if result["status"] == "completed" {
            let mut response = Json(result["result"].clone()).into_response();
            response
                .headers_mut()
                .insert("cache-control", "no-store".parse().unwrap());
            response
                .headers_mut()
                .insert("deprecation", "true".parse().unwrap());
            return Ok(response);
        }
        if matches!(result["status"].as_str(), Some("failed" | "cancelled")) {
            return Ok(job_response(accepted, true));
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    Ok(job_response(accepted, true))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Bulk {
    domains: Vec<String>,
    #[serde(default = "legacy_default_timeout")]
    timeout: f64,
}
fn legacy_default_timeout() -> f64 {
    20.0
}
fn legacy_timeout(value: f64) -> Result<u32, ApiError> {
    if !value.is_finite() || !(1.0..=20.0).contains(&value) {
        return Err(ApiError::validation());
    }
    // The integer job budget only tightens fractional legacy timeouts.
    Ok(value.floor() as u32)
}
async fn bulk(
    State(state): State<AppState>,
    principal: Principal,
    headers: HeaderMap,
    axum::Extension(request_id): axum::Extension<String>,
    Json(input): Json<Bulk>,
) -> Result<Response, ApiError> {
    let result = submit(
        &state,
        &principal,
        Submit {
            domains: input.domains,
            timeout_seconds: legacy_timeout(input.timeout)?,
            tls_port: 443,
            override_pause: false,
        },
        key(&headers, false)?,
        &request_id,
    )
    .await?;
    Ok(job_response(result, true))
}
async fn trigger(
    State(state): State<AppState>,
    principal: Principal,
    headers: HeaderMap,
    axum::Extension(request_id): axum::Extension<String>,
) -> Result<Response, ApiError> {
    principal.require_admin()?;
    let domains=sqlx::query_scalar::<_,String>("SELECT domain FROM monitored_domains WHERE managed AND is_active AND in_use AND retired_at IS NULL ORDER BY domain LIMIT 51").fetch_all(&state.pool).await.map_err(|_|ApiError::storage())?;
    let result = submit(
        &state,
        &principal,
        Submit {
            domains,
            timeout_seconds: 20,
            tls_port: 443,
            override_pause: false,
        },
        key(&headers, false)?,
        &request_id,
    )
    .await?;
    Ok(job_response(result, true))
}
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/jobs/monitoring", post(canonical))
        .route("/monitor/diagnostics/{domain}", post(quick_diagnostics))
        .route("/jobs/{job_id}", get(get_job))
        .route("/check/bulk", post(bulk))
        .route("/check/{domain}", get(single))
        .route("/monitor/trigger", post(trigger))
}

pub async fn run(state: AppState) {
    tokio::join!(
        run_probes(&state),
        run_ssl_digest(&state),
        crate::daily_summary::run(&state),
        crate::scheduled_reports::run(&state),
        crate::incident_reminders::run(&state),
        crate::maintenance::run(&state),
        crate::incident_evidence::run_retention(&state)
    );
}

async fn run_ssl_digest(state: &AppState) {
    loop {
        let result = tokio::select! {
            biased;
            _ = state.cancel.cancelled() => return,
            result = crate::alerts::enqueue_ssl_digest(&state.pool) => result,
        };
        state
            .monitoring
            .ssl_digest_health
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .record_cycle(
                result
                    .as_ref()
                    .err()
                    .map(|error| ("enqueue_ssl_digest", error.code)),
            );
        let delay = match result {
            Ok(()) => Duration::from_secs(30),
            Err(error) => {
                tracing::warn!(code = error.code, "SSL digest cycle failed");
                Duration::from_secs(5)
            }
        };
        tokio::select! {
            _ = state.cancel.cancelled() => return,
            _ = tokio::time::sleep(delay) => {}
        }
    }
}

async fn run_probes(state: &AppState) {
    let mut workers = tokio::task::JoinSet::new();
    let mut reconcile_at = tokio::time::Instant::now();
    loop {
        if state.cancel.is_cancelled() {
            break;
        }
        while let Some(result) = workers.try_join_next() {
            if result.is_err() {
                state
                    .monitoring
                    .record_observation_failure("worker_task", "MONITOR_WORKER_FAILED");
                tracing::error!(code = "MONITOR_WORKER_FAILED", "monitor worker terminated");
            }
        }
        let maintenance = async {
            let periodic = tokio::time::Instant::now() >= reconcile_at;
            if periodic {
                reconcile_schedules(state)
                    .await
                    .map_err(|e| ("reconcile_schedules", e.code))?;
            }
            enqueue_due(state)
                .await
                .map_err(|e| ("enqueue_due", e.code))?;
            if periodic {
                reclaim_expired(state)
                    .await
                    .map_err(|e| ("reclaim_expired", e.code))?;
                reconcile_at = tokio::time::Instant::now() + Duration::from_secs(1);
            }
            Ok::<(), (&'static str, &'static str)>(())
        }
        .await;
        if let Err(failure) = maintenance {
            state.monitoring.record_worker_cycle(Some(failure));
            tokio::select! { _=state.cancel.cancelled()=>break, _=tokio::time::sleep(Duration::from_secs(1))=>{} }
            continue;
        }
        let mut claim_failure = None;
        while let Ok(permit) = state.monitoring.slots.clone().try_acquire_owned() {
            match claim(state).await {
                Ok(Some(job)) => {
                    let manual_permit = if job["source_kind"] == "manual" {
                        match state.monitoring.manual_slots.clone().try_acquire_owned() {
                            Ok(permit) => Some(permit),
                            Err(_) => {
                                release_claim(state, &job).await;
                                break;
                            }
                        }
                    } else {
                        None
                    };
                    let state = state.clone();
                    workers.spawn(async move {
                        let _permit = permit;
                        let _manual_permit = manual_permit;
                        execute(&state, job).await;
                    });
                }
                Ok(None) => break,
                Err(error) => {
                    claim_failure = Some(("claim", error.code));
                    break;
                }
            }
        }
        state.monitoring.record_worker_cycle(claim_failure);
        tokio::select! {
            _ = state.cancel.cancelled() => break,
            _ = state.monitoring.wake.notified() => {},
            _ = state.monitoring.schedule_changed.notified() => {
                reconcile_at = tokio::time::Instant::now();
            },
            _ = tokio::time::sleep_until(reconcile_at) => {},
            result = workers.join_next(), if !workers.is_empty() => {
                if matches!(result, Some(Err(_))) {
                    state.monitoring.record_observation_failure("worker_task", "MONITOR_WORKER_FAILED");
                tracing::error!(code = "MONITOR_WORKER_FAILED", "monitor worker terminated");
                }
                // Give simultaneous completions a short window to share one refill.
                tokio::select! {
                    _ = state.cancel.cancelled() => break,
                    _ = tokio::time::sleep(Duration::from_millis(25)) => {}
                }
            }
        }
    }
    while workers.join_next().await.is_some() {}
}
async fn reconcile_schedules(state: &AppState) -> Result<(), ApiError> {
    let mut tx = state.pool.begin().await.map_err(|_| ApiError::storage())?;
    queue_guard(&mut tx).await?;
    sqlx::query("INSERT INTO monitor_domain_state(domain_id,generation) SELECT domain_id,generation FROM monitored_domains ON CONFLICT(domain_id) DO UPDATE SET generation=excluded.generation,last_applied_seq=0,latest_result=NULL,last_allocated_seq=CASE WHEN monitor_domain_state.generation<>excluded.generation THEN 0 ELSE monitor_domain_state.last_allocated_seq END,last_allocated_observed_at=CASE WHEN monitor_domain_state.generation<>excluded.generation THEN NULL ELSE monitor_domain_state.last_allocated_observed_at END,active_job_id=NULL,active_lease_owner=NULL,active_lease_token=NULL,active_lease_until=NULL,lease_fence_counter=monitor_domain_state.lease_fence_counter+CASE WHEN monitor_domain_state.generation<>excluded.generation THEN 1 ELSE 0 END,updated_at=clock_timestamp() WHERE monitor_domain_state.generation<>excluded.generation").execute(&mut *tx).await.map_err(|_|ApiError::storage())?;
    sqlx::query("UPDATE jobs j SET status='cancelled',error_code='DOMAIN_GENERATION_CHANGED',finished_at=clock_timestamp() FROM monitored_domains d WHERE j.domain_id=d.domain_id AND j.status IN ('pending','running') AND j.generation<>d.generation").execute(&mut *tx).await.map_err(|_|ApiError::storage())?;
    sqlx::query("UPDATE jobs j SET status='cancelled',error_code='SCHEDULE_REVISION_CHANGED',finished_at=clock_timestamp() FROM monitored_domains d WHERE j.domain_id=d.domain_id AND j.status='pending' AND j.source_kind='scheduled' AND j.generation=d.generation AND j.schedule_revision IS DISTINCT FROM d.schedule_revision").execute(&mut *tx).await.map_err(|_|ApiError::storage())?;
    sqlx::query(
        "WITH desired AS (
            SELECT d.domain_id, d.generation, d.schedule_revision,
                   d.is_active AND d.in_use AND d.retired_at IS NULL AS enabled,
                   get_byte(uuid_send(d.domain_id),0)*256+
                       get_byte(uuid_send(d.domain_id),1) AS phase_seed,
                   COALESCE(p.scan_interval_override,
                       (SELECT (value::jsonb)::integer FROM app_config
                        WHERE key='scheduler_interval'),60) AS interval_seconds
            FROM monitored_domains d JOIN monitor_domain_profile_settings p USING(domain_id)
         )
         INSERT INTO monitor_schedules
             (domain_id,generation,schedule_revision,enabled,anchor_at,interval_seconds,next_due_at)
         SELECT domain_id,generation,schedule_revision,enabled,
                date_trunc('day',statement_timestamp())+make_interval(secs=>
                    (phase_seed+schedule_revision)%interval_seconds),
                interval_seconds,statement_timestamp()+make_interval(secs=>1+phase_seed%15)
         FROM desired
         ON CONFLICT(domain_id) DO UPDATE
             SET generation=excluded.generation, schedule_revision=excluded.schedule_revision,
                 enabled=excluded.enabled, anchor_at=excluded.anchor_at,
                 interval_seconds=excluded.interval_seconds, next_due_at=excluded.next_due_at,
                 updated_at=statement_timestamp()
         WHERE (monitor_schedules.generation,monitor_schedules.schedule_revision,
                monitor_schedules.enabled,monitor_schedules.interval_seconds)
               IS DISTINCT FROM (excluded.generation,excluded.schedule_revision,
                                 excluded.enabled,excluded.interval_seconds)",
    )
    .execute(&mut *tx)
    .await
    .map_err(|_| ApiError::storage())?;
    tx.commit().await.map_err(|_| ApiError::storage())?;
    Ok(())
}
// The guard held by enqueue_due serializes the budget with other admissions.
static ENQUEUE_BATCH_SQL: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    format!(
        "WITH candidates AS MATERIALIZED (
             SELECT s.domain_id,s.generation,s.schedule_revision,s.next_due_at,d.domain,
                    slot.latest_slot,
                    s.next_due_at-make_interval(secs=>c.priority_boost_seconds) AS priority_at
             FROM monitor_schedules s
             JOIN monitored_domains d USING(domain_id)
             JOIN monitor_domain_criticality c USING(domain_id)
             JOIN monitor_domain_state st USING(domain_id)
             CROSS JOIN LATERAL (
                 SELECT GREATEST(s.next_due_at,
                     s.anchor_at+floor(EXTRACT(EPOCH FROM (statement_timestamp()-s.anchor_at))
                         /s.interval_seconds)::bigint*make_interval(secs=>s.interval_seconds))
                     AS latest_slot
             ) slot
             WHERE s.enabled AND s.next_due_at<=statement_timestamp()
               AND s.generation=d.generation AND s.generation=st.generation
               AND s.schedule_revision=d.schedule_revision
               AND d.is_active AND d.in_use AND d.retired_at IS NULL
               AND st.active_job_id IS NULL
               AND NOT EXISTS(SELECT 1 FROM jobs j WHERE j.domain_id=d.domain_id
                   AND j.generation=d.generation AND j.status IN ('pending','running'))
               AND NOT EXISTS(SELECT 1 FROM jobs j WHERE j.domain_id=d.domain_id
                   AND j.generation=d.generation AND j.schedule_revision=s.schedule_revision
                   AND j.source_kind='scheduled' AND j.scheduled_for=slot.latest_slot)
             ORDER BY priority_at,s.next_due_at,s.domain_id
             FOR UPDATE OF d,st,s SKIP LOCKED LIMIT 8
         ), budget AS MATERIALIZED (
             SELECT CASE WHEN EXISTS (SELECT 1 FROM candidates)
                 THEN (SELECT GREATEST(0,LEAST($1-total,$2-scheduled_probes))
                       FROM ({QUEUE_USAGE_SQL}) usage)
                 ELSE 0 END AS slots
         ), admitted AS MATERIALIZED (
             SELECT gen_random_uuid() AS job_id,candidates.*
             FROM candidates ORDER BY priority_at,next_due_at,domain_id
             LIMIT (SELECT slots FROM budget)
         ), inserted AS (
             INSERT INTO jobs(job_id,job_role,job_type,source_kind,owner_id,owner_name,payload_hash,
                              domain,domain_id,generation,schedule_revision,scheduled_for,
                              timeout_seconds,tls_port,status,submitted_at)
             SELECT job_id,'standalone','monitoring','scheduled',
                    '00000000-0000-0000-0000-000000000000'::uuid,'scheduler',
                    concat('scheduled:',domain_id,':',generation,':',schedule_revision,':',
                           (EXTRACT(EPOCH FROM latest_slot)*1000000)::bigint),
                    domain,domain_id,generation,schedule_revision,latest_slot,20,443,'pending',
                    statement_timestamp()+row_number() OVER (ORDER BY priority_at,next_due_at,domain_id)
                        * interval '1 microsecond'
             FROM admitted ORDER BY priority_at,next_due_at,domain_id
             ON CONFLICT (domain_id,generation,schedule_revision,scheduled_for)
                 WHERE source_kind='scheduled' AND scheduled_for IS NOT NULL DO NOTHING
             RETURNING job_id,domain_id,generation,schedule_revision,scheduled_for
         ), advanced AS (
             UPDATE monitor_schedules s SET
                 coalesced_slots_count=s.coalesced_slots_count+GREATEST(0,
                     EXTRACT(EPOCH FROM (i.scheduled_for-a.next_due_at))::bigint/s.interval_seconds),
                 next_due_at=i.scheduled_for,updated_at=clock_timestamp()
             FROM inserted i JOIN admitted a USING(job_id)
             WHERE s.domain_id=i.domain_id AND s.generation=i.generation
               AND s.schedule_revision=i.schedule_revision
             RETURNING s.domain_id
         )
         SELECT (SELECT count(*) FROM candidates) > (SELECT slots FROM budget),
                (SELECT count(*) FROM inserted), (SELECT count(*) FROM advanced)"
    )
});

async fn enqueue_due(state: &AppState) -> Result<(), ApiError> {
    let mut tx = state.pool.begin().await.map_err(|_| ApiError::storage())?;
    queue_guard(&mut tx).await?;
    sqlx::query("UPDATE jobs j SET status='cancelled',error_code='COALESCED',finished_at=clock_timestamp() FROM monitor_schedules s WHERE j.domain_id=s.domain_id AND j.generation=s.generation AND j.schedule_revision=s.schedule_revision AND j.source_kind='scheduled' AND j.status='pending' AND j.scheduled_for+make_interval(secs=>s.interval_seconds)<=clock_timestamp()").execute(&mut *tx).await.map_err(|_|ApiError::storage())?;
    let (deferred, inserted, advanced): (bool, i64, i64) = sqlx::query_as(&ENQUEUE_BATCH_SQL)
        .bind(JOB_QUEUE_CAPACITY)
        .bind(JOB_QUEUE_CAPACITY - MANUAL_QUEUE_RESERVE)
        .fetch_one(&mut *tx)
        .await
        .map_err(ApiError::storage_from)?;
    if inserted != advanced {
        return Err(ApiError::storage());
    }
    if deferred {
        QUEUE_CAPACITY_REJECTIONS.fetch_add(1, Ordering::Relaxed);
    }
    tx.commit().await.map_err(|_| ApiError::storage())?;
    Ok(())
}
async fn reclaim_expired(state: &AppState) -> Result<(), ApiError> {
    let mut tx = state.pool.begin().await.map_err(|_| ApiError::storage())?;
    queue_guard(&mut tx).await?;
    let rows=sqlx::query("SELECT j.job_id,j.domain_id,j.generation,j.recovery_count,j.lease_token,j.submission_request_id,d.generation AS current_generation FROM jobs j JOIN monitored_domains d USING(domain_id) JOIN monitor_domain_state s USING(domain_id) WHERE j.job_type='monitoring' AND j.status='running' AND j.lease_until<clock_timestamp() AND j.network_not_after+interval '5 seconds'<clock_timestamp() ORDER BY j.lease_until FOR UPDATE OF d,s,j SKIP LOCKED LIMIT 50").fetch_all(&mut *tx).await.map_err(|_|ApiError::storage())?;
    let mut expired = Vec::with_capacity(rows.len());
    for row in rows {
        let id: Uuid = row.get("job_id");
        let did: Uuid = row.get("domain_id");
        let job_generation: i64 = row.get("generation");
        let current: i64 = row.get("current_generation");
        let retries: i32 = row.get("recovery_count");
        let token: Option<i64> = row.get("lease_token");
        let (status, code) = if job_generation != current {
            ("cancelled", Some("DOMAIN_GENERATION_CHANGED"))
        } else if retries < 1 {
            ("pending", None)
        } else {
            ("failed", Some("RETRY_EXHAUSTED"))
        };
        sqlx::query("UPDATE jobs SET status=$2,error_code=$3,finished_at=CASE WHEN $2 IN ('failed','cancelled') THEN clock_timestamp() ELSE NULL END,recovery_count=recovery_count+CASE WHEN $2='pending' THEN 1 ELSE 0 END,lease_owner=NULL,lease_token=NULL,lease_until=NULL,started_at=CASE WHEN $2='pending' THEN NULL ELSE started_at END WHERE job_id=$1").bind(id).bind(status).bind(code).execute(&mut *tx).await.map_err(|_|ApiError::storage())?;
        sqlx::query("UPDATE monitor_domain_state SET active_job_id=NULL,active_lease_owner=NULL,active_lease_token=NULL,active_lease_until=NULL,lease_fence_counter=lease_fence_counter+1,updated_at=clock_timestamp() WHERE domain_id=$1 AND active_job_id=$2 AND active_lease_token IS NOT DISTINCT FROM $3").bind(did).bind(id).bind(token).execute(&mut *tx).await.map_err(|_|ApiError::storage())?;
        sqlx::query("UPDATE monitor_job_attempts SET ended_at=clock_timestamp(),outcome=$3,failure_code=$4 WHERE job_id=$1 AND lease_token=$2").bind(id).bind(token).bind(status).bind(code).execute(&mut *tx).await.map_err(|_|ApiError::storage())?;
        if status != "pending" {
            advance_schedule(&mut tx, id).await?;
        }
        expired.push((
            id,
            token,
            status,
            row.get::<Option<Uuid>, _>("submission_request_id"),
        ));
    }
    tx.commit().await.map_err(|_| ApiError::storage())?;
    for (id, lease_token, outcome, request) in expired {
        match outcome {
            "pending" => FlowEvent::Recovered.record(),
            "failed" => FlowEvent::Failed.record(),
            _ => {}
        }
        tracing::info!(event = "monitoring_lease_expired", job_id = %id, lease_token,
            request_id = request.as_ref().map(tracing::field::display), outcome,
            "monitoring lease expired");
    }
    Ok(())
}

async fn claim(state: &AppState) -> Result<Option<Value>, ApiError> {
    let owner = Uuid::new_v4();
    let mut tx = state.pool.begin().await.map_err(|_| ApiError::storage())?;
    queue_guard(&mut tx).await?;
    let active = sqlx::query(
        "SELECT count(*) AS total,count(*) FILTER(WHERE source_kind='manual') AS manual,
                COALESCE((SELECT (value::jsonb)::bigint FROM app_config
                          WHERE key='scheduler_max_concurrent'),8) AS configured_total,
                COALESCE((SELECT (value::jsonb)::bigint FROM app_config
                          WHERE key='bulk_max_concurrent'),2) AS configured_manual
         FROM jobs WHERE status='running' AND job_type='monitoring'",
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(|_| ApiError::storage())?;
    let limits = ProbeLimits::from_config(
        active.get("configured_total"),
        active.get("configured_manual"),
    );
    if active.get::<i64, _>("total") >= limits.total {
        return Ok(None);
    }
    let allow_manual = active.get::<i64, _>("manual") < limits.manual;

    let row=sqlx::query("SELECT j.job_id,j.domain,j.domain_id,j.generation,j.schedule_revision,LEAST(j.timeout_seconds,p.check_timeout_override) AS timeout_seconds,j.tls_port,j.override_pause,j.source_kind,d.generation AS current_generation,d.is_active,d.in_use,d.retired_at IS NOT NULL AS retired,st.lease_fence_counter,st.last_allocated_seq,st.last_allocated_observed_at FROM jobs j JOIN monitored_domains d ON d.domain_id=j.domain_id JOIN monitor_domain_profile_settings p ON p.domain_id=d.domain_id JOIN monitor_domain_state st ON st.domain_id=d.domain_id WHERE j.job_type='monitoring' AND j.status='pending' AND j.not_before<=clock_timestamp() AND ($1 OR j.source_kind<>'manual') AND st.active_job_id IS NULL AND j.generation=d.generation AND d.is_active AND d.retired_at IS NULL AND ((j.source_kind='scheduled' AND d.in_use AND j.schedule_revision=d.schedule_revision) OR (j.source_kind='manual' AND (d.in_use OR j.override_pause))) ORDER BY ($2 AND j.source_kind='manual') DESC,j.submitted_at,j.job_id FOR UPDATE OF d,st,j SKIP LOCKED LIMIT 1").bind(allow_manual).bind(limits.total > 1).fetch_optional(&mut *tx).await.map_err(|_|ApiError::storage())?;
    let Some(row) = row else {
        tx.commit().await.map_err(|_| ApiError::storage())?;
        return Ok(None);
    };
    let id: Uuid = row.get("job_id");
    let did: Uuid = row.get("domain_id");
    let token: i64 = row.get::<i64, _>("lease_fence_counter") + 1;
    let seq: i64 = row.get::<i64, _>("last_allocated_seq") + 1;
    let observed:chrono::DateTime<chrono::Utc>=sqlx::query_scalar("SELECT GREATEST(clock_timestamp(),COALESCE($1::timestamptz+interval '1 microsecond','-infinity'::timestamptz))").bind(row.get::<Option<chrono::DateTime<chrono::Utc>>,_>("last_allocated_observed_at")).fetch_one(&mut *tx).await.map_err(|_|ApiError::storage())?;
    let job=sqlx::query_scalar::<_,Value>("UPDATE jobs SET status='running',started_at=clock_timestamp(),timeout_seconds=$6,network_not_after=clock_timestamp()+make_interval(secs=>$6),lease_owner=$2,lease_token=$3,lease_until=clock_timestamp()+interval '45 seconds',claim_count=claim_count+1,observation_seq=$4,observed_at=$5,schedule_revision=COALESCE(schedule_revision,(SELECT schedule_revision FROM monitored_domains WHERE domain_id=jobs.domain_id)) WHERE job_id=$1 RETURNING to_jsonb(jobs)").bind(id).bind(owner).bind(token).bind(seq).bind(observed).bind(row.get::<i32, _>("timeout_seconds")).fetch_one(&mut *tx).await.map_err(|_|ApiError::storage())?;
    sqlx::query("UPDATE monitor_domain_state SET active_job_id=$2,active_lease_owner=$3,active_lease_token=$4,active_lease_until=clock_timestamp()+interval '45 seconds',lease_fence_counter=$4,last_allocated_seq=$5,last_allocated_observed_at=$6,updated_at=clock_timestamp() WHERE domain_id=$1").bind(did).bind(id).bind(owner).bind(token).bind(seq).bind(observed).execute(&mut *tx).await.map_err(|_|ApiError::storage())?;
    sqlx::query("INSERT INTO monitor_job_attempts(job_id,lease_token,observation_seq,network_not_after) SELECT job_id,lease_token,observation_seq,network_not_after FROM jobs WHERE job_id=$1").bind(id).execute(&mut *tx).await.map_err(|_|ApiError::storage())?;
    tx.commit().await.map_err(|_| ApiError::storage())?;
    if job["source_kind"] == "scheduled"
        && let (Ok(started), Ok(scheduled)) = (
            serde_json::from_value::<chrono::DateTime<chrono::Utc>>(job["started_at"].clone()),
            serde_json::from_value::<chrono::DateTime<chrono::Utc>>(job["scheduled_for"].clone()),
        )
    {
        state
            .monitoring
            .schedule_lag
            .record((started - scheduled).to_std().unwrap_or_default());
    }
    FlowEvent::Claimed.record();
    tracing::info!(event = "monitoring_job_claimed", job_id = %id, lease_token = token,
        source = job["source_kind"].as_str(), domain_id = %did,
        request_id = job["submission_request_id"].as_str(), parent_job_id = job["parent_job_id"].as_str(),
        "monitoring job claimed");
    let mut job = job;
    job["_lease_owner"] = json!(owner);
    job["_lease_token"] = json!(token);
    job["_observation_seq"] = json!(seq);
    Ok(Some(job))
}
async fn release_claim(state: &AppState, job: &Value) {
    let Some(id) = job["job_id"].as_str().and_then(|s| Uuid::parse_str(s).ok()) else {
        return;
    };
    let Some(owner) = job["_lease_owner"]
        .as_str()
        .and_then(|s| Uuid::parse_str(s).ok())
    else {
        return;
    };
    let Some(token) = job["_lease_token"].as_i64() else {
        return;
    };
    let Ok(did) = sqlx::query_scalar::<_, Uuid>("SELECT domain_id FROM jobs WHERE job_id=$1")
        .bind(id)
        .fetch_one(&state.pool)
        .await
    else {
        return;
    };
    let Ok(mut tx) = state.pool.begin().await else {
        return;
    };
    if sqlx::query("SELECT domain_id FROM monitored_domains WHERE domain_id=$1 FOR UPDATE")
        .bind(did)
        .fetch_optional(&mut *tx)
        .await
        .is_err()
    {
        return;
    }
    let current=sqlx::query("SELECT active_job_id,active_lease_owner,active_lease_token FROM monitor_domain_state WHERE domain_id=$1 FOR UPDATE").bind(did).fetch_optional(&mut *tx).await;
    let Ok(Some(row)) = current else { return };
    if row.get::<Option<Uuid>, _>("active_job_id") != Some(id)
        || row.get::<Option<Uuid>, _>("active_lease_owner") != Some(owner)
        || row.get::<Option<i64>, _>("active_lease_token") != Some(token)
    {
        return;
    }
    if sqlx::query("UPDATE jobs SET status='pending',started_at=NULL,network_not_after=NULL,lease_owner=NULL,lease_token=NULL,lease_until=NULL WHERE job_id=$1 AND status='running' AND lease_owner=$2 AND lease_token=$3").bind(id).bind(owner).bind(token).execute(&mut *tx).await.is_ok(){let _=sqlx::query("UPDATE monitor_domain_state SET active_job_id=NULL,active_lease_owner=NULL,active_lease_token=NULL,active_lease_until=NULL,lease_fence_counter=lease_fence_counter+1,updated_at=clock_timestamp() WHERE domain_id=$1").bind(did).execute(&mut *tx).await;}
    let _ = tx.commit().await;
}
async fn finish(pool: &PgPool, job: &Value, id: Uuid, code: &'static str) {
    let Some(owner) = job["_lease_owner"]
        .as_str()
        .and_then(|s| Uuid::parse_str(s).ok())
    else {
        return;
    };
    let Some(token) = job["_lease_token"].as_i64() else {
        return;
    };
    let Ok(did) = sqlx::query_scalar::<_, Uuid>("SELECT domain_id FROM jobs WHERE job_id=$1")
        .bind(id)
        .fetch_one(pool)
        .await
    else {
        return;
    };
    let Ok(mut tx) = pool.begin().await else {
        return;
    };
    if sqlx::query("SELECT domain_id FROM monitored_domains WHERE domain_id=$1 FOR UPDATE")
        .bind(did)
        .fetch_optional(&mut *tx)
        .await
        .is_err()
    {
        return;
    }
    let current=sqlx::query("SELECT active_job_id,active_lease_owner,active_lease_token FROM monitor_domain_state WHERE domain_id=$1 FOR UPDATE").bind(did).fetch_optional(&mut *tx).await;
    let Ok(Some(row)) = current else { return };
    if row.get::<Option<Uuid>, _>("active_job_id") != Some(id)
        || row.get::<Option<Uuid>, _>("active_lease_owner") != Some(owner)
        || row.get::<Option<i64>, _>("active_lease_token") != Some(token)
    {
        return;
    }
    let failed=sqlx::query("UPDATE jobs SET status='failed',error_code=$3,finished_at=clock_timestamp() WHERE job_id=$1 AND status='running' AND lease_owner=$2 AND lease_token=$4 AND lease_until>clock_timestamp()").bind(id).bind(owner).bind(code).bind(token).execute(&mut *tx).await;
    let changed = failed.is_ok_and(|r| r.rows_affected() == 1);
    if changed {
        let _=sqlx::query("UPDATE monitor_domain_state SET active_job_id=NULL,active_lease_owner=NULL,active_lease_token=NULL,active_lease_until=NULL,updated_at=clock_timestamp() WHERE domain_id=$1").bind(did).execute(&mut *tx).await;
        let _=sqlx::query("UPDATE monitor_job_attempts SET ended_at=clock_timestamp(),outcome='failed',failure_code=$3 WHERE job_id=$1 AND lease_token=$2").bind(id).bind(token).bind(code).execute(&mut *tx).await;
        if advance_schedule(&mut tx, id).await.is_err() {
            return;
        }
    }
    if tx.commit().await.is_ok() && changed {
        FlowEvent::Failed.record();
        tracing::warn!(event = "monitoring_job_failed", job_id = %id, lease_token = token,
            request_id = job["submission_request_id"].as_str(), code, "monitoring job failed");
    }
}
async fn renew_lease(
    pool: &PgPool,
    id: Uuid,
    did: Uuid,
    generation: i64,
    owner: Uuid,
    token: i64,
) -> Result<bool, ApiError> {
    let mut tx = pool.begin().await.map_err(|_| ApiError::storage())?;
    let current_generation=sqlx::query_scalar::<_,i64>("SELECT generation FROM monitored_domains WHERE domain_id=$1 AND is_active AND retired_at IS NULL FOR UPDATE").bind(did).fetch_optional(&mut *tx).await.map_err(|_|ApiError::storage())?;
    if current_generation != Some(generation) {
        return Ok(false);
    }
    let state=sqlx::query("SELECT active_job_id,active_lease_owner,active_lease_token FROM monitor_domain_state WHERE domain_id=$1 FOR UPDATE").bind(did).fetch_optional(&mut *tx).await.map_err(|_|ApiError::storage())?;
    let Some(state) = state else { return Ok(false) };
    if state.get::<Option<Uuid>, _>("active_job_id") != Some(id)
        || state.get::<Option<Uuid>, _>("active_lease_owner") != Some(owner)
        || state.get::<Option<i64>, _>("active_lease_token") != Some(token)
    {
        return Ok(false);
    }
    let job=sqlx::query("UPDATE jobs SET lease_until=clock_timestamp()+interval '45 seconds' WHERE job_id=$1 AND status='running' AND lease_owner=$2 AND lease_token=$3 AND lease_until>clock_timestamp() RETURNING lease_until").bind(id).bind(owner).bind(token).fetch_optional(&mut *tx).await.map_err(|_|ApiError::storage())?;
    let Some(job) = job else { return Ok(false) };
    sqlx::query("UPDATE monitor_domain_state SET active_lease_until=$2,updated_at=clock_timestamp() WHERE domain_id=$1").bind(did).bind(job.get::<chrono::DateTime<chrono::Utc>,_>("lease_until")).execute(&mut *tx).await.map_err(|_|ApiError::storage())?;
    tx.commit().await.map_err(|_| ApiError::storage())?;
    Ok(true)
}

async fn execute(state: &AppState, job: Value) {
    let Some(id) = job["job_id"].as_str().and_then(|s| Uuid::parse_str(s).ok()) else {
        return;
    };
    let started = std::time::Instant::now();
    match execute_inner(state, &job, id).await {
        Ok(observation) if job["diagnostic_only"] != true => {
            state.monitoring.record_observation(&observation)
        }
        Ok(_) => {}
        Err(error) if !state.cancel.is_cancelled() => {
            if job["diagnostic_only"] != true {
                state
                    .monitoring
                    .record_observation_failure("execute", error.code);
            }
            tracing::warn!(event = "monitoring_execution_error", job_id = %id,
                request_id = job["submission_request_id"].as_str(), code = error.code, "Monitoring check failed");
            finish(&state.pool, &job, id, error.code).await;
        }
        Err(_) => {}
    }
    state.monitoring.logical_duration.record(started.elapsed());
}
async fn execute_inner(state: &AppState, job: &Value, id: Uuid) -> Result<Value, ApiError> {
    let host = job["domain"].as_str().ok_or_else(ApiError::storage)?;
    let domain_id = job["domain_id"]
        .as_str()
        .and_then(|s| Uuid::parse_str(s).ok())
        .ok_or_else(ApiError::storage)?;
    let generation = job["generation"].as_i64().ok_or_else(ApiError::storage)?;
    let lease_owner = job["_lease_owner"]
        .as_str()
        .and_then(|s| Uuid::parse_str(s).ok())
        .ok_or_else(ApiError::storage)?;
    let lease_token = job["_lease_token"].as_i64().ok_or_else(ApiError::storage)?;
    let snapshot = state.configuration.snapshot().await;
    let revision = snapshot.revision;
    let current=sqlx::query("SELECT generation,is_active,in_use,allow_http_fallback,health_policy,accepted_http_status_codes,required_http_keyword,forbidden_http_keyword,expected_http_title,http_title_tracking,stable_html_selectors,expected_http_final_url,monitoring_endpoints,min_response_size_bytes,max_response_size_bytes,p.ssl_warn_days_override,p.ssl_critical_days_override,retired_at IS NOT NULL AS retired FROM monitored_domains JOIN monitor_domain_profile_settings p USING(domain_id) WHERE domain_id=$1").bind(domain_id).fetch_one(&state.pool).await.map_err(|_|ApiError::storage())?;
    if current.get::<i64, _>("generation") != generation
        || !current.get::<bool, _>("is_active")
        || current.get::<bool, _>("retired")
        || (!current.get::<bool, _>("in_use") && !job["override_pause"].as_bool().unwrap_or(false))
    {
        return Err(ApiError::conflict(
            "DOMAIN_NOT_ELIGIBLE",
            "Domain changed after admission",
        ));
    }
    let revision_write=sqlx::query("UPDATE jobs SET config_revision=$2 WHERE job_id=$1 AND status='running' AND lease_owner=$3 AND lease_token=$4 AND lease_until>clock_timestamp()")
        .bind(id).bind(revision).bind(lease_owner).bind(lease_token).execute(&state.pool).await.map_err(|_|ApiError::storage())?;
    if revision_write.rows_affected() != 1 {
        return Err(ApiError::conflict(
            "STALE_JOB",
            "Job ownership changed before execution",
        ));
    }
    let mut policy = snapshot
        .settings
        .get("network_policy")
        .cloned()
        .unwrap_or_else(|| json!({"private_target_allowlist":[]}));
    policy["allow_http_fallback"] = json!(current.get::<bool, _>("allow_http_fallback"));
    policy["health_policy"] = json!(current.get::<String, _>("health_policy"));
    policy["accepted_http_status_codes"] =
        json!(current.get::<Option<Vec<i16>>, _>("accepted_http_status_codes"));
    policy["required_http_keyword"] =
        json!(current.get::<Option<String>, _>("required_http_keyword"));
    policy["forbidden_http_keyword"] =
        json!(current.get::<Option<String>, _>("forbidden_http_keyword"));
    policy["expected_http_title"] = json!(current.get::<Option<String>, _>("expected_http_title"));
    policy["http_title_tracking"] = json!(current.get::<Option<Value>, _>("http_title_tracking"));
    policy["stable_html_selectors"] = current.get::<Value, _>("stable_html_selectors");
    policy["expected_http_final_url"] =
        json!(current.get::<Option<String>, _>("expected_http_final_url"));
    policy["monitoring_endpoints"] = current.get::<Value, _>("monitoring_endpoints");
    for key in ["min_response_size_bytes", "max_response_size_bytes"] {
        policy[key] = json!(current.get::<Option<i32>, _>(key));
    }
    policy["settings"] = json!(snapshot.settings);
    let remaining:f64=sqlx::query_scalar("SELECT GREATEST(0,EXTRACT(EPOCH FROM network_not_after-clock_timestamp()))::float8 FROM jobs WHERE job_id=$1 AND status='running'").bind(id).fetch_one(&state.pool).await.map_err(|_|ApiError::storage())?;
    if remaining <= 0.0 {
        return Err(ApiError::conflict(
            "NETWORK_DEADLINE_EXPIRED",
            "The network deadline expired before execution",
        ));
    }
    let cancel = state.cancel.child_token();
    let watchdog_cancel = cancel.clone();
    let cancellation_cause = Arc::new(std::sync::atomic::AtomicU8::new(0));
    let watchdog_cause = cancellation_cause.clone();
    let watch_state = state.clone();
    let watchdog = tokio::spawn(async move {
        let mut heartbeat = tokio::time::interval(Duration::from_secs(10));
        heartbeat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tokio::select! {_=watchdog_cancel.cancelled()=>break,_=tokio::time::sleep(Duration::from_secs(1))=>{},_=heartbeat.tick()=>{
                let renewed=renew_lease(&watch_state.pool,id,domain_id,generation,lease_owner,lease_token).await;
                if let Some(cause)=watchdog_cancellation_cause(true,renewed.map_err(|_|())){watchdog_cause.store(cause,std::sync::atomic::Ordering::Release);watchdog_cancel.cancel();break;}
            }}
            let valid=sqlx::query_scalar::<_,bool>("SELECT EXISTS(SELECT 1 FROM monitored_domains d CROSS JOIN config_state c JOIN jobs j ON j.domain_id=d.domain_id JOIN monitor_domain_state s ON s.domain_id=d.domain_id WHERE d.domain_id=$1 AND d.generation=$2 AND d.is_active AND d.retired_at IS NULL AND c.revision=$3 AND j.job_id=$4 AND j.status='running' AND j.lease_owner=$5 AND j.lease_token=$6 AND s.active_job_id=$4 AND s.active_lease_owner=$5 AND s.active_lease_token=$6 AND j.lease_until>clock_timestamp())").bind(domain_id).bind(generation).bind(revision).bind(id).bind(lease_owner).bind(lease_token).fetch_one(&watch_state.pool).await;
            if let Some(cause) = watchdog_cancellation_cause(false, valid.map_err(|_| ())) {
                watchdog_cause.store(cause, std::sync::atomic::Ordering::Release);
                watchdog_cancel.cancel();
                break;
            }
        }
    });
    let mut network = state
        .monitoring
        .checker
        .check_priority(
            host,
            &policy,
            Duration::from_secs_f64(remaining),
            job["tls_port"].as_u64().unwrap_or(443) as u16,
            cancel.clone(),
            job["source_kind"] == "manual",
        )
        .await;
    let cancelled = cancel.is_cancelled();
    cancel.cancel();
    let _ = watchdog.await;
    if cancelled {
        tracing::warn!(job_id = %id, cancellation_cause = cancellation_cause_name(cancellation_cause.load(std::sync::atomic::Ordering::Acquire)), "Monitoring check cancelled");
        return Err(ApiError::conflict(
            "CHECK_CANCELLED",
            "Check cancelled after lifecycle or policy change",
        ));
    }
    if network["evidence"]["failure_stage"] == "policy" {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "TARGET_NOT_ALLOWED",
            "Target policy rejected the accepted check",
        ));
    }
    let ssl_warn: Option<i32> = current.get("ssl_warn_days_override");
    let ssl_critical: Option<i32> = current.get("ssl_critical_days_override");
    if (ssl_warn.is_some() || ssl_critical.is_some())
        && network["ssl"]["days_remaining"].is_number()
    {
        let (warn, critical) =
            crate::alerts::ssl_expiry_thresholds(&policy["settings"], ssl_warn, ssl_critical);
        network["ssl"]["warn_days"] = json!(warn);
        network["ssl"]["critical_days"] = json!(critical);
    }
    network["evidence"]["timeout_seconds"] = job["timeout_seconds"].clone();
    network["evidence"]["policy_revision"] = json!(revision);
    let commit_started = std::time::Instant::now();
    let committed = crate::history::commit_job(
        &state.pool,
        host,
        domain_id,
        generation,
        revision,
        network,
        crate::history::JobFence {
            job_id: id,
            owner: lease_owner,
            token: lease_token,
        },
    )
    .await;
    if committed.is_ok() {
        state
            .monitoring
            .commit_success
            .record(commit_started.elapsed());
    } else {
        state
            .monitoring
            .commit_failure
            .record(commit_started.elapsed());
    }
    committed
}
#[cfg(test)]
mod tests {
    #[test]
    fn manual_concurrency_leaves_a_scheduled_slot_except_in_serial_mode() {
        for (total, manual, expected_manual) in
            [(1, 2, 1), (2, 2, 1), (4, 2, 2), (6, 1, 1), (8, 2, 2)]
        {
            let limits = super::ProbeLimits::from_config(total, manual);
            assert_eq!((limits.total, limits.manual), (total, expected_manual));
        }
        let bounded = super::ProbeLimits::from_config(20, 4);
        assert_eq!((bounded.total, bounded.manual), (8, 2));
    }

    #[test]
    fn worker_diagnostics_distinguish_startup_success_and_failure() {
        let service = super::MonitoringService::new();
        assert_eq!(service.worker_health()["responsive"], false);
        service.record_worker_cycle(None);
        assert_eq!(service.worker_health()["responsive"], true);
        let last_success = service.worker_health()["last_success_at"].clone();
        service.record_worker_cycle(Some(("enqueue_due", "STORAGE_UNAVAILABLE")));
        let failed = service.worker_health();
        assert_eq!(failed["error_code"], "STORAGE_UNAVAILABLE");
        assert_eq!(failed["failure_stage"], "enqueue_due");
        assert_eq!(failed["last_success_at"], last_success);
        service.record_worker_cycle(None);
        let recovered = service.worker_health();
        assert!(recovered["error_code"].is_null());
        assert_eq!(recovered["failed_cycles_total"], 1);
        assert_eq!(recovered["last_failure"], failed["last_failure"]);
        let mut health = service.worker_health.lock().unwrap();
        health.last_cycle_tick =
            Some(std::time::Instant::now() - std::time::Duration::from_secs(11));
        assert_eq!(
            health.snapshot(std::time::Duration::from_secs(10))["responsive"],
            false
        );
    }

    #[test]
    fn observation_health_distinguishes_offline_results_from_worker_failures() {
        let service = super::MonitoringService::new();
        service.record_observation(&serde_json::json!({
            "checked_at":"2025-01-01T00:01:00Z", "http":{"online":false}
        }));
        service.record_observation(&serde_json::json!({
            "checked_at":"2025-01-01T00:00:00Z", "http":{"online":true}
        }));
        service.record_observation_failure("execute", "STORAGE_UNAVAILABLE");
        let health = service.observation_health();
        assert_eq!(health["committed_total"], 2);
        assert_eq!(health["offline_total"], 1);
        assert_eq!(health["failed_total"], 1);
        assert_eq!(
            health["last_committed_observation_at"],
            "2025-01-01T00:01:00Z"
        );
        assert_eq!(health["last_online_observation_at"], "2025-01-01T00:00:00Z");
        assert_eq!(health["last_failure"]["code"], "STORAGE_UNAVAILABLE");
    }

    #[test]
    fn watchdog_diagnostics_distinguish_storage_from_lifecycle_without_changing_cancellation() {
        use super::{cancellation_cause_name, watchdog_cancellation_cause};
        for renewal in [true, false] {
            assert_eq!(watchdog_cancellation_cause(renewal, Ok(true)), None);
            assert!(watchdog_cancellation_cause(renewal, Ok(false)).is_some());
            assert!(watchdog_cancellation_cause(renewal, Err(())).is_some());
        }
        assert_eq!(
            cancellation_cause_name(watchdog_cancellation_cause(true, Err(())).unwrap()),
            "LEASE_RENEW_STORAGE"
        );
        assert_eq!(
            cancellation_cause_name(watchdog_cancellation_cause(false, Err(())).unwrap()),
            "VALIDITY_STORAGE"
        );
        assert_eq!(
            cancellation_cause_name(watchdog_cancellation_cause(true, Ok(false)).unwrap()),
            "LEASE_LOST"
        );
        assert_eq!(
            cancellation_cause_name(watchdog_cancellation_cause(false, Ok(false)).unwrap()),
            "CONFIG_OR_LIFECYCLE_CHANGED"
        );
    }

    use super::*;
    #[test]
    fn dns_failure_is_an_observation_while_policy_denial_rejects_admission() {
        assert!(admission_result(Err("DNS_FAILED")).is_ok());
        assert!(admission_result(Err("DNS_TIMEOUT")).is_ok());
        assert_eq!(
            admission_result(Err("TARGET_NOT_ALLOWED"))
                .unwrap_err()
                .status,
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            admission_result(Err("INVALID_TARGET")).unwrap_err().status,
            StatusCode::FORBIDDEN
        );
    }
    #[test]
    fn normalization_hash_and_tree() {
        assert_eq!(legacy_timeout(10.0).unwrap(), 10);
        assert_eq!(legacy_timeout(1.9).unwrap(), 1);
        assert!(legacy_timeout(f64::NAN).is_err());
        assert!(legacy_timeout(20.1).is_err());
        let a = normalize(Submit {
            domains: vec![
                "EXAMPLE.com".into(),
                "example.org".into(),
                "example.com".into(),
            ],
            timeout_seconds: 20,
            tls_port: 443,
            override_pause: false,
        })
        .unwrap();
        let mut b = a.clone();
        b.domains.reverse();
        let b = normalize(b).unwrap();
        assert_eq!(payload_hash(&a), payload_hash(&b));
        let id = Uuid::new_v4();
        assert_eq!(child_id(id, "example.com"), child_id(id, "example.com"));
        assert_ne!(child_id(id, "example.com"), child_id(id, "example.org"));
        assert_eq!(aggregate(&["completed", "failed"]), "failed");
        assert_eq!(aggregate(&["pending", "completed"]), "running");
        assert_eq!(aggregate(&["cancelled", "cancelled"]), "cancelled");
        assert_eq!(aggregate(&["completed", "completed"]), "completed");
    }
}

#[cfg(test)]
mod pipeline {
    use super::*;
    use crate::{
        auth::{self, AuthOptions, AuthService},
        configuration::ConfigurationService,
        database,
    };
    use axum::{
        body::{Body, to_bytes},
        http::Request,
    };
    use sqlx::postgres::PgPoolOptions;
    use std::collections::BTreeMap;
    use tower::ServiceExt;
    async fn call(
        router: &Router,
        method: &str,
        path: &str,
        token: Option<&str>,
        body: Value,
    ) -> (StatusCode, Value) {
        let mut builder = Request::builder().method(method).uri(path);
        if let Some(token) = token {
            builder = builder.header("authorization", format!("Bearer {token}"));
        }
        if path.starts_with("/monitor/diagnostics/") {
            builder = builder.header("Idempotency-Key", Uuid::new_v4().to_string());
        }
        let mut request = builder
            .header("content-type", "application/json")
            .body(if !body.is_null() {
                Body::from(body.to_string())
            } else {
                Body::empty()
            })
            .unwrap();
        request.extensions_mut().insert(axum::extract::ConnectInfo(
            "127.0.0.1:12345".parse::<std::net::SocketAddr>().unwrap(),
        ));
        let response = router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 1048576).await.unwrap();
        (status, serde_json::from_slice(&bytes).unwrap())
    }
    #[tokio::test]
    #[ignore = "requires isolated phase3_ PostgreSQL database"]
    async fn login_add_check_history_and_reload_use_real_tls_transport() {
        run_pipeline(false, false).await;
    }
    #[tokio::test]
    #[ignore = "requires isolated phase3_ PostgreSQL database"]
    async fn unresolved_dns_is_committed_as_down_without_any_dial() {
        run_pipeline(true, false).await;
    }
    #[tokio::test]
    #[ignore = "requires isolated phase3_ PostgreSQL database"]
    async fn digest_failure_does_not_block_scheduled_or_manual_probes() {
        run_pipeline(false, true).await;
    }
    async fn run_pipeline(dns_failed: bool, digest_failed: bool) {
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
        let schema = format!("pipeline_{}", Uuid::new_v4().simple());
        sqlx::query(&format!("CREATE SCHEMA {schema}"))
            .execute(&admin)
            .await
            .unwrap();
        let search = schema.clone();
        let pool = PgPoolOptions::new()
            .max_connections(10)
            .after_connect(move |connection, _| {
                let search = search.clone();
                Box::pin(async move {
                    sqlx::query("SELECT set_config('search_path',$1,false)")
                        .bind(format!("{search},public"))
                        .execute(connection)
                        .await?;
                    Ok(())
                })
            })
            .connect(&url)
            .await
            .unwrap();
        database::MIGRATOR.run(&pool).await.unwrap();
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
        auth::bootstrap(&pool, &auth, "owner", "fixture-password-admin".into())
            .await
            .unwrap();
        let configuration = Arc::new(ConfigurationService::new([23; 32], "test".into()).unwrap());
        configuration.initialize(&pool).await.unwrap();
        let worker_search = format!("{schema},public");
        let worker_pool = PgPoolOptions::new()
            .max_connections(4)
            .acquire_timeout(Duration::from_millis(800))
            .after_connect(move |connection, _| {
                let worker_search = worker_search.clone();
                Box::pin(async move {
                    sqlx::query("SELECT set_config('search_path',$1,false)")
                        .bind(worker_search)
                        .execute(connection)
                        .await?;
                    Ok(())
                })
            })
            .connect(&url)
            .await
            .unwrap();
        let mut state = AppState::new(pool.clone(), auth.clone(), configuration.clone())
            .with_worker_pool(worker_pool.clone());
        let (checker, requests, fixture) = if dns_failed {
            crate::network::NetworkChecker::test_dns_failure_fixture().await
        } else {
            crate::network::NetworkChecker::test_fixture().await
        };
        state.monitoring = Arc::new(MonitoringService {
            wake: Notify::new(),
            schedule_changed: Notify::new(),
            worker_health: Default::default(),
            ssl_digest_health: Default::default(),
            observation_health: Default::default(),
            commit_success: Default::default(),
            commit_failure: Default::default(),
            logical_duration: Default::default(),
            schedule_lag: Default::default(),
            slots: Arc::new(Semaphore::new(MAX_MONITORING_SLOTS as usize)),
            manual_slots: Arc::new(Semaphore::new(MAX_MANUAL_SLOTS as usize)),
            checker,
        });
        let router = crate::app::router(state.clone());
        let setup = crate::admin_mfa::provision(&pool, &configuration, "owner", false)
            .await
            .unwrap();
        let code = crate::admin_mfa::fixture_code(setup["setup_key"].as_str().unwrap());
        let (status, login) = call(
            &router,
            "POST",
            "/auth/login",
            None,
            json!({"username":"owner","password":"fixture-password-admin","mfa_code":code}),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{login}");
        let token = login["access_token"].as_str().unwrap();
        let (status, added) = call(
            &router,
            "POST",
            "/monitor/domains",
            Some(token),
            json!({"domains":["fixture.example"]}),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{added}");
        let with_overrides = !dns_failed && !digest_failed;
        if with_overrides {
            let (status, updated) = call(
                &router,
                "PUT",
                "/monitor/domains/fixture.example",
                Some(token),
                json!({"monitoring_profile":"api","scan_interval_override":120,"check_timeout_override":7,"accepted_http_status_codes":[200],
                       "ssl_warn_days_override":45,"ssl_critical_days_override":10,"min_response_size_bytes":2,"max_response_size_bytes":2,"stable_html_selectors":["#notice"],
                       "monitoring_endpoints":[{"path":"/api/health","required":true},{"path":"/login","required":false,"json_validation":{"pointer":"/status","expected":"ok"}}]}),
            )
            .await;
            assert_eq!(status, StatusCode::OK, "{updated}");
        }
        if digest_failed {
            sqlx::raw_sql(
                "CREATE SEQUENCE fixture_digest_attempts;
                 CREATE FUNCTION pg_advisory_xact_lock(integer) RETURNS void LANGUAGE plpgsql AS $$
                 BEGIN
                     IF $1 = 746521905 THEN
                         PERFORM nextval('fixture_digest_attempts');
                         RAISE EXCEPTION 'fixture SSL digest failure';
                     END IF;
                     PERFORM pg_catalog.pg_advisory_xact_lock($1::bigint);
                 END;
                 $$;",
            )
            .execute(&pool)
            .await
            .unwrap();
        }
        reconcile_schedules(&state).await.unwrap();
        sqlx::query("UPDATE monitor_schedules SET anchor_at=clock_timestamp()-interval '1 second',next_due_at=clock_timestamp()-interval '1 second'")
            .execute(&pool)
            .await
            .unwrap();
        if with_overrides {
            let interval: i32 =
                sqlx::query_scalar("SELECT interval_seconds FROM monitor_schedules")
                    .fetch_one(&pool)
                    .await
                    .unwrap();
            assert_eq!(interval, 120);
        }
        // This fixture checks scheduled and manual results in that order.
        enqueue_due(&state).await.unwrap();
        let held = worker_pool.acquire().await.unwrap();
        let (status, before) =
            call(&router, "GET", "/monitor/status", Some(token), Value::Null).await;
        assert_eq!(status, StatusCode::OK, "{before}");
        assert_eq!(
            before["worker"],
            before["engine"]["workers"]["probe_scheduler"]
        );
        assert_eq!(before["worker"]["responsive"], false);
        assert!(before["engine"]["observations"]["last_committed_observation_at"].is_null());
        let pools = &before["engine"]["pools"];
        assert_eq!(pools["api"]["limit"], 10);
        assert_eq!(pools["worker"]["in_use"], 1);
        assert_eq!(pools["worker"]["limit"], 4);
        assert_eq!(pools["worker"]["acquire_timeout_ms"], 800);
        drop(held);
        let worker = tokio::spawn(run(state.for_background()));
        if digest_failed {
            tokio::time::timeout(Duration::from_secs(15), async {
                loop {
                    let attempted = sqlx::query_scalar::<_, bool>(
                        "SELECT is_called FROM fixture_digest_attempts",
                    )
                    .fetch_one(&pool)
                    .await
                    .unwrap();
                    if attempted {
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            })
            .await
            .expect("SSL digest must encounter the injected failure");
        }
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let initial: bool = sqlx::query_scalar(
                    "SELECT EXISTS(SELECT 1 FROM check_history WHERE domain='fixture.example')",
                )
                .fetch_one(&pool)
                .await
                .unwrap();
                if initial {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("scheduled fixture must finish before the manual request");
        let (status, result) = call(
            &router,
            "GET",
            if with_overrides {
                "/check/fixture.example?timeout=2"
            } else {
                "/check/fixture.example"
            },
            Some(token),
            Value::Null,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{result}");
        assert_eq!(result["http"]["online"], !dns_failed);
        assert_eq!(result["ssl"]["verified"], !dns_failed);
        if !dns_failed {
            assert_eq!(
                result["ssl"]["fingerprint_sha256"].as_str().unwrap().len(),
                64
            );
            assert!(result["ssl"]["not_before"].is_string());
            assert!(result.get("ssl_certificate_change").is_none());
        }
        if dns_failed {
            assert!(result.get("dns_comparison").is_none());
        } else {
            assert_eq!(
                result["dns_comparison"]["a"],
                json!({"status":"unchanged","count":1})
            );
        }
        assert!(result.get("_dns_addresses").is_none());
        assert!(result.get("_redirect_destination").is_none());
        if with_overrides {
            assert_eq!(result["endpoints"][0]["path"], "/api/health");
            assert_eq!(result["endpoints"][0]["status"], "passed");
            assert_eq!(result["endpoints"][1]["path"], "/login");
            assert_eq!(result["endpoints"][1]["error"], "JSON_CONTENT_TYPE");
            assert_eq!(result["http"]["required_endpoint_failed"], false);
            assert_eq!(result["http"]["response_size_actual_bytes"], 2);
            assert_eq!(result["http"]["response_size_validation"], "matched");
            assert_eq!(result["http"]["content_elements"][0]["status"], "missing");
            assert!(result.get("_html_element_fingerprints").is_none());
            assert_eq!(
                result["http"]["response_size_comparison"],
                json!({"status":"warming_up","sample_count":2})
            );
            assert_eq!(result["evidence"]["timeout_seconds"], 2);
            assert_eq!(result["http"]["latency_threshold_ms"], 800);
            assert_eq!(result["ssl"]["warn_days"], 45);
            assert_eq!(result["ssl"]["critical_days"], 10);
            let (budget, deadline): (i32, f64) = sqlx::query_as(
                "SELECT timeout_seconds, EXTRACT(EPOCH FROM (network_not_after-started_at))::float8
                 FROM jobs WHERE source_kind='scheduled' AND status='completed'",
            )
            .fetch_one(&pool)
            .await
            .unwrap();
            assert_eq!(budget, 7);
            assert!((deadline - 7.0).abs() < 0.1, "{deadline}");
        }
        let (alert_status, alert_states) = call(
            &router,
            "GET",
            "/alerts/state?domain=fixture.example",
            Some(token),
            Value::Null,
        )
        .await;
        assert_eq!(alert_status, StatusCode::OK, "{alert_states}");
        assert_eq!(alert_states["states"].as_array().unwrap().len(), 1);
        let (outbox_status, outbox_view) =
            call(&router, "GET", "/alerts/outbox", Some(token), Value::Null).await;
        assert_eq!(outbox_status, StatusCode::OK, "{outbox_view}");
        assert_eq!(outbox_view["delivery_enabled"], false);
        assert_eq!(
            result["http"]["status_code"],
            if dns_failed { Value::Null } else { json!(200) }
        );
        if dns_failed {
            assert_eq!(result["evidence"]["failure_stage"], "dns");
            assert_eq!(result["http"]["error"], "DNS_FAILED");
        }
        let (status, history) = call(
            &router,
            "GET",
            "/history?domain=fixture.example&with_total=true",
            Some(token),
            Value::Null,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{history}");
        assert_eq!(
            history["total"], 2,
            "initial scheduled check and manual check are both durable"
        );
        assert_eq!(
            history["results"][0]["evidence"]["timings_ms"],
            result["evidence"]["timings_ms"],
        );
        assert!(history["results"][0]["evidence"]["timings_ms"]["total_ms"].is_number());
        if dns_failed {
            assert!(history["results"][0]["evidence"]["timings_ms"]["tcp_ms"].is_null());
        }
        assert_eq!(
            history["results"][0]["http"]["status_code"],
            if dns_failed { Value::Null } else { json!(200) }
        );
        tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                if state.monitoring.observation_health()["committed_total"] == 2
                    && state.monitoring.ssl_digest_health()["responsive"] == true
                {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("worker health must reflect both committed results and the digest cycle");
        let (status, health) =
            call(&router, "GET", "/monitor/status", Some(token), Value::Null).await;
        assert_eq!(status, StatusCode::OK, "{health}");
        let engine = &health["engine"];
        assert_eq!(engine["workers"]["probe_scheduler"]["responsive"], true);
        assert!(engine["workers"]["probe_scheduler"]["last_success_at"].is_string());
        assert_eq!(
            engine["workers"]["ssl_digest"]["last_failure"].is_object(),
            digest_failed
        );
        assert_eq!(engine["observations"]["committed_total"], 2);
        assert_eq!(engine["observations"]["failed_total"], 0);
        assert_eq!(
            engine["observations"]["offline_total"],
            if dns_failed { 2 } else { 0 }
        );
        assert_eq!(
            engine["observations"]["last_committed_observation_at"],
            result["checked_at"]
        );
        assert_eq!(
            engine["observations"]["last_online_observation_at"].is_null(),
            dns_failed
        );
        if with_overrides {
            let (status, _) = call(
                &router,
                "POST",
                "/monitor/diagnostics/unregistered.example",
                Some(token),
                Value::Null,
            )
            .await;
            assert_eq!(status, StatusCode::NOT_FOUND);
            let read_routine_state = || {
                sqlx::query_scalar::<_, Value>(
                    "SELECT jsonb_build_array(
                    (SELECT count(*) FROM check_history),
                    (SELECT to_jsonb(l) FROM monitor_latest_results l),
                    (SELECT to_jsonb(s) FROM monitor_schedules s),
                    (SELECT to_jsonb(a) FROM alert_state a),
                    (SELECT count(*) FROM alert_outbox),
                    (SELECT count(*) FROM monitor_incidents),
                    (SELECT count(*) FROM check_commit_ledger),
                    (SELECT count(*) FROM monitor_dns_history),
                    (SELECT ssl_certificate_state FROM monitor_domain_state),
                    (SELECT redirect_destination_state FROM monitor_domain_state),
                    (SELECT response_size_baseline FROM monitor_domain_state),
                    (SELECT html_element_state FROM monitor_domain_state),
                    (SELECT http_header_state FROM monitor_domain_state)
                )",
                )
                .fetch_one(&pool)
            };
            let before = read_routine_state().await.unwrap();
            let (status, accepted) = call(
                &router,
                "POST",
                "/monitor/diagnostics/fixture.example",
                Some(token),
                Value::Null,
            )
            .await;
            assert_eq!(status, StatusCode::ACCEPTED, "{accepted}");
            assert_eq!(accepted["kind"], "diagnostics");
            let path = format!("/jobs/{}", accepted["job_id"].as_str().unwrap());
            let view = tokio::time::timeout(Duration::from_secs(5), async {
                loop {
                    let (status, job) = call(&router, "GET", &path, Some(token), Value::Null).await;
                    assert_eq!(status, StatusCode::OK, "{job}");
                    if job["status"] == "completed" {
                        break job;
                    }
                    assert!(
                        matches!(job["status"].as_str(), Some("pending" | "running")),
                        "{job}"
                    );
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            })
            .await
            .unwrap();
            assert_eq!(view["kind"], "diagnostics");
            assert_eq!(
                view["result"]["http"]["accepted_status_codes"],
                json!([200])
            );
            assert_eq!(view["result"]["http"]["latency_threshold_ms"], 800);
            assert_eq!(view["result"]["evidence"]["timeout_seconds"], 7);
            assert!(view["result"]["evidence"]["timings_ms"]["total_ms"].is_number());
            assert!(view["results"][0]["result_url"].is_null());
            assert!(view["result"].get("_dns_addresses").is_none());
            assert!(view["result"].get("dns_comparison").is_none());
            assert!(view["result"].get("_redirect_destination").is_none());
            assert!(view["result"].get("redirect_change").is_none());
            assert_eq!(view["result"]["endpoints"][0]["status"], "passed");
            assert_eq!(view["result"]["http"]["response_size_read_bytes"], 2);
            assert_eq!(view["result"]["http"]["response_size_actual_bytes"], 2);
            assert_eq!(
                view["result"]["http"]["content_elements"][0]["status"],
                "missing"
            );
            assert!(view["result"].get("_html_element_fingerprints").is_none());
            assert!(view["result"].get("_http_headers").is_none());
            assert!(view["result"].get("http_header_change").is_none());
            assert!(
                view["result"]["http"]
                    .get("response_size_comparison")
                    .is_none()
            );
            assert_eq!(view["result"]["endpoints"][1]["error"], "JSON_CONTENT_TYPE");
            assert_eq!(read_routine_state().await.unwrap(), before);
            assert_eq!(state.monitoring.observation_health()["committed_total"], 2);
        }
        state.cancel.cancel();
        worker.await.unwrap();
        worker_pool.close().await;
        let reloaded = crate::app::router(AppState::new(pool.clone(), auth, configuration));
        let (status, latest) = call(
            &reloaded,
            "GET",
            "/monitor/results/fixture.example",
            Some(token),
            Value::Null,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{latest}");
        assert_eq!(latest["checked_at"], result["checked_at"]);
        assert_eq!(latest["ssl"]["verified"], !dns_failed);
        if with_overrides {
            // Keep the failing endpoint traceable across history and application reload.
            let endpoint = &result["endpoints"][1];
            assert_eq!(endpoint["status"], "failed");
            assert_eq!(endpoint["status_code"], 200);
            assert!(endpoint["duration_ms"].is_number());
            assert_eq!(history["results"][0]["endpoints"][1], *endpoint);
            assert_eq!(latest["endpoints"][1], *endpoint);

            // The remaining scheduler regression cases use the default one-minute cadence.
            let (status, reset) = call(
                &reloaded,
                "PUT",
                "/monitor/domains/fixture.example",
                Some(token),
                json!({"scan_interval_override":null}),
            )
            .await;
            assert_eq!(status, StatusCode::OK, "{reset}");
            reconcile_schedules(&state).await.unwrap();
        }
        let applied:i64=sqlx::query_scalar("SELECT last_applied_seq FROM monitor_domain_state s JOIN monitored_domains d USING(domain_id) WHERE d.domain='fixture.example'").fetch_one(&pool).await.unwrap();
        assert_eq!(applied, 2);
        let ledger:i64=sqlx::query_scalar("SELECT count(*) FROM check_commit_ledger l JOIN check_history h ON h.id=l.history_id AND h.checked_at=l.checked_at WHERE h.domain='fixture.example'").fetch_one(&pool).await.unwrap();
        assert_eq!(ledger, 2);
        if dns_failed {
            let incidents:i64=sqlx::query_scalar("SELECT count(*) FROM monitor_incidents WHERE domain='fixture.example' AND NOT resolved").fetch_one(&pool).await.unwrap();
            let outbox:i64=sqlx::query_scalar("SELECT count(*) FROM alert_outbox WHERE domain='fixture.example' AND event_id IS NOT NULL").fetch_one(&pool).await.unwrap();
            assert_eq!((incidents, outbox), (1, 1));
        }
        if dns_failed {
            assert_eq!(requests.load(std::sync::atomic::Ordering::Relaxed), 0);
        } else {
            assert!(requests.load(std::sync::atomic::Ordering::Relaxed) >= 1);
        }
        let domain_id: Uuid = sqlx::query_scalar(
            "SELECT domain_id FROM monitored_domains WHERE domain='fixture.example'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        let generation: i64 =
            sqlx::query_scalar("SELECT generation FROM monitored_domains WHERE domain_id=$1")
                .bind(domain_id)
                .fetch_one(&pool)
                .await
                .unwrap();
        let owner_id: Uuid = sqlx::query_scalar("SELECT user_id FROM users WHERE username='owner'")
            .fetch_one(&pool)
            .await
            .unwrap();
        let foreign_job = Uuid::new_v4();
        sqlx::query("INSERT INTO jobs(job_id,job_role,job_type,source_kind,owner_id,owner_name,payload_hash,domain,domain_id,generation,timeout_seconds,tls_port,status) VALUES($1,'standalone','security','manual',$2,'owner','foreign-worker-fixture','fixture.example',$3,$4,20,443,'pending')").bind(foreign_job).bind(owner_id).bind(domain_id).bind(generation).execute(&pool).await.unwrap();
        assert!(
            claim(&state).await.unwrap().is_none(),
            "Monitoring must not claim a security job"
        );
        let foreign_status: String = sqlx::query_scalar("SELECT status FROM jobs WHERE job_id=$1")
            .bind(foreign_job)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(foreign_status, "pending");
        sqlx::query("DELETE FROM jobs WHERE job_id=$1")
            .bind(foreign_job)
            .execute(&pool)
            .await
            .unwrap();
        let stale_job = Uuid::new_v4();
        sqlx::query("INSERT INTO jobs(job_id,job_role,job_type,source_kind,owner_id,owner_name,payload_hash,domain,domain_id,generation,timeout_seconds,tls_port,status) VALUES($1,'standalone','monitoring','manual',$2,'owner','fence-fixture','fixture.example',$3,$4,20,443,'pending')").bind(stale_job).bind(owner_id).bind(domain_id).bind(generation).execute(&pool).await.unwrap();
        let first = claim(&state).await.unwrap().unwrap();
        if with_overrides {
            assert_eq!(first["timeout_seconds"], 7);
        }
        let old_owner = Uuid::parse_str(first["_lease_owner"].as_str().unwrap()).unwrap();
        let old_token = first["_lease_token"].as_i64().unwrap();
        sqlx::query("UPDATE jobs SET lease_until=clock_timestamp()-interval '1 second',network_not_after=clock_timestamp()-interval '6 seconds' WHERE job_id=$1").bind(stale_job).execute(&pool).await.unwrap();
        reclaim_expired(&state).await.unwrap();
        let replacement = claim(&state).await.unwrap().unwrap();
        assert_eq!(replacement["job_id"], json!(stale_job));
        let new_token = replacement["_lease_token"].as_i64().unwrap();
        assert!(new_token > old_token);
        let revision: i64 = sqlx::query_scalar("SELECT revision FROM config_state WHERE singleton")
            .fetch_one(&pool)
            .await
            .unwrap();
        let stale=crate::history::commit_job(&pool,"fixture.example",domain_id,generation,revision,json!({"checked_at":chrono::Utc::now().to_rfc3339(),"http":{"online":true},"ssl":{},"evidence":{}}),crate::history::JobFence{job_id:stale_job,owner:old_owner,token:old_token}).await.unwrap_err();
        assert_eq!(stale.code, "STALE_JOB");
        let stale_rows: i64 =
            sqlx::query_scalar("SELECT count(*) FROM check_history WHERE domain='fixture.example'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(stale_rows, 2);
        finish(&pool, &replacement, stale_job, "FIXTURE_FINISHED").await;
        // Separate worker service instances must share database limits and FIFO fairness.
        for n in 0..12 {
            let did = Uuid::new_v4();
            let domain = format!("capacity{n}.example");
            sqlx::query(
                "INSERT INTO monitored_domains(domain,domain_id,managed,added_at) VALUES($1,$2,false,clock_timestamp())",
            )
            .bind(&domain)
            .bind(did)
            .execute(&pool)
            .await
            .unwrap();
            sqlx::query("INSERT INTO monitor_domain_state(domain_id,generation) VALUES($1,1)")
                .bind(did)
                .execute(&pool)
                .await
                .unwrap();
            sqlx::query("INSERT INTO jobs(job_id,job_role,job_type,source_kind,owner_id,owner_name,payload_hash,domain,domain_id,generation,schedule_revision,timeout_seconds,tls_port,status,submitted_at) VALUES($1,'standalone','monitoring',$2,$3,'owner','capacity',$4,$5,1,1,20,443,'pending',clock_timestamp()+make_interval(secs=>$6))").bind(Uuid::new_v4()).bind(if n<3 {"manual"}else{"scheduled"}).bind(owner_id).bind(domain).bind(did).bind(n).execute(&pool).await.unwrap();
        }
        let another = AppState::new(
            pool.clone(),
            state.auth.clone(),
            state.configuration.clone(),
        );
        for _ in 0..6 {
            let (a, b) = tokio::join!(claim(&state), claim(&another));
            a.unwrap();
            b.unwrap();
        }
        let active=sqlx::query("SELECT count(*) AS total,count(*) FILTER(WHERE source_kind='manual') AS manual FROM jobs WHERE status='running' AND job_type='monitoring'").fetch_one(&pool).await.unwrap();
        assert_eq!(
            (
                active.get::<i64, _>("total"),
                active.get::<i64, _>("manual")
            ),
            (8, 2)
        );
        assert!(claim(&another).await.unwrap().is_none());
        sqlx::query("UPDATE jobs SET status='failed',finished_at=clock_timestamp() WHERE status IN ('pending','running')").execute(&pool).await.unwrap();
        sqlx::query("UPDATE monitor_domain_state SET active_job_id=NULL,active_lease_owner=NULL,active_lease_token=NULL,active_lease_until=NULL").execute(&pool).await.unwrap();
        // Scheduled outstanding jobs consume global capacity without consuming manual20.
        sqlx::query("INSERT INTO jobs(job_id,job_role,job_type,source_kind,owner_id,owner_name,payload_hash,domain,domain_id,generation,timeout_seconds,tls_port,status) SELECT gen_random_uuid(),'standalone','monitoring','scheduled',$1,'scheduler','capacity','fixture.example',$2,$3,20,443,'pending' FROM generate_series(1,99)").bind(owner_id).bind(domain_id).bind(generation).execute(&pool).await.unwrap();
        let mut tx = pool.begin().await.unwrap();
        queue_guard(&mut tx).await.unwrap();
        queue_capacity(&mut tx, 1, true).await.unwrap();
        let rejections_before = queue_capacity_rejections();
        assert_eq!(
            queue_capacity(&mut tx, 2, false).await.unwrap_err().code,
            "QUEUE_FULL"
        );
        tx.rollback().await.unwrap();
        let status = crate::monitor_status::snapshot(&state).await.unwrap();
        assert_eq!(status["pending_jobs"], 99);
        assert_eq!(status["queue"]["worker_utilization_ratio"], 0.0);
        assert!(status["queue"]["oldest_pending_seconds"].as_f64().unwrap() >= 0.0);
        assert!(
            status["queue"]["capacity_rejections_total"]
                .as_u64()
                .unwrap()
                > rejections_before
        );
        sqlx::query(
            "UPDATE jobs SET status='failed',finished_at=clock_timestamp() WHERE status='pending'",
        )
        .execute(&pool)
        .await
        .unwrap();
        let mut tx = pool.begin().await.unwrap();
        queue_guard(&mut tx).await.unwrap();
        let parent = Uuid::new_v4();
        sqlx::query("INSERT INTO jobs(job_id,job_role,job_type,source_kind,owner_id,owner_name,payload_hash,timeout_seconds,tls_port) VALUES($1,'parent','monitoring','manual',$2,'owner','manual-backlog-fixture',20,443)")
            .bind(parent).bind(owner_id).execute(&mut *tx).await.unwrap();
        sqlx::query("INSERT INTO jobs(job_id,parent_job_id,job_role,job_type,source_kind,owner_id,owner_name,payload_hash,domain,domain_id,generation,timeout_seconds,tls_port,status) SELECT gen_random_uuid(),$1,'child','monitoring','manual',$2,'owner','manual-backlog-fixture','fixture.example',$3,$4,20,443,'pending' FROM generate_series(1,91)")
            .bind(parent).bind(owner_id).bind(domain_id).bind(generation).execute(&mut *tx).await.unwrap();
        assert_eq!(
            check_queue_capacity(&mut tx, 1, true, true)
                .await
                .unwrap_err()
                .code,
            "QUEUE_FULL"
        );
        let outstanding = sqlx::query(QUEUE_USAGE_SQL)
            .fetch_one(&mut *tx)
            .await
            .unwrap();
        assert_eq!(
            outstanding.get::<i64, _>("total"),
            JOB_QUEUE_CAPACITY - SCHEDULED_QUEUE_RESERVE
        );
        assert_eq!(outstanding.get::<i64, _>("scheduled_probes"), 0);
        tx.rollback().await.unwrap();
        sqlx::query("UPDATE monitor_schedules SET enabled=true,next_due_at=clock_timestamp()-interval '7 minutes',anchor_at=date_trunc('minute',clock_timestamp())-interval '10 minutes' WHERE domain_id=$1").bind(domain_id).execute(&pool).await.unwrap();
        let status = crate::monitor_status::snapshot(&state).await.unwrap();
        assert_eq!(status["schedule"]["due_domains"], 1);
        assert!(status["schedule"]["overdue_slots"].as_i64().unwrap() >= 7);
        enqueue_due(&state).await.unwrap();
        let status = crate::monitor_status::snapshot(&state).await.unwrap();
        assert!(status["schedule"]["coalesced_slots"].as_i64().unwrap() >= 6);
        let slot=sqlx::query("SELECT j.job_id,j.scheduled_for,s.next_due_at,j.scheduled_for>clock_timestamp()-interval '60 seconds' AS latest FROM jobs j JOIN monitor_schedules s USING(domain_id) WHERE j.status='pending' AND j.domain_id=$1").bind(domain_id).fetch_one(&pool).await.unwrap();
        assert!(slot.get::<bool, _>("latest"));
        assert_eq!(
            slot.get::<chrono::DateTime<chrono::Utc>, _>("scheduled_for"),
            slot.get::<chrono::DateTime<chrono::Utc>, _>("next_due_at")
        );
        let obsolete: Uuid = slot.get("job_id");
        sqlx::query(
            "UPDATE jobs SET scheduled_for=scheduled_for-interval '2 minutes' WHERE job_id=$1",
        )
        .bind(obsolete)
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query("UPDATE monitor_schedules SET next_due_at=next_due_at-interval '2 minutes' WHERE domain_id=$1").bind(domain_id).execute(&pool).await.unwrap();
        enqueue_due(&state).await.unwrap();
        assert_eq!(
            sqlx::query_scalar::<_, String>("SELECT error_code FROM jobs WHERE job_id=$1")
                .bind(obsolete)
                .fetch_one(&pool)
                .await
                .unwrap(),
            "COALESCED"
        );
        let pending: i64 =
            sqlx::query_scalar("SELECT count(*) FROM jobs WHERE domain_id=$1 AND status='pending'")
                .bind(domain_id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(pending, 1);
        let expired = claim(&state).await.unwrap().unwrap();
        let expired_id = Uuid::parse_str(expired["job_id"].as_str().unwrap()).unwrap();
        for recovery in 0..2 {
            sqlx::query("UPDATE jobs SET lease_until=clock_timestamp()-interval '1 second',network_not_after=clock_timestamp()-interval '6 seconds' WHERE job_id=$1").bind(expired_id).execute(&pool).await.unwrap();
            reclaim_expired(&state).await.unwrap();
            if recovery == 0 {
                assert_eq!(
                    claim(&another).await.unwrap().unwrap()["job_id"],
                    json!(expired_id)
                );
            }
        }
        let exhausted =
            sqlx::query("SELECT status,error_code,claim_count FROM jobs WHERE job_id=$1")
                .bind(expired_id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(exhausted.get::<String, _>("status"), "failed");
        assert_eq!(exhausted.get::<String, _>("error_code"), "RETRY_EXHAUSTED");
        assert_eq!(exhausted.get::<i32, _>("claim_count"), 2);
        assert!(
            sqlx::query_scalar::<_, bool>(
                "SELECT next_due_at>clock_timestamp() FROM monitor_schedules WHERE domain_id=$1"
            )
            .bind(domain_id)
            .fetch_one(&pool)
            .await
            .unwrap()
        );
        sqlx::query("UPDATE monitor_domain_state SET last_applied_seq=5,last_allocated_seq=5 WHERE domain_id=$1").bind(domain_id).execute(&pool).await.unwrap();
        let race_id = Uuid::new_v4();
        sqlx::query("INSERT INTO jobs(job_id,job_role,job_type,source_kind,owner_id,owner_name,payload_hash,domain,domain_id,generation,timeout_seconds,tls_port,status) VALUES($1,'standalone','monitoring','manual',$2,'owner','lifecycle-race','fixture.example',$3,$4,20,443,'pending')").bind(race_id).bind(owner_id).bind(domain_id).bind(generation).execute(&pool).await.unwrap();
        let racing = claim(&state).await.unwrap().unwrap();
        assert_eq!(racing["job_id"], json!(race_id));
        sqlx::query("UPDATE jobs SET config_revision=$2 WHERE job_id=$1")
            .bind(race_id)
            .bind(revision)
            .execute(&pool)
            .await
            .unwrap();
        let old_fence = crate::history::JobFence {
            job_id: race_id,
            owner: Uuid::parse_str(racing["_lease_owner"].as_str().unwrap()).unwrap(),
            token: racing["_lease_token"].as_i64().unwrap(),
        };
        let counts_before:Value=sqlx::query_scalar("SELECT jsonb_build_array((SELECT count(*) FROM check_history),(SELECT count(*) FROM monitor_incidents),(SELECT count(*) FROM alert_outbox),(SELECT count(*) FROM check_commit_ledger))").fetch_one(&pool).await.unwrap();
        // Hold the lifecycle/config guard until PostgreSQL proves the result writer is waiting.
        let mut lifecycle_tx = pool.begin().await.unwrap();
        queue_guard(&mut lifecycle_tx).await.unwrap();
        let blocker: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
            .fetch_one(&mut *lifecycle_tx)
            .await
            .unwrap();
        let result_pool = pool.clone();
        let result_writer = tokio::spawn(async move {
            crate::history::commit_job(&result_pool,"fixture.example",domain_id,generation,revision,json!({"checked_at":chrono::Utc::now().to_rfc3339(),"http":{"online":true},"ssl":{},"evidence":{}}),old_fence).await
        });
        tokio::time::timeout(Duration::from_secs(3),async {
            loop {
                let waiting:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM pg_stat_activity WHERE $1=ANY(pg_blocking_pids(pid)))").bind(blocker).fetch_one(&pool).await.unwrap();
                if waiting {break;}
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        }).await.expect("result transaction must block behind lifecycle guard");
        sqlx::query(
            "UPDATE monitored_domains SET generation=generation+1,in_use=false WHERE domain_id=$1",
        )
        .bind(domain_id)
        .execute(&mut *lifecycle_tx)
        .await
        .unwrap();
        lifecycle_tx.commit().await.unwrap();
        let stale_after_pause = result_writer.await.unwrap().unwrap_err();
        assert_eq!(stale_after_pause.code, "STALE_OBSERVATION");
        let counts_after:Value=sqlx::query_scalar("SELECT jsonb_build_array((SELECT count(*) FROM check_history),(SELECT count(*) FROM monitor_incidents),(SELECT count(*) FROM alert_outbox),(SELECT count(*) FROM check_commit_ledger))").fetch_one(&pool).await.unwrap();
        assert_eq!(
            counts_before, counts_after,
            "late pre-pause result cannot publish history, incident, outbox or ledger"
        );
        reconcile_schedules(&state).await.unwrap();
        let reset=sqlx::query("SELECT generation,last_applied_seq,last_allocated_seq FROM monitor_domain_state WHERE domain_id=$1").bind(domain_id).fetch_one(&pool).await.unwrap();
        assert_eq!(reset.get::<i64, _>("generation"), generation + 1);
        assert_eq!(
            (
                reset.get::<i64, _>("last_applied_seq"),
                reset.get::<i64, _>("last_allocated_seq")
            ),
            (0, 0)
        );
        assert_eq!(
            sqlx::query_scalar::<_, String>("SELECT status FROM jobs WHERE job_id=$1")
                .bind(race_id)
                .fetch_one(&pool)
                .await
                .unwrap(),
            "cancelled"
        );
        assert!(
            !sqlx::query_scalar::<_, bool>(
                "SELECT in_use FROM monitored_domains WHERE domain_id=$1"
            )
            .bind(domain_id)
            .fetch_one(&pool)
            .await
            .unwrap()
        );
        assert!(claim(&state).await.unwrap().is_none());
        // Unpause uses a new generation; the cancelled old job cannot be revived.
        let mut lifecycle_tx = pool.begin().await.unwrap();
        queue_guard(&mut lifecycle_tx).await.unwrap();
        sqlx::query(
            "UPDATE monitored_domains SET generation=generation+1,in_use=true WHERE domain_id=$1",
        )
        .bind(domain_id)
        .execute(&mut *lifecycle_tx)
        .await
        .unwrap();
        lifecycle_tx.commit().await.unwrap();
        reconcile_schedules(&state).await.unwrap();
        let new_id = Uuid::new_v4();
        sqlx::query("INSERT INTO jobs(job_id,job_role,job_type,source_kind,owner_id,owner_name,payload_hash,domain,domain_id,generation,timeout_seconds,tls_port,status) VALUES($1,'standalone','monitoring','manual',$2,'owner','new-generation','fixture.example',$3,$4,20,443,'pending')").bind(new_id).bind(owner_id).bind(domain_id).bind(generation+2).execute(&pool).await.unwrap();
        let fresh = claim(&another).await.unwrap().unwrap();
        assert_eq!(fresh["job_id"], json!(new_id));
        assert_eq!(fresh["generation"], json!(generation + 2));
        assert_eq!(fresh["_observation_seq"], 1);
        assert_eq!(
            sqlx::query_scalar::<_, String>("SELECT status FROM jobs WHERE job_id=$1")
                .bind(race_id)
                .fetch_one(&pool)
                .await
                .unwrap(),
            "cancelled"
        );

        if !dns_failed && !digest_failed {
            verify_archive_lifecycle(&another, &reloaded, token, domain_id, new_id, revision).await;
            verify_scheduler_policy(&state, token).await;
            verify_atomic_scheduled_batch(&state).await;
        }
        fixture.abort();
        pool.close().await;
        sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
            .execute(&admin)
            .await
            .unwrap();
        admin.close().await;
    }
    async fn verify_archive_lifecycle(
        state: &AppState,
        router: &Router,
        token: &str,
        domain_id: Uuid,
        old_job_id: Uuid,
        revision: i64,
    ) {
        let pool = &state.pool;
        let domain = "fixture.example";
        let history_path = "/history?domain=fixture.example&with_total=true";
        let (status, before) = call(router, "GET", history_path, Some(token), Value::Null).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(before["total"], 2);

        let (status, archived) = call(
            router,
            "DELETE",
            "/monitor/domains/fixture.example",
            Some(token),
            Value::Null,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{archived}");
        assert_eq!(archived["archived"], domain);
        assert_eq!(archived["purged_history"], 0);
        let (status, archive) = call(
            router,
            "GET",
            "/monitor/domains/archive/list?limit=1",
            Some(token),
            Value::Null,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{archive}");
        assert_eq!(archive["domains"][0]["domain"], domain);
        assert!(archive["domains"][0]["retired_at"].is_string());
        let (status, archived_history) =
            call(router, "GET", history_path, Some(token), Value::Null).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(archived_history, before);
        let (status, _) = call(
            router,
            "GET",
            "/monitor/results/fixture.example",
            Some(token),
            Value::Null,
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        reconcile_schedules(state).await.unwrap();
        let schedule_enabled = || {
            sqlx::query_scalar::<_, bool>(
                "SELECT enabled FROM monitor_schedules WHERE domain_id=$1",
            )
            .bind(domain_id)
            .fetch_one(pool)
        };
        assert!(!schedule_enabled().await.unwrap());
        let old_job_status: String = sqlx::query_scalar("SELECT status FROM jobs WHERE job_id=$1")
            .bind(old_job_id)
            .fetch_one(pool)
            .await
            .unwrap();
        assert_eq!(old_job_status, "cancelled");

        let (status, restored) = call(
            router,
            "POST",
            "/monitor/domains",
            Some(token),
            json!({"domains":[domain]}),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{restored}");
        assert_eq!(restored["reactivated"], json!([domain]));
        let (same_id, generation): (Uuid, i64) = sqlx::query_as(
            "SELECT domain_id,generation FROM monitored_domains WHERE domain=$1 AND retired_at IS NULL AND is_active AND in_use",
        ).bind(domain).fetch_one(pool).await.unwrap();
        assert_eq!(same_id, domain_id);
        let (status, archive) = call(
            router,
            "GET",
            "/monitor/domains/archive/list",
            Some(token),
            Value::Null,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(archive["domains"], json!([]));
        let (status, previous) = call(
            router,
            "GET",
            "/monitor/results/fixture.example",
            Some(token),
            Value::Null,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(previous["stale"], true);

        let boundaries: Vec<(chrono::DateTime<chrono::Utc>, i64, bool)> = sqlx::query_as(
            "SELECT effective_at,generation,retired FROM monitor_lifecycle_events
             WHERE domain_id=$1 AND action IN ('domain.remove','domain.reactivate') ORDER BY effective_at",
        ).bind(domain_id).fetch_all(pool).await.unwrap();
        assert_eq!(boundaries.len(), 2);
        let [
            (archived_at, archived_generation, archived),
            (restored_at, restored_generation, restored),
        ] = boundaries.as_slice()
        else {
            unreachable!()
        };
        assert!(*archived && !*restored);
        assert_eq!(
            (*archived_generation, *restored_generation),
            (generation - 1, generation)
        );
        assert!(archived_at < restored_at);
        let sla = crate::analytics::sla_report(pool, domain, *archived_at, *restored_at)
            .await
            .unwrap();
        assert_eq!(sla["eligible_secs"], 0.0);
        assert_eq!(sla["total_checks"], 0);

        reconcile_schedules(state).await.unwrap();
        assert!(schedule_enabled().await.unwrap());
        let job_id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO jobs(job_id,job_role,job_type,source_kind,owner_id,owner_name,payload_hash,
                              domain,domain_id,generation,config_revision,timeout_seconds,tls_port,status)
             SELECT $1,'standalone','monitoring','manual',user_id,'owner','archive-fixture',
                    $2,$3,$4,$5,20,443,'pending' FROM users WHERE username='owner'",
        ).bind(job_id).bind(domain).bind(domain_id).bind(generation).bind(revision).execute(pool).await.unwrap();
        let job = claim(state).await.unwrap().unwrap();
        assert_eq!(job["job_id"], json!(job_id));
        assert_eq!(job["_observation_seq"], 1);
        let result = crate::history::commit_job(
            pool,
            domain,
            domain_id,
            generation,
            revision,
            json!({"checked_at":chrono::Utc::now(),"http":{"online":true},"ssl":{},"evidence":{}}),
            crate::history::JobFence {
                job_id,
                owner: job["_lease_owner"].as_str().unwrap().parse().unwrap(),
                token: job["_lease_token"].as_i64().unwrap(),
            },
        )
        .await
        .unwrap();
        let (status, after) = call(router, "GET", history_path, Some(token), Value::Null).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(after["total"], 3);
        let observations = after["results"].as_array().unwrap();
        assert_eq!(observations[0]["generation"], generation);
        assert_eq!(observations[0]["observation_seq"], 1);
        assert_eq!(&observations[1..], before["results"].as_array().unwrap());
        let (status, latest) = call(
            router,
            "GET",
            "/monitor/results/fixture.example",
            Some(token),
            Value::Null,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(latest["stale"], false);
        assert_eq!(latest["checked_at"], result["checked_at"]);
    }

    async fn verify_scheduler_policy(previous: &AppState, token: &str) {
        let pool = &previous.pool;
        sqlx::query("UPDATE monitored_domains SET is_active=false")
            .execute(pool)
            .await
            .unwrap();
        sqlx::query("UPDATE jobs SET status='failed' WHERE status IN ('pending','running')")
            .execute(pool)
            .await
            .unwrap();
        let state = AppState::new(
            pool.clone(),
            previous.auth.clone(),
            previous.configuration.clone(),
        );
        let router = crate::app::router(state.clone());
        let (status, _) = call(
            &router,
            "POST",
            "/monitor/domains",
            Some(token),
            json!({"domains":["old.example","regular.example"]}),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        tokio::time::timeout(
            Duration::from_secs(1),
            state.monitoring.schedule_changed.notified(),
        )
        .await
        .expect("domain add must request reconciliation after commit");
        sqlx::query(
            "INSERT INTO monitored_domains(domain,domain_id,added_at,tags)
             SELECT 'critical'||n||'.example',
                    (lpad(to_hex(n),4,'0')||'0000-0000-4000-8000-000000000000')::uuid,
                    statement_timestamp(),'prod, MONITOR-CRITICAL'
             FROM generate_series(1,8) n",
        )
        .execute(pool)
        .await
        .unwrap();
        reconcile_schedules(&state).await.unwrap();
        sqlx::query("UPDATE monitored_domains SET criticality='critical',tags='' WHERE domain='critical1.example'")
            .execute(pool).await.unwrap();
        sqlx::query(
            "UPDATE monitored_domains SET criticality='low' WHERE domain='critical8.example'",
        )
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "UPDATE monitored_domains SET criticality='high' WHERE domain='regular.example'",
        )
        .execute(pool)
        .await
        .unwrap();
        let schedules: Vec<(Uuid, chrono::DateTime<chrono::Utc>)> = sqlx::query_as(
            "SELECT domain_id,next_due_at FROM monitor_schedules WHERE enabled ORDER BY domain_id",
        )
        .fetch_all(pool)
        .await
        .unwrap();
        assert_eq!(schedules.len(), 10);
        assert!(
            schedules
                .iter()
                .map(|(_, at)| at)
                .collect::<BTreeSet<_>>()
                .len()
                >= 8
        );
        let future: u64 = u64::try_from(
            sqlx::query_scalar::<_, i64>(
                "SELECT count(*) FROM monitor_schedules WHERE enabled AND next_due_at>updated_at
                 AND next_due_at<=updated_at+interval '15 seconds'",
            )
            .fetch_one(pool)
            .await
            .unwrap(),
        )
        .unwrap();
        assert_eq!(future, 10);
        let phases_match = sqlx::query_scalar::<_, bool>(
            "SELECT bool_and(EXTRACT(EPOCH FROM (anchor_at-date_trunc('day',anchor_at))) =
                (get_byte(uuid_send(domain_id),0)*256+get_byte(uuid_send(domain_id),1)
                    +schedule_revision)%interval_seconds)
             FROM monitor_schedules WHERE enabled",
        )
        .fetch_one(pool)
        .await
        .unwrap();
        assert!(
            phases_match,
            "recurrence must retain the established full-interval phase"
        );
        reconcile_schedules(&state).await.unwrap();
        let unchanged: Vec<(Uuid, chrono::DateTime<chrono::Utc>)> = sqlx::query_as(
            "SELECT domain_id,next_due_at FROM monitor_schedules WHERE enabled ORDER BY domain_id",
        )
        .fetch_all(pool)
        .await
        .unwrap();
        assert_eq!(unchanged, schedules);

        sqlx::query(
            "UPDATE monitor_schedules s SET next_due_at=statement_timestamp()-
                CASE d.domain WHEN 'old.example' THEN interval '10 seconds'
                              WHEN 'regular.example' THEN interval '3 seconds'
                              ELSE interval '2 seconds' END
             FROM monitored_domains d WHERE s.domain_id=d.domain_id AND s.enabled",
        )
        .execute(pool)
        .await
        .unwrap();
        enqueue_due(&state).await.unwrap();
        let first: Vec<String> = sqlx::query_scalar(
            "SELECT domain FROM jobs WHERE status='pending' ORDER BY submitted_at,job_id",
        )
        .fetch_all(pool)
        .await
        .unwrap();
        assert_eq!(first.len(), 8);
        assert_eq!(first[0], "old.example");
        assert!(first.iter().any(|domain| domain == "critical1.example"));
        assert!(!first.iter().any(|domain| domain == "critical8.example"));
        assert!(
            first[1..]
                .iter()
                .all(|domain| domain.starts_with("critical"))
        );
        enqueue_due(&state).await.unwrap();
        assert_eq!(
            sqlx::query_scalar::<_, i64>(
                "SELECT count(*) FROM jobs WHERE status='pending' AND domain='regular.example'",
            )
            .fetch_one(pool)
            .await
            .unwrap(),
            1
        );

        let last: Vec<String> = sqlx::query_scalar(
            "SELECT domain FROM jobs WHERE status='pending' ORDER BY submitted_at,job_id OFFSET 8",
        )
        .fetch_all(pool)
        .await
        .unwrap();
        assert_eq!(last, ["regular.example", "critical8.example"]);

        let (status, body) = call(
            &router,
            "PUT",
            "/config",
            Some(token),
            json!({"config":{"scheduler_interval":120}}),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        tokio::time::timeout(
            Duration::from_secs(1),
            state.monitoring.schedule_changed.notified(),
        )
        .await
        .expect("configuration update must request reconciliation after commit");
        assert!(
            claim(&state).await.unwrap().is_none(),
            "old schedule revision cannot be claimed"
        );
        reconcile_schedules(&state).await.unwrap();
        let (interval, pending, cancelled): (i32, i64, i64) = sqlx::query_as(
            "SELECT (SELECT interval_seconds FROM monitor_schedules s JOIN monitored_domains d
                     USING(domain_id) WHERE d.domain='regular.example'),
                    (SELECT count(*) FROM jobs WHERE status='pending'),
                    (SELECT count(*) FROM jobs WHERE error_code='SCHEDULE_REVISION_CHANGED')",
        )
        .fetch_one(pool)
        .await
        .unwrap();
        assert_eq!((interval, pending, cancelled), (120, 0, 10));
    }
    async fn verify_atomic_scheduled_batch(state: &AppState) {
        let pool = &state.pool;
        sqlx::raw_sql(
            "UPDATE monitored_domains SET is_active=false;
             UPDATE jobs SET status='failed',finished_at=clock_timestamp()
                 WHERE status IN ('pending','running');
             INSERT INTO monitored_domains(domain,added_at)
                 SELECT 'batch-'||n||'.example',statement_timestamp() FROM generate_series(1,12) n;",
        )
        .execute(pool)
        .await
        .unwrap();
        reconcile_schedules(state).await.unwrap();
        sqlx::raw_sql(
            "UPDATE monitor_schedules SET anchor_at=statement_timestamp()-interval '5 seconds',
                 next_due_at=statement_timestamp()-interval '5 seconds' WHERE enabled;
             INSERT INTO jobs(job_id,job_role,job_type,source_kind,owner_id,owner_name,payload_hash,
                              domain,domain_id,generation,schedule_revision,scheduled_for,timeout_seconds,tls_port,status)
             SELECT gen_random_uuid(),'standalone','monitoring','scheduled',
                    '00000000-0000-0000-0000-000000000000','scheduler','batch-replayed-slot',
                    d.domain,d.domain_id,d.generation,d.schedule_revision,s.next_due_at,20,443,'completed'
             FROM monitored_domains d JOIN monitor_schedules s USING(domain_id)
             WHERE d.domain='batch-1.example';
             CREATE FUNCTION reject_batch_schedule() RETURNS trigger LANGUAGE plpgsql AS $$
             BEGIN RAISE EXCEPTION 'fixture schedule update failed'; END
             $$;
             CREATE TRIGGER reject_batch_schedule BEFORE UPDATE ON monitor_schedules
                 FOR EACH ROW EXECUTE FUNCTION reject_batch_schedule();",
        )
        .execute(pool)
        .await
        .unwrap();
        let schedule_before = batch_schedule_snapshot(pool).await;
        assert!(enqueue_due(state).await.is_err());
        assert_eq!(batch_schedule_snapshot(pool).await, schedule_before);
        let survived: i64 =
            sqlx::query_scalar("SELECT count(*) FROM jobs WHERE domain LIKE 'batch-%'")
                .fetch_one(pool)
                .await
                .unwrap();
        assert_eq!(
            survived, 1,
            "failed schedule update must roll back every inserted job"
        );

        sqlx::raw_sql(
            "DROP TRIGGER reject_batch_schedule ON monitor_schedules;
             INSERT INTO jobs(job_id,job_role,job_type,source_kind,owner_id,owner_name,payload_hash,
                              domain,domain_id,generation,schedule_revision,timeout_seconds,tls_port,status)
             SELECT gen_random_uuid(),'standalone',CASE WHEN n<=93 THEN 'monitoring' ELSE 'backup' END,
                    'scheduled','00000000-0000-0000-0000-000000000000','fixture','batch-capacity',
                    d.domain,d.domain_id,d.generation,d.schedule_revision,20,443,'pending'
             FROM monitored_domains d CROSS JOIN generate_series(1,96) n
             WHERE d.domain='fixture.example';",
        )
        .execute(pool)
        .await
        .unwrap();
        let (owner_id, auth_revision) = sqlx::query_as::<_, (Uuid, i64)>(
            "SELECT user_id,auth_revision FROM users WHERE username='owner'",
        )
        .fetch_one(pool)
        .await
        .unwrap();
        let owner = Principal {
            user_id: owner_id,
            username: "owner".into(),
            role: "admin".into(),
            auth_revision,
            session_id: None,
        };
        let manual = Submit {
            domains: vec!["manual-batch.example".into()],
            timeout_seconds: 1,
            tls_port: 443,
            override_pause: false,
        };
        let mut holder = pool.begin().await.unwrap();
        queue_guard(&mut holder).await.unwrap();
        let release = async {
            tokio::time::timeout(Duration::from_secs(5), async {
                loop {
                    let waiting: i64 = sqlx::query_scalar(
                        "SELECT count(*) FROM pg_stat_activity WHERE datname=current_database()
                         AND wait_event_type='Lock' AND query LIKE 'SELECT revision FROM config_state%FOR UPDATE'",
                    )
                    .fetch_one(pool)
                    .await
                    .unwrap();
                    if waiting >= 3 {
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            })
            .await
            .expect("both scheduler calls and manual admission must contend on the guard");
            holder.commit().await.unwrap();
        };
        let (first, second, manual_result, ()) = tokio::join!(
            enqueue_due(state),
            enqueue_due(state),
            submit(
                state,
                &owner,
                manual.clone(),
                "be05-manual".into(),
                "be05-fixture"
            ),
            release,
        );
        first.unwrap();
        second.unwrap();
        let manual_result = manual_result.unwrap();
        assert_eq!(batch_queue_counts(pool).await, (100, 96));
        assert_eq!(
            submit(
                state,
                &owner,
                manual.clone(),
                "be05-manual".into(),
                "be05-fixture"
            )
            .await
            .unwrap()["job_id"],
            manual_result["job_id"],
        );
        assert_eq!(
            submit(
                state,
                &owner,
                manual,
                "be05-another-manual".into(),
                "be05-fixture"
            )
            .await
            .unwrap_err()
            .code,
            "QUEUE_FULL"
        );

        // At full capacity the remaining candidates keep their due times and revisions.
        let after_admission = batch_schedule_snapshot(pool).await;
        let changed: Vec<&Value> = after_admission
            .iter()
            .zip(&schedule_before)
            .filter_map(|(after, before)| (after != before).then_some(after))
            .collect();
        assert_eq!(changed.len(), 3);
        assert!(changed.iter().all(|row| row["domain"] != "batch-1.example"));
        enqueue_due(state).await.unwrap();
        assert_eq!(batch_schedule_snapshot(pool).await, after_admission);
        let (rows, slots): (i64, i64) = sqlx::query_as(
            "SELECT count(*),count(DISTINCT (domain_id,generation,schedule_revision,scheduled_for))
             FROM jobs WHERE domain LIKE 'batch-%' AND source_kind='scheduled'",
        )
        .fetch_one(pool)
        .await
        .unwrap();
        assert_eq!((rows, slots), (4, 4));

        // Make the shared limit tighter than the scheduled reserve: 99 total, 94 scheduled.
        sqlx::raw_sql(
            "UPDATE jobs SET job_type='backup' WHERE job_id IN (
                 SELECT job_id FROM jobs WHERE job_type='monitoring' AND payload_hash='batch-capacity' LIMIT 2);
             UPDATE jobs SET status='failed',finished_at=clock_timestamp() WHERE job_id=(
                 SELECT job_id FROM jobs WHERE job_type='backup' AND payload_hash='batch-capacity' LIMIT 1);",
        )
        .execute(pool)
        .await
        .unwrap();
        assert_eq!(batch_queue_counts(pool).await, (99, 94));
        enqueue_due(state).await.unwrap();
        assert_eq!(batch_queue_counts(pool).await, (100, 95));
    }

    async fn batch_schedule_snapshot(pool: &PgPool) -> Vec<Value> {
        sqlx::query_scalar(
            "SELECT to_jsonb(s) || jsonb_build_object('domain',d.domain)
             FROM monitor_schedules s JOIN monitored_domains d USING(domain_id)
             WHERE d.domain LIKE 'batch-%' ORDER BY d.domain",
        )
        .fetch_all(pool)
        .await
        .unwrap()
    }

    async fn batch_queue_counts(pool: &PgPool) -> (i64, i64) {
        sqlx::query_as(
            "SELECT count(*),count(*) FILTER(WHERE job_type='monitoring' AND source_kind='scheduled')
             FROM jobs WHERE status IN ('pending','running')",
        )
        .fetch_one(pool)
        .await
        .unwrap()
    }
}

#[cfg(test)]
#[path = "monitoring_baseline.rs"]
mod baseline;

#[cfg(test)]
#[path = "monitoring_pool_benchmark.rs"]
mod pool_benchmark;
