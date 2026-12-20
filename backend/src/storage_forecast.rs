use crate::{app::AppState, storage_capacity};
use chrono::{DateTime, Duration, Utc};
use serde::Serialize;
use sqlx::PgPool;
use std::{
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};
use tokio::time::{Duration as Wait, sleep};

const HORIZON_DAYS: u32 = 30;
const MIN_SAMPLES: usize = 3;
const MIN_SPAN_HOURS: i64 = 48;
const MEASUREMENT_INTERVAL: Wait = Wait::from_secs(6 * 3600);
const RETRY_INTERVAL: Wait = Wait::from_secs(60);
const SCOPES: [&str; 4] = [
    "database",
    "native_backup",
    "backend_root_filesystem",
    "backup_filesystem",
];

#[derive(Serialize)]
pub(crate) struct Forecast {
    sampled_at: DateTime<Utc>,
    horizon_days: u32,
    min_samples: usize,
    min_span_hours: i64,
    series: Vec<Series>,
}

#[derive(Serialize)]
struct Series {
    scope: &'static str,
    status: &'static str,
    sample_count: usize,
    span_hours: i64,
    last_sample_at: Option<DateTime<Utc>>,
    current_bytes: Option<i64>,
    estimate: Option<Estimate>,
}

#[derive(Serialize)]
struct Estimate {
    bytes_per_day: f64,
    projected_bytes: i64,
    lower_bytes: i64,
    upper_bytes: i64,
    days_until_full: Option<f64>,
}

struct Measurement {
    scope: &'static str,
    key: String,
    bytes: i64,
    capacity: Option<i64>,
}

type Sample = (DateTime<Utc>, i64);

impl Series {
    fn unavailable(scope: &'static str) -> Self {
        Self {
            scope,
            status: "unavailable",
            sample_count: 0,
            span_hours: 0,
            last_sample_at: None,
            current_bytes: None,
            estimate: None,
        }
    }
}

fn projection(scope: &'static str, samples: &[Sample], capacity: Option<i64>) -> Series {
    let Some(&(first_at, first_bytes)) = samples.first() else {
        return Series::unavailable(scope);
    };
    let &(last_at, last_bytes) = samples.last().unwrap();
    let span = last_at - first_at;
    let mut series = Series {
        scope,
        status: "insufficient_samples",
        sample_count: samples.len(),
        span_hours: span.num_hours(),
        last_sample_at: Some(last_at),
        current_bytes: Some(last_bytes),
        estimate: None,
    };
    if samples.len() < MIN_SAMPLES || span < Duration::hours(MIN_SPAN_HOURS) {
        return series;
    }

    let rate = |a: Sample, b: Sample| {
        let seconds = (b.0 - a.0).num_seconds();
        (seconds > 0).then(|| (b.1 - a.1) as f64 * 86400. / seconds as f64)
    };
    let trend = rate((first_at, first_bytes), (last_at, last_bytes)).unwrap();
    let (low, high) = samples
        .windows(2)
        .filter_map(|pair| rate(pair[0], pair[1]))
        .fold((trend, trend), |(low, high), value| {
            (low.min(value), high.max(value))
        });
    let remaining = |rate: f64| {
        (last_bytes as f64 + rate * f64::from(HORIZON_DAYS))
            .round()
            .clamp(0., capacity.unwrap_or(i64::MAX) as f64) as i64
    };
    let full = capacity.and_then(|_| {
        if last_bytes == 0 {
            Some(0.)
        } else if trend < 0. {
            let days = last_bytes as f64 / -trend;
            (days <= f64::from(HORIZON_DAYS)).then_some((days * 10.).round() / 10.)
        } else {
            None
        }
    });
    series.status = "estimated";
    series.estimate = Some(Estimate {
        bytes_per_day: trend,
        projected_bytes: remaining(trend),
        lower_bytes: remaining(low),
        upper_bytes: remaining(high),
        days_until_full: full,
    });
    series
}

fn disk_measurement(path: &Path, scope: &'static str) -> Option<Measurement> {
    let meta = fs::metadata(path).ok()?;
    let capacity = storage_capacity::probe(path).ok()?;
    Some(Measurement {
        scope,
        key: format!("{}:{}:{}", meta.dev(), meta.ino(), capacity.total_bytes),
        bytes: capacity.available_bytes.try_into().ok()?,
        capacity: Some(capacity.total_bytes.try_into().ok()?),
    })
}

fn native_backup_measurement(path: &Path) -> Option<Measurement> {
    let meta = fs::metadata(path).ok()?;
    let mut bytes: i64 = 0;
    for entry in fs::read_dir(path).ok()? {
        let entry = entry.ok()?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        if !crate::backup::safe_name(name.strip_suffix(".json").unwrap_or(name)) {
            continue;
        }
        let meta = match fs::symlink_metadata(entry.path()) {
            Ok(meta) => meta,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => return None,
        };
        if meta.is_file() {
            bytes = bytes.checked_add(meta.len().try_into().ok()?)?;
        }
    }
    Some(Measurement {
        scope: "native_backup",
        key: format!("{}:{}", meta.dev(), meta.ino()),
        bytes,
        capacity: None,
    })
}

