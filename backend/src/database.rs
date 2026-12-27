use crate::config::Settings;
use sqlx::{PgPool, migrate::Migrator, postgres::PgPoolOptions};
use std::time::Duration;
pub static MIGRATOR: Migrator = sqlx::migrate!("./migrations");
pub fn pool(settings: &Settings) -> PgPool {
    configured_pool(settings, 10, settings.db_timeout)
}

pub fn api_pool(settings: &Settings) -> PgPool {
    configured_pool(settings, 6, Duration::from_millis(1200))
}

pub fn worker_pool(settings: &Settings) -> PgPool {
    configured_pool(settings, 6, Duration::from_millis(800))
}

fn configured_pool(settings: &Settings, max_connections: u32, acquire_timeout: Duration) -> PgPool {
    PgPoolOptions::new()
        .max_connections(max_connections)
        .min_connections(0)
        .acquire_timeout(acquire_timeout)
        .after_connect(|connection, _| {
            Box::pin(async move {
                sqlx::query("SELECT set_config('statement_timeout','5s',false), set_config('lock_timeout','2s',false), set_config('TimeZone','UTC',false)")
                .execute(connection)
                .await?;
                Ok(())
            })
        })
        .connect_lazy_with(settings.database.clone())
}
#[derive(serde::Serialize)]
pub(crate) struct PoolUsage {
    pub open: u32,
    pub idle: u32,
    pub in_use: u32,
    pub limit: u32,
    pub acquire_timeout_ms: u64,
}

pub(crate) fn pool_usage(pool: &PgPool) -> PoolUsage {
    let open = pool.size();
    let idle = pool.num_idle().min(open as usize) as u32;
    let options = pool.options();
    PoolUsage {
        open,
        idle,
        in_use: open - idle,
        limit: options.get_max_connections(),
        acquire_timeout_ms: options.get_acquire_timeout().as_millis() as u64,
    }
}

pub async fn schema_ready(pool: &PgPool) -> bool {
    // Match the complete migration set, including checksums and dirty state.
    let Ok(rows) = sqlx::query_as::<_, (i64, Vec<u8>, bool)>(
        "SELECT version, checksum, success FROM _sqlx_migrations ORDER BY version",
    )
    .fetch_all(pool)
    .await
    else {
        return false;
    };
    let expected: Vec<_> = MIGRATOR
        .iter()
        .filter(|m| !m.migration_type.is_down_migration())
        .collect();
    rows.len() == expected.len()
        && rows
            .iter()
            .zip(expected)
            .all(|((v, c, s), m)| *s && *v == m.version && c.as_slice() == m.checksum.as_ref())
}

pub(crate) fn role_url(var: &str) -> Result<Option<String>, &'static str> {
    let Some(path) = std::env::var_os(var) else {
        return Ok(None);
    };
    let metadata =
        std::fs::symlink_metadata(&path).map_err(|_| "DATABASE_ROLE_FILE_UNAVAILABLE")?;
    if !metadata.is_file() || metadata.len() > 4096 {
        return Err("DATABASE_ROLE_FILE_INVALID");
    }
    let value = std::fs::read_to_string(path).map_err(|_| "DATABASE_ROLE_FILE_UNAVAILABLE")?;
    let url = value.trim().to_owned();
    Settings::parse(|key| (key == "DATABASE_URL").then(|| url.clone()))?;
    Ok(Some(url))
}

pub(crate) fn separated_recovery() -> bool {
    std::env::var("APPMON_SEPARATE_RECOVERY").as_deref() == Ok("1")
}

pub(crate) async fn grant_runtime(pool: &PgPool) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;
    let connect: Option<String> = sqlx::query_scalar(
        "SELECT format('GRANT CONNECT ON DATABASE %I TO appmon_runtime',current_database())
         FROM pg_database WHERE datname=current_database() AND datdba=current_user::regrole",
    )
    .fetch_optional(&mut *tx)
    .await?;
    if let Some(connect) = connect {
        sqlx::query(&connect).execute(&mut *tx).await?;
    }
    sqlx::raw_sql(include_str!("runtime-grants.sql"))
        .execute(&mut *tx)
        .await?;
    tx.commit().await
}

pub(crate) async fn restore_destination(url: &str, separated: bool) -> Result<PgPool, sqlx::Error> {
    PgPoolOptions::new()
        .max_connections(2)
        .after_connect(move |conn, _| {
            Box::pin(async move {
                if separated {
                    sqlx::query("SET ROLE appmon_migrator")
                        .execute(conn)
                        .await?;
                }
                Ok(())
            })
        })
        .connect(url)
        .await
}

pub(crate) async fn set_restoring(
    pool: &PgPool,
    enabled: bool,
    separated: bool,
) -> Result<(), sqlx::Error> {
    match (enabled, separated) {
        (_, true) => {
            sqlx::query("SELECT appmon_restore_control.set_restoring($1)")
                .bind(enabled)
                .execute(pool)
                .await?
        }
        (true, false) => {
            sqlx::query("SELECT public.timescaledb_pre_restore()")
                .execute(pool)
                .await?
        }
        (false, false) => {
            sqlx::query("SELECT public.timescaledb_post_restore()")
                .execute(pool)
                .await?
        }
    };
    Ok(())
}

