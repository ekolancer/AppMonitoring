use crate::{app::AppState, auth::Principal, error::ApiError};
use axum::{Json, Router, extract::State, http::StatusCode, routing::get};
use chrono::{DateTime, TimeDelta, Utc};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::{PgPool, Row};
use std::time::Duration;
use uuid::Uuid;

pub(crate) const SLA_POLICY_VERSION: &str = "marked_windows_v1";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Schedule {
    scope: String,
    target: String,
    starts_at: DateTime<Utc>,
    ends_at: DateTime<Utc>,
    recurrence: String,
    occurrences: u32,
    reason: String,
    mute: bool,
    exclude_sla: bool,
}

async fn create(
    State(state): State<AppState>,
    principal: Principal,
    Json(input): Json<Schedule>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    principal.require_admin()?;
    let target = match input.scope.as_str() {
        "domain" => crate::domains::canonicalize(&input.target)?,
        "environment" if crate::domains::DOMAIN_ENVIRONMENTS.contains(&input.target.as_str()) => {
            input.target
        }
        "service_type" if !input.target.trim().is_empty() && input.target.len() <= 100 => {
            input.target.trim().to_owned()
        }
        _ => return Err(ApiError::validation()),
    };
    let step = match input.recurrence.as_str() {
        "once" if input.occurrences == 1 => TimeDelta::zero(),
        "daily" if (2..=52).contains(&input.occurrences) => TimeDelta::days(1),
        "weekly" if (2..=52).contains(&input.occurrences) => TimeDelta::weeks(1),
        _ => return Err(ApiError::validation()),
    };
    let reason = input.reason.trim();
    let span = input.ends_at - input.starts_at;
    if reason.is_empty()
        || reason.len() > 1000
        || reason.chars().any(char::is_control)
        || span <= TimeDelta::zero()
        || span > TimeDelta::days(7)
        || (step > TimeDelta::zero() && span > step)
    {
        return Err(ApiError::validation());
    }

    let mut tx = state.pool.begin().await.map_err(ApiError::storage_from)?;
    let now: DateTime<Utc> = sqlx::query_scalar("SELECT statement_timestamp()")
        .fetch_one(&mut *tx)
        .await
        .map_err(ApiError::storage_from)?;
    if input.starts_at < now || input.starts_at > now + TimeDelta::days(365) {
        return Err(ApiError::validation());
    }
    let domains: Vec<Uuid> = sqlx::query_scalar(
        "SELECT domain_id FROM monitored_domains WHERE managed AND retired_at IS NULL
         AND CASE $1 WHEN 'domain' THEN domain=$2 WHEN 'environment' THEN environment=$2
                     WHEN 'service_type' THEN lower(service_type)=lower($2) END
         ORDER BY domain_id LIMIT 1001",
    )
    .bind(&input.scope)
    .bind(&target)
    .fetch_all(&mut *tx)
    .await
    .map_err(ApiError::storage_from)?;
    if domains.is_empty() {
        return Err(ApiError::not_found());
    }
    if domains.len() > 1000 {
        return Err(ApiError::validation());
    }

    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO monitor_maintenance_schedules(id,scope,target,reason,mute,exclude_sla,recurrence,created_by)
         VALUES($1,$2,$3,$4,$5,$6,$7,$8)",
    ).bind(id).bind(&input.scope).bind(target).bind(reason).bind(input.mute)
        .bind(input.exclude_sla).bind(&input.recurrence).bind(&principal.username)
        .execute(&mut *tx).await.map_err(ApiError::storage_from)?;
    sqlx::query(
        "INSERT INTO monitor_maintenance_targets(schedule_id,domain_id) SELECT $1,unnest($2::uuid[])",
    ).bind(id).bind(&domains).execute(&mut *tx).await.map_err(ApiError::storage_from)?;
    sqlx::query(
        "INSERT INTO monitor_maintenance_windows(schedule_id,starts_at,ends_at)
         SELECT $1,$2::timestamptz+n*make_interval(secs=>$4),$3::timestamptz+n*make_interval(secs=>$4)
         FROM generate_series(0,$5::integer-1) n",
    ).bind(id).bind(input.starts_at).bind(input.ends_at).bind(step.num_seconds() as f64)
        .bind(input.occurrences as i32).execute(&mut *tx).await.map_err(ApiError::storage_from)?;
    crate::audit::record(
        &mut tx,
        &principal.username,
        "maintenance.schedule.create",
        &id.to_string(),
        &json!({"scope":input.scope,"domains":domains.len(),"occurrences":input.occurrences,
            "mute":input.mute,"exclude_sla":input.exclude_sla,"sla_policy_version":SLA_POLICY_VERSION,
            "starts_at":input.starts_at,"ends_at":input.ends_at,"recurrence":input.recurrence}),
    )
    .await?;
    tx.commit().await.map_err(ApiError::storage_from)?;
    Ok((
        StatusCode::CREATED,
        Json(json!({"id":id,"domains":domains.len(),"occurrences":input.occurrences})),
    ))
}

