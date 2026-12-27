use crate::observation_metrics::FlowEvent;
use crate::{
    app::AppState,
    auth::{Principal, bearer_token},
    domains::canonicalize,
    error::ApiError,
};
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response, Sse, sse::Event},
    routing::get,
};
use chrono::{DateTime, Datelike, NaiveDate, TimeZone, Utc};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::{Acquire, PgPool, Postgres, QueryBuilder, Row};
use std::{convert::Infallible, future::Future, time::Duration};
use tokio::sync::{Semaphore, watch};
use uuid::Uuid;

#[derive(Clone, Copy)]
pub struct JobFence {
    pub job_id: Uuid,
    pub owner: Uuid,
    pub token: i64,
}

async fn within_commit_budget(
    work: impl Future<Output = Result<Value, ApiError>>,
) -> Result<Value, ApiError> {
    // Cancellation rolls back an unfinished transaction; an in-flight COMMIT remains receipt-authoritative.
    tokio::time::timeout(Duration::from_secs(5), work)
        .await
        .map_err(|_| {
            ApiError::new(
                axum::http::StatusCode::SERVICE_UNAVAILABLE,
                "COMMIT_DEADLINE_EXCEEDED",
                "Commit deadline exceeded; inspect the durable job before retrying",
            )
        })?
}

