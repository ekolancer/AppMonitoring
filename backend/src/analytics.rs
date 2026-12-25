use crate::{app::AppState, auth::Principal, domains::canonicalize, error::ApiError};
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    routing::{get, post},
};
use chrono::{DateTime, Datelike, Duration, TimeZone, Utc};
use chrono_tz::Asia::Jakarta;
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::{PgConnection, PgPool, Row};

const SAMPLE_CAP: i64 = 600000;
const EVENT_CAP: i64 = 10000;
fn bound_error() -> ApiError {
    ApiError::new(
        axum::http::StatusCode::UNPROCESSABLE_ENTITY,
        "ANALYTICS_LIMIT",
        "Requested detail exceeds analytics limit; shorten the period",
    )
}
fn rounded(v: f64) -> f64 {
    (v * 10000.0).round() / 10000.0
}
fn ratio(n: f64, d: f64) -> Option<f64> {
    (d > 0.0).then(|| rounded(100.0 * n / d))
}
pub fn month_period(
    year: Option<i32>,
    month: Option<u32>,
    now: DateTime<Utc>,
) -> Result<(DateTime<Utc>, DateTime<Utc>), ApiError> {
    let local = now.with_timezone(&Jakarta);
    let y = year.unwrap_or(local.year());
    let m = month.unwrap_or(local.month());
    if !(1970..=2200).contains(&y) || !(1..=12).contains(&m) {
        return Err(ApiError::validation());
    }
    let start = Jakarta
        .with_ymd_and_hms(y, m, 1, 0, 0, 0)
        .single()
        .ok_or_else(ApiError::validation)?
        .with_timezone(&Utc);
    let end = Jakarta
        .with_ymd_and_hms(
            if m == 12 { y + 1 } else { y },
            if m == 12 { 1 } else { m + 1 },
            1,
            0,
            0,
            0,
        )
        .single()
        .ok_or_else(ApiError::validation)?
        .with_timezone(&Utc)
        .min(now);
    if start >= end {
        return Err(ApiError::validation());
    }
    Ok((start, end))
}
#[derive(Clone, Copy)]
pub(crate) struct ReportPeriod {
    pub(crate) start: DateTime<Utc>,
    pub(crate) end: DateTime<Utc>,
    pub(crate) custom: bool,
}

pub(crate) fn report_period(
    year: Option<i32>,
    month: Option<u32>,
    start_date: Option<&str>,
    end_date: Option<&str>,
    as_of: Option<DateTime<Utc>>,
    now: DateTime<Utc>,
) -> Result<ReportPeriod, ApiError> {
    if start_date.is_none() && end_date.is_none() && as_of.is_none() {
        let (start, end) = month_period(year, month, now)?;
        return Ok(ReportPeriod {
            start,
            end,
            custom: false,
        });
    }
    if year.is_some() || month.is_some() {
        return Err(ApiError::validation());
    }
    let parse_date = |input: Option<&str>| {
        let input = input.ok_or_else(ApiError::validation)?;
        let date = input
            .parse::<chrono::NaiveDate>()
            .map_err(|_| ApiError::validation())?;
        if input.len() != 10 || date.to_string() != input || !(1970..=2200).contains(&date.year()) {
            return Err(ApiError::validation());
        }
        Ok(date)
    };
    let first = parse_date(start_date)?;
    let last = parse_date(end_date)?;
    if !(0..31).contains(&(last - first).num_days())
        || last > now.with_timezone(&Jakarta).date_naive()
    {
        return Err(ApiError::validation());
    }
    let midnight = |day: chrono::NaiveDate| {
        day.and_hms_opt(0, 0, 0)
            .and_then(|time| Jakarta.from_local_datetime(&time).single())
            .map(|at| at.with_timezone(&Utc))
            .ok_or_else(ApiError::validation)
    };
    let start = midnight(first)?;
    let last_start = midnight(last)?;
    let max_end = midnight(last.succ_opt().ok_or_else(ApiError::validation)?)?.min(now);
    let end = as_of.unwrap_or(max_end);
    if end <= last_start || end > max_end {
        return Err(ApiError::validation());
    }
    Ok(ReportPeriod {
        start,
        end,
        custom: true,
    })
}

pub(crate) async fn sla_for_period(
    conn: &mut PgConnection,
    domain: &str,
    period: ReportPeriod,
) -> Result<Value, ApiError> {
    if period.custom {
        sla_report_on(conn, domain, period.start, period.end).await
    } else {
        monthly_sla_report_on(conn, domain, period.start, period.end).await
    }
}

#[derive(Clone, Debug)]
struct Life {
    at: DateTime<Utc>,
    eligible: bool,
    interval: i64,
    generation: i64,
}
#[derive(Clone, Copy, Debug)]
enum HttpSample {
    Success,
    Redirect,
    ClientError,
    ServerError,
    Timeout,
    NoResponse,
    OtherStatus,
    Unknown,
}

const HTTP_SAMPLE_KEYS: [&str; 8] = [
    "http_2xx",
    "http_3xx",
    "http_4xx",
    "http_5xx",
    "timeout",
    "no_response",
    "other_http_status",
    "unknown",
];

#[derive(Clone, Copy, Debug)]
struct HttpObservation {
    category: HttpSample,
    timeout_with_status: bool,
}

impl HttpObservation {
    fn classify(status: Option<i32>, error_code: Option<&str>, failed: bool) -> Self {
        let timeout = matches!(
            error_code,
            Some(
                "DNS_TIMEOUT"
                    | "CONNECT_TIMEOUT"
                    | "TLS_TIMEOUT"
                    | "HEADER_TIMEOUT"
                    | "BODY_TIMEOUT"
                    | "DEADLINE_EXCEEDED"
                    | "Request timed out"
            )
        );
        let category = match status {
            Some(200..=299) => HttpSample::Success,
            Some(300..=399) => HttpSample::Redirect,
            Some(400..=499) => HttpSample::ClientError,
            Some(500..=599) => HttpSample::ServerError,
            Some(100..=199) => HttpSample::OtherStatus,
            _ if timeout => HttpSample::Timeout,
            _ if error_code == Some("CANCELLED") => HttpSample::Unknown,
            _ if failed || error_code.is_some() => HttpSample::NoResponse,
            _ => HttpSample::Unknown,
        };
        Self {
            category,
            timeout_with_status: timeout && status.is_some_and(|code| (100..600).contains(&code)),
        }
    }
}

#[derive(Default)]
struct HttpDistribution {
    counts: [u64; HTTP_SAMPLE_KEYS.len()],
    timeouts_with_status: u64,
}
impl HttpDistribution {
    fn add(&mut self, observation: HttpObservation) {
        self.counts[observation.category as usize] += 1;
        self.timeouts_with_status += u64::from(observation.timeout_with_status);
    }

    fn public(&self) -> Value {
        let total: u64 = self.counts.iter().sum();
        let categories: serde_json::Map<_, _> = HTTP_SAMPLE_KEYS
            .into_iter()
            .zip(self.counts)
            .map(|(key, count)| {
                (
                    key.to_owned(),
                    json!({"count":count,"pct":ratio(count as f64,total as f64)}),
                )
            })
            .collect();
        json!({"sample_count":total,"categories":categories,"timeouts_with_status":self.timeouts_with_status})
    }
}

#[derive(Clone, Debug)]
struct Sample {
    at: DateTime<Utc>,
    online: Option<bool>,
    latency: Option<f64>,
    generation: Option<i64>,
    http_observation: Option<HttpObservation>,
}
fn life_at(lives: &[Life], at: DateTime<Utc>) -> Option<usize> {
    let n = lives.partition_point(|l| l.at <= at);
    n.checked_sub(1)
}
fn valid_sample(s: &Sample, l: &Life) -> bool {
    l.eligible && s.generation.is_none_or(|g| g == l.generation)
}
fn seconds(a: DateTime<Utc>, b: DateTime<Utc>) -> f64 {
    (b - a).num_microseconds().unwrap_or(0).max(0) as f64 / 1e6
}
fn sample_identity(samples: &[Sample], start: DateTime<Utc>, end: DateTime<Utc>) -> (usize, usize) {
    let mut duplicate = 0;
    let mut conflicting = 0;
    let mut i = 0;
    while i < samples.len() {
        let mut j = i + 1;
        while j < samples.len() && samples[j].at == samples[i].at {
            j += 1;
        }
        if j - i > 1 && samples[i].at >= start - Duration::days(2) && samples[i].at < end {
            duplicate += 1;
            if samples[i + 1..j].iter().any(|s| {
                s.online != samples[i].online
                    || s.latency != samples[i].latency
                    || s.generation != samples[i].generation
            }) {
                conflicting += 1;
            }
        }
        i = j;
    }
    (duplicate, conflicting)
}
fn incident_quality(incidents: &[Value], end: DateTime<Utc>) -> Vec<&'static str> {
    fn reason(reasons: &mut Vec<&'static str>, code: &'static str, condition: bool) {
        if condition && !reasons.contains(&code) {
            reasons.push(code);
        }
    }
    let mut reasons = Vec::new();
    let mut spans = Vec::new();
    for i in incidents {
        let a = DateTime::parse_from_rfc3339(i["started_at"].as_str().unwrap())
            .unwrap()
            .with_timezone(&Utc);
        let b = i["resolved_at"]
            .as_str()
            .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
            .map(|d| d.with_timezone(&Utc));
        let legacy = i["source"] == "legacy_import";
        reason(
            &mut reasons,
            "unresolved_legacy_incident",
            legacy && (i["resolved"] != true || b.is_none()),
        );
        reason(
            &mut reasons,
            "invalid_incident_interval",
            (i["resolved"] == true) != b.is_some() || b.is_some_and(|b| b < a),
        );
        spans.push((a, b.unwrap_or(end).min(end), legacy));
    }
    spans.sort_by_key(|(a, _, _)| *a);
    let mut last_legacy: Option<DateTime<Utc>> = None;
    let mut last_monitor: Option<DateTime<Utc>> = None;
    for (a, b, legacy) in spans {
        reason(
            &mut reasons,
            "overlapping_incident_records",
            last_legacy.is_some_and(|v| v > a) || last_monitor.is_some_and(|v| v > a),
        );
        reason(
            &mut reasons,
            "overlapping_mixed_incident_sources",
            (legacy && last_monitor.is_some_and(|v| v > a))
                || (!legacy && last_legacy.is_some_and(|v| v > a)),
        );
        let slot = if legacy {
            &mut last_legacy
        } else {
            &mut last_monitor
        };
        *slot = Some(slot.map_or(b, |v| v.max(b)));
    }
    reasons
}
fn summarize(
    samples: &[Sample],
    lives: &[Life],
    start: DateTime<Utc>,
    end: DateTime<Utc>,
) -> Value {
    summarize_adjusted(samples, lives, start, end, &[], false)
}

type ExcludedWindow = (DateTime<Utc>, DateTime<Utc>);

fn included_seconds(start: DateTime<Utc>, end: DateTime<Utc>, excluded: &[ExcludedWindow]) -> f64 {
    let first = excluded.partition_point(|(_, stop)| *stop <= start);
    let omitted: f64 = excluded[first..]
        .iter()
        .take_while(|(begin, _)| *begin < end)
        .map(|(begin, stop)| seconds(start.max(*begin), end.min(*stop)))
        .sum();
    (seconds(start, end) - omitted).max(0.0)
}

fn eligible_windows(
    lives: &[Life],
    start: DateTime<Utc>,
    end: DateTime<Utc>,
) -> impl Iterator<Item = ExcludedWindow> + '_ {
    lives.iter().enumerate().filter_map(move |(index, life)| {
        let begin = life.at.max(start);
        let stop = lives.get(index + 1).map_or(end, |next| next.at).min(end);
        (life.eligible && begin < stop).then_some((begin, stop))
    })
}

const COVERAGE_GAP_LIMIT: usize = 100;

#[derive(Default)]
struct CoverageGaps {
    periods: Vec<ExcludedWindow>,
    count: usize,
    last_end: Option<DateTime<Utc>>,
}

impl CoverageGaps {
    fn append(&mut self, start: DateTime<Utc>, end: DateTime<Utc>) {
        if start >= end {
            return;
        }
        if self.last_end == Some(start) {
            if self.count <= COVERAGE_GAP_LIMIT
                && let Some(last) = self.periods.last_mut()
            {
                last.1 = end;
            }
        } else {
            self.count += 1;
            if self.count <= COVERAGE_GAP_LIMIT {
                self.periods.push((start, end));
            }
        }
        self.last_end = Some(end);
    }

    fn record(
        &mut self,
        lives: &[Life],
        excluded: &[ExcludedWindow],
        start: DateTime<Utc>,
        end: DateTime<Utc>,
    ) {
        if start >= end {
            return;
        }
        let first = lives
            .partition_point(|life| life.at <= start)
            .saturating_sub(1);
        let after = lives.partition_point(|life| life.at < end);
        for (begin, stop) in eligible_windows(&lives[first..after], start, end) {
            let mut cursor = begin;
            let first = excluded.partition_point(|(_, until)| *until <= begin);
            for &(from, until) in excluded[first..]
                .iter()
                .take_while(|(from, _)| *from < stop)
            {
                self.append(cursor, from);
                cursor = cursor.max(until);
            }
            self.append(cursor, stop);
        }
    }
}

fn hold_boundaries(lives: &[Life], end: DateTime<Utc>) -> Vec<DateTime<Utc>> {
    let mut next_boundary = vec![end; lives.len()];
    for i in (0..lives.len().saturating_sub(1)).rev() {
        next_boundary[i] = if lives[i + 1].eligible != lives[i].eligible
            || lives[i + 1].generation != lives[i].generation
        {
            lives[i + 1].at
        } else {
            next_boundary[i + 1]
        };
    }
    next_boundary
}

fn held_until(
    sample: &Sample,
    next: Option<&Sample>,
    life: &Life,
    boundary: DateTime<Utc>,
) -> DateTime<Utc> {
    next.map_or(boundary, |sample| sample.at)
        .min(boundary)
        .min(sample.at + Duration::seconds(life.interval * 2))
}

fn inside_exclusion(at: DateTime<Utc>, exclusions: &[ExcludedWindow]) -> bool {
    let index = exclusions.partition_point(|(_, stop)| *stop <= at);
    exclusions.get(index).is_some_and(|(begin, _)| *begin <= at)
}

fn sample_latency(sample: &Sample) -> Option<f64> {
    sample
        .latency
        .filter(|v| sample.online.is_some() && v.is_finite() && *v >= 0.0)
}