/// Timescale resets the database default and the session running post_restore.
/// Other sessions can still hide compressed rows. Retire the entire staging
/// pool before verification, preserving its role and connection hooks.
pub(crate) async fn finish_restore(pool: &PgPool, separated: bool) -> Result<PgPool, sqlx::Error> {
    set_restoring(pool, false, separated).await?;
    let options = pool.options().clone();
    let connection = pool.connect_options();
    pool.close().await;
    options.connect_with((*connection).clone()).await
}

/// Transfer a verified staging database to the non-login owner.
pub(crate) async fn seal_destination(pool: &PgPool) -> Result<(), sqlx::Error> {
    sqlx::query("SELECT appmon_restore_control.seal_destination()")
        .execute(pool)
        .await?;
    Ok(())
}

/// Keep a new staging database closed until its connect ACL is restricted.
pub(crate) async fn create_staging(
    pool: &PgPool,
    name: &str,
    migration_owner: bool,
) -> Result<(), crate::error::ApiError> {
    use crate::error::ApiError;
    if !name.starts_with("appmon_restore_")
        || name.len() > 63
        || !name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        || name == "appmon_restore_template"
    {
        return Err(ApiError::validation());
    }
    let mut conn = pool.acquire().await.map_err(ApiError::storage_from)?;
    conn.close_on_drop();
    let owner = if migration_owner {
        " OWNER appmon_migrator"
    } else {
        ""
    };
    sqlx::query(&format!(
        "CREATE DATABASE {name} TEMPLATE appmon_restore_template{owner} ALLOW_CONNECTIONS false"
    ))
    .execute(&mut *conn)
    .await
    .map_err(ApiError::storage_from)?;
    if migration_owner {
        sqlx::query("SET ROLE appmon_migrator")
            .execute(&mut *conn)
            .await
            .map_err(ApiError::storage_from)?;
    }
    for sql in [
        format!("REVOKE ALL ON DATABASE {name} FROM PUBLIC"),
        format!("GRANT CONNECT ON DATABASE {name} TO appmon_recovery"),
        format!("ALTER DATABASE {name} ALLOW_CONNECTIONS true"),
    ] {
        sqlx::query(&sql)
            .execute(&mut *conn)
            .await
            .map_err(ApiError::storage_from)?;
    }
    Ok(())
}

#[cfg(test)]
mod restore_tests {
    use super::*;

    #[tokio::test]
    #[ignore = "requires disposable phase3_ TimescaleDB with CREATE DATABASE"]
    async fn post_restore_replaces_all_sessions_before_reading_compressed_history() {
        let mut url = url::Url::parse(&std::env::var("TEST_DATABASE_URL").unwrap()).unwrap();
        assert!(url.path().starts_with("/phase3_"));
        let admin = PgPool::connect(url.as_str()).await.unwrap();
        let name = format!("phase3_be20_{}", uuid::Uuid::new_v4().simple());
        sqlx::query(&format!("CREATE DATABASE {name} TEMPLATE template0"))
            .execute(&admin)
            .await
            .unwrap();
        url.set_path(&format!("/{name}"));
        let staging = restore_destination(url.as_str(), false).await.unwrap();
        sqlx::raw_sql(
            "CREATE EXTENSION timescaledb;
             CREATE TABLE history(id int, checked_at timestamptz NOT NULL);
             SELECT create_hypertable('history','checked_at',chunk_time_interval=>interval '1 day');
             INSERT INTO history VALUES (1,'2025-01-01 UTC'),(2,'2025-01-02 UTC');
             ALTER TABLE history SET(timescaledb.compress, timescaledb.compress_orderby='checked_at DESC');
             SELECT compress_chunk(c) FROM show_chunks('history',older_than=>'2025-01-02 UTC'::timestamptz) c;",
        )
        .execute(&staging)
        .await
        .unwrap();
        set_restoring(&staging, true, false).await.unwrap();
        // Force both sessions to open after the database default changed.
        // post_restore resets only the session executing it.
        staging.close().await;
        let staging = restore_destination(url.as_str(), false).await.unwrap();
        let mut first = staging.acquire().await.unwrap();
        let mut second = staging.acquire().await.unwrap();
        for connection in [&mut first, &mut second] {
            let restoring: bool =
                sqlx::query_scalar("SELECT current_setting('timescaledb.restoring')::bool")
                    .fetch_one(&mut **connection)
                    .await
                    .unwrap();
            assert!(restoring);
        }
        drop((first, second));
        let verified = finish_restore(&staging, false).await.unwrap();
        let mut first = verified.acquire().await.unwrap();
        let mut second = verified.acquire().await.unwrap();
        for connection in [&mut first, &mut second] {
            let result: (bool, Vec<i32>) = sqlx::query_as(
                "SELECT current_setting('timescaledb.restoring')::bool, array_agg(id ORDER BY id) FROM history",
            )
            .fetch_one(&mut **connection)
            .await
            .unwrap();
            assert_eq!(result, (false, vec![1, 2]));
        }
        drop((first, second));
        verified.close().await;
        sqlx::query(&format!("DROP DATABASE {name} WITH (FORCE)"))
            .execute(&admin)
            .await
            .unwrap();
    }
}