/// All producers use the same transaction; no successful result escapes before commit.
pub async fn commit(
    pool: &PgPool,
    domain: &str,
    domain_id: Uuid,
    generation: i64,
    config_revision: i64,
    result: Value,
) -> Result<Value, ApiError> {
    within_commit_budget(commit_inner(
        pool,
        domain,
        domain_id,
        generation,
        config_revision,
        result,
        None,
    ))
    .await
}
pub async fn commit_job(
    pool: &PgPool,
    domain: &str,
    domain_id: Uuid,
    generation: i64,
    config_revision: i64,
    result: Value,
    fence: JobFence,
) -> Result<Value, ApiError> {
    within_commit_budget(commit_inner(
        pool,
        domain,
        domain_id,
        generation,
        config_revision,
        result,
        Some(fence),
    ))
    .await
}
async fn complete_claim(
    conn: &mut sqlx::PgConnection,
    job_id: Uuid,
    lease_owner: Uuid,
    lease_token: i64,
    result: &Value,
) -> Result<(), ApiError> {
    let completed = sqlx::query("UPDATE jobs SET status='completed',result=$2,finished_at=clock_timestamp(),error_code=NULL WHERE job_id=$1 AND status='running' AND lease_owner=$3 AND lease_token=$4 AND lease_until>clock_timestamp() AND network_not_after+interval '5 seconds'>=clock_timestamp()")
        .bind(job_id).bind(result).bind(lease_owner).bind(lease_token)
        .execute(conn).await.map_err(ApiError::storage_from)?;
    if completed.rows_affected() != 1 {
        return Err(ApiError::conflict(
            "STALE_JOB",
            "Job lease expired before result commit",
        ));
    }
    Ok(())
}
async fn commit_inner(
    pool: &PgPool,
    domain: &str,
    domain_id: Uuid,
    generation: i64,
    config_revision: i64,
    mut result: Value,
    job_claim: Option<JobFence>,
) -> Result<Value, ApiError> {
    if !result.is_object() || result.to_string().len() > 131072 {
        return Err(ApiError::validation());
    }
    crate::redaction::evidence(&mut result);
    let mut checked_at = result
        .get("checked_at")
        .and_then(Value::as_str)
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .ok_or_else(ApiError::validation)?
        .with_timezone(&Utc);
    let object = result.as_object_mut().ok_or_else(ApiError::validation)?;
    let dns_addresses = object.remove("_dns_addresses");
    object.remove("dns_comparison");
    object.remove("ssl_certificate_change");
    let redirect_destination = object.remove("_redirect_destination");
    object.remove("redirect_change");
    let title_fingerprint = object.remove("_title_fingerprint");
    let http_headers = object.remove("_http_headers");
    object.remove("http_header_change");
    let element_fingerprints = object.remove("_html_element_fingerprints");
    object.insert("domain".into(), json!(domain));
    object.insert(
        "checked_at".into(),
        json!(checked_at.to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true)),
    );
    object.insert("monitoring_paused".into(), json!(false));
    if let Some(http) = object.get_mut("http").and_then(Value::as_object_mut) {
        http.remove("response_size_comparison");
    }
    let measured = std::env::var("APPMON_COMMIT_TIMINGS").as_deref() == Ok("1");
    let start = std::time::Instant::now();
    let mut connection = pool.acquire().await.map_err(ApiError::storage_from)?;
    let acquired = std::time::Instant::now();
    let mut tx = connection.begin().await.map_err(ApiError::storage_from)?;
    let begun = std::time::Instant::now();
    // Keep configuration writers fenced while independent domain commits share the revision read.
    let revision: i64 =
        sqlx::query_scalar("SELECT revision FROM config_state WHERE singleton FOR SHARE")
            .fetch_one(&mut *tx)
            .await
            .map_err(ApiError::storage_from)?;
    let domain_settings = sqlx::query("SELECT domain_id=$2 AND generation=$3 AND is_active AND retired_at IS NULL AS eligible, p.latency_threshold_ms, p.failure_confirmations_override, d.service_type, c.criticality, c.default_incident_severity FROM monitored_domains d JOIN monitor_domain_profile_settings p USING(domain_id) JOIN monitor_domain_criticality c USING(domain_id) WHERE domain=$1 FOR UPDATE OF d").bind(domain).bind(domain_id).bind(generation).fetch_optional(&mut *tx).await.map_err(ApiError::storage_from)?;
    let locked = std::time::Instant::now();
    let Some(domain_settings) =
        domain_settings.filter(|row| row.get::<bool, _>("eligible") && revision == config_revision)
    else {
        return Err(ApiError::conflict(
            "STALE_OBSERVATION",
            "Domain or configuration changed during the check",
        ));
    };
    if let Some(http) = result["http"].as_object_mut() {
        http.remove("latency_threshold_ms");
        http.remove("latency_threshold_exceeded");
        if let Some((threshold, latency)) = domain_settings
            .get::<Option<i32>, _>("latency_threshold_ms")
            .zip(http.get("latency_ms").and_then(Value::as_f64))
        {
            http.insert("latency_threshold_ms".into(), json!(threshold));
            http.insert(
                "latency_threshold_exceeded".into(),
                json!(latency >= f64::from(threshold)),
            );
        }
    }
    let mut request_id: Option<Uuid> = None;
    let mut parent_job_id: Option<Uuid> = None;
    let mut incident_transitions = Vec::new();
    let mut dns_state = None;
    let mut ssl_state = None;
    let mut redirect_state = None;
    let mut title_state = None;
    let mut size_baseline = None;
    let mut element_state = None;
    let mut header_state = None;
    if let Some(JobFence {
        job_id,
        owner: lease_owner,
        token: lease_token,
    }) = job_claim
    {
        let state=sqlx::query("SELECT active_job_id,active_lease_owner,active_lease_token,last_applied_seq,dns_comparison_state,ssl_certificate_state,redirect_destination_state,title_comparison_state,response_size_baseline,html_element_state,http_header_state FROM monitor_domain_state WHERE domain_id=$1 FOR UPDATE").bind(domain_id).fetch_optional(&mut *tx).await.map_err(ApiError::storage_from)?.ok_or_else(ApiError::storage)?;
        let job=sqlx::query("SELECT status,result,diagnostic_only,tls_port,domain_id,generation,config_revision,observation_seq,observed_at,lease_owner,lease_token,submission_request_id,parent_job_id,lease_until>=clock_timestamp() AS lease_valid,network_not_after+interval '5 seconds'>=clock_timestamp() AS within_deadline FROM jobs WHERE job_id=$1 FOR UPDATE").bind(job_id).fetch_optional(&mut *tx).await.map_err(ApiError::storage_from)?.ok_or_else(ApiError::not_found)?;
        if job.get::<String, _>("status") == "completed" {
            return job
                .get::<Option<Value>, _>("result")
                .ok_or_else(ApiError::storage);
        }
        if job.get::<String, _>("status") != "running"
            || job.get::<Option<Uuid>, _>("domain_id") != Some(domain_id)
            || job.get::<Option<i64>, _>("generation") != Some(generation)
            || job.get::<Option<i64>, _>("config_revision") != Some(config_revision)
            || job.get::<Option<bool>, _>("within_deadline") != Some(true)
            || job.get::<Option<bool>, _>("lease_valid") != Some(true)
            || job.get::<Option<Uuid>, _>("lease_owner") != Some(lease_owner)
            || job.get::<Option<i64>, _>("lease_token") != Some(lease_token)
            || state.get::<Option<Uuid>, _>("active_job_id") != Some(job_id)
            || state.get::<Option<Uuid>, _>("active_lease_owner") != Some(lease_owner)
            || state.get::<Option<i64>, _>("active_lease_token") != Some(lease_token)
            || job.get::<Option<i64>, _>("observation_seq").unwrap_or(0)
                <= state.get::<i64, _>("last_applied_seq")
        {
            return Err(ApiError::conflict("STALE_JOB", "Job ownership changed"));
        }
        request_id = job.get("submission_request_id");
        parent_job_id = job.get("parent_job_id");
        checked_at = job.get::<DateTime<Utc>, _>("observed_at");
        result["job_id"] = json!(job_id);
        result["observation_seq"] = json!(job.get::<i64, _>("observation_seq"));
        result["checked_at"] =
            json!(checked_at.to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true));

        if job.get::<bool, _>("diagnostic_only") {
            result["diagnostic_only"] = json!(true);
            complete_claim(&mut tx, job_id, lease_owner, lease_token, &result).await?;
            sqlx::query("UPDATE monitor_domain_state SET active_job_id=NULL,active_lease_owner=NULL,active_lease_token=NULL,active_lease_until=NULL,updated_at=clock_timestamp() WHERE domain_id=$1")
                .bind(domain_id).execute(&mut *tx).await.map_err(ApiError::storage_from)?;
            sqlx::query("UPDATE monitor_job_attempts SET ended_at=clock_timestamp(),outcome='diagnostic' WHERE job_id=$1 AND lease_token=$2")
                .bind(job_id).bind(lease_token).execute(&mut *tx).await.map_err(ApiError::storage_from)?;
            tx.commit().await.map_err(ApiError::storage_from)?;
            return Ok(result);
        }
        if let Some((next, comparison)) =
            crate::response_size::observe(generation, state.get("response_size_baseline"), &result)
        {
            size_baseline = Some(next);
            result["http"]["response_size_comparison"] = comparison;
        }
        let (next, last_change) = crate::redirect_destination::observe(
            generation,
            state.get("redirect_destination_state"),
            redirect_destination,
            checked_at,
        );
        redirect_state = next;
        if let Some(change) = last_change {
            result["redirect_change"] = change;
        }
        if let Some(Value::String(fingerprint)) = title_fingerprint {
            let (next, comparison) = crate::html_title::observe(
                generation,
                state.get("title_comparison_state"),
                fingerprint,
                checked_at,
            );
            title_state = next;
            result["http"]["title_comparison"] = comparison;
        }
        if let Some(fingerprints) = element_fingerprints {
            element_state = crate::html_elements::observe(
                generation,
                state.get("html_element_state"),
                fingerprints,
                &mut result["http"]["content_elements"],
                checked_at,
            );
        }
        if let Some(headers) = http_headers.as_ref() {
            let (next, change) = crate::http_header_changes::observe(
                generation,
                state.get("http_header_state"),
                headers.clone(),
                checked_at,
            );
            header_state = next;
            if let Some(change) = change {
                result["http_header_change"] = change;
            }
        }
        let ssl = &result["ssl"];
        let current = (job.get::<i32, _>("tls_port") == 443
            && ssl["verified"].as_bool() == Some(true))
        .then(|| crate::ssl_certificate::Certificate::from_ssl(ssl))
        .flatten();
        let (next, last_change, renewal) = crate::ssl_certificate::observe(
            generation,
            state.get("ssl_certificate_state"),
            current,
            checked_at,
        );
        if let Some(renewal) = renewal {
            sqlx::query(
                "INSERT INTO monitor_ssl_renewals
                 (domain_id,generation,observation_seq,observed_at,previous_fingerprint,fingerprint,
                  previous_not_before,previous_not_after,not_before,not_after)
                 VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)
                 ON CONFLICT (domain_id,generation,fingerprint) DO NOTHING",
            )
            .bind(domain_id)
            .bind(generation)
            .bind(job.get::<i64, _>("observation_seq"))
            .bind(checked_at)
            .bind(renewal.previous.fingerprint_sha256)
            .bind(renewal.current.fingerprint_sha256)
            .bind(renewal.previous.not_before)
            .bind(renewal.previous.not_after)
            .bind(renewal.current.not_before)
            .bind(renewal.current.not_after)
            .execute(&mut *tx)
            .await
            .map_err(ApiError::storage_from)?;
        }
        ssl_state = next;
        if let Some(change) = last_change {
            result["ssl_certificate_change"] = change;
        }
        if let Some(addresses) = dns_addresses
            && let Some((next_state, addresses, comparison)) = crate::dns_comparison::compare(
                generation,
                state.get("dns_comparison_state"),
                addresses,
            )
        {
            // The locked domain state serializes the previous-set lookup and append.
            sqlx::query(
                "WITH previous AS (
                    SELECT addresses FROM monitor_dns_history
                    WHERE domain_id=$1 AND generation=$2
                    ORDER BY observation_seq DESC LIMIT 1
                 )
                 INSERT INTO monitor_dns_history
                    (domain_id,generation,observation_seq,observed_at,addresses,previous_addresses)
                 SELECT $1,$2,$3,$4,$5,previous.addresses
                 FROM (VALUES (1)) AS observation(dummy) LEFT JOIN previous ON true
                 WHERE previous.addresses IS DISTINCT FROM $5",
            )
            .bind(domain_id)
            .bind(generation)
            .bind(job.get::<i64, _>("observation_seq"))
            .bind(checked_at)
            .bind(addresses)
            .execute(&mut *tx)
            .await
            .map_err(ApiError::storage_from)?;
            dns_state = Some(next_state);
            result["dns_comparison"] = comparison;
        }
    }
    let fenced = std::time::Instant::now();
    let h = &result["http"];
    let s = &result["ssl"];
    let record = json!({"domain":domain,"checked_at":checked_at,
        "http_online":h["online"],"http_status_code":h["status_code"],"http_latency_ms":h["latency_ms"],"http_version":h["http_version"],"http_server":h["server"],"http_content_type":h["content_type"],"http_response_size":h["response_size_bytes"],"http_redirect_count":h["redirect_count"],"http_final_url":h["final_url"],"http_note":h["note"],"http_error":h["error"],
        "ssl_valid":s["valid"],"ssl_subject":s["subject"],"ssl_issuer":s["issuer"],"ssl_expiry_date":s["expiry_date"],"ssl_issued_date":s["issued_date"],"ssl_days_remaining":s["days_remaining"],"ssl_tls_version":s["tls_version"],"ssl_cipher_suite":s["cipher_suite"],"ssl_grade":s["grade"],"ssl_wildcard":s["wildcard"],"ssl_self_signed":s["self_signed"],"ssl_verified":s["verified"],"ssl_note":s["note"],"ssl_error":s["error"]});
    let id: i32 = sqlx::query_scalar("INSERT INTO check_history(domain,checked_at,http_online,http_status_code,http_latency_ms,http_version,http_server,http_content_type,http_response_size,http_redirect_count,http_final_url,http_note,http_error,ssl_valid,ssl_subject,ssl_issuer,ssl_expiry_date,ssl_issued_date,ssl_days_remaining,ssl_tls_version,ssl_cipher_suite,ssl_grade,ssl_wildcard,ssl_self_signed,ssl_verified,ssl_note,ssl_error,domain_id,generation,config_revision,completed_at,total_duration_ms,failure_stage,evidence,result_json) SELECT r.domain,r.checked_at,r.http_online,r.http_status_code,r.http_latency_ms,r.http_version,r.http_server,r.http_content_type,r.http_response_size,r.http_redirect_count,r.http_final_url,r.http_note,r.http_error,r.ssl_valid,r.ssl_subject,r.ssl_issuer,r.ssl_expiry_date,r.ssl_issued_date,r.ssl_days_remaining,r.ssl_tls_version,r.ssl_cipher_suite,r.ssl_grade,r.ssl_wildcard,r.ssl_self_signed,r.ssl_verified,r.ssl_note,r.ssl_error,$2,$3,$4,clock_timestamp(),$5,$6,$7,$8 FROM jsonb_populate_record(NULL::check_history,$1) r RETURNING id")
        .bind(record).bind(domain_id).bind(generation).bind(config_revision)
        .bind(result["evidence"]["total_duration_ms"].as_f64()).bind(result["evidence"]["failure_stage"].as_str())
        .bind(&result["evidence"]).bind(&result).fetch_one(&mut *tx).await.map_err(ApiError::storage_from)?;
    result["history_id"] = json!(id);
    sqlx::query("UPDATE check_history SET result_json=$1,observation_seq=$4,job_id=$5 WHERE id=$2 AND checked_at=$3")
        .bind(&result)
        .bind(id)
        .bind(checked_at)
        .bind(job_claim.and_then(|_| result["observation_seq"].as_i64()))
        .bind(job_claim.map(|claim| claim.job_id))
        .execute(&mut *tx)
        .await
        .map_err(ApiError::storage_from)?;
    if job_claim.is_some() {
        sqlx::query("INSERT INTO monitor_latest_results(domain_id,generation,history_id,checked_at,result_json,observation_seq) VALUES($1,$2,$3,$4,$5,$6) ON CONFLICT(domain_id) DO UPDATE SET generation=EXCLUDED.generation,history_id=EXCLUDED.history_id,checked_at=EXCLUDED.checked_at,result_json=EXCLUDED.result_json,observation_seq=EXCLUDED.observation_seq WHERE (monitor_latest_results.generation,monitor_latest_results.observation_seq)<(EXCLUDED.generation,EXCLUDED.observation_seq)").bind(domain_id).bind(generation).bind(id).bind(checked_at).bind(&result).bind(result["observation_seq"].as_i64().unwrap_or(0)).execute(&mut *tx).await.map_err(ApiError::storage_from)?;
    } else {
        sqlx::query("INSERT INTO monitor_latest_results(domain_id,generation,history_id,checked_at,result_json,observation_seq) VALUES($1,$2,$3,$4,$5,0) ON CONFLICT(domain_id) DO UPDATE SET generation=EXCLUDED.generation,history_id=EXCLUDED.history_id,checked_at=EXCLUDED.checked_at,result_json=EXCLUDED.result_json,observation_seq=0 WHERE monitor_latest_results.generation<EXCLUDED.generation OR (monitor_latest_results.generation=EXCLUDED.generation AND (monitor_latest_results.checked_at,monitor_latest_results.history_id)<(EXCLUDED.checked_at,EXCLUDED.history_id))").bind(domain_id).bind(generation).bind(id).bind(checked_at).bind(&result).execute(&mut *tx).await.map_err(ApiError::storage_from)?;
    }
    if let Some(JobFence {
        job_id,
        owner: lease_owner,
        token: lease_token,
    }) = job_claim
    {
        let seq = result["observation_seq"]
            .as_i64()
            .ok_or_else(ApiError::storage)?;
        sqlx::query("INSERT INTO check_commit_ledger(job_id,history_id,checked_at,domain_id,generation,lease_token,observation_seq) VALUES($1,$2,$3,$4,$5,$6,$7)").bind(job_id).bind(id).bind(checked_at).bind(domain_id).bind(generation).bind(lease_token).bind(seq).execute(&mut *tx).await.map_err(ApiError::storage_from)?;
        complete_claim(&mut tx, job_id, lease_owner, lease_token, &result).await?;
        incident_transitions = apply_incident_transition(
            &mut tx,
            domain,
            domain_id,
            generation,
            seq,
            job_id,
            &result,
            http_headers.as_ref(),
            config_revision,
            domain_settings.get("failure_confirmations_override"),
            domain_settings.get("default_incident_severity"),
            domain_settings.get("criticality"),
            domain_settings.get("service_type"),
        )
        .await?;
        let released=sqlx::query("UPDATE monitor_domain_state SET last_applied_seq=$2,latest_result=$3,dns_comparison_state=COALESCE($7,dns_comparison_state),ssl_certificate_state=COALESCE($8,ssl_certificate_state),redirect_destination_state=COALESCE($9,redirect_destination_state),title_comparison_state=COALESCE($10,title_comparison_state),response_size_baseline=COALESCE($11,response_size_baseline),html_element_state=COALESCE($12,html_element_state),http_header_state=COALESCE($13,http_header_state),active_job_id=NULL,active_lease_owner=NULL,active_lease_token=NULL,active_lease_until=NULL,updated_at=clock_timestamp() WHERE domain_id=$1 AND active_job_id=$4 AND active_lease_owner=$5 AND active_lease_token=$6 AND active_lease_until>clock_timestamp() AND last_applied_seq<$2").bind(domain_id).bind(seq).bind(&result).bind(job_id).bind(lease_owner).bind(lease_token).bind(dns_state).bind(ssl_state).bind(redirect_state).bind(title_state).bind(size_baseline).bind(element_state).bind(header_state).execute(&mut *tx).await.map_err(ApiError::storage_from)?;
        if released.rows_affected() != 1 {
            return Err(ApiError::conflict(
                "STALE_JOB",
                "Fencing check rejected the result",
            ));
        }
        crate::monitoring::advance_schedule(&mut tx, job_id).await?;
        sqlx::query("UPDATE monitor_job_attempts SET ended_at=clock_timestamp(),outcome='committed' WHERE job_id=$1 AND lease_token=$2").bind(job_id).bind(lease_token).execute(&mut *tx).await.map_err(ApiError::storage_from)?;
    }
    let sql_done = std::time::Instant::now();
    tx.commit().await.map_err(ApiError::storage_from)?;
    let (outcome, counter) = match result["http"]["online"].as_bool() {
        Some(true) => ("online", FlowEvent::Online),
        Some(false) => ("offline", FlowEvent::Offline),
        None => ("unknown", FlowEvent::Unknown),
    };
    counter.record();
    let request = request_id.as_ref().map(tracing::field::display);
    let job_id = job_claim
        .as_ref()
        .map(|fence| tracing::field::display(&fence.job_id));
    tracing::info!(event = "monitoring_observation_committed", request_id = request, job_id,
        parent_job_id = parent_job_id.as_ref().map(tracing::field::display),
        domain_id = %domain_id, history_id = id, checked_at = %checked_at, outcome,
        observation_seq = result["observation_seq"].as_i64(), "monitoring observation committed");
    for (incident_id, opened) in incident_transitions {
        let (transition, counter) = if opened {
            ("opened", FlowEvent::IncidentOpened)
        } else {
            ("resolved", FlowEvent::IncidentResolved)
        };
        counter.record();
        tracing::info!(event = "monitoring_incident_transition", request_id = request, job_id,
            domain_id = %domain_id, history_id = id, checked_at = %checked_at,
            incident_id = %incident_id, transition, "monitoring incident transitioned");
    }
    if measured {
        let ms = |d: std::time::Duration| d.as_secs_f64() * 1000.0;
        tracing::info!(
            pool_ms = ms(acquired.duration_since(start)),
            begin_ms = ms(begun.duration_since(acquired)),
            revision_domain_lock_ms = ms(locked.duration_since(begun)),
            job_fence_ms = ms(fenced.duration_since(locked)),
            sql_ms = ms(sql_done.duration_since(fenced)),
            commit_ms = ms(sql_done.elapsed()),
            total_ms = ms(start.elapsed()),
            "commit stage timings"
        );
    }
    Ok(result)
}