async fn collect(pool: &PgPool, backup_path: Option<PathBuf>) -> Result<Forecast, sqlx::Error> {
    let filesystems = tokio::task::spawn_blocking(move || {
        let mut measurements = Vec::new();
        measurements.extend(disk_measurement(Path::new("/"), "backend_root_filesystem"));
        if let Some(path) = backup_path {
            measurements.extend(disk_measurement(&path, "backup_filesystem"));
            measurements.extend(native_backup_measurement(&path));
        }
        measurements
    })
    .await
    .map_err(|e| sqlx::Error::Protocol(e.to_string()))?;

    let mut tx = pool.begin().await?;
    let (db, size, now): (String, i64, DateTime<Utc>) = sqlx::query_as(
        "SELECT current_database()::text, pg_database_size(current_database()), clock_timestamp()",
    )
    .fetch_one(&mut *tx)
    .await?;
    let mut measurements = filesystems;
    measurements.push(Measurement {
        scope: "database",
        key: db,
        bytes: size,
        capacity: None,
    });
    let mut series = Vec::with_capacity(SCOPES.len());
    let day = now.date_naive();
    sqlx::query("DELETE FROM storage_capacity_samples WHERE sample_day < $1")
        .bind(day - Duration::days(60))
        .execute(&mut *tx)
        .await?;
    for scope in SCOPES {
        let Some(sample) = measurements.iter().find(|item| item.scope == scope) else {
            series.push(Series::unavailable(scope));
            continue;
        };
        sqlx::query(
            "INSERT INTO storage_capacity_samples(scope,source_key,sample_day,sampled_at,sample_bytes)
             VALUES($1,$2,$3,$4,$5)
             ON CONFLICT(scope,source_key,sample_day) DO UPDATE
             SET sampled_at=EXCLUDED.sampled_at,sample_bytes=EXCLUDED.sample_bytes
             WHERE storage_capacity_samples.sampled_at < EXCLUDED.sampled_at",
        ).bind(scope).bind(&sample.key).bind(day).bind(now).bind(sample.bytes)
            .execute(&mut *tx).await?;
        let history: Vec<Sample> = sqlx::query_as(
            "SELECT sampled_at,sample_bytes FROM storage_capacity_samples
             WHERE scope=$1 AND source_key=$2 AND sample_day BETWEEN $3 AND $4 AND sampled_at<=$5
             ORDER BY sample_day",
        )
        .bind(scope)
        .bind(&sample.key)
        .bind(day - Duration::days(30))
        .bind(day)
        .bind(now)
        .fetch_all(&mut *tx)
        .await?;
        series.push(projection(scope, &history, sample.capacity));
    }
    tx.commit().await?;
    Ok(Forecast {
        sampled_at: now,
        horizon_days: HORIZON_DAYS,
        min_samples: MIN_SAMPLES,
        min_span_hours: MIN_SPAN_HOURS,
        series,
    })
}

pub async fn run(state: AppState) {
    let backup = std::env::var_os("BACKUP_DIR").map(PathBuf::from);
    loop {
        let delay = tokio::select! {
            biased;
            _ = state.cancel.cancelled() => return,
            result = collect(&state.pool, backup.clone()) => match result {
                Ok(forecast) => {
                    *state.storage_forecast.write().unwrap_or_else(|error| error.into_inner()) = Some(forecast);
                    MEASUREMENT_INTERVAL
                }
                Err(_) => {
                    tracing::warn!(event = "storage_forecast_sample_failed", "storage forecast sample unavailable");
                    RETRY_INTERVAL
                }
            }
        };
        tokio::select! {
            _ = state.cancel.cancelled() => return,
            _ = sleep(delay) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn samples(values: &[(i64, i64)]) -> Vec<Sample> {
        let now = DateTime::from_timestamp(1_700_000_000, 0).unwrap();
        values
            .iter()
            .map(|(hours, bytes)| (now + Duration::hours(*hours), *bytes))
            .collect()
    }

    #[test]
    fn requires_three_samples_spanning_two_days() {
        for data in [
            samples(&[(0, 100), (72, 120)]),
            samples(&[(0, 100), (24, 110), (47, 120)]),
        ] {
            let forecast = projection("database", &data, None);
            assert_eq!(forecast.status, "insufficient_samples");
            assert!(forecast.estimate.is_none());
        }
        assert_eq!(projection("database", &[], None).status, "unavailable");
    }

    #[test]
    fn estimates_database_growth_and_a_range_from_unequal_spacing() {
        let forecast = projection(
            "database",
            &samples(&[(0, 100), (24, 110), (72, 150)]),
            None,
        );
        let estimate = forecast.estimate.unwrap();
        assert_eq!(estimate.projected_bytes, 650);
        assert_eq!((estimate.lower_bytes, estimate.upper_bytes), (450, 750));
        assert_eq!(estimate.days_until_full, None);
    }

    #[test]
    fn native_backup_retention_and_disk_limits_do_not_invent_exhaustion() {
        let forecast = projection(
            "native_backup",
            &samples(&[(0, 100), (24, 200), (48, 100)]),
            None,
        );
        let estimate = forecast.estimate.unwrap();
        assert_eq!(estimate.bytes_per_day, 0.);
        assert_eq!(
            (
                estimate.lower_bytes,
                estimate.projected_bytes,
                estimate.upper_bytes
            ),
            (0, 100, 3100)
        );

        let down = projection(
            "backup_filesystem",
            &samples(&[(0, 250), (24, 200), (48, 150)]),
            Some(500),
        );
        let estimate = down.estimate.unwrap();
        assert_eq!(estimate.projected_bytes, 0);
        assert_eq!(estimate.days_until_full, Some(3.));

        let up = projection(
            "backup_filesystem",
            &samples(&[(0, 150), (24, 200), (48, 250)]),
            Some(500),
        );
        let estimate = up.estimate.unwrap();
        assert_eq!(estimate.projected_bytes, 500);
        assert_eq!(estimate.days_until_full, None);
    }
}
