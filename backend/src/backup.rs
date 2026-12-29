use crate::{app::AppState, audit, auth::Principal, error::ApiError};
use axum::{
    Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, Path as ApiPath, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{delete, get, post},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use chrono::{DateTime, TimeZone, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::{Acquire, PgPool, Row};
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{Read, Seek, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

fn tool(name: &str) -> PathBuf {
    let dir =
        std::env::var("APPMON_PG_BIN_DIR").unwrap_or_else(|_| "/usr/lib/postgresql/16/bin".into());
    let path = PathBuf::from(dir);
    if path.is_absolute() {
        path.join(name)
    } else {
        PathBuf::from("/nonexistent/invalid-pg-bin")
    }
}
const MAX_UPLOAD: u64 = 50 * 1024 * 1024;
const MAX_DUMP: u64 = 2 * 1024 * 1024 * 1024;
// Leave room for the age header and authentication tags at the current dump limit.
const MAX_ENCRYPTED_DUMP: u64 = MAX_DUMP + 2 * 1024 * 1024;
const PLAIN_FORMAT: &str = "pg_dump_custom_v1";
const ENCRYPTED_FORMAT: &str = "pg_dump_custom_age_v1";
const AGE_MAGIC: &[u8] = b"age-encryption.org/v1\n";
const MAX_DIRECTORY: u64 = 20 * 1024 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(600);
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct TableProof {
    pub rows: i64,
    pub checksum: String,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub format: String,
    pub filename: String,
    pub size_bytes: u64,
    pub sha256: String,
    pub created_at: DateTime<Utc>,
    pub schema_version: i64,
    pub postgres_version: String,
    pub timescale_version: Option<String>,
    pub tables: BTreeMap<String, TableProof>,
    pub sequence_values: BTreeMap<String, Option<i64>>,
}
fn fail(code: &'static str) -> ApiError {
    ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        code,
        "Backup operation failed; consult operator documentation",
    )
}
fn enabled() -> bool {
    std::env::var("APPMON_BACKUPS_ENABLED").as_deref() == Ok("true")
}
fn directory() -> Result<PathBuf, ApiError> {
    let path = PathBuf::from(std::env::var("BACKUP_DIR").unwrap_or_else(|_| "/backups".into()));
    private_directory(&path)
}
fn private_directory(path: &Path) -> Result<PathBuf, ApiError> {
    if !path.is_absolute() {
        return Err(fail("BACKUP_DIRECTORY_INVALID"));
    }
    fs::create_dir_all(path).map_err(|_| fail("BACKUP_DIRECTORY_UNAVAILABLE"))?;
    if fs::symlink_metadata(path)
        .map_err(|_| fail("BACKUP_DIRECTORY_UNAVAILABLE"))?
        .file_type()
        .is_symlink()
    {
        return Err(fail("BACKUP_DIRECTORY_INVALID"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))
            .map_err(|_| fail("BACKUP_DIRECTORY_UNAVAILABLE"))?;
    }
    fs::canonicalize(path).map_err(|_| fail("BACKUP_DIRECTORY_UNAVAILABLE"))
}
fn secondary_directory(primary: &Path) -> Result<Option<PathBuf>, ApiError> {
    let Some(path) = std::env::var_os("APPMON_BACKUP_COPY_DIR") else {
        return Ok(None);
    };
    separated_directory(primary, Path::new(&path)).map(Some)
}

fn separated_directory(primary: &Path, destination: &Path) -> Result<PathBuf, ApiError> {
    // Require a provisioned mount. Never create a fallback path on the primary disk.
    let bad = || fail("BACKUP_COPY_NOT_SEPARATE");
    let metadata = fs::symlink_metadata(destination).map_err(|_| bad())?;
    if !destination.is_absolute() || !metadata.is_dir() || metadata.file_type().is_symlink() {
        return Err(bad());
    }
    let destination = fs::canonicalize(destination).map_err(|_| bad())?;
    if destination.starts_with(primary) || primary.starts_with(&destination) {
        return Err(bad());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if fs::metadata(primary).map_err(|_| bad())?.dev() == metadata.dev() {
            return Err(bad());
        }
    }
    private_directory(&destination)
}

pub(crate) fn safe_name(name: &str) -> bool {
    name.starts_with("appmon-")
        && (name.ends_with(".dump") || name.ends_with(".dump.age"))
        && name.len() <= 100
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.')
        && !name.contains("..")
}
fn file_path(dir: &Path, name: &str) -> Result<PathBuf, ApiError> {
    if !safe_name(name) {
        return Err(ApiError::validation());
    }
    let path = dir.join(name);
    if let Ok(meta) = fs::symlink_metadata(&path)
        && (!meta.is_file() || meta.file_type().is_symlink())
    {
        return Err(ApiError::validation());
    }
    Ok(path)
}
fn secure_file(path: &Path) -> Result<File, ApiError> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options
        .open(path)
        .map_err(|_| fail("BACKUP_PATH_EXISTS_OR_INVALID"))
}
fn checksum(path: &Path) -> Result<String, ApiError> {
    let mut input = File::open(path).map_err(|_| fail("BACKUP_READ_FAILED"))?;
    let mut hash = Sha256::new();
    let mut block = [0u8; 65536];
    loop {
        let n = input
            .read(&mut block)
            .map_err(|_| fail("BACKUP_READ_FAILED"))?;
        if n == 0 {
            break;
        }
        hash.update(&block[..n]);
    }
    Ok(format!("{:x}", hash.finalize()))
}
fn disk_budget(dir: &Path) -> Result<(), ApiError> {
    crate::storage_capacity::admit(dir, MAX_DUMP)?;
    let mut total = 0u64;
    for entry in fs::read_dir(dir).map_err(|_| fail("BACKUP_DIRECTORY_UNAVAILABLE"))? {
        let entry = entry.map_err(|_| fail("BACKUP_DIRECTORY_UNAVAILABLE"))?;
        let m = entry
            .metadata()
            .map_err(|_| fail("BACKUP_DIRECTORY_UNAVAILABLE"))?;
        total = total.saturating_add(m.len());
    }
    if total > MAX_DIRECTORY - MAX_DUMP {
        return Err(fail("BACKUP_DISK_BUDGET_EXCEEDED"));
    }
    Ok(())
}
#[derive(Clone)]
struct Connection {
    host: String,
    port: String,
    user: String,
    password: String,
    database: String,
}
impl Connection {
    fn parse(raw: &str) -> Result<Self, ApiError> {
        let url = url::Url::parse(raw).map_err(|_| ApiError::validation())?;
        if !["postgres", "postgresql"].contains(&url.scheme())
            || url.query().is_some()
            || url.fragment().is_some()
        {
            return Err(ApiError::validation());
        }
        let decode = |s: &str| {
            percent_encoding::percent_decode_str(s)
                .decode_utf8()
                .map(|v| v.into_owned())
                .map_err(|_| ApiError::validation())
        };
        let database = decode(url.path().trim_start_matches('/'))?;
        if database.is_empty() {
            return Err(ApiError::validation());
        }
        Ok(Self {
            host: url.host_str().ok_or_else(ApiError::validation)?.into(),
            port: url.port().unwrap_or(5432).to_string(),
            user: decode(url.username())?,
            password: decode(url.password().unwrap_or(""))?,
            database,
        })
    }
    fn command(&self, program: &str) -> Command {
        let mut c = Command::new(tool(program));
        c.env_clear()
            .env("PATH", "/usr/local/bin:/usr/bin:/bin")
            .env("PGPASSWORD", &self.password)
            .env("PGCONNECT_TIMEOUT", "10")
            .env("LC_ALL", "C.UTF-8")
            .args([
                "--host",
                &self.host,
                "--port",
                &self.port,
                "--username",
                &self.user,
                "--no-password",
            ]);
        c
    }
}
fn process(
    command: Command,
    dir: &Path,
    output: Option<&Path>,
    timeout: Duration,
    cancel: &CancellationToken,
) -> Result<(), ApiError> {
    let output = output.map(secure_file).transpose()?;
    process_io(
        command,
        dir,
        None,
        output.as_ref().map(|file| (file, MAX_DUMP)),
        timeout,
        cancel,
    )
}

fn process_io(
    mut command: Command,
    dir: &Path,
    input: Option<File>,
    output: Option<(&File, u64)>,
    timeout: Duration,
    cancel: &CancellationToken,
) -> Result<(), ApiError> {
    command.stdin(input.map_or_else(Stdio::null, Stdio::from));
    if let Some((file, _)) = output {
        command.stdout(Stdio::from(
            file.try_clone().map_err(|_| fail("BACKUP_WRITE_FAILED"))?,
        ));
    } else {
        command.stdout(Stdio::null());
    }
    let errpath = dir.join(format!(".stderr-{}", Uuid::new_v4()));
    let error = secure_file(&errpath)?;
    command.stderr(Stdio::from(error));
    let mut child = command.spawn().map_err(|_| {
        let _ = fs::remove_file(&errpath);
        fail("BACKUP_TOOL_UNAVAILABLE")
    })?;
    let started = Instant::now();
    let result = loop {
        if cancel.is_cancelled()
            || started.elapsed() > timeout
            || fs::metadata(&errpath).is_ok_and(|m| m.len() > 65536)
            || output.is_some_and(|(file, limit)| file.metadata().is_ok_and(|m| m.len() > limit))
        {
            let _ = child.kill();
            let _ = child.wait();
            break Err(fail("BACKUP_TOOL_TIMEOUT_OR_SIZE"));
        }
        match child.try_wait() {
            Ok(Some(s)) => {
                break if output
                    .is_some_and(|(file, limit)| file.metadata().is_ok_and(|m| m.len() > limit))
                {
                    Err(fail("BACKUP_TOOL_TIMEOUT_OR_SIZE"))
                } else if s.success() {
                    Ok(())
                } else {
                    Err(fail("BACKUP_TOOL_FAILED"))
                };
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                break Err(fail("BACKUP_TOOL_FAILED"));
            }
        }
    };
    let _ = fs::remove_file(errpath);
    result
}
#[derive(Debug)]
enum VerifiedArchive {
    Legacy(PathBuf),
    Decrypted(File),
}

impl VerifiedArchive {
    fn attach(&self, command: &mut Command) -> Result<Option<File>, ApiError> {
        match self {
            Self::Legacy(path) => {
                command.arg(path);
                Ok(None)
            }
            Self::Decrypted(file) => Ok(Some(rewind_clone(file)?)),
        }
    }
}

fn recipient() -> Result<Option<String>, ApiError> {
    let value = std::env::var("APPMON_BACKUP_AGE_RECIPIENT").unwrap_or_default();
    if value.is_empty() {
        if std::env::var("APPMON_BACKUP_ENCRYPTION_REQUIRED").as_deref() == Ok("true") {
            return Err(fail("BACKUP_ENCRYPTION_RECIPIENT_REQUIRED"));
        }
        return Ok(None);
    }
    // Accept one native age recipient. age validates the public key itself.
    if !value.starts_with("age1")
        || value.len() > 2048
        || !value
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
    {
        return Err(fail("BACKUP_ENCRYPTION_RECIPIENT_INVALID"));
    }
    Ok(Some(value))
}

fn private_identity(archive_dir: &Path) -> Result<PathBuf, ApiError> {
    if std::env::var("APPMON_MAINTENANCE").as_deref() != Ok("1") {
        return Err(fail("BACKUP_IDENTITY_REQUIRES_MAINTENANCE"));
    }
    let path = std::env::var_os("APPMON_BACKUP_IDENTITY_FILE")
        .map(PathBuf::from)
        .ok_or_else(|| fail("BACKUP_IDENTITY_REQUIRED"))?;
    let meta = fs::symlink_metadata(&path).map_err(|_| fail("BACKUP_IDENTITY_INVALID"))?;
    use std::os::unix::fs::PermissionsExt;
    if !path.is_absolute()
        || !meta.is_file()
        || meta.len() > 16384
        || meta.permissions().mode() & 0o077 != 0
    {
        return Err(fail("BACKUP_IDENTITY_INVALID"));
    }
    let path = fs::canonicalize(path).map_err(|_| fail("BACKUP_IDENTITY_INVALID"))?;
    let copy = std::env::var_os("APPMON_BACKUP_COPY_DIR")
        .and_then(|directory| fs::canonicalize(directory).ok());
    if path.starts_with(archive_dir) || copy.is_some_and(|directory| path.starts_with(directory)) {
        return Err(fail("BACKUP_IDENTITY_NOT_SEPARATE"));
    }
    Ok(path)
}

fn anonymous_dump(dir: &Path) -> Result<File, ApiError> {
    // Unlink the empty file before passing it to any process that writes plaintext.
    let path = dir.join(format!(".scratch-{}", Uuid::new_v4()));
    use std::os::unix::fs::OpenOptionsExt;
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
        .map_err(|_| fail("BACKUP_WORKSPACE_UNAVAILABLE"))?;
    fs::remove_file(path).map_err(|_| fail("BACKUP_WORKSPACE_UNAVAILABLE"))?;
    Ok(file)
}

fn rewind_clone(file: &File) -> Result<File, ApiError> {
    let mut input = file.try_clone().map_err(|_| fail("BACKUP_READ_FAILED"))?;
    input.rewind().map_err(|_| fail("BACKUP_READ_FAILED"))?;
    Ok(input)
}

fn validate_manifest(manifest: &Manifest) -> Result<(), ApiError> {
    let maximum = match manifest.format.as_str() {
        PLAIN_FORMAT if manifest.filename.ends_with(".dump") => MAX_DUMP,
        ENCRYPTED_FORMAT if manifest.filename.ends_with(".dump.age") => MAX_ENCRYPTED_DUMP,
        _ => return Err(ApiError::validation()),
    };
    if !crate::database::MIGRATOR
        .iter()
        .any(|m| m.version == manifest.schema_version)
        || !manifest.postgres_version.starts_with("16.")
        || !manifest.sha256.bytes().all(|b| b.is_ascii_hexdigit())
        || manifest.size_bytes > maximum
        || manifest.size_bytes < 5
        || manifest.sha256.len() != 64
        || manifest.tables.len() > 200
        || manifest.schema_version < 1
    {
        return Err(ApiError::validation());
    }
    Ok(())
}

fn decode_archive(
    dir: &Path,
    archive: &VerifiedArchive,
    cancel: &CancellationToken,
) -> Result<(), ApiError> {
    // Decode the complete archive without connecting to a database or producing a SQL file.
    let mut decode = Command::new(tool("pg_restore"));
    decode.args(["--file", "/dev/null"]);
    let input = archive.attach(&mut decode)?;
    process_io(decode, dir, input, None, TIMEOUT, cancel)
}

fn verify_file(dir: &Path, manifest: &Manifest) -> Result<VerifiedArchive, ApiError> {
    validate_manifest(manifest)?;
    let path = check_archive_bytes(dir, manifest)?;
    let cancel = CancellationToken::new();
    let archive = if manifest.format == ENCRYPTED_FORMAT {
        let identity = private_identity(dir)?;
        crate::storage_capacity::admit(dir, manifest.size_bytes)?;
        let plaintext = anonymous_dump(dir)?;
        let mut decrypt = Command::new("/usr/bin/age");
        decrypt.args(["--decrypt", "--identity"]).arg(identity);
        let ciphertext = File::open(path).map_err(|_| fail("BACKUP_READ_FAILED"))?;
        process_io(
            decrypt,
            dir,
            Some(ciphertext),
            Some((&plaintext, MAX_DUMP)),
            TIMEOUT,
            &cancel,
        )
        .map_err(|error| {
            if error.code == "BACKUP_TOOL_FAILED" {
                fail("BACKUP_DECRYPT_FAILED")
            } else {
                error
            }
        })?;
        VerifiedArchive::Decrypted(plaintext)
    } else {
        VerifiedArchive::Legacy(path)
    };
    decode_archive(dir, &archive, &cancel)?;
    Ok(archive)
}

fn check_archive_bytes(dir: &Path, manifest: &Manifest) -> Result<PathBuf, ApiError> {
    let path = file_path(dir, &manifest.filename)?;
    let metadata = fs::symlink_metadata(&path).map_err(|_| ApiError::not_found())?;
    if metadata.len() != manifest.size_bytes || checksum(&path)? != manifest.sha256 {
        return Err(ApiError::conflict(
            "BACKUP_CHECKSUM_MISMATCH",
            "Backup checksum or size differs",
        ));
    }
    let expected = if manifest.format == ENCRYPTED_FORMAT {
        AGE_MAGIC
    } else {
        b"PGDMP"
    };
    let mut magic = [0; AGE_MAGIC.len()];
    let bytes = &mut magic[..expected.len()];
    File::open(&path)
        .and_then(|mut file| file.read_exact(bytes))
        .map_err(|_| ApiError::validation())?;
    if bytes != expected {
        return Err(ApiError::validation());
    }
    Ok(path)
}

fn seal_dump(
    dir: &Path,
    mut manifest: Manifest,
    plaintext: File,
    recipient: &str,
    cancel: &CancellationToken,
) -> Result<Manifest, ApiError> {
    let archive = VerifiedArchive::Decrypted(plaintext);
    decode_archive(dir, &archive, cancel)?;
    let mut encrypt = Command::new("/usr/bin/age");
    encrypt.args(["--encrypt", "--recipient", recipient]);
    let input = archive.attach(&mut encrypt)?;
    manifest.filename.push_str(".age");
    manifest.format = ENCRYPTED_FORMAT.into();
    let path = file_path(dir, &manifest.filename)?;
    let output = secure_file(&path)?;
    let result = (|| {
        process_io(
            encrypt,
            dir,
            input,
            Some((&output, MAX_ENCRYPTED_DUMP)),
            TIMEOUT,
            cancel,
        )?;
        manifest.size_bytes = output
            .metadata()
            .map_err(|_| fail("BACKUP_READ_FAILED"))?
            .len();
        manifest.sha256 = checksum(&path)?;
        finalize_archive(dir, &manifest, cancel)
    })();
    if result.is_err() {
        let _ = fs::remove_file(path);
    }
    result.map(|()| manifest)
}

fn write_manifest(dir: &Path, manifest: &Manifest) -> Result<(), ApiError> {
    let path = dir.join(format!("{}.json", manifest.filename));
    let data = serde_json::to_vec_pretty(manifest).map_err(|_| fail("BACKUP_MANIFEST_FAILED"))?;
    let mut file = secure_file(&path)?;
    let result = file
        .write_all(&data)
        .and_then(|_| file.sync_all())
        .and_then(|_| File::open(dir)?.sync_all());
    if result.is_err() {
        let _ = fs::remove_file(path);
    }
    result.map_err(|_| fail("BACKUP_MANIFEST_FAILED"))
}

fn copy_archive(
    primary: &Path,
    copy: &Path,
    manifest: &Manifest,
    cancel: &CancellationToken,
) -> Result<(), ApiError> {
    disk_budget(copy)?;
    let path = file_path(copy, &manifest.filename)?;
    let source = file_path(primary, &manifest.filename)?;
    let mut input = File::open(source).map_err(|_| fail("BACKUP_COPY_FAILED"))?;
    let mut output = secure_file(&path)?;
    let result = (|| {
        let mut block = [0; 65536];
        let mut total = 0;
        loop {
            if cancel.is_cancelled() {
                return Err(fail("BACKUP_COPY_INTERRUPTED"));
            }
            let n = input
                .read(&mut block)
                .map_err(|_| fail("BACKUP_COPY_FAILED"))?;
            if n == 0 {
                break;
            }
            total += n as u64;
            if total > manifest.size_bytes {
                return Err(fail("BACKUP_COPY_SIZE_MISMATCH"));
            }
            output
                .write_all(&block[..n])
                .map_err(|_| fail("BACKUP_COPY_FAILED"))?;
        }
        output.sync_all().map_err(|_| fail("BACKUP_COPY_FAILED"))?;
        check_archive_bytes(copy, manifest)?;
        write_manifest(copy, manifest)
    })();
    if result.is_err() {
        let _ = fs::remove_file(path);
    }
    result
}

fn finalize_archive(
    dir: &Path,
    manifest: &Manifest,
    cancel: &CancellationToken,
) -> Result<(), ApiError> {
    let path = file_path(dir, &manifest.filename)?;
    let result = (|| {
        validate_manifest(manifest)?;
        check_archive_bytes(dir, manifest)?;
        if manifest.format == PLAIN_FORMAT {
            decode_archive(dir, &VerifiedArchive::Legacy(path.clone()), cancel)?;
        }
        File::open(&path)
            .and_then(|file| file.sync_all())
            .map_err(|_| fail("BACKUP_WRITE_FAILED"))?;
        let copy = secondary_directory(dir)?;
        write_manifest(dir, manifest)?;
        if let Some(copy) = copy
            && let Err(error) = copy_archive(dir, &copy, manifest, cancel)
        {
            let _ = fs::remove_file(dir.join(format!("{}.json", manifest.filename)));
            return Err(error);
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(path);
    }
    result
}

async fn proof(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
) -> Result<BTreeMap<String, TableProof>, ApiError> {
    let tables:Vec<String>=sqlx::query_scalar("SELECT tablename::text FROM pg_tables WHERE schemaname='public' ORDER BY tablename LIMIT 201").fetch_all(&mut **tx).await.map_err(|_|ApiError::storage())?;
    if tables.len() > 200 {
        return Err(fail("BACKUP_TABLE_LIMIT"));
    }
    let mut result = BTreeMap::new();
    for table in tables {
        let quoted = table.replace('"', "\"\"");
        let query = format!(
            "SELECT count(*)::bigint AS rows,COALESCE(sum(hashtextextended(to_jsonb(t)::text,0)::numeric),0)::text AS checksum FROM public.\"{quoted}\" t"
        );
        let row = sqlx::query(&query)
            .fetch_one(&mut **tx)
            .await
            .map_err(|_| ApiError::storage())?;
        result.insert(
            table,
            TableProof {
                rows: row.get("rows"),
                checksum: row.get("checksum"),
            },
        );
    }
    Ok(result)
}
async fn sequence_values(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
) -> Result<BTreeMap<String, Option<i64>>, ApiError> {
    let rows:Vec<(String,Option<i64>)>=sqlx::query_as("SELECT sequencename::text,last_value::bigint FROM pg_sequences WHERE schemaname='public' ORDER BY sequencename").fetch_all(&mut **tx).await.map_err(|_|ApiError::storage())?;
    Ok(rows.into_iter().collect())
}
async fn create(pool: &PgPool, id: Uuid, cancel: CancellationToken) -> Result<Manifest, ApiError> {
    let dir = directory()?;
    disk_budget(&dir)?;
    let recipient = recipient()?;
    if recipient.is_some() {
        crate::storage_capacity::admit(&dir, MAX_DUMP + MAX_ENCRYPTED_DUMP)?;
    }
    let name = format!("appmon-{}-{id}.dump", Utc::now().format("%Y%m%dT%H%M%SZ"));
    let path = file_path(&dir, &name)?;
    let raw = std::env::var("DATABASE_URL").map_err(|_| fail("BACKUP_DATABASE_NOT_CONFIGURED"))?;
    let selected = crate::netwatch_restore::selected_database_url(&raw)
        .map_err(|_| fail("BACKUP_DATABASE_NOT_CONFIGURED"))?;
    let connection = Connection::parse(&selected)?;
    let mut snapshot_connection = pool.acquire().await.map_err(|_| ApiError::storage())?;
    snapshot_connection.close_on_drop();
    let mut tx = snapshot_connection
        .begin()
        .await
        .map_err(|_| ApiError::storage())?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *tx)
        .await
        .map_err(|_| ApiError::storage())?;
    sqlx::query("SET LOCAL statement_timeout='600s'")
        .execute(&mut *tx)
        .await
        .map_err(|_| ApiError::storage())?;
    let snapshot: String = sqlx::query_scalar("SELECT pg_export_snapshot()")
        .fetch_one(&mut *tx)
        .await
        .map_err(|_| ApiError::storage())?;
    let tables = proof(&mut tx).await?;
    let sequences = sequence_values(&mut tx).await?;
    let schema_version: i64 =
        sqlx::query_scalar("SELECT max(version) FROM _sqlx_migrations WHERE success")
            .fetch_one(&mut *tx)
            .await
            .map_err(|_| ApiError::storage())?;
    let version: String = sqlx::query_scalar("SHOW server_version")
        .fetch_one(&mut *tx)
        .await
        .map_err(|_| ApiError::storage())?;
    let timescale: Option<String> =
        sqlx::query_scalar("SELECT extversion::text FROM pg_extension WHERE extname='timescaledb'")
            .fetch_optional(&mut *tx)
            .await
            .map_err(|_| ApiError::storage())?;
    let output = path.clone();
    let workdir = dir.clone();
    let mut command = connection.command("pg_dump");
    command.args([
        "--dbname",
        &connection.database,
        "--format=custom",
        "--compress=6",
        "--encoding=UTF8",
        "--no-owner",
        "--no-privileges",
        "--exclude-schema=appmon_restore_control",
        "--snapshot",
        &snapshot,
    ]);
    let command_cancel = cancel.clone();
    let outcome = tokio::task::spawn_blocking(move || {
        if recipient.is_some() {
            let plaintext = anonymous_dump(&workdir)?;
            process_io(
                command,
                &workdir,
                None,
                Some((&plaintext, MAX_DUMP)),
                TIMEOUT,
                &command_cancel,
            )?;
            Ok((recipient, Some(plaintext)))
        } else {
            process(command, &workdir, Some(&output), TIMEOUT, &command_cancel)?;
            Ok((None, None))
        }
    })
    .await
    .map_err(|_| fail("BACKUP_WORKER_FAILED"))?;
    let (recipient, plaintext) = match outcome {
        Ok(output) => output,
        Err(error) => {
            let _ = fs::remove_file(path);
            return Err(error);
        }
    };
    if tx.commit().await.is_err() {
        if plaintext.is_none() {
            let _ = fs::remove_file(path);
        }
        return Err(ApiError::storage());
    }
    let manifest = Manifest {
        format: PLAIN_FORMAT.into(),
        filename: name,
        size_bytes: 0,
        sha256: String::new(),
        created_at: Utc::now(),
        schema_version,
        postgres_version: version,
        timescale_version: timescale,
        tables,
        sequence_values: sequences,
    };
    let manifest = tokio::task::spawn_blocking(move || match (recipient, plaintext) {
        (Some(recipient), Some(plaintext)) => {
            seal_dump(&dir, manifest, plaintext, &recipient, &cancel)
        }
        _ => {
            let mut manifest = manifest;
            manifest.size_bytes = fs::metadata(&path)
                .map_err(|_| fail("BACKUP_READ_FAILED"))?
                .len();
            manifest.sha256 = checksum(&path)?;
            finalize_archive(&dir, &manifest, &cancel)?;
            Ok(manifest)
        }
    })
    .await
    .map_err(|_| fail("BACKUP_WORKER_FAILED"))??;
    Ok(manifest)
}
async fn enqueue(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    owner: Uuid,
    username: &str,
    key: Option<&str>,
    scheduled: bool,
) -> Result<Uuid, ApiError> {
    if let Some(key) = key && let Some(id)=sqlx::query_scalar("SELECT job_id FROM jobs WHERE owner_id=$1 AND job_type='backup' AND idempotency_key=$2").bind(owner).bind(key).fetch_optional(&mut **tx).await.map_err(|_|ApiError::storage())?{return Ok(id);}
    disk_budget(&directory()?)?;
    crate::monitoring::queue_capacity(tx, 1, !scheduled).await?;
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO jobs(job_id,job_role,job_type,source_kind,owner_id,owner_name,idempotency_key,payload_hash,status,timeout_seconds,tls_port) VALUES($1,'standalone','backup',$2,$3,$4,$5,'backup-v1','pending',20,443)").bind(id).bind(if scheduled{"scheduled"}else{"manual"}).bind(owner).bind(username).bind(key).execute(&mut **tx).await.map_err(|_|ApiError::storage())?;
    Ok(id)
}
async fn submit(
    State(state): State<AppState>,
    principal: Principal,
    headers: HeaderMap,
    axum::Extension(request_id): axum::Extension<String>,
    body: Bytes,
) -> Result<Response, ApiError> {
    principal.require_admin()?;
    if !enabled() {
        return Err(fail("BACKUPS_DISABLED"));
    }
    if !body.is_empty()
        && serde_json::from_slice::<Value>(&body).map_err(|_| ApiError::validation())? != json!({})
    {
        return Err(ApiError::validation());
    }
    let key = headers
        .get("idempotency-key")
        .map(|v| {
            v.to_str()
                .map(str::to_owned)
                .map_err(|_| ApiError::validation())
        })
        .transpose()?;
    if key
        .as_ref()
        .is_some_and(|s| s.is_empty() || s.len() > 128 || !s.bytes().all(|b| b.is_ascii_graphic()))
    {
        return Err(ApiError::validation());
    }
    let _rate =
        state
            .operations
            .admit(crate::rate_limit::Operation::Archive, principal.user_id, 1)?;
    let mut tx = state.pool.begin().await.map_err(|_| ApiError::storage())?;
    sqlx::query("SELECT revision FROM config_state WHERE singleton FOR UPDATE")
        .execute(&mut *tx)
        .await
        .map_err(|_| ApiError::storage())?;
    let id = enqueue(
        &mut tx,
        principal.user_id,
        &principal.username,
        key.as_deref(),
        false,
    )
    .await?;
    audit::record(
        &mut tx,
        &principal.username,
        "backup.submit",
        &id.to_string(),
        &json!({}),
    )
    .await?;
    let row = sqlx::query("SELECT status,submitted_at FROM jobs WHERE job_id=$1")
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(|_| ApiError::storage())?;
    tx.commit().await.map_err(|_| ApiError::storage())?;
    Ok((StatusCode::ACCEPTED,[("location",format!("/api/jobs/{id}"))],Json(json!({"job_id":id,"kind":"backup","status":row.get::<String,_>("status"),"submitted_at":row.get::<DateTime<Utc>,_>("submitted_at"),"status_url":format!("/api/jobs/{id}"),"request_id":request_id}))).into_response())
}
async fn list(
    State(state): State<AppState>,
    principal: Principal,
) -> Result<Json<Value>, ApiError> {
    principal.require_admin()?;
    let rows=sqlx::query("SELECT filename,manifest,created_at FROM backup_artifacts WHERE status='available' ORDER BY created_at DESC LIMIT 100").fetch_all(&state.pool).await.map_err(|_|ApiError::storage())?;
    let dir = directory().ok();
    let items:Vec<_>=rows.iter().map(|row|{
        let m:Value=row.get("manifest");let name:String=row.get("filename");
        let exists=dir.as_ref().and_then(|dir|file_path(dir,&name).ok()).and_then(|path|fs::symlink_metadata(path).ok()).is_some_and(|meta|meta.is_file()&&!meta.file_type().is_symlink());
        json!({"file":name,"size_bytes":m["size_bytes"],"sha256":m["sha256"],"created_at":row.get::<DateTime<Utc>,_>("created_at"),"status":"success","error":null,"exists":exists,"schema_version":m["schema_version"],"restore_mode":"offline-new-database-only"})
    }).collect();
    Ok(Json(json!({"backups":items,"limit":100})))
}
fn archive_present(dir: &Path, manifest: &Manifest) -> bool {
    file_path(dir, &manifest.filename)
        .ok()
        .and_then(|path| fs::symlink_metadata(path).ok())
        .is_some_and(|meta| meta.len() == manifest.size_bytes)
        && read_manifest(dir, &manifest.filename).is_ok_and(|sidecar| {
            sidecar.sha256 == manifest.sha256
                && sidecar.size_bytes == manifest.size_bytes
                && sidecar.created_at == manifest.created_at
        })
}

async fn latest_verified_archive(pool: &PgPool) -> Result<Option<DateTime<Utc>>, ApiError> {
    let manifests: Vec<Value> = sqlx::query_scalar(
        "SELECT manifest FROM backup_artifacts WHERE status='available'
         ORDER BY created_at DESC,filename DESC LIMIT 100",
    )
    .fetch_all(pool)
    .await
    .map_err(|_| ApiError::storage())?;
    tokio::task::spawn_blocking(move || {
        let dir = directory().ok()?;
        manifests
            .into_iter()
            .filter_map(|value| serde_json::from_value::<Manifest>(value).ok())
            .filter(|manifest| archive_present(&dir, manifest))
            .map(|manifest| manifest.created_at)
            .max()
    })
    .await
    .map_err(|_| fail("BACKUP_WORKER_FAILED"))
}

async fn status(
    State(state): State<AppState>,
    principal: Principal,
) -> Result<Json<Value>, ApiError> {
    principal.require_admin()?;
    state.configuration.initialize(&state.pool).await?;
    let cfg = state.configuration.snapshot().await;
    let last: DateTime<Utc> =
        sqlx::query_scalar("SELECT last_scheduled_at FROM backup_clock WHERE singleton")
            .fetch_one(&state.pool)
            .await
            .map_err(|_| ApiError::storage())?;
    let now = Utc::now();
    let active = enabled()
        && cfg.settings["auto_backup_enabled"]
            .as_bool()
            .unwrap_or(false);
    let last_backup: Option<DateTime<Utc>> =
        sqlx::query_scalar("SELECT max(at) FROM (SELECT created_at AS at FROM backup_artifacts WHERE status IN ('available','deleted') UNION ALL SELECT created_at FROM backup_log WHERE status='success') history")
            .fetch_one(&state.pool)
            .await
            .map_err(|_| ApiError::storage())?;
    let last_valid_at = latest_verified_archive(&state.pool).await?;
    let latest_status:Option<String>=sqlx::query_scalar("SELECT status FROM (SELECT status,COALESCE(finished_at,submitted_at) AS at FROM jobs WHERE job_type='backup' AND status IN ('completed','failed') UNION ALL SELECT CASE WHEN status='success' THEN 'completed' ELSE 'failed' END,created_at FROM backup_log WHERE status IN ('success','failed')) history ORDER BY at DESC,status DESC LIMIT 1").fetch_optional(&state.pool).await.map_err(|_|ApiError::storage())?;
    let last_error =
        (latest_status.as_deref() == Some("failed")).then_some("BACKUP_OPERATION_FAILED");
    Ok(Json(json!({
        "enabled":active,"deployment_enabled":enabled(),"mode":cfg.settings["auto_backup_schedule_mode"],
        "schedule_mode":cfg.settings["auto_backup_schedule_mode"],"timezone":cfg.settings["auto_backup_timezone"],
        "time":cfg.settings["auto_backup_time"],"interval_hours":cfg.settings["auto_backup_interval_hours"],
        "on_startup":cfg.settings["auto_backup_on_startup"],"keep_days":cfg.settings["backup_keep_days"],
        "last_scheduled_at":last,"next_run":if active {next_slot(&json!(cfg.settings),last,now)}else{None},
        "next_run_meaning":"earliest schedule eligibility; worker admission may delay execution",
        "last_backup":last_backup,"last_error":last_error,"last_error_present":last_error.is_some(),
        "last_valid_backup_at":last_valid_at,
        "last_valid_backup_age_seconds":last_valid_at.map(|at| (now-at).num_seconds().max(0)),
        "secondary_copy_configured":std::env::var_os("APPMON_BACKUP_COPY_DIR").is_some(),
        "running":state.backup_worker_running.load(std::sync::atomic::Ordering::Acquire),
        "restore_mode":"offline-new-database-only","max_upload_bytes":MAX_UPLOAD,"max_dump_bytes":MAX_DUMP,"directory_budget_bytes":MAX_DIRECTORY
    })))
}
async fn remove(
    State(state): State<AppState>,
    principal: Principal,
    ApiPath(filename): ApiPath<String>,
) -> Result<Json<Value>, ApiError> {
    principal.require_admin()?;
    let dir = directory()?;
    let path = file_path(&dir, &filename)?;
    let mut conn = state
        .pool
        .acquire()
        .await
        .map_err(|_| ApiError::storage())?;
    conn.close_on_drop();
    let locked: bool = sqlx::query_scalar("SELECT pg_try_advisory_lock(733707)")
        .fetch_one(&mut *conn)
        .await
        .map_err(|_| ApiError::storage())?;
    if !locked {
        return Err(ApiError::conflict(
            "BACKUP_BUSY",
            "Backup operation is running",
        ));
    }
    let result=async{let mut tx=conn.begin().await.map_err(|_|ApiError::storage())?;let exists:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM backup_artifacts WHERE filename=$1 AND status='available')").bind(&filename).fetch_one(&mut *tx).await.map_err(|_|ApiError::storage())?;if !exists{return Err(ApiError::not_found());}
 fs::remove_file(path).map_err(|_|ApiError::not_found())?;let _=fs::remove_file(dir.join(format!("{filename}.json")));sqlx::query("UPDATE backup_artifacts SET status='deleted' WHERE filename=$1").bind(&filename).execute(&mut *tx).await.map_err(|_|ApiError::storage())?;audit::record(&mut tx,&principal.username,"backup.delete",&filename,&json!({})).await?;tx.commit().await.map_err(|_|ApiError::storage())?;Ok(Json(json!({"deleted":filename}))) }.await;
    let _ = sqlx::query("SELECT pg_advisory_unlock(733707)")
        .execute(&mut *conn)
        .await;
    result
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Upload {
    manifest: Manifest,
    content_base64: String,
}
async fn upload(
    State(state): State<AppState>,
    principal: Principal,
    request: axum::extract::Request,
) -> Result<Json<Value>, ApiError> {
    principal.require_admin()?;
    if !enabled() {
        return Err(fail("BACKUPS_DISABLED"));
    }
    let _rate =
        state
            .operations
            .admit(crate::rate_limit::Operation::Archive, principal.user_id, 1)?;
    let body = crate::rate_limit::archive_body(request).await?;
    let input: Upload = serde_json::from_slice(&body).map_err(|_| ApiError::validation())?;
    if input.manifest.size_bytes > MAX_UPLOAD
        || input.content_base64.len() > MAX_UPLOAD as usize * 4 / 3 + 4
    {
        return Err(ApiError::validation());
    }
    let bytes = STANDARD
        .decode(input.content_base64)
        .map_err(|_| ApiError::validation())?;
    if bytes.len() as u64 > MAX_UPLOAD {
        return Err(ApiError::validation());
    }
    let dir = directory()?;
    disk_budget(&dir)?;
    let configured_recipient = recipient()?;
    let manifest = input.manifest;
    validate_manifest(&manifest)?;
    if manifest.format != PLAIN_FORMAT {
        return Err(ApiError::conflict(
            "BACKUP_ENCRYPTED_OFFLINE_ONLY",
            "Use maintenance to verify and restore encrypted archives",
        ));
    }
    if bytes.len() as u64 != manifest.size_bytes
        || format!("{:x}", Sha256::digest(&bytes)) != manifest.sha256
    {
        return Err(ApiError::conflict(
            "BACKUP_CHECKSUM_MISMATCH",
            "Backup checksum or size differs",
        ));
    }
    let cancel = state.cancel.child_token();
    let _cancel_on_drop = cancel.clone().drop_guard();
    let manifest = tokio::task::spawn_blocking(move || {
        if let Some(recipient) = configured_recipient {
            let mut plaintext = anonymous_dump(&dir)?;
            plaintext
                .write_all(&bytes)
                .map_err(|_| fail("BACKUP_WRITE_FAILED"))?;
            seal_dump(&dir, manifest, plaintext, &recipient, &cancel)
        } else {
            let path = file_path(&dir, &manifest.filename)?;
            let mut file = secure_file(&path)?;
            if file.write_all(&bytes).is_err() {
                let _ = fs::remove_file(path);
                return Err(fail("BACKUP_WRITE_FAILED"));
            }
            finalize_archive(&dir, &manifest, &cancel)?;
            Ok(manifest)
        }
    })
    .await
    .map_err(|_| fail("BACKUP_WORKER_FAILED"))??;
    let mut tx = state.pool.begin().await.map_err(|_| ApiError::storage())?;
    sqlx::query("INSERT INTO backup_artifacts(filename,manifest) VALUES($1,$2)")
        .bind(&manifest.filename)
        .bind(json!(manifest))
        .execute(&mut *tx)
        .await
        .map_err(|_| ApiError::storage())?;
    audit::record(
        &mut tx,
        &principal.username,
        "backup.upload",
        &manifest.filename,
        &json!({"sha256":manifest.sha256}),
    )
    .await?;
    tx.commit().await.map_err(|_| ApiError::storage())?;
    Ok(Json(
        json!({"file":manifest.filename,"validated":true,"restore_mode":"offline-new-database-only"}),
    ))
}
async fn restore_http(
    principal: Principal,
    ApiPath(_filename): ApiPath<String>,
) -> Result<Json<Value>, ApiError> {
    principal.require_admin()?;
    Err(ApiError::conflict(
        "MAINTENANCE_REQUIRED",
        "Restore requires offline maintenance CLI into a new database",
    ))
}
async fn upload_limit(request: axum::extract::Request, next: axum::middleware::Next) -> Response {
    static LIMIT: std::sync::OnceLock<tokio::sync::Semaphore> = std::sync::OnceLock::new();
    let Ok(_permit) = LIMIT
        .get_or_init(|| tokio::sync::Semaphore::new(1))
        .try_acquire()
    else {
        return ApiError::new(
            StatusCode::TOO_MANY_REQUESTS,
            "BACKUP_UPLOAD_BUSY",
            "A backup upload is already in progress",
        )
        .into_response();
    };
    match tokio::time::timeout(Duration::from_secs(30), next.run(request)).await {
        Ok(response) => response,
        Err(_) => fail("BACKUP_UPLOAD_TIMEOUT").into_response(),
    }
}
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/backup", get(list).post(submit))
        .route("/backup/status", get(status))
        .route("/backup/{filename}", delete(remove))
        .route("/backup/restore/{filename}", post(restore_http))
        .route(
            "/backup/upload",
            post(upload)
                .layer(DefaultBodyLimit::max(70 * 1024 * 1024))
                .layer(axum::middleware::from_fn(upload_limit)),
        )
}
pub async fn job_status(
    pool: &PgPool,
    principal: &Principal,
    id: Uuid,
    request_id: &str,
) -> Result<Option<Value>, ApiError> {
    let row=sqlx::query("SELECT owner_id,status,submitted_at,finished_at,error_code,result FROM jobs WHERE job_id=$1 AND job_type='backup'").bind(id).fetch_optional(pool).await.map_err(|_|ApiError::storage())?;
    let Some(r) = row else { return Ok(None) };
    if principal.role != "admin" && r.get::<Uuid, _>("owner_id") != principal.user_id {
        return Err(ApiError::not_found());
    }
    Ok(Some(
        json!({"job_id":id,"kind":"backup","status":r.get::<String,_>("status"),"submitted_at":r.get::<DateTime<Utc>,_>("submitted_at"),"finished_at":r.get::<Option<DateTime<Utc>>,_>("finished_at"),"error_code":r.get::<Option<String>,_>("error_code"),"result":r.get::<Option<Value>,_>("result"),"request_id":request_id}),
    ))
}
fn due(settings: &Value, last: DateTime<Utc>, now: DateTime<Utc>) -> bool {
    if !settings["auto_backup_enabled"].as_bool().unwrap_or(false) {
        return false;
    }
    if settings["auto_backup_schedule_mode"] == "daily" {
        let zone = settings["auto_backup_timezone"]
            .as_str()
            .and_then(|v| v.parse::<chrono_tz::Tz>().ok())
            .unwrap_or(chrono_tz::Asia::Jakarta);
        let local = now.with_timezone(&zone);
        let time = settings["auto_backup_time"].as_str().unwrap_or("02:00");
        let Some((h, m)) = time
            .split_once(':')
            .and_then(|(h, m)| Some((h.parse::<u32>().ok()?, m.parse::<u32>().ok()?)))
        else {
            return false;
        };
        let Some(naive) = local.date_naive().and_hms_opt(h, m, 0) else {
            return false;
        };
        let Some(target) = zone.from_local_datetime(&naive).earliest() else {
            return false;
        };
        now >= target.with_timezone(&Utc) && last < target.with_timezone(&Utc)
    } else {
        now.signed_duration_since(last)
            >= chrono::Duration::hours(
                settings["auto_backup_interval_hours"]
                    .as_i64()
                    .unwrap_or(24),
            )
    }
}
fn next_slot(settings: &Value, last: DateTime<Utc>, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
    if due(settings, last, now) {
        return Some(now);
    }
    if settings["auto_backup_schedule_mode"] == "daily" {
        let zone = settings["auto_backup_timezone"]
            .as_str()?
            .parse::<chrono_tz::Tz>()
            .ok()?;
        let (h, m) = settings["auto_backup_time"].as_str()?.split_once(':')?;
        let (h, m) = (h.parse::<u32>().ok()?, m.parse::<u32>().ok()?);
        let mut date = now.with_timezone(&zone).date_naive();
        for _ in 0..4 {
            if let Some(local) = date
                .and_hms_opt(h, m, 0)
                .and_then(|naive| zone.from_local_datetime(&naive).earliest())
            {
                let candidate = local.with_timezone(&Utc);
                if candidate > now && candidate > last {
                    return Some(candidate);
                }
            }
            date = date.succ_opt()?;
        }
        None
    } else {
        Some(
            (last
                + chrono::Duration::hours(
                    settings["auto_backup_interval_hours"]
                        .as_i64()
                        .unwrap_or(24),
                ))
            .max(now),
        )
    }
}
async fn schedule(state: &AppState, startup: bool) -> Result<(), ApiError> {
    state.configuration.initialize(&state.pool).await?;
    let settings = &state.configuration.snapshot().await.settings;
    let mut tx = state.pool.begin().await.map_err(|_| ApiError::storage())?;
    sqlx::query("SELECT revision FROM config_state WHERE singleton FOR UPDATE")
        .execute(&mut *tx)
        .await
        .map_err(|_| ApiError::storage())?;
    let last: DateTime<Utc> =
        sqlx::query_scalar("SELECT last_scheduled_at FROM backup_clock WHERE singleton FOR UPDATE")
            .fetch_one(&mut *tx)
            .await
            .map_err(|_| ApiError::storage())?;
    if due(&Value::Object(settings.clone()), last, Utc::now())
        || (startup
            && settings["auto_backup_enabled"].as_bool() == Some(true)
            && settings["auto_backup_on_startup"].as_bool() == Some(true))
    {
        let outstanding:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM jobs WHERE job_type='backup' AND status IN ('pending','running'))").fetch_one(&mut *tx).await.map_err(|_|ApiError::storage())?;
        if !outstanding {
            enqueue(&mut tx, Uuid::nil(), "backup-scheduler", None, true).await?;
            sqlx::query(
                "UPDATE backup_clock SET last_scheduled_at=clock_timestamp() WHERE singleton",
            )
            .execute(&mut *tx)
            .await
            .map_err(|_| ApiError::storage())?;
        }
    }
    tx.commit().await.map_err(|_| ApiError::storage())
}
async fn prune_candidates(pool: &PgPool, keep: i32) -> Result<Vec<String>, ApiError> {
    sqlx::query_scalar("SELECT filename FROM backup_artifacts WHERE status='available' AND created_at<clock_timestamp()-make_interval(days=>$1) AND filename<>(SELECT filename FROM backup_artifacts WHERE status='available' ORDER BY created_at DESC,filename DESC LIMIT 1) ORDER BY created_at,filename LIMIT 100")
        .bind(keep).fetch_all(pool).await.map_err(|_| ApiError::storage())
}
fn require_checkpoint(dir: &Path, name: &str) -> Result<(), ApiError> {
    let missing = || fail("BACKUP_CHECKPOINT_UNAVAILABLE");
    let path = file_path(dir, name).map_err(|_| missing())?;
    let metadata = fs::symlink_metadata(path).map_err(|_| missing())?;
    if !metadata.is_file() || metadata.file_type().is_symlink() || metadata.len() == 0 {
        return Err(missing());
    }
    Ok(())
}
async fn prune(state: &AppState) -> Result<(), ApiError> {
    let keep = state.configuration.snapshot().await.settings["backup_keep_days"]
        .as_i64()
        .unwrap_or(0);
    if keep <= 0 {
        return Ok(());
    }
    let dir = directory()?;
    let rows = prune_candidates(&state.pool, keep as i32).await?;
    if rows.is_empty() {
        return Ok(());
    }
    let checkpoint: Value = sqlx::query_scalar(
        "SELECT manifest FROM backup_artifacts WHERE status='available'
         ORDER BY created_at DESC,filename DESC LIMIT 1",
    )
    .fetch_one(&state.pool)
    .await
    .map_err(|_| ApiError::storage())?;
    let checkpoint: Manifest =
        serde_json::from_value(checkpoint).map_err(|_| fail("BACKUP_CHECKPOINT_UNAVAILABLE"))?;
    let workdir = dir.clone();
    tokio::task::spawn_blocking(move || {
        require_checkpoint(&workdir, &checkpoint.filename)?;
        if !archive_present(&workdir, &checkpoint) {
            return Err(fail("BACKUP_CHECKPOINT_UNAVAILABLE"));
        }
        check_archive_bytes(&workdir, &checkpoint)?;
        if let Some(copy) = secondary_directory(&workdir)? {
            if !archive_present(&copy, &checkpoint) {
                return Err(fail("BACKUP_COPY_CHECKPOINT_UNAVAILABLE"));
            }
            check_archive_bytes(&copy, &checkpoint)?;
        }
        Ok(())
    })
    .await
    .map_err(|_| fail("BACKUP_WORKER_FAILED"))??;
    for name in rows {
        let path = file_path(&dir, &name)?;
        if fs::remove_file(path).is_ok() {
            let _ = fs::remove_file(dir.join(format!("{name}.json")));
            sqlx::query("UPDATE backup_artifacts SET status='deleted' WHERE filename=$1")
                .bind(name)
                .execute(&state.pool)
                .await
                .map_err(|_| ApiError::storage())?;
        }
    }
    Ok(())
}
async fn claim_job(connection: &mut sqlx::PgConnection) -> Result<Option<(Uuid, i64)>, ApiError> {
    let row=sqlx::query("UPDATE jobs SET status='running',started_at=COALESCE(started_at,clock_timestamp()),lease_owner=gen_random_uuid(),lease_token=COALESCE(lease_token,0)+1,lease_until=clock_timestamp()+interval '30 minutes' WHERE job_id=(SELECT job_id FROM jobs WHERE job_type='backup' AND (status='pending' OR (status='running' AND lease_until<clock_timestamp())) ORDER BY submitted_at FOR UPDATE SKIP LOCKED LIMIT 1) RETURNING job_id,lease_token").fetch_optional(connection).await.map_err(|_|ApiError::storage())?;
    row.map(|r| {
        Ok((
            r.try_get("job_id").map_err(|_| ApiError::storage())?,
            r.try_get("lease_token").map_err(|_| ApiError::storage())?,
        ))
    })
    .transpose()
}
async fn finish_job(
    connection: &mut sqlx::PgConnection,
    id: Uuid,
    fence: i64,
    outcome: Result<Value, &'static str>,
) -> Result<bool, ApiError> {
    let (status, result, error) = match outcome {
        Ok(value) => ("completed", Some(value), None),
        Err(code) => ("failed", None, Some(code)),
    };
    let updated=sqlx::query("UPDATE jobs SET status=$3,finished_at=clock_timestamp(),result=$4,error_code=$5,lease_until=NULL,lease_owner=NULL WHERE job_id=$1 AND lease_token=$2 AND status='running' AND lease_until>clock_timestamp()").bind(id).bind(fence).bind(status).bind(result).bind(error).execute(connection).await.map_err(|_|ApiError::storage())?;
    Ok(updated.rows_affected() == 1)
}
async fn enqueue_failure(
    conn: &mut sqlx::PgConnection,
    event_key: &str,
    stage: &str,
    code: &'static str,
) -> Result<(), ApiError> {
    let payload = format!("Backup AppMon gagal ({stage}): {code}. Periksa status backup.",);
    sqlx::query(
        "INSERT INTO alert_outbox(event_id,event_key,domain,payload,severity,event_type,status,next_attempt_at)
         VALUES($1,$2,'appmon-backup',$3,'critical','backup_failure','pending',clock_timestamp())
         ON CONFLICT(event_key) WHERE event_key IS NOT NULL DO NOTHING",
    ).bind(Uuid::new_v4()).bind(event_key).bind(payload).execute(conn)
        .await.map_err(|_| ApiError::storage())?;
    Ok(())
}