#[derive(sqlx::FromRow)]
struct OpenIncident {
    incident_id: Uuid,
    recovery_successes: i32,
    recovery_generation: Option<i64>,
    first_failed_at: DateTime<Utc>,
    severity: String,
    failure_kind: Option<String>,
}

#[allow(clippy::too_many_arguments)]
async fn apply_incident_transition(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    domain: &str,
    domain_id: Uuid,
    generation: i64,
    seq: i64,
    job_id: Uuid,
    result: &Value,
    headers: Option<&Value>,
    config_revision: i64,
    failure_confirmations: Option<i32>,
    default_severity: &str,
    domain_criticality: Option<&str>,
    service_type: Option<&str>,
) -> Result<Vec<(Uuid, bool)>, ApiError> {
    let checked_at = result["checked_at"]
        .as_str()
        .and_then(|v| DateTime::parse_from_rfc3339(v).ok())
        .map(|v| v.with_timezone(&Utc))
        .ok_or_else(ApiError::storage)?;
    let online = result["http"]["online"].as_bool().unwrap_or(false);
    let state=sqlx::query("SELECT domain_id,generation,offline_since,first_failure_evidence,first_failure_evidence_expires_at,consecutive_failures,last_status,flap_transition_times,flap_window_start,is_flapping,muted_until,muted_until_resolved FROM alert_state WHERE domain=$1 FOR UPDATE").bind(domain).fetch_optional(&mut **tx).await.map_err(ApiError::storage_from)?;
    // The domain row is already locked by commit_inner, so this streak belongs to one episode.
    let open_incident = sqlx::query_as::<_, OpenIncident>(
        "SELECT incident_id,recovery_successes,recovery_generation,
            COALESCE(first_failed_at,opened_at) AS first_failed_at,severity,failure_kind
         FROM monitor_incidents WHERE domain_id=$1 AND NOT resolved",
    )
    .bind(domain_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(ApiError::storage_from)?;
    let was_down = open_incident.is_some();
    let same_generation = state.as_ref().filter(|row| {
        row.get::<Option<Uuid>, _>("domain_id") == Some(domain_id)
            && row.get::<i64, _>("generation") == generation
    });
    let failures = same_generation
        .and_then(|r| r.get::<Option<i32>, _>("consecutive_failures"))
        .unwrap_or(0);
    let prior_status = same_generation.and_then(|row| row.get::<Option<String>, _>("last_status"));
    let mut flap = crate::flapping::Window {
        transitions: same_generation.map_or_else(Vec::new, |row| row.get("flap_transition_times")),
        unstable: same_generation
            .is_some_and(|row| row.get::<Option<bool>, _>("is_flapping").unwrap_or(false)),
    };
    // Older instances only tracked the beginning of their current window.
    if flap.unstable
        && flap.transitions.is_empty()
        && let Some(anchor) =
            same_generation.and_then(|row| row.get::<Option<DateTime<Utc>>, _>("flap_window_start"))
    {
        flap.transitions.push(anchor);
    }
    let muted_until = state
        .as_ref()
        .and_then(|r| r.get::<Option<DateTime<Utc>>, _>("muted_until"));
    let mute_until_resolved = state.as_ref().is_some_and(|r| {
        r.get::<Option<bool>, _>("muted_until_resolved")
            .unwrap_or(false)
    });
    let count = if online {
        0
    } else {
        failures.saturating_add(1)
    };
    let threshold = match failure_confirmations {
        Some(value) => value,
        None => sqlx::query_scalar(
            "SELECT (value::jsonb)::integer FROM app_config WHERE key='alert_failure_threshold'",
        )
        .fetch_optional(&mut **tx)
        .await
        .map_err(ApiError::storage_from)?
        .unwrap_or(1),
    }
    .max(1);
    let config=sqlx::query_scalar::<_,Value>("SELECT COALESCE(jsonb_object_agg(key,value::jsonb),'{}'::jsonb) FROM app_config WHERE key=ANY(ARRAY['flap_threshold','flap_window_mins','flap_cooldown_mins','flap_alert_enabled','alert_offline_cooldown_mins','alerts_maintenance_until','alert_recovery_threshold']::text[])").fetch_one(&mut **tx).await.map_err(ApiError::storage_from)?;
    let flap_need = config["flap_threshold"]
        .as_u64()
        .unwrap_or(4)
        .clamp(2, 10_000) as usize;
    let flap_window = chrono::TimeDelta::minutes(
        config["flap_window_mins"]
            .as_i64()
            .unwrap_or(15)
            .clamp(1, 10_000),
    );
    let flap_cooldown = cooldown_minutes(&config, "flap_cooldown_mins", 30);
    let offline_cooldown = cooldown_minutes(&config, "alert_offline_cooldown_mins", 5);
    let flap_enabled = config["flap_alert_enabled"].as_bool().unwrap_or(false);
    let observed_status = result["http"]["online"]
        .as_bool()
        .map(|online| if online { "online" } else { "offline" });
    if let Some(status) = observed_status {
        flap.observe(
            checked_at,
            prior_status
                .as_deref()
                .is_some_and(|prior| matches!(prior, "online" | "offline") && prior != status),
            flap_window,
            flap_need,
        );
    }
    let flapping = flap.unstable;
    let previous_successes = open_incident
        .as_ref()
        .filter(|incident| incident.recovery_generation == Some(generation))
        .map_or(0, |incident| incident.recovery_successes);
    let recovery_successes = if online && was_down {
        previous_successes.saturating_add(1)
    } else {
        0
    };
    let recovery_threshold = config["alert_recovery_threshold"]
        .as_i64()
        .unwrap_or(1)
        .max(1);
    let recovered = was_down && i64::from(recovery_successes) >= recovery_threshold;
    let is_down = (was_down && !recovered) || (!online && count >= threshold);
    let muted =
        muted_until.is_some_and(|until| checked_at < until) || (mute_until_resolved && is_down);
    let maintenance = config["alerts_maintenance_until"]
        .as_str()
        .and_then(|raw| DateTime::parse_from_rfc3339(raw).ok())
        .is_some_and(|until| checked_at < until.with_timezone(&Utc))
        || sqlx::query_scalar::<_, bool>("SELECT maintenance_mutes($1,$2)")
            .bind(domain_id)
            .bind(checked_at)
            .fetch_one(&mut **tx)
            .await
            .map_err(ApiError::storage_from)?;
    let suppress_individual = flapping && flap_enabled;
    let mut transition: Option<(&str, &str, Uuid)> = None;
    let mut incidents = Vec::new();
    let first_failed_at = (is_down || !online).then(|| {
        open_incident
            .as_ref()
            .map(|incident| incident.first_failed_at)
            .or_else(|| {
                same_generation
                    .filter(|_| failures > 0)
                    .and_then(|row| row.get::<Option<DateTime<Utc>>, _>("offline_since"))
            })
            .unwrap_or(checked_at)
    });
    let now = Utc::now();
    let (snapshot, snapshot_expiry) = if online || was_down {
        (None, None)
    } else if failures == 0 {
        (
            Some(crate::incident_evidence::capture(
                result,
                headers,
                checked_at,
                config_revision,
            )),
            Some(now + crate::incident_evidence::RETENTION),
        )
    } else if let Some(row) = same_generation {
        let expiry = row
            .get::<Option<DateTime<Utc>>, _>("first_failure_evidence_expires_at")
            .filter(|expiry| *expiry > now);
        (
            expiry.and_then(|_| row.get("first_failure_evidence")),
            expiry,
        )
    } else {
        (None, None)
    };
    let classification =
        (!online && is_down).then(|| crate::incident_severity::classify(result, default_severity));
    if let Some(classification) = classification.as_ref().filter(|_| !was_down) {
        let incident_id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO monitor_incidents(incident_id,domain_id,domain,opening_generation,opening_seq,
                opened_at,trigger_reason,severity,first_failed_at,first_failure_evidence,first_failure_evidence_expires_at,
                failure_kind,opening_service_type,opening_failure_kind)
             VALUES($1,$2,$3,$4,$5,$6,'HTTP unavailable',$7,$8,$9,$10,$11,$12,$11)",
        )
        .bind(incident_id).bind(domain_id).bind(domain).bind(generation).bind(seq).bind(checked_at)
        .bind(classification.severity).bind(first_failed_at).bind(&snapshot).bind(snapshot_expiry)
        .bind(classification.kind)
        .bind(service_type)
        .execute(&mut **tx).await.map_err(ApiError::storage_from)?;
        incidents.push((incident_id, true));
        transition = Some(("offline", classification.severity, incident_id));
    } else if let Some(incident) = open_incident {
        let incident_id = incident.incident_id;
        if let Some(classification) = classification
            && (incident.severity != classification.severity
                || incident.failure_kind.as_deref() != Some(classification.kind))
        {
            sqlx::query(
                "UPDATE monitor_incidents SET severity=$2,failure_kind=$3 WHERE incident_id=$1",
            )
            .bind(incident_id)
            .bind(classification.severity)
            .bind(classification.kind)
            .execute(&mut **tx)
            .await
            .map_err(ApiError::storage_from)?;
            if incident.severity != classification.severity {
                sqlx::query(
                    "INSERT INTO monitor_incident_severity_changes(incident_id,observed_at,generation,
                        observation_seq,previous_severity,severity,failure_kind,domain_criticality)
                     VALUES($1,$2,$3,$4,$5,$6,$7,$8)",
                )
                .bind(incident_id).bind(checked_at).bind(generation).bind(seq).bind(incident.severity)
                .bind(classification.severity).bind(classification.kind).bind(domain_criticality)
                .execute(&mut **tx).await.map_err(ApiError::storage_from)?;
            }
        }
        if recovered {
            sqlx::query(
                "UPDATE monitor_incidents SET resolved=true,resolved_at=$2,closing_generation=$3,
                    closing_seq=$4,recovery_successes=0,recovery_generation=NULL WHERE incident_id=$1",
            )
            .bind(incident_id).bind(checked_at).bind(generation).bind(seq)
            .execute(&mut **tx).await.map_err(ApiError::storage_from)?;
            crate::incident_reminders::cancel_pending(tx, incident_id).await?;
            incidents.push((incident_id, false));
            transition = Some(("recovery", "info", incident_id));
        } else if online || incident.recovery_successes > 0 {
            sqlx::query(
                "UPDATE monitor_incidents SET recovery_successes=$2,recovery_generation=$3
                 WHERE incident_id=$1",
            )
            .bind(incident_id)
            .bind(recovery_successes)
            .bind(online.then_some(generation))
            .execute(&mut **tx)
            .await
            .map_err(ApiError::storage_from)?;
        }
    }
    sqlx::query(
        "INSERT INTO alert_state(domain,domain_id,generation,last_applied_seq,last_status,consecutive_failures,
            alerted_offline,offline_since,first_failure_evidence,first_failure_evidence_expires_at)
         VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)
         ON CONFLICT(domain) DO UPDATE SET domain_id=EXCLUDED.domain_id,generation=EXCLUDED.generation,
            last_applied_seq=EXCLUDED.last_applied_seq,last_status=EXCLUDED.last_status,
            consecutive_failures=EXCLUDED.consecutive_failures,alerted_offline=EXCLUDED.alerted_offline,
            offline_since=EXCLUDED.offline_since,first_failure_evidence=EXCLUDED.first_failure_evidence,
            first_failure_evidence_expires_at=EXCLUDED.first_failure_evidence_expires_at,
            alert_revision=alert_state.alert_revision+1
         WHERE alert_state.last_applied_seq<EXCLUDED.last_applied_seq OR alert_state.generation<>EXCLUDED.generation",
    )
    .bind(domain).bind(domain_id).bind(generation).bind(seq).bind(observed_status.or(prior_status.as_deref())).bind(count).bind(is_down)
    .bind(first_failed_at).bind(snapshot.as_ref().filter(|_| !is_down)).bind(snapshot_expiry.filter(|_| !is_down))
    .execute(&mut **tx).await.map_err(ApiError::storage_from)?;
    sqlx::query(
        "UPDATE alert_state SET status_change_count=$2,flap_window_start=$3,is_flapping=$4,
            flap_transition_times=$5 WHERE domain=$1",
    )
    .bind(domain)
    .bind(flap.transitions.len() as i32)
    .bind(flap.transitions.first().copied())
    .bind(flapping)
    .bind(&flap.transitions)
    .execute(&mut **tx)
    .await
    .map_err(ApiError::storage_from)?;
    if !muted && !maintenance {
        if let Some((kind, severity, incident_id)) = transition {
            let paired_recovery = kind == "recovery"
                && suppress_individual
                && opening_alert_queued(tx, incident_id).await?;
            if !suppress_individual || paired_recovery {
                enqueue_transition(
                    tx,
                    AlertTransition {
                        domain,
                        domain_id,
                        generation,
                        seq,
                        job_id,
                        kind,
                        severity,
                        incident_id: Some(incident_id),
                        checked_at,
                    },
                    if kind == "recovery" {
                        0
                    } else {
                        offline_cooldown
                    },
                )
                .await?;
            }
        }
        if flapping
            && observed_status.is_some()
            && flap_enabled
            && enqueue_transition(
                tx,
                AlertTransition {
                    domain,
                    domain_id,
                    generation,
                    seq,
                    job_id,
                    kind: "flapping",
                    severity: "high",
                    incident_id: None,
                    checked_at,
                },
                flap_cooldown,
            )
            .await?
        {
            sqlx::query("UPDATE alert_state SET flap_last_alert_at=$2 WHERE domain=$1")
                .bind(domain)
                .bind(checked_at)
                .execute(&mut **tx)
                .await
                .map_err(ApiError::storage_from)?;
        }
    }
    if recovered {
        sqlx::query(
            "UPDATE alert_state SET recovered_at=$2,muted_until_resolved=false WHERE domain=$1",
        )
        .bind(domain)
        .bind(checked_at)
        .execute(&mut **tx)
        .await
        .map_err(ApiError::storage_from)?;
    }
    apply_latency(
        tx,
        domain,
        domain_id,
        generation,
        seq,
        job_id,
        result,
        !muted && !maintenance,
    )
    .await?;
    if let Some(days) = result["ssl"]["days_remaining"].as_i64() {
        sqlx::query("UPDATE alert_state SET last_days_remain=$2,last_ssl_grade=$3 WHERE domain=$1")
            .bind(domain)
            .bind(days as i32)
            .bind(result["ssl"]["grade"].as_str())
            .execute(&mut **tx)
            .await
            .map_err(ApiError::storage_from)?;
    }
    Ok(incidents)
}

