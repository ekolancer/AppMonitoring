use crate::{app::AppState, audit, auth::Principal, error::ApiError};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path as ApiPath, State},
    http::{HeaderMap, StatusCode},
    routing::{get, post},
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use uuid::Uuid;

static DECISION: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
const MAX_UPLOAD: usize = 50 * 1024 * 1024;
fn enabled() -> bool {
    std::env::var("APPMON_UI_RESTORE_ENABLED").as_deref() == Ok("true")
}
fn failure(code: &'static str) -> ApiError {
    ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        code,
        "Pemulihan gagal; database aktif tidak diganti.",
    )
}
fn backup_dir() -> PathBuf {
    PathBuf::from(std::env::var("BACKUP_DIR").unwrap_or_else(|_| "/backups".into()))
}
fn roots() -> Result<PathBuf, ApiError> {
    let base = backup_dir();
    if !base.is_absolute() {
        return Err(failure("RESTORE_DIRECTORY_INVALID"));
    }
    fs::create_dir_all(&base).map_err(|_| failure("RESTORE_DIRECTORY_UNAVAILABLE"))?;
    if fs::symlink_metadata(&base)
        .map_err(|_| failure("RESTORE_DIRECTORY_UNAVAILABLE"))?
        .file_type()
        .is_symlink()
    {
        return Err(failure("RESTORE_DIRECTORY_INVALID"));
    }
    let root = base.join("netwatch-restore");
    fs::create_dir_all(&root).map_err(|_| failure("RESTORE_DIRECTORY_UNAVAILABLE"))?;
    if fs::symlink_metadata(&root)
        .map_err(|_| failure("RESTORE_DIRECTORY_UNAVAILABLE"))?
        .file_type()
        .is_symlink()
    {
        return Err(failure("RESTORE_DIRECTORY_INVALID"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&root, fs::Permissions::from_mode(0o700))
            .map_err(|_| failure("RESTORE_DIRECTORY_UNAVAILABLE"))?;
    }
    Ok(root)
}
fn secure_file(path: &Path) -> Result<std::fs::File, ApiError> {
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    opts.open(path).map_err(|_| failure("RESTORE_WRITE_FAILED"))
}
fn write_json(path: &Path, value: &Value) -> Result<(), ApiError> {
    let temporary = path.with_extension(format!("{}.tmp", Uuid::new_v4()));
    let mut file = secure_file(&temporary)?;
    file.write_all(&serde_json::to_vec(value).map_err(|_| failure("RESTORE_WRITE_FAILED"))?)
        .and_then(|_| file.sync_all())
        .map_err(|_| failure("RESTORE_WRITE_FAILED"))?;
    fs::rename(&temporary, path).map_err(|_| failure("RESTORE_WRITE_FAILED"))?;
    std::fs::File::open(path.parent().ok_or_else(ApiError::validation)?)
        .and_then(|f| f.sync_all())
        .map_err(|_| failure("RESTORE_WRITE_FAILED"))
}
fn read_json(path: &Path) -> Result<Value, ApiError> {
    let meta = fs::symlink_metadata(path).map_err(|_| ApiError::not_found())?;
    if !meta.is_file() || meta.len() > 65536 {
        return Err(failure("RESTORE_STATE_INVALID"));
    }
    serde_json::from_slice(&fs::read(path).map_err(|_| failure("RESTORE_STATE_INVALID"))?)
        .map_err(|_| failure("RESTORE_STATE_INVALID"))
}
fn pointer() -> Result<Option<Value>, &'static str> {
    let path = backup_dir().join("ui-active-database.json");
    if !path.exists() {
        return Ok(None);
    }
    let value = read_json(&path).map_err(|_| "RESTORE_POINTER_INVALID")?;
    let id = Uuid::parse_str(value["job_id"].as_str().ok_or("RESTORE_POINTER_INVALID")?)
        .map_err(|_| "RESTORE_POINTER_INVALID")?;
    if value["database"].as_str() != Some(&format!("appmon_restore_ui_{}", id.simple())) {
        return Err("RESTORE_POINTER_INVALID");
    }
    Ok(Some(value))
}
pub fn selected_database_url(original: &str) -> Result<String, &'static str> {
    if std::env::var("APPMON_RESTORE_STAGING").as_deref() == Ok("1") {
        return Ok(original.into());
    }
    let Some(value) = pointer()? else {
        return Ok(original.into());
    };
    let mut url = url::Url::parse(original).map_err(|_| "DATABASE_URL is invalid")?;
    url.set_path(&format!(
        "/{}",
        value["database"]
            .as_str()
            .ok_or("RESTORE_POINTER_INVALID")?
    ));
    Ok(url.to_string())
}
pub fn active_restore_id() -> Option<String> {
    pointer()
        .ok()
        .flatten()
        .and_then(|v| v["job_id"].as_str().map(str::to_owned))
}