fn summarize_adjusted(
    samples: &[Sample],
    lives: &[Life],
    start: DateTime<Utc>,
    end: DateTime<Utc>,
    excluded: &[ExcludedWindow],
    include_gaps: bool,
) -> Value {
    let mut gaps = include_gaps.then(CoverageGaps::default);
    let mut covered_until = start;
    let mut excluded_eligible = 0.0;
    let mut eligible = 0.0;
    let mut up = 0.0;
    let mut down = 0.0;
    let mut ups = 0usize;
    let mut downs = 0usize;
    let mut unknowns = 0usize;
    let mut latencies = Vec::new();
    let mut http_distribution = HttpDistribution::default();
    for (begin, stop) in eligible_windows(lives, start, end) {
        let included = included_seconds(begin, stop, excluded);
        eligible += included;
        excluded_eligible += seconds(begin, stop) - included;
    }
    let next_boundary = hold_boundaries(lives, end);
    for (i, s) in samples.iter().enumerate() {
        let Some(li) = life_at(lives, s.at) else {
            continue;
        };
        let life = &lives[li];
        if !valid_sample(s, life) {
            continue;
        }
        if s.at >= start && s.at < end && !inside_exclusion(s.at, excluded) {
            if let Some(observation) = s.http_observation {
                http_distribution.add(observation);
            }
            match s.online {
                Some(true) => ups += 1,
                Some(false) => downs += 1,
                None => unknowns += 1,
            }
            if let Some(v) = sample_latency(s) {
                latencies.push(v)
            }
        }
        let stop = held_until(s, samples.get(i + 1), life, end.min(next_boundary[li]));
        let begin = s.at.max(start);
        let duration = included_seconds(begin, stop, excluded);
        if let Some(gaps) = &mut gaps
            && s.online.is_some()
            && begin < stop
        {
            gaps.record(lives, excluded, covered_until, begin);
            covered_until = stop;
        }
        match s.online {
            Some(true) => up += duration,
            Some(false) => down += duration,
            None => {}
        }
    }
    latencies.sort_by(f64::total_cmp);
    let n = latencies.len();
    let avg = (n > 0).then(|| latencies.iter().sum::<f64>() / n as f64);
    let (duplicate, conflicting) = sample_identity(samples, start, end);
    let mut quality_reasons = Vec::new();
    if duplicate > 0 {
        quality_reasons.push("duplicate_observation_timestamps");
    }
    if conflicting > 0 {
        quality_reasons.push("conflicting_observation_timestamps");
    }
    let mut result = json!({"sample_identity_complete":duplicate==0,"duplicate_timestamp_count":duplicate,"conflicting_timestamp_count":conflicting,"quality_reasons":quality_reasons,"total_checks":ups+downs,"online_checks":ups,"offline_checks":downs,"unknown_checks":unknowns,"raw_checks":samples.iter().filter(|s|s.at>=start&&s.at<end).count(),"uptime_pct":ratio(ups as f64,(ups+downs) as f64),"availability_time_pct":ratio(up,up+down),"coverage_pct":ratio(up+down,eligible),"known_up_secs":rounded(up),"known_down_secs":rounded(down),"downtime_secs":rounded(down),"eligible_secs":rounded(eligible),"maintenance_excluded_secs":rounded(excluded_eligible),"unknown_secs":rounded((eligible-up-down).max(0.0)),"latency_sample_count":n,"avg_latency_ms":avg.map(rounded),"p95_latency_ms":percentile(&latencies,0.95).map(rounded),"p50_latency_ms":percentile(&latencies,0.5).map(rounded),"p99_latency_ms":percentile(&latencies,0.99).map(rounded)});
    result["http_response_distribution"] = http_distribution.public();
    if let Some(mut gaps) = gaps {
        gaps.record(lives, excluded, covered_until, end);
        result["observed_secs"] = json!(rounded(up + down));
        result["no_data_period_count"] = json!(gaps.count);
        result["no_data_periods"] = json!(gaps.periods.iter().map(|(begin, stop)| json!({
            "period_start":begin,"period_end":stop,"duration_secs":rounded(seconds(*begin,*stop)),
        })).collect::<Vec<_>>());
        result["no_data_periods_truncated"] = json!(gaps.count > COVERAGE_GAP_LIMIT);
    }
    result
}
fn percentile(v: &[f64], p: f64) -> Option<f64> {
    if v.is_empty() {
        None
    } else {
        let k = (v.len() - 1) as f64 * p;
        let lo = k.floor() as usize;
        let hi = k.ceil() as usize;
        Some(v[lo] + (v[hi] - v[lo]) * (k - lo as f64))
    }
}
struct Data {
    samples: Vec<Sample>,
    lives: Vec<Life>,
    incidents: Vec<Value>,
    raw_removed_before: Option<DateTime<Utc>>,
    sla_exclusions: Vec<ExcludedWindow>,
}
async fn load_on(
    conn: &mut PgConnection,
    domain: &str,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
    include_http_distribution: bool,
) -> Result<Data, ApiError> {
    if start >= end || (end - start) > Duration::days(400) {
        return Err(ApiError::validation());
    }

    let id: Option<uuid::Uuid> = sqlx::query_scalar(
        "SELECT domain_id FROM monitored_domains WHERE domain=$1 AND managed=true",
    )
    .bind(domain)
    .fetch_optional(&mut *conn)
    .await
    .map_err(|_| ApiError::storage())?;
    let id = id.ok_or_else(ApiError::not_found)?;
    let rows = sqlx::query(
        "SELECT checked_at,http_online,http_latency_ms,generation,http_status_code,
                CASE WHEN $5 THEN COALESCE(
                    NULLIF(evidence->>'error_code',''), NULLIF(result_json#>>'{evidence,error_code}',''),
                    CASE WHEN http_error='Request timed out' THEN http_error END
                ) END AS primary_error_code,
                CASE WHEN $5 THEN NULLIF(btrim(http_error),'') IS NOT NULL ELSE false END AS has_http_error
         FROM check_history WHERE domain=$1 AND checked_at>=$2 AND checked_at<$3
         ORDER BY checked_at,id LIMIT $4",
    )
    .bind(domain).bind(start-Duration::days(2)).bind(end).bind(SAMPLE_CAP+1)
    .bind(include_http_distribution).fetch_all(&mut *conn).await.map_err(ApiError::storage_from)?;
    if rows.len() > SAMPLE_CAP as usize {
        return Err(bound_error());
    }
    let samples = rows
        .into_iter()
        .map(|r| {
            let online: Option<bool> = r.get("http_online");
            let http_observation = include_http_distribution.then(|| {
                HttpObservation::classify(
                    r.get("http_status_code"),
                    r.get("primary_error_code"),
                    online == Some(false) || r.get::<bool, _>("has_http_error"),
                )
            });
            Sample {
                at: r.get("checked_at"),
                online,
                latency: r.get("http_latency_ms"),
                generation: r.get("generation"),
                http_observation,
            }
        })
        .collect();
    let rows=sqlx::query("SELECT effective_at,is_active AND in_use AND NOT retired AS eligible,COALESCE(interval_seconds,60)::bigint AS interval_seconds,generation FROM monitor_lifecycle_events WHERE domain_id=$1 AND effective_at<$2 ORDER BY effective_at,id LIMIT $3").bind(id).bind(end).bind(EVENT_CAP+1).fetch_all(&mut *conn).await.map_err(|_|ApiError::storage())?;
    if rows.len() > EVENT_CAP as usize {
        return Err(bound_error());
    }
    let lives = rows
        .into_iter()
        .map(|r| Life {
            at: r.get("effective_at"),
            eligible: r.get("eligible"),
            interval: r.get::<i64, _>("interval_seconds").clamp(60, 86400),
            generation: r.get("generation"),
        })
        .collect();
    let rows = sqlx::query(
        "SELECT incident_id::text AS id,opened_at,resolved_at,resolved,trigger_reason,
                'monitoring'::text AS source,severity,
                CASE WHEN rca_status='verified' THEN rca_body END AS known_cause,acknowledged_at,
                CASE WHEN resolved AND resolved_at>=opened_at
                     THEN floor(extract(epoch FROM resolved_at-opened_at))::bigint END AS duration_secs
         FROM monitor_incidents WHERE domain_id=$1 AND opened_at<$3 AND (resolved_at IS NULL OR resolved_at>$2)
         UNION ALL
         SELECT 'legacy-'||id::text,started_at,resolved_at,resolved,COALESCE(trigger_reason,'Imported incident'),
                'legacy_import',NULL,NULL,NULL,duration_secs::bigint
         FROM incidents WHERE domain=$4 AND started_at<$3 AND (resolved_at IS NULL OR resolved_at>$2)
         ORDER BY opened_at,id LIMIT $5",
    )
    .bind(id).bind(start).bind(end).bind(domain).bind(EVENT_CAP+1)
    .fetch_all(&mut *conn).await.map_err(ApiError::storage_from)?;
    if rows.len() > EVENT_CAP as usize {
        return Err(bound_error());
    }
    let incidents = rows.into_iter().map(|row| {
        let cause: Option<String> = row.get("known_cause");
        json!({
            "id":row.get::<String,_>("id"),"domain":domain,"started_at":row.get::<DateTime<Utc>,_>("opened_at"),
            "resolved_at":row.get::<Option<DateTime<Utc>>,_>("resolved_at"),"resolved":row.get::<bool,_>("resolved"),
            "trigger_reason":crate::redaction::text(&row.get::<String,_>("trigger_reason")),
            "source":row.get::<String,_>("source"),"severity":row.get::<Option<String>,_>("severity"),
            "known_cause":cause.as_deref().map(crate::redaction::text),
            "acknowledged_at":row.get::<Option<DateTime<Utc>>,_>("acknowledged_at"),
            "duration_secs":row.get::<Option<i64>,_>("duration_secs"),
        })
    }).collect();
    let raw_removed_before:Option<DateTime<Utc>>=sqlx::query_scalar("SELECT CASE WHEN raw_retention_days IS NULL THEN raw_removed_before ELSE GREATEST(raw_removed_before,clock_timestamp()-make_interval(days=>raw_retention_days)) END FROM analytics_storage_state WHERE singleton").fetch_one(&mut *conn).await.map_err(|_|ApiError::storage())?;
    Ok(Data {
        samples,
        lives,
        incidents,
        raw_removed_before,
        sla_exclusions: vec![],
    })
}
async fn load(
    pool: &PgPool,
    domain: &str,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
) -> Result<Data, ApiError> {
    let mut tx = pool.begin().await.map_err(|_| ApiError::storage())?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *tx)
        .await
        .map_err(|_| ApiError::storage())?;
    let d = load_on(&mut tx, domain, start, end, false).await?;
    tx.commit().await.map_err(|_| ApiError::storage())?;
    Ok(d)
}
fn downtime_tolerance(
    data: &Data,
    targets: &[crate::sla_targets::TargetPeriod],
    start: DateTime<Utc>,
    end: DateTime<Utc>,
    report: &Value,
) -> Value {
    let unavailable = |reason| {
        json!({
            "status":"unavailable","reason":reason,"allowed_secs":null,
            "remaining_secs":null,"excess_secs":null,
        })
    };
    if !data.lives.first().is_some_and(|life| life.at <= start) {
        return unavailable("lifecycle_history_incomplete");
    }
    let mut eligible = 0.0;
    let mut allowed = 0.0;
    for (begin, stop) in eligible_windows(&data.lives, start, end) {
        let first = targets.partition_point(|target| target.period_end <= begin);
        for target in targets[first..]
            .iter()
            .take_while(|target| target.period_start < stop)
        {
            let span = included_seconds(
                begin.max(target.period_start),
                stop.min(target.period_end),
                &data.sla_exclusions,
            );
            if span == 0.0 {
                continue;
            }
            let Some(pct) = target.target_pct else {
                return unavailable("missing_sla_target");
            };
            eligible += span;
            allowed += span * (100.0 - pct) / 100.0;
        }
    }
    if eligible == 0.0 {
        return unavailable("no_eligible_time");
    }

    let allowed = rounded(allowed);
    if report["conflicting_timestamp_count"].as_u64().unwrap_or(0) > 0 {
        return json!({
            "status":"uncertain","reason":"conflicting_observation_timestamps",
            "allowed_secs":allowed,"remaining_secs":null,"excess_secs":null,
        });
    }
    let down = report["downtime_secs"].as_f64().unwrap_or(0.0);
    let unobserved = report["unknown_secs"].as_f64().unwrap_or(0.0);
    let has_unobserved =
        unobserved > 0.0 || data.raw_removed_before.is_some_and(|cutoff| cutoff > start);
    let remaining = rounded((allowed - down).max(0.0));
    let excess = rounded((down - allowed).max(0.0));
    let status = if excess > 0.0 {
        "exceeded"
    } else if has_unobserved {
        "uncertain"
    } else if remaining == 0.0 {
        "at_limit"
    } else {
        "within"
    };
    json!({
        "status":status,
        "reason":has_unobserved.then_some("incomplete_observations"),
        "allowed_secs":allowed,"remaining_secs":remaining,"excess_secs":excess,
    })
}

fn error_budget(report: &Value, tolerance: &Value) -> Value {
    let allowed = tolerance["allowed_secs"].as_f64();
    let remaining = tolerance["remaining_secs"].as_f64();
    let observed = report["observed_secs"]
        .as_f64()
        .is_some_and(|secs| secs > 0.0);
    let used = remaining
        .filter(|_| observed)
        .and_then(|_| report["downtime_secs"].as_f64());
    let eligible = report["eligible_secs"].as_f64().filter(|secs| *secs > 0.0);
    let burn_rate = used
        .zip(allowed.filter(|secs| *secs > 0.0))
        .map(|(used, allowed)| used / allowed);
    json!({
        "allowed_secs":allowed,
        "used_secs":used,
        "remaining_secs":remaining,
        "used_pct":burn_rate.map(|rate| rounded(rate*100.0)),
        "burn_rate":burn_rate.map(rounded),
        "used_secs_per_eligible_hour":used.zip(eligible).map(|(used, eligible)| rounded(3600.0*used/eligible)),
        "partial_observations":tolerance["reason"]=="incomplete_observations",
        "status":tolerance["status"],
        "reason":tolerance["reason"],
    })
}

fn error_budget_projection(
    report: &Value,
    cutoff: DateTime<Utc>,
    period_end: DateTime<Utc>,
    future_target: Option<f64>,
    exclusions: &[ExcludedWindow],
) -> Value {
    let mut result = json!({
        "status":"unavailable","reason":null,"as_of":cutoff,"period_end":period_end,
        "projected_exhaustion_at":null,"projected_period_budget_secs":null,
    });
    let budget = &report["error_budget"];
    if cutoff >= period_end {
        result["status"] = json!("period_closed");
        result["reason"] = json!("period_closed");
        return result;
    }
    let (Some(used), Some(elapsed_budget), Some(target)) = (
        budget["used_secs"].as_f64(),
        budget["allowed_secs"].as_f64(),
        future_target,
    ) else {
        result["reason"] = json!("missing_target_or_observations");
        return result;
    };
    let future_secs = included_seconds(cutoff, period_end, exclusions);
    let period_budget = rounded(elapsed_budget + future_secs * (100.0 - target) / 100.0);
    result["projected_period_budget_secs"] = json!(period_budget);
    if used > period_budget {
        result["status"] = json!("exceeded");
        return result;
    }
    if budget["partial_observations"] == true
        || report["observed_secs"].as_f64().unwrap_or(0.0) < 3600.0
        || report["total_checks"].as_u64().unwrap_or(0) < 2
    {
        result["reason"] = json!("insufficient_observations");
        return result;
    }
    let Some(elapsed_secs) = report["eligible_secs"].as_f64().filter(|secs| *secs > 0.0) else {
        result["reason"] = json!("insufficient_observations");
        return result;
    };
    let rate = used / elapsed_secs;
    if used == period_budget && rate == 0.0 {
        result["status"] = json!("at_limit");
        return result;
    }
    let eligible_until_empty = if rate > 0.0 {
        (period_budget - used) / rate
    } else {
        f64::INFINITY
    };
    if eligible_until_empty > future_secs {
        result["status"] = json!("within_period");
        return result;
    }
    result["status"] = json!("at_risk");
    result["projected_exhaustion_at"] = json!(exhaustion_time(
        cutoff,
        period_end,
        eligible_until_empty,
        exclusions
    ));
    result
}

fn exhaustion_time(
    mut cursor: DateTime<Utc>,
    period_end: DateTime<Utc>,
    mut eligible_secs: f64,
    exclusions: &[ExcludedWindow],
) -> DateTime<Utc> {
    for &(begin, end) in exclusions {
        let available = seconds(cursor, begin);
        if eligible_secs <= available {
            break;
        }
        eligible_secs -= available;
        cursor = end;
    }
    (cursor + Duration::microseconds((eligible_secs * 1_000_000.0).ceil() as i64)).min(period_end)
}

#[derive(serde::Serialize, sqlx::FromRow)]
struct SlaMaintenanceSource {
    schedule_id: uuid::Uuid,
    window_id: i64,
    scope: String,
    recurrence: String,
    created_at: DateTime<Utc>,
    created_by: String,
    starts_at: DateTime<Utc>,
    ends_at: DateTime<Utc>,
    period_start: DateTime<Utc>,
    period_end: DateTime<Utc>,
    exclude_sla: bool,
    mute: bool,
}

async fn sla_maintenance_sources(
    conn: &mut PgConnection,
    domain: &str,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
) -> Result<Vec<SlaMaintenanceSource>, ApiError> {
    let sources = sqlx::query_as(
        "SELECT s.id AS schedule_id,w.id AS window_id,s.scope,s.recurrence,s.created_at,s.created_by,
                w.starts_at,w.ends_at,GREATEST(w.starts_at,$2) AS period_start,
                LEAST(w.ends_at,$3) AS period_end,s.exclude_sla,s.mute
         FROM monitored_domains d JOIN monitor_maintenance_targets t USING(domain_id)
         JOIN monitor_maintenance_schedules s ON s.id=t.schedule_id
         JOIN monitor_maintenance_windows w ON w.schedule_id=t.schedule_id
         WHERE d.domain=$1 AND d.managed AND w.starts_at<$3 AND w.ends_at>$2
         ORDER BY period_start,period_end,w.id LIMIT $4",
    )
    .bind(domain)
    .bind(start)
    .bind(end)
    .bind(EVENT_CAP + 1)
    .fetch_all(conn)
    .await
    .map_err(ApiError::storage_from)?;
    if sources.len() > EVENT_CAP as usize {
        return Err(bound_error());
    }
    Ok(sources)
}

