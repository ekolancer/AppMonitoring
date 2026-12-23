use crate::{app::AppState, error::ApiError};
use chrono::{DateTime, Duration, Timelike, Utc};
use sqlx::Row;

fn worker_status(health: &serde_json::Value) -> &'static str {
    if health["responsive"] == true && health["error_code"].is_null() {
        "normal"
    } else {
        "perlu perhatian"
    }
}

pub(crate) async fn enqueue(state: &AppState, now: DateTime<Utc>) -> Result<bool, ApiError> {
    let wib = now + Duration::hours(7);
    if wib.hour() < 7 {
        return Ok(false);
    }
    state.configuration.initialize(&state.pool).await?;
    let snapshot = state.configuration.snapshot().await;
    let settings = serde_json::Value::Object(snapshot.settings);
    if settings["telegram_daily_summary_enabled"] != true
        || settings["telegram_alerts_enabled"] != true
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
    let event_key = format!("appmon:daily_summary:{day}");
    let mut tx = state.pool.begin().await.map_err(ApiError::storage_from)?;
    let acquired: bool = sqlx::query_scalar("SELECT pg_try_advisory_xact_lock(746521906)")
        .fetch_one(&mut *tx)
        .await
        .map_err(ApiError::storage_from)?;
    if !acquired {
        return Ok(false);
    }
    let exists: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM alert_outbox WHERE event_key=$1)")
            .bind(&event_key)
            .fetch_one(&mut *tx)
            .await
            .map_err(ApiError::storage_from)?;
    if exists {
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

    let midnight = day.and_hms_opt(0, 0, 0).expect("valid midnight").and_utc() - Duration::hours(7);
    let previous_day = day - Duration::days(1);
    let incidents = sqlx::query(
        "SELECT
            (SELECT count(*) FROM monitor_incidents WHERE NOT resolved) AS open,
            (SELECT count(*) FROM monitor_incidents WHERE opened_at >= $1 AND opened_at < $2) AS opened,
            (SELECT count(*) FROM monitor_incidents WHERE resolved AND resolved_at >= $1 AND resolved_at < $2) AS recovered,
            (SELECT count(*) FROM jobs WHERE job_type='monitoring' AND status='pending') AS pending,
            (SELECT count(*) FROM jobs WHERE job_type='monitoring' AND status='running') AS running",
    )
    .bind(midnight - Duration::days(1))
    .bind(midnight)
    .fetch_one(&mut *tx)
    .await
    .map_err(ApiError::storage_from)?;

    let open: i64 = incidents.get("open");
    let opened: i64 = incidents.get("opened");
    let recovered: i64 = incidents.get("recovered");
    let pending: i64 = incidents.get("pending");
    let running: i64 = incidents.get("running");
    let scheduler = worker_status(&state.monitoring.worker_health());
    let ssl_worker = worker_status(&state.monitoring.ssl_digest_health());
    let payload = format!(
        "Ringkasan harian AppMon · {day} WIB\n\n\
         Domain: {} online, {} offline, {} tanpa observasi terkini, {} dijeda/nonaktif.\n\
         Insiden: {open} terbuka saat ini. Pada {previous_day} WIB: {opened} baru, {recovered} pulih.\n\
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
    let inserted = sqlx::query(
        "INSERT INTO alert_outbox(event_id,event_key,domain,payload,severity,event_type,next_attempt_at)
         VALUES(gen_random_uuid(),$1,'AppMon',$2,'info','daily_summary',$3)
         ON CONFLICT(event_key) WHERE event_key IS NOT NULL DO NOTHING",
    )
    .bind(event_key)
    .bind(payload)
    .bind(now)
    .execute(&mut *tx)
    .await
    .map_err(ApiError::storage_from)?
    .rows_affected() == 1;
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
            tracing::warn!(code = error.code, "Daily Telegram summary cycle failed");
        }
        tokio::select! {
            _ = state.cancel.cancelled() => return,
            _ = tokio::time::sleep(std::time::Duration::from_secs(30)) => {}
        }
    }
}
