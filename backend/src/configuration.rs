use crate::{app::AppState, audit, auth::Principal, error::ApiError};
use aes_gcm::{
    Aes256Gcm, KeyInit, Nonce,
    aead::{Aead, Payload},
};
use axum::{
    Json, Router,
    extract::State,
    http::{HeaderMap, header},
    response::Response,
    routing::get,
};
use base64::{Engine, engine::general_purpose::STANDARD};
use rand::{RngCore, rngs::OsRng};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use sqlx::{PgConnection, PgPool};
use std::collections::BTreeMap;
use tokio::sync::{Mutex, RwLock};

pub const SECRET_KEYS: &[&str] = &[
    "telegram_bot_token",
    "telegram_chat_id",
    "telegram_webhook_secret",
];
#[derive(Clone)]
pub struct RuntimeSnapshot {
    pub revision: i64,
    pub settings: Map<String, Value>,
    pub secret_status: BTreeMap<String, bool>,
}
pub struct ConfigurationService {
    cipher: Aes256Gcm,
    key_id: String,
    current: RwLock<RuntimeSnapshot>,
    write_gate: Mutex<()>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SecretEnvelope {
    version: u8,
    key_id: String,
    nonce: String,
    ciphertext: String,
}
impl ConfigurationService {
    pub fn new(master_key: [u8; 32], key_id: String) -> Result<Self, &'static str> {
        if key_id.is_empty()
            || key_id.len() > 64
            || !key_id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        {
            return Err("MASTER_KEY_ID is invalid");
        }
        Ok(Self {
            cipher: Aes256Gcm::new_from_slice(&master_key).map_err(|_| "MASTER_KEY is invalid")?,
            key_id,
            current: RwLock::new(RuntimeSnapshot {
                revision: 0,
                settings: default_settings(),
                secret_status: BTreeMap::new(),
            }),
            write_gate: Mutex::new(()),
        })
    }
    pub fn encrypt_secret(&self, name: &str, plaintext: &str) -> Result<String, ApiError> {
        if !SECRET_KEYS.contains(&name) {
            return Err(ApiError::validation());
        }
        self.seal(name, plaintext)
    }
    fn seal(&self, name: &str, plaintext: &str) -> Result<String, ApiError> {
        let mut nonce = [0u8; 12];
        OsRng.fill_bytes(&mut nonce);
        let ciphertext = self
            .cipher
            .encrypt(
                Nonce::from_slice(&nonce),
                Payload {
                    msg: plaintext.as_bytes(),
                    aad: name.as_bytes(),
                },
            )
            .map_err(|_| ApiError::storage())?;
        serde_json::to_string(&SecretEnvelope {
            version: 1,
            key_id: self.key_id.clone(),
            nonce: STANDARD.encode(nonce),
            ciphertext: STANDARD.encode(ciphertext),
        })
        .map_err(|_| ApiError::storage())
    }
    pub fn decrypt_secret(&self, name: &str, envelope: &str) -> Result<String, ApiError> {
        if !SECRET_KEYS.contains(&name) {
            return Err(ApiError::storage());
        }
        self.open(name, envelope)
    }
    pub(crate) fn seal_setup(&self, sid: uuid::Uuid, value: &str) -> Result<String, ApiError> {
        self.seal(&format!("mfa-setup:{sid}"), value)
    }
    pub(crate) fn open_setup(&self, sid: uuid::Uuid, value: &str) -> Result<String, ApiError> {
        self.open(&format!("mfa-setup:{sid}"), value)
    }
    pub(crate) fn seal_mfa_seed(&self, user: uuid::Uuid, seed: &str) -> Result<String, ApiError> {
        self.seal(&format!("admin-mfa:{user}"), seed)
    }
    pub(crate) fn open_mfa_seed(
        &self,
        user: uuid::Uuid,
        envelope: &str,
    ) -> Result<String, ApiError> {
        self.open(&format!("admin-mfa:{user}"), envelope)
    }
    fn open(&self, name: &str, envelope: &str) -> Result<String, ApiError> {
        let value: SecretEnvelope =
            serde_json::from_str(envelope).map_err(|_| ApiError::storage())?;
        if value.version != 1 || value.key_id != self.key_id {
            return Err(ApiError::storage());
        }
        let nonce = STANDARD
            .decode(value.nonce)
            .map_err(|_| ApiError::storage())?;
        let ciphertext = STANDARD
            .decode(value.ciphertext)
            .map_err(|_| ApiError::storage())?;
        if nonce.len() != 12 {
            return Err(ApiError::storage());
        }
        let plaintext = self
            .cipher
            .decrypt(
                Nonce::from_slice(&nonce),
                Payload {
                    msg: &ciphertext,
                    aad: name.as_bytes(),
                },
            )
            .map_err(|_| ApiError::storage())?;
        String::from_utf8(plaintext).map_err(|_| ApiError::storage())
    }
    pub(crate) async fn verify_key(&self, pool: &PgPool) -> Result<Value, ApiError> {
        let mut tx = pool.begin().await.map_err(ApiError::storage_from)?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
            .execute(&mut *tx)
            .await
            .map_err(ApiError::storage_from)?;
        let (settings, factors) = encrypted_values(&mut tx).await?;
        for (key, envelope) in &settings {
            self.open(key, envelope).map_err(|_| key_mismatch())?;
        }
        for (id, envelope) in &factors {
            self.open_mfa_seed(*id, envelope)
                .map_err(|_| key_mismatch())?;
        }
        let database: String = sqlx::query_scalar("SELECT current_database()")
            .fetch_one(&mut *tx)
            .await
            .map_err(ApiError::storage_from)?;
        tx.commit().await.map_err(ApiError::storage_from)?;
        Ok(
            json!({"verified":true,"database":database,"key_id":self.key_id,"settings":settings.len(),"mfa_factors":factors.len()}),
        )
    }

