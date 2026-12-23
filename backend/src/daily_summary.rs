use crate::{app::AppState, error::ApiError};
use chrono::{DateTime, Datelike, Days, FixedOffset, Months, NaiveDate, TimeZone, Utc};
use sqlx::Row;

const WIB: FixedOffset = match FixedOffset::east_opt(7 * 3600) {
    Some(offset) => offset,
    None => unreachable!(),
};

struct Period {
    event_type: &'static str,
    label: &'static str,
    start: NaiveDate,
    end: NaiveDate,
}

impl Period {
    fn due(now: DateTime<FixedOffset>) -> impl Iterator<Item = Self> {
        let day = now.date_naive();
        let monday = day - Days::new(day.weekday().num_days_from_monday().into());
        let month = day.with_day(1).expect("valid month");
        [
            Self {
                event_type: "daily_summary",
                label: "harian",
                start: day - Days::new(1),
                end: day,
            },
            Self {
                event_type: "weekly_summary",
                label: "mingguan",
                start: monday - Days::new(7),
                end: monday,
            },
            Self {
                event_type: "monthly_summary",
                label: "bulanan",
                start: month - Months::new(1),
                end: month,
            },
        ]
        .into_iter()
        .filter(move |period| {
            now.naive_local() >= period.end.and_hms_opt(7, 0, 0).expect("valid schedule")
        })
    }

    fn event_key(&self) -> String {
        format!("appmon:{}:{}", self.event_type, self.end)
    }

    fn utc_midnight(day: NaiveDate) -> DateTime<Utc> {
        WIB.from_local_datetime(&day.and_hms_opt(0, 0, 0).expect("valid midnight"))
            .single()
            .expect("fixed time zone")
            .with_timezone(&Utc)
    }
}

fn worker_status(health: &serde_json::Value) -> &'static str {
    if health["responsive"] == true && health["error_code"].is_null() {
        "normal"
    } else {
        "perlu perhatian"
    }
}

