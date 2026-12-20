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
