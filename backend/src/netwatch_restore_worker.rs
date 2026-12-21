//! Trusted legacy archive adapter. All SQL identifiers are generated or schema-validated.
use chrono::{DateTime, NaiveDateTime, TimeZone, Utc};
use futures_util::TryStreamExt;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::{PgPool, Row};
use std::{
    fs::{self, File, OpenOptions},
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use uuid::Uuid;
type Result<T> = std::result::Result<T, &'static str>;
fn private(path: &Path) -> Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .map_err(|_| "RESTORE_WRITE_FAILED")
}
fn read(path: &Path) -> Result<Value> {
    serde_json::from_slice(&fs::read(path).map_err(|_| "RESTORE_STATE_INVALID")?)
        .map_err(|_| "RESTORE_STATE_INVALID")
}
fn write(path: &Path, value: &Value) -> Result<()> {
    let temp = path.with_extension(format!("{}.tmp", Uuid::new_v4()));
    let mut f = private(&temp)?;
    f.write_all(&serde_json::to_vec(value).map_err(|_| "RESTORE_WRITE_FAILED")?)
        .and_then(|_| f.sync_all())
        .map_err(|_| "RESTORE_WRITE_FAILED")?;
    fs::rename(temp, path).map_err(|_| "RESTORE_WRITE_FAILED")?;
    File::open(path.parent().ok_or("RESTORE_WRITE_FAILED")?)
        .and_then(|f| f.sync_all())
        .map_err(|_| "RESTORE_WRITE_FAILED")
}
fn root() -> Result<PathBuf> {
    let p = PathBuf::from(std::env::var("BACKUP_DIR").map_err(|_| "RESTORE_DIRECTORY_INVALID")?);
    if !p.is_absolute() {
        return Err("RESTORE_DIRECTORY_INVALID");
    }
    Ok(p)
}
fn names(id: Uuid) -> (String, String) {
    (
        format!("appmon_restore_legacy_{}", id.simple()),
        format!("appmon_restore_ui_{}", id.simple()),
    )
}
fn ident(s: &str) -> Result<String> {
    if s.is_empty()
        || !s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        || s.as_bytes()[0].is_ascii_digit()
    {
        return Err("RESTORE_SCHEMA_UNSUPPORTED");
    }
    Ok(format!("\"{s}\""))
}
fn connection_url() -> Result<String> {
    crate::database::role_url("APPMON_RECOVERY_DATABASE_URL_FILE")?
        .map(Ok)
        .unwrap_or_else(|| std::env::var("DATABASE_URL").map_err(|_| "RESTORE_SETTINGS_INVALID"))
}
fn options(db: &str, runtime: bool) -> Result<sqlx::postgres::PgConnectOptions> {
    use std::str::FromStr;
    let url = if runtime {
        std::env::var("DATABASE_URL").map_err(|_| "RESTORE_SETTINGS_INVALID")?
    } else {
        connection_url()?
    };
    Ok(sqlx::postgres::PgConnectOptions::from_str(&url)
        .map_err(|_| "RESTORE_SETTINGS_INVALID")?
        .database(db))
}
async fn pool_for(db: &str, runtime: bool, migration_owner: bool) -> Result<PgPool> {
    sqlx::postgres::PgPoolOptions::new().max_connections(2).after_connect(move |c,_|Box::pin(async move {
        if migration_owner {
            sqlx::query("SET ROLE appmon_migrator").execute(&mut *c).await?;
        }
        sqlx::query("SELECT set_config('timezone','UTC',false),set_config('statement_timeout','600s',false),set_config('lock_timeout','5s',false),set_config('timescaledb.enable_bulk_decompression','off',false),set_config('timescaledb.enable_decompression_sorted_merge','off',false)").execute(c).await?;
        Ok(())
    })).connect_with(options(db,runtime)?).await.map_err(|_|"RESTORE_DATABASE_FAILED")
}
async fn pool(db: &str) -> Result<PgPool> {
    pool_for(db, false, false).await
}
async fn sql(p: &PgPool, q: &str) -> Result<()> {
    sqlx::raw_sql(q)
        .execute(p)
        .await
        .map_err(|_| "RESTORE_SQL_FAILED")?;
    Ok(())
}
async fn count(p: &PgPool, q: &str) -> Result<i64> {
    sqlx::query_scalar(q)
        .fetch_one(p)
        .await
        .map_err(|_| "RESTORE_SQL_FAILED")
}
async fn value(p: &PgPool, q: &str) -> Result<Value> {
    sqlx::query_scalar(q)
        .fetch_one(p)
        .await
        .map_err(|_| "RESTORE_SQL_FAILED")
}
async fn drop_owned(p: &PgPool, name: &str) -> Result<()> {
    let active = root()?.join("ui-active-database.json");
    if active.exists() && read(&active)?["database"] == name {
        return Ok(());
    }
    if !["appmon_restore_legacy_", "appmon_restore_ui_"]
        .iter()
        .any(|prefix| {
            name.strip_prefix(prefix)
                .is_some_and(|s| s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        })
    {
        return Err("RESTORE_CLEANUP_INVALID");
    }
    let separated = crate::database::separated_recovery();
    let target = name.starts_with("appmon_restore_ui_");
    if separated {
        let accepting_connections: Option<bool> =
            sqlx::query_scalar("SELECT datallowconn FROM pg_database WHERE datname=$1")
                .bind(name)
                .fetch_optional(p)
                .await
                .map_err(|_| "RESTORE_SQL_FAILED")?;
        let Some(accepting_connections) = accepting_connections else {
            return Ok(());
        };
        if accepting_connections {
            // Stop staging workers without terminating other roles' sessions.
            let staging = pool_for(name, false, target).await?;
            crate::database::set_restoring(&staging, true, true)
                .await
                .map_err(|_| "RESTORE_CLEANUP_FAILED")?;
            staging.close().await;
        }
    }
    let mut conn = p.acquire().await.map_err(|_| "RESTORE_DATABASE_FAILED")?;
    if separated && target {
        // Return no session with a restored ownership role to the pool.
        conn.close_on_drop();
        sqlx::query("SET ROLE appmon_migrator")
            .execute(&mut *conn)
            .await
            .map_err(|_| "RESTORE_SQL_FAILED")?;
    }
    let force = if separated { "" } else { " WITH (FORCE)" };
    sqlx::query(&format!("DROP DATABASE IF EXISTS {}{force}", ident(name)?))
        .execute(&mut *conn)
        .await
        .map_err(|_| "RESTORE_SQL_FAILED")?;
    Ok(())
}
async fn restore_archive(source: &str, path: &Path) -> Result<()> {
    let u = url::Url::parse(&connection_url()?).map_err(|_| "RESTORE_SETTINGS_INVALID")?;
    let pg = PathBuf::from(
        std::env::var("APPMON_PG_BIN_DIR").unwrap_or_else(|_| "/usr/lib/postgresql/16/bin".into()),
    );
    let mut command = tokio::process::Command::new(pg.join("pg_restore"));
    if crate::database::separated_recovery() {
        command.arg("--no-comments");
    }
    command.args(["--exit-on-error","--no-owner","--no-privileges","--dbname",source]).arg(path)
        .env("PGHOST",u.host_str().ok_or("RESTORE_SETTINGS_INVALID")?).env("PGPORT",u.port().unwrap_or(5432).to_string())
        .env("PGUSER",percent_encoding::percent_decode_str(u.username()).decode_utf8_lossy().as_ref())
        .env("PGPASSWORD",percent_encoding::percent_decode_str(u.password().unwrap_or_default()).decode_utf8_lossy().as_ref())
        .env("PGOPTIONS","-c statement_timeout=600000 -c lock_timeout=5000 -c timezone=UTC -c timescaledb.enable_bulk_decompression=off -c timescaledb.enable_decompression_sorted_merge=off")
        .stdout(Stdio::null()).stderr(Stdio::null()).kill_on_drop(true);
    match tokio::time::timeout(Duration::from_secs(1200), command.status()).await {
        Ok(Ok(s)) if s.success() => Ok(()),
        _ => Err("RESTORE_COMMAND_FAILED"),
    }
}
async fn export_rows(p: &PgPool, q: &str, path: &Path) -> Result<(i64, u64, String)> {
    let mut f = private(path)?;
    let mut stream = sqlx::query(q).fetch(p);
    let (mut rows, mut bytes) = (0, 0);
    let mut hash = Sha256::new();
    while let Some(row) = stream
        .try_next()
        .await
        .map_err(|_| "RESTORE_EXPORT_FAILED")?
    {
        let v: Value = row.try_get(0).map_err(|_| "RESTORE_EXPORT_FAILED")?;
        let mut line = serde_json::to_vec(&v).map_err(|_| "RESTORE_EXPORT_FAILED")?;
        line.push(b'\n');
        rows += 1;
        bytes += line.len() as u64;
        if rows > 10_000_000 || bytes > 2 * 1024 * 1024 * 1024 {
            return Err("RESTORE_HISTORY_TOO_LARGE");
        }
        hash.update(&line);
        f.write_all(&line).map_err(|_| "RESTORE_EXPORT_FAILED")?;
    }
    f.sync_all().map_err(|_| "RESTORE_EXPORT_FAILED")?;
    Ok((rows, bytes, format!("{:x}", hash.finalize())))
}
fn utc(s: &str) -> Result<String> {
    if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
        return Ok(dt.with_timezone(&Utc).to_rfc3339());
    }
    let naive = NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S%.f")
        .or_else(|_| NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S%.f"))
        .map_err(|_| "RESTORE_TIMESTAMP_INVALID")?;
    Ok(chrono_tz::Asia::Jakarta
        .from_local_datetime(&naive)
        .single()
        .ok_or("RESTORE_TIMESTAMP_INVALID")?
        .with_timezone(&Utc)
        .to_rfc3339())
}
fn normalized(mut row: Value, columns: &[Value]) -> Result<Value> {
    for c in columns {
        let name = c["name"].as_str().ok_or("RESTORE_SCHEMA_UNSUPPORTED")?;
        if c["kind"] == "TIMESTAMPTZ" && !row[name].is_null() {
            row[name] = json!(utc(row[name]
                .as_str()
                .ok_or("RESTORE_TIMESTAMP_INVALID")?)?);
        }
    }
    Ok(row)
}
fn compare(a: &Path, b: &Path, columns: &[Value], expected: i64) -> Result<()> {
    let mut left = BufReader::new(File::open(a).map_err(|_| "RESTORE_VERIFY_FAILED")?).lines();
    let mut right = BufReader::new(File::open(b).map_err(|_| "RESTORE_VERIFY_FAILED")?).lines();
    let mut rows = 0;
    loop {
        match (left.next(), right.next()) {
            (None, None) => break,
            (Some(Ok(a)), Some(Ok(b))) => {
                let a = normalized(
                    serde_json::from_str(&a).map_err(|_| "RESTORE_VERIFY_FAILED")?,
                    columns,
                )?;
                let b = normalized(
                    serde_json::from_str(&b).map_err(|_| "RESTORE_VERIFY_FAILED")?,
                    columns,
                )?;
                if a != b {
                    return Err("RESTORE_HISTORY_CONTENT_MISMATCH");
                }
                rows += 1;
            }
            _ => return Err("RESTORE_HISTORY_MISMATCH"),
        }
    }
    if rows != expected {
        return Err("RESTORE_HISTORY_MISMATCH");
    }
    Ok(())
}
fn phase(path: &Path, state: &mut Value, name: &str) -> Result<()> {
    state["phase"] = json!(name);
    write(path, state)
}
async fn perform(id: Uuid, admin: &PgPool, state: &mut Value) -> Result<()> {
    let (source, target) = names(id);
    let dir = root()?.join("netwatch-restore").join(id.to_string());
    let work = dir.join("work");
    fs::create_dir(&work).map_err(|_| "RESTORE_WRITE_FAILED")?;
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(&work, fs::Permissions::from_mode(0o700))
        .map_err(|_| "RESTORE_WRITE_FAILED")?;
    let path = dir.join("status.json");
    let cpath = std::ffi::CString::new(root()?.as_os_str().as_encoded_bytes())
        .map_err(|_| "RESTORE_DIRECTORY_INVALID")?;
    let mut stat = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    // statvfs writes the provided buffer on success; CString is live for the call.
    if unsafe { libc::statvfs(cpath.as_ptr(), stat.as_mut_ptr()) } != 0 {
        return Err("RESTORE_DISK_CHECK_FAILED");
    }
    // The successful call above initialized the structure.
    let stat = unsafe { stat.assume_init() };
    if stat.f_blocks == 0 || (stat.f_bavail as f64) / (stat.f_blocks as f64) < 0.20 {
        return Err("RESTORE_DISK_LOW");
    }
    phase(&path, state, "restoring")?;
    let separated = crate::database::separated_recovery();
    if separated {
        crate::database::create_staging(admin, &source, false)
            .await
            .map_err(|_| "RESTORE_CREATE_FAILED")?;
    } else {
        sql(
            admin,
            &format!("CREATE DATABASE {} TEMPLATE template0", ident(&source)?),
        )
        .await?;
    }
    let legacy = pool(&source).await?;
    sql(&legacy, "CREATE EXTENSION IF NOT EXISTS timescaledb").await?;
    crate::database::set_restoring(&legacy, true, separated)
        .await
        .map_err(|_| "RESTORE_PREPARE_FAILED")?;
    if !separated {
        sql(admin,"DO $$ BEGIN IF NOT EXISTS(SELECT 1 FROM pg_roles WHERE rolname='netwatch') THEN CREATE ROLE netwatch NOLOGIN; END IF; END $$").await?;
    }
    restore_archive(&source, &dir.join("upload.dump")).await?;
    sql(
        &legacy,
        "UPDATE _timescaledb_config.bgw_job SET scheduled=false",
    )
    .await?;
    crate::database::set_restoring(&legacy, false, separated)
        .await
        .map_err(|_| "RESTORE_PREPARE_FAILED")?;
    // Open fresh sessions after Timescale clears the database-wide restore setting.
    let legacy = if separated {
        legacy.close().await;
        pool(&source).await?
    } else {
        legacy
    };
    phase(&path, state, "preparing")?;
    let mut physical = count(&legacy, "SELECT count(*) FROM ONLY public.check_history").await?;
    let mut compressed = 0;
    let chunks=value(&legacy,"SELECT coalesce(json_agg(json_build_object('schema',c.schema_name,'table',c.table_name,'compressed_schema',z.schema_name,'compressed_table',z.table_name)),'[]') FROM _timescaledb_catalog.chunk c JOIN _timescaledb_catalog.hypertable h ON h.id=c.hypertable_id LEFT JOIN _timescaledb_catalog.chunk z ON z.id=c.compressed_chunk_id WHERE h.schema_name='public' AND h.table_name='check_history' AND NOT c.dropped").await?;
    for c in chunks.as_array().ok_or("RESTORE_SCHEMA_UNSUPPORTED")? {
        physical += count(
            &legacy,
            &format!(
                "SELECT count(*) FROM ONLY {}.{}",
                ident(c["schema"].as_str().ok_or("RESTORE_SCHEMA_UNSUPPORTED")?)?,
                ident(c["table"].as_str().ok_or("RESTORE_SCHEMA_UNSUPPORTED")?)?
            ),
        )
        .await?;
        if let Some(t) = c["compressed_table"].as_str() {
            let n = count(
                &legacy,
                &format!(
                    "SELECT coalesce(sum(_ts_meta_count),0)::bigint FROM {}.{}",
                    ident(
                        c["compressed_schema"]
                            .as_str()
                            .ok_or("RESTORE_SCHEMA_UNSUPPORTED")?
                    )?,
                    ident(t)?
                ),
            )
            .await?;
            compressed += n;
            physical += n;
        }
    }
    if physical != count(&legacy, "SELECT count(*) FROM public.check_history").await? {
        return Err("RESTORE_COMPRESSED_HISTORY_MISMATCH");
    }
    let specs: Vec<Value> = serde_json::from_str(include_str!("import-schema.json"))
        .map_err(|_| "RESTORE_SCHEMA_UNSUPPORTED")?;
    let actual=value(&legacy,"SELECT json_object_agg(table_name,cols) FROM (SELECT table_name,json_agg(column_name) cols FROM information_schema.columns WHERE table_schema='public' GROUP BY table_name)s").await?;
    let mut metadata = serde_json::Map::new();
    let mut counts = serde_json::Map::new();
    for spec in &specs {
        let table = spec["name"].as_str().ok_or("RESTORE_SCHEMA_UNSUPPORTED")?;
        let cols = spec["columns"]
            .as_array()
            .ok_or("RESTORE_SCHEMA_UNSUPPORTED")?;
        let found = actual[table]
            .as_array()
            .ok_or("RESTORE_SCHEMA_UNSUPPORTED")?;
        if found.iter().any(|c| !cols.iter().any(|e| e["name"] == *c)) {
            return Err("RESTORE_SCHEMA_UNSUPPORTED");
        }
        let mut projection = Vec::new();
        for c in cols {
            let name = c["name"].as_str().ok_or("RESTORE_SCHEMA_UNSUPPORTED")?;
            if found.contains(&c["name"]) {
                projection.push(ident(name)?)
            } else if table == "monitored_domains"
                && (c["nullable"] == true || ["is_public", "is_active", "in_use"].contains(&name))
            {
                projection.push(format!(
                    "{} AS {}",
                    if ["is_public", "is_active", "in_use"].contains(&name) {
                        "TRUE"
                    } else {
                        "NULL"
                    },
                    ident(name)?
                ))
            } else {
                return Err("RESTORE_SCHEMA_UNSUPPORTED");
            }
        }
        counts.insert(
            table.into(),
            json!(
                count(
                    &legacy,
                    &format!("SELECT count(*) FROM public.{}", ident(table)?)
                )
                .await?
            ),
        );
        metadata.insert(table.into(),if table=="check_history"{json!([])}else{value(&legacy,&format!("SELECT coalesce(json_agg(to_jsonb(t)),'[]') FROM (SELECT {} FROM public.{}) t",projection.join(","),ident(table)?)).await?});
    }
    if let Some(rows) = metadata.get_mut("app_config").and_then(Value::as_array_mut) {
        rows.retain(|r| r["key"] != "telegram_alert_cooldown")
    }
    let naive:Vec<String>=sqlx::query_scalar("SELECT table_name||'.'||column_name FROM information_schema.columns WHERE table_schema='public' AND data_type='timestamp without time zone'").fetch_all(&legacy).await.map_err(|_|"RESTORE_SQL_FAILED")?;
    let mut zones = serde_json::Map::new();
    for s in &specs {
        for c in s["columns"]
            .as_array()
            .ok_or("RESTORE_SCHEMA_UNSUPPORTED")?
        {
            let key = format!(
                "{}.{}",
                s["name"].as_str().unwrap_or_default(),
                c["name"].as_str().unwrap_or_default()
            );
            if c["kind"] == "TIMESTAMPTZ" && naive.contains(&key) {
                zones.insert(key, json!("Asia/Jakarta"));
            }
        }
    }
    let bounds=value(&legacy,"SELECT json_build_object('first',min(checked_at),'last',max(checked_at)) FROM check_history").await?;
    let filename = state["filename"].as_str().unwrap_or_default();
    let stamp = filename
        .strip_prefix("netwatch-backup-")
        .and_then(|s| s.strip_suffix(".dump"))
        .and_then(|s| NaiveDateTime::parse_from_str(s, "%Y%m%d-%H%M%S").ok())
        .map(|s| s.and_utc().to_rfc3339());
    let captured = stamp
        .or_else(|| bounds["last"].as_str().and_then(|s| utc(s).ok()))
        .unwrap_or_else(|| Utc::now().to_rfc3339());
    let doc = json!({"format_version":1,"source_commit":"8d7cb4aa9e36efadc8c7040c2f7b7cd7e2ef9701","captured_at":captured,"consistent_snapshot":true,"naive_timezones":zones,"role_mapping":{},"reviewed_status_values":{},"tables":metadata});
    if serde_json::to_vec(&doc)
        .map_err(|_| "RESTORE_METADATA_TOO_LARGE")?
        .len()
        > 50 * 1024 * 1024
    {
        return Err("RESTORE_METADATA_TOO_LARGE");
    }
    write(&work.join("metadata.json"), &doc)?;
    let history = work.join("history.ndjson");
    let (rows, bytes, digest) = export_rows(
        &legacy,
        "SELECT row_to_json(h) FROM public.check_history h ORDER BY id,checked_at",
        &history,
    )
    .await?;
    if rows != physical {
        tracing::warn!(
            rows,
            physical,
            "restore export row count differs from physical row count"
        );
        return Err("RESTORE_HISTORY_MISMATCH");
    }
    write(
        &work.join("manifest.json"),
        &json!({"format_version":2,"metadata_file":"metadata.json","history_file":"history.ndjson","history_rows":rows,"history_bytes":bytes,"history_sha256":digest}),
    )?;
    legacy.close().await;
    phase(&path, state, "importing")?;
    if separated {
        crate::database::create_staging(admin, &target, true)
            .await
            .map_err(|_| "RESTORE_CREATE_FAILED")?;
    } else {
        sql(
            admin,
            &format!("CREATE DATABASE {} TEMPLATE template0", ident(&target)?),
        )
        .await?;
    }
    let dest = pool_for(&target, false, separated).await?;
    crate::database::MIGRATOR
        .run(&dest)
        .await
        .map_err(|_| "RESTORE_MIGRATION_FAILED")?;
    let security = crate::config::SecuritySettings::load()?;
    let configuration = crate::configuration::ConfigurationService::new(
        security.master_key,
        security.master_key_id,
    )?;
    let manifest = work.join("manifest.json");
    let (prepared, stream) =
        crate::importer::prepare_stream(&manifest).map_err(|_| "RESTORE_IMPORT_INVALID")?;
    let imported = crate::importer::apply_stream(&dest, prepared, &configuration, &stream)
        .await
        .map_err(|_| "RESTORE_IMPORT_FAILED")?;
    phase(&path, state, "verifying")?;
    let imported_rows = count(&dest, "SELECT count(*) FROM check_history").await?;
    if imported_rows != rows {
        tracing::warn!(
            imported_rows,
            rows,
            "restore import row count differs from export row count"
        );
        return Err("RESTORE_HISTORY_MISMATCH");
    }
    let cols = specs
        .iter()
        .find(|s| s["name"] == "check_history")
        .and_then(|s| s["columns"].as_array())
        .ok_or("RESTORE_SCHEMA_UNSUPPORTED")?;
    let projection = cols
        .iter()
        .map(|c| ident(c["name"].as_str().unwrap_or_default()))
        .collect::<Result<Vec<_>>>()?
        .join(",");
    export_rows(&dest,&format!("SELECT row_to_json(h) FROM (SELECT {projection} FROM check_history ORDER BY id,checked_at) h"),&work.join("restored.ndjson")).await?;
    compare(&history, &work.join("restored.ndjson"), cols, rows)?;
    sql(&dest, include_str!("legacy-latest-index.sql")).await?;
    sql(&dest,"UPDATE app_config SET value='false' WHERE key IN ('telegram_alerts_enabled','auto_backup_on_startup'); UPDATE config_state SET revision=revision+1").await?;
    let held=value(&dest,"SELECT json_build_object('pending',count(*) FILTER(WHERE status IS DISTINCT FROM 'sent'),'held',count(*) FILTER(WHERE status IS DISTINCT FROM 'sent' AND import_hold)) FROM alert_outbox").await?;
    if held["pending"] != held["held"] {
        return Err("RESTORE_OUTBOX_MISMATCH");
    }
    let date = |v: &Value| v.as_str().map(utc).transpose();
    state["result"] = json!({"database":target,"history_rows":rows,"domains":counts["monitored_domains"],"users":counts["users"],"first_checked_at":date(&bounds["first"])? ,"last_checked_at":date(&bounds["last"])? ,"history_content_verified":true,"pending_outbox_held":true,"source_physical_history_rows":physical,"compressed_history_rows":compressed,"import_decisions":imported.decisions});
    if separated {
        crate::database::grant_runtime(&dest)
            .await
            .map_err(|_| "RUNTIME_GRANTS_FAILED")?;
    }
    dest.close().await;
    phase(&path, state, "ready")
}
pub async fn restore(id: Uuid) -> Result<()> {
    let admin = pool("postgres").await?;
    let dir = root()?.join("netwatch-restore").join(id.to_string());
    let mut state = read(&dir.join("status.json"))?;
    let outcome = perform(id, &admin, &mut state).await;
    if let Err(code) = outcome {
        state["failed_step"] = state["phase"].clone();
        state["phase"] = json!("failed");
        state["error_code"] = json!(code);
        write(&dir.join("status.json"), &state)?;
    }
    let (source, target) = names(id);
    drop_owned(&admin, &source).await?;
    if outcome.is_err() {
        drop_owned(&admin, &target).await?;
    }
    if dir.join("work").exists() {
        fs::remove_dir_all(dir.join("work")).map_err(|_| "RESTORE_CLEANUP_FAILED")?
    }
    if dir.join("upload.dump").exists() {
        fs::remove_file(dir.join("upload.dump")).map_err(|_| "RESTORE_CLEANUP_FAILED")?
    }
    admin.close().await;
    outcome
}
pub(crate) async fn audit_stage(
    source: &PgPool,
    id: Uuid,
    actor: &str,
    status: &Value,
    failure: Option<&'static str>,
) -> Result<()> {
    let (_, target) = names(id);
    let verified = status["result"]["history_content_verified"] == true;
    let details = if let Some(code) = failure {
        json!({"outcome":"failed","error_code":code,"changed":{"target":target}})
    } else if verified {
        json!({"outcome":"succeeded","changed":{"target":target,"history_rows":status["result"]["history_rows"].as_i64(),"verified":true}})
    } else {
        return Ok(());
    };
    crate::audit::restore_milestone(source, actor, "backup.netwatch.stage", id, &details)
        .await
        .map_err(|_| "RESTORE_AUDIT_FAILED")
}

async fn audit_recovery_stage(dir: &Path, id: Uuid, state: &Value, failure: Option<&'static str>) {
    let Ok(receipt) = read(&dir.join("upload-audit.json")) else {
        return;
    };
    let (Some(actor), Some(database)) = (receipt["actor"].as_str(), receipt["database"].as_str())
    else {
        return;
    };
    let result = async {
        let source = pool_for(database, true, false).await?;
        audit_stage(&source, id, actor, state, failure).await
    };
    if !matches!(
        tokio::time::timeout(Duration::from_secs(2), result).await,
        Ok(Ok(()))
    ) {
        tracing::warn!(event = "audit_persistence_failed", %id, audit_action = "backup.netwatch.stage");
    }
}

pub async fn recover() -> Result<()> {
    let pending = root()?.join("netwatch-restore/pending.json");
    if !pending.exists() {
        return Ok(());
    }
    let v = read(&pending);
    let id = v
        .ok()
        .and_then(|v| v["job_id"].as_str().and_then(|s| Uuid::parse_str(s).ok()));
    let Some(id) = id else {
        fs::remove_file(pending).map_err(|_| "RESTORE_RECOVERY_FAILED")?;
        return Ok(());
    };
    let dir = root()?.join("netwatch-restore").join(id.to_string());
    let path = dir.join("status.json");
    let mut state = if path.exists() {
        read(&path)?
    } else {
        fs::create_dir_all(&dir).map_err(|_| "RESTORE_RECOVERY_FAILED")?;
        json!({"job_id":id,"phase":"queued"})
    };
    let (source, target) = names(id);
    let active = root()?.join("ui-active-database.json");
    let switched = active.exists() && read(&active)?["database"] == target;
    if !switched && state["phase"] == "ready" {
        audit_recovery_stage(&dir, id, &state, None).await;
        return Ok(());
    }
    let admin = pool("postgres").await?;
    if switched {
        let receipt = read(&dir.join("activation-audit.json")).unwrap_or_default();
        let actor = receipt["actor"].as_str().unwrap_or("restore-worker");
        let destination = pool_for(&target, true, false).await?;
        if crate::database::separated_recovery() {
            let sealed: bool = sqlx::query_scalar(
                "SELECT datdba='appmon_database_owner'::regrole FROM pg_database WHERE datname=current_database()",
            ).fetch_one(&destination).await.map_err(|_| "RESTORE_HANDOFF_FAILED")?;
            if !sealed {
                let owner = pool_for(&target, false, true).await?;
                crate::database::seal_destination(&owner)
                    .await
                    .map_err(|_| "RESTORE_HANDOFF_FAILED")?;
            }
        }
        crate::audit::restore_milestone(&destination, actor, "backup.netwatch.complete", id,
            &json!({"outcome":"succeeded","changed":{"active_database":target,"phase":"completed"}}))
            .await.map_err(|_| "RESTORE_AUDIT_FAILED")?;
        audit_recovery_stage(&dir, id, &state, None).await;
        state["phase"] = json!("completed");
    } else {
        let code = if state["phase"] == "failed" && state["error_code"] != "RESTORE_INTERRUPTED" {
            "RESTORE_WORKER_FAILED"
        } else {
            "RESTORE_INTERRUPTED"
        };
        if state["phase"] != "failed" {
            state["phase"] = json!("failed");
            state["error_code"] = json!("RESTORE_INTERRUPTED");
        }
        audit_recovery_stage(&dir, id, &state, Some(code)).await;
        drop_owned(&admin, &target).await?;
    }
    write(&path, &state)?;
    drop_owned(&admin, &source).await?;
    if dir.join("work").exists() {
        fs::remove_dir_all(dir.join("work")).map_err(|_| "RESTORE_CLEANUP_FAILED")?
    }
    if dir.join("upload.dump").exists() {
        fs::remove_file(dir.join("upload.dump")).map_err(|_| "RESTORE_CLEANUP_FAILED")?
    }
    fs::remove_file(pending).map_err(|_| "RESTORE_RECOVERY_FAILED")?;
    admin.close().await;
    Ok(())
}
pub async fn serve(cancel: tokio_util::sync::CancellationToken) -> Result<()> {
    if !crate::database::separated_recovery()
        || crate::database::role_url("APPMON_RECOVERY_DATABASE_URL_FILE")?.is_none()
    {
        return Err("RESTORE_RECOVERY_ROLE_REQUIRED");
    }
    let root = root()?.join("netwatch-restore");
    let pending = root.join("pending.json");
    let mut startup = true;
    loop {
        if cancel.is_cancelled() {
            return Ok(());
        }
        if !pending.exists() {
            startup = false;
        } else if let Err(code) = service_tick(&root, startup).await {
            tracing::warn!(code, "restore service will retry");
        } else {
            startup = false;
        }
        tokio::select! {
            _ = cancel.cancelled() => return Ok(()),
            _ = tokio::time::sleep(Duration::from_millis(250)) => {}
        }
    }
}

async fn service_tick(root: &Path, startup: bool) -> Result<()> {
    let pending = root.join("pending.json");
    let reservation = read(&pending)?;
    let id = reservation["job_id"]
        .as_str()
        .and_then(|value| Uuid::parse_str(value).ok())
        .ok_or("RESTORE_STATE_INVALID")?;
    let dir = root.join(id.to_string());
    let path = dir.join("status.json");
    let mut state = read(&path)?;
    let (_, target) = names(id);
    let active = root
        .parent()
        .ok_or("RESTORE_DIRECTORY_INVALID")?
        .join("ui-active-database.json");
    if active.exists() && read(&active)?["database"] == target {
        return recover().await;
    }
    if state["phase"] == "cancelled" {
        fs::remove_file(&pending).map_err(|_| "RESTORE_CLEANUP_FAILED")?;
    } else if state["phase"] == "queued" && dir.join("dispatch.json").exists() {
        let result = restore(id).await;
        let latest = read(&path)?;
        audit_recovery_stage(
            &dir,
            id,
            &latest,
            result.err().map(|_| "RESTORE_WORKER_FAILED"),
        )
        .await;
        if result.is_err() {
            recover().await?;
        }
    } else if state["phase"] == "ready" && dir.join("discard.json").exists() {
        let admin = pool("postgres").await?;
        drop_owned(&admin, &target).await?;
        state["phase"] = json!("cancelled");
        let upload_receipt = read(&dir.join("upload-audit.json"))?;
        let discard_receipt = read(&dir.join("discard.json"))?;
        let source = pool_for(
            upload_receipt["database"]
                .as_str()
                .ok_or("RESTORE_STATE_INVALID")?,
            true,
            false,
        )
        .await?;
        let actor = discard_receipt["actor"]
            .as_str()
            .ok_or("RESTORE_STATE_INVALID")?;
        crate::audit::restore_milestone(&source, actor, "backup.netwatch.discard.completed", id,
            &json!({"outcome":"succeeded","changed":{"removed_database":target,"phase":"cancelled"}}))
            .await.map_err(|_| "RESTORE_AUDIT_FAILED")?;
        write(&path, &state)?;
        fs::remove_file(&pending).map_err(|_| "RESTORE_CLEANUP_FAILED")?;
    } else if (startup && state["phase"] != "queued") || state["phase"] == "failed" {
        recover().await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mapping_and_identifiers() {
        assert_eq!(
            utc("2026-12-15T13:53:00").unwrap(),
            utc("2026-12-15T06:53:00Z").unwrap()
        );
        assert!(ident("x;DROP DATABASE appmon").is_err());
        assert!(ident("_hyper_1_2_chunk").is_ok());
    }
}