async fn list(
    State(state): State<AppState>,
    _principal: Principal,
) -> Result<Json<Value>, ApiError> {
    let rows = sqlx::query(
        "WITH visible AS (
            (SELECT w.* FROM monitor_maintenance_windows w WHERE ends_at>statement_timestamp()
                ORDER BY starts_at,id LIMIT 50)
            UNION ALL
            (SELECT w.* FROM monitor_maintenance_windows w WHERE ends_at<=statement_timestamp()
                ORDER BY ends_at DESC,id DESC LIMIT 50)
         )
         SELECT jsonb_build_object(
            'id',w.id,'schedule_id',s.id,'scope',s.scope,'target',s.target,'reason',s.reason,
            'mute',s.mute,'exclude_sla',s.exclude_sla,'recurrence',s.recurrence,
            'starts_at',w.starts_at,'ends_at',w.ends_at,'summary',w.summary,
            'status',CASE WHEN w.ends_at<=statement_timestamp() THEN 'ended'
                WHEN w.starts_at<=statement_timestamp() THEN 'active' ELSE 'upcoming' END,
            'domain_count',(SELECT count(*) FROM monitor_maintenance_targets t WHERE t.schedule_id=s.id)
         ) AS item
         FROM visible w JOIN monitor_maintenance_schedules s ON s.id=w.schedule_id
         ORDER BY (w.ends_at<=statement_timestamp()),w.starts_at DESC,w.id DESC",
    ).fetch_all(&state.pool).await.map_err(ApiError::storage_from)?;
    let items: Vec<Value> = rows.into_iter().map(|row| row.get("item")).collect();
    Ok(Json(json!({"windows":items})))
}

pub(crate) async fn summarize_ended(pool: &PgPool) -> Result<u64, ApiError> {
    let result = sqlx::query(
        "WITH due AS (
             SELECT w.id,w.schedule_id,w.starts_at,w.ends_at FROM monitor_maintenance_windows w
             WHERE w.summary IS NULL AND w.ends_at<=statement_timestamp()
               AND NOT EXISTS (
                   SELECT 1 FROM monitor_maintenance_targets t JOIN jobs j ON j.domain_id=t.domain_id
                   WHERE t.schedule_id=w.schedule_id AND j.job_type='monitoring' AND j.status='running'
                     AND NOT j.diagnostic_only AND j.lease_until>statement_timestamp()
                     AND j.observed_at>=w.starts_at AND j.observed_at<w.ends_at
               )
             ORDER BY w.ends_at,w.id LIMIT 20 FOR UPDATE OF w SKIP LOCKED
         )
         UPDATE monitor_maintenance_windows w SET summarized_at=statement_timestamp(),summary=jsonb_build_object(
             'online',checks.online,'offline',checks.offline,'unknown',checks.unknown,
             'open_incidents_at_end',(SELECT count(*) FROM monitor_maintenance_targets t
                 JOIN monitor_incidents i ON i.domain_id=t.domain_id
                 WHERE t.schedule_id=d.schedule_id AND i.opened_at<d.ends_at
                    AND (i.resolved_at IS NULL OR i.resolved_at>d.ends_at))
         ) FROM due d CROSS JOIN LATERAL (
             SELECT count(*) FILTER(WHERE h.http_online=true) AS online,
                    count(*) FILTER(WHERE h.http_online=false) AS offline,
                    count(*) FILTER(WHERE h.http_online IS NULL) AS unknown
             FROM monitor_maintenance_targets t JOIN monitored_domains domain USING(domain_id)
             JOIN check_history h ON h.domain_id=t.domain_id AND h.domain=domain.domain
             WHERE t.schedule_id=d.schedule_id AND h.checked_at>=d.starts_at AND h.checked_at<d.ends_at
         ) checks WHERE w.id=d.id",
    ).execute(pool).await.map_err(ApiError::storage_from)?;
    Ok(result.rows_affected())
}

pub(crate) async fn run(state: &AppState) {
    let mut tick = tokio::time::interval(Duration::from_secs(30));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            _ = state.cancel.cancelled() => return,
            _ = tick.tick() => {}
        }
        tokio::select! {
            _ = state.cancel.cancelled() => return,
            result = summarize_ended(&state.pool) => {
                if let Err(error) = result {
                    tracing::warn!(code=error.code,"Maintenance summary cycle failed");
                }
            }
        }
    }
}

pub(crate) fn router() -> Router<AppState> {
    Router::new().route("/maintenance", get(list).post(create))
}
