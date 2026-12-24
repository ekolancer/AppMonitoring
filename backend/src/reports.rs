use crate::{app::AppState, auth::Principal, error::ApiError};
use axum::{
    Router,
    extract::{Path, Query, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::Value;
use sqlx::Row;
use std::sync::{Arc, LazyLock};
use tokio::sync::Semaphore;

const MAX_ROWS: usize = 1000;
const MAX_BYTES: usize = 2 * 1024 * 1024;
static QUERY: LazyLock<Arc<Semaphore>> = LazyLock::new(|| Arc::new(Semaphore::new(2)));
static RENDER: LazyLock<Arc<Semaphore>> = LazyLock::new(|| Arc::new(Semaphore::new(1)));

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Filter {
    domain: Option<String>,
    limit: Option<usize>,
    year: Option<i32>,
    month: Option<u32>,
    include: Option<String>,
    start_date: Option<String>,
    end_date: Option<String>,
    as_of: Option<DateTime<Utc>>,
}
fn size_error() -> ApiError {
    ApiError::new(
        StatusCode::PAYLOAD_TOO_LARGE,
        "REPORT_TOO_LARGE",
        "Report exceeds the row or output budget; narrow the filter",
    )
}
fn busy() -> ApiError {
    ApiError::new(
        StatusCode::TOO_MANY_REQUESTS,
        "REPORT_BUSY",
        "Another report is being rendered",
    )
}
fn domain(filter: &Filter) -> Result<Option<String>, ApiError> {
    filter
        .domain
        .as_deref()
        .map(crate::domains::canonicalize)
        .transpose()
}
fn ascii(text: &str) -> String {
    text.chars()
        .flat_map(|c| {
            if c.is_ascii() && !c.is_ascii_control() {
                c.to_string().chars().collect::<Vec<_>>()
            } else {
                format!("[U+{:04X}]", c as u32).chars().collect()
            }
        })
        .collect()
}
fn literal(text: &str) -> String {
    ascii(text)
        .replace('\\', "\\\\")
        .replace('(', "\\(")
        .replace(')', "\\)")
}
fn text(buf: &mut String, font: &str, size: f32, x: f32, y: f32, value: &str) {
    buf.push_str(&format!(
        "BT /{font} {size} Tf 1 0 0 1 {x} {y} Tm ({}) Tj ET\n",
        literal(value)
    ));
}
fn wrapped(value: &str, width: usize) -> Vec<String> {
    let value = ascii(value);
    let bytes = value.as_bytes();
    if bytes.is_empty() {
        return vec![String::new()];
    }
    bytes
        .chunks(width)
        .map(|v| String::from_utf8(v.to_vec()).unwrap())
        .collect()
}
/// A bounded PDF 1.4 renderer. Only text/operators generated here enter page streams.
fn pdf(
    title: &str,
    scope: &[String],
    columns: &[(&str, usize)],
    rows: &[Vec<String>],
    generated: DateTime<Utc>,
) -> Result<Vec<u8>, ApiError> {
    if rows.len() > MAX_ROWS
        || columns.is_empty()
        || columns.iter().any(|(_, w)| *w == 0)
        || columns.iter().map(|(_, w)| w + 1).sum::<usize>() > 106
    {
        return Err(size_error());
    }
    let widths: Vec<usize> = columns.iter().map(|(_, w)| *w).collect();
    let heading = columns
        .iter()
        .map(|(s, w)| format!("{:<width$}", ascii(s), width = *w))
        .collect::<Vec<_>>()
        .join(" ");
    let mut lines = Vec::new();
    for row in rows {
        if row.len() != columns.len() || row.iter().any(|s| s.len() > 10000) {
            return Err(size_error());
        }
        let cells: Vec<_> = row
            .iter()
            .zip(&widths)
            .map(|(v, w)| wrapped(v, *w))
            .collect();
        let height = cells.iter().map(Vec::len).max().unwrap_or(1);
        if height + 1 > 48 {
            return Err(size_error());
        }
        let remainder = lines.len() % 48;
        if remainder + height + 1 > 48 {
            lines.extend(std::iter::repeat_n(String::new(), 48 - remainder));
        }
        for line in 0..height {
            lines.push(
                cells
                    .iter()
                    .zip(&widths)
                    .map(|(cell, w)| {
                        format!(
                            "{:<width$}",
                            cell.get(line).map(String::as_str).unwrap_or(""),
                            width = *w
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(" "),
            );
        }
        lines.push(String::new());
    }
    if lines.is_empty() {
        lines.push("No matching data. No healthy result is inferred.".into());
    }
    let scope: Vec<String> = scope.iter().flat_map(|s| wrapped(s, 104)).collect();
    if scope.len() > 6 || lines.len() > 8000 {
        return Err(size_error());
    }
    let chunks: Vec<_> = lines.chunks(48).collect();
    let page_count = chunks.len();
    let mut objects = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        Vec::new(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold >>".to_vec(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Courier >>".to_vec(),
    ];
    let mut kids = Vec::new();
    for (index, chunk) in chunks.iter().enumerate() {
        let page_id = objects.len() + 1;
        let stream_id = page_id + 1;
        kids.push(format!("{page_id} 0 R"));
        objects.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595.28 841.89] /Resources << /Font << /F1 3 0 R /F2 4 0 R /F3 5 0 R >> >> /Contents {stream_id} 0 R >>").into_bytes());
        let mut content = String::from("0.09 0.16 0.29 rg 40 788 515 20 re f\n1 1 1 rg\n");
        text(&mut content, "F2", 10.0, 48.0, 795.0, "APP-MON / NETWATCH");
        content.push_str("0.09 0.16 0.29 rg\n");
        text(&mut content, "F2", 16.0, 40.0, 761.0, title);
        text(
            &mut content,
            "F1",
            8.0,
            40.0,
            744.0,
            &format!(
                "Generated: {} WIB",
                generated
                    .with_timezone(&chrono_tz::Asia::Jakarta)
                    .format("%Y-%m-%d %H:%M:%S")
            ),
        );
        for (i, line) in scope.iter().enumerate() {
            text(&mut content, "F1", 8.0, 40.0, 730.0 - i as f32 * 11.0, line);
        }
        content.push_str("0.92 0.94 0.97 rg 40 651 515 17 re f\n0.09 0.16 0.29 rg\n");
        text(&mut content, "F3", 8.0, 44.0, 657.0, &heading);
        for (i, line) in chunk.iter().enumerate() {
            text(&mut content, "F3", 8.0, 44.0, 638.0 - i as f32 * 11.0, line);
        }
        content.push_str("0.65 0.69 0.74 RG 40 88 m 555 88 l S\n0.3 0.35 0.42 rg\n");
        text(
            &mut content,
            "F1",
            7.0,
            40.0,
            74.0,
            "Canonical identifiers. Non-ASCII/control characters are shown as [U+XXXX].",
        );
        text(
            &mut content,
            "F1",
            8.0,
            40.0,
            60.0,
            &format!(
                "Page {} / {} | {} rows | Read-only snapshot",
                index + 1,
                page_count,
                rows.len()
            ),
        );
        let mut stream = format!("<< /Length {} >>\nstream\n", content.len()).into_bytes();
        stream.extend_from_slice(content.as_bytes());
        stream.extend_from_slice(b"endstream");
        objects.push(stream);
    }
    objects[1] = format!(
        "<< /Type /Pages /Kids [{}] /Count {page_count} >>",
        kids.join(" ")
    )
    .into_bytes();
    let mut output = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets = vec![0];
    for (index, object) in objects.iter().enumerate() {
        offsets.push(output.len());
        output.extend_from_slice(format!("{} 0 obj\n", index + 1).as_bytes());
        output.extend_from_slice(object);
        output.extend_from_slice(b"\nendobj\n");
    }
    let xref = output.len();
    output
        .extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len()).as_bytes());
    for offset in offsets.iter().skip(1) {
        output.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    output.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            offsets.len()
        )
        .as_bytes(),
    );
    if output.len() > MAX_BYTES {
        return Err(size_error());
    }
    Ok(output)
}
pub(crate) async fn render(
    title: &'static str,
    scope: Vec<String>,
    columns: Vec<(&'static str, usize)>,
    rows: Vec<Vec<String>>,
    generated: DateTime<Utc>,
    filename: &'static str,
) -> Result<Response, ApiError> {
    let bytes = render_pdf(title, scope, columns, rows, generated).await?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/pdf"),
            (header::CONTENT_DISPOSITION, filename),
            (header::CACHE_CONTROL, "no-store"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        ],
        bytes,
    )
        .into_response())
}