    pub(crate) async fn rotate_key(&self, pool: &PgPool, next: &Self) -> Result<Value, ApiError> {
        let mut tx = pool.begin().await.map_err(ApiError::storage_from)?;
        sqlx::query("SELECT revision FROM config_state WHERE singleton FOR UPDATE")
            .execute(&mut *tx)
            .await
            .map_err(ApiError::storage_from)?;
        sqlx::query("LOCK TABLE app_config IN SHARE ROW EXCLUSIVE MODE")
            .execute(&mut *tx)
            .await
            .map_err(ApiError::storage_from)?;
        let has_mfa: bool = sqlx::query_scalar("SELECT to_regclass('admin_mfa') IS NOT NULL")
            .fetch_one(&mut *tx)
            .await
            .map_err(ApiError::storage_from)?;
        if has_mfa {
            sqlx::query("LOCK TABLE admin_mfa IN SHARE ROW EXCLUSIVE MODE")
                .execute(&mut *tx)
                .await
                .map_err(ApiError::storage_from)?;
        }
        let (settings, factors) = encrypted_values(&mut tx).await?;
        let mut settings_rotated = 0;
        let mut mfa_rotated = 0;
        for (key, envelope) in &settings {
            if let Some(replacement) = self.reseal_for(next, key, envelope)? {
                sqlx::query("UPDATE app_config SET value=$1 WHERE key=$2")
                    .bind(replacement)
                    .bind(key)
                    .execute(&mut *tx)
                    .await
                    .map_err(ApiError::storage_from)?;
                settings_rotated += 1;
            }
        }
        for (id, envelope) in &factors {
            if let Some(replacement) =
                self.reseal_for(next, &format!("admin-mfa:{id}"), envelope)?
            {
                sqlx::query("UPDATE admin_mfa SET seed_envelope=$1 WHERE user_id=$2")
                    .bind(replacement)
                    .bind(id)
                    .execute(&mut *tx)
                    .await
                    .map_err(ApiError::storage_from)?;
                mfa_rotated += 1;
            }
        }
        let changed = settings_rotated > 0 || mfa_rotated > 0;
        if changed {
            sqlx::query("UPDATE config_state SET revision=revision+1 WHERE singleton")
                .execute(&mut *tx)
                .await
                .map_err(ApiError::storage_from)?;
            audit::record(&mut tx, "maintenance-cli", "config.key.rotate", "config-master-key",
                &json!({"outcome":"succeeded","changed":{"previous_key_id":self.key_id,"key_id":next.key_id,
                    "settings_rotated":settings_rotated,"mfa_factors_rotated":mfa_rotated}})).await?;
        }
        let database: String = sqlx::query_scalar("SELECT current_database()")
            .fetch_one(&mut *tx)
            .await
            .map_err(ApiError::storage_from)?;
        tx.commit().await.map_err(ApiError::storage_from)?;
        Ok(
            json!({"database":database,"key_id":next.key_id,"changed":changed,
            "settings_rotated":settings_rotated,"mfa_factors_rotated":mfa_rotated}),
        )
    }

    fn reseal_for(
        &self,
        next: &Self,
        label: &str,
        envelope: &str,
    ) -> Result<Option<String>, ApiError> {
        // A retry after the database transaction commits verifies, then keeps, a replacement envelope.
        if next.open(label, envelope).is_ok() {
            return Ok(None);
        }
        let plaintext = self.open(label, envelope).map_err(|_| key_mismatch())?;
        next.seal(label, &plaintext).map(Some)
    }

    pub async fn snapshot(&self) -> RuntimeSnapshot {
        self.current.read().await.clone()
    }
    pub async fn initialize(&self, pool: &PgPool) -> Result<(), ApiError> {
        let _guard = self.write_gate.lock().await;
        let mut tx = pool.begin().await.map_err(|_| ApiError::storage())?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
            .execute(&mut *tx)
            .await
            .map_err(|_| ApiError::storage())?;
        let snapshot = self.load(&mut tx, false).await?;
        tx.commit().await.map_err(|_| ApiError::storage())?;
        let mut current = self.current.write().await;
        if current.revision > snapshot.revision {
            return Err(ApiError::storage());
        }
        *current = snapshot;
        Ok(())
    }
    async fn load(
        &self,
        conn: &mut PgConnection,
        locked: bool,
    ) -> Result<RuntimeSnapshot, ApiError> {
        let query = if locked {
            "SELECT revision FROM config_state WHERE singleton = true FOR UPDATE"
        } else {
            "SELECT revision FROM config_state WHERE singleton = true"
        };
        let revision: i64 = sqlx::query_scalar(query)
            .fetch_one(&mut *conn)
            .await
            .map_err(|_| ApiError::storage())?;
        let rows = sqlx::query_as::<_, (String, String)>(
            "SELECT key, value FROM app_config ORDER BY key LIMIT $1",
        )
        .bind((default_settings().len() + SECRET_KEYS.len() + 1) as i64)
        .fetch_all(conn)
        .await
        .map_err(|_| ApiError::storage())?;
        if rows.len() > default_settings().len() + SECRET_KEYS.len() {
            return Err(ApiError::storage());
        }
        let mut settings = default_settings();
        let mut secret_status = SECRET_KEYS
            .iter()
            .map(|name| ((*name).to_string(), false))
            .collect::<BTreeMap<_, _>>();
        for (key, value) in rows {
            if value.len() > 1048576 {
                return Err(ApiError::storage());
            }
            if SECRET_KEYS.contains(&key.as_str()) {
                let text = self.decrypt_secret(&key, &value)?;
                secret_status.insert(key, !text.trim().is_empty());
            } else {
                if !settings.contains_key(&key) {
                    return Err(ApiError::storage());
                }
                settings.insert(
                    key,
                    serde_json::from_str(&value).map_err(|_| ApiError::storage())?,
                );
            }
        }
        validate_settings(&settings).map_err(|_| ApiError::storage())?;
        Ok(RuntimeSnapshot {
            revision,
            settings,
            secret_status,
        })
    }
}
type EncryptedSettings = Vec<(String, String)>;
type EncryptedMfaFactors = Vec<(uuid::Uuid, String)>;