fn merge_sla_exclusions(sources: &[SlaMaintenanceSource]) -> Vec<ExcludedWindow> {
    merge_exclusion_windows(
        sources
            .iter()
            .filter(|window| window.exclude_sla)
            .map(|window| (window.period_start, window.period_end)),
    )
}

fn merge_exclusion_windows(
    windows: impl IntoIterator<Item = ExcludedWindow>,
) -> Vec<ExcludedWindow> {
    let mut windows: Vec<_> = windows.into_iter().collect();
    windows.sort_unstable();
    let mut merged: Vec<ExcludedWindow> = Vec::new();
    for (start, end) in windows {
        if let Some(last) = merged.last_mut()
            && start <= last.1
        {
            last.1 = last.1.max(end);
        } else {
            merged.push((start, end));
        }
    }
    merged
}

pub async fn sla_report_on(
    conn: &mut PgConnection,
    domain: &str,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
) -> Result<Value, ApiError> {
    sla_report_with_projection(conn, domain, start, end, None, false).await
}

pub async fn monthly_sla_report_on(
    conn: &mut PgConnection,
    domain: &str,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
) -> Result<Value, ApiError> {
    sla_report_with_projection(
        conn,
        domain,
        start,
        end,
        Some(report_month_end(start)?),
        false,
    )
    .await
}

fn report_month_end(start: DateTime<Utc>) -> Result<DateTime<Utc>, ApiError> {
    let local = start.with_timezone(&Jakarta);
    let (_, period_end) = month_period(
        Some(local.year()),
        Some(local.month()),
        start + Duration::days(32),
    )?;
    Ok(period_end)
}

struct SlaInputs {
    data: Data,
    maintenance: Vec<SlaMaintenanceSource>,
    calendars: Vec<crate::sla_calendars::Period>,
    maintenance_secs: f64,
}

async fn load_sla_inputs(
    conn: &mut PgConnection,
    domain: &str,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
) -> Result<SlaInputs, ApiError> {
    let mut data = load_on(conn, domain, start, end, true).await?;
    let maintenance = sla_maintenance_sources(conn, domain, start, end).await?;
    let maintenance_exclusions = merge_sla_exclusions(&maintenance);
    let calendars = crate::sla_calendars::periods(conn, domain, start, end).await?;
    let calendar_exclusions = crate::sla_calendars::exclusions(&calendars)?;
    let maintenance_secs = eligible_windows(&data.lives, start, end)
        .map(|(start, end)| {
            seconds(start, end) - included_seconds(start, end, &maintenance_exclusions)
        })
        .sum();
    data.sla_exclusions = merge_exclusion_windows(
        maintenance_exclusions
            .into_iter()
            .chain(calendar_exclusions),
    );
    Ok(SlaInputs {
        data,
        maintenance,
        calendars,
        maintenance_secs,
    })
}

async fn sla_report_with_projection(
    conn: &mut PgConnection,
    domain: &str,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
    period_end: Option<DateTime<Utc>>,
    include_heatmap: bool,
) -> Result<Value, ApiError> {
    let domain = canonicalize(domain)?;
    let SlaInputs {
        data: d,
        maintenance,
        calendars,
        maintenance_secs,
    } = load_sla_inputs(conn, &domain, start, end).await?;
    let mut result = report(&domain, &d, start, end);
    if include_heatmap {
        result["hourly_heatmap"] = hourly_heatmap(
            &d,
            start,
            end,
            result["incident_metrics_complete"] == true
                && result["conflicting_timestamp_count"] == 0,
        );
    }
    let excluded_secs = result["maintenance_excluded_secs"].as_f64().unwrap_or(0.0);
    result["maintenance_excluded_secs"] = json!(rounded(maintenance_secs));
    result["calendar_excluded_secs"] = json!(rounded((excluded_secs - maintenance_secs).max(0.0)));
    result["sla_calendar_policy"] = json!({
        "version":"operating_hours_v1",
        "default":"24/7",
        "period_count":calendars.len(),
        "periods":calendars.iter().take(20).collect::<Vec<_>>(),
        "periods_truncated":calendars.len()>20,
    });
    let targets = crate::sla_targets::periods(conn, &domain, start, end).await?;
    if targets.len() > EVENT_CAP as usize {
        return Err(bound_error());
    }
    result["sla_target_pct"] = json!(if targets.len() == 1 {
        targets[0].target_pct
    } else {
        None
    });
    let tolerance = downtime_tolerance(&d, &targets, start, end, &result);
    result["error_budget"] = error_budget(&result, &tolerance);
    if let Some(period_end) = period_end {
        let future_target = targets
            .last()
            .and_then(|target| target.target_pct)
            .filter(|_| d.lives.last().is_some_and(|life| life.eligible));
        let future_exclusions = if end < period_end && future_target.is_some() {
            let maintenance = sla_maintenance_sources(conn, &domain, end, period_end).await?;
            let calendars = crate::sla_calendars::periods(conn, &domain, end, period_end).await?;
            merge_exclusion_windows(
                merge_sla_exclusions(&maintenance)
                    .into_iter()
                    .chain(crate::sla_calendars::exclusions(&calendars)?),
            )
        } else {
            vec![]
        };
        result["error_budget_projection"] =
            error_budget_projection(&result, end, period_end, future_target, &future_exclusions);
    }
    result["downtime_tolerance"] = tolerance;
    result["sla_target_periods"] = json!(targets);
    result["sla_maintenance_policy"] = json!({
        "version":crate::maintenance::SLA_POLICY_VERSION,
        "source_count":maintenance.len(),
        "excluded_source_count":maintenance.iter().filter(|window| window.exclude_sla).count(),
        "sources":maintenance.iter().take(100).collect::<Vec<_>>(),
        "sources_truncated":maintenance.len()>100,
    });
    Ok(result)
}
pub async fn sla_report(
    pool: &PgPool,
    domain: &str,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
) -> Result<Value, ApiError> {
    let mut tx = pool.begin().await.map_err(ApiError::storage_from)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *tx)
        .await
        .map_err(ApiError::storage_from)?;
    let report = sla_report_on(&mut tx, domain, start, end).await?;
    tx.commit().await.map_err(ApiError::storage_from)?;
    Ok(report)
}
fn acknowledgement(
    incident: &Value,
    opened: DateTime<Utc>,
    recovered: Option<DateTime<Utc>>,
    end: DateTime<Utc>,
) -> (&'static str, Option<f64>) {
    if incident["source"] == "legacy_import" {
        return ("unknown", None);
    }
    let Some(value) = incident["acknowledged_at"].as_str() else {
        return ("unacknowledged", None);
    };
    let Ok(ack) = value.parse::<DateTime<Utc>>() else {
        return ("unknown", None);
    };
    if ack < opened || recovered.is_some_and(|at| ack > at) {
        ("unknown", None)
    } else if ack >= end {
        ("unacknowledged", None)
    } else {
        ("acknowledged", Some(seconds(opened, ack)))
    }
}

fn report(domain: &str, d: &Data, start: DateTime<Utc>, end: DateTime<Utc>) -> Value {
    let mut result = summarize_adjusted(&d.samples, &d.lives, start, end, &d.sla_exclusions, true);
    let mut repairs = Vec::new();
    let mut acknowledgement_secs = 0.0;
    let mut acknowledged = 0;
    let mut unacknowledged = 0;
    let mut unknown_acknowledgement = 0;
    let mut started = 0;
    let mut open = 0;
    let mut incidents = Vec::new();
    for inc in &d.incidents {
        let a = DateTime::parse_from_rfc3339(inc["started_at"].as_str().unwrap())
            .unwrap()
            .with_timezone(&Utc);
        let b = inc["resolved_at"]
            .as_str()
            .and_then(|v| DateTime::parse_from_rfc3339(v).ok())
            .map(|v| v.with_timezone(&Utc));
        if a >= end || b.is_some_and(|v| v <= start) {
            continue;
        }
        if a >= start {
            started += 1
        }
        if inc["resolved"] == true {
            if let Some(b) = b {
                repairs.push(seconds(a.max(start), b.min(end)));
            }
        } else {
            open += 1
        }
        let mut inc = inc.clone();
        if !inc["source"].is_string() {
            inc["source"] = json!(if inc["id"]
                .as_str()
                .is_some_and(|id| id.starts_with("legacy-"))
            {
                "legacy_import"
            } else {
                "monitoring"
            });
        }
        inc["duration_secs"] = json!(b.map(|b| seconds(a, b)));
        inc["overlap_secs"] = json!(seconds(a.max(start), b.unwrap_or(end).min(end)));
        let understood = (inc["resolved"] == true) == b.is_some()
            && b.is_none_or(|b| b >= a)
            && (inc["source"] != "legacy_import" || b.is_some());
        inc["monthly_duration_secs"] =
            json!(understood.then(|| rounded(inc["overlap_secs"].as_f64().unwrap())));

        let (ack_status, ack_duration) = acknowledgement(&inc, a, b, end);
        inc["acknowledgement_status"] = json!(ack_status);
        inc["acknowledgement_secs"] = json!(ack_duration.map(rounded));
        if a >= start {
            match (ack_status, ack_duration) {
                ("acknowledged", Some(duration)) => {
                    acknowledged += 1;
                    acknowledgement_secs += duration;
                }
                ("unacknowledged", _) => unacknowledged += 1,
                _ => unknown_acknowledgement += 1,
            }
        }
        incidents.push(inc);
    }
    let incident_summary: Vec<_> = [
        Some("critical"),
        Some("high"),
        Some("medium"),
        Some("low"),
        None,
    ]
    .into_iter()
    .filter_map(|severity| {
        let records = incidents
            .iter()
            .filter(|inc| inc["severity"].as_str() == severity);
        let (mut count, mut with_duration, mut duration, mut with_cause) = (0, 0, 0.0, 0);
        for incident in records {
            count += 1;
            with_cause += usize::from(incident["known_cause"].is_string());
            if let Some(value) = incident["monthly_duration_secs"].as_f64() {
                with_duration += 1;
                duration += value;
            }
        }
        (count > 0).then(|| {
            json!({
                "severity":severity,"count":count,"with_known_cause":with_cause,
                "unknown_duration_count":count-with_duration,
                "duration_secs":(with_duration>0).then(|| rounded(duration)),
            })
        })
    })
    .collect();
    let incident_reasons = incident_quality(&incidents, end);
    let incident_complete = incident_reasons.is_empty();
    let mut quality_reasons: Vec<Value> = result["quality_reasons"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    quality_reasons.extend(incident_reasons.into_iter().map(|s| json!(s)));
    if d.raw_removed_before.is_some_and(|b| b > start) {
        quality_reasons.push(json!("raw_history_retention_boundary"));
    }
    if !d.lives.first().is_some_and(|l| l.at <= start) {
        quality_reasons.push(json!("lifecycle_history_incomplete"));
    }
    let complete = quality_reasons.is_empty();
    let known_up = result["known_up_secs"].as_f64().unwrap_or(0.0);
    let object = result.as_object_mut().unwrap();
    object.insert("domain".into(), json!(domain));
    object.insert("period_start".into(), json!(start));
    object.insert("period_end".into(), json!(end));
    object.insert("sla_maintenance_exclusions".into(), json!(d.sla_exclusions));
    object.insert("timezone".into(), json!("Asia/Jakarta"));
    object.insert(
        "mttr_secs".into(),
        json!(
            (incident_complete && !repairs.is_empty())
                .then(|| rounded(repairs.iter().sum::<f64>() / repairs.len() as f64))
        ),
    );
    object.insert(
        "mttr_sample_count".into(),
        json!(incident_complete.then_some(repairs.len())),
    );
    object.insert(
        "mtta_secs".into(),
        json!((acknowledged > 0).then(|| rounded(acknowledgement_secs / f64::from(acknowledged)))),
    );
    object.insert("mtta_sample_count".into(), json!(acknowledged));
    object.insert(
        "unacknowledged_incident_count".into(),
        json!(unacknowledged),
    );
    object.insert(
        "unknown_acknowledgement_count".into(),
        json!(unknown_acknowledgement),
    );
    object.insert(
        "mtbf_secs".into(),
        json!((incident_complete && started > 0).then(|| rounded(known_up / started as f64))),
    );
    object.insert("incident_metrics_complete".into(), json!(incident_complete));
    object.insert("quality_reasons".into(), json!(quality_reasons));
    object.insert("incident_record_count".into(), json!(incidents.len()));
    object.insert("started_incident_record_count".into(), json!(started));
    object.insert("open_incident_record_count".into(), json!(open));
    object.insert(
        "incident_count".into(),
        json!(incident_complete.then_some(incidents.len())),
    );
    object.insert(
        "started_incident_count".into(),
        json!(incident_complete.then_some(started)),
    );
    object.insert(
        "open_incidents".into(),
        json!(incident_complete.then_some(open)),
    );
    object.insert("incidents".into(), json!(incidents));
    object.insert(
        "incident_summary_by_severity".into(),
        json!(incident_summary),
    );
    object.insert(
        "completeness".into(),
        json!(if complete { "complete" } else { "partial" }),
    );
    object.insert("method".into(),json!({"uptime":"eligible stored-row ratio; duplicate timestamps retained and diagnosed","timestamp_ties":"ordered by checked_at then history id; preceding equal-time rows hold zero duration; final id supplies held state","incident_identity":"legacy/runtime episodes are not merged or guessed; ambiguous exact metrics suppressed; reconciliation required before cutover","duration":"eligible lifecycle intersection; hold at most 2 effective intervals","sla_maintenance":"merge and subtract marked half-open windows from availability and exclude samples taken in them; incident wall-clock history is retained","mttr":"resolved overlapping incident wall-clock from confirmation (legacy: recorded start) to recovery, clipped to period","mtta":"from confirmation to first acknowledgement before exclusive period end, for runtime incidents confirmed during period; unacknowledged and unknown excluded","mtbf":"known_up_seconds / incident starts in period","rounding_decimals":4,"percentile":"continuous linear interpolation","raw_retention_boundary":d.raw_removed_before,"lifecycle_history_complete":d.lives.first().is_some_and(|l|l.at<=start)}));
    result
}
#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Month {
    year: Option<i32>,
    month: Option<u32>,
    limit: Option<i64>,
    offset: Option<i64>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DomainSlaPeriod {
    year: Option<i32>,
    month: Option<u32>,
    start_date: Option<String>,
    end_date: Option<String>,
    as_of: Option<DateTime<Utc>>,
    #[serde(default)]
    heatmap: bool,
    // These historically had no effect on the single-domain response.
    #[serde(rename = "limit")]
    _limit: Option<i64>,
    #[serde(rename = "offset")]
    _offset: Option<i64>,
}

async fn one(
    State(s): State<AppState>,
    _: Principal,
    Path(domain): Path<String>,
    Query(q): Query<DomainSlaPeriod>,
) -> Result<Json<Value>, ApiError> {
    let period = report_period(
        q.year,
        q.month,
        q.start_date.as_deref(),
        q.end_date.as_deref(),
        q.as_of,
        Utc::now(),
    )?;
    let mut tx = s.pool.begin().await.map_err(ApiError::storage_from)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *tx)
        .await
        .map_err(ApiError::storage_from)?;
    let report = if q.heatmap {
        let month_end = if period.custom {
            None
        } else {
            Some(report_month_end(period.start)?)
        };
        sla_report_with_projection(&mut tx, &domain, period.start, period.end, month_end, true)
            .await?
    } else {
        sla_for_period(&mut tx, &domain, period).await?
    };
    tx.commit().await.map_err(ApiError::storage_from)?;
    Ok(Json(report))
}
const DOMAIN_COMPARISON_LIMIT: usize = 8;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DomainComparison {
    domains: String,
    year: Option<i32>,
    month: Option<u32>,
    start_date: Option<String>,
    end_date: Option<String>,
    as_of: Option<DateTime<Utc>>,
}