pub(crate) async fn enqueue(state: &AppState, now: DateTime<Utc>) -> Result<bool, ApiError> {
    let wib = now.with_timezone(&WIB);
    state.configuration.initialize(&state.pool).await?;
    let snapshot = state.configuration.snapshot().await;
    let settings = serde_json::Value::Object(snapshot.settings);
    if settings["telegram_alerts_enabled"] != true
        || ["telegram_bot_token", "telegram_chat_id"]
            .iter()
            .any(|key| snapshot.secret_status.get(*key) != Some(&true))
        || settings["alerts_maintenance_until"]
            .as_str()
            .and_then(|value| DateTime::parse_from_rfc3339(value).ok())
            .is_some_and(|until| now < until)
    {
        return Ok(false);
    }
    let day = wib.date_naive();
    let periods: Vec<_> = Period::due(wib)
        .filter(|period| settings[format!("telegram_{}_enabled", period.event_type)] == true)
        .map(|period| (period.event_key(), period))
        .collect();
    if periods.is_empty() {
        return Ok(false);
    }
    let keys: Vec<_> = periods.iter().map(|(key, _)| key.as_str()).collect();
    let mut tx = state.pool.begin().await.map_err(ApiError::storage_from)?;
    let acquired: bool = sqlx::query_scalar("SELECT pg_try_advisory_xact_lock(746521906)")
        .fetch_one(&mut *tx)
        .await
        .map_err(ApiError::storage_from)?;
    if !acquired {
        return Ok(false);
    }
    let queued: Vec<String> =
        sqlx::query_scalar("SELECT event_key FROM alert_outbox WHERE event_key=ANY($1)")
            .bind(&keys)
            .fetch_all(&mut *tx)
            .await
            .map_err(ApiError::storage_from)?;
    let pending_periods: Vec<_> = periods
        .into_iter()
        .filter(|(key, _)| !queued.contains(key))
        .collect();
    if pending_periods.is_empty() {
        return Ok(false);
    }

    let rows = sqlx::query(
        "SELECT d.is_active AND d.in_use AS active,
            CASE WHEN l.checked_at BETWEEN $1::timestamptz-make_interval(secs =>
                COALESCE(s.interval_seconds,d.scan_interval_override,$2)+30) AND $1
                THEN l.result_json#>>'{http,online}' END AS http_online,
            COALESCE(CASE WHEN ds.ssl_certificate_state->>'generation'=d.generation::text
                THEN ds.ssl_certificate_state#>>'{certificate,not_after}' END,
                l.result_json#>>'{ssl,expiry_date}') AS expiry,
            p.ssl_warn_days_override,p.ssl_critical_days_override
         FROM monitored_domains d
         LEFT JOIN monitor_latest_results l ON l.domain_id=d.domain_id AND l.generation=d.generation
         LEFT JOIN monitor_schedules s ON s.domain_id=d.domain_id AND s.generation=d.generation
         LEFT JOIN monitor_domain_state ds ON ds.domain_id=d.domain_id
         LEFT JOIN monitor_domain_profile_settings p ON p.domain_id=d.domain_id
         WHERE d.managed AND d.retired_at IS NULL",
    )
    .bind(now)
    .bind(settings["scheduler_interval"].as_i64().unwrap_or(60) as i32)
    .fetch_all(&mut *tx)
    .await
    .map_err(ApiError::storage_from)?;

    let mut domains = DomainCounts::default();
    for row in rows {
        if !row.get::<bool, _>("active") {
            domains.paused += 1;
            continue;
        }
        match row.get::<Option<&str>, _>("http_online") {
            Some("true") => domains.online += 1,
            Some("false") => domains.offline += 1,
            _ => domains.unknown += 1,
        }
        let expiry = row
            .get::<Option<&str>, _>("expiry")
            .and_then(crate::alerts::ssl_expiry_date);
        let (warn, critical) = crate::alerts::ssl_expiry_thresholds(
            &settings,
            row.get("ssl_warn_days_override"),
            row.get("ssl_critical_days_override"),
        );
        match expiry.map(|expiry| expiry.signed_duration_since(day).num_days()) {
            Some(days) if days < 0 => domains.expired += 1,
            Some(days) if days <= critical => domains.critical += 1,
            Some(days) if days <= warn => domains.warning += 1,
            Some(_) => domains.validity_remaining += 1,
            None => domains.ssl_unknown += 1,
        }
    }

    let health = sqlx::query(
        "SELECT
            (SELECT count(*) FROM monitor_incidents WHERE NOT resolved) AS open,
            (SELECT count(*) FROM jobs WHERE job_type='monitoring' AND status='pending') AS pending,
            (SELECT count(*) FROM jobs WHERE job_type='monitoring' AND status='running') AS running",
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(ApiError::storage_from)?;
    let open: i64 = health.get("open");
    let pending: i64 = health.get("pending");
    let running: i64 = health.get("running");
    let scheduler = worker_status(&state.monitoring.worker_health());
    let ssl_worker = worker_status(&state.monitoring.ssl_digest_health());
    let mut inserted = false;
    for (key, period) in pending_periods {
        let (opened, recovered): (i64, i64) = sqlx::query_as(
            "SELECT
                (SELECT count(*) FROM monitor_incidents WHERE opened_at >= $1 AND opened_at < $2),
                (SELECT count(*) FROM monitor_incidents WHERE resolved AND resolved_at >= $1 AND resolved_at < $2)",
        )
        .bind(Period::utc_midnight(period.start))
        .bind(Period::utc_midnight(period.end))
        .fetch_one(&mut *tx)
        .await
        .map_err(ApiError::storage_from)?;
        let last_day = period.end - Days::new(1);
        let (header, incidents) = if period.event_type == "daily_summary" {
            (
                format!("Ringkasan harian AppMon · {day} WIB"),
                format!(
                    "Insiden: {open} terbuka saat ini. Pada {last_day} WIB: {opened} baru, {recovered} pulih."
                ),
            )
        } else {
            let capture = wib.format("%Y-%m-%d %H:%M");
            (
                format!(
                    "Ringkasan {} AppMon\nPeriode: {} s.d. {last_day} (inklusif)\nZona waktu: Asia/Jakarta (WIB, UTC+07:00)\nKondisi saat dirangkum: {capture} WIB",
                    period.label, period.start
                ),
                format!(
                    "Insiden: {opened} baru dan {recovered} pulih dalam periode. {open} terbuka saat dirangkum."
                ),
            )
        };
        let payload = format!(
            "{header}\n\n\
             Domain: {} online, {} offline, {} tanpa observasi terkini, {} dijeda/nonaktif.\n\
             {incidents}\n\
             SSL: {} kedaluwarsa, {} kritis, {} peringatan, {} di luar ambang, {} belum diketahui.\n\
             Kesehatan AppMon: basis data merespons, scheduler {scheduler}, digest SSL {ssl_worker}. Pemeriksaan: {pending} menunggu, {running} berjalan.",
            domains.online,
            domains.offline,
            domains.unknown,
            domains.paused,
            domains.expired,
            domains.critical,
            domains.warning,
            domains.validity_remaining,
            domains.ssl_unknown,
        );
        inserted |= sqlx::query(
            "INSERT INTO alert_outbox(event_id,event_key,domain,payload,severity,event_type,next_attempt_at)
             VALUES(gen_random_uuid(),$1,'AppMon',$2,'info',$3,$4)
             ON CONFLICT(event_key) WHERE event_key IS NOT NULL DO NOTHING",
        )
        .bind(key)
        .bind(payload)
        .bind(period.event_type)
        .bind(now)
        .execute(&mut *tx)
        .await
        .map_err(ApiError::storage_from)?
        .rows_affected() == 1;
    }
    tx.commit().await.map_err(ApiError::storage_from)?;
    Ok(inserted)
}

#[derive(Default)]
struct DomainCounts {
    online: u64,
    offline: u64,
    unknown: u64,
    paused: u64,
    expired: u64,
    critical: u64,
    warning: u64,
    validity_remaining: u64,
    ssl_unknown: u64,
}

pub(crate) async fn run(state: &AppState) {
    loop {
        let result = tokio::select! {
            biased;
            _ = state.cancel.cancelled() => return,
            result = enqueue(state, Utc::now()) => result,
        };
        if let Err(error) = result {
            tracing::warn!(code = error.code, "Telegram summary cycle failed");
        }
        tokio::select! {
            _ = state.cancel.cancelled() => return,
            _ = tokio::time::sleep(std::time::Duration::from_secs(30)) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calendar_periods_cover_leap_month_year_change_and_late_start() {
        for (at, kind, start, end) in [
            (
                "2024-03-03T18:00:00Z",
                "monthly_summary",
                "2024-02-01",
                "2024-03-01",
            ),
            (
                "2024-01-01T00:00:00Z",
                "weekly_summary",
                "2023-12-25",
                "2024-01-01",
            ),
            (
                "2024-01-01T00:00:00Z",
                "monthly_summary",
                "2023-12-01",
                "2024-01-01",
            ),
            (
                "2024-01-02T18:00:00Z",
                "weekly_summary",
                "2023-12-25",
                "2024-01-01",
            ),
        ] {
            let now = at.parse::<DateTime<Utc>>().unwrap().with_timezone(&WIB);
            let period = Period::due(now)
                .find(|period| period.event_type == kind)
                .unwrap();
            assert_eq!(period.start.to_string(), start);
            assert_eq!(period.end.to_string(), end);
        }
        let before = "2023-12-31T23:59:59Z".parse::<DateTime<Utc>>().unwrap();
        assert_eq!(Period::due(before.with_timezone(&WIB)).count(), 0);
    }
}