async fn process_next(state: &AppState) -> Result<(), ApiError> {
    let mut conn = state
        .pool
        .acquire()
        .await
        .map_err(|_| ApiError::storage())?;
    conn.close_on_drop();
    let locked: bool = sqlx::query_scalar("SELECT pg_try_advisory_lock(733707)")
        .fetch_one(&mut *conn)
        .await
        .map_err(|_| ApiError::storage())?;
    if !locked {
        return Ok(());
    }
    let result=async{
 let Some((id,fence))=claim_job(&mut conn).await? else{return Ok(())};
 match create(&state.pool,id,state.cancel.clone()).await{
 Ok(manifest)=>{
  let mut tx=conn.begin().await.map_err(|_|ApiError::storage())?;
  sqlx::query("INSERT INTO backup_artifacts(filename,manifest,job_id) VALUES($1,$2,$3)").bind(&manifest.filename).bind(json!(manifest)).bind(id).execute(&mut *tx).await.map_err(|_|ApiError::storage())?;
  if !finish_job(&mut tx,id,fence,Ok(json!({"file":manifest.filename,"size_bytes":manifest.size_bytes,"sha256":manifest.sha256}))).await?{return Err(ApiError::conflict("BACKUP_LEASE_LOST","Backup result lease is no longer current"));}
  tx.commit().await.map_err(|_|ApiError::storage())?;prune(state).await?;
 }
 Err(error)=>{
    let mut tx = conn.begin().await.map_err(|_| ApiError::storage())?;
    if finish_job(&mut tx,id,fence,Err(error.code)).await? {
        enqueue_failure(&mut tx, &format!("backup:job:{id}"), "arsip", error.code).await?;
    }
    tx.commit().await.map_err(|_| ApiError::storage())?;
 }
 }Ok(())}.await;
    let _ = sqlx::query("SELECT pg_advisory_unlock(733707)")
        .execute(&mut *conn)
        .await;
    result
}
pub async fn run(state: AppState) {
    if !enabled() {
        return;
    }
    run_enabled(state).await;
}
async fn run_enabled(state: AppState) {
    struct WorkerRunning(std::sync::Arc<std::sync::atomic::AtomicBool>);
    impl Drop for WorkerRunning {
        fn drop(&mut self) {
            self.0.store(false, std::sync::atomic::Ordering::Release);
        }
    }
    state
        .backup_worker_running
        .store(true, std::sync::atomic::Ordering::Release);
    let _running = WorkerRunning(state.backup_worker_running.clone());
    let mut startup = true;
    loop {
        if state.cancel.is_cancelled() {
            break;
        }
        let operation = async {
            schedule(&state, startup).await?;
            process_next(&state).await
        };
        let result = tokio::select! { _=state.cancel.cancelled()=>break, result=operation=>result };
        if let Err(error) = result {
            tracing::warn!(code = error.code, "backup deferred");
            let bucket = Utc::now().timestamp().div_euclid(3600);
            if let Ok(mut conn) = state.pool.acquire().await {
                let _ = enqueue_failure(
                    &mut conn,
                    &format!("backup:worker:{}:{bucket}", error.code),
                    "worker",
                    error.code,
                )
                .await;
            }
        }
        startup = false;
        tokio::select! {_=state.cancel.cancelled()=>break,_=tokio::time::sleep(Duration::from_secs(5))=>{}}
    }
}
fn read_manifest(dir: &Path, name: &str) -> Result<Manifest, ApiError> {
    file_path(dir, name)?;
    let path = dir.join(format!("{name}.json"));
    let meta = fs::symlink_metadata(&path).map_err(|_| ApiError::not_found())?;
    if !meta.is_file() || meta.file_type().is_symlink() || meta.len() > 65536 {
        return Err(ApiError::validation());
    }
    let bytes = fs::read(path).map_err(|_| fail("BACKUP_READ_FAILED"))?;
    let m: Manifest = serde_json::from_slice(&bytes).map_err(|_| ApiError::validation())?;
    if m.filename != name {
        return Err(ApiError::validation());
    }
    Ok(m)
}
async fn verify_serial_safety(pool: &PgPool) -> Result<(), ApiError> {
    let columns:Vec<(String,String,String)>=sqlx::query_as("SELECT c.table_name::text,c.column_name::text,pg_get_serial_sequence(format('%I.%I',c.table_schema,c.table_name),c.column_name)::text FROM information_schema.columns c WHERE c.table_schema='public' AND pg_get_serial_sequence(format('%I.%I',c.table_schema,c.table_name),c.column_name) IS NOT NULL").fetch_all(pool).await.map_err(|_|ApiError::storage())?;
    for (table, column, sequence) in columns {
        let maximum: Option<i64> = sqlx::query_scalar(&format!(
            "SELECT max(\"{}\")::bigint FROM public.\"{}\"",
            column.replace('"', "\"\""),
            table.replace('"', "\"\"")
        ))
        .fetch_one(pool)
        .await
        .map_err(|_| ApiError::storage())?;
        if let Some(maximum) = maximum {
            let quoted = sequence
                .split('.')
                .map(|name| format!("\"{}\"", name.replace('"', "\"\"")))
                .collect::<Vec<_>>()
                .join(".");
            let (last, called): (i64, bool) =
                sqlx::query_as(&format!("SELECT last_value,is_called FROM {quoted}"))
                    .fetch_one(pool)
                    .await
                    .map_err(|_| ApiError::storage())?;
            let (increment, cycle): (i64, bool) = sqlx::query_as(
                "SELECT seqincrement,seqcycle FROM pg_sequence WHERE seqrelid=$1::regclass",
            )
            .bind(&sequence)
            .fetch_one(pool)
            .await
            .map_err(|_| ApiError::storage())?;
            // A freshly restarted sequence has no pg_sequence_last_value yet, but its next value is known.
            let next = if called {
                last.checked_add(increment)
            } else {
                Some(last)
            };
            if cycle || increment <= 0 || next.is_none_or(|value| value <= maximum) {
                return Err(ApiError::conflict(
                    "RESTORE_SEQUENCE_BEHIND_DATA",
                    "Restored sequence could duplicate a stored key",
                ));
            }
        }
    }
    Ok(())
}
fn valid_restore_target(new_db: &str) -> bool {
    new_db.starts_with("appmon_restore_")
        && new_db.len() <= 63
        && new_db
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

async fn restore_new(
    pool: &PgPool,
    dir: &Path,
    manifest: &Manifest,
    new_db: &str,
    attempt_id: Uuid,
) -> Result<Value, ApiError> {
    if std::env::var("APPMON_MAINTENANCE").as_deref() != Ok("1") || !valid_restore_target(new_db) {
        return Err(ApiError::validation());
    }
    let configured =
        std::env::var("DATABASE_URL").map_err(|_| fail("BACKUP_DATABASE_NOT_CONFIGURED"))?;
    let raw = crate::netwatch_restore::selected_database_url(&configured)
        .map_err(|_| fail("BACKUP_DATABASE_NOT_CONFIGURED"))?;
    let recovery = crate::database::role_url("APPMON_RECOVERY_DATABASE_URL_FILE")
        .map_err(|_| fail("RESTORE_SETTINGS_INVALID"))?;
    if crate::database::separated_recovery() && recovery.is_none() {
        return Err(fail("RESTORE_RECOVERY_ROLE_REQUIRED"));
    }
    let separated = recovery.is_some();
    let restore_url = recovery.as_deref().unwrap_or(&raw);
    let mut source = Connection::parse(restore_url)?;
    if source.database == new_db {
        return Err(ApiError::validation());
    }
    let workdir = dir.to_owned();
    let checked = manifest.clone();
    let archive = tokio::task::spawn_blocking(move || verify_file(&workdir, &checked))
        .await
        .map_err(|_| fail("BACKUP_WORKER_FAILED"))??;
    let exists: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM pg_database WHERE datname=$1)")
            .bind(new_db)
            .fetch_one(pool)
            .await
            .map_err(|_| ApiError::storage())?;
    if exists {
        return Err(ApiError::conflict(
            "RESTORE_TARGET_EXISTS",
            "Restore destination must be a new database",
        ));
    }
    let recovery_pool = match &recovery {
        Some(url) => sqlx::postgres::PgPoolOptions::new()
            .max_connections(1)
            .connect(url)
            .await
            .map_err(ApiError::storage_from)?,
        None => pool.clone(),
    };
    if separated {
        crate::database::create_staging(&recovery_pool, new_db, true).await?;
    } else {
        let mut maintenance = recovery_pool
            .acquire()
            .await
            .map_err(|_| ApiError::storage())?;
        // CREATE DATABASE can wait for checkpoint IO; never return these timeouts to the request pool.
        maintenance.close_on_drop();
        sqlx::query("SET statement_timeout='600s'")
            .execute(&mut *maintenance)
            .await
            .map_err(ApiError::storage_from)?;
        sqlx::query(&format!("CREATE DATABASE \"{new_db}\" TEMPLATE template0"))
            .execute(&mut *maintenance)
            .await
            .map_err(ApiError::storage_from)?;
    }
    let mut url = url::Url::parse(restore_url).map_err(|_| ApiError::validation())?;
    url.set_path(new_db);
    let mut target = crate::database::restore_destination(url.as_str(), separated)
        .await
        .map_err(ApiError::storage_from)?;
    let operation = async {
        if manifest.timescale_version.is_some() {
            sqlx::query("CREATE EXTENSION IF NOT EXISTS timescaledb")
                .execute(&target)
                .await
                .map_err(|_| ApiError::storage())?;
            let actual: String = sqlx::query_scalar(
                "SELECT extversion::text FROM pg_extension WHERE extname='timescaledb'"
            ).fetch_one(&target).await.map_err(|_| ApiError::storage())?;
            if Some(actual) != manifest.timescale_version {
                return Err(ApiError::conflict(
                    "RESTORE_EXTENSION_VERSION",
                    "Restore requires matching TimescaleDB version"
                ));
            }
            crate::database::set_restoring(&target, true, separated)
                .await
                .map_err(ApiError::storage_from)?;
        }
        source.database = new_db.into();
        let mut command = source.command("pg_restore");
        command.args(["--dbname", new_db, "--exit-on-error", "--no-owner", "--no-privileges"]);
        if separated {
            command.args(["--role", "appmon_migrator", "--no-comments"]);
        }
        let input = archive.attach(&mut command)?;
        let workdir = dir.to_owned();
        tokio::task::spawn_blocking(
            move || process_io(command, &workdir, input, None, TIMEOUT, &CancellationToken::new())
        ).await.map_err(|_| fail("BACKUP_WORKER_FAILED"))??;

        if manifest.timescale_version.is_some() {
            target = crate::database::finish_restore(&target, separated)
                .await
                .map_err(ApiError::storage_from)?;
        }
 let mut tx=target.begin().await.map_err(|_|ApiError::storage())?;sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY").execute(&mut *tx).await.map_err(|_|ApiError::storage())?;sqlx::query("SET LOCAL statement_timeout='600s'").execute(&mut *tx).await.map_err(|_|ApiError::storage())?;
 let actual=proof(&mut tx).await?;let sequences=sequence_values(&mut tx).await?;let schema:i64=sqlx::query_scalar("SELECT max(version) FROM _sqlx_migrations WHERE success").fetch_one(&mut *tx).await.map_err(|_|ApiError::storage())?;
 if actual!=manifest.tables||schema!=manifest.schema_version{return Err(ApiError::conflict("RESTORE_INTEGRITY_MISMATCH","Restored table count/checksum/schema differs"));}
 for (name,expected) in &manifest.sequence_values{if expected.is_some_and(|n|sequences.get(name).and_then(|v|*v).is_none_or(|actual|actual<n)){return Err(ApiError::conflict("RESTORE_SEQUENCE_MISMATCH","Restored sequence is behind source"));}}
 tx.commit().await.map_err(|_|ApiError::storage())?;
 verify_serial_safety(&target).await?;
 // Restored queues are held until an operator reconciles the cutover boundary.
 let mut reconcile=target.begin().await.map_err(|_|ApiError::storage())?;
 // A snapshot can contain credentials that were consumed or revoked after it was taken.
 if schema >= 16 {
     // Keep enrolled accounts locked until the operator provisions a fresh seed.
     sqlx::query("DELETE FROM admin_mfa_recovery_codes").execute(&mut *reconcile).await.map_err(|_|ApiError::storage())?;
     sqlx::query("UPDATE admin_mfa SET enrolled_at=NULL,setup_expires_at=now(),last_step=NULL").execute(&mut *reconcile).await.map_err(|_|ApiError::storage())?;
 }
 if schema >= 17 {
     sqlx::query("UPDATE auth_sessions SET revoked_at=now() WHERE revoked_at IS NULL AND expires_at>now()").execute(&mut *reconcile).await.map_err(|_|ApiError::storage())?;
 }
 sqlx::query("UPDATE users SET auth_revision=auth_revision+1").execute(&mut *reconcile).await.map_err(|_|ApiError::storage())?;
 sqlx::query("UPDATE alert_outbox SET import_hold=true WHERE status='pending'").execute(&mut *reconcile).await.map_err(|_|ApiError::storage())?;
 sqlx::query("UPDATE jobs SET status='cancelled',error_code='RESTORE_RECONCILIATION_REQUIRED',finished_at=clock_timestamp(),lease_owner=NULL,lease_until=NULL WHERE status IN ('pending','running')").execute(&mut *reconcile).await.map_err(|_|ApiError::storage())?;
 audit::record(&mut reconcile,"maintenance-cli","backup.restore_verified",new_db,&json!({"outcome":"succeeded","attempt_id":attempt_id,"sha256":manifest.sha256,"schema_version":schema,"changed":{"outbox_held":true,"pending_jobs_cancelled":true,"admin_mfa_reenrollment_required":true}})).await?;
 reconcile.commit().await.map_err(|_|ApiError::storage())?;
 Ok(json!({"restored_database":new_db,"verified_tables":actual.len(),"table_counts_and_checksums_match":true,"sequences_verified":true,"schema_version":schema,"pending_outbox_held":true,"pending_jobs_cancelled":true,"active_database_untouched":true,"restore_audited":true,"attempt_id":attempt_id,"admin_mfa_reenrollment_required":true}))
 }.await;
    if separated && operation.is_ok() {
        if manifest.schema_version
            != crate::database::MIGRATOR
                .iter()
                .map(|entry| entry.version)
                .max()
                .unwrap_or_default()
        {
            crate::database::MIGRATOR
                .run(&target)
                .await
                .map_err(|_| fail("RESTORE_MIGRATION_FAILED"))?;
        }
        crate::database::grant_runtime(&target)
            .await
            .map_err(ApiError::storage_from)?;
        crate::database::seal_destination(&target)
            .await
            .map_err(ApiError::storage_from)?;
    }
    target.close().await;
    // Failed destinations remain separate for investigation; never promoted or reused.
    operation
}
pub async fn cli(args: &[String]) -> Result<bool, &'static str> {
    if !args
        .first()
        .is_some_and(|a| ["backup-create", "backup-verify", "backup-restore"].contains(&a.as_str()))
    {
        return Ok(false);
    }
    let dir = directory().map_err(|e| e.code)?;
    match args.first().map(String::as_str) {
        Some("backup-verify") if args.len() == 2 => {
            let manifest = read_manifest(&dir, &args[1]).map_err(|e| e.code)?;
            verify_file(&dir, &manifest).map_err(|e| e.code)?;
            println!(
                "{}",
                json!({"valid":true,"file":manifest.filename,"sha256":manifest.sha256,"schema_version":manifest.schema_version,"restore_performed":false})
            );
        }
        Some("backup-create") if args.len() == 1 => {
            let settings = crate::config::Settings::load()?;
            let pool = crate::database::pool(&settings);
            let mut slot = pool
                .acquire()
                .await
                .map_err(|_| "BACKUP_STORAGE_UNAVAILABLE")?;
            slot.close_on_drop();
            let available: bool = sqlx::query_scalar("SELECT pg_try_advisory_lock(733707)")
                .fetch_one(&mut *slot)
                .await
                .map_err(|_| "BACKUP_STORAGE_UNAVAILABLE")?;
            if !available {
                return Err("BACKUP_BUSY");
            }
            let manifest = create(&pool, Uuid::new_v4(), CancellationToken::new())
                .await
                .map_err(|e| e.code)?;
            sqlx::query("INSERT INTO backup_artifacts(filename,manifest) VALUES($1,$2)")
                .bind(&manifest.filename)
                .bind(json!(manifest))
                .execute(&pool)
                .await
                .map_err(|_| "BACKUP_REGISTER_FAILED")?;
            println!(
                "{}",
                json!({"file":manifest.filename,"sha256":manifest.sha256,"size_bytes":manifest.size_bytes})
            );
            drop(slot);
            pool.close().await;
        }
        Some("backup-restore") if args.len() == 4 && args[3] == "--trusted-archive" => {
            let settings = crate::config::Settings::load()?;
            let pool = crate::database::pool(&settings);
            let attempt_id = Uuid::new_v4();
            let target = if valid_restore_target(&args[2]) {
                &args[2]
            } else {
                "restore-destination"
            };
            audit::standalone(
                &pool,
                "maintenance-cli",
                "backup.restore",
                target,
                &json!({"outcome":"started","attempt_id":attempt_id}),
            )
            .await
            .map_err(|error| error.code)?;
            let result = async {
                let manifest = read_manifest(&dir, &args[1])?;
                restore_new(&pool, &dir, &manifest, &args[2], attempt_id).await
            }
            .await;
            let details = match &result {
                Ok(report) => json!({"outcome":"succeeded","attempt_id":attempt_id,
                    "changed":{"restored_database":report["restored_database"],"activated":false,
                        "verified_tables":report["verified_tables"]}}),
                Err(error) => {
                    json!({"outcome":"failed","attempt_id":attempt_id,"error_code":error.code})
                }
            };
            audit::best_effort(&pool, "maintenance-cli", "backup.restore", target, &details).await;
            pool.close().await;
            println!("{}", result.map_err(|error| error.code)?);
        }
        _ => {
            return Err(
                "usage: backup-create | backup-verify <filename> | backup-restore <filename> <appmon_restore_new_name> --trusted-archive (APPMON_MAINTENANCE=1 required)",
            );
        }
    }
    Ok(true)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    #[ignore = "requires isolated phase3_ PostgreSQL database"]
    async fn nullable_fence_claim_recovery_and_stale_ack_use_worker_helpers() {
        let url = std::env::var("TEST_DATABASE_URL").unwrap();
        assert!(
            url::Url::parse(&url)
                .unwrap()
                .path()
                .starts_with("/phase3_")
        );
        let pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(2)
            .connect(&url)
            .await
            .unwrap();
        let mut connection = pool.acquire().await.unwrap();
        connection.close_on_drop();
        let schema = format!("backup_claim_{}", Uuid::new_v4().simple());
        sqlx::query(&format!("CREATE SCHEMA {schema}"))
            .execute(&mut *connection)
            .await
            .unwrap();
        sqlx::query("SELECT set_config('search_path',$1,false)")
            .bind(&schema)
            .execute(&mut *connection)
            .await
            .unwrap();
        sqlx::query("CREATE TABLE jobs(job_id uuid PRIMARY KEY,job_type text,status text,submitted_at timestamptz DEFAULT clock_timestamp(),started_at timestamptz,finished_at timestamptz,lease_owner uuid,lease_token bigint,lease_until timestamptz,result jsonb,error_code text)").execute(&mut *connection).await.unwrap();
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO jobs(job_id,job_type,status) VALUES($1,'backup','pending')")
            .bind(id)
            .execute(&mut *connection)
            .await
            .unwrap();
        assert_eq!(claim_job(&mut connection).await.unwrap(), Some((id, 1)));
        assert_eq!(claim_job(&mut connection).await.unwrap(), None);
        sqlx::query(
            "UPDATE jobs SET lease_until=clock_timestamp()-interval '1 second' WHERE job_id=$1",
        )
        .bind(id)
        .execute(&mut *connection)
        .await
        .unwrap();
        assert!(
            !finish_job(&mut connection, id, 1, Ok(json!({"stale":true})))
                .await
                .unwrap()
        );
        assert_eq!(claim_job(&mut connection).await.unwrap(), Some((id, 2)));
        assert!(
            !finish_job(&mut connection, id, 1, Err("OLD_OWNER"))
                .await
                .unwrap()
        );
        assert!(
            finish_job(
                &mut connection,
                id,
                2,
                Ok(json!({"file":"appmon-current.dump"}))
            )
            .await
            .unwrap()
        );
        assert!(
            !finish_job(&mut connection, id, 2, Err("DUPLICATE_ACK"))
                .await
                .unwrap()
        );
        let (status, result, error): (String, Value, Option<String>) =
            sqlx::query_as("SELECT status,result,error_code FROM jobs WHERE job_id=$1")
                .bind(id)
                .fetch_one(&mut *connection)
                .await
                .unwrap();
        assert_eq!(status, "completed");
        assert_eq!(result, json!({"file":"appmon-current.dump"}));
        assert_eq!(error, None);
        sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
            .execute(&mut *connection)
            .await
            .unwrap();
        drop(connection);
        pool.close().await;
    }
    #[test]
    fn subprocess_timeout_and_cancel_kill_child_without_waiting_for_completion() {
        let dir = std::env::temp_dir().join(format!("backup-process-{}", Uuid::new_v4()));
        fs::create_dir(&dir).unwrap();
        for cancelled in [false, true] {
            let token = CancellationToken::new();
            if cancelled {
                token.cancel();
            }
            let mut command = Command::new("/bin/sleep");
            command.arg("3");
            let start = Instant::now();
            assert_eq!(
                process(command, &dir, None, Duration::from_millis(50), &token)
                    .unwrap_err()
                    .code,
                "BACKUP_TOOL_TIMEOUT_OR_SIZE"
            );
            assert!(start.elapsed() < Duration::from_secs(1));
        }
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn names_and_connection_options_never_become_shell_arguments() {
        for bad in [
            "../appmon-x.dump",
            "appmon-../x.dump",
            "appmon-x.dump;touch bad",
            "appmon-x.sql",
            "x.dump",
            "appmon-a\\b.dump",
        ] {
            assert!(!safe_name(bad));
        }
        assert!(safe_name("appmon-20261128-abc.dump"));
        assert!(
            Connection::parse("postgres://user:password@localhost/db?options=-csearch_path=bad")
                .is_err()
        );
        let c = Connection::parse("postgres://user:p%40ssword@localhost:5432/db").unwrap();
        assert_eq!(c.password, "p@ssword");
        assert_eq!(c.database, "db");
    }
    #[test]
    fn daily_wib_boundary_and_interval_do_not_fire_early_or_duplicate() {
        let cfg = json!({"auto_backup_enabled":true,"auto_backup_schedule_mode":"daily","auto_backup_timezone":"Asia/Jakarta","auto_backup_time":"02:00"});
        let at = |v: &str| v.parse::<DateTime<Utc>>().unwrap();
        assert!(!due(
            &cfg,
            at("2026-11-26T18:59:00Z"),
            at("2026-11-27T18:59:59Z")
        ));
        assert!(due(
            &cfg,
            at("2026-11-26T19:00:00Z"),
            at("2026-11-27T19:00:00Z")
        ));
        assert!(!due(
            &cfg,
            at("2026-11-27T19:00:00Z"),
            at("2026-11-27T19:01:00Z")
        ));
        let interval = json!({"auto_backup_enabled":true,"auto_backup_schedule_mode":"interval","auto_backup_interval_hours":24});
        assert!(!due(
            &interval,
            at("2026-11-26T19:00:01Z"),
            at("2026-11-27T19:00:00Z")
        ));
    }
    #[test]
    fn changed_artifact_and_symlink_are_rejected_before_restore() {
        let dir = std::env::temp_dir().join(format!("backup-test-{}", Uuid::new_v4()));
        fs::create_dir(&dir).unwrap();
        let name = "appmon-test.dump";
        fs::write(dir.join(name), b"PGDMPbad").unwrap();
        let m = Manifest {
            format: "pg_dump_custom_v1".into(),
            filename: name.into(),
            size_bytes: 8,
            sha256: "0".repeat(64),
            created_at: Utc::now(),
            schema_version: 9,
            postgres_version: "16.0".into(),
            timescale_version: None,
            tables: BTreeMap::new(),
            sequence_values: BTreeMap::new(),
        };
        assert_eq!(
            verify_file(&dir, &m).unwrap_err().code,
            "BACKUP_CHECKSUM_MISMATCH"
        );
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(dir.join(name), dir.join("appmon-link.dump")).unwrap();
            assert!(file_path(&dir, "appmon-link.dump").is_err());
        }
        fs::remove_dir_all(dir).unwrap();
    }
}

