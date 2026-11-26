use crate::{app::AppState, auth::Principal, domains::canonicalize, error::ApiError};
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    routing::get,
};
use chrono::{DateTime, Datelike, NaiveDate, TimeZone, Utc};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::{PgPool, Row};
use uuid::Uuid;

/// All producers use the same transaction; no successful result escapes before commit.
pub async fn commit(
    pool: &PgPool,
    domain: &str,
    domain_id: Uuid,
    generation: i64,
    config_revision: i64,
    result: Value,
) -> Result<Value, ApiError> {
    commit_inner(
        pool,
        domain,
        domain_id,
        generation,
        config_revision,
        result,
        None,
    )
    .await
}
pub async fn commit_job(
    pool: &PgPool,
    domain: &str,
    domain_id: Uuid,
    generation: i64,
    config_revision: i64,
    result: Value,
    job_id: Uuid,
) -> Result<Value, ApiError> {
    commit_inner(
        pool,
        domain,
        domain_id,
        generation,
        config_revision,
        result,
        Some(job_id),
    )
    .await
}
async fn commit_inner(
    pool: &PgPool,
    domain: &str,
    domain_id: Uuid,
    generation: i64,
    config_revision: i64,
    mut result: Value,
    job_id: Option<Uuid>,
) -> Result<Value, ApiError> {
    if !result.is_object() || result.to_string().len() > 131072 {
        return Err(ApiError::validation());
    }
    let checked_at = result
        .get("checked_at")
        .and_then(Value::as_str)
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .ok_or_else(ApiError::validation)?
        .with_timezone(&Utc);
    let object = result.as_object_mut().ok_or_else(ApiError::validation)?;
    object.insert("domain".into(), json!(domain));
    object.insert(
        "checked_at".into(),
        json!(checked_at.to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true)),
    );
    object.insert("monitoring_paused".into(), json!(false));
    let mut tx = pool.begin().await.map_err(|_| ApiError::storage())?;
    let revision: i64 =
        sqlx::query_scalar("SELECT revision FROM config_state WHERE singleton FOR UPDATE")
            .fetch_one(&mut *tx)
            .await
            .map_err(|_| ApiError::storage())?;
    let valid: bool = sqlx::query_scalar("SELECT domain_id=$2 AND generation=$3 AND is_active AND retired_at IS NULL FROM monitored_domains WHERE domain=$1 FOR UPDATE").bind(domain).bind(domain_id).bind(generation).fetch_optional(&mut *tx).await.map_err(|_|ApiError::storage())?.unwrap_or(false);
    if !valid || revision != config_revision {
        return Err(ApiError::conflict(
            "STALE_OBSERVATION",
            "Domain or configuration changed during the check",
        ));
    }
    if let Some(job_id) = job_id {
        let job=sqlx::query("SELECT status,result,domain_id,generation,config_revision,network_not_after + interval '5 seconds' >= clock_timestamp() AS within_deadline FROM jobs WHERE job_id=$1 FOR UPDATE").bind(job_id).fetch_optional(&mut *tx).await.map_err(|_|ApiError::storage())?.ok_or_else(ApiError::not_found)?;
        if job.get::<String, _>("status") == "completed" {
            let result: Option<Value> = job.get("result");
            return result.ok_or_else(ApiError::storage);
        }
        if job.get::<String, _>("status") != "running"
            || job.get::<Option<Uuid>, _>("domain_id") != Some(domain_id)
            || job.get::<Option<i64>, _>("generation") != Some(generation)
            || job.get::<Option<i64>, _>("config_revision") != Some(config_revision)
            || job.get::<Option<bool>, _>("within_deadline") != Some(true)
        {
            return Err(ApiError::conflict("STALE_JOB", "Job ownership changed"));
        }
        result["job_id"] = json!(job_id);
    }
    let h = &result["http"];
    let s = &result["ssl"];
    let record = json!({"domain":domain,"checked_at":checked_at,
        "http_online":h["online"],"http_status_code":h["status_code"],"http_latency_ms":h["latency_ms"],"http_version":h["http_version"],"http_server":h["server"],"http_content_type":h["content_type"],"http_response_size":h["response_size_bytes"],"http_redirect_count":h["redirect_count"],"http_final_url":h["final_url"],"http_note":h["note"],"http_error":h["error"],
        "ssl_valid":s["valid"],"ssl_subject":s["subject"],"ssl_issuer":s["issuer"],"ssl_expiry_date":s["expiry_date"],"ssl_issued_date":s["issued_date"],"ssl_days_remaining":s["days_remaining"],"ssl_tls_version":s["tls_version"],"ssl_cipher_suite":s["cipher_suite"],"ssl_grade":s["grade"],"ssl_wildcard":s["wildcard"],"ssl_self_signed":s["self_signed"],"ssl_verified":s["verified"],"ssl_note":s["note"],"ssl_error":s["error"]});
    let id: i32 = sqlx::query_scalar("INSERT INTO check_history(domain,checked_at,http_online,http_status_code,http_latency_ms,http_version,http_server,http_content_type,http_response_size,http_redirect_count,http_final_url,http_note,http_error,ssl_valid,ssl_subject,ssl_issuer,ssl_expiry_date,ssl_issued_date,ssl_days_remaining,ssl_tls_version,ssl_cipher_suite,ssl_grade,ssl_wildcard,ssl_self_signed,ssl_verified,ssl_note,ssl_error,domain_id,generation,config_revision,completed_at,total_duration_ms,failure_stage,evidence,result_json) SELECT r.domain,r.checked_at,r.http_online,r.http_status_code,r.http_latency_ms,r.http_version,r.http_server,r.http_content_type,r.http_response_size,r.http_redirect_count,r.http_final_url,r.http_note,r.http_error,r.ssl_valid,r.ssl_subject,r.ssl_issuer,r.ssl_expiry_date,r.ssl_issued_date,r.ssl_days_remaining,r.ssl_tls_version,r.ssl_cipher_suite,r.ssl_grade,r.ssl_wildcard,r.ssl_self_signed,r.ssl_verified,r.ssl_note,r.ssl_error,$2,$3,$4,clock_timestamp(),$5,$6,$7,$8 FROM jsonb_populate_record(NULL::check_history,$1) r RETURNING id")
        .bind(record).bind(domain_id).bind(generation).bind(config_revision)
        .bind(result["evidence"]["total_duration_ms"].as_f64()).bind(result["evidence"]["failure_stage"].as_str())
        .bind(&result["evidence"]).bind(&result).fetch_one(&mut *tx).await.map_err(|_|ApiError::storage())?;
    result["history_id"] = json!(id);
    sqlx::query("UPDATE check_history SET result_json=$1 WHERE id=$2 AND checked_at=$3")
        .bind(&result)
        .bind(id)
        .bind(checked_at)
        .execute(&mut *tx)
        .await
        .map_err(|_| ApiError::storage())?;
    sqlx::query("INSERT INTO monitor_latest_results(domain_id,generation,history_id,checked_at,result_json) VALUES($1,$2,$3,$4,$5) ON CONFLICT(domain_id) DO UPDATE SET generation=EXCLUDED.generation,history_id=EXCLUDED.history_id,checked_at=EXCLUDED.checked_at,result_json=EXCLUDED.result_json WHERE monitor_latest_results.generation<EXCLUDED.generation OR (monitor_latest_results.generation=EXCLUDED.generation AND (monitor_latest_results.checked_at,monitor_latest_results.history_id)<(EXCLUDED.checked_at,EXCLUDED.history_id))").bind(domain_id).bind(generation).bind(id).bind(checked_at).bind(&result).execute(&mut *tx).await.map_err(|_|ApiError::storage())?;
    if let Some(job_id) = job_id {
        sqlx::query(
            "INSERT INTO check_commit_ledger(job_id,history_id,checked_at) VALUES($1,$2,$3)",
        )
        .bind(job_id)
        .bind(id)
        .bind(checked_at)
        .execute(&mut *tx)
        .await
        .map_err(|_| ApiError::storage())?;
        sqlx::query("UPDATE check_history SET job_id=$1 WHERE id=$2 AND checked_at=$3")
            .bind(job_id)
            .bind(id)
            .bind(checked_at)
            .execute(&mut *tx)
            .await
            .map_err(|_| ApiError::storage())?;
        sqlx::query("UPDATE jobs SET status='completed',result=$2,finished_at=clock_timestamp(),error_code=NULL WHERE job_id=$1").bind(job_id).bind(&result).execute(&mut *tx).await.map_err(|_|ApiError::storage())?;
    }
    tx.commit().await.map_err(|_| ApiError::storage())?;
    Ok(result)
}

