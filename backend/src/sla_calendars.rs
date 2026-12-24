use crate::{app::AppState, auth::Principal, domains::canonicalize, error::ApiError};
use axum::{
    Json, Router,
    extract::{Path, State},
    http::header,
    routing::get,
};
use chrono::{DateTime, Datelike, TimeZone, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::PgConnection;
use uuid::Uuid;

#[derive(sqlx::FromRow)]
struct Version {
    revision: Uuid,
    calendar: sqlx::types::Json<Option<Calendar>>,
    effective_from: DateTime<Utc>,
}

impl Version {
    fn public(&self) -> Value {
        json!({
            "revision":self.revision,"calendar":self.calendar.0,
            "effective_from":self.effective_from,
        })
    }
}

async fn current(conn: &mut PgConnection, domain_id: Uuid) -> Result<Option<Version>, ApiError> {
    sqlx::query_as(
        "SELECT revision,calendar,effective_from FROM monitor_sla_calendar_versions
         WHERE domain_id=$1 ORDER BY effective_from DESC LIMIT 1",
    )
    .bind(domain_id)
    .fetch_optional(conn)
    .await
    .map_err(ApiError::storage_from)
}

type CalendarResponse = ([(header::HeaderName, &'static str); 1], Json<Value>);

fn response(domain: &str, version: Option<&Version>) -> CalendarResponse {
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
) -> Result<CalendarResponse, ApiError> {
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
struct ChangeCalendar {
    calendar: sqlx::types::Json<Option<Calendar>>,
    expected_revision: Option<Uuid>,
}

async fn update(
    State(state): State<AppState>,
    principal: Principal,
    Path(domain): Path<String>,
    Json(change): Json<ChangeCalendar>,
) -> Result<CalendarResponse, ApiError> {
    principal.require_admin()?;
    let domain = canonicalize(&domain)?;
    let mut calendar = change.calendar.0;
    if let Some(calendar) = &mut calendar {
        calendar.validate()?;
        calendar.weekdays.sort_unstable();
    }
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
            "SLA_CALENDAR_CHANGED",
            "SLA calendar changed; reload the current calendar",
        ));
    }
    if old.as_ref().is_some_and(|v| v.calendar.0 == calendar) {
        tx.commit().await.map_err(ApiError::storage_from)?;
        return Ok(response(&domain, old.as_ref()));
    }
    let version: Version = sqlx::query_as(
        "INSERT INTO monitor_sla_calendar_versions(domain_id,calendar,effective_from,author_user_id)
         VALUES($1,$2,GREATEST(clock_timestamp(),$3::timestamptz+interval '1 microsecond'),$4)
         RETURNING revision,calendar,effective_from",
    )
    .bind(domain_id)
    .bind(sqlx::types::Json(calendar))
    .bind(old.as_ref().map(|v| v.effective_from))
    .bind(principal.user_id)
    .fetch_one(&mut *tx)
    .await
    .map_err(ApiError::storage_from)?;
    crate::audit::record(
        &mut tx,
        &principal.username,
        "sla.calendar.update",
        &domain,
        &json!({"before":old.as_ref().map(Version::public),"after":version.public()}),
    )
    .await?;
    tx.commit().await.map_err(ApiError::storage_from)?;
    Ok(response(&domain, Some(&version)))
}

pub(crate) type Window = (DateTime<Utc>, DateTime<Utc>);

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Hours {
    open_minute: u16,
    close_minute: u16,
}

impl Hours {
    fn valid(&self) -> bool {
        self.open_minute < self.close_minute && self.close_minute <= 1440
    }
}

#[derive(Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Calendar {
    timezone: String,
    weekdays: Vec<u8>,
    hours: Hours,
    exceptions: std::collections::BTreeMap<chrono::NaiveDate, Option<Hours>>,
}

impl Calendar {
    fn validate(&self) -> Result<(), ApiError> {
        let days: std::collections::BTreeSet<_> = self.weekdays.iter().copied().collect();
        if self.timezone.parse::<chrono_tz::Tz>().is_err()
            || days.len() != self.weekdays.len()
            || days.is_empty()
            || days.iter().any(|day| !(1..=7).contains(day))
            || !self.hours.valid()
            || self.exceptions.len() > 366
            || self.exceptions.iter().any(|(date, hours)| {
                !(1970..=2201).contains(&date.year())
                    || hours.as_ref().is_some_and(|hours| !hours.valid())
            })
        {
            return Err(ApiError::validation());
        }
        Ok(())
    }

    fn excluded(
        &self,
        start: DateTime<Utc>,
        end: DateTime<Utc>,
        out: &mut Vec<Window>,
    ) -> Result<(), ApiError> {
        let timezone: chrono_tz::Tz = self.timezone.parse().map_err(|_| ApiError::storage())?;
        let mut date = start.with_timezone(&timezone).date_naive();
        let last = end.with_timezone(&timezone).date_naive();
        let mut cursor = start;
        while date <= last {
            let hours = self.exceptions.get(&date).map_or_else(
                || {
                    self.weekdays
                        .contains(&(date.weekday().number_from_monday() as u8))
                        .then_some(&self.hours)
                },
                Option::as_ref,
            );
            if let Some(hours) = hours {
                let open = boundary(timezone, date, hours.open_minute, true).max(start);
                let close = boundary(timezone, date, hours.close_minute, false).min(end);
                if open < close {
                    if cursor < open {
                        out.push((cursor, open));
                    }
                    cursor = cursor.max(close);
                }
            }
            date = date.succ_opt().expect("bounded report date");
        }
        if cursor < end {
            out.push((cursor, end));
        }
        Ok(())
    }
}

fn boundary(
    timezone: chrono_tz::Tz,
    date: chrono::NaiveDate,
    minute: u16,
    opening: bool,
) -> DateTime<Utc> {
    let mut local =
        date.and_hms_opt(0, 0, 0).expect("midnight") + chrono::Duration::minutes(i64::from(minute));
    loop {
        use chrono::LocalResult::*;
        match timezone.from_local_datetime(&local) {
            Single(at) => return at.with_timezone(&Utc),
            Ambiguous(first, last) => {
                return if opening {
                    first.min(last)
                } else {
                    first.max(last)
                }
                .with_timezone(&Utc);
            }
            None => local += chrono::Duration::minutes(1),
        }
    }
}

#[derive(Serialize, sqlx::FromRow)]
pub(crate) struct Period {
    revision: Uuid,
    period_start: DateTime<Utc>,
    period_end: DateTime<Utc>,
    calendar: sqlx::types::Json<Option<Calendar>>,
}

pub(crate) fn exclusions(periods: &[Period]) -> Result<Vec<Window>, ApiError> {
    let mut excluded = vec![];
    for period in periods {
        if let Some(calendar) = &period.calendar.0 {
            calendar.excluded(period.period_start, period.period_end, &mut excluded)?;
        }
    }
    Ok(excluded)
}

pub(crate) async fn periods(
    conn: &mut PgConnection,
    domain: &str,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
) -> Result<Vec<Period>, ApiError> {
    let periods: Vec<Period> = sqlx::query_as(
        "WITH selected AS (
             SELECT domain_id FROM monitored_domains WHERE domain=$1 AND managed
         ), boundaries AS (
             (SELECT revision,calendar,$2::timestamptz AS period_start
              FROM monitor_sla_calendar_versions JOIN selected USING(domain_id)
              WHERE effective_from<=$2 ORDER BY effective_from DESC LIMIT 1)
             UNION ALL
             SELECT revision,calendar,effective_from FROM monitor_sla_calendar_versions
             JOIN selected USING(domain_id) WHERE effective_from>$2 AND effective_from<$3
         )
         SELECT revision,calendar,period_start,
                lead(period_start,1,$3::timestamptz) OVER (ORDER BY period_start) AS period_end
         FROM boundaries ORDER BY period_start LIMIT 501",
    )
    .bind(domain)
    .bind(start)
    .bind(end)
    .fetch_all(conn)
    .await
    .map_err(ApiError::storage_from)?;
    if periods.len() > 500 {
        return Err(ApiError::new(
            axum::http::StatusCode::UNPROCESSABLE_ENTITY,
            "ANALYTICS_LIMIT",
            "Calendar revisions exceed report limit; shorten the period",
        ));
    }
    Ok(periods)
}

