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
        let original = std::env::var("DATABASE_URL").map_err(|_| "DATABASE_URL is required")?;
        let selected = crate::netwatch_restore::selected_database_url(&original)?;
        Self::parse(|key| {
            if key == "DATABASE_URL" {
                Some(selected.clone())
            } else {
                std::env::var(key).ok()
            }
        })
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

pub struct SecuritySettings {
    pub auth: crate::auth::AuthOptions,
    pub master_key: [u8; 32],
    pub master_key_id: String,
}
impl SecuritySettings {
    pub fn load() -> Result<Self, &'static str> {
        Self::parse(|key| std::env::var(key).ok())
    }
    pub fn parse(get: impl Fn(&str) -> Option<String>) -> Result<Self, &'static str> {
        use base64::{Engine, engine::general_purpose::STANDARD};
        use std::collections::BTreeMap;
        let raw = get("JWT_SIGNING_KEYS_JSON").ok_or("JWT_SIGNING_KEYS_JSON is required")?;
        let values: BTreeMap<String, String> =
            serde_json::from_str(&raw).map_err(|_| "JWT_SIGNING_KEYS_JSON is invalid")?;
        if values.is_empty() || values.len() > 4 {
            return Err("JWT key ring must contain 1 to 4 keys");
        }
        let mut signing_keys = BTreeMap::new();
        for (kid, encoded) in values {
            if kid.is_empty()
                || kid.len() > 64
                || !kid
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            {
                return Err("JWT key identifier is invalid");
            }
            let key = STANDARD
                .decode(encoded)
                .map_err(|_| "JWT key is invalid base64")?;
            if key.len() < 32 || key.len() > 128 || key.iter().all(|b| *b == 0) {
                return Err("JWT key must contain 32 to 128 bytes");
            }
            signing_keys.insert(kid, key);
        }
        let master = get("CONFIG_MASTER_KEY_B64").ok_or("CONFIG_MASTER_KEY_B64 is required")?;
        let master_key: [u8; 32] = STANDARD
            .decode(master)
            .map_err(|_| "CONFIG_MASTER_KEY_B64 is invalid")?
            .try_into()
            .map_err(|_| "Master key must be 32 bytes")?;
        if master_key.iter().all(|b| *b == 0)
            || signing_keys
                .values()
                .any(|key| key.as_slice() == master_key)
        {
            return Err("Master and signing keys must be distinct nonzero values");
        }
        let master_key_id =
            get("CONFIG_MASTER_KEY_ID").ok_or("CONFIG_MASTER_KEY_ID is required")?;
        if master_key_id.is_empty()
            || master_key_id.len() > 64
            || !master_key_id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        {
            return Err("Master key identifier is invalid");
        }
        let argon2_enabled = match get("PASSWORD_HASH_POLICY").as_deref() {
            None | Some("bcrypt") => false,
            Some("argon2id") if get("ROLLBACK_WINDOW_CLOSED").as_deref() == Some("true") => true,
            _ => {
                return Err(
                    "Argon2id requires PASSWORD_HASH_POLICY=argon2id and ROLLBACK_WINDOW_CLOSED=true",
                );
            }
        };
        let active_kid = get("JWT_ACTIVE_KID").ok_or("JWT_ACTIVE_KID is required")?;
        if !signing_keys.contains_key(&active_kid) {
            return Err("JWT_ACTIVE_KID is not in the key ring");
        }
        let issuer = get("JWT_ISSUER").unwrap_or_else(|| "app-mon-rust".into());
        let audience = get("JWT_AUDIENCE").unwrap_or_else(|| "app-mon-dashboard".into());
        if issuer.is_empty() || audience.is_empty() || issuer.len() > 128 || audience.len() > 128 {
            return Err("JWT issuer/audience is invalid");
        }
        Ok(Self {
            auth: crate::auth::AuthOptions {
                signing_keys,
                active_kid,
                issuer,
                audience,
                argon2_enabled,
                ttl_seconds: 3600,
            },
            master_key,
            master_key_id,
        })
    }
}