#[allow(clippy::too_many_arguments)]
async fn apply_latency(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    domain: &str,
    domain_id: Uuid,
    generation: i64,
    seq: i64,
    job_id: Uuid,
    result: &Value,
    enabled: bool,
) -> Result<(), ApiError> {
    let at = DateTime::parse_from_rfc3339(
        result["checked_at"]
            .as_str()
            .ok_or_else(ApiError::storage)?,
    )
    .map_err(|_| ApiError::storage())?
    .with_timezone(&Utc);
    let cfg:Value=sqlx::query_scalar("SELECT COALESCE(jsonb_object_agg(key,value::jsonb),'{}') FROM app_config WHERE key LIKE 'latency_%'").fetch_one(&mut **tx).await.map_err(ApiError::storage_from)?;
    let row =
        sqlx::query("SELECT consecutive_anomalies,recovered_at FROM alert_state WHERE domain=$1")
            .bind(domain)
            .fetch_one(&mut **tx)
            .await
            .map_err(ApiError::storage_from)?;
    let grace = cfg["latency_recovery_grace_mins"].as_i64().unwrap_or(5);
    let in_grace = row
        .get::<Option<DateTime<Utc>>, _>("recovered_at")
        .is_some_and(|r| at.signed_duration_since(r).num_seconds() < grace * 60);
    let mut anomaly = false;
    if result["http"]["online"] == true
        && !in_grace
        && let Some(value) = result["http"]["latency_ms"].as_f64()
    {
        anomaly = if let Some(exceeded) = result["http"]["latency_threshold_exceeded"].as_bool() {
            exceeded
        } else {
            let window = cfg["latency_baseline_window"]
                .as_i64()
                .unwrap_or(10)
                .clamp(3, 1000);
            let baseline:Vec<f64>=sqlx::query_scalar("SELECT http_latency_ms FROM check_history WHERE domain_id=$1 AND generation=$2 AND observation_seq<$3 AND http_online=true AND http_latency_ms IS NOT NULL ORDER BY observation_seq DESC LIMIT $4")
                .bind(domain_id).bind(generation).bind(seq).bind(window)
                .fetch_all(&mut **tx).await.map_err(ApiError::storage_from)?;
            latency_anomaly(value, &baseline, window as usize, &cfg)
        };
    }
    let consecutive = if anomaly {
        row.get::<Option<i32>, _>("consecutive_anomalies")
            .unwrap_or(0)
            .saturating_add(1)
    } else {
        0
    };
    let queued = if enabled
        && anomaly
        && i64::from(consecutive) >= cfg["latency_anomaly_consecutive"].as_i64().unwrap_or(2)
    {
        enqueue_transition(
            tx,
            AlertTransition {
                domain,
                domain_id,
                generation,
                seq,
                job_id,
                kind: "latency",
                incident_id: None,
                severity: cfg["latency_anomaly_severity"].as_str().unwrap_or("info"),
                checked_at: at,
            },
            cooldown_minutes(&cfg, "latency_alert_cooldown_mins", 15),
        )
        .await?
    } else {
        false
    };
    sqlx::query("UPDATE alert_state SET consecutive_anomalies=$2,latency_spike_last_at=CASE WHEN $3 THEN $4 ELSE latency_spike_last_at END WHERE domain=$1").bind(domain).bind(consecutive).bind(queued).bind(at).execute(&mut **tx).await.map_err(ApiError::storage_from)?;
    Ok(())
}
fn latency_anomaly(value: f64, samples: &[f64], window: usize, cfg: &Value) -> bool {
    crate::latency_anomaly::evaluate(value, samples, window, cfg)
        .is_some_and(|decision| decision.triggered)
}
#[cfg(test)]
mod latency_tests {
    use super::*;
    #[test]
    fn robust_latency_policy() {
        let cfg = json!({});
        assert!(!latency_anomaly(500.0, &[100.0, 101.0], 10, &cfg));
        assert!(!latency_anomaly(140.0, &[90.0, 100.0, 110.0], 3, &cfg));
        assert!(latency_anomaly(500.0, &[90.0, 100.0, 110.0], 3, &cfg));
        assert!(latency_anomaly(500.0, &[100.0; 5], 10, &cfg));
        assert!(!latency_anomaly(300.0, &[100.0; 5], 10, &cfg));
        assert!(!latency_anomaly(50.0, &[90.0, 100.0, 110.0], 3, &cfg));
    }
}

