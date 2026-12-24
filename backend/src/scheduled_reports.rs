use crate::{app::AppState, error::ApiError};
use chrono::{DateTime, Datelike, Months, NaiveDate, Utc};
use serde_json::Value;

const ENABLED: &str = "telegram_monthly_sla_pdf_enabled";

fn due(now: DateTime<Utc>) -> Option<NaiveDate> {
    let local = now.with_timezone(&chrono_tz::Asia::Jakarta);
    let first = local.date_naive().with_day(1)?;
    (local.naive_local() >= first.and_hms_opt(7, 0, 0)?)
        .then(|| first.checked_sub_months(Months::new(1)))
        .flatten()
}

pub(crate) async fn enqueue(state: &AppState, now: DateTime<Utc>) -> Result<bool, ApiError> {
    state.configuration.initialize(&state.pool).await?;
    let snapshot = state.configuration.snapshot().await;
    if snapshot.settings.get(ENABLED) != Some(&Value::Bool(true)) {
        sqlx::query(
            "UPDATE alert_outbox SET status='cancelled',terminal_reason='REPORT_SCHEDULE_DISABLED',
                report_pdf=NULL
             WHERE report_month IS NOT NULL AND status='pending' AND NOT import_hold
               AND dispatch_started_at IS NULL AND (lease_until IS NULL OR lease_until<=clock_timestamp())
               AND NOT EXISTS (SELECT 1 FROM app_config WHERE key=$1 AND value='true')",
        )
        .bind(ENABLED)
        .execute(&state.pool)
        .await
        .map_err(ApiError::storage_from)?;
        return Ok(false);
    }
    if snapshot.settings["alerts_maintenance_until"]
        .as_str()
        .and_then(|until| until.parse::<DateTime<Utc>>().ok())
        .is_some_and(|until| now < until)
    {
        return Ok(false);
    }
    let Some(month) = due(now) else {
        return Ok(false);
    };
    let ready = snapshot.settings["telegram_alerts_enabled"] == true
        && ["telegram_bot_token", "telegram_chat_id"]
            .iter()
            .all(|key| snapshot.secret_status.get(*key) == Some(&true));
    let inserted = sqlx::query(
        "INSERT INTO alert_outbox(event_id,event_key,domain,payload,severity,event_type,
                                  report_month,next_attempt_at,last_error_code)
         SELECT gen_random_uuid(),$1,'AppMon',$2,'info','monthly_sla_pdf',$3,$4,$5
         WHERE EXISTS (SELECT 1 FROM app_config WHERE key=$6 AND value='true')
         ON CONFLICT(event_key) WHERE event_key IS NOT NULL DO NOTHING",
    )
    .bind(format!("appmon:monthly_sla_pdf:{month}"))
    .bind(format!(
        "Laporan SLA bulanan AppMon · {} (WIB)",
        month.format("%Y-%m")
    ))
    .bind(month)
    .bind(now)
    .bind((!ready).then_some("REPORT_TELEGRAM_UNAVAILABLE"))
    .bind(ENABLED)
    .execute(&state.pool)
    .await
    .map_err(ApiError::storage_from)?
    .rows_affected()
        == 1;
    if !ready {
        sqlx::query(
            "UPDATE alert_outbox SET last_error_code='REPORT_TELEGRAM_UNAVAILABLE'
             WHERE report_month IS NOT NULL AND status='pending' AND NOT import_hold
               AND dispatch_started_at IS NULL AND last_error_code IS NULL",
        )
        .execute(&state.pool)
        .await
        .map_err(ApiError::storage_from)?;
    }
    Ok(inserted)
}

pub(crate) async fn generate_next(state: &AppState, now: DateTime<Utc>) -> Result<bool, ApiError> {
    let mut tx = state.pool.begin().await.map_err(ApiError::storage_from)?;
    // The PDF query uses a separate read snapshot. This transaction keeps the job exclusively held.
    let claimed = sqlx::query_as::<_, (i32, NaiveDate, i64, i32)>(
        "SELECT id,report_month,lease_token,report_generation_attempts
         FROM alert_outbox WHERE report_month IS NOT NULL AND report_pdf IS NULL
            AND NOT import_hold AND status='pending' AND next_attempt_at<=clock_timestamp()
            AND EXISTS (SELECT 1 FROM app_config WHERE key=$1 AND value='true')
         ORDER BY next_attempt_at,id FOR UPDATE SKIP LOCKED LIMIT 1",
    )
    .bind(ENABLED)
    .fetch_optional(&mut *tx)
    .await
    .map_err(ApiError::storage_from)?;
    let Some((id, month, fence, attempts)) = claimed else {
        return Ok(false);
    };
    let outcome = crate::reports::scheduled_sla_pdf(state, month, now).await;
    match outcome {
        Ok(pdf) => {
            // The artifact and the pending delivery are committed atomically.
            sqlx::query(
                "UPDATE alert_outbox SET report_pdf=$2,
                    last_error_code=CASE WHEN last_error_code='REPORT_TELEGRAM_UNAVAILABLE' THEN last_error_code END
                 WHERE id=$1",
            ).bind(id).bind(pdf).execute(&mut *tx).await.map_err(ApiError::storage_from)?;
        }
        Err(error) => {
            let (code, retryable) = match error.code {
                "REPORT_TOO_LARGE" | "ANALYTICS_LIMIT" => ("REPORT_GENERATION_LIMIT", false),
                "REPORT_TIMEOUT" => ("REPORT_GENERATION_TIMEOUT", true),
                _ => ("REPORT_GENERATION_FAILED", true),
            };
            let attempt = attempts + 1;
            let retry = retryable && attempt < 5;
            sqlx::query(
                "UPDATE alert_outbox SET report_generation_attempts=$2,lease_token=$3,last_error_code=$4,
                    status=CASE WHEN $5 THEN 'pending' ELSE 'failed' END,
                    terminal_reason=CASE WHEN $5 THEN NULL ELSE $4 END,
                    next_attempt_at=clock_timestamp()+make_interval(mins=>$6)
                 WHERE id=$1",
            ).bind(id).bind(attempt).bind(fence+1).bind(code).bind(retry)
                .bind(1_i32 << attempt).execute(&mut *tx).await.map_err(ApiError::storage_from)?;
            sqlx::query(
                "INSERT INTO alert_delivery_attempts(outbox_id,lease_token,started_at,finished_at,status,error_code)
                 VALUES($1,$2,$3,clock_timestamp(),$4,$5)",
            ).bind(id).bind(fence+1).bind(now)
                .bind(if retry { "retry_scheduled" } else { "failed" })
                .bind(code).execute(&mut *tx).await.map_err(ApiError::storage_from)?;
        }
    }
    tx.commit().await.map_err(ApiError::storage_from)?;
    Ok(true)
}

pub(crate) async fn run(state: &AppState) {
    loop {
        let cycle = async {
            let now = Utc::now();
            enqueue(state, now).await?;
            generate_next(state, now).await
        };
        tokio::select! {
            biased;
            _ = state.cancel.cancelled() => return,
            result = cycle => if let Err(error) = result {
                tracing::warn!(code=error.code, "Scheduled SLA PDF cycle failed");
            },
        }
        tokio::select! {
            _ = state.cancel.cancelled() => return,
            _ = tokio::time::sleep(std::time::Duration::from_secs(60)) => {}
        }
    }
}
