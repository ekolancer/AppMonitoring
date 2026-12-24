use crate::{app::AppState, auth::Principal, domains::canonicalize, error::ApiError};
use axum::{
    Json, Router,
    extract::{Path, State},
    http::header,
    routing::get,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::PgConnection;
use uuid::Uuid;

#[derive(sqlx::FromRow)]
struct Version {
    revision: Uuid,
    target_ppm: i32,
    effective_from: DateTime<Utc>,
}

impl Version {
    fn public(&self) -> Value {
        json!({
            "revision":self.revision,"target_pct":f64::from(self.target_ppm)/10000.0,
            "effective_from":self.effective_from,
        })
    }
}

async fn current(conn: &mut PgConnection, domain_id: Uuid) -> Result<Option<Version>, ApiError> {
    sqlx::query_as(
        "SELECT revision,target_ppm,effective_from FROM monitor_sla_target_versions
         WHERE domain_id=$1 ORDER BY effective_from DESC LIMIT 1",
    )
    .bind(domain_id)
    .fetch_optional(conn)
    .await
    .map_err(ApiError::storage_from)
}

type TargetResponse = ([(header::HeaderName, &'static str); 1], Json<Value>);

fn response(domain: &str, version: Option<&Version>) -> TargetResponse {
    (
        [(header::CACHE_CONTROL, "no-store")],
        Json(json!({
            "domain":domain,"current":version.map(Version::public),
        })),
    )
}

async fn get_current(
    State(state): State<AppState>,
    _: Principal,
    Path(domain): Path<String>,
) -> Result<TargetResponse, ApiError> {
    let domain = canonicalize(&domain)?;
    let mut conn = state.pool.acquire().await.map_err(ApiError::storage_from)?;
    let domain_id: Uuid =
        sqlx::query_scalar("SELECT domain_id FROM monitored_domains WHERE domain=$1 AND managed")
            .bind(&domain)
            .fetch_optional(&mut *conn)
            .await
            .map_err(ApiError::storage_from)?
            .ok_or_else(ApiError::not_found)?;
    Ok(response(
        &domain,
        current(&mut conn, domain_id).await?.as_ref(),
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChangeTarget {
    target_pct: f64,
    expected_revision: Option<Uuid>,
}

async fn update(
    State(state): State<AppState>,
    principal: Principal,
    Path(domain): Path<String>,
    Json(change): Json<ChangeTarget>,
) -> Result<TargetResponse, ApiError> {
    principal.require_admin()?;
    let domain = canonicalize(&domain)?;
    let scaled = change.target_pct * 10000.0;
    let ppm = scaled.round();
    if !(1.0..=1_000_000.0).contains(&ppm) || (scaled - ppm).abs() > 1e-8 {
        return Err(ApiError::validation());
    }
    let ppm = ppm as i32;
    let mut tx = state.pool.begin().await.map_err(ApiError::storage_from)?;
    let domain_id: Uuid = sqlx::query_scalar(
        "SELECT domain_id FROM monitored_domains WHERE domain=$1 AND managed AND retired_at IS NULL
         FOR NO KEY UPDATE",
    )
    .bind(&domain)
    .fetch_optional(&mut *tx)
    .await
    .map_err(ApiError::storage_from)?
    .ok_or_else(ApiError::not_found)?;
    let old = current(&mut tx, domain_id).await?;
    if old.as_ref().map(|v| v.revision) != change.expected_revision {
        return Err(ApiError::conflict(
            "SLA_TARGET_CHANGED",
            "SLA target changed; reload the current target",
        ));
    }
    if old.as_ref().is_some_and(|v| v.target_ppm == ppm) {
        tx.commit().await.map_err(ApiError::storage_from)?;
        return Ok(response(&domain, old.as_ref()));
    }
    let version: Version = sqlx::query_as(
        "INSERT INTO monitor_sla_target_versions(domain_id,target_ppm,effective_from,author_user_id)
         VALUES($1,$2,GREATEST(clock_timestamp(),$3::timestamptz+interval '1 microsecond'),$4)
         RETURNING revision,target_ppm,effective_from",
    )
    .bind(domain_id)
    .bind(ppm)
    .bind(old.as_ref().map(|v| v.effective_from))
    .bind(principal.user_id)
    .fetch_one(&mut *tx)
    .await
    .map_err(ApiError::storage_from)?;
    crate::audit::record(
        &mut tx,
        &principal.username,
        "sla.target.update",
        &domain,
        &json!({"before":old.as_ref().map(Version::public),"after":version.public()}),
    )
    .await?;
    tx.commit().await.map_err(ApiError::storage_from)?;
    Ok(response(&domain, Some(&version)))
}

#[derive(Serialize, sqlx::FromRow)]
pub(crate) struct TargetPeriod {
    pub(crate) target_pct: Option<f64>,
    pub(crate) period_start: DateTime<Utc>,
    pub(crate) period_end: DateTime<Utc>,
}

pub(crate) async fn periods(
    conn: &mut PgConnection,
    domain: &str,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
) -> Result<Vec<TargetPeriod>, ApiError> {
    sqlx::query_as(
        "WITH selected_domain AS (
             SELECT domain_id FROM monitored_domains WHERE domain=$1 AND managed
         ), boundaries AS (
             SELECT $2::timestamptz AS period_start, (
                 SELECT target_ppm FROM monitor_sla_target_versions JOIN selected_domain USING(domain_id)
                 WHERE effective_from<=$2 ORDER BY effective_from DESC LIMIT 1
             ) AS target_ppm
             UNION ALL
             SELECT effective_from,target_ppm FROM monitor_sla_target_versions
             JOIN selected_domain USING(domain_id) WHERE effective_from>$2 AND effective_from<$3
         )
         SELECT period_start,lead(period_start,1,$3::timestamptz) OVER (ORDER BY period_start) AS period_end,
                target_ppm::float8/10000.0 AS target_pct
         FROM boundaries ORDER BY period_start LIMIT 10001",
    )
    .bind(domain)
    .bind(start)
    .bind(end)
    .fetch_all(conn)
    .await
    .map_err(ApiError::storage_from)
}

pub(crate) fn router() -> Router<AppState> {
    Router::new().route("/sla/{domain}/target", get(get_current).put(update))
}