async fn render_pdf(
    title: &'static str,
    mut scope: Vec<String>,
    columns: Vec<(&'static str, usize)>,
    mut rows: Vec<Vec<String>>,
    generated: DateTime<Utc>,
) -> Result<Vec<u8>, ApiError> {
    crate::storage_capacity::admit_workspace()?;
    let permit = RENDER.clone().try_acquire_owned().map_err(|_| busy())?;
    let worker = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        for cell in scope.iter_mut().chain(rows.iter_mut().flatten()) {
            if let std::borrow::Cow::Owned(safe) = crate::redaction::text(cell) {
                *cell = safe;
            }
        }
        pdf(title, &scope, &columns, &rows, generated)
    });
    tokio::time::timeout(std::time::Duration::from_secs(5), worker)
        .await
        .map_err(|_| {
            ApiError::new(
                StatusCode::SERVICE_UNAVAILABLE,
                "REPORT_TIMEOUT",
                "Report rendering timed out",
            )
        })?
        .map_err(|_| ApiError::storage())?
}

fn nullable<T: ToString>(value: Option<T>) -> String {
    value
        .map(|v| v.to_string())
        .unwrap_or_else(|| "unknown".into())
}
fn state(value: Option<bool>) -> String {
    match value {
        Some(true) => "up".into(),
        Some(false) => "down".into(),
        None => "unknown".into(),
    }
}
async fn monitoring(
    State(app): State<AppState>,
    principal: Principal,
    Query(filter): Query<Filter>,
) -> Result<Response, ApiError> {
    if filter.year.is_some() || filter.month.is_some() || filter.include.is_some() {
        return Err(ApiError::validation());
    }
    if filter.start_date.is_some() || filter.end_date.is_some() || filter.as_of.is_some() {
        return Err(ApiError::validation());
    }
    let limit = filter.limit.unwrap_or(50);
    if !(1..=500).contains(&limit) {
        return Err(ApiError::validation());
    }
    let domain = domain(&filter)?;
    let _rate = app
        .operations
        .admit(crate::rate_limit::Operation::Report, principal.user_id, 1)?;
    let _permit = QUERY.clone().try_acquire_owned().map_err(|_| busy())?;
    let rows=sqlx::query("SELECT domain,checked_at,http_online,http_status_code,http_latency_ms,ssl_valid,ssl_days_remaining FROM check_history WHERE ($1::text IS NULL OR domain=$1) ORDER BY checked_at DESC,id DESC LIMIT $2").bind(&domain).bind(limit as i64+1).fetch_all(&app.pool).await.map_err(|_|ApiError::storage())?;
    let more = rows.len() > limit;
    let rows = rows
        .into_iter()
        .take(limit)
        .map(|r| {
            vec![
                r.get::<String, _>("domain"),
                r.get::<DateTime<Utc>, _>("checked_at")
                    .with_timezone(&chrono_tz::Asia::Jakarta)
                    .format("%Y-%m-%d %H:%M:%S")
                    .to_string(),
                state(r.get("http_online")),
                nullable(r.get::<Option<i32>, _>("http_status_code")),
                r.get::<Option<f64>, _>("http_latency_ms")
                    .map(|v| format!("{v:.2}"))
                    .unwrap_or_else(|| "unknown".into()),
                state(r.get("ssl_valid")),
                nullable(r.get::<Option<i32>, _>("ssl_days_remaining")),
            ]
        })
        .collect();
    render(
        "Laporan Monitoring Domain",
        vec![
            format!(
                "Scope: {} | most recent {limit} observations (WIB)",
                domain.as_deref().unwrap_or("all domains")
            ),
            format!(
                "Additional matching rows beyond requested limit: {}",
                if more { "yes" } else { "no" }
            ),
            "Online/down refer to recorded observations, not an SLA calculation.".into(),
        ],
        vec![
            ("Domain", 26),
            ("Observed WIB", 19),
            ("HTTP", 7),
            ("Code", 5),
            ("TTFB ms", 10),
            ("TLS", 7),
            ("Days", 7),
        ],
        rows,
        Utc::now(),
        "attachment; filename=\"AppMon-Monitoring.pdf\"",
    )
    .await
}
async fn ssl(State(app): State<AppState>, principal: Principal) -> Result<Response, ApiError> {
    let _rate = app
        .operations
        .admit(crate::rate_limit::Operation::Report, principal.user_id, 1)?;
    let _permit = QUERY.clone().try_acquire_owned().map_err(|_| busy())?;
    let rows=sqlx::query("SELECT d.domain,r.checked_at,r.result_json FROM monitored_domains d JOIN monitor_latest_results r USING(domain_id) WHERE d.managed AND d.retired_at IS NULL AND r.generation=d.generation AND ((r.result_json#>>'{ssl,valid}')::boolean=false OR (r.result_json#>>'{ssl,days_remaining}')::integer<=30) ORDER BY d.domain LIMIT 1001").fetch_all(&app.pool).await.map_err(|_|ApiError::storage())?;
    if rows.len() > MAX_ROWS {
        return Err(size_error());
    }
    let rows = rows
        .into_iter()
        .map(|r| {
            let v: Value = r.get("result_json");
            let valid = v.pointer("/ssl/valid").and_then(Value::as_bool);
            let days = v.pointer("/ssl/days_remaining").and_then(Value::as_i64);
            vec![
                r.get::<String, _>("domain"),
                r.get::<DateTime<Utc>, _>("checked_at")
                    .with_timezone(&chrono_tz::Asia::Jakarta)
                    .format("%Y-%m-%d %H:%M:%S")
                    .to_string(),
                if valid == Some(false) || days.is_some_and(|d| d <= 7) {
                    "Critical".into()
                } else {
                    "Warning".into()
                },
                state(valid),
                nullable(days),
            ]
        })
        .collect();
    render(
        "Laporan SSL Kritis",
        vec![
            "Scope: managed domains, latest result of the current generation.".into(),
            "Critical: invalid TLS or <=7 days. Warning: <=30 days. Unknown values remain unknown."
                .into(),
            "Expiry days are those recorded at the observation time; see Observed WIB.".into(),
        ],
        vec![
            ("Domain", 30),
            ("Observed WIB", 19),
            ("Severity", 9),
            ("TLS", 8),
            ("Days", 8),
        ],
        rows,
        Utc::now(),
        "attachment; filename=\"AppMon-SSL-Critical.pdf\"",
    )
    .await
}
async fn sla(
    State(app): State<AppState>,
    principal: Principal,
    Query(filter): Query<Filter>,
) -> Result<Response, ApiError> {
    if filter.limit.is_some() {
        return Err(ApiError::validation());
    }
    let include = filter.include.as_deref().unwrap_or("all");
    if !["all", "sla", "incidents"].contains(&include) {
        return Err(ApiError::validation());
    }
    let domain = domain(&filter)?;
    let now = Utc::now();
    let period = crate::analytics::report_period(
        filter.year,
        filter.month,
        filter.start_date.as_deref(),
        filter.end_date.as_deref(),
        filter.as_of,
        now,
    )?;
    let _rate = app
        .operations
        .admit(crate::rate_limit::Operation::Report, principal.user_id, 1)?;
    let bytes = sla_pdf(&app, domain, include, period, now).await?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/pdf"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"AppMon-SLA.pdf\"",
            ),
            (header::CACHE_CONTROL, "no-store"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        ],
        bytes,
    )
        .into_response())
}