pub async fn recover() -> Result<(), &'static str> {
    if crate::database::separated_recovery()
        || (!enabled() && !backup_dir().join("ui-active-database.json").exists())
    {
        return Ok(());
    }
    crate::netwatch_restore_worker::recover().await
}
pub async fn wait_for_role_handoff(pool: &sqlx::PgPool) -> Result<(), &'static str> {
    if !crate::database::separated_recovery() || active_restore_id().is_none() {
        return Ok(());
    }
    tokio::time::timeout(Duration::from_secs(30), async {
        loop {
            let sealed = sqlx::query_scalar::<_, bool>(
                "SELECT datdba='appmon_database_owner'::regrole FROM pg_database WHERE datname=current_database()",
            ).fetch_one(pool).await;
            if matches!(sealed, Ok(true)) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    }).await.map_err(|_| "RESTORE_HANDOFF_PENDING")
}
fn check_enabled() -> Result<(), ApiError> {
    if enabled() {
        Ok(())
    } else {
        Err(ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "UI_RESTORE_DISABLED",
            "Restore NetWatch belum diaktifkan pada paket ini.",
        ))
    }
}
fn safe_filename(name: &str) -> bool {
    name.len() <= 200
        && name.to_ascii_lowercase().ends_with(".dump")
        && !name
            .chars()
            .any(|c| matches!(c, '/' | '\\' | '\0' | '\r' | '\n'))
}
async fn upload(
    State(state): State<AppState>,
    principal: Principal,
    headers: HeaderMap,
    request: axum::extract::Request,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    let result = upload_attempt(&state, &principal, headers, request).await;
    audit::failure(
        &state.pool,
        &principal.username,
        "backup.netwatch.upload",
        "netwatch-restore",
        &result,
    )
    .await;
    result
}
async fn upload_attempt(
    state: &AppState,
    principal: &Principal,
    headers: HeaderMap,
    request: axum::extract::Request,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    principal.require_admin()?;
    check_enabled()?;
    if headers
        .get("x-backup-trusted")
        .and_then(|v| v.to_str().ok())
        != Some("true")
    {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "TRUSTED_BACKUP_REQUIRED",
            "Konfirmasikan bahwa file berasal dari NetWatch Anda.",
        ));
    }
    let filename = percent_encoding::percent_decode_str(
        headers
            .get("x-backup-filename")
            .and_then(|v| v.to_str().ok())
            .ok_or_else(ApiError::validation)?,
    )
    .decode_utf8()
    .map_err(|_| ApiError::validation())?
    .into_owned();
    let _rate =
        state
            .operations
            .admit(crate::rate_limit::Operation::Archive, principal.user_id, 1)?;
    let body = crate::rate_limit::archive_body(request).await?;
    if !safe_filename(&filename)
        || body.len() < 5
        || body.len() > MAX_UPLOAD
        || &body[..5] != b"PGDMP"
    {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "NETWATCH_DUMP_INVALID",
            "Pilih backup NetWatch format .dump yang valid, maksimal 50 MiB.",
        ));
    }
    let source_database: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(&state.pool)
        .await
        .map_err(ApiError::storage_from)?;
    let root = roots()?;
    let pending = root.join("pending.json");
    let id = Uuid::new_v4();
    let mut reservation = match secure_file(&pending) {
        Ok(f) => f,
        Err(_) => {
            return Err(ApiError::conflict(
                "RESTORE_BUSY",
                "Ada pemulihan yang belum selesai. Selesaikan atau batalkan terlebih dahulu.",
            ));
        }
    };
    reservation
        .write_all(
            serde_json::to_string(&json!({"job_id":id}))
                .map_err(|_| failure("RESTORE_WRITE_FAILED"))?
                .as_bytes(),
        )
        .and_then(|_| reservation.sync_all())
        .map_err(|_| failure("RESTORE_WRITE_FAILED"))?;
    let dir = root.join(id.to_string());
    let outcome = (|| {
        fs::create_dir(&dir).map_err(|_| failure("RESTORE_WRITE_FAILED"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))
                .map_err(|_| failure("RESTORE_WRITE_FAILED"))?;
        }
        let mut file = secure_file(&dir.join("upload.dump"))?;
        file.write_all(&body)
            .and_then(|_| file.sync_all())
            .map_err(|_| failure("RESTORE_WRITE_FAILED"))?;
        let value = json!({"job_id":id,"phase":"queued","filename":filename,"size_bytes":body.len(),"sha256":format!("{:x}",Sha256::digest(&body)),"created_at":chrono::Utc::now(),"owner_id":principal.user_id});
        write_json(
            &dir.join("upload-audit.json"),
            &json!({"actor":principal.username,"database":source_database}),
        )?;
        write_json(&dir.join("status.json"), &value)?;
        Ok::<_, ApiError>(value)
    })();
    let value = match outcome {
        Ok(v) => v,
        Err(e) => {
            let _ = fs::remove_file(&pending);
            let _ = fs::remove_dir_all(&dir);
            return Err(e);
        }
    };
    let audited = async {
        let mut tx = state
            .pool
            .begin()
            .await
            .map_err(|_| failure("RESTORE_AUDIT_FAILED"))?;
        audit::record(
            &mut tx,
            &principal.username,
            "backup.netwatch.upload",
            &id.to_string(),
            &json!({"outcome":"accepted","changed":{"phase":"queued","sha256":value["sha256"],"size_bytes":body.len()}}),
        )
        .await?;
        tx.commit()
            .await
            .map_err(|_| failure("RESTORE_AUDIT_FAILED"))?;
        Ok::<_, ApiError>(())
    }
    .await;
    if let Err(error) = audited {
        let _ = fs::remove_file(&pending);
        let _ = fs::remove_dir_all(&dir);
        return Err(error);
    }
    if crate::database::separated_recovery() {
        if let Err(error) = write_json(&dir.join("dispatch.json"), &json!({"job_id":id})) {
            let _ = fs::remove_file(&pending);
            let _ = fs::remove_dir_all(&dir);
            return Err(error);
        }
        return Ok((StatusCode::ACCEPTED, Json(value)));
    }
    let pool = state.pool.clone();
    let actor = principal.username.clone();
    tokio::spawn(async move {
        let result = tokio::time::timeout(
            Duration::from_secs(3600),
            tokio::process::Command::new(
                std::env::current_exe()
                    .unwrap_or_else(|_| PathBuf::from("/usr/local/bin/app-mon-backend")),
            )
            .arg("netwatch-restore-worker")
            .arg(id.to_string())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .status(),
        )
        .await;
        let worker_failed = !matches!(result,Ok(Ok(status)) if status.success());
        if worker_failed {
            if let Ok(mut status) = read_json(&dir.join("status.json"))
                && status["phase"] != "failed"
            {
                status["phase"] = json!("failed");
                status["error_code"] = json!("RESTORE_WORKER_FAILED");
                let _ = write_json(&dir.join("status.json"), &status);
            }
        }
        if let Ok(status) = read_json(&dir.join("status.json")) {
            let error_code = if worker_failed {
                Some("RESTORE_WORKER_FAILED")
            } else {
                None
            };
            if crate::netwatch_restore_worker::audit_stage(&pool, id, &actor, &status, error_code)
                .await
                .is_err()
            {
                tracing::warn!(event = "audit_persistence_failed", %id, audit_action = "backup.netwatch.stage");
            }
        }
        if worker_failed {
            // Release admission only after the exited worker's owned resources are cleaned.
            if crate::netwatch_restore_worker::recover().await.is_err() {
                tracing::warn!(
                    code = "RESTORE_CLEANUP_PENDING",
                    "restore cleanup will retry on restart"
                );
            }
        }
    });
    Ok((StatusCode::ACCEPTED, Json(value)))
}
async fn current(principal: Principal) -> Result<Json<Value>, ApiError> {
    principal.require_admin()?;
    check_enabled()?;
    let root = roots()?;
    let pending = root.join("pending.json");
    if !pending.exists() {
        return Ok(Json(
            json!({"job":null,"active_restore_id":active_restore_id()}),
        ));
    }
    let id = read_json(&pending)?["job_id"]
        .as_str()
        .and_then(|s| Uuid::parse_str(s).ok())
        .ok_or_else(|| failure("RESTORE_STATE_INVALID"))?;
    Ok(Json(
        json!({"job":read_json(&root.join(id.to_string()).join("status.json"))?,"active_restore_id":active_restore_id()}),
    ))
}
async fn status(principal: Principal, ApiPath(id): ApiPath<Uuid>) -> Result<Json<Value>, ApiError> {
    principal.require_admin()?;
    check_enabled()?;
    Ok(Json(read_json(
        &roots()?.join(id.to_string()).join("status.json"),
    )?))
}
async fn activate(
    State(state): State<AppState>,
    principal: Principal,
    ApiPath(id): ApiPath<Uuid>,
    Json(input): Json<Value>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    let result = activate_attempt(&state, &principal, id, input).await;
    audit::failure(
        &state.pool,
        &principal.username,
        "backup.netwatch.activate",
        &id.to_string(),
        &result,
    )
    .await;
    result
}
async fn activate_attempt(
    state: &AppState,
    principal: &Principal,
    id: Uuid,
    input: Value,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    principal.require_admin()?;
    check_enabled()?;
    if input["confirmed"] != true {
        return Err(ApiError::validation());
    }
    let _rate =
        state
            .operations
            .admit(crate::rate_limit::Operation::Archive, principal.user_id, 1)?;
    let mut eligibility = state.pool.begin().await.map_err(ApiError::storage_from)?;
    crate::auth::require_recent_auth(&mut eligibility, principal).await?;
    eligibility
        .rollback()
        .await
        .map_err(ApiError::storage_from)?;
    let _decision = DECISION
        .try_lock()
        .map_err(|_| ApiError::conflict("RESTORE_BUSY", "Restore is already being finalized"))?;
    let root = roots()?;
    let dir = root.join(id.to_string());
    let mut job = read_json(&dir.join("status.json"))?;
    if dir.join("discard.json").exists() {
        return Err(ApiError::conflict(
            "RESTORE_STALE",
            "Restore discard is already pending",
        ));
    }
    let expected = format!("appmon_restore_ui_{}", id.simple());
    if pointer()
        .map_err(|_| failure("RESTORE_POINTER_INVALID"))?
        .is_some_and(|v| v["database"] == expected)
    {
        return Err(ApiError::conflict(
            "RESTORE_ALREADY_ACTIVE",
            "Database ini sudah digunakan.",
        ));
    }
    if job["phase"] != "ready"
        || job["result"]["database"].as_str() != Some(expected.as_str())
        || job["result"]["history_content_verified"] != true
    {
        return Err(ApiError::conflict(
            "RESTORE_NOT_READY",
            "Hasil restore belum lulus verifikasi.",
        ));
    }
    let pending = read_json(&root.join("pending.json"))?;
    if pending["job_id"].as_str() != Some(id.to_string().as_str()) {
        return Err(ApiError::conflict(
            "RESTORE_STALE",
            "Pemulihan ini bukan pekerjaan aktif.",
        ));
    }
    let settings =
        crate::config::Settings::load().map_err(|_| failure("RESTORE_SETTINGS_INVALID"))?;
    let mut options = settings.database.clone();
    options = options.database(&expected);
    let target = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .map_err(|_| failure("RESTORE_TARGET_UNAVAILABLE"))?;
    let healthy = crate::database::schema_ready(&target).await;
    let count: Result<i64, _> = sqlx::query_scalar("SELECT count(*) FROM check_history")
        .fetch_one(&target)
        .await;
    if !healthy || count.ok() != job["result"]["history_rows"].as_i64() {
        target.close().await;
        return Err(failure("RESTORE_TARGET_CHANGED"));
    }
    // Network access is an operator decision on this Rust installation, not a grant from an uploaded archive.
    state.configuration.initialize(&state.pool).await?;
    let policy = state.configuration.snapshot().await.settings["network_policy"].clone();
    let mut policy_tx = target
        .begin()
        .await
        .map_err(|_| failure("RESTORE_TARGET_UNAVAILABLE"))?;
    let policy_before: Option<String> =
        sqlx::query_scalar("SELECT value FROM app_config WHERE key='network_policy'")
            .fetch_optional(&mut *policy_tx)
            .await
            .map_err(ApiError::storage_from)?;
    let policy_before: Value = policy_before
        .as_deref()
        .map(serde_json::from_str)
        .transpose()
        .map_err(|_| failure("RESTORE_TARGET_CHANGED"))?
        .unwrap_or_default();
    sqlx::query("INSERT INTO app_config(key,value) VALUES('network_policy',$1) ON CONFLICT(key) DO UPDATE SET value=excluded.value").bind(policy.to_string()).execute(&mut *policy_tx).await.map_err(|_|failure("RESTORE_TARGET_UNAVAILABLE"))?;
    sqlx::query("UPDATE config_state SET revision=revision+1")
        .execute(&mut *policy_tx)
        .await
        .map_err(|_| failure("RESTORE_TARGET_UNAVAILABLE"))?;
    if policy_before != policy {
        audit::record(&mut policy_tx, &principal.username, "config.network_policy", "network_policy",
            &json!({"outcome":"succeeded","restore_id":id,"changed":crate::configuration::network_policy_change(&policy_before,&policy)})).await?;
    }
    policy_tx
        .commit()
        .await
        .map_err(|_| failure("RESTORE_TARGET_UNAVAILABLE"))?;
    target.close().await;
    let previous: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(&state.pool)
        .await
        .map_err(|_| failure("RESTORE_TARGET_UNAVAILABLE"))?;
    let mut tx = state
        .pool
        .begin()
        .await
        .map_err(|_| failure("RESTORE_AUDIT_FAILED"))?;
    crate::auth::require_recent_auth(&mut tx, principal).await?;
    audit::record(
        &mut tx,
        &principal.username,
        "backup.netwatch.activate",
        &id.to_string(),
        &json!({"outcome":"prepared","changed":{"target":expected,"previous":previous}}),
    )
    .await?;
    tx.commit()
        .await
        .map_err(|_| failure("RESTORE_AUDIT_FAILED"))?;
    write_json(
        &dir.join("activation-audit.json"),
        &json!({"actor":principal.username,"database":expected}),
    )?;
    let separated = crate::database::separated_recovery();
    if !separated {
        job["phase"] = json!("activating");
        write_json(&dir.join("status.json"), &job)?;
    }
    // In split mode the pointer is also the worker's activation signal.
    // This avoids an intermediate state that a restarting worker could roll back.
    if let Err(error) = write_json(
        &backup_dir().join("ui-active-database.json"),
        &json!({"job_id":id,"database":expected,"previous_database":previous,"activated_at":chrono::Utc::now()}),
    ) {
        if !separated {
            job["phase"] = json!("ready");
            let _ = write_json(&dir.join("status.json"), &job);
        }
        return Err(error);
    }
    let cancel = state.cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(500)).await;
        cancel.cancel();
    });
    Ok((
        StatusCode::ACCEPTED,
        Json(json!({"job_id":id,"phase":"activating"})),
    ))
}
async fn discard(
    State(state): State<AppState>,
    principal: Principal,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<Value>, ApiError> {
    let result = discard_attempt(&state, &principal, id).await;
    audit::failure(
        &state.pool,
        &principal.username,
        "backup.netwatch.discard",
        &id.to_string(),
        &result,
    )
    .await;
    result
}
async fn discard_attempt(
    state: &AppState,
    principal: &Principal,
    id: Uuid,
) -> Result<Json<Value>, ApiError> {
    principal.require_admin()?;
    check_enabled()?;
    let _rate =
        state
            .operations
            .admit(crate::rate_limit::Operation::Archive, principal.user_id, 1)?;
    let _decision = DECISION
        .try_lock()
        .map_err(|_| ApiError::conflict("RESTORE_BUSY", "Restore is already being finalized"))?;
    let root = roots()?;
    let dir = root.join(id.to_string());
    let mut job = read_json(&dir.join("status.json"))?;
    if job["phase"] != "ready" {
        return Err(ApiError::conflict(
            "RESTORE_NOT_READY",
            "Hanya hasil yang belum digunakan dapat dibatalkan.",
        ));
    }
    let expected = format!("appmon_restore_ui_{}", id.simple());
    let reservation = read_json(&root.join("pending.json"))?;
    if reservation["job_id"].as_str() != Some(id.to_string().as_str()) {
        return Err(ApiError::conflict(
            "RESTORE_STALE",
            "Pemulihan ini bukan pekerjaan aktif.",
        ));
    }
    if pointer()
        .map_err(|_| failure("RESTORE_POINTER_INVALID"))?
        .is_some_and(|v| v["database"] == expected)
    {
        return Err(ApiError::conflict(
            "RESTORE_ALREADY_ACTIVE",
            "Database ini sudah digunakan.",
        ));
    }
    audit::standalone(
        &state.pool,
        &principal.username,
        "backup.netwatch.discard",
        &id.to_string(),
        &json!({"outcome":"started","changed":{"target":expected}}),
    )
    .await?;
    if crate::database::separated_recovery() {
        write_json(
            &dir.join("discard.json"),
            &json!({"actor":principal.username}),
        )?;
        return tokio::time::timeout(Duration::from_secs(8), async {
            loop {
                let status = read_json(&dir.join("status.json"))?;
                if status["phase"] == "cancelled" {
                    return Ok(Json(status));
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        })
        .await
        .map_err(|_| failure("RESTORE_DISCARD_PENDING"))?;
    }
    // Only our generated staging name is interpolated; no request-supplied SQL identifier.
    let mut connection = state
        .pool
        .acquire()
        .await
        .map_err(|_| failure("RESTORE_TARGET_UNAVAILABLE"))?;
    sqlx::query(&format!("DROP DATABASE IF EXISTS {expected} WITH (FORCE)"))
        .execute(&mut *connection)
        .await
        .map_err(|_| failure("RESTORE_CLEANUP_FAILED"))?;
    job["phase"] = json!("cancelled");
    write_json(&dir.join("status.json"), &job)?;
    fs::remove_file(root.join("pending.json")).map_err(|_| failure("RESTORE_CLEANUP_FAILED"))?;
    drop(connection);
    audit::best_effort(
        &state.pool,
        &principal.username,
        "backup.netwatch.discard",
        &id.to_string(),
        &json!({"outcome":"succeeded","changed":{"removed_database":expected,"phase":"cancelled"}}),
    )
    .await;
    Ok(Json(job))
}
pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/backup/netwatch",
            post(upload)
                .get(current)
                .layer(DefaultBodyLimit::max(MAX_UPLOAD)),
        )
        .route("/backup/netwatch/{id}", get(status))
        .route("/backup/netwatch/{id}/activate", post(activate))
        .route("/backup/netwatch/{id}/discard", post(discard))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn filenames_do_not_become_paths() {
        assert!(safe_filename("netwatch-backup-20261215-065330.dump"));
        assert!(!safe_filename("../file.dump"));
        assert!(!safe_filename("file.json"));
        assert!(!safe_filename("a\n.dump"));
    }
}