fn legacy(row: Value) -> Value {
    if row["result_json"].is_object() {
        return row["result_json"].clone();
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
    result
}
fn history_view(row: Value) -> Value {
    let id = row["id"].clone();
    let mut result = legacy(row);
    result["id"] = id;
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
    let mut tx = state.pool.begin().await.map_err(|_| ApiError::storage())?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *tx)
        .await
        .map_err(|_| ApiError::storage())?;
    let mut rows=sqlx::query_scalar::<_,Value>("SELECT to_jsonb(h) FROM check_history h WHERE ($1::text IS NULL OR domain=$1) AND ($4::uuid IS NULL OR job_id=$4) ORDER BY checked_at DESC,id DESC LIMIT $2 OFFSET $3").bind(&domain).bind(limit+1).bind(offset).bind(q.job_id).fetch_all(&mut *tx).await.map_err(|_|ApiError::storage())?;
    let more = rows.len() > limit as usize;
    rows.truncate(limit as usize);
    let total: Option<i64> = if q.with_total {
        Some(sqlx::query_scalar("SELECT count(*) FROM check_history WHERE ($1::text IS NULL OR domain=$1) AND ($2::uuid IS NULL OR job_id=$2)").bind(&domain).bind(q.job_id).fetch_one(&mut *tx).await.map_err(|_|ApiError::storage())?)
    } else {
        None
    };
    tx.commit().await.map_err(|_| ApiError::storage())?;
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
    let row=sqlx::query("SELECT count(*) AS total,count(*) FILTER(WHERE http_online IS TRUE) AS online,avg(http_latency_ms) AS latency FROM check_history WHERE ($1::text IS NULL OR domain=$1)").bind(domain).fetch_one(&state.pool).await.map_err(|_|ApiError::storage())?;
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
    let rows=sqlx::query("SELECT (checked_at AT TIME ZONE 'Asia/Jakarta')::date AS day,count(*) AS total,count(*) FILTER(WHERE http_online IS TRUE) AS online,avg(http_latency_ms) AS latency FROM check_history WHERE domain=$1 AND checked_at >=$2 AND checked_at <$3 GROUP BY day ORDER BY day LIMIT 366").bind(&domain).bind(start).bind(end).fetch_all(&state.pool).await.map_err(|_|ApiError::storage())?;
    let days:Vec<Value>=rows.into_iter().map(|r|{let total:i64=r.get("total");let online:i64=r.get("online");let latency:Option<f64>=r.get("latency");json!({"date":r.get::<NaiveDate,_>("day").to_string(),"total":total,"online":online,"offline":total-online,"uptime_pct":round(online as f64/total as f64*100.0),"avg_latency_ms":round(latency.unwrap_or(0.0))})}).collect();
    Ok(Json(json!({"domain":domain,"year":year,"days":days})))
}
async fn latest(pool: &PgPool) -> Result<Vec<Value>, ApiError> {
    let rows=sqlx::query("SELECT d.domain,d.in_use,d.generation,l.generation AS result_generation,COALESCE(l.result_json,h.row) AS result FROM monitored_domains d LEFT JOIN monitor_latest_results l ON l.domain_id=d.domain_id LEFT JOIN LATERAL (SELECT to_jsonb(h) AS row FROM check_history h WHERE h.domain=d.domain AND h.result_json IS NULL ORDER BY h.checked_at DESC,h.id DESC LIMIT 1) h ON l.domain_id IS NULL WHERE d.retired_at IS NULL AND d.managed ORDER BY d.domain LIMIT 1001").fetch_all(pool).await.map_err(|_|ApiError::storage())?;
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
            result["monitoring_paused"] = json!(paused);
            result["stale"] =
                json!(paused || result_generation != Some(row.get::<i64, _>("generation")));
            result
        })
        .collect())
}
async fn results(State(state): State<AppState>, _: Principal) -> Result<Json<Value>, ApiError> {
    let results = latest(&state.pool).await?;
    Ok(Json(json!({"total":results.len(),"results":results})))
}
async fn summary(State(state): State<AppState>, _: Principal) -> Result<Json<Value>, ApiError> {
    let rows = latest(&state.pool).await?;
    let rows:Vec<Value>=rows.into_iter().map(|r|json!({"domain":r["domain"],"checked_at":r["checked_at"],"monitoring_paused":r["monitoring_paused"],"stale":r["stale"],"error":r["error"],"http":if r["http"].is_null(){Value::Null}else{json!({"online":r["http"]["online"],"status_code":r["http"]["status_code"],"latency_ms":r["http"]["latency_ms"],"resolved_ip":r["http"]["resolved_ip"]})},"ssl":if r["ssl"].is_null(){Value::Null}else{json!({"valid":r["ssl"]["valid"],"grade":r["ssl"]["grade"],"days_remaining":r["ssl"]["days_remaining"],"issuer":r["ssl"]["issuer"]})}})).collect();
    Ok(Json(json!({"total":rows.len(),"results":rows})))
}
async fn detail(
    State(state): State<AppState>,
    _: Principal,
    Path(raw): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let domain = canonicalize(&raw)?;
    let result = latest(&state.pool)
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
        .route("/monitor/results", get(results))
        .route("/monitor/results/summary", get(summary))
        .route("/monitor/results/{domain}", get(detail))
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
}