pub(crate) async fn scheduled_sla_pdf(
    app: &AppState,
    month: chrono::NaiveDate,
    now: DateTime<Utc>,
) -> Result<Vec<u8>, ApiError> {
    use chrono::Datelike;
    let period = crate::analytics::report_period(
        Some(month.year()),
        Some(month.month()),
        None,
        None,
        None,
        now,
    )?;
    sla_pdf(app, None, "sla", period, now).await
}

async fn sla_pdf(
    app: &AppState,
    domain: Option<String>,
    include: &str,
    period: crate::analytics::ReportPeriod,
    now: DateTime<Utc>,
) -> Result<Vec<u8>, ApiError> {
    let crate::analytics::ReportPeriod { start, end, custom } = period;
    let _permit = QUERY.clone().try_acquire_owned().map_err(|_| busy())?;
    let rows = tokio::time::timeout(std::time::Duration::from_secs(30), async {
        let mut tx = app.pool.begin().await.map_err(|_| ApiError::storage())?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
            .execute(&mut *tx)
            .await
            .map_err(|_| ApiError::storage())?;
        let domains = if let Some(d) = domain {
            vec![d]
        } else {
            let ds = sqlx::query_scalar::<_, String>(
                "SELECT domain FROM monitored_domains WHERE managed ORDER BY domain LIMIT 101",
            )
            .fetch_all(&mut *tx)
            .await
            .map_err(|_| ApiError::storage())?;
            if ds.len() > 100 {
                return Err(size_error());
            }
            ds
        };
        let mut rows = Vec::new();
        for d in domains {
            let v = crate::analytics::sla_for_period(&mut tx, &d, period).await?;
            let targets = v["sla_target_periods"].as_array().map(Vec::as_slice).unwrap_or_default();
            let gaps = v["no_data_periods"].as_array().map(Vec::as_slice).unwrap_or_default();
            let gap_preview = &gaps[..gaps.len().min(5)];
            let gap_count = v["no_data_period_count"].as_u64().unwrap_or(0);
            let needed = if include=="sla" { 1 } else {
                let metrics = if include=="all" { 46 + targets.len() + gap_preview.len() + usize::from(gap_count > gap_preview.len() as u64) + usize::from(v["incident_metrics_complete"] == false) + usize::from(v["sample_identity_complete"] == false) } else { 0 };
                metrics + v["incidents"].as_array().map_or(0, |incidents| incidents.len().max(1))
            };
            if rows.len().checked_add(needed).is_none_or(|count| count > MAX_ROWS) { return Err(size_error()); }
            if include=="sla" {
                rows.push(vec![if v["completeness"] == "partial" { format!("{d} [partial]") } else { d },metric(&v,"uptime_pct",4),metric(&v,"coverage_pct",4),metric(&v,"availability_time_pct",4),metric(&v,"mttr_secs",4),metric(&v,"mtbf_secs",4),metric(&v,"total_checks",0),if targets.len() > 1 { "Mixed".into() } else { sla_target(&v, "sla_target_pct") }]);
            } else {
                if include=="all" {
                    for (key,label,decimals) in [("uptime_pct","Known samples uptime %",4),("coverage_pct","Time coverage %",4),("availability_time_pct","Time availability %",4),("mttr_secs","MTTR seconds",4),("mtbf_secs","MTBF seconds",4),("total_checks","Samples",0)] {
                        rows.push(vec![d.clone(),label.into(),metric(&v,key,decimals)]);
                    }
                    rows.extend(http_distribution_rows(&v, &d));
                    for (key, label, decimals) in [
                        ("p50_latency_ms", "Latency P50 ms", 4),
                        ("p95_latency_ms", "Latency P95 ms", 4),
                        ("p99_latency_ms", "Latency P99 ms", 4),
                        ("latency_sample_count", "Latency samples", 0),
                        ("mttr_sample_count", "MTTR samples", 0),
                        ("mtta_secs", "MTTA seconds", 4),
                        ("mtta_sample_count", "MTTA samples", 0),
                        ("unacknowledged_incident_count", "Without acknowledge", 0),
                        ("unknown_acknowledgement_count", "Acknowledge unknown", 0),
                    ] {
                        rows.push(vec![d.clone(), label.into(), metric(&v, key, decimals)]);
                    }
                    for (key, label) in [
                        ("observed_secs", "Observed seconds"),
                        ("known_up_secs", "Healthy seconds"),
                        ("known_down_secs", "Down seconds"),
                        ("unknown_secs", "No-data seconds"),
                        ("no_data_period_count", "No-data periods"),
                    ] {
                        rows.push(vec![d.clone(), label.into(), metric(&v, key, if key == "no_data_period_count" { 0 } else { 4 })]);
                    }
                    for gap in gap_preview {
                        rows.push(vec![d.clone(), "No-data interval".into(),
                            format!("{} to {}",
                                gap["period_start"].as_str().unwrap_or_default(),
                                gap["period_end"].as_str().unwrap_or_default())]);
                    }
                    if gap_count > gap_preview.len() as u64 {
                        rows.push(vec![d.clone(), "No-data intervals".into(), "First five shown. See SLA API for more.".into()]);
                    }
                    let policy = &v["sla_maintenance_policy"];
                    rows.push(vec![d.clone(), "Excluded maintenance s".into(), metric(&v, "maintenance_excluded_secs", 4)]);
                    rows.push(vec![d.clone(), "Outside operating hours s".into(), metric(&v, "calendar_excluded_secs", 4)]);
                    rows.push(vec![d.clone(), "SLA calendar policy".into(), format!(
                        "{} | {} revisions | default 24/7", v["sla_calendar_policy"]["version"].as_str().unwrap_or("unknown"),
                        v["sla_calendar_policy"]["period_count"])]);
                    rows.push(vec![d.clone(), "SLA maintenance policy".into(), format!(
                        "{} | {} of {} source windows marked",
                        policy["version"].as_str().unwrap_or("unknown"),
                        policy["excluded_source_count"],policy["source_count"])]);
                    for period in targets {
                        rows.push(vec![
                            d.clone(), "SLA target %".into(),
                            format!("{} | {} to {}",
                                sla_target(period, "target_pct"),
                                period["period_start"].as_str().unwrap_or("unknown"),
                                period["period_end"].as_str().unwrap_or("unknown")),
                        ]);
                    }
                    let tolerance = &v["downtime_tolerance"];
                    let limited = tolerance["reason"] == "incomplete_observations";
                    for (key, label) in [
                        ("allowed_secs", "Allowed downtime s"),
                        ("remaining_secs", if limited { "Max remaining s" } else { "Remaining downtime s" }),
                        ("excess_secs", if limited { "Min excess s" } else { "Excess downtime s" }),
                    ] {
                        rows.push(vec![d.clone(), label.into(), metric(tolerance, key, 4)]);
                    }
                    let budget = &v["error_budget"];
                    let partial = budget["partial_observations"] == true;
                    for (key,label) in [
                        ("used_secs", if partial { "Min budget used s" } else { "Budget used s" }),
                        ("remaining_secs", if partial { "Max budget left s" } else { "Budget left s" }),
                        ("used_pct", if partial { "Min budget used %" } else { "Budget used %" }),
                        ("burn_rate", if partial { "Min budget burn x" } else { "Budget burn x" }),
                        ("used_secs_per_eligible_hour", if partial { "Min downtime s/hour" } else { "Downtime s/hour" }),
                    ] {
                        rows.push(vec![d.clone(),label.into(),metric(budget,key,4)]);
                    }
                    if !custom {
                        let projection = &v["error_budget_projection"];
                        let projection_status = match projection["status"].as_str() {
                            Some("at_risk") => "Risk of exceeding SLA",
                            Some("exceeded") => "Observed downtime exceeds projected monthly budget",
                            Some("at_limit") => "At limit",
                            Some("within_period") => "Estimated sufficient through month end",
                            Some("period_closed") => "Period closed",
                            _ if projection["reason"] == "insufficient_observations" => "Insufficient observations",
                            _ => "Unavailable",
                        };
                        rows.push(vec![d.clone(), "Budget projection".into(), projection_status.into()]);
                        rows.push(vec![d.clone(), "Estimated exhaustion UTC".into(),
                            projection["projected_exhaustion_at"].as_str().unwrap_or("N/A").into()]);
                    }
                    rows.push(vec![d.clone(), "Tolerance status".into(), tolerance["status"]
                        .as_str().unwrap_or("unavailable").into()]);
                    rows.push(vec![d.clone(),"Source completeness".into(),v["completeness"].as_str().unwrap_or("unknown").to_owned()]);
                    if v["incident_metrics_complete"] == false { rows.push(vec![d.clone(), "Incident quality".into(), "Legacy episode reconciliation required; derived metrics unknown".into()]); }
                    if v["sample_identity_complete"] == false { rows.push(vec![d.clone(), "Sample quality".into(), "Duplicate timestamps; row ratios are not deduplicated".into()]); }

                }
                if let Some(incidents)=v["incidents"].as_array() {
                    for inc in incidents {
                        let cause = inc["known_cause"].as_str().unwrap_or("unknown");
                        let mut chars = cause.chars();
                        let mut preview: String = chars.by_ref().take(160).collect();
                        if chars.next().is_some() {
                            preview.push_str(" [truncated]");
                        }
                        rows.push(vec![d.clone(),format!("Incident {}",inc["id"].as_str().unwrap_or("unknown")),format!(
                            "Verified cause: {preview} | severity={} | overlap seconds={} | start={} | resolved={} | completed repair seconds={} | trigger={}",
                            inc["severity"].as_str().unwrap_or("unknown"),metric(inc,"monthly_duration_secs",4),
                            inc["started_at"].as_str().unwrap_or("unknown"),inc["resolved_at"].as_str().unwrap_or("open"),
                            metric(inc,"duration_secs",4),inc["trigger_reason"].as_str().unwrap_or("unknown")
                        )]);
                    }
                    if incidents.is_empty(){rows.push(vec![d.clone(),"Incidents".into(),"No matching incidents".into()]);}
                }
            }
            if rows.len()>MAX_ROWS{return Err(size_error());}
        }
        tx.commit().await.map_err(|_| ApiError::storage())?;
        Ok::<_, ApiError>(rows)
    })
    .await
    .map_err(|_| {
        ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "REPORT_TIMEOUT",
            "Report data collection timed out",
        )
    })??;
    let columns = if include == "sla" {
        vec![
            ("Domain", 27),
            ("Uptime %", 9),
            ("Cover %", 9),
            ("Avail %", 9),
            ("MTTR s", 13),
            ("MTBF s", 13),
            ("Samples", 8),
            ("Target %", 9),
        ]
    } else {
        vec![("Domain", 27), ("Metric / incident", 22), ("Value", 50)]
    };
    let title = if custom {
        "Laporan SLA Rentang Kustom"
    } else {
        "Laporan SLA Bulanan"
    };
    let range_label = if custom {
        format!(
            "Period: {} to {} WIB (end exclusive)",
            start
                .with_timezone(&chrono_tz::Asia::Jakarta)
                .format("%Y-%m-%d %H:%M:%S%.f"),
            end.with_timezone(&chrono_tz::Asia::Jakarta)
                .format("%Y-%m-%d %H:%M:%S%.f")
        )
    } else {
        format!(
            "Period: {} to {} (UTC half-open); month boundary Asia/Jakarta",
            start.format("%Y-%m-%d %H:%M"),
            end.format("%Y-%m-%d %H:%M")
        )
    };
    render_pdf(title,vec![range_label,"Uptime: known sample ratio. Coverage and availability use time; unknown is not healthy.".into(),"MTTR: confirmation to recovery, clipped to period. MTBF: known-up seconds / incident onsets.".into(),"MTTA: confirmation to first acknowledge. Both events must fall within the period.".into(),"Unknown and partial values reflect data quality. See API quality flags.".into()],columns,rows,now).await
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PerformanceFilter {
    domain: String,
    year: Option<i32>,
    month: Option<u32>,
    start_date: Option<String>,
    end_date: Option<String>,
    as_of: Option<DateTime<Utc>>,
}