struct AlertTransition<'a> {
    domain: &'a str,
    domain_id: Uuid,
    generation: i64,
    seq: i64,
    job_id: Uuid,
    kind: &'a str,
    incident_id: Option<Uuid>,
    severity: &'a str,
    checked_at: DateTime<Utc>,
}
fn cooldown_minutes(config: &Value, key: &str, default: i64) -> i32 {
    config[key].as_i64().unwrap_or(default).clamp(0, 10_000) as i32
}

async fn opening_alert_queued(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    incident_id: Uuid,
) -> Result<bool, ApiError> {
    sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM monitor_incidents i JOIN alert_outbox o
            ON o.domain_id=i.domain_id AND o.generation=i.opening_generation AND o.source_seq=i.opening_seq
         WHERE i.incident_id=$1 AND o.event_type='offline' AND NOT o.import_hold)",
    )
    .bind(incident_id).fetch_one(&mut **tx).await.map_err(ApiError::storage_from)
}

async fn enqueue_transition(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    event: AlertTransition<'_>,
    cooldown: i32,
) -> Result<bool, ApiError> {
    let AlertTransition {
        domain,
        domain_id,
        generation,
        seq,
        job_id,
        kind,
        severity,
        incident_id,
        checked_at,
    } = event;
    let event_key = match incident_id {
        Some(id) => format!("incident:{id}:{kind}"),
        None => format!("{domain_id}:{generation}:{kind}:{seq}"),
    };
    let payload = format!("{domain} {kind}");
    // The monitoring commit already holds the domain lock, so the check and insert serialize per domain.
    let inserted = sqlx::query(
        "INSERT INTO alert_outbox(event_id,event_key,domain_id,generation,source_job_id,source_seq,
             domain,payload,severity,event_type,status,next_attempt_at,source_observed_at,transition_incident_id)
         SELECT $1,$2,$3,$4,$5,$6,$7,$8,$9,$10,'pending',
             CASE WHEN $10='offline' AND EXISTS (
                 SELECT 1 FROM app_config WHERE key='incident_link_base_url' AND value::jsonb<>'\"\"'::jsonb
             ) THEN $11::timestamptz+make_interval(secs=>$14::integer) ELSE $11 END,$11,$13
         WHERE $12::integer=0 OR NOT EXISTS (
             SELECT 1 FROM alert_outbox WHERE domain_id=$3 AND event_type=$10 AND NOT import_hold
                AND source_observed_at>$11::timestamptz-make_interval(mins=>$12)
         )
         ON CONFLICT(event_key) WHERE event_key IS NOT NULL DO NOTHING",
    )
    .bind(Uuid::new_v4())
    .bind(event_key)
    .bind(domain_id)
    .bind(generation)
    .bind(job_id)
    .bind(seq)
    .bind(domain)
    .bind(payload)
    .bind(severity)
    .bind(kind)
    .bind(checked_at)
    .bind(cooldown)
    .bind(incident_id)
    .bind(crate::incident_alert_group::WINDOW_SECONDS)
    .execute(&mut **tx)
    .await
    .map_err(ApiError::storage_from)?;
    Ok(inserted.rows_affected() == 1)
}

fn legacy(row: Value) -> Value {
    if row["result_json"].is_object() {
        let mut result = row["result_json"].clone();
        crate::redaction::evidence(&mut result);
        return result;
    }
    let mut result = json!({"domain":row["domain"],"checked_at":row["checked_at"],"http":null,"ssl":null,"error":null,"monitoring_paused":false,"origin":"legacy_import","stale":true});
    if let Some(timestamp) = row["checked_at"]
        .as_str()
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
    {
        result["checked_at"] = json!(
            timestamp
                .with_timezone(&Utc)
                .to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true)
        );
    }
    if !row["http_online"].is_null() {
        result["http"] = json!({"online":row["http_online"],"status_code":row["http_status_code"],"status_text":null,"latency_ms":row["http_latency_ms"],"resolved_ip":null,"http_version":row["http_version"],"server":row["http_server"],"content_type":row["http_content_type"],"response_size_bytes":row["http_response_size"],"redirect_count":row["http_redirect_count"].as_i64().unwrap_or(0),"redirect_chain":[],"final_url":row["http_final_url"],"headers":{},"note":row["http_note"],"error":row["http_error"]});
    }
    if !row["ssl_valid"].is_null() {
        result["ssl"] = json!({"valid":row["ssl_valid"],"subject":row["ssl_subject"],"issuer":row["ssl_issuer"],"issuer_detail":{},"subject_detail":{},"expiry_date":row["ssl_expiry_date"],"issued_date":row["ssl_issued_date"],"days_remaining":row["ssl_days_remaining"],"tls_version":row["ssl_tls_version"],"cipher_suite":row["ssl_cipher_suite"],"cipher_bits":null,"san_domains":[],"wildcard":row["ssl_wildcard"].as_bool().unwrap_or(false),"grade":row["ssl_grade"],"serial_number":null,"self_signed":row["ssl_self_signed"].as_bool().unwrap_or(false),"verified":row["ssl_verified"],"note":row["ssl_note"],"error":row["ssl_error"]});
    }
    crate::redaction::evidence(&mut result);
    result
}
fn history_view(row: Value) -> Value {
    let id = row["id"].clone();
    let generation = row["generation"].clone();
    let mut result = legacy(row);
    result["id"] = id;
    result["generation"] = generation;
    result
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Filter {
    domain: Option<String>,
    limit: Option<i64>,
    offset: Option<i64>,
    #[serde(default)]
    with_total: bool,
    job_id: Option<Uuid>,
}
fn history_filters<'args>(
    query: &mut QueryBuilder<'args, Postgres>,
    domain: Option<&'args str>,
    job_id: Option<Uuid>,
) {
    if let Some(domain) = domain {
        query.push(" WHERE domain=").push_bind(domain);
    }
    if let Some(job_id) = job_id {
        query.push(if domain.is_some() {
            " AND job_id="
        } else {
            " WHERE job_id="
        });
        query.push_bind(job_id);
    }
}

