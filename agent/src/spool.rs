//! Crash-safe delivery queue. A successful enqueue means bytes and directory entry are synced.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use uuid::Uuid;

pub type SpoolResult<T> = Result<T, String>;
pub const MAX_EVENT_BYTES: usize = 256 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PendingEvent {
    pub event_id: Uuid,
    pub payload: Value,
}
#[derive(Clone, Debug, Serialize)]
pub struct SpoolStats {
    pub pending: usize,
    pub bytes: u64,
    pub degraded: bool,
}
/// One process owns a spool. Kernel advisory lock is released on crash/reboot.
pub struct Spool {
    path: PathBuf,
    max_bytes: u64,
    max_items: usize,
    _lock: File,
    degraded: bool,
    inventory: BTreeMap<Uuid, u64>,
}
fn failure(context: &str) -> String {
    format!("spool {context} failed")
}
fn safe_open(path: &Path, write: bool, create_new: bool) -> SpoolResult<File> {
    // Linux/macOS O_NOFOLLOW prevents an untrusted link from redirecting secret writes.
    #[cfg(target_os = "linux")]
    const NOFOLLOW: i32 = 0o400000;
    #[cfg(target_os = "macos")]
    const NOFOLLOW: i32 = 0x100;
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    compile_error!("agent spool supports Linux and macOS development only");
    let mut options = OpenOptions::new();
    options
        .read(true)
        .write(write)
        .custom_flags(NOFOLLOW)
        .mode(0o600);
    if create_new {
        options.create_new(true);
    }
    options.open(path).map_err(|_| failure("open"))
}
impl Spool {
    pub fn open(path: impl AsRef<Path>, max_bytes: u64, max_items: usize) -> SpoolResult<Self> {
        let path = path.as_ref();
        if max_bytes < MAX_EVENT_BYTES as u64 || max_items == 0 || max_items > 100_000 {
            return Err("invalid spool budget".into());
        }
        if !path.exists() {
            fs::create_dir_all(path).map_err(|_| failure("mkdir"))?;
        }
        let metadata = fs::symlink_metadata(path).map_err(|_| failure("stat"))?;
        if !metadata.is_dir() || metadata.file_type().is_symlink() {
            return Err("spool root must be a directory, not a symlink".into());
        }
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))
            .map_err(|_| failure("permissions"))?;
        let lock_path = path.join(".lock");
        if !lock_path.exists() {
            match safe_open(&lock_path, true, true) {
                Ok(file) => file.sync_all().map_err(|_| failure("lock sync"))?,
                Err(_) if lock_path.exists() => (),
                Err(e) => return Err(e),
            }
        }
        let lock = safe_open(&lock_path, true, false)?;
        lock.try_lock()
            .map_err(|_| "spool already owned or lock unavailable".to_string())?;
        let mut spool = Self {
            path: path.to_path_buf(),
            max_bytes,
            max_items,
            _lock: lock,
            degraded: false,
            inventory: BTreeMap::new(),
        };
        // Incomplete writes were never admitted; committed .json entries are never discarded.
        for entry in fs::read_dir(&spool.path).map_err(|_| failure("list"))? {
            let entry = entry.map_err(|_| failure("entry"))?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.ends_with(".tmp") && Uuid::parse_str(name.trim_end_matches(".tmp")).is_ok() {
                fs::remove_file(entry.path()).map_err(|_| failure("temporary cleanup"))?;
            }
        }
        spool.sync_directory()?;
        // Validate every committed item before accepting any new work.
        for path in spool.entries()? {
            let event = Self::read_event(&path)?;
            let bytes = fs::metadata(&path).map_err(|_| failure("stat"))?.len();
            spool.inventory.insert(event.event_id, bytes);
        }
        let stats = spool.stats()?;
        if stats.bytes > max_bytes || stats.pending > max_items {
            spool.degraded = true;
        }
        Ok(spool)
    }
    fn sync_directory(&self) -> SpoolResult<()> {
        File::open(&self.path)
            .and_then(|f| f.sync_all())
            .map_err(|_| failure("directory sync"))
    }
    fn entries(&self) -> SpoolResult<Vec<PathBuf>> {
        let mut files = Vec::new();
        for entry in fs::read_dir(&self.path).map_err(|_| failure("list"))? {
            let entry = entry.map_err(|_| failure("entry"))?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if name == ".lock" {
                continue;
            }
            if !name.ends_with(".json") || Uuid::parse_str(name.trim_end_matches(".json")).is_err()
            {
                return Err("spool has unexpected file; operator review required".into());
            }
            let metadata = fs::symlink_metadata(entry.path()).map_err(|_| failure("stat"))?;
            if !metadata.is_file()
                || metadata.file_type().is_symlink()
                || metadata.len() > MAX_EVENT_BYTES as u64
            {
                return Err("spool has invalid entry; operator review required".into());
            }
            files.push(entry.path());
            // Bound memory even if a local actor filled the directory outside this process.
            if files.len() > 100_000 {
                return Err("spool directory item safety limit".into());
            }
        }
        files.sort();
        Ok(files)
    }
    fn read_event(path: &Path) -> SpoolResult<PendingEvent> {
        let file = safe_open(path, false, false)?;
        let mut bytes = Vec::new();
        file.take((MAX_EVENT_BYTES + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(|_| failure("read"))?;
        if bytes.len() > MAX_EVENT_BYTES {
            return Err("spool event too large".into());
        }
        let event: PendingEvent = serde_json::from_slice(&bytes)
            .map_err(|_| "spool invalid JSON; retained for operator review".to_string())?;
        let payload_id = event
            .payload
            .get("event_id")
            .and_then(Value::as_str)
            .and_then(|s| Uuid::parse_str(s).ok());
        if payload_id != Some(event.event_id)
            || path
                .file_stem()
                .and_then(|s| s.to_str())
                .and_then(|s| Uuid::parse_str(s).ok())
                != Some(event.event_id)
        {
            return Err("spool identity mismatch; retained for operator review".into());
        }
        Ok(event)
    }
    pub fn stats(&self) -> SpoolResult<SpoolStats> {
        let bytes = self.inventory.values().copied().sum();
        Ok(SpoolStats {
            pending: self.inventory.len(),
            bytes,
            degraded: self.degraded
                || bytes >= self.max_bytes
                || self.inventory.len() >= self.max_items,
        })
    }
    /// Reject-new when full. Caller must retain its last observed baseline and reconcile later.
    pub fn enqueue(&mut self, payload: &Value) -> SpoolResult<Uuid> {
        let mut payload = payload.clone();
        let object = payload.as_object_mut().ok_or("event must be an object")?;
        let event_id = match object.get("event_id") {
            Some(Value::String(id)) => Uuid::parse_str(id).map_err(|_| "event UUID invalid")?,
            Some(_) => return Err("event UUID invalid".into()),
            None => {
                let id = Uuid::new_v4();
                object.insert("event_id".into(), Value::String(id.to_string()));
                id
            }
        };
        let pending = PendingEvent { event_id, payload };
        let bytes = serde_json::to_vec(&pending).map_err(|_| failure("serialize"))?;
        if bytes.len() > MAX_EVENT_BYTES {
            return Err("event exceeds spool item limit".into());
        }
        let destination = self.path.join(format!("{event_id}.json"));
        if destination.exists() {
            let existing = Self::read_event(&destination)?;
            return if existing.payload == pending.payload {
                Ok(event_id)
            } else {
                Err("spool event payload conflict".into())
            };
        }
        let stats = self.stats()?;
        if stats.pending >= self.max_items
            || stats.bytes.saturating_add(bytes.len() as u64) > self.max_bytes
        {
            self.degraded = true;
            return Err("spool full; new observation not admitted; reconciliation required".into());
        }
        let temporary = self.path.join(format!("{event_id}.tmp"));
        let result = (|| {
            let mut file = safe_open(&temporary, true, true)?;
            file.write_all(&bytes)
                .and_then(|_| file.sync_all())
                .map_err(|_| failure("write sync"))?;
            fs::rename(&temporary, &destination).map_err(|_| failure("publish"))?;
            self.inventory.insert(event_id, bytes.len() as u64);
            self.sync_directory()?;
            Ok(event_id)
        })();
        if result.is_err() {
            let _ = fs::remove_file(&temporary);
            self.degraded = true;
        }
        result
    }
    pub fn pending(&self, limit: usize) -> SpoolResult<Vec<PendingEvent>> {
        self.inventory
            .keys()
            .take(limit.min(100))
            .map(|id| Self::read_event(&self.path.join(format!("{id}.json"))))
            .collect()
    }
    pub fn for_each_pending(
        &self,
        mut visitor: impl FnMut(&PendingEvent) -> SpoolResult<()>,
    ) -> SpoolResult<()> {
        for id in self.inventory.keys() {
            visitor(&Self::read_event(&self.path.join(format!("{id}.json")))?)?;
        }
        Ok(())
    }
    pub fn next(&self) -> SpoolResult<Option<PendingEvent>> {
        self.inventory
            .keys()
            .next()
            .map(|id| Self::read_event(&self.path.join(format!("{id}.json"))))
            .transpose()
    }
    /// Only call with a validated server commit receipt for exactly this event.
    pub fn acknowledge(&mut self, event_id: Uuid, result_id: Uuid) -> SpoolResult<()> {
        if result_id.is_nil() {
            return Err("invalid server receipt".into());
        }
        let path = self.path.join(format!("{event_id}.json"));
        Self::read_event(&path)?;
        fs::remove_file(path).map_err(|_| failure("ack unlink"))?;
        self.inventory.remove(&event_id);
        self.sync_directory()?;
        // Capacity is healthy again; a reconciliation is still required by caller.
        self.degraded = false;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn dir() -> PathBuf {
        std::env::temp_dir().join(format!("appmon-spool-{}", Uuid::new_v4()))
    }
    #[test]
    fn durable_reopen_same_payload_and_exact_ack() {
        let path = dir();
        let mut spool = Spool::open(&path, 1024 * 1024, 4).unwrap();
        let id = spool
            .enqueue(&json!({"file_path":"/fixture/a.php"}))
            .unwrap();
        let before = spool.next().unwrap().unwrap();
        assert!(Spool::open(&path, 1024 * 1024, 4).is_err());
        drop(spool);
        let mut spool = Spool::open(&path, 1024 * 1024, 4).unwrap();
        assert_eq!(spool.next().unwrap().unwrap().payload, before.payload);
        assert_eq!(spool.enqueue(&before.payload).unwrap(), id);
        assert!(spool.acknowledge(id, Uuid::nil()).is_err());
        assert_eq!(spool.stats().unwrap().pending, 1);
        spool.acknowledge(id, Uuid::new_v4()).unwrap();
        assert_eq!(spool.stats().unwrap().pending, 0);
        drop(spool);
        fs::remove_dir_all(path).unwrap();
    }
    #[test]
    fn full_rejects_new_retains_old_and_recovers() {
        let path = dir();
        let mut spool = Spool::open(&path, 1024 * 1024, 1).unwrap();
        let id = spool
            .enqueue(&json!({"file_path":"/fixture/a.php"}))
            .unwrap();
        assert!(
            spool
                .enqueue(&json!({"file_path":"/fixture/b.php"}))
                .is_err()
        );
        assert!(spool.stats().unwrap().degraded);
        assert_eq!(spool.next().unwrap().unwrap().event_id, id);
        spool.acknowledge(id, Uuid::new_v4()).unwrap();
        assert!(!spool.stats().unwrap().degraded);
        assert!(
            spool
                .enqueue(&json!({"file_path":"/fixture/b.php"}))
                .is_ok()
        );
        drop(spool);
        fs::remove_dir_all(path).unwrap();
    }
    #[test]
    fn incomplete_write_cleaned_corruption_and_symlinks_retained() {
        let path = dir();
        let spool = Spool::open(&path, 1024 * 1024, 4).unwrap();
        drop(spool);
        let temporary = path.join(format!("{}.tmp", Uuid::new_v4()));
        fs::write(&temporary, b"partial").unwrap();
        let spool = Spool::open(&path, 1024 * 1024, 4).unwrap();
        assert!(!temporary.exists());
        drop(spool);
        let corrupt = path.join(format!("{}.json", Uuid::new_v4()));
        fs::write(&corrupt, b"invalid").unwrap();
        assert!(Spool::open(&path, 1024 * 1024, 4).is_err());
        assert!(corrupt.exists());
        fs::remove_file(corrupt).unwrap();
        let outside = dir();
        fs::write(&outside, b"never touch").unwrap();
        std::os::unix::fs::symlink(&outside, path.join(format!("{}.json", Uuid::new_v4())))
            .unwrap();
        assert!(Spool::open(&path, 1024 * 1024, 4).is_err());
        assert_eq!(fs::read(&outside).unwrap(), b"never touch");
        fs::remove_file(outside).unwrap();
        fs::remove_dir_all(path).unwrap();
    }
    #[test]
    fn abrupt_process_exit_keeps_event() {
        const MARKER: &str = "APPMON_SPOOL_CRASH_FIXTURE";
        if let Ok(path) = std::env::var(MARKER) {
            let mut spool = Spool::open(path, 1024 * 1024, 4).unwrap();
            spool
                .enqueue(&json!({"file_path":"/fixture/crash.php"}))
                .unwrap();
            // No Rust destructor or graceful shutdown runs after the durable commit.
            std::process::exit(23);
        }
        let path = dir();
        let result = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "spool::tests::abrupt_process_exit_keeps_event",
                "--nocapture",
            ])
            .env(MARKER, &path)
            .output()
            .unwrap();
        assert_eq!(result.status.code(), Some(23));
        let spool = Spool::open(&path, 1024 * 1024, 4).unwrap();
        assert_eq!(spool.stats().unwrap().pending, 1);
        assert_eq!(
            spool.next().unwrap().unwrap().payload["file_path"],
            "/fixture/crash.php"
        );
        drop(spool);
        fs::remove_dir_all(path).unwrap();
    }
}