async fn performance(
    State(app): State<AppState>,
    principal: Principal,
    Query(filter): Query<PerformanceFilter>,
) -> Result<Response, ApiError> {
    let domain = crate::domains::canonicalize(&filter.domain)?;
    let now = Utc::now();
    let period = crate::analytics::report_period(
        filter.year,
        filter.month,
        filter.start_date.as_deref(),
        filter.end_date.as_deref(),
        filter.as_of,
        now,
    )?;
    let _rate = app
        .operations
        .admit(crate::rate_limit::Operation::Report, principal.user_id, 1)?;
    let _permit = QUERY.clone().try_acquire_owned().map_err(|_| busy())?;
    let data = tokio::time::timeout(std::time::Duration::from_secs(25), async {
        let mut tx = app.pool.begin().await.map_err(ApiError::storage_from)?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
            .execute(&mut *tx)
            .await
            .map_err(ApiError::storage_from)?;
        let data = crate::analytics::performance_report(&mut tx, &domain, period).await?;
        tx.commit().await.map_err(ApiError::storage_from)?;
        Ok::<_, ApiError>(data)
    })
    .await
    .map_err(|_| {
        ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "REPORT_TIMEOUT",
            "Report data collection timed out",
        )
    })??;
    let summary = &data["summary"];
    let mut rows = vec![vec!["Ringkasan".into(), "Domain".into(), domain]];
    for (key, label) in [
        ("availability_time_pct", "Availability %"),
        ("coverage_pct", "Cakupan observasi %"),
        ("p50_latency_ms", "Latency P50 ms"),
        ("p95_latency_ms", "Latency P95 ms"),
        ("p99_latency_ms", "Latency P99 ms"),
        ("latency_sample_count", "Sampel latency"),
    ] {
        rows.push(vec![
            "Ringkasan".into(),
            label.into(),
            metric(summary, key, if key.ends_with("count") { 0 } else { 4 }),
        ]);
    }
    rows.extend(http_distribution_rows(summary, "Distribusi HTTP"));
    let comparison = &data["comparison"];
    let baseline = &data["baseline"];
    rows.push(vec![
        "Perbandingan".into(),
        "Periode setara WIB".into(),
        format!(
            "{} vs {}",
            performance_period(baseline),
            performance_period(comparison)
        ),
    ]);
    let labels = ["Latency P95 (ms)", "Availability (pp)", "Cakupan (pp)"];
    if let Some(changes) = data["changes"].as_array() {
        for (change, label) in changes.iter().zip(labels) {
            let detail = if change["significant"].is_null() {
                format!(
                    "{} -> {} | data pembanding tidak cukup",
                    metric(change, "baseline", 4),
                    metric(change, "current", 4)
                )
            } else {
                let significance = if change["significant"] == true {
                    "PENTING"
                } else {
                    "Di bawah ambang"
                };
                format!(
                    "{} -> {} | delta {} | {}% relatif | {significance}",
                    metric(change, "baseline", 4),
                    metric(change, "current", 4),
                    metric(change, "absolute", 4),
                    metric(change, "relative_pct", 4)
                )
            };
            rows.push(vec!["Perubahan".into(), label.into(), detail]);
        }
    }
    if let Some(days) = data["days"].as_array() {
        for day in days {
            let quality = if day["source_complete"] == true {
                ""
            } else {
                " | sumber parsial"
            };
            let detail = format!(
                "P50 {} / P95 {} / P99 {} ms | n={} | Availability {}% | Cakupan {}%{quality}",
                metric(day, "p50_latency_ms", 4),
                metric(day, "p95_latency_ms", 4),
                metric(day, "p99_latency_ms", 4),
                metric(day, "latency_sample_count", 0),
                metric(day, "availability_time_pct", 4),
                metric(day, "coverage_pct", 4)
            );
            rows.push(vec![
                "Tren harian".into(),
                day["date"].as_str().unwrap_or("unknown").into(),
                detail,
            ]);
        }
    }
    render(
        "Laporan Performa Aplikasi",
        vec![
            format!("Periode {} WIB",performance_period(summary)),
            if period.custom { "Pembanding memakai durasi setara tepat sebelum awal rentang.".into() }
            else { "Pembanding memakai durasi setara dari awal bulan sebelumnya.".into() },
            "Tren harian dan persentil memakai sampel SLA. Kalender dan pengecualian maintenance berlaku.".into(),
            "Ambang penting: P95 max(25 ms, 20% baseline), availability 1 pp, dan cakupan 5 pp.".into(),
            "Per periode: P95 minimal 5 sampel, availability minimal 80% cakupan. Perubahan bersifat deskriptif.".into(),
            if summary["source_complete"]==true { "Unknown menandai metrik yang tidak terukur.".into() }
            else { "Sumber parsial. Lifecycle, retensi raw, atau timestamp ganda membatasi perbandingan.".into() },
        ],
        vec![("Bagian", 14), ("Metrik / tanggal WIB", 21), ("Hasil", 67)],
        rows, now, "attachment; filename=\"AppMon-Performa.pdf\"",
    ).await
}