async fn history(
    State(state): State<AppState>,
    _: Principal,
    q: Result<Query<Filter>, axum::extract::rejection::QueryRejection>,
) -> Result<Json<Value>, ApiError> {
    let Query(q) = q.map_err(|_| ApiError::validation())?;
    let limit = q.limit.unwrap_or(100);
    let offset = q.offset.unwrap_or(0);
    if !(1..=1000).contains(&limit) || !(0..=100000).contains(&offset) {
        return Err(ApiError::validation());
    }

    let domain = q.domain.as_deref().map(canonicalize).transpose()?;
    let mut tx = state.pool.begin().await.map_err(ApiError::storage_from)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *tx)
        .await
        .map_err(ApiError::storage_from)?;
    // Separate bound statement shapes let generic plans use the domain and job indexes.
    let mut page = QueryBuilder::new("SELECT to_jsonb(h) FROM check_history h");
    history_filters(&mut page, domain.as_deref(), q.job_id);
    page.push(" ORDER BY checked_at DESC,id DESC LIMIT ")
        .push_bind(limit + 1)
        .push(" OFFSET ")
        .push_bind(offset);
    let mut rows = page
        .build_query_scalar::<Value>()
        .fetch_all(&mut *tx)
        .await
        .map_err(ApiError::storage_from)?;
    let more = rows.len() > limit as usize;
    rows.truncate(limit as usize);
    let total: Option<i64> = if q.with_total {
        let mut count = QueryBuilder::new("SELECT count(*) FROM check_history");
        history_filters(&mut count, domain.as_deref(), q.job_id);
        Some(
            count
                .build_query_scalar()
                .fetch_one(&mut *tx)
                .await
                .map_err(ApiError::storage_from)?,
        )
    } else {
        None
    };
    tx.commit().await.map_err(ApiError::storage_from)?;
    Ok(Json(
        json!({"total":total,"has_more":more,"limit":limit,"offset":offset,"results":rows.into_iter().map(history_view).collect::<Vec<_>>()}),
    ))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StatsFilter {
    domain: Option<String>,
}
fn round(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}
async fn stats(
    State(state): State<AppState>,
    _: Principal,
    q: Result<Query<StatsFilter>, axum::extract::rejection::QueryRejection>,
) -> Result<Json<Value>, ApiError> {
    let Query(q) = q.map_err(|_| ApiError::validation())?;
    let domain = q.domain.as_deref().map(canonicalize).transpose()?;
    let row=sqlx::query("SELECT count(*) AS total,count(*) FILTER(WHERE http_online IS TRUE) AS online,avg(http_latency_ms) AS latency FROM check_history WHERE ($1::text IS NULL OR domain=$1)").bind(domain).fetch_one(&state.pool).await.map_err(ApiError::storage_from)?;
    let total: i64 = row.get("total");
    let online: i64 = row.get("online");
    let latency: Option<f64> = row.get("latency");
    Ok(Json(
        json!({"total":total,"online":online,"offline":total-online,"avg_latency":latency.map(round),"uptime_pct":if total>0 {Some(round(online as f64/total as f64*100.0))}else{None}}),
    ))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DailyFilter {
    domain: String,
    year: Option<i32>,
}
async fn daily(
    State(state): State<AppState>,
    _: Principal,
    q: Result<Query<DailyFilter>, axum::extract::rejection::QueryRejection>,
) -> Result<Json<Value>, ApiError> {
    let Query(q) = q.map_err(|_| ApiError::validation())?;
    let domain = canonicalize(&q.domain)?;
    let year = q.year.unwrap_or_else(|| Utc::now().year());
    if !(1970..=9998).contains(&year) {
        return Err(ApiError::validation());
    }
    let start = chrono_tz::Asia::Jakarta
        .with_ymd_and_hms(year, 1, 1, 0, 0, 0)
        .single()
        .unwrap()
        .with_timezone(&Utc);
    let end = chrono_tz::Asia::Jakarta
        .with_ymd_and_hms(year + 1, 1, 1, 0, 0, 0)
        .single()
        .unwrap()
        .with_timezone(&Utc);
    let rows=sqlx::query("SELECT (checked_at AT TIME ZONE 'Asia/Jakarta')::date AS day,count(*) AS total,count(*) FILTER(WHERE http_online IS TRUE) AS online,avg(http_latency_ms) AS latency FROM check_history WHERE domain=$1 AND checked_at >=$2 AND checked_at <$3 GROUP BY day ORDER BY day LIMIT 366").bind(&domain).bind(start).bind(end).fetch_all(&state.pool).await.map_err(ApiError::storage_from)?;
    let days:Vec<Value>=rows.into_iter().map(|r|{let total:i64=r.get("total");let online:i64=r.get("online");let latency:Option<f64>=r.get("latency");json!({"date":r.get::<NaiveDate,_>("day").to_string(),"total":total,"online":online,"offline":total-online,"uptime_pct":round(online as f64/total as f64*100.0),"avg_latency_ms":round(latency.unwrap_or(0.0))})}).collect();
    Ok(Json(json!({"domain":domain,"year":year,"days":days})))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LatencyTrendFilter {
    domain: String,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
}

async fn latency_trend(
    State(state): State<AppState>,
    _: Principal,
    q: Result<Query<LatencyTrendFilter>, axum::extract::rejection::QueryRejection>,
) -> Result<Json<Value>, ApiError> {
    let Query(q) = q.map_err(|_| ApiError::validation())?;
    let domain = canonicalize(&q.domain)?;
    if q.start >= q.end || !(1970..=9998).contains(&q.start.year()) || q.end.year() > 9998 {
        return Err(ApiError::validation());
    }
    let duration = q.end - q.start;
    if duration <= chrono::Duration::hours(1) {
        let points = sqlx::query_scalar::<_, Value>(
            r#"
            SELECT jsonb_build_object(
                'ts', checked_at,
                'latency_ms', latency_ms,
                'sample_count', CASE WHEN latency_ms IS NULL THEN 0 ELSE 1 END
            )
            FROM (
                SELECT id, checked_at,
                       CASE WHEN http_latency_ms >= 0
                                  AND http_latency_ms < 'Infinity'::double precision
                            THEN http_latency_ms END AS latency_ms
                FROM check_history
                WHERE domain = $1 AND checked_at >= $2 AND checked_at <= $3
            ) AS observations
            ORDER BY checked_at, id
            "#,
        )
        .bind(&domain)
        .bind(q.start)
        .bind(q.end)
        .fetch_all(&state.pool)
        .await
        .map_err(ApiError::storage_from)?;
        return Ok(Json(
            json!({"points": points, "resolution": "raw", "bucket_minutes": null}),
        ));
    }

    let minutes = duration.num_minutes();
    let adaptive = duration <= chrono::Duration::hours(24);
    let calendar_months = (90 * 1440..=730 * 1440).contains(&minutes);
    let bucket_minutes = if adaptive {
        // Use all check timestamps so failed checks do not inflate the observed cadence.
        let median_gap: Option<f64> = sqlx::query_scalar(
            r#"
            SELECT percentile_cont(0.5) WITHIN GROUP (ORDER BY gap_minutes)
            FROM (
                SELECT extract(epoch FROM checked_at - lag(checked_at) OVER (ORDER BY checked_at))
                       ::double precision / 60 AS gap_minutes
                FROM (
                    SELECT DISTINCT checked_at FROM check_history
                    WHERE domain = $1 AND checked_at >= $2 AND checked_at <= $3
                ) AS checks
            ) AS gaps
            "#,
        )
        .bind(&domain)
        .bind(q.start)
        .bind(q.end)
        .fetch_one(&state.pool)
        .await
        .map_err(ApiError::storage_from)?;
        let cadence = median_gap.unwrap_or(60.0);
        [5, 10, 15, 30, 60]
            .into_iter()
            .find(|step| cadence <= *step as f64)
            .unwrap_or(60)
    } else {
        match minutes {
            0..=4320 => 60,
            4321..=129600 => 1440,
            _ => ((minutes + 1440 * 120 - 1) / (1440 * 120)) * 1440,
        }
    };
    let points = sqlx::query_scalar::<_, Value>(
        r#"
        WITH bounds AS (
            SELECT $2::timestamptz AT TIME ZONE 'Asia/Jakarta' AS start_at,
                   $3::timestamptz AT TIME ZONE 'Asia/Jakarta' AS end_at,
                   CASE WHEN $4 THEN interval '1 month'
                        ELSE make_interval(mins => $5) END AS step
        ), bins AS (
            SELECT *, CASE WHEN $6 THEN date_trunc('day', start_at)
                           ELSE start_at END AS origin
            FROM bounds
        ), samples AS (
            SELECT CASE WHEN $4 THEN date_trunc('month', checked_at AT TIME ZONE 'Asia/Jakarta')
                        ELSE date_bin(step, checked_at AT TIME ZONE 'Asia/Jakarta', origin)
                   END AS bucket,
                   avg(http_latency_ms) AS latency_ms,
                   count(http_latency_ms) AS sample_count
            FROM check_history CROSS JOIN bins
            WHERE domain = $1 AND checked_at >= $2 AND checked_at <= $3
              AND http_latency_ms >= 0
              AND http_latency_ms < 'Infinity'::double precision
            GROUP BY 1
        )
        SELECT jsonb_build_object(
            'ts', greatest(start_at, buckets.bucket) AT TIME ZONE 'Asia/Jakarta',
            'latency_ms', samples.latency_ms,
            'sample_count', coalesce(samples.sample_count, 0)
        )
        FROM bins
        CROSS JOIN LATERAL generate_series(
            CASE WHEN $4 THEN date_trunc('month', start_at)
                 ELSE date_bin(step, start_at, origin) END,
            end_at, step
        ) AS buckets(bucket)
        LEFT JOIN samples ON samples.bucket = buckets.bucket
        ORDER BY buckets.bucket
        "#,
    )
    .bind(domain)
    .bind(q.start)
    .bind(q.end)
    .bind(calendar_months)
    .bind(bucket_minutes as i32)
    .bind(adaptive)
    .fetch_all(&state.pool)
    .await
    .map_err(ApiError::storage_from)?;
    Ok(Json(json!({
        "points": points,
        "resolution": if calendar_months { "month" } else { "bucket" },
        "bucket_minutes": if calendar_months { None } else { Some(bucket_minutes) }
    })))
}

#[derive(Deserialize)]
struct GlobalTrendFilter {
    year: i32,
    month: Option<u32>,
}

async fn global_trend(
    State(state): State<AppState>,
    _: Principal,
    q: Result<Query<GlobalTrendFilter>, axum::extract::rejection::QueryRejection>,
) -> Result<Json<Value>, ApiError> {
    let Query(q) = q.map_err(|_| ApiError::validation())?;
    if !(1970..=9998).contains(&q.year) {
        return Err(ApiError::validation());
    }
    let start = chrono_tz::Asia::Jakarta
        .with_ymd_and_hms(q.year, q.month.unwrap_or(1), 1, 0, 0, 0)
        .single()
        .ok_or_else(ApiError::validation)?;
    let (next_year, next_month) = match q.month {
        None | Some(12) => (q.year + 1, 1),
        Some(month) => (q.year, month + 1),
    };
    let end = chrono_tz::Asia::Jakarta
        .with_ymd_and_hms(next_year, next_month, 1, 0, 0, 0)
        .single()
        .ok_or_else(ApiError::validation)?;

    let rows = sqlx::query(
        "SELECT (h.checked_at AT TIME ZONE 'Asia/Jakarta')::date AS day,
                count(*) AS samples,
                count(*) FILTER (WHERE h.http_online IS TRUE) AS online
         FROM check_history h
         WHERE h.checked_at >= $1 AND h.checked_at < $2
           AND h.http_online IS NOT NULL
           AND EXISTS (
               SELECT 1 FROM monitored_domains d
               WHERE d.retired_at IS NULL AND d.managed AND d.domain = h.domain
                 AND (h.domain_id IS NULL OR h.domain_id = d.domain_id)
           )
         GROUP BY day ORDER BY day",
    )
    .bind(start.with_timezone(&Utc))
    .bind(end.with_timezone(&Utc))
    .fetch_all(&state.pool)
    .await
    .map_err(ApiError::storage_from)?;

    let days: Vec<Value> = rows
        .into_iter()
        .map(|row| {
            json!({
                "date": row.get::<NaiveDate, _>("day").to_string(),
                "samples": row.get::<i64, _>("samples"),
                "online": row.get::<i64, _>("online"),
            })
        })
        .collect();
    Ok(Json(
        json!({ "year": q.year, "month": q.month, "days": days }),
    ))
}

async fn latest<'e, E>(
    executor: E,
    domains: Option<Vec<String>>,
    include_latency: bool,
) -> Result<Vec<Value>, ApiError>
where
    E: sqlx::PgExecutor<'e>,
{
    let mut query = QueryBuilder::new(
        "SELECT d.domain,d.in_use,d.generation,l.generation AS result_generation,",
    );
    if include_latency {
        // Keep missing measurements in their original positions. The identity/time
        // index bounds each lookup, including on incremental result updates.
        query.push(
            "ARRAY(
                SELECT jsonb_build_array(
                    floor(extract(epoch FROM c.checked_at)*1000)::bigint,
                    CASE WHEN c.http_latency_ms >= 0 AND c.http_latency_ms < 'Infinity'::float8
                         THEN c.http_latency_ms END)
                FROM check_history c
                WHERE c.domain_id=d.domain_id AND c.generation=d.generation
                  AND c.checked_at BETWEEN statement_timestamp()-interval '24 hours' AND statement_timestamp()
                ORDER BY c.checked_at DESC,c.id DESC LIMIT 16
             ) AS latency_samples,",
        );
    }
    query.push(
        "
                COALESCE(l.result_json,h.row) AS result,
                (SELECT CASE WHEN s.result_json->>'completeness'='partial' THEN 'partial'
                             WHEN s.result_json->>'completeness'='complete'
                                  AND s.overall_grade IN ('A','B','C') THEN s.overall_grade END
                 FROM security_scans s WHERE s.domain=d.domain
                 ORDER BY s.scanned_at DESC,s.id DESC LIMIT 1) AS security_grade,
                COALESCE(a.is_flapping,false) AS flapping,
                COALESCE(a.consecutive_anomalies,0)>0 AS latency_anomaly
         FROM monitored_domains d LEFT JOIN monitor_latest_results l ON l.domain_id=d.domain_id
         LEFT JOIN alert_state a ON a.domain=d.domain AND a.domain_id=d.domain_id AND a.generation=d.generation
         LEFT JOIN LATERAL (SELECT to_jsonb(h) AS row FROM check_history h
             WHERE l.domain_id IS NULL AND h.domain=d.domain AND h.result_json IS NULL
             ORDER BY h.checked_at DESC,h.id DESC LIMIT 1) h ON true
         WHERE d.retired_at IS NULL AND d.managed",
    );
    if let Some(domains) = domains {
        query
            .push(" AND d.domain=ANY(")
            .push_bind(domains)
            .push(")");
    }
    let rows = query
        .push(" ORDER BY d.domain LIMIT 1001")
        .build()
        .fetch_all(executor)
        .await
        .map_err(ApiError::storage_from)?;
    if rows.len() > 1000 {
        return Err(ApiError::conflict(
            "RESULT_SET_TOO_LARGE",
            "Domain list exceeds the configured response limit",
        ));
    }
    Ok(rows
        .into_iter()
        .map(|row| {
            let domain: String = row.get("domain");
            let paused: bool = !row.get::<bool, _>("in_use");
            let raw: Option<Value> = row.get("result");
            let result_generation: Option<i64> = row.get("result_generation");
            let mut result = match raw {
                Some(raw) if result_generation.is_some() => raw,
                Some(raw) => legacy(raw),
                None => {
                    json!({"domain":domain,"checked_at":null,"http":null,"ssl":null,"error":null})
                }
            };
            crate::redaction::evidence(&mut result);
            result["domain"] = json!(domain);
            if include_latency {
                let samples: Vec<Value> = row.get("latency_samples");
                result["latency_samples"] = Value::Array(samples);
            }
            result["security_grade"] = json!(row.get::<Option<String>, _>("security_grade"));
            result["monitoring_paused"] = json!(paused);
            result["flapping"] = json!(row.get::<bool, _>("flapping"));
            result["latency_anomaly"] = json!(row.get::<bool, _>("latency_anomaly"));
            result["stale"] =
                json!(paused || result_generation != Some(row.get::<i64, _>("generation")));
            result
        })
        .collect())
}
async fn results(State(state): State<AppState>, _: Principal) -> Result<Json<Value>, ApiError> {
    let results = latest(&state.pool, None, false).await?;
    Ok(Json(json!({"total":results.len(),"results":results})))
}
#[cfg(test)]
#[test]
fn health_inputs_survive_the_summary_without_copying_content() {
    let summary = summarize_result(json!({
        "flapping":true,"latency_anomaly":false,"security_grade":"partial",
        "http":{"online":false,"status_code":200,"title_validation":"mismatch","body":"fixture"}
    }));
    assert_eq!(summary["security_grade"], "partial");
    assert_eq!(summary["flapping"], true);
    assert_eq!(summary["latency_anomaly"], false);
    assert_eq!(summary["http"]["title_validation"], "mismatch");
    assert!(summary["http"].get("body").is_none());
}

