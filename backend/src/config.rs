use sqlx::postgres::PgConnectOptions;
use std::{fmt, net::SocketAddr, str::FromStr, time::Duration};

pub struct Settings {
    pub database: PgConnectOptions,
    pub bind: SocketAddr,
    pub metrics_bind: SocketAddr,
    pub db_timeout: Duration,
}
impl fmt::Debug for Settings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Settings")
            .field("database", &"[REDACTED]")
            .field("bind", &self.bind)
            .field("metrics_bind", &self.metrics_bind)
            .finish()
    }
}
impl Settings {
    pub fn load() -> Result<Self, &'static str> {
        Self::parse(|key| std::env::var(key).ok())
    }
    pub fn parse(get: impl Fn(&str) -> Option<String>) -> Result<Self, &'static str> {
        let url = get("DATABASE_URL").ok_or("DATABASE_URL is required")?;
        if !(url.starts_with("postgres://") || url.starts_with("postgresql://")) {
            return Err("DATABASE_URL must use PostgreSQL");
        }
        let database = PgConnectOptions::from_str(&url).map_err(|_| "DATABASE_URL is invalid")?;
        let parsed = url::Url::parse(&url).map_err(|_| "DATABASE_URL is invalid")?;
        if parsed.query_pairs().any(|(key, _)| key == "password") {
            return Err("DATABASE_URL password must be in URL credentials");
        }
        let password = parsed.password().unwrap_or_default();
        if percent_encoding::percent_decode_str(password)
            .collect::<Vec<_>>()
            .len()
            < 16
        {
            return Err("DATABASE_URL requires a password of at least 16 bytes");
        }
        let bind = get("BIND_ADDR")
            .unwrap_or_else(|| "127.0.0.1:8000".into())
            .parse()
            .map_err(|_| "BIND_ADDR is invalid")?;
        let metrics_bind: SocketAddr = get("METRICS_BIND_ADDR")
            .unwrap_or_else(|| "127.0.0.1:9000".into())
            .parse()
            .map_err(|_| "METRICS_BIND_ADDR is invalid")?;
        if bind == metrics_bind {
            return Err("HTTP and metrics addresses must differ");
        }
        Ok(Self {
            database,
            bind,
            metrics_bind,
            db_timeout: Duration::from_secs(2),
        })
    }
}