fn performance_period(stats: &Value) -> String {
    let wib = |key: &str| {
        stats[key]
            .as_str()
            .and_then(|text| text.parse::<DateTime<Utc>>().ok())
            .map(|at| {
                at.with_timezone(&chrono_tz::Asia::Jakarta)
                    .format("%Y-%m-%d %H:%M:%S%.f")
                    .to_string()
            })
            .unwrap_or_else(|| "unknown".into())
    };
    format!("{} - {}", wib("period_start"), wib("period_end"))
}

fn sla_target(v: &Value, key: &str) -> String {
    if v[key].is_null() {
        "Unset".into()
    } else {
        metric(v, key, 4)
    }
}
fn http_distribution_rows(report: &Value, section: &str) -> Vec<Vec<String>> {
    let distribution = &report["http_response_distribution"];
    let mut rows = vec![vec![
        section.into(),
        "Sampel HTTP".into(),
        format!(
            "{} | persentase dari seluruh sampel SLA",
            metric(distribution, "sample_count", 0)
        ),
    ]];
    for (key, label) in [
        ("http_2xx", "HTTP 2xx"),
        ("http_3xx", "HTTP 3xx"),
        ("http_4xx", "HTTP 4xx"),
        ("http_5xx", "HTTP 5xx"),
        ("timeout", "Timeout tanpa status"),
        ("no_response", "Tanpa respons lain"),
        ("other_http_status", "Status HTTP lain"),
        ("unknown", "Hasil tidak diketahui"),
    ] {
        let category = &distribution["categories"][key];
        let percent = category["pct"]
            .as_f64()
            .map_or_else(|| "unknown".into(), |pct| format!("{pct:.4}%"));
        rows.push(vec![
            section.into(),
            label.into(),
            format!("{} | {percent}", metric(category, "count", 0)),
        ]);
    }
    rows.push(vec![
        section.into(),
        "Timeout dengan status".into(),
        format!(
            "{} | sudah termasuk dalam kelompok status HTTP",
            metric(distribution, "timeouts_with_status", 0)
        ),
    ]);
    rows
}