#[cfg(test)]
mod serial_safety_tests {
    use super::*;
    #[tokio::test]
    #[ignore = "requires isolated phase3_ PostgreSQL database"]
    async fn restored_unused_sequence_is_safe_only_when_next_value_exceeds_data() {
        let url = std::env::var("TEST_DATABASE_URL").unwrap();
        let mut target = url::Url::parse(&url).unwrap();
        assert!(target.path().starts_with("/phase3_"));
        let admin = sqlx::postgres::PgPoolOptions::new()
            .max_connections(2)
            .connect(&url)
            .await
            .unwrap();
        let name = format!("phase3_sequence_{}", Uuid::new_v4().simple());
        sqlx::query(&format!("CREATE DATABASE {name}"))
            .execute(&admin)
            .await
            .unwrap();
        target.set_path(&format!("/{name}"));
        let pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(3)
            .connect(target.as_str())
            .await
            .unwrap();
        crate::database::MIGRATOR.run(&pool).await.unwrap();
        sqlx::query("INSERT INTO check_history(id,domain,checked_at) VALUES(100,'sequence.invalid',clock_timestamp())").execute(&pool).await.unwrap();
        assert!(verify_serial_safety(&pool).await.is_err());
        sqlx::query("ALTER SEQUENCE check_history_id_seq RESTART WITH 101")
            .execute(&pool)
            .await
            .unwrap();
        let last: Option<i64> =
            sqlx::query_scalar("SELECT pg_sequence_last_value('check_history_id_seq'::regclass)")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(last, None);
        verify_serial_safety(&pool).await.unwrap();
        let next: i64 = sqlx::query_scalar("SELECT nextval('check_history_id_seq')")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(next, 101);
        sqlx::query("INSERT INTO check_history(id,domain,checked_at) VALUES(101,'sequence.invalid',clock_timestamp())").execute(&pool).await.unwrap();
        verify_serial_safety(&pool).await.unwrap();
        sqlx::query("ALTER SEQUENCE check_history_id_seq RESTART WITH 101")
            .execute(&pool)
            .await
            .unwrap();
        assert!(verify_serial_safety(&pool).await.is_err());
        pool.close().await;
        sqlx::query(&format!("DROP DATABASE {name} WITH (FORCE)"))
            .execute(&admin)
            .await
            .unwrap();
        admin.close().await;
    }
}