fn summarize_result(r: Value) -> Value {
    json!({
        "domain":r["domain"], "checked_at":r["checked_at"],
        "latency_samples":r["latency_samples"],
        "monitoring_paused":r["monitoring_paused"], "stale":r["stale"], "error":r["error"],
        "security_grade":r["security_grade"],
        "flapping":r["flapping"], "latency_anomaly":r["latency_anomaly"],
        "ssl_certificate_change":r["ssl_certificate_change"].as_object().map(|change| {
            json!({"observed_at":change.get("observed_at"), "identity":change.get("identity"),
                   "issuer":change.get("issuer"), "validity":change.get("validity")})
        }),
        "http":if r["http"].is_null() { Value::Null } else {
            json!({"online":r["http"]["online"], "status_code":r["http"]["status_code"],
                   "latency_ms":r["http"]["latency_ms"], "resolved_ip":r["http"]["resolved_ip"],
                   "status_mismatch":r["http"]["status_mismatch"], "error":r["http"]["error"],
                   "keyword_validation":r["http"]["keyword_validation"],
                   "forbidden_keyword_validation":r["http"]["forbidden_keyword_validation"],
                   "title_validation":r["http"]["title_validation"],
                   "final_url_validation":r["http"]["final_url_validation"],
                   "required_endpoint_failed":r["http"]["required_endpoint_failed"],
                   "response_size_validation":r["http"]["response_size_validation"],
                   "latency_threshold_exceeded":r["http"]["latency_threshold_exceeded"]})
        },
        "ssl":if r["ssl"].is_null() { Value::Null } else {
            json!({"valid":r["ssl"]["valid"], "grade":r["ssl"]["grade"],
                   "days_remaining":r["ssl"]["days_remaining"], "issuer":r["ssl"]["issuer"],
                   "warn_days":r["ssl"]["warn_days"], "critical_days":r["ssl"]["critical_days"]})
        }
    })
}

#[derive(Deserialize)]
struct SummaryQuery {
    since: Option<String>,
}

const MAX_RESULT_DELTA: usize = 1000;

fn result_revision(cursor: &str, epoch: Uuid) -> Option<i64> {
    if cursor.len() > 64 {
        return None;
    }
    let (scope, revision) = cursor.split_once(':')?;
    if Uuid::parse_str(scope).ok()? != epoch {
        return None;
    }
    revision.parse::<i64>().ok().filter(|value| *value >= 0)
}

async fn read_result_revision(conn: &mut sqlx::PgConnection) -> Result<(i64, i64), ApiError> {
    sqlx::query_as("SELECT revision,min_revision FROM monitor_result_revision WHERE singleton")
        .fetch_one(conn)
        .await
        .map_err(ApiError::storage_from)
}

pub(crate) struct ResultEvents {
    revision: watch::Sender<Option<(i64, i64)>>,
    connections: std::sync::Arc<Semaphore>,
}

impl ResultEvents {
    pub(crate) fn new() -> Self {
        Self {
            revision: watch::channel(None).0,
            connections: std::sync::Arc::new(Semaphore::new(32)),
        }
    }
}

/// Coalesce committed revisions for all clients with one short database read per tick.
pub async fn watch_result_revisions(state: AppState) {
    let sender = &state.result_events.revision;
    let mut interval = tokio::time::interval(Duration::from_secs(1));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            _ = state.cancel.cancelled() => break,
            _ = interval.tick() => {
                if sender.receiver_count() == 0 {
                    continue;
                }
                let revision = tokio::select! {
                    _ = state.cancel.cancelled() => break,
                    result = async {
                        let mut conn = state.pool.acquire().await.map_err(ApiError::storage_from)?;
                        read_result_revision(&mut conn).await
                    } => result.ok(),
                };
                sender.send_if_modified(|previous| {
                    let changed = *previous != revision;
                    *previous = revision;
                    changed
                });
            }
        }
    }
}

fn revision_event(epoch: Uuid, current: (i64, i64), since: Option<i64>) -> Event {
    let (revision, floor) = current;
    let kind = if since.is_some_and(|base| (floor..=revision).contains(&base)) {
        "revision"
    } else {
        "resync"
    };
    Event::default()
        .event(kind)
        .id(format!("{epoch}:{revision}"))
        .data("{}")
}

async fn result_events(
    State(state): State<AppState>,
    _: Principal,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let permit = state
        .result_events
        .connections
        .clone()
        .try_acquire_owned()
        .map_err(|_| {
            ApiError::new(
                StatusCode::TOO_MANY_REQUESTS,
                "RESULT_STREAM_LIMIT",
                "Result stream limit reached",
            )
        })?;
    let token = bearer_token(&headers)?.to_owned();
    let revisions = state.result_events.revision.subscribe();
    let initial = {
        let mut conn = state.pool.acquire().await.map_err(ApiError::storage_from)?;
        read_result_revision(&mut conn).await?
    };
    let since = headers
        .get("last-event-id")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| result_revision(value, state.instance_epoch));
    let first = revision_event(state.instance_epoch, initial, since);
    let cancel = state.cancel.clone();
    let heartbeat = tokio::time::interval_at(
        tokio::time::Instant::now() + Duration::from_secs(12),
        Duration::from_secs(12),
    );
    let events = futures_util::stream::unfold(
        (
            Some(first),
            initial,
            revisions,
            heartbeat,
            token,
            state.clone(),
            permit,
        ),
        |(first, mut previous, mut revisions, mut heartbeat, token, state, permit)| async move {
            let event = if let Some(first) = first {
                first
            } else {
                loop {
                    let current = tokio::select! {
                        biased;
                        _ = state.cancel.cancelled() => return None,
                        _ = heartbeat.tick() => None,
                        change = revisions.changed() => {
                            change.ok()?;
                            let revision = (*revisions.borrow_and_update())?;
                            if revision.0 <= previous.0 {
                                continue;
                            }
                            Some(revision)
                        }
                    };
                    tokio::select! {
                        _ = state.cancel.cancelled() => return None,
                        result = Principal::authenticate(&state, &token) => { result.ok()?; }
                    }
                    if let Some(current) = current {
                        let event = revision_event(state.instance_epoch, current, Some(previous.0));
                        previous = current;
                        break event;
                    }
                    break Event::default().comment("keepalive");
                }
            };
            Some((
                Ok::<_, Infallible>(event),
                (None, previous, revisions, heartbeat, token, state, permit),
            ))
        },
    );
    let stream = futures_util::StreamExt::take_until(events, cancel.cancelled_owned());
    Ok((
        [
            (header::CACHE_CONTROL, "no-store"),
            (header::HeaderName::from_static("x-accel-buffering"), "no"),
        ],
        Sse::new(stream),
    )
        .into_response())
}