fn metric(v: &Value, key: &str, decimals: usize) -> String {
    v.get(key)
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite())
        .map(|v| format!("{v:.decimals$}"))
        .unwrap_or_else(|| "unknown".into())
}
fn incident_time(at: DateTime<Utc>) -> String {
    at.with_timezone(&chrono_tz::Asia::Jakarta)
        .format("%Y-%m-%d %H:%M:%S")
        .to_string()
}

fn incident_event(kind: &str, details: &Value) -> (&'static str, String) {
    let text = |key: &str| details[key].as_str().unwrap_or("—");
    match kind {
        "observation" => (
            "Observasi",
            format!(
                "Status: {} | HTTP: {} | Urutan: {}",
                match details["online"].as_bool() {
                    Some(true) => "sukses",
                    Some(false) => "gagal",
                    None => "belum diketahui",
                },
                nullable(details["status_code"].as_u64()),
                nullable(details["observation_seq"].as_u64())
            ),
        ),
        "confirmed" => ("Konfirmasi", String::new()),
        "acknowledged" => ("Acknowledge", text("actor").into()),
        "recovered" => ("Pulih", String::new()),
        "alert" => ("Alert", format!("{} | {}", text("type"), text("status"))),
        "note" => (
            "Investigasi",
            format!("{} | {}", text("author"), text("body")),
        ),
        "severity_changed" => (
            "Severity",
            format!(
                "{} -> {} | {}",
                text("previous_severity"),
                text("severity"),
                text("failure_kind")
            ),
        ),
        "corrective_action" => (
            "Korektif",
            format!(
                "{} | Tindakan: {} | Hasil: {}",
                text("author"),
                text("action"),
                text("outcome")
            ),
        ),
        "change_marker" => (
            "Perubahan",
            format!(
                "{} | {} | Versi: {} | {}",
                text("author"),
                text("change_kind"),
                text("version"),
                text("note")
            ),
        ),
        _ => ("Timeline", String::new()),
    }
}

fn append_incident_row(
    rows: &mut Vec<Vec<String>>,
    at: String,
    label: &str,
    detail: &str,
) -> Result<(), ApiError> {
    // Chunk only after redaction, so text at a chunk boundary cannot evade masking.
    let chunks = wrapped(&crate::redaction::text(detail), 68 * 16);
    if rows.len() + chunks.len() > MAX_ROWS {
        return Err(size_error());
    }
    for (index, chunk) in chunks.into_iter().enumerate() {
        rows.push(vec![
            if index == 0 {
                at.clone()
            } else {
                String::new()
            },
            if index == 0 { label } else { "Lanjutan" }.into(),
            chunk,
        ]);
    }
    Ok(())
}