async fn compare_domains(
    State(state): State<AppState>,
    _: Principal,
    Query(query): Query<DomainComparison>,
) -> Result<Json<Value>, ApiError> {
    let requested: Vec<_> = query
        .domains
        .split(',')
        .take(DOMAIN_COMPARISON_LIMIT + 1)
        .collect();
    if !(2..=DOMAIN_COMPARISON_LIMIT).contains(&requested.len()) {
        return Err(ApiError::new(
            axum::http::StatusCode::UNPROCESSABLE_ENTITY,
            "DOMAIN_COMPARISON_LIMIT",
            "Select 2 to 8 distinct domains",
        ));
    }
    let domains = requested
        .into_iter()
        .map(canonicalize)
        .collect::<Result<Vec<_>, _>>()?;
    let unique: std::collections::HashSet<_> = domains.iter().collect();
    if unique.len() != domains.len() {
        return Err(ApiError::validation());
    }
    let period = report_period(
        query.year,
        query.month,
        query.start_date.as_deref(),
        query.end_date.as_deref(),
        query.as_of,
        Utc::now(),
    )?;
    let mut tx = state.pool.begin().await.map_err(ApiError::storage_from)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *tx)
        .await
        .map_err(ApiError::storage_from)?;
    let mut rows = Vec::with_capacity(domains.len());
    for domain in domains {
        let data = load_sla_inputs(&mut tx, &domain, period.start, period.end)
            .await?
            .data;
        let values = report(&domain, &data, period.start, period.end);
        let incident_count = if values["observed_secs"].as_f64() == Some(0.0)
            && values["incident_count"].as_u64() == Some(0)
        {
            Value::Null
        } else {
            values["incident_count"].clone()
        };
        rows.push(json!({
            "domain":domain,
            "availability_time_pct":values["availability_time_pct"],
            "avg_latency_ms":values["avg_latency_ms"],
            "p95_latency_ms":values["p95_latency_ms"],
            "latency_sample_count":values["latency_sample_count"],
            "incident_count":incident_count,
            "incident_record_count":values["incident_record_count"],
            "incident_metrics_complete":values["incident_metrics_complete"],
            "mttr_secs":values["mttr_secs"],
            "mttr_sample_count":values["mttr_sample_count"],
            "coverage_pct":values["coverage_pct"],
            "observed_secs":values["observed_secs"],
            "eligible_secs":values["eligible_secs"],
            "completeness":values["completeness"],
        }));
    }
    tx.commit().await.map_err(ApiError::storage_from)?;
    Ok(Json(json!({
        "timezone":"Asia/Jakarta",
        "period_start":period.start,
        "period_end":period.end,
        "domains":rows,
    })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ComparisonMonths {
    baseline: String,
    period: String,
    #[serde(default)]
    equal_duration: bool,
}

fn comparison_period(
    month: &str,
    now: DateTime<Utc>,
) -> Result<(DateTime<Utc>, DateTime<Utc>), ApiError> {
    let (year, month) = month.split_once('-').ok_or_else(ApiError::validation)?;
    if year.len() != 4
        || month.len() != 2
        || !year
            .bytes()
            .chain(month.bytes())
            .all(|b| b.is_ascii_digit())
    {
        return Err(ApiError::validation());
    }
    month_period(
        Some(year.parse().map_err(|_| ApiError::validation())?),
        Some(month.parse().map_err(|_| ApiError::validation())?),
        now,
    )
}

fn metric_change(pair: Option<(f64, f64)>) -> Value {
    json!({
        "absolute":pair.map(|(before,after)| rounded(after-before)),
        "relative_pct":pair.filter(|(before,_)| *before != 0.0)
            .map(|(before,after)| rounded((after-before)/before*100.0)),
    })
}

#[derive(Default)]
struct HeatmapCell {
    eligible_secs: f64,
    observed_secs: f64,
    latency: Vec<f64>,
    incident_records: u32,
}

// Report periods start at WIB midnight; every bucket has a stable local hour.
fn hour_slices(
    anchor: DateTime<Utc>,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
) -> impl Iterator<Item = (usize, DateTime<Utc>, DateTime<Utc>)> {
    let first = (from - anchor).num_hours().max(0);
    (first..)
        .map(move |index| {
            let hour = anchor + Duration::hours(index);
            (
                index as usize,
                from.max(hour),
                to.min(hour + Duration::hours(1)),
            )
        })
        .take_while(|(_, begin, end)| begin < end)
}

fn hourly_heatmap(
    data: &Data,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
    incident_metrics_complete: bool,
) -> Value {
    use chrono::Timelike;
    let mut cells: Vec<_> = hour_slices(start, start, end)
        .map(|_| HeatmapCell::default())
        .collect();
    let exclusions = &data.sla_exclusions;
    for (from, to) in eligible_windows(&data.lives, start, end) {
        for (index, a, b) in hour_slices(start, from, to) {
            cells[index].eligible_secs += included_seconds(a, b, exclusions);
        }
    }
    let boundaries = hold_boundaries(&data.lives, end);
    for (index, sample) in data.samples.iter().enumerate() {
        let Some(life_index) = life_at(&data.lives, sample.at) else {
            continue;
        };
        let life = &data.lives[life_index];
        if !valid_sample(sample, life) || sample.online.is_none() {
            continue;
        }
        if start <= sample.at
            && sample.at < end
            && !inside_exclusion(sample.at, exclusions)
            && let Some(latency) = sample_latency(sample)
        {
            cells[(sample.at - start).num_hours() as usize]
                .latency
                .push(latency);
        }
        let stop = held_until(
            sample,
            data.samples.get(index + 1),
            life,
            boundaries[life_index].min(end),
        );
        for (index, a, b) in hour_slices(start, sample.at.max(start), stop) {
            cells[index].observed_secs += included_seconds(a, b, exclusions);
        }
    }
    for incident in &data.incidents {
        let Some(opened) = incident["started_at"]
            .as_str()
            .and_then(|at| at.parse::<DateTime<Utc>>().ok())
        else {
            continue;
        };
        let resolved = incident["resolved_at"]
            .as_str()
            .and_then(|at| at.parse::<DateTime<Utc>>().ok());
        let stop = match (
            incident["resolved"].as_bool(),
            resolved,
            incident["source"].as_str(),
        ) {
            (Some(true), Some(at), _) if at > opened => Some(at),
            (Some(false), None, Some("monitoring")) => Some(end),
            _ => None,
        };
        if let Some(stop) = stop {
            for (index, _, _) in hour_slices(start, opened.max(start), stop.min(end)) {
                cells[index].incident_records += 1;
            }
        } else if start <= opened && opened < end {
            // A legacy open or malformed interval establishes the start, not its duration.
            cells[(opened - start).num_hours() as usize].incident_records += 1;
        }
    }
    let cells: Vec<_> = cells.into_iter().enumerate().map(|(index, mut cell)| {
        let at = start + Duration::hours(index as i64);
        let local = at.with_timezone(&Jakarta);
        let full_coverage = cell.eligible_secs > 0.0 && cell.observed_secs + 0.000001 >= cell.eligible_secs
            && data.raw_removed_before.is_none_or(|cutoff| cutoff <= at)
                && data.lives.first().is_some_and(|life| life.at <= at);
        let incident_count = (cell.incident_records > 0 || (full_coverage && incident_metrics_complete))
            .then_some(cell.incident_records);
        cell.latency.sort_by(f64::total_cmp);
        json!({
            "date":local.date_naive(),"hour":local.hour(),"incident_count":incident_count,
            "eligible_secs":rounded(cell.eligible_secs),"observed_secs":rounded(cell.observed_secs),
            "p95_latency_ms":percentile(&cell.latency,0.95).map(rounded),"latency_sample_count":cell.latency.len(),
        })
    }).collect();
    json!({"timezone":"Asia/Jakarta","incident_metrics_complete":incident_metrics_complete,"cells":cells})
}

fn performance_window(data: &Data, start: DateTime<Utc>, end: DateTime<Utc>) -> Value {
    // Include the same held observations used by the monthly SLA at bucket boundaries.
    let first = data
        .samples
        .partition_point(|sample| sample.at < start - Duration::days(2));
    let last = data.samples.partition_point(|sample| sample.at < end);
    let mut stats = summarize_adjusted(
        &data.samples[first..last],
        &data.lives,
        start,
        end,
        &data.sla_exclusions,
        false,
    );
    let retained = data.raw_removed_before.is_none_or(|cutoff| cutoff <= start);
    let lifecycle_known = data.lives.first().is_some_and(|life| life.at <= start);
    stats["source_complete"] =
        json!(retained && lifecycle_known && stats["sample_identity_complete"] == true);
    stats["period_start"] = json!(start);
    stats["period_end"] = json!(end);
    stats
}

fn performance_changes(before: &Value, after: &Value) -> Value {
    let complete = before["source_complete"] == true && after["source_complete"] == true;
    let enough_latency = [before, after]
        .iter()
        .all(|stats| stats["latency_sample_count"].as_u64().unwrap_or(0) >= 5);
    let enough_coverage = [before, after].iter().all(|stats| {
        stats["coverage_pct"]
            .as_f64()
            .is_some_and(|pct| pct >= 80.0)
    });
    json!([
        performance_change(
            "p95_latency_ms",
            before,
            after,
            complete && enough_latency,
            |baseline| (baseline * 0.20).max(25.0)
        ),
        performance_change(
            "availability_time_pct",
            before,
            after,
            complete && enough_coverage,
            |_| 1.0
        ),
        performance_change("coverage_pct", before, after, complete, |_| 5.0),
    ])
}

fn performance_change(
    key: &str,
    before: &Value,
    after: &Value,
    qualified: bool,
    threshold: impl FnOnce(f64) -> f64,
) -> Value {
    let pair = before[key].as_f64().zip(after[key].as_f64());
    let change = metric_change(pair.filter(|_| qualified));
    let significant = pair
        .filter(|_| qualified)
        .zip(change["absolute"].as_f64())
        .map(|((baseline, _), delta)| delta.abs() >= threshold(baseline));
    json!({
        "metric":key, "baseline":before[key], "current":after[key],
        "absolute":change["absolute"], "relative_pct":change["relative_pct"],
        "significant":significant,
    })
}

pub(crate) async fn performance_report(
    conn: &mut PgConnection,
    domain: &str,
    period: ReportPeriod,
) -> Result<Value, ApiError> {
    use chrono::Months;
    let ReportPeriod { start, end, custom } = period;
    let (baseline_start, span) = if custom {
        (start - (end - start), end - start)
    } else {
        let previous_month = start
            .checked_sub_months(Months::new(1))
            .ok_or_else(ApiError::validation)?;
        (previous_month, (end - start).min(start - previous_month))
    };
    let baseline_end = baseline_start + span;
    let input = load_sla_inputs(conn, domain, start, end).await?;
    let summary = performance_window(&input.data, start, end);
    let comparison = performance_window(&input.data, start, start + span);
    let mut days = Vec::new();
    let mut day = start;
    while day < end {
        let next = (day + Duration::days(1)).min(end);
        let mut stats = performance_window(&input.data, day, next);
        stats["date"] = json!(day.with_timezone(&Jakarta).date_naive());
        days.push(stats);
        day = next;
    }
    drop(input);
    let baseline = load_sla_inputs(conn, domain, baseline_start, baseline_end).await?;
    let baseline = performance_window(&baseline.data, baseline_start, baseline_end);
    Ok(json!({
        "domain":domain,"summary":summary,"days":days,"baseline":baseline,"comparison":comparison,
        "changes":performance_changes(&baseline,&comparison),
    }))
}

async fn compare_sla(
    State(state): State<AppState>,
    _: Principal,
    Path(domain): Path<String>,
    Query(query): Query<ComparisonMonths>,
) -> Result<Json<Value>, ApiError> {
    let domain = canonicalize(&domain)?;
    let now = Utc::now();
    let (a, mut b) = comparison_period(&query.baseline, now)?;
    let (c, mut d) = comparison_period(&query.period, now)?;
    if a == c {
        return Err(ApiError::validation());
    }
    if query.equal_duration {
        let duration = (b - a).min(d - c);
        b = a + duration;
        d = c + duration;
    }
    let mut tx = state.pool.begin().await.map_err(ApiError::storage_from)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *tx)
        .await
        .map_err(ApiError::storage_from)?;
    let baseline = sla_report_on(&mut tx, &domain, a, b).await?;
    let period = sla_report_on(&mut tx, &domain, c, d).await?;
    tx.commit().await.map_err(ApiError::storage_from)?;

    let difference = |key: &str| {
        baseline[key]
            .as_f64()
            .zip(period[key].as_f64())
            .map(|(before, after)| rounded(after - before))
    };
    let performance_metrics = [
        "availability_time_pct",
        "coverage_pct",
        "known_down_secs",
        "p50_latency_ms",
        "p95_latency_ms",
        "p99_latency_ms",
        "started_incident_count",
        "mttr_secs",
    ];
    let mut changes = serde_json::Map::new();
    if query.equal_duration {
        for key in performance_metrics {
            let measured = key != "known_down_secs"
                || [&baseline, &period].iter().all(|report| {
                    report["observed_secs"]
                        .as_f64()
                        .is_some_and(|duration| duration > 0.0)
                });
            let pair = measured
                .then(|| baseline[key].as_f64().zip(period[key].as_f64()))
                .flatten();
            changes.insert(key.into(), metric_change(pair));
        }
    }
    let projection = |report: &Value| {
        let mut result = serde_json::Map::new();
        for key in [
            "period_start",
            "period_end",
            "sla_target_periods",
            "coverage_pct",
            "availability_time_pct",
            "eligible_secs",
            "observed_secs",
            "known_up_secs",
            "known_down_secs",
            "unknown_secs",
            "maintenance_excluded_secs",
            "calendar_excluded_secs",
            "completeness",
            "quality_reasons",
        ] {
            result.insert(key.into(), report[key].clone());
        }
        if query.equal_duration {
            for key in performance_metrics
                .into_iter()
                .chain(["latency_sample_count"])
            {
                result.insert(key.into(), report[key].clone());
            }
            if report["observed_secs"].as_f64() == Some(0.0) {
                result.insert("known_down_secs".into(), Value::Null);
            }
        }
        result
    };
    Ok(Json(json!({
        "domain":domain,"timezone":"Asia/Jakarta",
        "equal_duration":query.equal_duration,
        "duration_secs":query.equal_duration.then(|| seconds(a,b)),
        "changes":changes,
        "baseline":projection(&baseline),"period":projection(&period),
        "delta":{"availability_pp":difference("availability_time_pct"),"coverage_pp":difference("coverage_pct")},
        "method":{
            "coverage":"known time / eligible time",
            "availability":"known healthy time / known time",
            "duration":period["method"]["duration"],
            "maintenance":period["method"]["sla_maintenance"],
            "rounding_decimals":period["method"]["rounding_decimals"],
        },
    })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DeploymentWindow {
    hours: Option<i64>,
}

async fn compare_deployment(
    State(state): State<AppState>,
    _: Principal,
    Path((incident_id, marker_id)): Path<(uuid::Uuid, i64)>,
    Query(query): Query<DeploymentWindow>,
) -> Result<
    (
        [(axum::http::header::HeaderName, &'static str); 1],
        Json<Value>,
    ),
    ApiError,
> {
    let hours = query.hours.unwrap_or(24);
    if !(1..=168).contains(&hours) {
        return Err(ApiError::validation());
    }
    let mut tx = state.pool.begin().await.map_err(ApiError::storage_from)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *tx)
        .await
        .map_err(ApiError::storage_from)?;
    let (domain, version, anchor, now): (String, String, DateTime<Utc>, DateTime<Utc>) =
        sqlx::query_as(
            "SELECT i.domain,m.version,m.occurred_at,statement_timestamp()
         FROM monitor_incident_change_markers m JOIN monitor_incidents i USING(incident_id)
         JOIN monitored_domains d ON d.domain_id=i.domain_id AND d.domain=i.domain AND d.managed
         WHERE m.incident_id=$1 AND m.id=$2 AND m.change_kind='deployment'",
        )
        .bind(incident_id)
        .bind(marker_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ApiError::storage_from)?
        .ok_or_else(ApiError::not_found)?;
    let requested = Duration::hours(hours);
    let span = requested.min(now - anchor);
    if span <= Duration::zero() {
        return Err(ApiError::validation());
    }
    let start = anchor
        .checked_sub_signed(span)
        .ok_or_else(ApiError::validation)?;
    let before = sla_report_on(&mut tx, &domain, start, anchor).await?;
    let after = sla_report_on(&mut tx, &domain, anchor, anchor + span).await?;
    tx.commit().await.map_err(ApiError::storage_from)?;

    let metrics = [
        "p50_latency_ms",
        "p95_latency_ms",
        "availability_time_pct",
        "coverage_pct",
        "error_count",
        "error_rate_pct",
        "started_incident_count",
    ];
    let project = |report: &Value| {
        let mut projection = serde_json::Map::new();
        for key in metrics.into_iter().chain([
            "period_start",
            "period_end",
            "total_checks",
            "latency_sample_count",
            "completeness",
            "quality_reasons",
        ]) {
            projection.insert(key.into(), report[key].clone());
        }
        let total = report["total_checks"].as_u64().unwrap_or(0);
        let failures = report["offline_checks"].as_u64().unwrap_or(0);
        projection.insert("error_count".into(), json!((total > 0).then_some(failures)));
        projection.insert(
            "error_rate_pct".into(),
            json!(ratio(failures as f64, total as f64)),
        );
        projection
    };
    let before = project(&before);
    let after = project(&after);
    let changes = metrics
        .into_iter()
        .map(|key| {
            (
                key.to_owned(),
                metric_change(before[key].as_f64().zip(after[key].as_f64())),
            )
        })
        .collect::<serde_json::Map<_, _>>();
    Ok((
        [(axum::http::header::CACHE_CONTROL, "no-store")],
        Json(json!({
            "domain":domain,"timezone":"Asia/Jakarta","deployment_at":anchor,"version":version,
            "requested_hours":hours,"duration_secs":seconds(start,anchor),"window_shortened":span<requested,
            "before":before,"after":after,"changes":changes,
            "interpretation":"descriptive_only",
        })),
    ))
}

async fn all(
    State(s): State<AppState>,
    _: Principal,
    Query(q): Query<Month>,
) -> Result<Json<Value>, ApiError> {
    let (a, b) = month_period(q.year, q.month, Utc::now())?;
    let mut tx = s.pool.begin().await.map_err(|_| ApiError::storage())?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *tx)
        .await
        .map_err(|_| ApiError::storage())?;
    let limit = q.limit.unwrap_or(50);
    let offset = q.offset.unwrap_or(0);
    if !(1..=50).contains(&limit) || !(0..=10000).contains(&offset) {
        return Err(ApiError::validation());
    }
    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM monitored_domains WHERE managed AND retired_at IS NULL",
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(|_| ApiError::storage())?;
    let domains: Vec<String> = sqlx::query_scalar("SELECT domain FROM monitored_domains WHERE managed AND retired_at IS NULL ORDER BY domain LIMIT $1 OFFSET $2")
        .bind(limit).bind(offset).fetch_all(&mut *tx).await.map_err(|_| ApiError::storage())?;
    let mut reports = Vec::new();
    for d in domains {
        reports.push(monthly_sla_report_on(&mut tx, &d, a, b).await?)
    }
    tx.commit().await.map_err(|_| ApiError::storage())?;
    Ok(Json(
        json!({"period":a.with_timezone(&Jakarta).format("%Y-%m").to_string(),"domains":reports,"total":total,"offset":offset,"limit":limit,"next_offset":(offset+limit<total).then_some(offset+limit)}),
    ))
}
#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct IncidentQuery {
    limit: Option<usize>,
    open_only: Option<bool>,
}
async fn incident_list(
    State(s): State<AppState>,
    _: Principal,
    Path(domain): Path<String>,
    Query(q): Query<IncidentQuery>,
) -> Result<Json<Value>, ApiError> {
    let domain = canonicalize(&domain)?;
    let limit = q.limit.unwrap_or(50);
    if !(1..=500).contains(&limit) {
        return Err(ApiError::validation());
    }
    let end = Utc::now();
    let d = load(&s.pool, &domain, end - Duration::days(400), end).await?;
    let incidents: Vec<_> = d
        .incidents
        .into_iter()
        .rev()
        .filter(|i| !q.open_only.unwrap_or(false) || i["resolved"] != true)
        .take(limit)
        .collect();
    Ok(Json(
        json!({"domain":domain,"total":incidents.len(),"incidents":incidents,"limit":limit}),
    ))
}
#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Window {
    hours: Option<i64>,
    bucket_minutes: Option<i64>,
    source: Option<String>,
    start: Option<DateTime<Utc>>,
    end: Option<DateTime<Utc>>,
}
fn window(q: &Window) -> Result<(DateTime<Utc>, DateTime<Utc>, i64), ApiError> {
    bounded_window(q, 60, 30)
}

fn bounded_window(
    q: &Window,
    default_bucket: i64,
    max_days: i64,
) -> Result<(DateTime<Utc>, DateTime<Utc>, i64), ApiError> {
    let h = q.hours.unwrap_or(24);
    let bucket = q.bucket_minutes.unwrap_or(default_bucket);
    if !(1..=720).contains(&h) || !(5..=1440).contains(&bucket) {
        return Err(ApiError::validation());
    }
    let end = q.end.unwrap_or_else(Utc::now);
    let start = q.start.unwrap_or(end - Duration::hours(h));
    if start >= end
        || end - start > Duration::days(max_days)
        || end > Utc::now() + Duration::minutes(1)
    {
        return Err(ApiError::validation());
    }
    Ok((start, end, bucket))
}
async fn uptime(
    State(s): State<AppState>,
    _: Principal,
    Path(domain): Path<String>,
    Query(q): Query<Window>,
) -> Result<Json<Value>, ApiError> {
    let domain = canonicalize(&domain)?;
    let (_, end, _) = window(&q)?;
    let d = load(&s.pool, &domain, end - Duration::days(30), end).await?;
    let windows:Vec<_>=[("1h",1),("6h",6),("24h",24),("7d",168),("30d",720)].into_iter().map(|(label,h)|{let start=end-Duration::hours(h);let v=summarize(&d.samples,&d.lives,start,end);json!({"window":label,"from_ts":start,"to_ts":end,"total":v["total_checks"],"online":v["online_checks"],"uptime_pct":v["uptime_pct"],"coverage_pct":v["coverage_pct"],"availability_time_pct":v["availability_time_pct"],"known_up_secs":v["known_up_secs"],"known_down_secs":v["known_down_secs"],"sample_identity_complete":v["sample_identity_complete"],"duplicate_timestamp_count":v["duplicate_timestamp_count"],"conflicting_timestamp_count":v["conflicting_timestamp_count"],"quality_reasons":v["quality_reasons"]})}).collect();
    Ok(Json(json!({"domain":domain,"windows":windows})))
}
async fn latency(
    State(s): State<AppState>,
    _: Principal,
    Path(domain): Path<String>,
    Query(q): Query<Window>,
) -> Result<Json<Value>, ApiError> {
    let domain = canonicalize(&domain)?;
    let (start, end, _) = window(&q)?;
    let d = load(&s.pool, &domain, start, end).await?;
    let stats = summarize(&d.samples, &d.lives, start, end);
    let settings = Value::Object(s.configuration.snapshot().await.settings);
    let baseline_count = settings["latency_baseline_window"]
        .as_u64()
        .unwrap_or(10)
        .clamp(3, 1000) as usize;
    let values: Vec<_> = d
        .samples
        .iter()
        .filter(|x| {
            x.at >= start
                && x.at < end
                && life_at(&d.lives, x.at).is_some_and(|i| valid_sample(x, &d.lives[i]))
        })
        .collect();
    let mut baseline = Vec::new();
    let mut anomalies = Vec::new();
    let mut anomaly_points = Vec::new();
    let mut evaluated_count = 0;
    let mut spikes = 0;
    let mut baseline_generation = None;
    for sample in &values {
        if baseline_generation != Some(sample.generation) {
            baseline.clear();
            baseline_generation = Some(sample.generation);
        }
        if sample.online == Some(true)
            && let Some(v) = sample.latency.filter(|v| v.is_finite() && *v >= 0.0)
        {
            if let Some(decision) =
                crate::latency_anomaly::evaluate(v, &baseline, baseline_count, &settings)
            {
                evaluated_count += 1;
                if decision.triggered {
                    spikes += 1;
                    if anomaly_points.len() < 50 {
                        anomalies.push(format!(
                            "{}: {:.2}ms; threshold {:.2}ms",
                            sample.at, v, decision.threshold_ms
                        ));
                        anomaly_points.push(json!({
                            "at":sample.at,"latency_ms":rounded(v),"median_ms":rounded(decision.median_ms),
                            "mad_ms":decision.mad_ms.map(rounded),"threshold_ms":rounded(decision.threshold_ms),
                            "baseline_samples":baseline.len(),
                        }));
                    }
                }
            }
            baseline.push(v);
            if baseline.len() > baseline_count {
                baseline.remove(0);
            }
        }
    }
    let mut sorted = baseline;
    sorted.sort_by(f64::total_cmp);
    let baseline_ms = percentile(&sorted, 0.5);
    let n = values.len();
    let group = n.div_ceil(720).max(1);
    let mut points = Vec::new();
    for chunk in values.chunks(group) {
        let lat: Vec<f64> = chunk.iter().filter_map(|s| s.latency).collect();
        let known: Vec<_> = chunk.iter().filter_map(|s| s.online).collect();
        points.push(json!({"ts":chunk[0].at,"latency_ms":(!lat.is_empty()).then(||rounded(lat.iter().sum::<f64>()/lat.len() as f64)),"online":if known.is_empty(){None}else{Some(known.iter().filter(|x|**x).count()*2>=known.len())},"samples":chunk.len()}));
    }
    Ok(Json(
        json!({"domain":domain,"window":format!("{}h",q.hours.unwrap_or(24)),"period_start":start,"period_end":end,"timezone":"Asia/Jakarta","latency_sample_count":stats["latency_sample_count"],"sample_identity_complete":stats["sample_identity_complete"],"duplicate_timestamp_count":stats["duplicate_timestamp_count"],"conflicting_timestamp_count":stats["conflicting_timestamp_count"],"quality_reasons":stats["quality_reasons"],"points":points,"avg_ms":stats["avg_latency_ms"],"p50_ms":stats["p50_latency_ms"],"p95_ms":stats["p95_latency_ms"],"p99_ms":stats["p99_latency_ms"],"spike_count":spikes,"baseline_ms":baseline_ms,"anomalies":anomalies,"anomaly_points":anomaly_points,"anomaly_evaluated_count":evaluated_count,"anomaly_minimum_samples":crate::latency_anomaly::minimum_samples(baseline_count),"anomaly_window_samples":baseline_count,"anomalies_truncated":spikes>50,"anomaly_method":settings.get("latency_anomaly_method").cloned().unwrap_or(json!("mad")),"anomaly_semantics":"preceding eligible online samples within generation; F5 median/MAD or multiplier; display only, no sustained/grace delivery claim","point_resolution":if group>1{"grouped mean; no exact percentile from points"}else{"raw"}}),
    ))
}
const HISTORICAL_WEEKS: i32 = 8;
const HISTORICAL_MIN_SAMPLES: i64 = 10;
const HISTORICAL_MIN_DAYS: i64 = 3;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BaselineQuery {
    at: Option<DateTime<Utc>>,
}

async fn historical_baseline(
    State(state): State<AppState>,
    _: Principal,
    Path(domain): Path<String>,
    Query(query): Query<BaselineQuery>,
) -> Result<Json<Value>, ApiError> {
    use chrono::Timelike;
    let domain = canonicalize(&domain)?;
    let now = Utc::now();
    let at = query.at.unwrap_or(now);
    if at > now || at.year() < 1970 {
        return Err(ApiError::validation());
    }
    let local = at.with_timezone(&Jakarta);
    let hour_start = local
        .with_minute(0)
        .and_then(|time| time.with_second(0))
        .and_then(|time| time.with_nanosecond(0))
        .ok_or_else(ApiError::validation)?;
    let row = sqlx::query(include_str!("historical-latency-baseline.sql"))
        .bind(&domain)
        .bind(at)
        .bind(hour_start.with_timezone(&Utc))
        .bind(HISTORICAL_WEEKS)
        .fetch_optional(&state.pool)
        .await
        .map_err(ApiError::storage_from)?
        .ok_or_else(ApiError::not_found)?;
    let sample_count: i64 = row.get("sample_count");
    let comparable_days: i64 = row.get("comparable_days");
    let eligible: Option<bool> = row.get("eligible");
    let status = match eligible {
        None => "lifecycle_unknown",
        Some(false) => "inactive",
        Some(true)
            if sample_count < HISTORICAL_MIN_SAMPLES || comparable_days < HISTORICAL_MIN_DAYS =>
        {
            "insufficient"
        }
        Some(true) => "ready",
    };
    let median = row
        .get::<Option<f64>, _>("median_ms")
        .filter(|_| status == "ready")
        .map(rounded);
    Ok(Json(json!({
        "domain":domain,"timezone":"Asia/Jakarta","reference_at":at,"hour_start":hour_start,
        "weekday":local.weekday().num_days_from_monday(),"hour":local.hour(),
        "lookback_weeks":HISTORICAL_WEEKS,"minimum_samples":HISTORICAL_MIN_SAMPLES,
        "minimum_comparable_days":HISTORICAL_MIN_DAYS,"sample_count":sample_count,
        "comparable_days":comparable_days,"median_ms":median,"status":status,
    })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NetworkStageMonth {
    year: Option<i32>,
    month: Option<u32>,
}

async fn dns_trend(
    State(state): State<AppState>,
    _: Principal,
    Path(domain): Path<String>,
    Query(query): Query<NetworkStageMonth>,
) -> Result<Json<Value>, ApiError> {
    network_stage_trend(
        &state,
        &domain,
        query,
        "dns",
        &["DNS_FAILED", "DNS_TIMEOUT"],
        "dns_ms",
    )
    .await
}

async fn tcp_trend(
    State(state): State<AppState>,
    _: Principal,
    Path(domain): Path<String>,
    Query(query): Query<NetworkStageMonth>,
) -> Result<Json<Value>, ApiError> {
    network_stage_trend(
        &state,
        &domain,
        query,
        "connect",
        &["CONNECT_FAILED", "CONNECT_TIMEOUT"],
        "tcp_ms",
    )
    .await
}

async fn tls_trend(
    State(state): State<AppState>,
    _: Principal,
    Path(domain): Path<String>,
    Query(query): Query<NetworkStageMonth>,
) -> Result<Json<Value>, ApiError> {
    network_stage_trend(
        &state,
        &domain,
        query,
        "tls",
        &["TLS_TIMEOUT", "TLS_VERIFICATION_FAILED"],
        "tls_ms",
    )
    .await
}

async fn ttfb_trend(
    State(state): State<AppState>,
    _: Principal,
    Path(domain): Path<String>,
    Query(query): Query<NetworkStageMonth>,
) -> Result<Json<Value>, ApiError> {
    network_stage_trend(&state, &domain, query, "ttfb", &[], "ttfb_ms").await
}

async fn network_stage_trend(
    state: &AppState,
    domain: &str,
    query: NetworkStageMonth,
    failure_stage: &str,
    failure_codes: &[&str],
    timing_key: &str,
) -> Result<Json<Value>, ApiError> {
    let domain = canonicalize(domain)?;
    let (start, end) = month_period(query.year, query.month, Utc::now())?;
    let (domain_id, raw_removed_before): (uuid::Uuid, Option<DateTime<Utc>>) = sqlx::query_as(
        "SELECT domain_id, (
            SELECT CASE WHEN raw_retention_days IS NULL THEN raw_removed_before
                ELSE GREATEST(raw_removed_before,clock_timestamp()-make_interval(days=>raw_retention_days)) END
            FROM analytics_storage_state WHERE singleton
        ) FROM monitored_domains WHERE domain=$1 AND managed",
    )
    .bind(&domain)
    .fetch_optional(&state.pool)
    .await
    .map_err(ApiError::storage_from)?
    .ok_or_else(ApiError::not_found)?;
    let days = sqlx::query_scalar::<_, Value>(include_str!("network-stage-trend.sql"))
        .bind(&domain)
        .bind(domain_id)
        .bind(start)
        .bind(end)
        .bind(failure_stage)
        .bind(failure_codes)
        .bind(timing_key)
        .fetch_all(&state.pool)
        .await
        .map_err(ApiError::storage_from)?;
    let count = |key: &str| days.iter().filter_map(|day| day[key].as_u64()).sum::<u64>();
    let evidence_count = count("evidence_count");
    let failures =
        (!failure_codes.is_empty() && evidence_count > 0).then(|| count("failure_count"));
    Ok(Json(json!({
        "domain":domain,"period_start":start,"period_end":end,"timezone":"Asia/Jakarta",
        "observations":count("observations"),"evidence_count":evidence_count,
        "duration_count":count("duration_count"),"failure_count":failures,
        "raw_retention_partial":raw_removed_before.is_some_and(|cutoff| start < cutoff),
        "days":days,
    })))
}

async fn aggregated(
    State(s): State<AppState>,
    _: Principal,
    Path(domain): Path<String>,
    Query(q): Query<Window>,
) -> Result<Json<Value>, ApiError> {
    let domain = canonicalize(&domain)?;
    let source = q.source.as_deref().unwrap_or("raw");
    let aggregate = match source {
        "raw" => None,
        "hourly" => Some(("check_history_hourly", 60_i32)),
        "daily" => Some(("check_history_daily", 1440_i32)),
        _ => return Err(ApiError::validation()),
    };
    let default_bucket = if source == "daily" { 1440 } else { 60 };
    let long_window = source != "hourly" && q.bucket_minutes.unwrap_or(default_bucket) == 1440;
    let (start, end, bucket) =
        bounded_window(&q, default_bucket, if long_window { 400 } else { 30 })?;
    if aggregate.is_some_and(|(_, minutes)| bucket % i64::from(minutes) != 0) {
        return Err(ApiError::validation());
    }
    let exists: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM monitored_domains WHERE domain=$1 AND managed)",
    )
    .bind(&domain)
    .fetch_one(&s.pool)
    .await
    .map_err(|_| ApiError::storage())?;
    if !exists {
        return Err(ApiError::not_found());
    }
    let rows = if let Some((view, minutes)) = aggregate {
        // Both the CAGGs and the API use UTC-aligned buckets. Only the interior
        // can use materialized counts because the request can cut either edge.
        let sql = format!(
            "WITH edges AS (
                SELECT date_bin(make_interval(mins=>$5),$2::timestamptz,'1970-01-01 UTC') AS start_bucket,
                       date_bin(make_interval(mins=>$5),$3::timestamptz,'1970-01-01 UTC') AS end_bucket
             ), bounds AS (
                SELECT start_bucket + CASE WHEN start_bucket=$2 THEN interval '0' ELSE make_interval(mins=>$5) END AS a,
                       end_bucket AS b FROM edges
             ), combined AS (
                SELECT bucket,total,online,offline,latency_count,latency_sum,min_ms,max_ms
                  FROM {view},bounds WHERE domain=$1 AND bucket>=a AND bucket<b
                UNION ALL
                SELECT date_bin(make_interval(mins=>$5),checked_at,'1970-01-01 UTC'),
                       count(*),count(*) FILTER(WHERE http_online=true),count(*) FILTER(WHERE http_online=false),
                       count(http_latency_ms),sum(http_latency_ms),min(http_latency_ms),max(http_latency_ms)
                  FROM check_history,bounds
                 WHERE domain=$1 AND checked_at>=$2 AND checked_at<$3 AND (checked_at<a OR checked_at>=b)
                 GROUP BY 1
             )
             SELECT date_bin(make_interval(mins=>$4),bucket,'1970-01-01 UTC') AS bucket,
                    sum(total)::bigint AS total,sum(online)::bigint AS online,sum(offline)::bigint AS offline,
                    sum(latency_count)::bigint AS latency_count,sum(latency_sum)::float8 AS latency_sum,
                    min(min_ms)::float8 AS min_ms,max(max_ms)::float8 AS max_ms
               FROM combined GROUP BY 1 ORDER BY 1 LIMIT 8641"
        );
        sqlx::query(&sql)
            .bind(&domain)
            .bind(start)
            .bind(end)
            .bind(bucket as i32)
            .bind(minutes)
            .fetch_all(&s.pool)
            .await
    } else {
        sqlx::query(
            "SELECT date_bin(make_interval(mins=>$4::integer),checked_at,'1970-01-01 UTC'::timestamptz) AS bucket,count(*)::bigint AS total,count(*) FILTER(WHERE http_online=true)::bigint AS online,count(*) FILTER(WHERE http_online=false)::bigint AS offline,count(http_latency_ms)::bigint AS latency_count,sum(http_latency_ms)::float8 AS latency_sum,min(http_latency_ms)::float8 AS min_ms,max(http_latency_ms)::float8 AS max_ms FROM check_history WHERE domain=$1 AND checked_at>=$2 AND checked_at<$3 GROUP BY 1 ORDER BY 1 LIMIT 8641"
        )
        .bind(&domain)
        .bind(start)
        .bind(end)
        .bind(bucket as i32)
        .fetch_all(&s.pool)
        .await
    }
    .map_err(|_| ApiError::storage())?;
    if rows.len() > 8640 {
        return Err(bound_error());
    }
    let buckets:Vec<_>=rows.into_iter().map(|r|{let n:i64=r.get("latency_count");let sum:Option<f64>=r.get("latency_sum");let up:i64=r.get("online");let down:i64=r.get("offline");json!({"bucket":r.get::<DateTime<Utc>,_>("bucket"),"total":r.get::<i64,_>("total"),"online":up,"offline":down,"uptime_pct":ratio(up as f64,(up+down) as f64),"avg_ms":if n>0{sum.map(|s|rounded(s/n as f64))}else{None},"min_ms":r.get::<Option<f64>,_>("min_ms"),"max_ms":r.get::<Option<f64>,_>("max_ms"),"latency_count":n})}).collect();
    let raw_removed_before:Option<DateTime<Utc>>=sqlx::query_scalar("SELECT CASE WHEN raw_retention_days IS NULL THEN raw_removed_before ELSE GREATEST(raw_removed_before,clock_timestamp()-make_interval(days=>raw_retention_days)) END FROM analytics_storage_state WHERE singleton").fetch_one(&s.pool).await.map_err(|_|ApiError::storage())?;
    let mut quality_reasons = Vec::new();
    if aggregate.is_some() {
        quality_reasons.push("aggregate_refresh_dependency");
    }
    if raw_removed_before.is_some_and(|cutoff| start < cutoff) {
        quality_reasons.push("raw_retention_boundary");
    }
    Ok(Json(
        json!({"domain":domain,"from_ts":start,"to_ts":end,"bucket_minutes":bucket,"buckets":buckets,"source":source,"eligibility_applied":false,"semantics":"observation counts, not lifecycle-clipped SLA","completeness":if quality_reasons.is_empty(){"complete"}else{"partial"},"quality_reasons":quality_reasons,"raw_removed_before":raw_removed_before,"source_hint":match source {"hourly"=>"full hourly CAGG buckets plus raw partial boundaries; refresh and retained-summary completeness are not proven","daily"=>"full daily CAGG buckets plus raw partial boundaries; refresh and retained-summary completeness are not proven",_=>"available raw observation rows; a retention boundary may omit required history"}}),
    ))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Refresh {
    start: DateTime<Utc>,
    end: DateTime<Utc>,
}
async fn refresh(
    State(s): State<AppState>,
    p: Principal,
    Json(q): Json<Refresh>,
) -> Result<Json<Value>, ApiError> {
    p.require_admin()?;
    if q.start >= q.end
        || q.end - q.start > Duration::days(400)
        || q.end > Utc::now() + Duration::minutes(1)
    {
        return Err(ApiError::validation());
    }
    let _rate = s
        .operations
        .admit(crate::rate_limit::Operation::AnalyticsRefresh, p.user_id, 1)?;
    for view in ["check_history_hourly", "check_history_daily"] {
        let span = if view.ends_with("daily") { 86400 } else { 3600 };
        let a = Utc
            .timestamp_opt(q.start.timestamp().div_euclid(span) * span, 0)
            .single()
            .ok_or_else(ApiError::validation)?;
        let mut b = Utc
            .timestamp_opt(q.end.timestamp().div_euclid(span) * span, 0)
            .single()
            .ok_or_else(ApiError::validation)?;
        if b < q.end {
            b += Duration::seconds(span);
        }
        sqlx::query("CALL public.refresh_continuous_aggregate($1::regclass,$2::timestamptz,$3::timestamptz)").bind(view).bind(a).bind(b).execute(&s.pool).await.map_err(|_|ApiError::storage())?;
    }
    let mut tx = s.pool.begin().await.map_err(|_| ApiError::storage())?;
    crate::audit::record(
        &mut tx,
        &p.username,
        "analytics.refresh",
        "check_history",
        &json!({"start":q.start,"end":q.end}),
    )
    .await?;
    tx.commit().await.map_err(|_| ApiError::storage())?;
    Ok(Json(json!({"refreshed":true,"start":q.start,"end":q.end})))
}
static ANALYTICS_HTTP: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
async fn analytics_limit(
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> Result<axum::response::Response, ApiError> {
    let _permit = ANALYTICS_HTTP.try_acquire().map_err(|_| {
        ApiError::new(
            axum::http::StatusCode::TOO_MANY_REQUESTS,
            "ANALYTICS_BUSY",
            "Analytics concurrency limit reached",
        )
    })?;
    analytics_deadline(request, next).await
}
async fn analytics_deadline(
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> Result<axum::response::Response, ApiError> {
    tokio::time::timeout(std::time::Duration::from_secs(30), next.run(request))
        .await
        .map_err(|_| {
            ApiError::new(
                axum::http::StatusCode::GATEWAY_TIMEOUT,
                "ANALYTICS_TIMEOUT",
                "Analytics request exceeded deadline",
            )
        })
}
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/sla", get(all))
        .route("/analytics/domains/compare", get(compare_domains))
        .route("/sla/{domain}", get(one))
        .route("/sla/{domain}/incidents", get(incident_list))
        .route("/sla/{domain}/compare", get(compare_sla))
        .route(
            "/incidents/{incident_id}/deployments/{marker_id}/compare",
            get(compare_deployment),
        )
        .route("/timeseries/{domain}/latency", get(latency))
        .route(
            "/timeseries/{domain}/latency/baseline",
            get(historical_baseline),
        )
        .route("/timeseries/{domain}/dns", get(dns_trend))
        .route("/timeseries/{domain}/tcp", get(tcp_trend))
        .route("/timeseries/{domain}/tls", get(tls_trend))
        .route("/timeseries/{domain}/ttfb", get(ttfb_trend))
        .route("/timeseries/{domain}/uptime", get(uptime))
        .route("/timeseries/{domain}/aggregated", get(aggregated))
        .route_layer(axum::middleware::from_fn(analytics_limit))
        .merge(crate::sla_targets::router())
        .merge(crate::sla_calendars::router())
        .route(
            "/timeseries/refresh",
            post(refresh).layer(axum::middleware::from_fn(analytics_deadline)),
        )
}

/// Operator-only storage policy change. Retention requires a separately confirmed preservation decision.
pub async fn configure_storage_policies(
    pool: &PgPool,
    raw_days: Option<i32>,
    summary_days: Option<i32>,
    compression_days: Option<i32>,
    confirm_purge: bool,
) -> Result<Value, ApiError> {
    if raw_days.is_some_and(|d| !(7..=3650).contains(&d))
        || summary_days.is_some_and(|d| !(400..=7300).contains(&d))
        || compression_days.is_some_and(|d| !(1..=3650).contains(&d))
        || raw_days.zip(summary_days).is_some_and(|(r, s)| s < r)
        || raw_days.zip(compression_days).is_some_and(|(r, c)| c >= r)
    {
        return Err(ApiError::validation());
    }
    if (raw_days.is_some() || summary_days.is_some()) && !confirm_purge {
        return Err(ApiError::conflict(
            "RETENTION_CONFIRMATION_REQUIRED",
            "Retention requires an explicit preservation and deletion decision",
        ));
    }
    let mut tx = pool.begin().await.map_err(|_| ApiError::storage())?;
    for view in ["check_history_hourly", "check_history_daily"] {
        sqlx::query(
            "SELECT public.remove_continuous_aggregate_policy($1::regclass,if_exists=>true)",
        )
        .bind(view)
        .execute(&mut *tx)
        .await
        .map_err(|_| ApiError::storage())?;
        sqlx::query("SELECT public.add_continuous_aggregate_policy($1::regclass,start_offset=>make_interval(days=>$2),end_offset=>interval '1 hour',schedule_interval=>interval '1 hour')").bind(view).bind(raw_days.map_or(400,|n|n-1)).execute(&mut *tx).await.map_err(|_|ApiError::storage())?;
    }
    for (view, days) in [
        ("check_history", raw_days),
        ("check_history_hourly", summary_days),
        ("check_history_daily", summary_days),
    ] {
        sqlx::query("SELECT public.remove_retention_policy($1::regclass,if_exists=>true)")
            .bind(view)
            .execute(&mut *tx)
            .await
            .map_err(|_| ApiError::storage())?;
        if let Some(days) = days {
            sqlx::query("SELECT public.add_retention_policy($1::regclass,drop_after=>make_interval(days=>$2))").bind(view).bind(days).execute(&mut *tx).await.map_err(|_|ApiError::storage())?;
        }
    }
    sqlx::query(
        "SELECT public.remove_compression_policy('check_history'::regclass,if_exists=>true)",
    )
    .execute(&mut *tx)
    .await
    .map_err(|_| ApiError::storage())?;
    if let Some(days) = compression_days {
        sqlx::query("SELECT public.add_compression_policy('check_history'::regclass,compress_after=>make_interval(days=>$1))").bind(days).execute(&mut *tx).await.map_err(|_|ApiError::storage())?;
    }
    sqlx::query("UPDATE analytics_storage_state SET retention_enabled=$1,raw_retention_days=$2,summary_retention_days=$3,compression_after_days=$4,raw_removed_before=CASE WHEN $2::integer IS NULL THEN raw_removed_before ELSE GREATEST(raw_removed_before,clock_timestamp()-make_interval(days=>$2)) END WHERE singleton").bind(raw_days.is_some()).bind(raw_days).bind(summary_days).bind(compression_days).execute(&mut *tx).await.map_err(|_|ApiError::storage())?;
    crate::audit::record(&mut tx,"operator","analytics.storage_policy","check_history",&json!({"raw_days":raw_days,"summary_days":summary_days,"compression_days":compression_days,"confirmed":confirm_purge})).await?;
    tx.commit().await.map_err(|_| ApiError::storage())?;
    Ok(
        json!({"raw_retention_days":raw_days,"summary_retention_days":summary_days,"compression_after_days":compression_days,"retention_confirmed":confirm_purge}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    fn t(s: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc)
    }
    #[test]
    fn custom_reporting_uses_inclusive_jakarta_dates_and_pins_partial_days() {
        let now = t("2026-12-01T03:45:00Z");
        let dates =
            |start, end, cutoff| report_period(None, None, Some(start), Some(end), cutoff, now);
        let full = dates("2026-11-01", "2026-11-30", None).unwrap();
        assert_eq!(full.start, t("2026-10-31T17:00:00Z"));
        assert_eq!(full.end, t("2026-11-30T17:00:00Z"));
        let today = dates("2026-12-01", "2026-12-01", None).unwrap();
        assert_eq!(today.end, now);
        let cutoff = t("2026-12-01T03:30:00Z");
        assert_eq!(
            dates("2026-12-01", "2026-12-01", Some(cutoff)).unwrap().end,
            cutoff
        );
        assert!(dates("2026-11-01", "2026-12-01", None).is_ok()); // 31 calendar days.
        for (start, end) in [
            ("2026-10-31", "2026-12-01"),
            ("2026-11-30", "2026-11-29"),
            ("2026-11-30", "2026-12-02"),
            ("2026-11-1", "2026-11-02"),
            ("2026-11-01", "2026-11-31"),
        ] {
            assert!(dates(start, end, None).is_err(), "{start} - {end}");
        }
        assert!(dates("2026-12-01", "2026-12-01", Some(now + Duration::seconds(1))).is_err());
        assert!(dates("2026-12-01", "2026-12-01", Some(t("2026-11-30T16:59:59Z"))).is_err());
        assert!(
            report_period(
                Some(2026),
                None,
                Some("2026-11-01"),
                Some("2026-11-02"),
                None,
                now
            )
            .is_err()
        );
        assert!(report_period(None, None, Some("2026-11-01"), None, None, now).is_err());
    }
    #[test]
    fn error_budget_projects_month_end_with_maintenance_and_observation_guards() {
        let cutoff = t("2026-12-31T14:00:00Z");
        let end = cutoff + Duration::hours(3);
        let exclusions = [(
            cutoff + Duration::minutes(15),
            cutoff + Duration::minutes(45),
        )];
        let mut report = json!({
            "observed_secs":7200.0,"eligible_secs":7200.0,"total_checks":120,
            "error_budget":{"used_secs":360.0,"allowed_secs":216.0,"partial_observations":false},
        });
        let project =
            |report: &Value| error_budget_projection(report, cutoff, end, Some(97.0), &exclusions);
        let risk = project(&report);
        assert_eq!(risk["status"], "at_risk");
        assert_eq!(risk["projected_period_budget_secs"], 486.0);
        assert_eq!(
            risk["projected_exhaustion_at"],
            json!(cutoff + Duration::minutes(72))
        );
        assert_eq!(
            error_budget_projection(&report, end, end, Some(97.0), &[])["status"],
            "period_closed"
        );
        assert_eq!(
            error_budget_projection(&report, cutoff, end, None, &[])["status"],
            "unavailable"
        );

        report["error_budget"]["used_secs"] = json!(100.0);
        assert_eq!(project(&report)["status"], "within_period");
        report["observed_secs"] = json!(3599.0);
        assert_eq!(project(&report)["reason"], "insufficient_observations");
        report["observed_secs"] = json!(7200.0);
        report["error_budget"]["partial_observations"] = json!(true);
        assert!(project(&report)["projected_exhaustion_at"].is_null());
        report["error_budget"]["used_secs"] = json!(487.0);
        assert_eq!(project(&report)["status"], "exceeded");
        report["error_budget"] = json!({"used_secs":0.0,"allowed_secs":0.0});
        assert_eq!(
            error_budget_projection(&report, cutoff, end, Some(100.0), &[])["status"],
            "at_limit"
        );
    }
    fn sample(
        base: DateTime<Utc>,
        offset: i64,
        online: Option<bool>,
        latency: Option<f64>,
        generation: i64,
    ) -> Sample {
        Sample {
            at: base + Duration::seconds(offset),
            online,
            latency,
            generation: Some(generation),
            http_observation: None,
        }
    }
    #[test]
    fn coverage_gaps_split_around_known_time_maintenance_and_pause() {
        let start = t("2026-11-01T00:00:00Z");
        let at = |n| start + Duration::seconds(n);
        let lives = [
            Life {
                at: start,
                eligible: true,
                interval: 60,
                generation: 1,
            },
            Life {
                at: at(300),
                eligible: false,
                interval: 60,
                generation: 2,
            },
            Life {
                at: at(360),
                eligible: true,
                interval: 60,
                generation: 3,
            },
        ];
        let samples = [
            sample(start, 20, Some(true), None, 1),
            sample(start, 80, None, None, 1),
            sample(start, 160, Some(false), None, 1),
            sample(start, 420, Some(true), None, 3),
        ];
        let summary = summarize_adjusted(
            &samples,
            &lives,
            start,
            at(600),
            &[(at(100), at(140)), (at(480), at(500))],
            true,
        );
        assert_eq!(summary["coverage_pct"], 58.3333);
        assert_eq!(summary["known_up_secs"], 160.0);
        assert_eq!(summary["known_down_secs"], 120.0);
        assert_eq!(summary["unknown_secs"], 200.0);
        assert_eq!(summary["observed_secs"], 280.0);
        let expected: Vec<_> = [
            (0, 20),
            (80, 100),
            (140, 160),
            (280, 300),
            (360, 420),
            (540, 600),
        ]
        .into_iter()
        .map(|(a, b)| json!({"period_start":at(a),"period_end":at(b),"duration_secs":(b-a) as f64}))
        .collect();
        assert_eq!(summary["no_data_periods"], json!(expected));
        assert_eq!(summary["no_data_period_count"], 6);

        let mut gaps = CoverageGaps::default();
        for n in 0..=(COVERAGE_GAP_LIMIT as i64) {
            gaps.append(at(n * 4), at(n * 4 + 1));
            gaps.append(at(n * 4 + 1), at(n * 4 + 2));
        }
        assert_eq!(gaps.count, COVERAGE_GAP_LIMIT + 1);
        assert_eq!(gaps.periods.len(), COVERAGE_GAP_LIMIT);
        assert_eq!(
            gaps.periods.last().unwrap().1,
            at((COVERAGE_GAP_LIMIT as i64 - 1) * 4 + 2)
        );
    }

    #[test]
    fn month_half_open_jakarta_leap_year_and_future_validation() {
        let (a, b) = month_period(Some(2026), Some(11), t("2026-12-15T00:00:00Z")).unwrap();
        assert_eq!(a, t("2026-10-31T17:00:00Z"));
        assert_eq!(b, t("2026-11-30T17:00:00Z"));
        let (a, b) = month_period(Some(2024), Some(2), t("2025-01-01T00:00:00Z")).unwrap();
        assert_eq!((b - a).num_days(), 29);
        assert!(month_period(Some(2026), Some(13), Utc::now()).is_err());
        assert!(month_period(Some(2200), Some(1), Utc::now()).is_err());
    }
    #[test]
    fn independent_synthetic_oracle_clips_pause_unknown_and_overlap() {
        let start = t("2026-10-31T17:00:00Z");
        let end = start + Duration::seconds(600);
        let lives = vec![
            Life {
                at: start - Duration::days(1),
                eligible: true,
                interval: 60,
                generation: 1,
            },
            Life {
                at: start + Duration::seconds(240),
                eligible: false,
                interval: 60,
                generation: 2,
            },
            Life {
                at: start + Duration::seconds(360),
                eligible: true,
                interval: 60,
                generation: 3,
            },
        ];
        let samples = vec![
            sample(start, -30, Some(false), None, 1),
            sample(start, 30, Some(true), Some(80.0), 1),
            sample(start, 180, Some(false), None, 1),
            sample(start, 250, Some(true), Some(999.0), 2),
            sample(start, 360, Some(true), Some(120.0), 3),
            sample(start, 540, Some(false), None, 3),
            sample(start, 600, Some(true), Some(800.0), 3),
        ];
        let incidents = vec![
            json!({"started_at":start-Duration::seconds(30),"resolved_at":start+Duration::seconds(30),"resolved":true}),
            json!({"started_at":start+Duration::seconds(180),"resolved_at":start+Duration::seconds(360),"resolved":true}),
            json!({"started_at":start+Duration::seconds(540),"resolved_at":null,"resolved":false}),
        ];
        let r = report(
            "oracle.invalid",
            &Data {
                samples,
                lives,
                incidents,
                raw_removed_before: None,
                sla_exclusions: vec![],
            },
            start,
            end,
        );
        for (key, expected) in [
            ("total_checks", 4.0),
            ("uptime_pct", 50.0),
            ("eligible_secs", 480.0),
            ("known_up_secs", 240.0),
            ("known_down_secs", 150.0),
            ("unknown_secs", 90.0),
            ("coverage_pct", 81.25),
            ("availability_time_pct", 61.5385),
            ("latency_sample_count", 2.0),
            ("avg_latency_ms", 100.0),
            ("p50_latency_ms", 100.0),
            ("p95_latency_ms", 118.0),
            ("p99_latency_ms", 119.6),
            ("mttr_secs", 105.0),
            ("mtbf_secs", 120.0),
            ("incident_count", 3.0),
            ("started_incident_count", 2.0),
            ("open_incidents", 1.0),
        ] {
            assert!(
                (r[key].as_f64().unwrap() - expected).abs() < 0.00005,
                "{key}: {}",
                r[key]
            );
        }
        assert!(r["incidents"][2]["duration_secs"].is_null());
        assert_eq!(r["completeness"], "complete");
    }
    #[test]
    fn no_data_unknown_and_expired_lifecycle_never_invent_uptime() {
        let a = t("2026-11-01T00:00:00Z");
        let b = a + Duration::hours(1);
        let l = vec![Life {
            at: a,
            eligible: true,
            interval: 60,
            generation: 1,
        }];
        let r = summarize(&[], &l, a, b);
        assert!(r["uptime_pct"].is_null());
        assert_eq!(r["coverage_pct"], 0.0);
        assert!(r["availability_time_pct"].is_null());
        let r = summarize(&[sample(a, 0, Some(true), Some(10.0), 1)], &l, a, b);
        assert_eq!(r["known_up_secs"], 120.0);
        assert_eq!(r["unknown_secs"], 3480.0);
        let r = summarize(&[], &[], a, b);
        assert!(r["coverage_pct"].is_null());
        let data = Data {
            samples: vec![],
            lives: l,
            incidents: vec![],
            raw_removed_before: Some(a + Duration::minutes(1)),
            sla_exclusions: vec![],
        };
        assert_eq!(report("x", &data, a, b)["completeness"], "partial");
    }
    #[test]
    fn metadata_event_preserves_hold_but_pause_and_generation_clip_it() {
        let a = t("2026-11-01T00:00:00Z");
        let mut lives = vec![
            Life {
                at: a,
                eligible: true,
                interval: 60,
                generation: 1,
            },
            Life {
                at: a + Duration::seconds(30),
                eligible: true,
                interval: 60,
                generation: 1,
            },
        ];
        let samples = vec![sample(a, 0, Some(true), Some(100.0), 1)];
        assert_eq!(
            summarize(&samples, &lives, a, a + Duration::seconds(300))["known_up_secs"],
            120.0
        );
        lives.push(Life {
            at: a + Duration::seconds(90),
            eligible: false,
            interval: 60,
            generation: 2,
        });
        assert_eq!(
            summarize(&samples, &lives, a, a + Duration::seconds(300))["known_up_secs"],
            90.0
        );
    }
    #[test]
    fn continuous_percentile_and_query_bounds() {
        assert_eq!(percentile(&[10.0, 20.0, 30.0, 40.0], 0.95), Some(38.5));
        assert!(percentile(&[], 0.95).is_none());
        assert!(
            window(&Window {
                hours: Some(721),
                ..Default::default()
            })
            .is_err()
        );
        assert!(
            window(&Window {
                start: Some(t("2026-01-01T00:00:00Z")),
                end: Some(t("2026-03-01T00:00:00Z")),
                ..Default::default()
            })
            .is_err()
        );
    }
    #[test]
    fn import_boundary_identity_fixtures_do_not_guess_episode_counts() {
        let cases: Value =
            serde_json::from_str(include_str!("../tests/fixtures/phase7-identity.json")).unwrap();
        let a = t("2026-11-01T00:00:00Z");
        let b = a + Duration::seconds(300);
        for case in cases.as_array().unwrap() {
            let lives = vec![Life {
                at: a - Duration::days(1),
                eligible: true,
                interval: 60,
                generation: 1,
            }];
            let samples = vec![
                sample(a, 0, Some(true), Some(100.0), 1),
                sample(a, 60, Some(false), None, 1),
                sample(a, 120, Some(true), Some(100.0), 1),
            ];
            let incidents=case["incidents"].as_array().unwrap().iter().enumerate().map(|(n,i)|{let closed=i["end"].as_i64();json!({"id":format!("fixture-{n}"),"source":i["source"],"started_at":a+Duration::seconds(i["start"].as_i64().unwrap()),"resolved_at":closed.map(|v|a+Duration::seconds(v)),"resolved":closed.is_some(),"trigger_reason":"fixture"})}).collect();
            let r = report(
                "identity.invalid",
                &Data {
                    samples,
                    lives,
                    incidents,
                    raw_removed_before: None,
                    sla_exclusions: vec![],
                },
                a,
                b,
            );
            for (key, expected) in case["expected"].as_object().unwrap() {
                assert_eq!(&r[key], expected, "case {} key {key}", case["name"]);
            }
            assert_eq!(r["known_up_secs"], 180.0);
            assert_eq!(r["known_down_secs"], 60.0);
            assert!(
                r["incidents"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(|i| i["source"].is_string())
            );
            if let Some(reason) = case["reason"].as_str() {
                assert!(
                    r["quality_reasons"]
                        .as_array()
                        .unwrap()
                        .contains(&json!(reason))
                );
                for field in [
                    "incident_count",
                    "started_incident_count",
                    "open_incidents",
                    "mttr_secs",
                    "mtbf_secs",
                ] {
                    assert!(r[field].is_null(), "{} should be suppressed", field);
                }
            }
        }
    }
    #[test]
    fn duplicate_timestamps_are_diagnosed_without_reweighting_or_summing_duration() {
        let a = t("2026-11-01T00:00:00Z");
        let b = a + Duration::seconds(240);
        let lives = vec![Life {
            at: a - Duration::days(1),
            eligible: true,
            interval: 60,
            generation: 1,
        }];
        let samples = vec![
            sample(a, 0, Some(true), Some(100.0), 1),
            sample(a, 0, Some(false), Some(200.0), 1),
            sample(a, 60, Some(true), Some(100.0), 1),
            sample(a, 60, Some(true), Some(100.0), 1),
        ];
        let r = report(
            "duplicates.invalid",
            &Data {
                samples,
                lives,
                incidents: vec![],
                raw_removed_before: None,
                sla_exclusions: vec![],
            },
            a,
            b,
        );
        assert_eq!(r["sample_identity_complete"], false);
        assert_eq!(r["duplicate_timestamp_count"], 2);
        assert_eq!(r["conflicting_timestamp_count"], 1);
        assert_eq!(r["total_checks"], 4);
        assert_eq!(r["uptime_pct"], 75.0);
        assert_eq!(r["known_down_secs"], 60.0);
        assert_eq!(r["known_up_secs"], 120.0);
        assert_eq!(r["completeness"], "partial");
        assert_eq!(r["incident_metrics_complete"], true);
        assert_eq!(r["incident_count"], 0);
    }
    async fn state(pool: PgPool) -> AppState {
        use std::{collections::BTreeMap, sync::Arc};
        AppState::new(
            pool,
            Arc::new(
                crate::auth::AuthService::new(crate::auth::AuthOptions {
                    signing_keys: BTreeMap::from([("test".into(), vec![17; 32])]),
                    active_kid: "test".into(),
                    issuer: "test".into(),
                    audience: "test".into(),
                    argon2_enabled: false,
                    ttl_seconds: 3600,
                })
                .unwrap(),
            ),
            Arc::new(
                crate::configuration::ConfigurationService::new([23; 32], "test".into()).unwrap(),
            ),
        )
    }
    fn principal() -> Principal {
        Principal {
            user_id: uuid::Uuid::new_v4(),
            username: "owner".into(),
            role: "admin".into(),
            auth_revision: 1,
            session_id: None,
        }
    }
    #[tokio::test]
    #[ignore = "requires isolated phase3_ PostgreSQL database"]
    async fn monthly_sla_supports_more_than_fifty_domains() {
        use sqlx::postgres::PgPoolOptions;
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
        let schema = format!("analytics_{}", uuid::Uuid::new_v4().simple());
        sqlx::query(&format!("CREATE SCHEMA {schema}"))
            .execute(&admin)
            .await
            .unwrap();
        let search = schema.clone();
        let pool = PgPoolOptions::new()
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
        sqlx::query("INSERT INTO monitored_domains(domain,added_at) SELECT 'sla-'||n||'.example',clock_timestamp() FROM generate_series(1,60) n").execute(&pool).await.unwrap();
        let app = state(pool.clone()).await;
        let Json(page) = all(State(app), principal(), Query(Month::default()))
            .await
            .unwrap();
        assert_eq!(page["total"], 60);
        assert_eq!(page["domains"].as_array().unwrap().len(), 50);
        assert_eq!(page["next_offset"], 50);
        let Json(last) = all(
            State(state(pool.clone()).await),
            principal(),
            Query(Month {
                offset: Some(50),
                ..Month::default()
            }),
        )
        .await
        .unwrap();
        assert_eq!(last["domains"].as_array().unwrap().len(), 10);
        assert!(last["next_offset"].is_null());
        let first_names: std::collections::HashSet<_> = page["domains"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["domain"].as_str().unwrap())
            .collect();
        assert!(
            last["domains"]
                .as_array()
                .unwrap()
                .iter()
                .all(|r| !first_names.contains(r["domain"].as_str().unwrap()))
        );
        assert!(
            all(
                State(state(pool.clone()).await),
                principal(),
                Query(Month {
                    limit: Some(51),
                    ..Month::default()
                })
            )
            .await
            .is_err()
        );
        pool.close().await;
        sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
            .execute(&admin)
            .await
            .unwrap();
    }
    async fn verify_long_range_daily_aggregation(pool: &PgPool, app: &AppState) {
        sqlx::raw_sql(
            "INSERT INTO monitored_domains(domain,added_at) VALUES('long-range.invalid','2025-01-01 UTC');
             INSERT INTO check_history(domain,checked_at,http_online,http_latency_ms)
             SELECT 'long-range.invalid',checked_at,online,latency FROM (VALUES
                ('2025-01-31 16:59:59.999999+00'::timestamptz,false,999),
                ('2025-01-31 17:00+00',true,10),
                ('2025-02-01 00:00+00',false,30),
                ('2025-02-01 12:00+00',true,20),
                ('2025-02-01 23:59:59.999999+00',false,50),
                ('2025-02-02 00:00+00',false,NULL),
                ('2025-02-05 12:00+00',NULL,NULL),
                ('2025-04-30 16:59:59.999999+00',true,40),
                ('2025-04-30 17:00+00',false,999)
             ) AS rows(checked_at,online,latency)",
        )
        .execute(pool)
        .await
        .unwrap();

        let start = t("2025-01-31T17:00:00Z"); // 1 February 00:00 WIB
        let end = t("2025-04-30T17:00:00Z"); // 1 May 00:00 WIB
        let _ = refresh(
            State(app.clone()),
            principal(),
            Json(Refresh { start, end }),
        )
        .await
        .unwrap();

        async fn query(
            app: &AppState,
            start: DateTime<Utc>,
            end: DateTime<Utc>,
            source: &str,
        ) -> Value {
            aggregated(
                State(app.clone()),
                principal(),
                Path("long-range.invalid".into()),
                Query(Window {
                    start: Some(start),
                    end: Some(end),
                    bucket_minutes: (source == "raw").then_some(1440),
                    source: Some(source.into()),
                    ..Default::default()
                }),
            )
            .await
            .unwrap()
            .0
        }
        let daily = query(app, start, end, "daily").await;
        assert_eq!(
            daily["buckets"],
            query(app, start, end, "raw").await["buckets"]
        );
        assert_eq!(daily["bucket_minutes"], 1440);
        assert_eq!(daily["completeness"], "partial");
        assert_eq!(
            daily["quality_reasons"],
            json!(["aggregate_refresh_dependency"])
        );
        let buckets = daily["buckets"].as_array().unwrap();
        assert_eq!(buckets.len(), 5);
        assert_eq!(buckets[0]["total"], 1);
        assert_eq!(buckets[0]["avg_ms"], 10.0);
        assert_eq!(buckets[1]["total"], 3);
        assert_eq!(buckets[1]["online"], 1);
        assert_eq!(buckets[1]["offline"], 2);
        assert_eq!(buckets[1]["avg_ms"], 33.3333);
        assert_eq!(buckets[1]["uptime_pct"], 33.3333);
        assert_eq!(buckets[2]["uptime_pct"], 0.0);
        assert!(buckets[2]["avg_ms"].is_null());
        assert_eq!(buckets[3]["total"], 1);
        assert!(buckets[3]["uptime_pct"].is_null());
        assert_eq!(buckets[4]["total"], 1);
        assert_eq!(buckets[4]["avg_ms"], 40.0);

        for (a, b, expected) in [
            ("2025-02-01T00:00:00Z", "2025-02-02T00:00:00Z", 1),
            ("2025-02-01T06:00:00Z", "2025-02-01T18:00:00Z", 1),
            ("2025-02-03T00:00:00Z", "2025-02-05T00:00:00Z", 0),
        ] {
            let a = t(a);
            let b = t(b);
            let actual = query(app, a, b, "daily").await;
            assert_eq!(actual["buckets"], query(app, a, b, "raw").await["buckets"]);
            assert_eq!(actual["buckets"].as_array().unwrap().len(), expected);
        }

        // Backfill a missing day inside the already materialized range.
        sqlx::query("INSERT INTO check_history(domain,checked_at,http_online,http_latency_ms) VALUES('long-range.invalid','2025-02-04 12:00 UTC',false,60)")
            .execute(pool)
            .await
            .unwrap();
        let backfill_start = t("2025-02-04T00:00:00Z");
        let _ = refresh(
            State(app.clone()),
            principal(),
            Json(Refresh {
                start: backfill_start,
                end: backfill_start + Duration::days(1),
            }),
        )
        .await
        .unwrap();
        let updated = query(app, start, end, "daily").await;
        assert_eq!(
            updated["buckets"],
            query(app, start, end, "raw").await["buckets"]
        );
        assert_eq!(updated["buckets"][3]["offline"], 1);
        assert_eq!(updated["buckets"][3]["avg_ms"], 60.0);
    }

    #[tokio::test]
    #[ignore = "requires isolated phase3_ PostgreSQL database"]
    async fn timescale_historical_recent_partial_refresh_compression_and_retention_safety() {
        use sqlx::postgres::PgPoolOptions;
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
        let schema = format!("analytics_{}", uuid::Uuid::new_v4().simple());
        sqlx::query(&format!("CREATE SCHEMA {schema}"))
            .execute(&admin)
            .await
            .unwrap();
        let search = schema.clone();
        let pool = PgPoolOptions::new()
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
        let id = uuid::Uuid::new_v4();
        sqlx::query("INSERT INTO monitored_domains(domain,domain_id,added_at) VALUES('aggregate.invalid',$1,'2026-09-01 UTC')").bind(id).execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO monitor_lifecycle_events(domain_id,generation,effective_at,is_active,in_use,retired,interval_seconds,actor) VALUES($1,1,'2026-09-01 UTC',true,true,false,60,'test')").bind(id).execute(&pool).await.unwrap();
        for (stamp, online, latency) in [
            ("2026-10-10T10:16:00Z", Some(true), Some(10.0)),
            ("2026-10-10T10:59:00Z", Some(false), Some(20.0)),
            ("2026-10-10T11:00:00Z", Some(true), Some(30.0)),
            ("2026-10-10T11:59:00Z", None, None),
            ("2026-10-10T12:44:00Z", Some(true), Some(50.0)),
            ("2026-10-10T12:45:00Z", Some(true), Some(90.0)),
        ] {
            sqlx::query("INSERT INTO check_history(domain,domain_id,generation,checked_at,http_online,http_latency_ms,completed_at) VALUES('aggregate.invalid',$1,1,$2,$3,$4,clock_timestamp())").bind(id).bind(t(stamp)).bind(online).bind(latency).execute(&pool).await.unwrap();
        }
        let app = state(pool.clone()).await;
        verify_long_range_daily_aggregation(&pool, &app).await;
        let a = t("2026-10-10T10:15:00Z");
        let b = t("2026-10-10T12:45:00Z");
        let _ = refresh(
            State(app.clone()),
            principal(),
            Json(Refresh {
                start: t("2026-10-01T00:00:00Z"),
                end: t("2026-11-01T00:00:00Z"),
            }),
        )
        .await
        .unwrap();
        async fn buckets(
            app: &AppState,
            a: DateTime<Utc>,
            b: DateTime<Utc>,
            source: &str,
        ) -> Value {
            aggregated(
                State(app.clone()),
                principal(),
                Path("aggregate.invalid".into()),
                Query(Window {
                    start: Some(a),
                    end: Some(b),
                    bucket_minutes: Some(60),
                    source: Some(source.into()),
                    ..Default::default()
                }),
            )
            .await
            .unwrap()
            .0["buckets"]
                .clone()
        }
        assert_eq!(
            buckets(&app, a, b, "raw").await,
            buckets(&app, a, b, "hourly").await
        );
        sqlx::query("INSERT INTO check_history(domain,domain_id,generation,checked_at,http_online,http_latency_ms) VALUES('aggregate.invalid',$1,1,'2026-10-10 11:15 UTC',true,70)").bind(id).execute(&pool).await.unwrap();
        let _ = refresh(
            State(app.clone()),
            principal(),
            Json(Refresh {
                start: a - Duration::hours(1),
                end: b + Duration::hours(1),
            }),
        )
        .await
        .unwrap();
        assert_eq!(
            buckets(&app, a, b, "raw").await,
            buckets(&app, a, b, "hourly").await
        );
        let r = sla_report(&pool, "aggregate.invalid", a, b).await.unwrap();
        assert_eq!(r["raw_checks"], 6);
        let p95:Option<f64>=sqlx::query_scalar("SELECT percentile_cont(0.95) WITHIN GROUP (ORDER BY http_latency_ms) FROM check_history WHERE domain='aggregate.invalid' AND checked_at>=$1 AND checked_at<$2").bind(a).bind(b).fetch_one(&pool).await.unwrap();
        assert_eq!(r["p95_latency_ms"], json!(p95.map(rounded)));
        let recent = Utc::now() - Duration::hours(1);
        sqlx::query("INSERT INTO check_history(domain,domain_id,generation,checked_at,http_online,http_latency_ms) VALUES('aggregate.invalid',$1,1,$2,true,100)").bind(id).bind(recent).execute(&pool).await.unwrap();
        let now = Utc::now();
        assert_eq!(
            buckets(&app, now - Duration::hours(2), now, "raw").await,
            buckets(&app, now - Duration::hours(2), now, "hourly").await
        );
        let before = buckets(&app, a, b, "raw").await;
        let chunks:Vec<String>=sqlx::query_scalar("SELECT c::text FROM public.show_chunks('check_history'::regclass,older_than=>'2026-11-01 UTC'::timestamptz) AS c").fetch_all(&pool).await.unwrap();
        assert!(!chunks.is_empty());
        for c in chunks {
            sqlx::query("SELECT public.compress_chunk($1::regclass,if_not_compressed=>true)")
                .bind(c)
                .execute(&pool)
                .await
                .unwrap();
        }
        assert_eq!(before, buckets(&app, a, b, "raw").await);
        let jobs:i64=sqlx::query_scalar("SELECT count(*) FROM timescaledb_information.jobs WHERE hypertable_schema=$1 AND proc_name IN ('policy_retention','policy_compression')").bind(&schema).fetch_one(&pool).await.unwrap();
        assert_eq!(jobs, 0);
        sqlx::query("INSERT INTO incidents(domain,started_at,resolved,trigger_reason) VALUES('aggregate.invalid',$1,false,'imported open')").bind(a-Duration::hours(1)).execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO monitor_incidents(incident_id,domain_id,domain,opening_generation,opening_seq,opened_at,trigger_reason,resolved_at,resolved) VALUES($1,$2,'aggregate.invalid',1,1,$3,'runtime repaired',$4,true)").bind(uuid::Uuid::new_v4()).bind(id).bind(a+Duration::seconds(30)).bind(a+Duration::seconds(60)).execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO check_history(domain,domain_id,generation,checked_at,http_online,http_latency_ms) VALUES('aggregate.invalid',$1,1,'2026-10-10 10:16 UTC',false,10)").bind(id).execute(&pool).await.unwrap();
        let guarded = sla_report(&pool, "aggregate.invalid", a, b).await.unwrap();
        assert_eq!(guarded["incident_metrics_complete"], false);
        assert_eq!(guarded["incident_record_count"], 2);
        assert!(guarded["incident_count"].is_null());
        assert_eq!(guarded["sample_identity_complete"], false);
        assert_eq!(guarded["duplicate_timestamp_count"], 1);
        assert_eq!(guarded["conflicting_timestamp_count"], 1);
        let sources: Vec<_> = guarded["incidents"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["source"].as_str().unwrap())
            .collect();
        assert!(sources.contains(&"legacy_import") && sources.contains(&"monitoring"));
        let before_loss = buckets(&app, a, b, "raw").await;
        let preserved_cagg:i64=sqlx::query_scalar("SELECT COALESCE(sum(total),0)::bigint FROM check_history_hourly WHERE domain='aggregate.invalid' AND bucket='2026-10-10 10:00 UTC'").fetch_one(&pool).await.unwrap();
        assert!(preserved_cagg > 0);
        let cutoff = t("2026-10-10T11:00:00Z");
        let removed=sqlx::query("DELETE FROM check_history WHERE domain='aggregate.invalid' AND checked_at>=$1 AND checked_at<$2").bind(a).bind(cutoff).execute(&pool).await.unwrap();
        assert!(removed.rows_affected() >= 2);
        sqlx::query("UPDATE analytics_storage_state SET raw_removed_before=$1 WHERE singleton")
            .bind(cutoff)
            .execute(&pool)
            .await
            .unwrap();
        let after_loss = buckets(&app, a, b, "raw").await;
        assert_ne!(before_loss, after_loss);
        assert_eq!(after_loss, buckets(&app, a, b, "hourly").await);
        let after_cagg:i64=sqlx::query_scalar("SELECT COALESCE(sum(total),0)::bigint FROM check_history_hourly WHERE domain='aggregate.invalid' AND bucket='2026-10-10 10:00 UTC'").fetch_one(&pool).await.unwrap();
        assert_eq!(preserved_cagg, after_cagg);
        for source in ["raw", "hourly"] {
            let response = aggregated(
                State(app.clone()),
                principal(),
                Path("aggregate.invalid".into()),
                Query(Window {
                    start: Some(a),
                    end: Some(b),
                    bucket_minutes: Some(60),
                    source: Some(source.into()),
                    ..Default::default()
                }),
            )
            .await
            .unwrap()
            .0;
            assert_eq!(response["completeness"], "partial");
            assert!(
                response["quality_reasons"]
                    .as_array()
                    .unwrap()
                    .contains(&json!("raw_retention_boundary"))
            );
            assert_eq!(response["raw_removed_before"], json!(cutoff));
            assert!(response["source_hint"].is_string());
            if source == "hourly" {
                assert!(
                    response["quality_reasons"]
                        .as_array()
                        .unwrap()
                        .contains(&json!("aggregate_refresh_dependency"))
                );
            }
        }
        assert!(
            configure_storage_policies(&pool, Some(30), Some(400), Some(7), false)
                .await
                .is_err()
        );
        configure_storage_policies(&pool, Some(30), Some(400), Some(7), true)
            .await
            .unwrap();
        let jobs:i64=sqlx::query_scalar("SELECT count(*) FROM timescaledb_information.jobs WHERE hypertable_schema=$1 AND proc_name IN ('policy_retention','policy_compression')").bind(&schema).fetch_one(&pool).await.unwrap();
        assert!(jobs >= 2);
        configure_storage_policies(&pool, None, None, None, false)
            .await
            .unwrap();
        sqlx::query("INSERT INTO incidents(domain,started_at,resolved_at,resolved,duration_secs,trigger_reason) VALUES('aggregate.invalid',$1,$2,true,17,'legacy stored duration')").bind(a+Duration::seconds(100)).bind(a+Duration::seconds(140)).execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO monitor_incidents(incident_id,domain_id,domain,opening_generation,opening_seq,opened_at,trigger_reason,resolved) VALUES($1,$2,'aggregate.invalid',1,2,$3,'runtime open',false)").bind(uuid::Uuid::new_v4()).bind(id).bind(a+Duration::seconds(150)).execute(&pool).await.unwrap();
        let listed = incident_list(
            State(app.clone()),
            principal(),
            Path("aggregate.invalid".into()),
            Query(IncidentQuery::default()),
        )
        .await
        .unwrap()
        .0;
        assert_eq!(listed["total"], 4);
        let items = listed["incidents"].as_array().unwrap();
        for item in items {
            assert!(item.get("duration_secs").is_some());
            if item["resolved"] == false {
                assert!(item["duration_secs"].is_null());
            } else if item["source"] == "legacy_import" {
                assert_eq!(item["duration_secs"], 17);
            } else {
                assert_eq!(item["duration_secs"], 30);
            }
        }
        let limited = incident_list(
            State(app.clone()),
            principal(),
            Path("aggregate.invalid".into()),
            Query(IncidentQuery {
                limit: Some(1),
                open_only: None,
            }),
        )
        .await
        .unwrap()
        .0;
        assert_eq!(limited["total"], 1);
        let open = incident_list(
            State(app.clone()),
            principal(),
            Path("aggregate.invalid".into()),
            Query(IncidentQuery {
                limit: None,
                open_only: Some(true),
            }),
        )
        .await
        .unwrap()
        .0;
        assert_eq!(open["total"], 2);
        assert!(
            open["incidents"]
                .as_array()
                .unwrap()
                .iter()
                .all(|item| item["resolved"] == false && item["duration_secs"].is_null())
        );
        pool.close().await;
        sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
            .execute(&admin)
            .await
            .unwrap();
        admin.close().await;
    }
}