#[cfg(test)]
mod retention_tests {
    use super::*;
    #[test]
    fn missing_or_empty_checkpoint_stops_automatic_retention() {
        let dir = std::env::temp_dir().join(format!("appmon-retention-{}", Uuid::new_v4()));
        fs::create_dir(&dir).unwrap();
        let name = format!("appmon-20261129T000000Z-{}.dump", Uuid::new_v4());
        assert_eq!(
            require_checkpoint(&dir, &name).unwrap_err().code,
            "BACKUP_CHECKPOINT_UNAVAILABLE"
        );
        fs::write(dir.join(&name), b"").unwrap();
        assert!(require_checkpoint(&dir, &name).is_err());
        fs::write(dir.join(&name), b"owned existing artifact").unwrap();
        require_checkpoint(&dir, &name).unwrap();
        fs::remove_file(dir.join(&name)).unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("/etc/passwd", dir.join(&name)).unwrap();
            assert!(require_checkpoint(&dir, &name).is_err());
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    #[ignore = "requires isolated phase3_ PostgreSQL database"]
    async fn retention_never_selects_last_available_checkpoint() {
        let raw = std::env::var("TEST_DATABASE_URL").unwrap();
        assert!(
            url::Url::parse(&raw)
                .unwrap()
                .path()
                .starts_with("/phase3_")
        );
        let pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(1)
            .connect(&raw)
            .await
            .unwrap();
        let schema = format!("backup_retention_{}", Uuid::new_v4().simple());
        sqlx::query(&format!("CREATE SCHEMA {schema}"))
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("SELECT set_config('search_path',$1,false)")
            .bind(&schema)
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("CREATE TABLE backup_artifacts(filename text PRIMARY KEY,status text NOT NULL,created_at timestamptz NOT NULL)").execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO backup_artifacts VALUES('older.dump','available',clock_timestamp()-interval '365 days'),('last.dump','available',clock_timestamp()-interval '364 days'),('deleted.dump','deleted',clock_timestamp())").execute(&pool).await.unwrap();
        let candidates = prune_candidates(&pool, 1).await.unwrap();
        assert_eq!(candidates, vec!["older.dump"]);
        sqlx::query("DELETE FROM backup_artifacts WHERE filename='older.dump'")
            .execute(&pool)
            .await
            .unwrap();
        assert!(prune_candidates(&pool, 1).await.unwrap().is_empty());
        sqlx::query("INSERT INTO backup_artifacts VALUES('same-time-z.dump','available',(SELECT created_at FROM backup_artifacts WHERE filename='last.dump'))").execute(&pool).await.unwrap();
        assert_eq!(prune_candidates(&pool, 1).await.unwrap(), vec!["last.dump"]);
        sqlx::query("SELECT set_config('search_path','public',false)")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
            .execute(&pool)
            .await
            .unwrap();
        pool.close().await;
    }
}

#[cfg(test)]
mod compatibility_read_tests {
    use super::*;
    #[test]
    fn next_slot_matches_interval_and_daily_eligibility() {
        let at = |v: &str| DateTime::parse_from_rfc3339(v).unwrap().with_timezone(&Utc);
        let settings = json!({"auto_backup_enabled":true,"auto_backup_schedule_mode":"interval","auto_backup_interval_hours":2});
        assert_eq!(
            next_slot(
                &settings,
                at("2026-11-29T01:00:00Z"),
                at("2026-11-29T02:00:00Z")
            ),
            Some(at("2026-11-29T03:00:00Z"))
        );
        assert_eq!(
            next_slot(
                &settings,
                at("2026-11-29T01:00:00Z"),
                at("2026-11-29T04:00:00Z")
            ),
            Some(at("2026-11-29T04:00:00Z"))
        );
        let settings = json!({"auto_backup_enabled":true,"auto_backup_schedule_mode":"daily","auto_backup_timezone":"Asia/Jakarta","auto_backup_time":"02:00"});
        assert_eq!(
            next_slot(
                &settings,
                at("2026-11-28T19:00:00Z"),
                at("2026-11-29T01:00:00Z")
            ),
            Some(at("2026-11-29T19:00:00Z"))
        );
    }
    #[tokio::test]
    async fn running_tracks_actual_loop_cancel_and_drop() {
        use std::sync::{Arc, atomic::Ordering};
        let pool = sqlx::postgres::PgPoolOptions::new()
            .acquire_timeout(Duration::from_millis(20))
            .connect_lazy("postgres://unused:unused@127.0.0.1:1/phase3_no_database")
            .unwrap();
        let auth = crate::auth::AuthService::new(crate::auth::AuthOptions {
            signing_keys: BTreeMap::from([("test".into(), vec![17; 32])]),
            active_kid: "test".into(),
            issuer: "test".into(),
            audience: "test".into(),
            argon2_enabled: false,
            ttl_seconds: 3600,
        })
        .unwrap();
        let state = AppState::new(
            pool,
            Arc::new(auth),
            Arc::new(
                crate::configuration::ConfigurationService::new([23; 32], "test".into()).unwrap(),
            ),
        );
        assert!(!state.backup_worker_running.load(Ordering::Acquire));
        let task = tokio::spawn(run_enabled(state.clone()));
        tokio::time::timeout(Duration::from_secs(1), async {
            while !state.backup_worker_running.load(Ordering::Acquire) {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        state.cancel.cancel();
        task.await.unwrap();
        assert!(!state.backup_worker_running.load(Ordering::Acquire));
        let mut other = state.clone();
        other.cancel = CancellationToken::new();
        let task = tokio::spawn(run_enabled(other.clone()));
        tokio::time::timeout(Duration::from_secs(1), async {
            while !other.backup_worker_running.load(Ordering::Acquire) {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        task.abort();
        let _ = task.await;
        assert!(!other.backup_worker_running.load(Ordering::Acquire));
        state.pool.close().await;
    }
}

#[cfg(test)]
mod operational_backup_tests {
    use super::*;
    use crate::auth::{AuthOptions, AuthService};
    use std::sync::Arc;

    #[tokio::test]
    #[ignore = "requires disposable phase3_be19 PostgreSQL, pg_dump and two isolated backup mounts"]
    async fn scheduled_backup_copy_validation_retention_age_and_failure_outbox() {
        let url = std::env::var("TEST_DATABASE_URL").unwrap();
        assert_eq!(url::Url::parse(&url).unwrap().path(), "/phase3_be19");
        assert_eq!(std::env::var("DATABASE_URL").unwrap(), url);
        assert_eq!(std::env::var("BACKUP_DIR").unwrap(), "/ofi-backup-primary");
        assert_eq!(
            std::env::var("APPMON_BACKUP_COPY_DIR").unwrap(),
            "/ofi-backup-copy"
        );
        let pool = PgPool::connect(&url).await.unwrap();
        crate::database::MIGRATOR.run(&pool).await.unwrap();
        let auth = AuthService::new(AuthOptions {
            signing_keys: BTreeMap::from([("fixture".into(), vec![17; 32])]),
            active_kid: "fixture".into(),
            issuer: "fixture".into(),
            audience: "fixture".into(),
            argon2_enabled: false,
            ttl_seconds: 3600,
        })
        .unwrap();
        let state = AppState::new(
            pool.clone(),
            Arc::new(auth),
            Arc::new(
                crate::configuration::ConfigurationService::new([23; 32], "fixture".into())
                    .unwrap(),
            ),
        );
        let primary = directory().unwrap();
        let copy = secondary_directory(&primary).unwrap().unwrap();
        assert!(separated_directory(&primary, &primary).is_err());
        let sibling = primary.join("nested");
        fs::create_dir(&sibling).unwrap();
        assert!(separated_directory(&primary, &sibling).is_err());
        let principal = Principal {
            user_id: Uuid::nil(),
            username: "fixture".into(),
            role: "admin".into(),
            auth_revision: 1,
            session_id: None,
        };
        let initial = status(State(state.clone()), principal.clone())
            .await
            .unwrap()
            .0;
        assert!(initial["last_valid_backup_age_seconds"].is_null());
        sqlx::raw_sql(
            "INSERT INTO app_config(key,value)
             VALUES('auto_backup_enabled','true'),('auto_backup_schedule_mode','\"interval\"'),
                   ('auto_backup_interval_hours','2'),('backup_keep_days','1')
             ON CONFLICT(key) DO UPDATE SET value=excluded.value;
             UPDATE backup_clock SET last_scheduled_at=clock_timestamp()-interval '3 hours';",
        )
        .execute(&pool)
        .await
        .unwrap();
        tokio::try_join!(schedule(&state, false), schedule(&state, false)).unwrap();
        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM jobs WHERE job_type='backup'")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(count, 1);
        process_next(&state).await.unwrap();
        let first: String = sqlx::query_scalar("SELECT filename FROM backup_artifacts")
            .fetch_one(&pool)
            .await
            .unwrap();
        let mut manifest = read_manifest(&primary, &first).unwrap();
        verify_file(&primary, &manifest).unwrap();
        verify_file(&copy, &manifest).unwrap();

        // Preserve the catalog but truncate payload, then recalculate the fixture checksum.
        let truncated = format!("appmon-truncated-{}.dump", Uuid::new_v4());
        let truncated_path = primary.join(&truncated);
        let data = fs::read(primary.join(&first)).unwrap();
        let mut lower = 0;
        let mut upper = data.len();
        while upper - lower > 1 {
            let middle = lower + (upper - lower) / 2;
            fs::write(&truncated_path, &data[..middle]).unwrap();
            let lists = Command::new(tool("pg_restore"))
                .arg("--list")
                .arg(&truncated_path)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .unwrap()
                .success();
            if lists {
                upper = middle;
            } else {
                lower = middle;
            }
        }
        fs::write(&truncated_path, &data[..upper]).unwrap();
        assert!(upper < data.len());
        let mut invalid = manifest.clone();
        invalid.filename = truncated;
        invalid.size_bytes = fs::metadata(&truncated_path).unwrap().len();
        invalid.sha256 = checksum(&truncated_path).unwrap();
        assert_eq!(
            verify_file(&primary, &invalid).unwrap_err().code,
            "BACKUP_TOOL_FAILED"
        );

        // Age the first registration, retaining the exact data bytes on both mounts.
        manifest.created_at -= chrono::Duration::days(2);
        for dir in [&primary, &copy] {
            fs::remove_file(dir.join(format!("{first}.json"))).unwrap();
            write_manifest(dir, &manifest).unwrap();
        }
        sqlx::query("UPDATE backup_artifacts SET created_at=$1,manifest=$2 WHERE filename=$3")
            .bind(manifest.created_at)
            .bind(json!(manifest))
            .bind(&first)
            .execute(&pool)
            .await
            .unwrap();
        let old = status(State(state.clone()), principal.clone())
            .await
            .unwrap()
            .0;
        assert!(old["last_valid_backup_age_seconds"].as_i64().unwrap() >= 172800);
        prune(&state).await.unwrap();
        assert!(primary.join(&first).exists());

        sqlx::query(
            "UPDATE backup_clock SET last_scheduled_at=clock_timestamp()-interval '3 hours'",
        )
        .execute(&pool)
        .await
        .unwrap();
        schedule(&state, false).await.unwrap();
        // Simulate the copy storage exceeding its budget without allocating disk space.
        let sentinel = copy.join("fixture-budget");
        secure_file(&sentinel)
            .unwrap()
            .set_len(MAX_DIRECTORY)
            .unwrap();
        process_next(&state).await.unwrap();
        fs::remove_file(sentinel).unwrap();
        let failure: (Uuid, String) = sqlx::query_as(
            "SELECT job_id,error_code FROM jobs WHERE job_type='backup' AND status='failed'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(failure.1, "BACKUP_DISK_BUDGET_EXCEEDED");
        let alert_key = format!("backup:job:{}", failure.0);
        enqueue_failure(
            &mut pool.acquire().await.unwrap(),
            &alert_key,
            "arsip",
            "BACKUP_DISK_BUDGET_EXCEEDED",
        )
        .await
        .unwrap();
        let alerts: Vec<String> = sqlx::query_scalar(
            "SELECT payload FROM alert_outbox WHERE event_key=$1 AND event_type='backup_failure' AND status='pending'",
        ).bind(&alert_key).fetch_all(&pool).await.unwrap();
        assert_eq!(alerts.len(), 1);
        assert!(alerts[0].contains("BACKUP_DISK_BUDGET_EXCEEDED"));
        let failed = status(State(state.clone()), principal.clone())
            .await
            .unwrap()
            .0;
        assert_eq!(failed["last_error_present"], true);
        assert_eq!(failed["last_valid_backup_at"], old["last_valid_backup_at"]);
        assert!(primary.join(&first).exists() && copy.join(&first).exists());

        sqlx::query(
            "UPDATE backup_clock SET last_scheduled_at=clock_timestamp()-interval '3 hours'",
        )
        .execute(&pool)
        .await
        .unwrap();
        schedule(&state, false).await.unwrap();
        // Pause pruning during publication so guard behavior can be exercised.
        sqlx::query("UPDATE app_config SET value='0' WHERE key='backup_keep_days'")
            .execute(&pool)
            .await
            .unwrap();
        state.configuration.initialize(&pool).await.unwrap();
        process_next(&state).await.unwrap();
        let latest: String = sqlx::query_scalar(
            "SELECT filename FROM backup_artifacts ORDER BY created_at DESC LIMIT 1",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_ne!(latest, first);
        let hidden = primary.join("fixture-missing");
        fs::rename(primary.join(&latest), &hidden).unwrap();
        let missing = status(State(state.clone()), principal.clone())
            .await
            .unwrap()
            .0;
        assert_eq!(missing["last_valid_backup_at"], old["last_valid_backup_at"]);
        fs::rename(hidden, primary.join(&latest)).unwrap();
        sqlx::query("UPDATE app_config SET value='1' WHERE key='backup_keep_days'")
            .execute(&pool)
            .await
            .unwrap();
        state.configuration.initialize(&pool).await.unwrap();
        let replica = copy.join(&latest);
        let mut damaged = fs::read(&replica).unwrap();
        damaged[0] ^= 1;
        fs::write(&replica, damaged).unwrap();
        assert_eq!(
            prune(&state).await.unwrap_err().code,
            "BACKUP_CHECKSUM_MISMATCH"
        );
        assert!(primary.join(&first).exists());
        fs::copy(primary.join(&latest), replica).unwrap();
        prune(&state).await.unwrap();
        assert!(!primary.join(&first).exists());
        assert!(copy.join(&first).exists());
        let healthy = status(State(state), principal).await.unwrap().0;
        assert_eq!(healthy["last_error_present"], false);
        assert!(healthy["last_valid_backup_age_seconds"].as_i64().unwrap() < 60);
        assert_eq!(healthy["secondary_copy_configured"], true);
        pool.close().await;
    }
}
