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
