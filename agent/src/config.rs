use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub hub_url: String,
    pub credential_file: PathBuf,
    pub state_dir: PathBuf,
    pub watch_roots: Vec<PathBuf>,
    pub exclusions: Vec<PathBuf>,
    pub max_file_bytes: u64,
    pub max_files: usize,
    pub spool_max_bytes: u64,
    pub spool_max_items: usize,
    pub reconcile_secs: u64,
    pub heartbeat_secs: u64,
    pub rules_sync_secs: u64,
    pub debounce_ms: u64,
    pub scan_timeout_secs: u64,
    pub queue_capacity: usize,
    pub scan_delay_ms: u64,
    pub allow_insecure_loopback: bool,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            hub_url: String::new(),
            credential_file: "/etc/appmon-agent/api-key".into(),
            state_dir: "/var/lib/appmon-agent".into(),
            watch_roots: vec![],
            exclusions: vec![],
            max_file_bytes: 2 * 1024 * 1024,
            max_files: 10000,
            spool_max_bytes: 64 * 1024 * 1024,
            spool_max_items: 10000,
            reconcile_secs: 300,
            heartbeat_secs: 60,
            rules_sync_secs: 300,
            debounce_ms: 500,
            scan_timeout_secs: 2,
            queue_capacity: 1024,
            scan_delay_ms: 10,
            allow_insecure_loopback: false,
        }
    }
}
impl Config {
    pub fn load(path: &Path) -> Result<Self, String> {
        use std::io::Read;
        let mut bytes = Vec::new();
        fs::File::open(path)
            .map_err(|_| "cannot read config")?
            .take(65537)
            .read_to_end(&mut bytes)
            .map_err(|_| "cannot read config")?;
        if bytes.len() > 65536 {
            return Err("config too large".into());
        }
        let c: Self = serde_json::from_slice(&bytes).map_err(|_| "invalid config")?;
        c.validate()?;
        Ok(c)
    }
    pub fn validate(&self) -> Result<(), String> {
        if self.watch_roots.is_empty()
            || self.watch_roots.len() > 32
            || self.exclusions.len() > 128
            || !(1..=8 * 1024 * 1024).contains(&self.max_file_bytes)
            || !(1..=10000).contains(&self.max_files)
            || !(262144..=256 * 1024 * 1024).contains(&self.spool_max_bytes)
            || !(1..=10000).contains(&self.spool_max_items)
            || !(10..=86400).contains(&self.reconcile_secs)
            || !(10..=300).contains(&self.heartbeat_secs)
            || !(60..=86400).contains(&self.rules_sync_secs)
            || !(50..=5000).contains(&self.debounce_ms)
            || !(1..=5).contains(&self.scan_timeout_secs)
            || !(1..=4096).contains(&self.queue_capacity)
            || !(1..=1000).contains(&self.scan_delay_ms)
        {
            return Err("config limits invalid".into());
        }
        for p in self
            .watch_roots
            .iter()
            .chain(self.exclusions.iter())
            .chain([&self.state_dir, &self.credential_file])
        {
            if !p.is_absolute()
                || p.as_os_str().len() > 1024
                || p.components()
                    .any(|c| matches!(c, std::path::Component::ParentDir))
            {
                return Err("absolute bounded paths required".into());
            }
        }
        let unique: std::collections::BTreeSet<_> = self.watch_roots.iter().collect();
        if unique.len() != self.watch_roots.len() {
            return Err("duplicate roots".into());
        }
        for root in &self.watch_roots {
            if root == Path::new("/")
                || self.state_dir.starts_with(root)
                || self.credential_file.starts_with(root)
            {
                return Err("root includes agent secrets/state".into());
            }
            if self
                .watch_roots
                .iter()
                .any(|other| other != root && root.starts_with(other))
            {
                return Err("overlapping roots".into());
            }
            let actual = fs::canonicalize(root).map_err(|_| "watch root unavailable")?;
            if actual != *root || !actual.is_dir() {
                return Err("watch root must be canonical directory without symlinks".into());
            }
        }
        Ok(())
    }
    pub fn credential(&self) -> Result<String, String> {
        use std::io::Read;
        use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
        let mut f = fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(&self.credential_file)
            .map_err(|_| "cannot open credential")?;
        let m = f
            .metadata()
            .map_err(|_| "credential metadata unavailable")?;
        if !m.is_file() || m.mode() & 0o007 != 0 || m.mode() & 0o022 != 0 || m.len() > 256 {
            return Err("credential must be regular private file (0600 or 0640)".into());
        }
        let mut s = String::new();
        f.by_ref()
            .take(257)
            .read_to_string(&mut s)
            .map_err(|_| "cannot read credential")?;
        if s.len() > 256 {
            return Err("credential too large".into());
        }
        let s = s.trim();
        if s.len() < 32 || s.len() > 256 || !s.bytes().all(|x| x.is_ascii_graphic()) {
            return Err("invalid credential".into());
        }
        Ok(s.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn config_and_credential_limits_are_enforced() {
        let dir = std::env::temp_dir().join(format!("appmon-config-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&dir).unwrap();
        let dir = fs::canonicalize(dir).unwrap();
        let root = dir.join("watch");
        fs::create_dir(&root).unwrap();
        let key = dir.join("key");
        fs::write(&key, "x".repeat(64)).unwrap();
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&key, fs::Permissions::from_mode(0o600)).unwrap();
        let mut c = Config {
            watch_roots: vec![root.clone()],
            credential_file: key.clone(),
            state_dir: dir.join("state"),
            ..Default::default()
        };
        assert!(c.validate().is_ok());
        assert!(c.credential().is_ok());
        fs::set_permissions(&key, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(c.credential().is_err());
        c.watch_roots.push(root);
        assert!(c.validate().is_err());
        let cfg = dir.join("large.json");
        fs::write(&cfg, " ".repeat(65537)).unwrap();
        assert!(Config::load(&cfg).is_err());
        fs::remove_dir_all(dir).unwrap();
    }
}
