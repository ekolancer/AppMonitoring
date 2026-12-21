//! One-time persisted configuration and idempotent Compose setup, implemented in Rust.
use base64::{Engine, engine::general_purpose::STANDARD};
use rand::RngCore;
use serde_json::json;
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};
type Result<T> = std::result::Result<T, &'static str>;
fn config_root() -> PathBuf {
    PathBuf::from(std::env::var("APPMON_CONFIG_DIR").unwrap_or_else(|_| "/run/appmon".into()))
}
fn file(path: &Path, text: &str) -> Result<()> {
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .map_err(|_| "CONFIG_WRITE_FAILED")?;
    f.write_all(text.as_bytes())
        .and_then(|_| f.sync_all())
        .map_err(|_| "CONFIG_WRITE_FAILED")?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))
        .map_err(|_| "CONFIG_WRITE_FAILED")?;
    owner(path)?;
    f.sync_all().map_err(|_| "CONFIG_WRITE_FAILED")
}
fn owner(path: &Path) -> Result<()> {
    let p = std::ffi::CString::new(path.as_os_str().as_encoded_bytes())
        .map_err(|_| "CONFIG_PATH_INVALID")?;
    // Paths are owned configuration/backup paths, and the initializer has CAP_CHOWN.
    if unsafe { libc::chown(p.as_ptr(), 65532, 65532) } != 0 {
        return Err("CONFIG_OWNER_FAILED");
    }
    Ok(())
}
fn load(path: &Path) -> Result<BTreeMap<String, String>> {
    let m = fs::symlink_metadata(path).map_err(|_| "CONFIG_READ_FAILED")?;
    if !m.is_file() || m.len() > 65536 {
        return Err("CONFIG_FILE_INVALID");
    }
    let text = fs::read_to_string(path).map_err(|_| "CONFIG_READ_FAILED")?;
    parse_runtime(&text)
}
fn parse_runtime(text: &str) -> Result<BTreeMap<String, String>> {
    let mut values = BTreeMap::new();
    for line in text.lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (k, v) = line.split_once('=').ok_or("CONFIG_FILE_INVALID")?;
        if k.is_empty()
            || !k
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
            || values.insert(k.into(), v.into()).is_some()
        {
            return Err("CONFIG_FILE_INVALID");
        }
    }
    crate::config::SecuritySettings::parse(|key| values.get(key).cloned())?;
    crate::config::Settings::parse(|key| values.get(key).cloned())?;
    Ok(values)
}
fn private_runtime(path: &Path) -> Result<BTreeMap<String, String>> {
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let input = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .map_err(|_| "CONFIG_READ_FAILED")?;
    let metadata = input.metadata().map_err(|_| "CONFIG_READ_FAILED")?;
    if !metadata.is_file() || metadata.permissions().mode() & 0o077 != 0 || metadata.len() > 65536 {
        return Err("PRIVATE_RUNTIME_FILE_REQUIRED");
    }
    let mut text = String::new();
    input
        .take(65537)
        .read_to_string(&mut text)
        .map_err(|_| "CONFIG_READ_FAILED")?;
    if text.len() > 65536 {
        return Err("CONFIG_FILE_INVALID");
    }
    parse_runtime(&text)
}
fn runtime_text(values: &BTreeMap<impl std::fmt::Display, String>) -> String {
    values
        .iter()
        .map(|(key, value)| format!("{key}={value}\n"))
        .collect()
}
fn publish_runtime_config(path: &Path) -> Result<()> {
    let candidate = private_runtime(path)?;
    let dir = config_root().join("credentials");
    let live = dir.join("runtime.env");
    let current = load(&live)?;
    // This command replaces runtime keys. The PostgreSQL password and database target have independent lifecycles.
    if current.get("DATABASE_URL") != candidate.get("DATABASE_URL") {
        return Err("RUNTIME_DATABASE_URL_CHANGED");
    }
    let temporary = dir.join(format!(".runtime-{}", uuid::Uuid::new_v4()));
    let result = (|| {
        file(&temporary, &runtime_text(&candidate))?;
        fs::rename(&temporary, &live).map_err(|_| "CONFIG_PUBLISH_FAILED")?;
        File::open(&dir)
            .and_then(|dir| dir.sync_all())
            .map_err(|_| "CONFIG_WRITE_FAILED")
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result?;
    println!("Runtime configuration published");
    Ok(())
}

/// Operate on the database in the supplied file, even when a UI restore pointer exists.
pub async fn config_key(args: &[String]) -> Result<()> {
    if std::env::var("APPMON_MAINTENANCE").as_deref() != Ok("1") {
        return Err("CONFIG_KEY_REQUIRES_MAINTENANCE");
    }
    let (current_path, next_path) = match args {
        [action, current] if action == "verify" => (current, None),
        [action, current, next] if action == "rotate" => (current, Some(next)),
        _ => {
            return Err(
                "usage: config-key verify <runtime.env> | config-key rotate <current.env> <next.env>",
            );
        }
    };
    let current = private_runtime(Path::new(current_path))?;
    let settings = crate::config::Settings::parse(|key| current.get(key).cloned())?;
    let security = crate::config::SecuritySettings::parse(|key| current.get(key).cloned())?;
    let old_id = security.master_key_id.clone();
    let service = crate::configuration::ConfigurationService::new(
        security.master_key,
        security.master_key_id,
    )?;
    let next = next_path
        .map(|path| {
            let next = private_runtime(Path::new(path))?;
            if current.get("DATABASE_URL") != next.get("DATABASE_URL") {
                return Err("RUNTIME_DATABASE_URL_CHANGED");
            }
            let next_security =
                crate::config::SecuritySettings::parse(|key| next.get(key).cloned())?;
            if next_security.master_key_id == old_id
                || next_security.master_key == security.master_key
            {
                return Err("CONFIG_ROTATION_REQUIRES_NEW_KEY_AND_ID");
            }
            crate::configuration::ConfigurationService::new(
                next_security.master_key,
                next_security.master_key_id,
            )
        })
        .transpose()?;
    let pool = crate::database::pool(&settings);
    let result = match next {
        Some(next) => service.rotate_key(&pool, &next).await,
        None => service.verify_key(&pool).await,
    };
    pool.close().await;
    println!("{}", result.map_err(|error| error.code)?);
    Ok(())
}

fn key() -> String {
    let mut b = [0; 32];
    rand::rngs::OsRng.fill_bytes(&mut b);
    STANDARD.encode(b)
}
fn init() -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let root = config_root();
    fs::create_dir_all(&root).map_err(|_| "CONFIG_DIRECTORY_FAILED")?;
    let live = root.join("credentials");
    if live.exists() {
        let values = load(&live.join("runtime.env"))?;
        let u = url::Url::parse(values.get("DATABASE_URL").ok_or("CONFIG_FILE_INVALID")?)
            .map_err(|_| "CONFIG_FILE_INVALID")?;
        let expected =
            fs::read_to_string(live.join("db-password")).map_err(|_| "CONFIG_FILE_INVALID")?;
        if percent_encoding::percent_decode_str(u.password().unwrap_or_default())
            .decode_utf8_lossy()
            != expected.trim()
        {
            return Err("CONFIG_DB_PASSWORD_MISMATCH");
        }
    } else {
        let stage = root.join(format!(".initialize-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&stage).map_err(|_| "CONFIG_DIRECTORY_FAILED")?;
        fs::set_permissions(&stage, fs::Permissions::from_mode(0o700))
            .map_err(|_| "CONFIG_DIRECTORY_FAILED")?;
        let mut bytes = [0; 24];
        rand::rngs::OsRng.fill_bytes(&mut bytes);
        let password = bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
        let values = BTreeMap::from([
            (
                "DATABASE_URL",
                format!("postgres://appmon:{password}@db:5432/appmon"),
            ),
            (
                "JWT_SIGNING_KEYS_JSON",
                json!({"production":key()}).to_string(),
            ),
            ("JWT_ACTIVE_KID", "production".into()),
            ("CONFIG_MASTER_KEY_B64", key()),
            ("CONFIG_MASTER_KEY_ID", "production".into()),
            ("PASSWORD_HASH_POLICY", "bcrypt".into()),
            ("ROLLBACK_WINDOW_CLOSED", "false".into()),
            ("BACKUP_DIR", "/var/lib/appmon/backups".into()),
            ("APPMON_BACKUPS_ENABLED", "true".into()),
            ("BIND_ADDR", "0.0.0.0:8000".into()),
            ("METRICS_BIND_ADDR", "0.0.0.0:9000".into()),
            ("APPMON_UI_RESTORE_ENABLED", "true".into()),
        ]);
        file(&stage.join("runtime.env"), &runtime_text(&values))?;
        file(&stage.join("db-password"), &password)?;
        file(
            &stage.join("initial-admin-password"),
            &format!(
                "{}{}",
                uuid::Uuid::new_v4().simple(),
                uuid::Uuid::new_v4().simple()
            ),
        )?;
        owner(&stage)?;
        File::open(&stage)
            .and_then(|f| f.sync_all())
            .map_err(|_| "CONFIG_WRITE_FAILED")?;
        fs::rename(&stage, &live).map_err(|_| "CONFIG_PUBLISH_FAILED")?;
        File::open(&root)
            .and_then(|f| f.sync_all())
            .map_err(|_| "CONFIG_WRITE_FAILED")?;
    }
    let backups = PathBuf::from(
        std::env::var("BACKUP_DIR").unwrap_or_else(|_| "/var/lib/appmon/backups".into()),
    );
    fs::create_dir_all(&backups).map_err(|_| "BACKUP_DIRECTORY_FAILED")?;
    owner(&backups)?;
    println!("Configuration ready; existing keys retained. No credentials printed.");
    Ok(())
}
// Import is explicit and refuses an initialized volume; existing installations must retain keys.
fn import_config(source: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let values = load(source)?;
    let root = config_root();
    fs::create_dir_all(&root).map_err(|_| "CONFIG_DIRECTORY_FAILED")?;
    if root.join("credentials").exists() {
        return Err("CONFIG_ALREADY_EXISTS");
    }
    let url = url::Url::parse(values.get("DATABASE_URL").ok_or("CONFIG_FILE_INVALID")?)
        .map_err(|_| "CONFIG_FILE_INVALID")?;
    let password =
        percent_encoding::percent_decode_str(url.password().ok_or("CONFIG_FILE_INVALID")?)
            .decode_utf8()
            .map_err(|_| "CONFIG_FILE_INVALID")?;
    let stage = root.join(format!(".initialize-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&stage).map_err(|_| "CONFIG_DIRECTORY_FAILED")?;
    fs::set_permissions(&stage, fs::Permissions::from_mode(0o700))
        .map_err(|_| "CONFIG_DIRECTORY_FAILED")?;
    file(
        &stage.join("runtime.env"),
        &fs::read_to_string(source).map_err(|_| "CONFIG_READ_FAILED")?,
    )?;
    file(&stage.join("db-password"), &password)?;
    file(
        &stage.join("initial-admin-password"),
        &format!(
            "{}{}",
            uuid::Uuid::new_v4().simple(),
            uuid::Uuid::new_v4().simple()
        ),
    )?;
    owner(&stage)?;
    File::open(&stage)
        .and_then(|f| f.sync_all())
        .map_err(|_| "CONFIG_WRITE_FAILED")?;
    fs::rename(stage, root.join("credentials")).map_err(|_| "CONFIG_PUBLISH_FAILED")?;
    File::open(&root)
        .and_then(|f| f.sync_all())
        .map_err(|_| "CONFIG_WRITE_FAILED")?;
    init()
}
/// Commands that must execute before the Tokio runtime/worker threads exist.
pub fn early(args: &[String]) -> Option<Result<()>> {
    match args.first().map(String::as_str) {
        Some("init-config") => Some(init()),
        Some("import-config") => Some(
            args.get(1)
                .ok_or("IMPORT_CONFIG_PATH_REQUIRED")
                .and_then(|p| import_config(Path::new(p))),
        ),
        Some("publish-runtime-config") => Some((|| {
            if std::env::var("APPMON_MAINTENANCE").as_deref() != Ok("1") {
                return Err("CONFIG_KEY_REQUIRES_MAINTENANCE");
            }
            if args.len() != 2 {
                return Err("usage: publish-runtime-config <runtime.env>");
            }
            publish_runtime_config(Path::new(&args[1]))
        })()),
        Some("initial-admin-password") => Some((|| {
            let p = config_root().join("credentials/initial-admin-password");
            let s = fs::read_to_string(p).map_err(|_| "INITIAL_PASSWORD_UNAVAILABLE")?;
            println!("{s}");
            Ok(())
        })()),
        Some("configured") => Some((|| {
            use std::os::unix::process::CommandExt;
            let mut values = load(&config_root().join("credentials/runtime.env"))?;
            for name in ["APPMON_UI_RESTORE_ENABLED", "APPMON_LOGIN_PEER_BUDGET"] {
                if let Ok(value) = std::env::var(name) {
                    values.insert(name.into(), value);
                }
            }
            if let Some(url) = crate::database::role_url("APPMON_MIGRATION_DATABASE_URL_FILE")? {
                if args.get(1).is_some_and(|arg| {
                    matches!(
                        arg.as_str(),
                        "setup-production"
                            | "migrate"
                            | "storage-policy"
                            | "import-legacy"
                            | "import-legacy-stream"
                    )
                }) {
                    values.insert("DATABASE_URL".into(), url);
                }
            }
            let error = std::process::Command::new(
                std::env::current_exe().map_err(|_| "EXECUTABLE_UNAVAILABLE")?,
            )
            .args(&args[1..])
            .envs(values)
            .exec();
            let _ = error;
            Err("CONFIGURED_EXEC_FAILED")
        })()),
        Some("healthcheck") => Some((|| {
            use std::net::{SocketAddr, TcpStream};
            let addr: SocketAddr = "127.0.0.1:8000".parse().map_err(|_| "HEALTHCHECK_FAILED")?;
            let mut s = TcpStream::connect_timeout(&addr, Duration::from_secs(2))
                .map_err(|_| "HEALTHCHECK_FAILED")?;
            s.set_read_timeout(Some(Duration::from_secs(2)))
                .map_err(|_| "HEALTHCHECK_FAILED")?;
            s.write_all(
                b"GET /health/ready HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
            )
            .map_err(|_| "HEALTHCHECK_FAILED")?;
            let mut b = [0; 64];
            let n = s.read(&mut b).map_err(|_| "HEALTHCHECK_FAILED")?;
            if !b[..n].starts_with(b"HTTP/1.1 200 ") {
                return Err("HEALTHCHECK_FAILED");
            }
            Ok(())
        })()),
        _ => None,
    }
}
pub async fn setup() -> Result<()> {
    let settings = crate::config::Settings::load()?;
    let pool = crate::database::pool(&settings);
    crate::database::MIGRATOR
        .run(&pool)
        .await
        .map_err(|_| "MIGRATION_FAILED")?;
    if std::env::var_os("APPMON_MIGRATION_DATABASE_URL_FILE").is_some() {
        crate::database::grant_runtime(&pool)
            .await
            .map_err(|_| "RUNTIME_GRANTS_FAILED")?;
    }
    let users: i64 = sqlx::query_scalar("SELECT count(*) FROM users")
        .fetch_one(&pool)
        .await
        .map_err(|_| "SETUP_DATABASE_FAILED")?;
    if users == 0 {
        let domains: i64 = sqlx::query_scalar("SELECT count(*) FROM monitored_domains")
            .fetch_one(&pool)
            .await
            .map_err(|_| "SETUP_DATABASE_FAILED")?;
        if domains != 0 {
            return Err("BOOTSTRAP_REQUIRES_EMPTY_DATABASE");
        }
        let security = crate::config::SecuritySettings::load()?;
        let auth = crate::auth::AuthService::new(security.auth)?;
        let password = fs::read_to_string(config_root().join("credentials/initial-admin-password"))
            .map_err(|_| "BOOTSTRAP_PASSWORD_UNAVAILABLE")?;
        crate::auth::bootstrap(&pool, &auth, "admin", password)
            .await
            .map_err(|_| "BOOTSTRAP_FAILED")?;
        sqlx::raw_sql("INSERT INTO app_config(key,value) VALUES('telegram_alerts_enabled','false'),('auto_backup_enabled','false'),('auto_backup_on_startup','false') ON CONFLICT(key) DO UPDATE SET value='false'; UPDATE config_state SET revision=revision+1").execute(&pool).await.map_err(|_|"SETUP_DATABASE_FAILED")?;
    }
    pool.close().await;
    println!("Schema ready; existing accounts, settings and data retained.");
    Ok(())
}