async fn encrypted_values(
    conn: &mut PgConnection,
) -> Result<(EncryptedSettings, EncryptedMfaFactors), ApiError> {
    let settings =
        sqlx::query_as("SELECT key,value FROM app_config WHERE key=ANY($1) ORDER BY key")
            .bind(SECRET_KEYS)
            .fetch_all(&mut *conn)
            .await
            .map_err(ApiError::storage_from)?;
    // Trusted native backups from before MFA have no admin_mfa table until migrations run.
    let has_mfa: bool = sqlx::query_scalar("SELECT to_regclass('admin_mfa') IS NOT NULL")
        .fetch_one(&mut *conn)
        .await
        .map_err(ApiError::storage_from)?;
    let factors = if has_mfa {
        sqlx::query_as("SELECT user_id,seed_envelope FROM admin_mfa ORDER BY user_id")
            .fetch_all(&mut *conn)
            .await
            .map_err(ApiError::storage_from)?
    } else {
        Vec::new()
    };
    Ok((settings, factors))
}

fn key_mismatch() -> ApiError {
    ApiError::new(
        axum::http::StatusCode::UNPROCESSABLE_ENTITY,
        "CONFIG_KEY_MISMATCH",
        "Configuration key cannot open stored secret envelopes",
    )
}

pub fn default_settings() -> Map<String, Value> {
    serde_json::from_str(include_str!("configuration-defaults.json"))
        .expect("checked-in config defaults")
}
fn integer(settings: &Map<String, Value>, key: &str, min: i64, max: i64) -> Result<i64, ApiError> {
    let value = settings
        .get(key)
        .and_then(Value::as_i64)
        .filter(|v| *v >= min && *v <= max)
        .ok_or_else(ApiError::validation)?;
    Ok(value)
}
pub fn validate_settings(settings: &Map<String, Value>) -> Result<(), ApiError> {
    let defaults = default_settings();
    if settings.len() != defaults.len() {
        return Err(ApiError::validation());
    }
    for (key, default) in &defaults {
        let value = settings.get(key).ok_or_else(ApiError::validation)?;
        let valid = match default {
            Value::Bool(_) => value.is_boolean(),
            Value::Number(_) => value.is_number(),
            Value::String(_) => value
                .as_str()
                .is_some_and(|s| s.len() <= 4096 && !s.chars().any(|c| c == '\0')),
            Value::Array(_) => value.is_array(),
            Value::Object(_) => value.is_object(),
            _ => false,
        };
        if !valid {
            return Err(ApiError::validation());
        }
    }
    let incident_origin = settings["incident_link_base_url"]
        .as_str()
        .unwrap_or_default();
    if !incident_origin.is_empty() && crate::incident_alert_group::origin(incident_origin).is_none()
    {
        return Err(ApiError::validation());
    }
    integer(settings, "scheduler_interval", 60, 86400)?;
    integer(settings, "scheduler_max_concurrent", 1, 8)?;
    let min = integer(settings, "scheduler_min_concurrent", 1, 8)?;
    if min > settings["scheduler_max_concurrent"].as_i64().unwrap_or(0) {
        return Err(ApiError::validation());
    }
    integer(settings, "scheduler_concurrency_divisor", 1, 1000)?;
    integer(settings, "bulk_max_concurrent", 1, 2)?;
    integer(settings, "security_scan_max_concurrent", 1, 1)?;
    integer(settings, "security_path_scan_concurrent", 1, 4)?;
    integer(settings, "security_port_scan_concurrent", 1, 4)?;
    for key in [
        "timeout",
        "security_scan_tls_timeout",
        "security_scan_http_timeout",
        "security_scan_port_timeout",
    ] {
        if !settings[key]
            .as_f64()
            .is_some_and(|v| v.is_finite() && v > 0.0 && v <= 20.0)
        {
            return Err(ApiError::validation());
        }
    }
    for key in [
        "history_retention_days",
        "backup_keep_days",
        "ssl_warn_days",
        "ssl_critical_days",
        "latency_recovery_grace_mins",
    ] {
        integer(settings, key, 0, 36500)?;
    }
    integer(settings, "auto_backup_interval_hours", 1, 8760)?;
    integer(settings, "alert_offline_cooldown_mins", 0, 10000)?;
    integer(settings, "incident_reminder_interval_mins", 0, 10000)?;
    integer(settings, "latency_alert_cooldown_mins", 0, 10000)?;
    for key in [
        "telegram_digest_threshold",
        "alert_failure_threshold",
        "alert_recovery_threshold",
        "latency_baseline_window",
        "latency_anomaly_consecutive",
        "flap_threshold",
        "flap_window_mins",
        "flap_cooldown_mins",
    ] {
        integer(settings, key, 1, 10000)?;
    }
    for key in [
        "grade_tls13_score",
        "grade_tls12_score",
        "grade_aes256_score",
        "grade_aes128_score",
        "grade_days60_score",
        "grade_days14_score",
        "grade_a_threshold",
        "grade_b_threshold",
        "grade_c_threshold",
    ] {
        integer(settings, key, 0, 1000)?;
    }
    if settings["ssl_critical_days"].as_i64() > settings["ssl_warn_days"].as_i64()
        || settings["grade_c_threshold"].as_i64() > settings["grade_b_threshold"].as_i64()
        || settings["grade_b_threshold"].as_i64() > settings["grade_a_threshold"].as_i64()
    {
        return Err(ApiError::validation());
    }
    for key in [
        "latency_spike_multiplier",
        "latency_mad_k",
        "latency_min_floor_ms",
    ] {
        if !settings[key].as_f64().is_some_and(|v| {
            v.is_finite()
                && (if key == "latency_min_floor_ms" {
                    v >= 0.0
                } else {
                    v > 0.0
                })
                && v <= 100000.0
        }) {
            return Err(ApiError::validation());
        }
    }
    for (key, allowed) in [
        ("auto_backup_schedule_mode", &["interval", "daily"][..]),
        ("latency_anomaly_method", &["mad", "multiplier"][..]),
        (
            "latency_anomaly_severity",
            &["info", "high", "critical"][..],
        ),
        ("security_scan_severity", &["normal", "high"][..]),
    ] {
        if !allowed.contains(&settings[key].as_str().unwrap_or_default()) {
            return Err(ApiError::validation());
        }
    }
    let command_allowlist = settings["telegram_command_allowlist"]
        .as_array()
        .ok_or_else(ApiError::validation)?;
    if command_allowlist.len() > 100 {
        return Err(ApiError::validation());
    }
    let mut identities = std::collections::BTreeSet::new();
    for entry in command_allowlist {
        let object = entry.as_object().ok_or_else(ApiError::validation)?;
        if object.len() != 3
            || !["user", "admin"].contains(&entry["role"].as_str().unwrap_or_default())
        {
            return Err(ApiError::validation());
        }
        let chat = entry["chat_id"].as_str().ok_or_else(ApiError::validation)?;
        let user = entry["user_id"].as_str().ok_or_else(ApiError::validation)?;
        if chat.parse::<i64>().is_err()
            || user.parse::<u64>().ok().is_none_or(|n| n == 0)
            || !identities.insert((chat, user))
        {
            return Err(ApiError::validation());
        }
    }
    let time = settings["auto_backup_time"].as_str().unwrap_or_default();
    let chunks: Vec<_> = time.split(':').collect();
    if chunks.len() != 2
        || chunks.iter().any(|s| s.len() != 2)
        || chunks[0].parse::<u8>().ok().is_none_or(|h| h > 23)
        || chunks[1].parse::<u8>().ok().is_none_or(|m| m > 59)
    {
        return Err(ApiError::validation());
    }
    if settings["auto_backup_timezone"]
        .as_str()
        .unwrap_or_default()
        .parse::<chrono_tz::Tz>()
        .is_err()
    {
        return Err(ApiError::validation());
    }
    let until = settings["alerts_maintenance_until"]
        .as_str()
        .unwrap_or_default();
    if !until.is_empty() && chrono::DateTime::parse_from_rfc3339(until).is_err() {
        return Err(ApiError::validation());
    }
    let label = settings["scheduler_interval_label"]
        .as_str()
        .unwrap_or_default();
    if interval_label(settings["scheduler_interval"].as_i64().unwrap_or(0)) != label {
        return Err(ApiError::validation());
    }
    let ports = settings["security_scan_ports"]
        .as_array()
        .ok_or_else(ApiError::validation)?;
    if ports.len() > 100 {
        return Err(ApiError::validation());
    }
    let mut seen = std::collections::BTreeSet::new();
    for port in ports {
        let object = port.as_object().ok_or_else(ApiError::validation)?;
        if object.len() != 3
            || !object.contains_key("port")
            || !object.contains_key("name")
            || !object.contains_key("severity")
        {
            return Err(ApiError::validation());
        }
        let number = object["port"]
            .as_u64()
            .filter(|v| *v > 0 && *v <= 65535)
            .ok_or_else(ApiError::validation)?;
        if !seen.insert(number)
            || !object["name"]
                .as_str()
                .is_some_and(|s| !s.is_empty() && s.len() <= 100)
            || !["low", "high"].contains(&object["severity"].as_str().unwrap_or_default())
        {
            return Err(ApiError::validation());
        }
    }
    validate_network_policy(&settings["network_policy"])
}
pub fn interval_label(seconds: i64) -> String {
    match seconds {
        60 => "1m".into(),
        300 => "5m".into(),
        600 => "10m".into(),
        900 => "15m".into(),
        1800 => "30m".into(),
        3600 => "1h".into(),
        7200 => "2h".into(),
        21600 => "6h".into(),
        43200 => "12h".into(),
        86400 => "24h".into(),
        value => format!("{value}s"),
    }
}
fn validate_network_policy(value: &Value) -> Result<(), ApiError> {
    let policy = value.as_object().ok_or_else(ApiError::validation)?;
    if policy
        .keys()
        .any(|key| !["private_target_allowlist", "domain_suffix_allowlist"].contains(&key.as_str()))
    {
        return Err(ApiError::validation());
    }
    if let Some(rules) = policy.get("domain_suffix_allowlist") {
        let rules = rules
            .as_array()
            .filter(|rules| rules.len() <= 32)
            .ok_or_else(ApiError::validation)?;
        let mut roots = std::collections::BTreeSet::new();
        for value in rules {
            let rule: crate::network::DomainSuffixRule =
                serde_json::from_value(value.clone()).map_err(|_| ApiError::validation())?;
            if !rule.valid() || !roots.insert(rule.root) {
                return Err(ApiError::validation());
            }
        }
    }
    let entries = policy
        .get("private_target_allowlist")
        .and_then(Value::as_array)
        .filter(|v| v.len() <= 100)
        .ok_or_else(ApiError::validation)?;
    for entry in entries {
        let entry = entry.as_object().ok_or_else(ApiError::validation)?;
        if entry.len() != 4 {
            return Err(ApiError::validation());
        }
        let host = entry
            .get("host")
            .and_then(Value::as_str)
            .ok_or_else(ApiError::validation)?;
        if crate::domains::canonicalize(host)? != host {
            return Err(ApiError::validation());
        }
        let cidrs = entry
            .get("cidrs")
            .and_then(Value::as_array)
            .filter(|v| !v.is_empty() && v.len() <= 32)
            .ok_or_else(ApiError::validation)?;
        for cidr in cidrs {
            if cidr
                .as_str()
                .unwrap_or_default()
                .parse::<ipnet::IpNet>()
                .is_err()
            {
                return Err(ApiError::validation());
            }
        }
        let ports = entry
            .get("ports")
            .and_then(Value::as_array)
            .filter(|v| !v.is_empty() && v.len() <= 100)
            .ok_or_else(ApiError::validation)?;
        for port in ports {
            if !port.as_u64().is_some_and(|n| n > 0 && n <= 65535) {
                return Err(ApiError::validation());
            }
        }
        let schemes = entry
            .get("schemes")
            .and_then(Value::as_array)
            .filter(|v| !v.is_empty() && v.len() <= 2)
            .ok_or_else(ApiError::validation)?;
        for scheme in schemes {
            if !["http", "https"].contains(&scheme.as_str().unwrap_or_default()) {
                return Err(ApiError::validation());
            }
        }
    }
    Ok(())
}
fn view(snapshot: RuntimeSnapshot, admin: bool) -> Value {
    let mut settings = snapshot.settings;
    if !admin {
        settings.remove("network_policy");
        settings.remove("telegram_command_allowlist");
    }
    let mut result = json!({"revision":snapshot.revision,"settings":settings});
    if admin {
        result["secret_status"] = Value::Object(
            snapshot
                .secret_status
                .into_iter()
                .map(|(name, configured)| (format!("{name}_configured"), Value::Bool(configured)))
                .collect(),
        );
    }
    result
}
async fn read(
    State(state): State<AppState>,
    principal: Principal,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    state.configuration.initialize(&state.pool).await?;
    let mut value = view(state.configuration.snapshot().await, principal.is_admin());
    value["instance_epoch"] = json!(state.instance_epoch);
    crate::metadata_cache::json(&headers, state.instance_epoch, "config", &value)
}
async fn intervals(
    State(state): State<AppState>,
    _principal: Principal,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    state.configuration.initialize(&state.pool).await?;
    let snapshot = state.configuration.snapshot().await;
    let current = snapshot.settings["scheduler_interval"]
        .as_i64()
        .unwrap_or(60);
    let options = [60,300,600,900,1800,3600,7200,21600,43200,86400].into_iter()
        .map(|seconds| json!({"label":interval_label(seconds),"seconds":seconds,"active":seconds==current}))
        .collect::<Vec<_>>();
    let value = json!({"options":options,"current_label":interval_label(current),"current_seconds":current});
    crate::metadata_cache::json(&headers, state.instance_epoch, "config/intervals", &value)
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Patch {
    #[serde(default)]
    settings: Map<String, Value>,
    #[serde(default)]
    secrets: Map<String, Value>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Legacy {
    config: Map<String, Value>,
}
fn revision(headers: &HeaderMap) -> Result<Option<i64>, ApiError> {
    let Some(value) = headers.get(header::IF_MATCH) else {
        return Ok(None);
    };
    let value = value.to_str().map_err(|_| ApiError::validation())?;
    if !value.starts_with('"') || !value.ends_with('"') {
        return Err(ApiError::validation());
    }
    value[1..value.len() - 1]
        .parse::<i64>()
        .ok()
        .filter(|v| *v > 0)
        .map(Some)
        .ok_or_else(ApiError::validation)
}
async fn patch(
    State(state): State<AppState>,
    principal: Principal,
    headers: HeaderMap,
    Json(patch): Json<Patch>,
) -> Result<Json<Value>, ApiError> {
    let policy_requested = patch.settings.contains_key("network_policy");
    let result = async {
        principal.require_admin()?;
        let expected = revision(&headers)?.ok_or_else(ApiError::validation)?;
        mutate(&state, &principal, expected, patch).await
    }
    .await;
    if policy_requested {
        audit::failure(
            &state.pool,
            &principal.username,
            "config.network_policy",
            "network_policy",
            &result,
        )
        .await;
    }
    result
}
async fn legacy(
    State(state): State<AppState>,
    principal: Principal,
    headers: HeaderMap,
    Json(input): Json<Legacy>,
) -> Result<Json<Value>, ApiError> {
    let policy_requested = input.config.contains_key("network_policy");
    let result = legacy_attempt(&state, &principal, headers, input).await;
    if policy_requested {
        audit::failure(
            &state.pool,
            &principal.username,
            "config.network_policy",
            "network_policy",
            &result,
        )
        .await;
    }
    result
}
async fn legacy_attempt(
    state: &AppState,
    principal: &Principal,
    headers: HeaderMap,
    input: Legacy,
) -> Result<Json<Value>, ApiError> {
    principal.require_admin()?;
    let expected = match revision(&headers)? {
        Some(revision) => revision,
        None => sqlx::query_scalar("SELECT revision FROM config_state WHERE singleton=true")
            .fetch_one(&state.pool)
            .await
            .map_err(|_| ApiError::storage())?,
    };
    let mut patch = Patch {
        settings: Map::new(),
        secrets: Map::new(),
    };
    for (key, value) in input.config {
        if SECRET_KEYS.contains(&key.as_str()) {
            if value.is_null() || value.as_str() == Some("") {
                continue;
            }
            patch.secrets.insert(key, json!({"op":"set","value":value}));
        } else {
            patch.settings.insert(key, value);
        }
    }
    if let Some(label) = patch
        .settings
        .get("scheduler_interval_label")
        .and_then(Value::as_str)
        && let Some(seconds) = [60, 300, 600, 900, 1800, 3600, 7200, 21600, 43200, 86400]
            .into_iter()
            .find(|seconds| interval_label(*seconds) == label)
    {
        patch
            .settings
            .insert("scheduler_interval".into(), json!(seconds));
    }
    mutate(state, principal, expected, patch).await
}
pub fn validate_secret(text: &str) -> bool {
    !text.trim().is_empty()
        && text.len() <= 4096
        && !text.chars().any(char::is_control)
        && !["***", "<configured>", "[REDACTED]", "********", "••••••••"].contains(&text)
        && !text.chars().all(|c| c == '*' || c == '•')
}
async fn mutate(
    state: &AppState,
    principal: &Principal,
    expected: i64,
    patch: Patch,
) -> Result<Json<Value>, ApiError> {
    let mut response = persist(
        &state.pool,
        &state.configuration,
        principal,
        expected,
        patch,
    )
    .await?;
    response.0["instance_epoch"] = json!(state.instance_epoch);
    state.monitoring.request_schedule_reconciliation();
    Ok(response)
}
/// Capture rule counts without recording hosts, suffixes, CIDRs, ports, or payload text.
pub(crate) fn network_policy_change(before: &Value, after: &Value) -> Value {
    fn counts(before: &Value, after: &Value) -> Value {
        let before: &[Value] = before.as_array().map(Vec::as_slice).unwrap_or_default();
        let after: &[Value] = after.as_array().map(Vec::as_slice).unwrap_or_default();
        let mut remaining = before.iter().collect::<Vec<_>>();
        let mut added = 0;
        for rule in after {
            if let Some(index) = remaining.iter().position(|prior| *prior == rule) {
                remaining.swap_remove(index);
            } else {
                added += 1;
            }
        }
        json!({"before":before.len(),"after":after.len(),"added":added,"removed":remaining.len()})
    }
    json!({
        "private_target_allowlist":counts(&before["private_target_allowlist"],&after["private_target_allowlist"]),
        "domain_suffix_allowlist":counts(&before["domain_suffix_allowlist"],&after["domain_suffix_allowlist"]),
    })
}

async fn persist(
    pool: &PgPool,
    configuration: &ConfigurationService,
    principal: &Principal,
    expected: i64,
    patch: Patch,
) -> Result<Json<Value>, ApiError> {
    let _guard = configuration.write_gate.lock().await;
    let mut tx = pool.begin().await.map_err(|_| ApiError::storage())?;
    let mut snapshot = configuration.load(&mut tx, true).await?;
    if snapshot.revision != expected {
        return Err(ApiError::conflict(
            "CONFIG_REVISION_CONFLICT",
            "Configuration revision changed",
        ));
    }
    let before_settings = snapshot.settings.clone();
    let policy_requested = patch.settings.contains_key("network_policy");
    let policy_before = snapshot.settings["network_policy"].clone();
    let interval_before = snapshot.settings["scheduler_interval"].clone();
    for (key, value) in patch.settings {
        if !snapshot.settings.contains_key(&key) {
            return Err(ApiError::validation());
        }
        snapshot.settings.insert(key, value);
    }
    if snapshot.settings["scheduler_interval"] != interval_before {
        let seconds = snapshot.settings["scheduler_interval"]
            .as_i64()
            .ok_or_else(ApiError::validation)?;
        snapshot.settings.insert(
            "scheduler_interval_label".into(),
            Value::String(interval_label(seconds)),
        );
    }
    validate_settings(&snapshot.settings)?;
    let mut changed_secrets = Vec::new();
    for (name, operation) in patch.secrets {
        if !SECRET_KEYS.contains(&name.as_str()) {
            return Err(ApiError::validation());
        }
        let object = operation.as_object().ok_or_else(ApiError::validation)?;
        match object.get("op").and_then(Value::as_str) {
            Some("set") if object.len() == 2 => {
                let text = object
                    .get("value")
                    .and_then(Value::as_str)
                    .filter(|text| validate_secret(text))
                    .ok_or_else(ApiError::validation)?;
                let envelope = configuration.encrypt_secret(&name, text)?;
                sqlx::query("INSERT INTO app_config(key,value) VALUES($1,$2) ON CONFLICT(key) DO UPDATE SET value=excluded.value").bind(&name).bind(envelope).execute(&mut *tx).await.map_err(|_|ApiError::storage())?;
                snapshot.secret_status.insert(name.clone(), true);
            }
            Some("clear") if object.len() == 1 => {
                sqlx::query("DELETE FROM app_config WHERE key=$1")
                    .bind(&name)
                    .execute(&mut *tx)
                    .await
                    .map_err(|_| ApiError::storage())?;
                snapshot.secret_status.insert(name.clone(), false);
            }
            _ => return Err(ApiError::validation()),
        }
        changed_secrets.push(name);
    }
    for (key, value) in &snapshot.settings {
        sqlx::query("INSERT INTO app_config(key,value) VALUES($1,$2) ON CONFLICT(key) DO UPDATE SET value=excluded.value").bind(key).bind(value.to_string()).execute(&mut *tx).await.map_err(|_|ApiError::storage())?;
    }
    let next = snapshot
        .revision
        .checked_add(1)
        .ok_or_else(ApiError::storage)?;
    sqlx::query("UPDATE config_state SET revision=$1 WHERE singleton=true")
        .bind(next)
        .execute(&mut *tx)
        .await
        .map_err(|_| ApiError::storage())?;
    let policy_changed = snapshot.settings["network_policy"] != policy_before;
    let interval_changed = snapshot.settings["scheduler_interval"] != interval_before;
    let affected: Vec<String> = if policy_changed || interval_changed {
        let affected: Vec<String> = sqlx::query_scalar("SELECT domain FROM monitored_domains WHERE retired_at IS NULL AND ($1 OR domain_id IN (SELECT domain_id FROM monitor_domain_profile_settings WHERE scan_interval_override IS NULL)) ORDER BY domain LIMIT 1001 FOR UPDATE")
            .bind(policy_changed).fetch_all(&mut *tx).await.map_err(|_|ApiError::storage())?;
        if affected.len() > 1000 {
            return Err(ApiError::conflict(
                "DOMAIN_LIMIT_REACHED",
                "Policy changes require at most 1000 active domain identities",
            ));
        }
        affected
    } else {
        Vec::new()
    };
    if policy_changed {
        sqlx::query("UPDATE monitored_domains SET generation=generation+1 WHERE domain=ANY($1)")
            .bind(&affected)
            .execute(&mut *tx)
            .await
            .map_err(|_| ApiError::storage())?;
    }
    if interval_changed {
        sqlx::query("UPDATE monitored_domains SET schedule_revision=schedule_revision+1 WHERE domain=ANY($1) AND domain_id IN (SELECT domain_id FROM monitor_domain_profile_settings WHERE scan_interval_override IS NULL)")
            .bind(&affected).execute(&mut *tx).await.map_err(|_|ApiError::storage())?;
    }
    let action = match (policy_changed, interval_changed) {
        (true, true) => "config.policy_and_interval",
        (true, false) => "config.policy",
        _ => "config.interval",
    };
    let affected_domains = affected.len();
    for domain in affected {
        crate::domains::lifecycle(&mut tx, &domain, &principal.username, action).await?;
    }
    if policy_requested {
        audit::record(
            &mut tx, &principal.username, "config.network_policy", "network_policy",
            &json!({"outcome":if policy_changed {"succeeded"} else {"unchanged"},
                "previous_revision":snapshot.revision,"revision":next,"affected_domains":if policy_changed {affected_domains} else {0},
                "changed":network_policy_change(&policy_before,&snapshot.settings["network_policy"])}),
        ).await?;
    }
    audit::record(
        &mut tx,
        &principal.username,
        "config.update",
        "config",
        &json!({
            "previous_revision":snapshot.revision,"revision":next,"secret_names":changed_secrets,
            "config_changes":audit::config_changes(&before_settings, &snapshot.settings)
        }),
    )
    .await?;
    tx.commit().await.map_err(|_| ApiError::storage())?;
    snapshot.revision = next;
    *configuration.current.write().await = snapshot.clone();
    Ok(Json(view(snapshot, true)))
}
/// Offline dev updater uses the same revision, validation, lifecycle and audit transaction as PATCH.
pub async fn dev_network_policy(
    pool: &PgPool,
    configuration: &ConfigurationService,
    args: &[String],
) -> Result<Value, ApiError> {
    let result = dev_network_policy_attempt(pool, configuration, args).await;
    if args != ["snapshot"] {
        audit::failure(
            pool,
            "dev-updater",
            "config.network_policy",
            "network_policy",
            &result,
        )
        .await;
    }
    result
}
async fn dev_network_policy_attempt(
    pool: &PgPool,
    configuration: &ConfigurationService,
    args: &[String],
) -> Result<Value, ApiError> {
    configuration.initialize(pool).await?;
    let snapshot = configuration.snapshot().await;
    let envelope = || json!({"revision":snapshot.revision,"network_policy":snapshot.settings["network_policy"]});
    if args == ["snapshot"] {
        return Ok(envelope());
    }
    let expected = args
        .get(1)
        .and_then(|s| s.parse::<i64>().ok())
        .ok_or_else(ApiError::validation)?;
    if expected != snapshot.revision {
        return Err(ApiError::conflict(
            "CONFIG_REVISION_CONFLICT",
            "Configuration revision changed",
        ));
    }
    let mut policy = snapshot.settings["network_policy"].clone();
    match args.first().map(String::as_str) {
        Some("enable") if args.len() == 2 => {
            let object = policy.as_object_mut().ok_or_else(ApiError::validation)?;
            let rules = object
                .entry("domain_suffix_allowlist")
                .or_insert_with(|| json!([]))
                .as_array_mut()
                .ok_or_else(ApiError::validation)?;
            if !rules.iter().any(|rule| rule["root"] == "bnpb.go.id") {
                rules.push(json!({"root":"bnpb.go.id"}));
            }
        }
        Some("restore") if args.len() == 3 && args[2].len() <= 65536 => {
            let bytes = STANDARD
                .decode(&args[2])
                .map_err(|_| ApiError::validation())?;
            policy = serde_json::from_slice(&bytes).map_err(|_| ApiError::validation())?;
        }
        _ => return Err(ApiError::validation()),
    }
    validate_network_policy(&policy)?;
    if policy == snapshot.settings["network_policy"] {
        return Ok(envelope());
    }
    let principal = Principal {
        user_id: uuid::Uuid::nil(),
        username: "dev-updater".into(),
        role: "admin".into(),
        auth_revision: 0,
        session_id: None,
    };
    let result = persist(
        pool,
        configuration,
        &principal,
        expected,
        Patch {
            settings: Map::from_iter([("network_policy".into(), policy)]),
            secrets: Map::new(),
        },
    )
    .await?;
    Ok(
        json!({"revision":result.0["revision"],"network_policy":result.0["settings"]["network_policy"]}),
    )
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/config", get(read).patch(patch).put(legacy))
        .route("/config/intervals", get(intervals))
        .route("/config/revisions", get(audit::configuration_revisions))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn encrypted_secret_authenticates_name_key_and_ciphertext() {
        let service = ConfigurationService::new([7; 32], "test-v1".into()).unwrap();
        let encrypted = service
            .encrypt_secret("telegram_bot_token", "fixture-token")
            .unwrap();
        assert!(!encrypted.contains("fixture-token"));
        assert_eq!(
            service
                .decrypt_secret("telegram_bot_token", &encrypted)
                .unwrap(),
            "fixture-token"
        );
        assert!(
            service
                .decrypt_secret("telegram_chat_id", &encrypted)
                .is_err()
        );
        assert!(
            ConfigurationService::new([8; 32], "test-v1".into())
                .unwrap()
                .decrypt_secret("telegram_bot_token", &encrypted)
                .is_err()
        );
        let mut value: Value = serde_json::from_str(&encrypted).unwrap();
        value["ciphertext"] = json!("AAAA");
        assert!(
            service
                .decrypt_secret("telegram_bot_token", &value.to_string())
                .is_err()
        );
    }
    #[test]
    fn suffix_policy_is_optional_bounded_and_canonical() {
        assert!(validate_network_policy(&json!({"private_target_allowlist":[]})).is_ok());
        assert!(validate_network_policy(&json!({"private_target_allowlist":[],"domain_suffix_allowlist":[{"root":"bnpb.go.id"}]})).is_ok());
        for rules in [
            json!(true),
            json!([{"root":"BNPB.GO.ID"}]),
            json!([{"root":"bnpb.go.id."}]),
            json!([{"root":"https://bnpb.go.id"}]),
            json!([{"root":"10.0.0.1"}]),
            json!([{"root":"localhost"}]),
            json!([{"root":"bnpb.go.id", "ports":[22]}]),
            json!([{"root":"bnpb.go.id"},{"root":"bnpb.go.id"}]),
            json!(vec![json!({"root":"bnpb.go.id"}); 33]),
        ] {
            assert!(
                validate_network_policy(
                    &json!({"private_target_allowlist":[],"domain_suffix_allowlist":rules})
                )
                .is_err(),
                "{rules}"
            );
        }
        assert!(
            validate_network_policy(&json!({"private_target_allowlist":[],"unknown":true}))
                .is_err()
        );
    }
    #[test]
    fn validates_every_default_and_resource_caps() {
        let defaults = default_settings();
        assert!(validate_settings(&defaults).is_ok());
        let mut invalid = defaults.clone();
        invalid.insert("bulk_max_concurrent".into(), json!(3));
        assert!(validate_settings(&invalid).is_err());
        invalid = defaults.clone();
        invalid.insert("network_policy".into(),json!({"private_target_allowlist":[{"host":"EXAMPLE.COM","cidrs":["10.0.0.0/8"],"ports":[443],"schemes":["https"]}]}));
        assert!(validate_settings(&invalid).is_err());
        invalid = defaults;
        invalid.insert("unknown".into(), json!(true));
        assert!(validate_settings(&invalid).is_err());
    }
}
