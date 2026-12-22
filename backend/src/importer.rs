use crate::{
    auth::AccountRole,
    configuration::{self, ConfigurationService},
    domains,
};
use chrono::{DateTime, NaiveDate, NaiveDateTime, SecondsFormat, TimeZone, Utc};
use futures_util::TryStreamExt;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use std::collections::{BTreeMap, BTreeSet};
use std::{
    fs::File,
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
};
use uuid::Uuid;

const BASELINE_COMMIT: &str = "8d7cb4aa9e36efadc8c7040c2f7b7cd7e2ef9701";
const MAX_SNAPSHOT_BYTES: usize = 50 * 1024 * 1024;

#[derive(Debug, Serialize)]
pub struct ImportError {
    pub code: &'static str,
    pub table: Option<String>,
    pub column: Option<String>,
}
impl std::fmt::Display for ImportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.code)?;
        if let Some(table) = &self.table {
            write!(f, " ({table})")?;
        }
        if let Some(column) = &self.column {
            write!(f, " ({column})")?;
        }
        Ok(())
    }
}
impl std::error::Error for ImportError {}
fn issue(code: &'static str, table: &str, column: &str) -> ImportError {
    ImportError {
        code,
        table: (!table.is_empty()).then(|| table.into()),
        column: (!column.is_empty()).then(|| column.into()),
    }
}
#[derive(Deserialize)]
struct TableSpec {
    name: String,
    columns: Vec<ColumnSpec>,
    primary_key: Vec<String>,
    unique_sets: Vec<Vec<String>>,
}
#[derive(Deserialize)]
struct ColumnSpec {
    name: String,
    kind: String,
    nullable: bool,
    naive_source: bool,
    unique: bool,
    foreign_keys: Vec<String>,
}
fn schema() -> Vec<TableSpec> {
    serde_json::from_str(include_str!("import-schema.json"))
        .expect("compiled source inventory is valid")
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RoleMapping {
    pub role: String,
    pub is_active: bool,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Snapshot {
    format_version: u32,
    source_commit: String,
    captured_at: String,
    consistent_snapshot: bool,
    #[serde(default)]
    naive_timezones: BTreeMap<String, String>,
    #[serde(default)]
    role_mapping: BTreeMap<String, RoleMapping>,
    #[serde(default)]
    reviewed_status_values: BTreeMap<String, Vec<String>>,
    tables: BTreeMap<String, Vec<Map<String, Value>>>,
}
#[derive(Clone, Debug, Serialize)]
pub struct ImportReport {
    pub source_commit: String,
    pub captured_at: String,
    pub source_table_counts: BTreeMap<String, usize>,
    pub table_counts: BTreeMap<String, usize>,
    pub decisions: Vec<String>,
    pub applied: bool,
}
// Deliberately not Debug/Serialize: prepared rows include password hashes and imported secrets.
pub struct PreparedImport {
    tables: BTreeMap<String, Vec<Map<String, Value>>>,
    report: ImportReport,
}
impl PreparedImport {
    pub fn report(&self) -> &ImportReport {
        &self.report
    }
}

fn timestamp(
    value: &str,
    timezone: Option<&String>,
    table: &str,
    column: &str,
) -> Result<String, ImportError> {
    let utc = if let Ok(value) = DateTime::parse_from_rfc3339(value) {
        value.with_timezone(&Utc)
    } else {
        let naive = NaiveDateTime::parse_from_str(value, "%Y-%m-%dT%H:%M:%S%.f")
            .or_else(|_| NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S%.f"))
            .map_err(|_| issue("INVALID_TIMESTAMP", table, column))?;
        let zone: chrono_tz::Tz = timezone
            .ok_or_else(|| issue("NAIVE_TIMEZONE_REQUIRED", table, column))?
            .parse()
            .map_err(|_| issue("INVALID_TIMEZONE", table, column))?;
        zone.from_local_datetime(&naive)
            .single()
            .ok_or_else(|| issue("AMBIGUOUS_LOCAL_TIME", table, column))?
            .with_timezone(&Utc)
    };
    Ok(utc.to_rfc3339_opts(SecondsFormat::Micros, true))
}
fn validate_value(
    value: &mut Value,
    column: &ColumnSpec,
    table: &str,
    timezones: &BTreeMap<String, String>,
) -> Result<(), ImportError> {
    let fail = |code| issue(code, table, &column.name);
    if value.is_null() {
        return if column.nullable {
            Ok(())
        } else {
            Err(fail("NULL_NOT_ALLOWED"))
        };
    }
    match column.kind.as_str() {
        "INTEGER" => {
            let n = value.as_i64().ok_or_else(|| fail("INVALID_INTEGER"))?;
            if n < i32::MIN as i64
                || n > i32::MAX as i64
                || (column.name == "id" && (n < 1 || n == i32::MAX as i64))
            {
                return Err(fail("INTEGER_OUT_OF_RANGE"));
            }
        }
        "BOOLEAN" => {
            if !value.is_boolean() {
                return Err(fail("INVALID_BOOLEAN"));
            }
        }
        "DOUBLE PRECISION" => {
            if value.as_f64().is_none_or(|n| !n.is_finite()) {
                return Err(fail("INVALID_NUMBER"));
            }
        }
        "JSONB" => {}
        "UUID" => {
            let id = value
                .as_str()
                .and_then(|s| Uuid::parse_str(s).ok())
                .ok_or_else(|| fail("INVALID_UUID"))?;
            *value = Value::String(id.to_string());
        }
        "DATE" => {
            let date = value
                .as_str()
                .and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
                .ok_or_else(|| fail("INVALID_DATE"))?;
            *value = Value::String(date.to_string());
        }
        "TIMESTAMPTZ" => {
            let raw = value.as_str().ok_or_else(|| fail("INVALID_TIMESTAMP"))?;
            *value = Value::String(timestamp(
                raw,
                timezones.get(&format!("{table}.{}", column.name)),
                table,
                &column.name,
            )?);
        }
        text => {
            let raw = value.as_str().ok_or_else(|| fail("INVALID_STRING"))?;
            if raw.contains('\0') {
                return Err(fail("INVALID_STRING"));
            }
            if text.starts_with("VARCHAR(") {
                let limit: usize = text[8..text.len() - 1].parse().expect("compiled length");
                if raw.chars().count() > limit {
                    return Err(fail("STRING_TOO_LONG"));
                }
            }
        }
    }
    Ok(())
}
fn validate_uniques(
    tables: &BTreeMap<String, Vec<Map<String, Value>>>,
    specs: &[TableSpec],
) -> Result<(), ImportError> {
    for table in specs {
        let sets = std::iter::once(table.primary_key.clone())
            .chain(table.unique_sets.clone())
            .chain(
                table
                    .columns
                    .iter()
                    .filter(|c| c.unique)
                    .map(|c| vec![c.name.clone()]),
            );
        for columns in sets {
            let mut keys = BTreeSet::new();
            for row in &tables[&table.name] {
                if columns.iter().any(|c| row[c].is_null()) {
                    continue;
                }
                let key =
                    serde_json::to_string(&columns.iter().map(|c| &row[c]).collect::<Vec<_>>())
                        .expect("JSON values");
                if !keys.insert(key) {
                    return Err(issue("DUPLICATE_IDENTITY", &table.name, &columns.join(",")));
                }
            }
        }
        for column in &table.columns {
            for reference in &column.foreign_keys {
                let (parent, key) = reference.split_once('.').expect("compiled reference");
                let parent_ids: BTreeSet<_> =
                    tables[parent].iter().map(|r| r[key].to_string()).collect();
                if tables[&table.name].iter().any(|row| {
                    !row[&column.name].is_null()
                        && !parent_ids.contains(&row[&column.name].to_string())
                }) {
                    return Err(issue("FOREIGN_KEY_MISSING", &table.name, &column.name));
                }
            }
        }
    }
    Ok(())
}
fn known_status(table: &str, column: &str) -> Option<&'static [&'static str]> {
    match (table, column) {
        ("agents", "status") => Some(&["online", "offline", "pending"]),
        ("scan_jobs", "status") => {
            Some(&["pending", "running", "completed", "failed", "cancelled"])
        }
        ("scan_results", "status") => Some(&[
            "pending",
            "fp",
            "whitelist",
            "acknowledge",
            "acknowledged",
            "quarantined",
        ]),
        ("alert_outbox", "status") => Some(&["pending", "sent", "failed"]),
        ("alert_outbox", "severity") => Some(&["critical", "high", "info"]),
        ("scan_results", "risk_level") => Some(&["clean", "low", "medium", "high", "critical"]),
        ("backup_log", "status") => Some(&["success", "failed", "pending", "completed", "running"]),
        _ => None,
    }
}

pub fn parse_snapshot(bytes: &[u8]) -> Result<PreparedImport, ImportError> {
    if bytes.len() > MAX_SNAPSHOT_BYTES {
        return Err(issue("SNAPSHOT_TOO_LARGE", "", ""));
    }
    let mut snapshot: Snapshot =
        serde_json::from_slice(bytes).map_err(|_| issue("INVALID_SNAPSHOT", "", ""))?;
    if snapshot.format_version != 1
        || snapshot.source_commit != BASELINE_COMMIT
        || !snapshot.consistent_snapshot
    {
        return Err(issue("UNREVIEWED_SNAPSHOT_MANIFEST", "", ""));
    }
    DateTime::parse_from_rfc3339(&snapshot.captured_at)
        .map_err(|_| issue("INVALID_CAPTURE_TIME", "", ""))?;
    let source_table_counts = snapshot
        .tables
        .iter()
        .map(|(k, v)| (k.clone(), v.len()))
        .collect();
    let captured = DateTime::parse_from_rfc3339(&snapshot.captured_at).expect("capture validated");
    let specs = schema();
    let names: BTreeSet<_> = specs.iter().map(|s| s.name.as_str()).collect();
    if snapshot
        .tables
        .keys()
        .map(String::as_str)
        .collect::<BTreeSet<_>>()
        != names
    {
        return Err(issue("TABLE_SET_MISMATCH", "", ""));
    }
    for (key, timezone) in &snapshot.naive_timezones {
        let valid = specs.iter().any(|t| {
            t.columns
                .iter()
                .any(|c| c.kind == "TIMESTAMPTZ" && key == &format!("{}.{}", t.name, c.name))
        });
        if !valid || timezone.parse::<chrono_tz::Tz>().is_err() {
            return Err(issue("INVALID_TIMEZONE_MAPPING", "", ""));
        }
    }
    for (legacy, mapping) in &snapshot.role_mapping {
        let source = AccountRole::parse(legacy);
        let target = AccountRole::parse(&mapping.role);
        if legacy.is_empty() || target.is_none() {
            return Err(issue("INVALID_ROLE_MAPPING", "users", "role"));
        }
        if (target == Some(AccountRole::Administrator)
            && source != Some(AccountRole::Administrator))
            || (source.is_none() && mapping.is_active)
        {
            return Err(issue("ROLE_MAPPING_PRIVILEGE_EXPANSION", "users", "role"));
        }
    }
    for (path, values) in &snapshot.reviewed_status_values {
        let valid = specs.iter().any(|t| {
            t.columns.iter().any(|c| {
                known_status(&t.name, &c.name).is_some()
                    && path == &format!("{}.{}", t.name, c.name)
            })
        });
        if !valid || values.len() > 100 {
            return Err(issue("INVALID_STATUS_REVIEW", "", ""));
        }
    }
    let mut decisions = vec!["Source manifest is asserted by the exporter; this does not prove production snapshot identity.".into(), "Imported sender/retention/agent workers remain inactive; no queued notification is sent by this CLI. Earlier domain lifecycle is unknown; only capture-time state is seeded. Imported non-sent outbox rows are held for operator reconciliation before any sender may use them.".into()];
    let mut mapped_roles = 0usize;
    let mut disabled_roles = 0usize;
    let mut canonicalized = 0usize;
    let mut naive_mapped = 0usize;
    let mut reviewed_statuses = 0usize;
    for table in &specs {
        let required: BTreeSet<_> = table.columns.iter().map(|c| c.name.as_str()).collect();
        for row in snapshot
            .tables
            .get_mut(&table.name)
            .expect("validated table")
        {
            if row.keys().map(String::as_str).collect::<BTreeSet<_>>() != required {
                return Err(issue("COLUMN_SET_MISMATCH", &table.name, ""));
            }
            for column in &table.columns {
                let value = row.get_mut(&column.name).expect("validated column");
                if (column.kind == "TIMESTAMPTZ" || column.naive_source)
                    && value
                        .as_str()
                        .is_some_and(|s| DateTime::parse_from_rfc3339(s).is_err())
                {
                    naive_mapped += 1;
                }
                validate_value(value, column, &table.name, &snapshot.naive_timezones)?;
                if let Some(allowed) = known_status(&table.name, &column.name)
                    && let Some(status) = value.as_str()
                    && !allowed.contains(&status)
                {
                    if !snapshot
                        .reviewed_status_values
                        .get(&format!("{}.{}", table.name, column.name))
                        .is_some_and(|v| v.iter().any(|v| v == status))
                    {
                        return Err(issue(
                            "UNKNOWN_STATUS_REQUIRES_REVIEW",
                            &table.name,
                            &column.name,
                        ));
                    }
                    reviewed_statuses += 1;
                }
                if column.name == "domain" {
                    let raw = value.as_str().expect("domain validated string");
                    let canonical = domains::canonicalize(raw)
                        .map_err(|_| issue("INVALID_DOMAIN", &table.name, "domain"))?;
                    if canonical != raw {
                        canonicalized += 1;
                    }
                    *value = Value::String(canonical);
                }
            }
            if table.name == "monitored_domains" {
                if DateTime::parse_from_rfc3339(row["added_at"].as_str().expect("timestamp"))
                    .expect("timestamp validated")
                    > captured
                {
                    return Err(issue(
                        "CAPTURE_PRECEDES_DOMAIN_CREATION",
                        &table.name,
                        "added_at",
                    ));
                }
                if let Some(interval) = row["scan_interval_override"].as_i64()
                    && !(60..=86400).contains(&interval)
                {
                    return Err(issue(
                        "INVALID_INTERVAL",
                        &table.name,
                        "scan_interval_override",
                    ));
                }
                if !row["environment"].is_null()
                    && !row["environment"].as_str().is_some_and(|environment| {
                        environment.is_empty()
                            || crate::domains::DOMAIN_ENVIRONMENTS.contains(&environment)
                    })
                {
                    return Err(issue("INVALID_ENVIRONMENT", &table.name, "environment"));
                }
            }
            if table.name == "users" {
                if !crate::auth::valid_username(
                    row["username"].as_str().expect("validated username"),
                ) {
                    return Err(issue("UNSUPPORTED_USERNAME", "users", "username"));
                }
                let role = row["role"].as_str().expect("validated role").to_owned();
                if let Some(mapping) = snapshot.role_mapping.get(&role) {
                    row.insert("role".into(), Value::String(mapping.role.clone()));
                    // Mapping cannot reactivate a disabled legacy account.
                    row.insert(
                        "is_active".into(),
                        Value::Bool(mapping.is_active && row["is_active"] == true),
                    );
                    mapped_roles += 1;
                } else if AccountRole::parse(&role).is_none() {
                    row.insert("role".into(), Value::String("user".into()));
                    row.insert("is_active".into(), Value::Bool(false));
                    disabled_roles += 1;
                }
                let hash = row["password_hash"].as_str().expect("validated hash");
                let cost = hash.get(4..6).and_then(|s| s.parse::<u32>().ok());
                if hash.len() != 60
                    || !["$2a$", "$2b$", "$2y$"].iter().any(|p| hash.starts_with(p))
                    || !cost.is_some_and(|n| (4..=14).contains(&n))
                    || hash.as_bytes().get(6) != Some(&b'$')
                    || !hash.as_bytes()[7..].iter().all(|&b| {
                        b"./ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789"
                            .contains(&b)
                    })
                {
                    return Err(issue("UNSUPPORTED_PASSWORD_HASH", "users", "password_hash"));
                }
            }
        }
    }
    decisions.extend([format!("Canonicalized domain fields: {canonicalized}"), format!("Explicitly mapped naive timestamps: {naive_mapped}"), format!("Reviewed role mappings: {mapped_roles}; unsupported roles disabled as user: {disabled_roles}"), format!("Explicitly reviewed unusual status fields preserved: {reviewed_statuses}")]);
    validate_uniques(&snapshot.tables, &specs)?;
    normalize_config(&mut snapshot.tables, &mut decisions)?;
    if !snapshot.tables["users"]
        .iter()
        .any(|r| r["role"] == "admin" && r["is_active"] == true)
    {
        decisions.push(
            "No active imported admin; explicit bootstrap is required before API use.".into(),
        );
    }
    let table_counts = snapshot
        .tables
        .iter()
        .map(|(k, v)| (k.clone(), v.len()))
        .collect();
    Ok(PreparedImport {
        tables: snapshot.tables,
        report: ImportReport {
            source_commit: snapshot.source_commit,
            captured_at: snapshot.captured_at,
            source_table_counts,
            table_counts,
            decisions,
            applied: false,
        },
    })
}
fn normalize_config(
    tables: &mut BTreeMap<String, Vec<Map<String, Value>>>,
    decisions: &mut Vec<String>,
) -> Result<(), ImportError> {
    let mut merged = configuration::default_settings();
    for row in tables.get_mut("app_config").expect("table present") {
        let key = row["key"].as_str().expect("validated key").to_owned();
        if !merged.contains_key(&key) && !configuration::SECRET_KEYS.contains(&key.as_str()) {
            return Err(issue("UNKNOWN_CONFIG_KEY", "app_config", "key"));
        }
        let raw = row["value"].as_str().expect("validated text");
        let mut value: Value = serde_json::from_str(raw)
            .map_err(|_| issue("INVALID_CONFIG_JSON", "app_config", &key))?;
        if configuration::SECRET_KEYS.contains(&key.as_str()) {
            if value.as_str().is_none_or(|s| {
                s.len() > 4096 || (!s.trim().is_empty() && !configuration::validate_secret(s))
            }) {
                return Err(issue("INVALID_SECRET", "app_config", &key));
            }
        } else {
            if !merged.contains_key(&key) {
                return Err(issue("UNKNOWN_CONFIG_KEY", "app_config", "key"));
            }
            if key == "security_scan_ports"
                && let Some(ports) = value.as_array_mut()
            {
                for port in ports {
                    if port.is_i64() || port.is_u64() {
                        *port = serde_json::json!({"port":port.clone(),"name":"Unknown","severity":"high"});
                        decisions.push("Converted legacy integer security_scan_ports entry to a PortConfig object.".into());
                    }
                }
            }
            let cap = match key.as_str() {
                "scheduler_max_concurrent" | "scheduler_min_concurrent" => Some(8),
                "bulk_max_concurrent" => Some(2),
                "security_scan_max_concurrent" => Some(1),
                "security_path_scan_concurrent" | "security_port_scan_concurrent" => Some(4),
                _ => None,
            };
            if let (Some(cap), Some(n)) = (cap, value.as_i64())
                && n > cap
            {
                value = Value::from(cap);
                decisions.push(format!(
                    "Clamped legacy setting {key} to the agreed resource cap {cap}."
                ));
            }
            merged.insert(key.clone(), value.clone());
        }
        row.insert(
            "value".into(),
            Value::String(serde_json::to_string(&value).expect("JSON")),
        );
    }
    let min = merged
        .get("scheduler_min_concurrent")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let max = merged
        .get("scheduler_max_concurrent")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    if min > max && max > 0 {
        merged.insert("scheduler_min_concurrent".into(), Value::from(max));
        if let Some(row) = tables
            .get_mut("app_config")
            .unwrap()
            .iter_mut()
            .find(|r| r["key"] == "scheduler_min_concurrent")
        {
            row.insert("value".into(), Value::String(max.to_string()));
        } else {
            tables.get_mut("app_config").unwrap().push(
                serde_json::from_value(
                    serde_json::json!({"key":"scheduler_min_concurrent","value":max.to_string()}),
                )
                .expect("row"),
            );
        }
        decisions.push("Clamped scheduler_min_concurrent to the imported maximum.".into());
    }
    configuration::validate_settings(&merged)
        .map_err(|_| issue("INVALID_CONFIG_SETTINGS", "app_config", ""))?;
    Ok(())
}

pub async fn apply(
    pool: &PgPool,
    prepared: PreparedImport,
    configuration: &ConfigurationService,
) -> Result<ImportReport, ImportError> {
    apply_inner(pool, prepared, configuration, None).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StreamManifest {
    format_version: u32,
    metadata_file: String,
    history_file: String,
    history_rows: usize,
    history_bytes: u64,
    history_sha256: String,
}
pub struct HistoryStream {
    path: PathBuf,
    rows: usize,
    bytes: u64,
    sha256: String,
    timezones: BTreeMap<String, String>,
}
const MAX_HISTORY_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const MAX_HISTORY_ROW_BYTES: usize = 1024 * 1024;
fn private_regular(path: &Path, max: u64) -> Result<File, ImportError> {
    use std::os::unix::fs::OpenOptionsExt;
    let f = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .map_err(|_| issue("STREAM_FILE_UNAVAILABLE", "check_history", ""))?;
    let m = f
        .metadata()
        .map_err(|_| issue("STREAM_FILE_UNAVAILABLE", "check_history", ""))?;
    if !m.is_file() || m.len() > max {
        return Err(issue("STREAM_FILE_LIMIT", "check_history", ""));
    }
    Ok(f)
}
fn bounded_bytes(path: &Path, max: usize) -> Result<Vec<u8>, ImportError> {
    let mut b = Vec::new();
    private_regular(path, max as u64)?
        .take(max as u64 + 1)
        .read_to_end(&mut b)
        .map_err(|_| issue("STREAM_READ_FAILED", "", ""))?;
    if b.len() > max {
        return Err(issue("STREAM_FILE_LIMIT", "", ""));
    }
    Ok(b)
}
fn stream_row(
    mut row: Map<String, Value>,
    spec: &TableSpec,
    timezones: &BTreeMap<String, String>,
) -> Result<Map<String, Value>, ImportError> {
    if row.len() != spec.columns.len() || spec.columns.iter().any(|c| !row.contains_key(&c.name)) {
        return Err(issue("COLUMN_SET_MISMATCH", "check_history", ""));
    }
    for column in &spec.columns {
        let value = row.get_mut(&column.name).expect("columns checked");
        validate_value(value, column, "check_history", timezones)?;
        if column.name == "domain" {
            *value = Value::String(
                domains::canonicalize(value.as_str().expect("validated string"))
                    .map_err(|_| issue("INVALID_DOMAIN", "check_history", "domain"))?,
            );
        }
    }
    Ok(row)
}
struct HistoryReader {
    reader: BufReader<File>,
    digest: Sha256,
    bytes: u64,
    rows: usize,
}
impl HistoryReader {
    fn open(h: &HistoryStream) -> Result<Self, ImportError> {
        Ok(Self {
            reader: BufReader::with_capacity(
                64 * 1024,
                private_regular(&h.path, MAX_HISTORY_BYTES)?,
            ),
            digest: Sha256::new(),
            bytes: 0,
            rows: 0,
        })
    }
    fn next(
        &mut self,
        spec: &TableSpec,
        h: &HistoryStream,
    ) -> Result<Option<Map<String, Value>>, ImportError> {
        let mut line = Vec::new();
        self.reader
            .by_ref()
            .take(MAX_HISTORY_ROW_BYTES as u64 + 1)
            .read_until(b'\n', &mut line)
            .map_err(|_| issue("STREAM_READ_FAILED", "check_history", ""))?;
        if line.is_empty() {
            return Ok(None);
        }
        if line.len() > MAX_HISTORY_ROW_BYTES || line.last() != Some(&b'\n') {
            return Err(issue("STREAM_ROW_LIMIT_OR_TERMINATOR", "check_history", ""));
        }
        self.bytes += line.len() as u64;
        self.rows += 1;
        if self.bytes > h.bytes || self.rows > h.rows {
            return Err(issue("STREAM_MANIFEST_MISMATCH", "check_history", ""));
        }
        self.digest.update(&line);
        let row: Map<String, Value> = serde_json::from_slice(&line)
            .map_err(|_| issue("INVALID_STREAM_ROW", "check_history", ""))?;
        stream_row(row, spec, &h.timezones).map(Some)
    }
    fn finish(self, h: &HistoryStream) -> Result<(), ImportError> {
        if self.bytes != h.bytes
            || self.rows != h.rows
            || format!("{:x}", self.digest.finalize()) != h.sha256
        {
            return Err(issue("STREAM_MANIFEST_MISMATCH", "check_history", ""));
        }
        Ok(())
    }
}
pub fn prepare_stream(path: &Path) -> Result<(PreparedImport, HistoryStream), ImportError> {
    let m: StreamManifest = serde_json::from_slice(&bounded_bytes(path, 64 * 1024)?)
        .map_err(|_| issue("INVALID_STREAM_MANIFEST", "", ""))?;
    let filename = |s: &str| {
        !s.is_empty()
            && s.len() <= 128
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
            && s != "."
            && s != ".."
    };
    if m.format_version != 2
        || !filename(&m.metadata_file)
        || !filename(&m.history_file)
        || m.metadata_file == m.history_file
        || m.history_bytes > MAX_HISTORY_BYTES
        || m.history_rows > 10_000_000
        || m.history_sha256.len() != 64
        || !m
            .history_sha256
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(issue("INVALID_STREAM_MANIFEST", "", ""));
    }
    let parent = path
        .parent()
        .ok_or_else(|| issue("INVALID_STREAM_MANIFEST", "", ""))?;
    let metadata = bounded_bytes(&parent.join(m.metadata_file), MAX_SNAPSHOT_BYTES)?;
    let raw: Snapshot =
        serde_json::from_slice(&metadata).map_err(|_| issue("INVALID_SNAPSHOT", "", ""))?;
    let mut prepared = parse_snapshot(&metadata)?;
    if !prepared.tables["check_history"].is_empty() {
        return Err(issue(
            "STREAM_METADATA_HISTORY_NOT_EMPTY",
            "check_history",
            "",
        ));
    }
    let h = HistoryStream {
        path: parent.join(m.history_file),
        rows: m.history_rows,
        bytes: m.history_bytes,
        sha256: m.history_sha256,
        timezones: raw.naive_timezones,
    };
    let spec = schema()
        .into_iter()
        .find(|s| s.name == "check_history")
        .expect("history schema");
    let mut reader = HistoryReader::open(&h)?;
    while reader.next(&spec, &h)?.is_some() {}
    reader.finish(&h)?;
    prepared
        .report
        .source_table_counts
        .insert("check_history".into(), h.rows);
    prepared
        .report
        .table_counts
        .insert("check_history".into(), h.rows);
    prepared.report.decisions.push("History streamed with per-row validation, declared byte/row count and SHA256, <=1MiB line, <=128 rows/1MiB insert batch; one atomic import transaction. Duplicate identities checked by destination composite PK.".into());
    Ok((prepared, h))
}
async fn insert_history(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    h: &HistoryStream,
    spec: &TableSpec,
) -> Result<i64, ImportError> {
    let columns = spec
        .columns
        .iter()
        .map(|c| format!("\"{}\"", c.name))
        .collect::<Vec<_>>()
        .join(",");
    let query = format!(
        "INSERT INTO check_history ({columns}) SELECT {columns} FROM jsonb_populate_recordset(NULL::check_history,$1::jsonb)"
    );
    let mut r = HistoryReader::open(h)?;
    let mut batch = Vec::new();
    let mut bytes = 0;
    let mut max = 0;
    while let Some(row) = r.next(spec, h)? {
        max = max.max(row["id"].as_i64().expect("validated integer"));
        let row_bytes = serde_json::to_vec(&row).expect("JSON row").len();
        if row_bytes > MAX_HISTORY_ROW_BYTES {
            return Err(issue("STREAM_ROW_LIMIT_OR_TERMINATOR", "check_history", ""));
        }
        if !batch.is_empty() && (batch.len() >= 128 || bytes + row_bytes > 1024 * 1024) {
            sqlx::query(&query)
                .bind(sqlx::types::Json(&batch))
                .execute(&mut **tx)
                .await
                .map_err(|_| issue("IMPORT_ROW_FAILED", "check_history", ""))?;
            batch.clear();
            bytes = 0;
        }
        bytes += row_bytes;
        batch.push(row);
    }
    if !batch.is_empty() {
        sqlx::query(&query)
            .bind(sqlx::types::Json(&batch))
            .execute(&mut **tx)
            .await
            .map_err(|_| issue("IMPORT_ROW_FAILED", "check_history", ""))?;
    }
    r.finish(h)?;
    Ok(max)
}
pub async fn apply_stream(
    pool: &PgPool,
    prepared: PreparedImport,
    configuration: &ConfigurationService,
    history: &HistoryStream,
) -> Result<ImportReport, ImportError> {
    apply_inner(pool, prepared, configuration, Some(history)).await
}

async fn apply_inner(
    pool: &PgPool,
    mut prepared: PreparedImport,
    configuration: &ConfigurationService,
    history: Option<&HistoryStream>,
) -> Result<ImportReport, ImportError> {
    crate::storage_capacity::admit_workspace().map_err(|e| issue(e.code, "", ""))?;
    // Encrypt before acquiring locks. PreparedImport is consumed, preventing reuse after mutation.
    for row in prepared
        .tables
        .get_mut("app_config")
        .expect("validated table")
    {
        let name = row["key"].as_str().expect("key").to_owned();
        if configuration::SECRET_KEYS.contains(&name.as_str()) {
            let value: Value = serde_json::from_str(row["value"].as_str().expect("value"))
                .map_err(|_| issue("INVALID_SECRET", "app_config", "value"))?;
            let plain = value
                .as_str()
                .ok_or_else(|| issue("INVALID_SECRET", "app_config", "value"))?;
            let encoded = configuration
                .encrypt_secret(&name, plain)
                .map_err(|_| issue("SECRET_ENCRYPTION_FAILED", "app_config", "value"))?;
            row.insert("value".into(), Value::String(encoded));
        }
    }
    let specs = schema();
    let mut tx = pool
        .begin()
        .await
        .map_err(|_| issue("STORAGE_UNAVAILABLE", "", ""))?;
    sqlx::query("SET LOCAL search_path = pg_catalog, public")
        .execute(&mut *tx)
        .await
        .map_err(|_| issue("STORAGE_UNAVAILABLE", "", ""))?;
    sqlx::query("SET LOCAL lock_timeout = '5s'")
        .execute(&mut *tx)
        .await
        .map_err(|_| issue("STORAGE_UNAVAILABLE", "", ""))?;
    let locks = specs
        .iter()
        .map(|t| format!("\"{}\"", t.name))
        .collect::<Vec<_>>()
        .join(",");
    sqlx::query(&format!("LOCK TABLE {locks},config_state,audit_events,monitor_lifecycle_events,jobs,check_commit_ledger,monitor_latest_results,monitor_domain_state,monitor_schedules,monitor_job_attempts,monitor_incidents,alert_jobs,alert_delivery_clock IN ACCESS EXCLUSIVE MODE")).execute(&mut *tx).await.map_err(|_|issue("IMPORT_LOCK_FAILED","",""))?;
    for spec in &specs {
        let count: i64 = sqlx::query_scalar(&format!("SELECT COUNT(*) FROM \"{}\"", spec.name))
            .fetch_one(&mut *tx)
            .await
            .map_err(|_| issue("DESTINATION_SCHEMA_MISMATCH", &spec.name, ""))?;
        if count != 0 {
            return Err(issue("DESTINATION_NOT_EMPTY", &spec.name, ""));
        }
    }
    for table in [
        "jobs",
        "check_commit_ledger",
        "monitor_latest_results",
        "monitor_domain_state",
        "monitor_schedules",
        "monitor_job_attempts",
        "monitor_incidents",
        "alert_jobs",
    ] {
        let count: i64 = sqlx::query_scalar(&format!("SELECT count(*) FROM {table}"))
            .fetch_one(&mut *tx)
            .await
            .map_err(|_| issue("DESTINATION_SCHEMA_MISMATCH", table, ""))?;
        if count != 0 {
            return Err(issue("DESTINATION_NOT_EMPTY", table, ""));
        }
    }
    let generated_alerts: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM alert_outbox WHERE event_id IS NOT NULL OR event_key IS NOT NULL",
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(|_| issue("DESTINATION_SCHEMA_MISMATCH", "alert_outbox", ""))?;
    if generated_alerts != 0 {
        return Err(issue("DESTINATION_NOT_EMPTY", "alert_outbox", ""));
    }
    let audit_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM audit_events")
        .fetch_one(&mut *tx)
        .await
        .map_err(|_| issue("DESTINATION_SCHEMA_MISMATCH", "audit_events", ""))?;
    let lifecycle_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM monitor_lifecycle_events")
        .fetch_one(&mut *tx)
        .await
        .map_err(|_| {
            issue(
                "DESTINATION_SCHEMA_MISMATCH",
                "monitor_lifecycle_events",
                "",
            )
        })?;
    if audit_count != 0 || lifecycle_count != 0 {
        return Err(issue("DESTINATION_NOT_EMPTY", "", ""));
    }
    for spec in &specs {
        let columns = spec
            .columns
            .iter()
            .map(|c| format!("\"{}\"", c.name))
            .collect::<Vec<_>>()
            .join(",");
        let sql = format!(
            "INSERT INTO \"{0}\" ({1}) SELECT {1} FROM jsonb_populate_record(NULL::\"{0}\",$1::jsonb)",
            spec.name, columns
        );
        for row in &prepared.tables[&spec.name] {
            sqlx::query(&sql)
                .bind(sqlx::types::Json(row))
                .execute(&mut *tx)
                .await
                .map_err(|_| issue("IMPORT_ROW_FAILED", &spec.name, ""))?;
        }
        let stream_max = if spec.name == "check_history" {
            if let Some(history) = history {
                insert_history(&mut tx, history, spec).await?
            } else {
                0
            }
        } else {
            0
        };
        if spec
            .columns
            .iter()
            .any(|c| c.name == "id" && c.kind == "INTEGER")
        {
            let max = prepared.tables[&spec.name]
                .iter()
                .filter_map(|r| r["id"].as_i64())
                .max()
                .unwrap_or(0)
                .max(stream_max);
            // ALTER SEQUENCE is transactional, unlike setval; rollback restores sequence state too.
            let sequence: Option<String> =
                sqlx::query_scalar("SELECT pg_get_serial_sequence($1,'id')")
                    .bind(&spec.name)
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(|_| issue("SEQUENCE_MISSING", &spec.name, "id"))?;
            let sequence = sequence.ok_or_else(|| issue("SEQUENCE_MISSING", &spec.name, "id"))?;
            let quoted = sequence
                .split('.')
                .map(|p| format!("\"{}\"", p.replace('"', "\"\"")))
                .collect::<Vec<_>>()
                .join(".");
            sqlx::query(&format!("ALTER SEQUENCE {quoted} RESTART WITH {}", max + 1))
                .execute(&mut *tx)
                .await
                .map_err(|_| issue("SEQUENCE_RESET_FAILED", &spec.name, "id"))?;
        }
    }
    sqlx::query("UPDATE alert_outbox SET import_hold=true WHERE status IS DISTINCT FROM 'sent'")
        .execute(&mut *tx)
        .await
        .map_err(|_| issue("IMPORT_HOLD_FAILED", "alert_outbox", ""))?;
    sqlx::query("INSERT INTO monitor_lifecycle_events(domain_id,generation,effective_at,schedule_revision,config_revision,action,is_active,in_use,retired,interval_seconds,actor) SELECT domain_id,generation,$1::timestamptz,schedule_revision,(SELECT revision FROM config_state WHERE singleton),'legacy-import',is_active,in_use,false,COALESCE(scan_interval_override,(SELECT (value::jsonb)::integer FROM app_config WHERE key='scheduler_interval'),60),'legacy-import' FROM monitored_domains").bind(&prepared.report.captured_at).execute(&mut *tx).await.map_err(|_|issue("LIFECYCLE_IMPORT_FAILED","monitored_domains",""))?;
    let summary = serde_json::json!({"source_commit":prepared.report.source_commit,"captured_at":prepared.report.captured_at,"source_table_counts":prepared.report.source_table_counts,"table_counts":prepared.report.table_counts,"decisions":prepared.report.decisions});
    sqlx::query("INSERT INTO audit_events(actor,action,object_id,details) VALUES ('operator','legacy_import','source-v1',$1)").bind(summary).execute(&mut *tx).await.map_err(|_|issue("IMPORT_AUDIT_FAILED","",""))?;
    tx.commit()
        .await
        .map_err(|_| issue("IMPORT_COMMIT_FAILED", "", ""))?;
    prepared.report.applied = true;
    Ok(prepared.report)
}

/// Read-only export from a restored legacy database; caller must save the returned secret-bearing bytes privately.
pub async fn export_snapshot(
    pool: &PgPool,
    naive_timezones: BTreeMap<String, String>,
) -> Result<Vec<u8>, ImportError> {
    let specs = schema();
    let mut tx = pool
        .begin()
        .await
        .map_err(|_| issue("STORAGE_UNAVAILABLE", "", ""))?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *tx)
        .await
        .map_err(|_| issue("SNAPSHOT_TRANSACTION_FAILED", "", ""))?;
    sqlx::query("SET LOCAL search_path = pg_catalog, public")
        .execute(&mut *tx)
        .await
        .map_err(|_| issue("SOURCE_EXPORT_FAILED", "", ""))?;
    sqlx::query("SET LOCAL lock_timeout = '5s'")
        .execute(&mut *tx)
        .await
        .map_err(|_| issue("SOURCE_EXPORT_FAILED", "", ""))?;
    let locked = specs
        .iter()
        .map(|t| format!("public.\"{}\"", t.name))
        .collect::<Vec<_>>()
        .join(",");
    sqlx::query(&format!("LOCK TABLE {locked} IN ACCESS SHARE MODE"))
        .execute(&mut *tx)
        .await
        .map_err(|_| issue("SOURCE_SCHEMA_UNAVAILABLE", "", ""))?;
    let extra:Vec<String>=sqlx::query_scalar("SELECT table_name FROM information_schema.tables WHERE table_schema='public' AND table_type='BASE TABLE'").fetch_all(&mut *tx).await.map_err(|_|issue("SOURCE_SCHEMA_UNAVAILABLE","",""))?;
    if extra
        .iter()
        .any(|name| !specs.iter().any(|t| &t.name == name))
    {
        return Err(issue("SOURCE_TABLE_SET_REQUIRES_REVIEW", "", ""));
    }
    let mut tables = BTreeMap::new();
    let mut exported_bytes = 0usize;
    sqlx::query("SET LOCAL statement_timeout = '60s'")
        .execute(&mut *tx)
        .await
        .map_err(|_| issue("SOURCE_EXPORT_FAILED", "", ""))?;
    for spec in &specs {
        let columns:Vec<String>=sqlx::query_scalar("SELECT column_name FROM information_schema.columns WHERE table_schema='public' AND table_name=$1").bind(&spec.name).fetch_all(&mut *tx).await.map_err(|_|issue("SOURCE_SCHEMA_UNAVAILABLE",&spec.name,""))?;
        if columns.iter().map(String::as_str).collect::<BTreeSet<_>>()
            != spec
                .columns
                .iter()
                .map(|c| c.name.as_str())
                .collect::<BTreeSet<_>>()
        {
            return Err(issue("SOURCE_COLUMNS_REQUIRE_REVIEW", &spec.name, ""));
        }
        let names = spec
            .columns
            .iter()
            .map(|c| format!("\"{}\"", c.name))
            .collect::<Vec<_>>()
            .join(",");
        let query = format!(
            "SELECT CASE WHEN octet_length(to_jsonb(source_row)::text) <= {MAX_SNAPSHOT_BYTES} THEN to_jsonb(source_row) ELSE NULL END FROM (SELECT {names} FROM public.\"{}\") source_row",
            spec.name
        );
        let mut stream = sqlx::query_scalar::<_, Option<Value>>(&query).fetch(&mut *tx);
        let mut rows = Vec::new();
        while let Some(value) = stream
            .try_next()
            .await
            .map_err(|_| issue("SOURCE_EXPORT_FAILED", &spec.name, ""))?
        {
            let value = value.ok_or_else(|| issue("SNAPSHOT_TOO_LARGE", &spec.name, ""))?;
            exported_bytes = exported_bytes
                .checked_add(serde_json::to_vec(&value).expect("JSON").len() + 1)
                .ok_or_else(|| issue("SNAPSHOT_TOO_LARGE", "", ""))?;
            if exported_bytes > MAX_SNAPSHOT_BYTES {
                return Err(issue("SNAPSHOT_TOO_LARGE", "", ""));
            }
            rows.push(
                value
                    .as_object()
                    .cloned()
                    .ok_or_else(|| issue("SOURCE_EXPORT_FAILED", &spec.name, ""))?,
            );
        }
        drop(stream);
        tables.insert(spec.name.clone(), rows);
    }
    let captured_at: DateTime<Utc> = sqlx::query_scalar("SELECT transaction_timestamp()")
        .fetch_one(&mut *tx)
        .await
        .map_err(|_| issue("SOURCE_EXPORT_FAILED", "", ""))?;
    tx.rollback()
        .await
        .map_err(|_| issue("SOURCE_EXPORT_FAILED", "", ""))?;
    let snapshot = Snapshot {
        format_version: 1,
        source_commit: BASELINE_COMMIT.into(),
        captured_at: captured_at.to_rfc3339_opts(SecondsFormat::Micros, true),
        consistent_snapshot: true,
        naive_timezones,
        role_mapping: BTreeMap::new(),
        reviewed_status_values: BTreeMap::new(),
        tables,
    };
    let bytes = serde_json::to_vec(&snapshot).map_err(|_| issue("SOURCE_EXPORT_FAILED", "", ""))?;
    if bytes.len() > MAX_SNAPSHOT_BYTES {
        return Err(issue("SNAPSHOT_TOO_LARGE", "", ""));
    }
    Ok(bytes)
}