pub(crate) fn router() -> Router<AppState> {
    Router::new()
        .route("/sla/{domain}/calendar", get(get_current).put(update))
        .layer(axum::extract::DefaultBodyLimit::max(32_768))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_calendar_handles_dst_gaps_and_repeated_hours() {
        let tz = chrono_tz::America::New_York;
        let spring = chrono::NaiveDate::from_ymd_opt(2026, 3, 8).unwrap();
        let fall = chrono::NaiveDate::from_ymd_opt(2026, 11, 1).unwrap();
        assert_eq!(
            boundary(tz, spring, 150, true),
            "2026-03-08T07:00:00Z".parse::<DateTime<Utc>>().unwrap()
        );
        assert_eq!(
            boundary(tz, fall, 90, true),
            "2026-11-01T05:30:00Z".parse::<DateTime<Utc>>().unwrap()
        );
        assert_eq!(
            boundary(tz, fall, 90, false),
            "2026-11-01T06:30:00Z".parse::<DateTime<Utc>>().unwrap()
        );
    }

    #[test]
    fn closed_weekend_can_reopen_and_weekday_exception_can_close() {
        let calendar: Calendar = serde_json::from_value(json!({
            "timezone":"Asia/Jakarta","weekdays":[1,2,3,4,5],
            "hours":{"open_minute":540,"close_minute":1020},
            "exceptions":{
                "2026-12-19":{"open_minute":540,"close_minute":600},
                "2026-12-21":null
            }
        }))
        .unwrap();
        assert!(calendar.validate().is_ok());
        let start = "2026-12-18T17:00:00Z".parse::<DateTime<Utc>>().unwrap();
        let end = "2026-12-21T17:00:00Z".parse::<DateTime<Utc>>().unwrap();
        let mut exclusions = vec![];
        calendar.excluded(start, end, &mut exclusions).unwrap();
        assert_eq!(
            exclusions,
            [
                (
                    start,
                    "2026-12-19T02:00:00Z".parse::<DateTime<Utc>>().unwrap()
                ),
                (
                    "2026-12-19T03:00:00Z".parse::<DateTime<Utc>>().unwrap(),
                    end
                ),
            ]
        );
    }
}