async fn summary(
    State(state): State<AppState>,
    _: Principal,
    Query(query): Query<SummaryQuery>,
) -> Result<Json<Value>, ApiError> {
    let mut tx = state.pool.begin().await.map_err(ApiError::storage_from)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *tx)
        .await
        .map_err(ApiError::storage_from)?;
    let (revision, floor) = read_result_revision(&mut tx).await?;
    let cursor = format!("{}:{revision}", state.instance_epoch);
    if let Some(since) = query.since
        && let Some(base) = result_revision(&since, state.instance_epoch)
        && (floor..=revision).contains(&base)
    {
        let changed: Vec<String> = sqlx::query_scalar(
            "SELECT domain FROM monitor_result_changes WHERE revision > $1
             ORDER BY domain LIMIT $2",
        )
        .bind(base)
        .bind(MAX_RESULT_DELTA as i64 + 1)
        .fetch_all(&mut *tx)
        .await
        .map_err(ApiError::storage_from)?;
        if changed.len() <= MAX_RESULT_DELTA {
            let rows = if changed.is_empty() {
                Vec::new()
            } else {
                latest(&mut *tx, Some(changed.clone()), true).await?
            };
            let visible: std::collections::HashSet<&str> = rows
                .iter()
                .filter_map(|row| row["domain"].as_str())
                .collect();
            let removed: Vec<&str> = changed
                .iter()
                .map(String::as_str)
                .filter(|domain| !visible.contains(domain))
                .collect();
            let total: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM monitored_domains WHERE retired_at IS NULL AND managed",
            )
            .fetch_one(&mut *tx)
            .await
            .map_err(ApiError::storage_from)?;
            if total <= MAX_RESULT_DELTA as i64 {
                tx.commit().await.map_err(ApiError::storage_from)?;
                return Ok(Json(json!({
                    "mode":"delta", "revision":cursor, "base_revision":since, "total":total,
                    "results":rows.into_iter().map(summarize_result).collect::<Vec<_>>(),
                    "removed_domains":removed
                })));
            }
        }
    }
    let rows = latest(&mut *tx, None, true).await?;
    tx.commit().await.map_err(ApiError::storage_from)?;
    Ok(Json(json!({
        "mode":"full", "revision":cursor, "total":rows.len(),
        "results":rows.into_iter().map(summarize_result).collect::<Vec<_>>()
    })))
}

async fn detail(
    State(state): State<AppState>,
    _: Principal,
    Path(raw): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let domain = canonicalize(&raw)?;
    let result = latest(&state.pool, None, false)
        .await?
        .into_iter()
        .find(|r| r["domain"] == domain && !r["checked_at"].is_null())
        .ok_or_else(ApiError::not_found)?;
    Ok(Json(result))
}
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/history", get(history))
        .route("/history/stats", get(stats))
        .route("/history/daily-summary", get(daily))
        .route("/history/latency-trend", get(latency_trend))
        .route("/history/global-trend", get(global_trend))
        .route("/monitor/results", get(results))
        .route("/monitor/results/summary", get(summary))
        .route("/monitor/results/events", get(result_events))
        .route("/monitor/results/{domain}", get(detail))
        .route(
            "/monitor/results/{domain}/timeline",
            get(crate::domain_timeline::timeline),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn imported_rows_retain_metadata_without_inventing_tls_verification() {
        let result = history_view(
            json!({"id":42,"domain":"legacy.example","checked_at":"2026-01-01T07:00:00+07:00","http_online":true,"http_status_code":401,"http_latency_ms":123.0,"http_version":"HTTP/2","http_server":"legacy","http_content_type":"text/html","http_response_size":321,"http_redirect_count":2,"http_final_url":"https://legacy.example/","http_note":"legacy-note","http_error":null,"ssl_valid":false,"ssl_subject":"legacy.example","ssl_issuer":"legacyCA","ssl_expiry_date":"2026-01-02","ssl_issued_date":"2025-01-02","ssl_days_remaining":0,"ssl_tls_version":"TLSv1.2","ssl_cipher_suite":"ECDHE-RSA-AES128-GCM-SHA256","ssl_grade":"F","ssl_wildcard":false,"ssl_self_signed":false,"ssl_verified":null,"ssl_note":"unrecorded trust","ssl_error":null}),
        );
        assert_eq!(result["id"], 42);
        assert_eq!(result["checked_at"], "2026-01-01T00:00:00Z");
        assert_eq!(result["http"]["status_code"], 401);
        assert_eq!(result["http"]["response_size_bytes"], 321);
        assert_eq!(result["http"]["redirect_count"], 2);
        assert_eq!(result["http"]["headers"], json!({}));
        assert_eq!(result["ssl"]["verified"], Value::Null);
        assert_eq!(result["ssl"]["subject"], "legacy.example");
        assert_eq!(result["ssl"]["tls_version"], "TLSv1.2");
        assert_eq!(result["stale"], true);
    }
    #[tokio::test]
    #[ignore = "requires isolated phase3_ PostgreSQL database"]
    async fn independent_commits_share_revision_fence_but_exclude_revision_writers() {
        use sqlx::postgres::PgPoolOptions;
        let url = std::env::var("TEST_DATABASE_URL").unwrap();
        assert!(
            url::Url::parse(&url)
                .unwrap()
                .path()
                .starts_with("/phase3_")
        );
        let admin = PgPoolOptions::new()
            .max_connections(4)
            .connect(&url)
            .await
            .unwrap();
        let schema = format!("commit_parallel_{}", Uuid::new_v4().simple());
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
        crate::database::MIGRATOR.run(&pool).await.unwrap();
        let a: Uuid = sqlx::query_scalar("INSERT INTO monitored_domains(domain,added_at) VALUES('blocked.example',clock_timestamp()) RETURNING domain_id").fetch_one(&pool).await.unwrap();
        let b: Uuid = sqlx::query_scalar("INSERT INTO monitored_domains(domain,added_at) VALUES('independent.example',clock_timestamp()) RETURNING domain_id").fetch_one(&pool).await.unwrap();
        sqlx::query(
            "INSERT INTO check_history(domain,checked_at) VALUES('warm.example',clock_timestamp())",
        )
        .execute(&pool)
        .await
        .unwrap();
        let key = (Uuid::new_v4().as_u128() & i64::MAX as u128) as i64;
        sqlx::query(&format!("CREATE FUNCTION {schema}.hold_first_commit() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN IF NEW.domain='blocked.example' THEN PERFORM pg_advisory_xact_lock({key}); END IF; RETURN NEW; END $$")).execute(&pool).await.unwrap();
        sqlx::query(&format!("CREATE TRIGGER hold_first BEFORE INSERT ON check_history FOR EACH ROW EXECUTE FUNCTION {schema}.hold_first_commit()")).execute(&pool).await.unwrap();
        let mut blocker = admin.acquire().await.unwrap();
        sqlx::query("SELECT pg_advisory_lock($1)")
            .bind(key)
            .execute(&mut *blocker)
            .await
            .unwrap();
        let p = pool.clone();
        let first = tokio::spawn(async move {
            commit(&p,"blocked.example",a,1,1,json!({"checked_at":Utc::now().to_rfc3339(),"http":{"online":true},"ssl":{},"evidence":{}})).await
        });
        let waiting = tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                let n:i64 = sqlx::query_scalar("SELECT count(*) FROM pg_stat_activity WHERE wait_event='advisory' AND query LIKE 'INSERT INTO check_history%'").fetch_one(&admin).await.unwrap();
                if n>0 {break;}
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        }).await;
        let other = tokio::time::timeout(Duration::from_millis(750), commit(&pool,"independent.example",b,1,1,json!({"checked_at":Utc::now().to_rfc3339(),"http":{"online":true},"ssl":{},"evidence":{}}))).await;
        let p = pool.clone();
        let writer = tokio::spawn(async move {
            sqlx::query("UPDATE config_state SET revision=revision+1 WHERE singleton")
                .execute(&p)
                .await
        });
        tokio::time::sleep(Duration::from_millis(100)).await;
        let writer_blocked = !writer.is_finished();
        sqlx::query("SELECT pg_advisory_unlock($1)")
            .bind(key)
            .execute(&mut *blocker)
            .await
            .unwrap();
        drop(blocker);
        let first_result = first.await.unwrap();
        let writer_result = writer.await.unwrap();
        let stale = commit(&pool,"independent.example",b,1,1,json!({"checked_at":Utc::now().to_rfc3339(),"http":{"online":true},"ssl":{},"evidence":{}})).await;
        pool.close().await;
        sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
            .execute(&admin)
            .await
            .unwrap();
        admin.close().await;
        assert!(
            waiting.is_ok(),
            "first commit must reach its blocked history insert"
        );
        assert!(
            first_result.is_ok(),
            "first commit must remain valid while the revision writer waits"
        );
        assert!(writer_result.is_ok());
        assert!(
            writer_blocked,
            "revision writer must remain excluded until result commit completes"
        );
        assert!(
            stale.is_err(),
            "old revision must still be fenced after a config change"
        );
        assert!(
            matches!(other, Ok(Ok(_))),
            "an independent domain commit must not wait for another domain's insert"
        );
    }
}
