pub use sqlx::migrate::Migrate;
pub static MIGRATOR: sqlx::migrate::Migrator = sqlx_macros::migrate!("../migrations");