async fn incident_pdf(
    State(app): State<AppState>,
    principal: Principal,
    Path(incident_id): Path<uuid::Uuid>,
) -> Result<Response, ApiError> {
    let _rate = app
        .operations
        .admit(crate::rate_limit::Operation::Report, principal.user_id, 1)?;
    let permit = QUERY.clone().try_acquire_owned().map_err(|_| busy())?;
    let (incident, events) = tokio::time::timeout(std::time::Duration::from_secs(30), async {
        let mut tx = app.pool.begin().await.map_err(ApiError::storage_from)?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
            .execute(&mut *tx)
            .await
            .map_err(ApiError::storage_from)?;
        let report =
            crate::incidents::incident_report_rows(&mut tx, incident_id, MAX_ROWS as i64 + 1)
                .await?;
        tx.commit().await.map_err(ApiError::storage_from)?;
        Ok::<_, ApiError>(report)
    })
    .await
    .map_err(|_| {
        ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "REPORT_TIMEOUT",
            "Report data collection timed out",
        )
    })??;
    drop(permit);
    if events.len() > MAX_ROWS {
        return Err(size_error());
    }

    let domain: String = incident.get("domain");
    let severity: String = incident.get("severity");
    let resolved: bool = incident.get("resolved");
    let opened = incident_time(incident.get("opened_at"));
    let first_failed = incident
        .get::<Option<DateTime<Utc>>, _>("first_failed_at")
        .map(incident_time);
    let recovered = incident
        .get::<Option<DateTime<Utc>>, _>("resolved_at")
        .map(incident_time);
    let mut rows = Vec::new();
    append_incident_row(
        &mut rows,
        opened,
        "Ringkasan",
        &format!(
            "Domain: {domain} | Severity: {severity} | Status: {} | Gagal pertama: {} | Pulih: {}",
            if resolved { "pulih" } else { "terbuka" },
            nullable(first_failed),
            nullable(recovered),
        ),
    )?;
    if let Some(status) = incident.get::<Option<String>, _>("rca_status") {
        let author: Option<String> = incident.get("rca_updated_by");
        let body: Option<String> = incident.get("rca_body");
        let at = incident
            .get::<Option<DateTime<Utc>>, _>("rca_updated_at")
            .map(incident_time);
        let status = if status == "verified" {
            "Terverifikasi"
        } else {
            "Dugaan awal"
        };
        append_incident_row(
            &mut rows,
            nullable(at),
            "RCA",
            &format!("{status} | {} | {}", nullable(author), nullable(body)),
        )?;
    }
    for event in events {
        let kind: String = event.get("kind");
        let details: Value = event.get("details");
        let (label, detail) = incident_event(&kind, &details);
        append_incident_row(&mut rows, incident_time(event.get("at")), label, &detail)?;
    }
    render(
        "Laporan Insiden",
        vec![
            format!("Insiden {incident_id}"),
            "Timeline Insiden | Waktu Asia/Jakarta (WIB)".into(),
        ],
        vec![("Waktu WIB", 19), ("Kejadian", 14), ("Rincian", 68)],
        rows,
        Utc::now(),
        "attachment; filename=\"AppMon-Insiden.pdf\"",
    )
    .await
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/report/pdf", get(monitoring))
        .route("/report/ssl-critical/pdf", get(ssl))
        .route("/report/sla/pdf", get(sla))
        .route("/report/performance/pdf", get(performance))
        .route("/report/incidents/{incident_id}/pdf", get(incident_pdf))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn renderer_escapes_literals_has_correct_xref_and_repeats_page_headers() {
        let rows = (0..100)
            .map(|n| {
                vec![
                    format!("domain-{n}.invalid"),
                    "Literal (x) \\ line\n中".into(),
                ]
            })
            .collect::<Vec<_>>();
        let p = pdf(
            "Renderer spike",
            &["Synthetic fixture".into()],
            &[("Domain", 35), ("Value", 60)],
            &rows,
            DateTime::parse_from_rfc3339("2026-01-01T00:00:00Z")
                .unwrap()
                .to_utc(),
        )
        .unwrap();
        let s = String::from_utf8_lossy(&p);
        assert!(s.starts_with("%PDF-1.4"));
        assert!(s.contains("[U+4E2D]"));
        assert!(s.contains("Literal \\(x\\) \\\\ line[U+000A]"));
        assert_eq!(s.matches("APP-MON / NETWATCH").count(), 5);
        assert!(s.contains("Page 5 / 5"));
        let x = s
            .split("startxref\n")
            .nth(1)
            .unwrap()
            .lines()
            .next()
            .unwrap()
            .parse::<usize>()
            .unwrap();
        assert_eq!(&p[x..x + 4], b"xref");
    }
    #[test]
    fn renderer_rejects_oversize_instead_of_silent_truncation() {
        assert!(
            pdf(
                "x",
                &[],
                &[("v", 40)],
                &vec![vec!["x".into()]; 1001],
                Utc::now()
            )
            .is_err()
        );
        assert!(pdf("x", &[], &[("v", 0)], &[], Utc::now()).is_err());
        assert!(pdf("x", &[], &[("v", 1)], &[vec!["x".repeat(49)]], Utc::now()).is_err());
        assert_eq!(
            metric(&serde_json::json!({"uptime_pct":null}), "uptime_pct", 2),
            "unknown"
        );
    }
    #[test]
    fn write_visual_fixture_when_requested() {
        if let Ok(path) = std::env::var("APPMON_PDF_FIXTURE") {
            let rows = (0..100)
                .map(|n| {
                    vec![
                        format!("service-{n:03}.example.invalid"),
                        if n % 3 == 0 { "down" } else { "up" }.to_owned(),
                        format!("{:.2}", n as f64 / 3.0),
                        "unknown".into(),
                    ]
                })
                .collect::<Vec<_>>();
            let data=pdf("Laporan Monitoring Domain",&["Synthetic renderer spike: 100 rows, repeated table headers, explicit unknown values.".into(),"A4 portrait / Helvetica + Courier / offline self-contained PDF 1.4".into()],&[("Domain",40),("HTTP",10),("TTFB ms",12),("TLS",12)],&rows,Utc::now()).unwrap();
            std::fs::write(&path, data).unwrap();
            let unicode=pdf("Literal and Unicode safety",&["Synthetic fixture: Unicode/control characters are explicit U+ escapes, not dropped.".into()],&[("Field",25),("Value",70)],&[vec!["Untrusted text".into(),"Literal (x) \\ line\n中".into()]],Utc::now()).unwrap();
            std::fs::write(
                std::path::Path::new(&path).with_file_name("appmon-phase7-unicode.pdf"),
                unicode,
            )
            .unwrap();
        }
    }
    #[tokio::test]
    #[ignore = "requires isolated phase3_ PostgreSQL database"]
    async fn report_endpoints_use_persisted_values_auth_and_explicit_bounds() {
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
        let schema = format!("reports_{}", uuid::Uuid::new_v4().simple());
        sqlx::query(&format!("CREATE SCHEMA {schema}"))
            .execute(&admin)
            .await
            .unwrap();
        let search = schema.clone();
        let pool = PgPoolOptions::new()
            .max_connections(3)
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
        database::MIGRATOR.run(&pool).await.unwrap();
        let auth = Arc::new(
            AuthService::new(AuthOptions {
                signing_keys: BTreeMap::from([("test".into(), vec![17; 32])]),
                active_kid: "test".into(),
                issuer: "report-test".into(),
                audience: "report-test".into(),
                argon2_enabled: false,
                ttl_seconds: 3600,
            })
            .unwrap(),
        );
        auth::bootstrap(&pool, &auth, "reader", "fixture-report-password".into())
            .await
            .unwrap();
        sqlx::query("UPDATE users SET role='user' WHERE username='reader'")
            .execute(&pool)
            .await
            .unwrap();
        let id: uuid::Uuid =
            sqlx::query_scalar("SELECT user_id FROM users WHERE username='reader'")
                .fetch_one(&pool)
                .await
                .unwrap();
        let token = auth.issue_token("reader", id, "user", 1).unwrap();
        let config = Arc::new(ConfigurationService::new([23; 32], "test".into()).unwrap());
        let app = crate::app::router(AppState::new(pool.clone(), auth, config));
        sqlx::query("INSERT INTO check_history(domain,checked_at,http_online,http_status_code,http_latency_ms,ssl_valid,ssl_days_remaining) VALUES('report.invalid','2026-01-01T00:00:00Z',true,200,12.345,false,5)").execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO monitored_domains(domain,added_at) VALUES('report.invalid','2025-12-31T17:00:00Z')").execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO monitor_lifecycle_events(domain_id,generation,effective_at,is_active,in_use,retired,interval_seconds,actor) SELECT domain_id,generation,added_at,true,true,false,60,'fixture' FROM monitored_domains WHERE domain='report.invalid'").execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO monitor_latest_results(domain_id,generation,history_id,checked_at,result_json) SELECT domain_id,generation,1,'2026-01-01T00:00:00Z','{\"ssl\":{\"valid\":false,\"days_remaining\":5}}'::jsonb FROM monitored_domains WHERE domain='report.invalid'").execute(&pool).await.unwrap();
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/report/pdf")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/report/pdf?domain=report.invalid&limit=1")
                    .header("authorization", format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[header::CONTENT_TYPE], "application/pdf");
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        let bytes = to_bytes(response.into_body(), MAX_BYTES).await.unwrap();
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("report.invalid"));
        assert!(text.contains("12.35"));
        assert!(text.contains("2026-01-01 07:00:00"));
        assert!(text.contains("most recent 1 observations"));
        if let Ok(dir) = std::env::var("APPMON_PDF_EVIDENCE_DIR") {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(std::path::Path::new(&dir).join("monitoring.pdf"), &bytes).unwrap();
        }
        for (uri, expected, filename) in [
            ("/report/ssl-critical/pdf", "Critical", "ssl.pdf"),
            (
                "/report/sla/pdf?domain=report.invalid&year=2026&month=1&include=sla",
                "100.00",
                "sla.pdf",
            ),
            (
                "/report/sla/pdf?domain=report.invalid&year=2026&month=1&include=all",
                "No matching incidents",
                "sla-all.pdf",
            ),
        ] {
            let response = app
                .clone()
                .oneshot(
                    Request::builder()
                        .uri(uri)
                        .header("authorization", format!("Bearer {token}"))
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK, "{uri}");
            let bytes = to_bytes(response.into_body(), MAX_BYTES).await.unwrap();
            let text = String::from_utf8_lossy(&bytes);
            assert!(text.contains(expected), "{uri} expected {expected}");
            if let Ok(dir) = std::env::var("APPMON_PDF_EVIDENCE_DIR") {
                std::fs::write(std::path::Path::new(&dir).join(filename), &bytes).unwrap();
            }
        }
        sqlx::query("INSERT INTO incidents(domain,started_at,resolved_at,resolved,trigger_reason) SELECT 'report.invalid','2026-01-02T00:00:00Z'::timestamptz+n*interval '1 minute','2026-01-02T00:00:30Z'::timestamptz+n*interval '1 minute',true,'Synthetic resolved episode' FROM generate_series(1,1001) n").execute(&pool).await.unwrap();
        for include in ["incidents", "all"] {
            let uri = format!(
                "/report/sla/pdf?domain=report.invalid&year=2026&month=1&include={include}"
            );
            let response = app
                .clone()
                .oneshot(
                    Request::builder()
                        .uri(uri)
                        .header("authorization", format!("Bearer {token}"))
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(
                response.status(),
                StatusCode::PAYLOAD_TOO_LARGE,
                "1001 legacy incident rows must reject before formatting"
            );
        }
        sqlx::query("INSERT INTO monitored_domains(domain,added_at) SELECT 'overflow-'||n||'.invalid',clock_timestamp() FROM generate_series(1,1001) n").execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO monitor_latest_results(domain_id,generation,history_id,checked_at,result_json) SELECT domain_id,generation,1,clock_timestamp(),'{\"ssl\":{\"valid\":false,\"days_remaining\":5}}'::jsonb FROM monitored_domains WHERE domain LIKE 'overflow-%'").execute(&pool).await.unwrap();
        for uri in [
            "/report/ssl-critical/pdf",
            "/report/sla/pdf?year=2026&month=1",
        ] {
            let r = app
                .clone()
                .oneshot(
                    Request::builder()
                        .uri(uri)
                        .header("authorization", format!("Bearer {token}"))
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(r.status(), StatusCode::PAYLOAD_TOO_LARGE);
        }
        for (uri, status) in [
            ("/report/pdf?limit=501", StatusCode::UNPROCESSABLE_ENTITY),
            (
                "/report/sla/pdf?include=invalid",
                StatusCode::UNPROCESSABLE_ENTITY,
            ),
        ] {
            let r = app
                .clone()
                .oneshot(
                    Request::builder()
                        .uri(uri)
                        .header("authorization", format!("Bearer {token}"))
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(r.status(), status);
        }
        pool.close().await;
        sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
            .execute(&admin)
            .await
            .unwrap();
        admin.close().await;
    }
}
