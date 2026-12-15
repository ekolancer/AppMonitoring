use crate::{
    config::Config,
    engine::{Engine, EngineConfig, ScanOutcome, compile_rules},
    hub::{Hub, RuleManifest},
    spool::Spool,
    state::{atomic_json, read_json},
};
use notify::{RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::os::unix::fs::PermissionsExt;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, SyncSender},
    },
    time::{Duration, Instant},
};
use uuid::Uuid;

#[derive(Clone, Serialize, Deserialize)]
struct Baseline {
    hash: Option<String>,
    signature: String,
    rule_version: Option<i64>,
    observed_at: String,
    #[serde(default)]
    unknown_reason: Option<String>,
}
#[derive(Clone, Default, Serialize)]
pub struct Health {
    pub rule_version: Option<i64>,
    pub rule_sha: Option<String>,
    pub scan_count: u64,
    pub overflow_count: u64,
    pub degraded: BTreeSet<String>,
    pub initial_complete: bool,
    pub scan_unknown_files: usize,
    pub scan_unknown_tracking_overflow_count: u64,
    pub scan_unknown_reasons: BTreeMap<String, usize>,
}
pub struct Shared {
    pub spool: Mutex<Spool>,
    pub health: Mutex<Health>,
    pub stop: AtomicBool,
    unknown_scans: Mutex<BTreeMap<PathBuf, String>>,
}
fn sources(m: &RuleManifest) -> Vec<(String, String)> {
    m.rules
        .iter()
        .map(|r| (r.name.clone(), r.content.clone()))
        .collect()
}
fn baseline(payload: &Value) -> Baseline {
    let signature=json!({"hash":payload["file_hash"],"event_type":payload["event_type"],"reason":payload["metadata"]["reason"],"mode":payload["metadata"]["analyzers"]["metadata"]["mode"],"rule_version":payload["rule_version"],"unknown_reason":unknown_reason(payload)}).to_string();
    Baseline {
        hash: payload["file_hash"].as_str().map(str::to_owned),
        signature,
        unknown_reason: unknown_reason(payload),
        rule_version: payload["rule_version"].as_i64(),
        observed_at: payload["observed_at"].as_str().unwrap_or("").into(),
    }
}
fn unknown_reason(p: &Value) -> Option<String> {
    let incomplete = p["event_type"] == "unreadable"
        || p["metadata"]["unsupported"]
            .as_array()
            .is_some_and(|a| a.iter().any(|x| x != "ml"));
    if !incomplete {
        return None;
    }
    let reason = p["metadata"]["reason"]
        .as_str()
        .filter(|r| {
            matches!(
                *r,
                "PATH_POLICY"
                    | "OUTSIDE_ROOT"
                    | "OPEN_FAILED"
                    | "STAT_FAILED"
                    | "NOT_REGULAR"
                    | "FILE_TOO_LARGE"
                    | "READ_FAILED"
                    | "FILE_CHANGED_DURING_SCAN"
                    | "YARA_SCAN_FAILED"
            )
        })
        .unwrap_or("ANALYZER_INCOMPLETE");
    Some(reason.into())
}
fn record_scan(c: &Config, s: &Shared, path: &Path, reason: Option<String>) {
    let mut paths = s.unknown_scans.lock().unwrap();
    let mut h = s.health.lock().unwrap();
    if let Some(old) = paths.remove(path) {
        let count = h.scan_unknown_reasons.get_mut(&old).unwrap();
        *count -= 1;
        if *count == 0 {
            h.scan_unknown_reasons.remove(&old);
        }
    }
    if let Some(reason) = reason {
        if paths.len() < c.max_files {
            *h.scan_unknown_reasons.entry(reason.clone()).or_default() += 1;
            paths.insert(path.to_owned(), reason);
        } else {
            h.degraded.insert("scan_unknown_tracking_limit".into());
            h.scan_unknown_tracking_overflow_count += 1;
        }
    }
    h.scan_unknown_files = paths.len();
    if paths.is_empty() {
        h.degraded.remove("scan_unknown");
    } else {
        h.degraded.insert("scan_unknown".into());
    }
}
fn payload(out: ScanOutcome, version: Option<i64>) -> Value {
    json!({"event_id":Uuid::new_v4(),"observed_at":chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Nanos,true),"event_type":out.event_type,"file_path":out.path,"file_hash":out.hash,"file_size":out.size,"risk_score":out.score,"risk_level":out.level,"threat_type":if out.score>0 {Some("heuristic_evidence")}else{None},"yara_matches":out.yara_matches,"ast_findings":out.ast_findings,"entropy_score":out.entropy,"ml_confidence":null,"rule_version":version,"metadata":out.metadata})
}
pub fn prepare(c: &Config) -> Result<Arc<Shared>, String> {
    // Reject aliases before mkdir/chmod so configuration cannot mutate a watched tree.
    let mut ancestor = PathBuf::from("/");
    for part in c.state_dir.components().skip(1) {
        ancestor.push(part.as_os_str());
        match fs::symlink_metadata(&ancestor) {
            Ok(m) if m.file_type().is_symlink() => return Err("state path contains symlink".into()),
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err("state path unavailable".into()),
        }
    }

    fs::create_dir_all(&c.state_dir).map_err(|_| "cannot create state")?;
    let m = fs::symlink_metadata(&c.state_dir).map_err(|_| "cannot stat state")?;
    if !m.is_dir() || m.file_type().is_symlink() {
        return Err("unsafe state directory".into());
    }
    fs::set_permissions(&c.state_dir, fs::Permissions::from_mode(0o700))
        .map_err(|_| "state permissions failed")?;
    let canonical = fs::canonicalize(&c.state_dir).map_err(|_| "state canonicalization failed")?;
    let key = fs::canonicalize(&c.credential_file).ok();
    if c.watch_roots
        .iter()
        .any(|r| canonical.starts_with(r) || key.as_ref().is_some_and(|p| p.starts_with(r)))
    {
        return Err("state/credential resolves inside watch root".into());
    }
    let spool = Spool::open(
        c.state_dir.join("spool"),
        c.spool_max_bytes,
        c.spool_max_items,
    )?;
    Ok(Arc::new(Shared {
        spool: Mutex::new(spool),
        health: Mutex::new(Health::default()),
        stop: AtomicBool::new(false),
        unknown_scans: Mutex::new(BTreeMap::new()),
    }))
}
fn health_file(c: &Config, s: &Shared) -> Result<(), String> {
    let h = s.health.lock().unwrap().clone();
    let stats = s.spool.lock().unwrap().stats()?;
    atomic_json(
        &c.state_dir.join("health.json"),
        &json!({"version":env!("CARGO_PKG_VERSION"),"updated_at":chrono::Utc::now(),"health":h,"spool":stats,"quarantine":"unsupported_detection_only"}),
    )
}
fn load_engine(c: &Config, s: &Shared) -> Result<Engine, String> {
    let cached: Option<RuleManifest> = read_json(&c.state_dir.join("rules.json"), 8 * 1024 * 1024)?;
    let rules = if let Some(m) = cached {
        m.verify().map_err(|_| "cached manifest invalid")?;
        let r = compile_rules(&sources(&m))?;
        let mut h = s.health.lock().unwrap();
        h.rule_version = Some(m.version);
        h.rule_sha = Some(m.sha256);
        r
    } else {
        s.health
            .lock()
            .unwrap()
            .degraded
            .insert("bootstrap_rules".into());
        compile_rules(&[(
            "baseline".into(),
            include_str!("../rules/default.yar").into(),
        )])?
    };
    Engine::new(
        EngineConfig {
            roots: c.watch_roots.clone(),
            exclusions: c.exclusions.clone(),
            max_file_bytes: c.max_file_bytes,
            max_files: c.max_files,
            scan_timeout_secs: c.scan_timeout_secs,
        },
        rules,
    )
}
fn scan_one(
    c: &Config,
    s: &Shared,
    engine: &Engine,
    path: &Path,
    base: &mut BTreeMap<PathBuf, Baseline>,
) -> Result<(), String> {
    if path.to_str().is_none() {
        s.health
            .lock()
            .unwrap()
            .degraded
            .insert("invalid_path_encoding".into());
        return Ok(());
    }
    if !crate::engine::supported(path)
        || !c.watch_roots.iter().any(|r| path.starts_with(r))
        || c.exclusions.iter().any(|r| path.starts_with(r))
    {
        return Ok(());
    }
    if base.len() >= c.max_files && !base.contains_key(path) {
        s.health
            .lock()
            .unwrap()
            .degraded
            .insert("baseline_full".into());
        return Ok(());
    }
    let previous = base.get(path).and_then(|b| b.hash.as_deref());
    let out = engine.scan_path(path, previous);
    let version = s.health.lock().unwrap().rule_version;
    let p = payload(out, version);
    let b = baseline(&p);
    record_scan(c, s, path, b.unknown_reason.clone());
    s.health.lock().unwrap().scan_count += 1;
    if base.get(path).is_some_and(|x| x.signature == b.signature) {
        return Ok(());
    }
    // Delivery cannot remove a receipt until the matching baseline is synced.
    let mut spool = s.spool.lock().unwrap();
    if spool.enqueue(&p).is_err() {
        s.health
            .lock()
            .unwrap()
            .degraded
            .insert("spool_full_or_io".into());
        return Ok(());
    }
    base.insert(path.to_path_buf(), b);
    atomic_json(&c.state_dir.join("baseline.json"), base)?;
    s.health.lock().unwrap().degraded.remove("spool_full_or_io");
    Ok(())
}
fn reconcile(
    c: &Config,
    s: &Shared,
    engine: &Engine,
    base: &mut BTreeMap<PathBuf, Baseline>,
) -> Result<(), String> {
    let overflow_before = s
        .health
        .lock()
        .unwrap()
        .scan_unknown_tracking_overflow_count;
    let d = engine.discover();
    {
        let mut h = s.health.lock().unwrap();
        if !d.complete {
            h.degraded.insert("reconciliation_incomplete".into());
        } else {
            h.degraded.remove("reconciliation_incomplete");
        }
    }
    let mut targets: BTreeSet<_> = d.paths.into_iter().collect();
    // Scan previously known paths individually: a missing directory or permission error is not deletion proof.
    targets.extend(base.keys().cloned());
    targets.extend(s.unknown_scans.lock().unwrap().keys().cloned());
    for path in targets {
        if s.stop.load(Ordering::Relaxed) {
            break;
        }
        scan_one(c, s, engine, &path, base)?;
        std::thread::sleep(Duration::from_millis(c.scan_delay_ms));
    }
    {
        let mut h = s.health.lock().unwrap();
        h.initial_complete = d.complete && !s.stop.load(Ordering::Relaxed);
        if h.initial_complete && h.scan_unknown_tracking_overflow_count == overflow_before {
            h.degraded.remove("scan_unknown_tracking_limit");
        }
    }
    health_file(c, s)
}
pub fn scan_once(c: &Config, s: &Shared) -> Result<(), String> {
    let engine = load_engine(c, s)?;
    let mut base = load_baseline(c, s)?;
    reconcile(c, s, &engine, &mut base)
}
fn load_baseline(c: &Config, s: &Shared) -> Result<BTreeMap<PathBuf, Baseline>, String> {
    let mut base: BTreeMap<PathBuf, Baseline> =
        read_json(&c.state_dir.join("baseline.json"), 16 * 1024 * 1024)?.unwrap_or_default();
    if base.len() > c.max_files {
        return Err("baseline exceeds file budget".into());
    }
    s.spool.lock().unwrap().for_each_pending(|e| {
        if let Some(p) = e.payload["file_path"].as_str()
            && (base.len() < c.max_files || base.contains_key(Path::new(p)))
        {
            let candidate = baseline(&e.payload);
            if base
                .get(Path::new(p))
                .is_none_or(|old| old.observed_at < candidate.observed_at)
            {
                base.insert(p.into(), candidate);
            }
        }
        Ok(())
    })?;
    for (path, b) in &base {
        if b.unknown_reason.is_some() {
            record_scan(c, s, path, b.unknown_reason.clone());
        }
    }
    atomic_json(&c.state_dir.join("baseline.json"), &base)?;
    Ok(base)
}
fn queue_event(tx: &SyncSender<PathBuf>, overflow: &AtomicBool, path: PathBuf) -> bool {
    if tx.try_send(path).is_err() {
        overflow.store(true, Ordering::Relaxed);
        false
    } else {
        true
    }
}
fn refresh_watches(
    engine: &Engine,
    watcher: &mut notify::RecommendedWatcher,
    watched: &mut BTreeSet<PathBuf>,
    s: &Shared,
) {
    let discovery = engine.discover();
    let desired: BTreeSet<_> = discovery.directories.into_iter().collect();
    let stale: Vec<_> = watched.difference(&desired).cloned().collect();
    for p in stale {
        let _ = watcher.unwatch(&p);
        watched.remove(&p);
    }
    let mut failed = !discovery.complete;
    for p in desired.difference(watched).cloned().collect::<Vec<_>>() {
        if fs::symlink_metadata(&p).is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink())
            && watcher.watch(&p, RecursiveMode::NonRecursive).is_ok()
        {
            watched.insert(p);
        } else {
            failed = true;
        }
    }
    let mut h = s.health.lock().unwrap();
    if failed {
        h.degraded.insert("watch_coverage_incomplete".into());
    } else {
        h.degraded.remove("watch_coverage_incomplete");
    }
}
fn scanner(c: Config, s: Arc<Shared>, rules: mpsc::Receiver<RuleManifest>) -> Result<(), String> {
    let mut engine = load_engine(&c, &s)?;
    let mut base = load_baseline(&c, &s)?;
    let (tx, rx) = mpsc::sync_channel(c.queue_capacity);
    let overflow = Arc::new(AtomicBool::new(false));
    let o = overflow.clone();
    let dropped = Arc::new(AtomicU64::new(0));
    let drops = dropped.clone();
    let cap = c.queue_capacity;
    let mut watcher = notify::RecommendedWatcher::new(
        move |event: notify::Result<notify::Event>| match event {
            Ok(e) => {
                if matches!(e.kind, notify::EventKind::Access(_)) {
                    return;
                }
                if e.need_rescan() {
                    o.store(true, Ordering::Relaxed);
                }
                for p in e.paths.into_iter().take(cap + 1) {
                    if !queue_event(&tx, &o, p) {
                        drops.fetch_add(1, Ordering::Relaxed);
                    }
                }
            }
            Err(_) => {
                o.store(true, Ordering::Relaxed);
            }
        },
        notify::Config::default().with_follow_symlinks(false),
    )
    .map_err(|_| "watcher init failed")?;
    let mut watched = BTreeSet::new();
    refresh_watches(&engine, &mut watcher, &mut watched, &s);
    reconcile(&c, &s, &engine, &mut base)?;
    let mut last = Instant::now();
    let mut last_health = Instant::now();
    let mut pending = BTreeMap::<PathBuf, Instant>::new();
    while !s.stop.load(Ordering::Relaxed) {
        if let Ok(m) = rules.try_recv() {
            let compiled = m
                .verify()
                .map_err(|_| "manifest invalid".to_string())
                .and_then(|_| compile_rules(&sources(&m)));
            match compiled {
                Ok(r) => {
                    atomic_json(&c.state_dir.join("rules.json"), &m)?;
                    engine = Engine::new(engine.config.clone(), r)?;
                    let mut h = s.health.lock().unwrap();
                    h.rule_version = Some(m.version);
                    h.rule_sha = Some(m.sha256);
                    h.degraded.remove("rules_failed");
                    h.degraded.remove("bootstrap_rules");
                    overflow.store(true, Ordering::Relaxed);
                }
                Err(_) => {
                    s.health
                        .lock()
                        .unwrap()
                        .degraded
                        .insert("rules_failed".into());
                }
            }
        }
        for _ in 0..c.queue_capacity {
            match rx.try_recv() {
                Ok(p) => {
                    if pending.len() < c.queue_capacity || pending.contains_key(&p) {
                        pending.insert(p, Instant::now());
                    } else {
                        overflow.store(true, Ordering::Relaxed);
                    }
                }
                Err(_) => break,
            }
        }
        let due: Vec<_> = pending
            .iter()
            .filter(|(_, t)| t.elapsed() >= Duration::from_millis(c.debounce_ms))
            .map(|(p, _)| p.clone())
            .collect();
        for p in due {
            pending.remove(&p);
            if p.is_dir() {
                overflow.store(true, Ordering::Relaxed);
            } else {
                scan_one(&c, &s, &engine, &p, &mut base)?;
            }
            std::thread::sleep(Duration::from_millis(c.scan_delay_ms));
        }
        if overflow.swap(false, Ordering::Relaxed)
            || last.elapsed() >= Duration::from_secs(c.reconcile_secs)
        {
            s.health.lock().unwrap().overflow_count = dropped.load(Ordering::Relaxed);
            reconcile(&c, &s, &engine, &mut base)?;
            refresh_watches(&engine, &mut watcher, &mut watched, &s);
            last = Instant::now();
        }
        // Health is a snapshot; polling must not force two disk syncs every 100 ms.
        if last_health.elapsed() >= Duration::from_secs(1) {
            health_file(&c, &s)?;
            last_health = Instant::now();
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    health_file(&c, &s)
}
pub async fn run(c: Config) -> Result<(), String> {
    let key = c.credential()?;
    let hub = Hub::new(&c.hub_url, &key, c.allow_insecure_loopback)
        .map_err(|_| "invalid hub configuration")?;
    let s = prepare(&c)?;
    load_baseline(&c, &s)?;
    let (rs, rr) = mpsc::sync_channel(1);
    let sc = s.clone();
    let cc = c.clone();
    // One scanner thread bounds simultaneous hashing, parsing, and YARA work.
    let worker = std::thread::spawn(move || {
        let r = scanner(cc, sc.clone(), rr);
        if r.is_err() {
            sc.stop.store(true, Ordering::Relaxed);
        }
        r
    });
    let mut heartbeat = Instant::now() - Duration::from_secs(c.heartbeat_secs);
    let mut rules = Instant::now() - Duration::from_secs(c.rules_sync_secs);
    let mut backoff = 1u64;
    let mut next_delivery = Instant::now();
    let mut request_time = Instant::now() - Duration::from_secs(1);
    let shutdown = async {
        #[cfg(unix)]
        {
            let mut term =
                tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
                    .expect("signal handler");
            tokio::select! {_=tokio::signal::ctrl_c()=>{},_=term.recv()=>{}}
        }
    };
    tokio::pin!(shutdown);
    loop {
        tokio::select! {_= &mut shutdown=>break,_=tokio::time::sleep(Duration::from_millis(100))=>{}}
        if s.stop.load(Ordering::Relaxed) {
            break;
        }
        if request_time.elapsed() < Duration::from_millis(600) {
            continue;
        }
        if heartbeat.elapsed() >= Duration::from_secs(c.heartbeat_secs) {
            let p = {
                let h = s.health.lock().unwrap().clone();
                let stats = s.spool.lock().unwrap().stats()?;
                let mut unsupported = vec!["ml".to_string(), "quarantine".to_string()];
                unsupported.extend(h.degraded.iter().take(12).cloned());
                json!({"version":env!("CARGO_PKG_VERSION"),"watch_dirs":c.watch_roots,"rule_version":h.rule_version,"spool_pending":stats.pending,"capabilities":["fim","yara_x","php_ast","entropy","spool","reconciliation"],"unsupported":unsupported})
            };
            // Omit absent optional version instead of JSON null: backend distinguishes missing metadata.
            let mut p = p;
            p.as_object_mut().unwrap().retain(|_, v| !v.is_null());
            let ok = hub.heartbeat(&p).await.is_ok();
            let mut h = s.health.lock().unwrap();
            if ok {
                h.degraded.remove("heartbeat_failed");
            } else {
                h.degraded.insert("heartbeat_failed".into());
            }
            heartbeat = Instant::now();
            request_time = Instant::now();
            continue;
        }
        if rules.elapsed() >= Duration::from_secs(c.rules_sync_secs) {
            let (v, etag) = {
                let h = s.health.lock().unwrap().clone();
                (
                    h.rule_version.unwrap_or(0),
                    h.rule_sha.as_ref().map(|s| format!("\"{s}\"")),
                )
            };
            match hub.fetch_rules(v, etag.as_deref()).await {
                Ok(Some(m)) => {
                    let _ = rs.try_send(m);
                }
                Ok(None) => {
                    s.health.lock().unwrap().degraded.remove("rules_failed");
                }
                Err(_) => {
                    s.health
                        .lock()
                        .unwrap()
                        .degraded
                        .insert("rules_failed".into());
                }
            }
            rules = Instant::now();
            request_time = Instant::now();
            continue;
        }
        if Instant::now() >= next_delivery {
            let event = s.spool.lock().unwrap().next()?;
            if let Some(e) = event {
                match hub.send_event(&e).await {
                    Ok(ack) => {
                        s.spool
                            .lock()
                            .unwrap()
                            .acknowledge(ack.event_id, ack.result_id)?;
                        backoff = 1;
                        s.health.lock().unwrap().degraded.remove("delivery_failed");
                    }
                    Err(_) => {
                        s.health
                            .lock()
                            .unwrap()
                            .degraded
                            .insert("delivery_failed".into());
                        backoff = (backoff * 2).min(60);
                    }
                }
                request_time = Instant::now();
                next_delivery = Instant::now() + Duration::from_secs(backoff);
            }
        }
    }
    s.stop.store(true, Ordering::Relaxed);
    worker.join().map_err(|_| "scanner panicked")??;
    health_file(&c, &s)
}
#[cfg(test)]
mod tests {
    use super::*;
    struct ScanFixture {
        dir: PathBuf,
        config: Config,
        shared: Arc<Shared>,
    }
    impl ScanFixture {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!("appmon-scan-recovery-{}", Uuid::new_v4()));
            fs::create_dir(&dir).unwrap();
            let dir = fs::canonicalize(dir).unwrap();
            let watch = dir.join("watch");
            fs::create_dir(&watch).unwrap();
            let config = Config {
                watch_roots: vec![watch],
                state_dir: dir.join("state"),
                max_file_bytes: 64,
                scan_delay_ms: 1,
                ..Default::default()
            };
            let shared = prepare(&config).unwrap();
            Self {
                dir,
                config,
                shared,
            }
        }
        fn path(&self, name: &str) -> PathBuf {
            self.config.watch_roots[0].join(name)
        }
        fn scan(&self) {
            scan_once(&self.config, &self.shared).unwrap();
        }
        fn unknown(&self) -> bool {
            self.shared
                .health
                .lock()
                .unwrap()
                .degraded
                .contains("scan_unknown")
        }
    }
    impl Drop for ScanFixture {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.dir).unwrap();
        }
    }
    #[test]
    fn idle_scanner_does_not_sync_health_on_every_poll() {
        let fixture = ScanFixture::new();
        let config = fixture.config.clone();
        let shared = fixture.shared.clone();
        let (_tx, rx) = mpsc::sync_channel(1);
        let worker = std::thread::spawn(move || scanner(config, shared, rx));
        let health = fixture.config.state_dir.join("health.json");
        let deadline = Instant::now() + Duration::from_secs(10);
        while !health.exists() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        let first = fs::metadata(&health).and_then(|m| m.modified());
        std::thread::sleep(Duration::from_millis(400));
        let after_polling = fs::metadata(&health).and_then(|m| m.modified());
        std::thread::sleep(Duration::from_millis(900));
        let after_interval = fs::metadata(&health).and_then(|m| m.modified());
        fixture.shared.stop.store(true, Ordering::Relaxed);
        worker.join().unwrap().unwrap();
        let first = first.unwrap();
        assert_eq!(
            first,
            after_polling.unwrap(),
            "idle polls must not force disk syncs"
        );
        assert!(
            after_interval.unwrap() > first,
            "health must still refresh while idle"
        );
    }
    #[test]
    fn recovered_file_clears_scan_unknown_without_restart() {
        let fixture = ScanFixture::new();
        let path = fixture.path("a.php");
        fs::write(&path, vec![b'a'; 128]).unwrap();
        fixture.scan();
        assert!(fixture.unknown());
        fs::write(&path, b"<?php echo 1;").unwrap();
        fixture.scan();
        assert!(
            !fixture.unknown(),
            "a successful rescan must recover current health"
        );
    }
    #[test]
    fn one_recovered_file_cannot_hide_another_unknown_file() {
        let fixture = ScanFixture::new();
        let a = fixture.path("a.php");
        let b = fixture.path("b.php");
        fs::write(&a, vec![b'a'; 128]).unwrap();
        fs::write(&b, vec![b'b'; 128]).unwrap();
        fixture.scan();
        assert!(fixture.unknown());
        fs::write(&a, b"<?php echo 1;").unwrap();
        fixture.scan();
        assert!(fixture.unknown());
        fs::remove_file(&b).unwrap();
        fixture.scan();
        assert!(
            !fixture.unknown(),
            "confirmed deletion resolves only that file"
        );
    }

    #[test]
    fn baseline_detects_same_hash_analyzer_recovery() {
        let mut p = json!({"file_hash":"same", "event_type":"file_content", "metadata":{"unsupported":["ml","php_ast_parse_error"]}});
        let incomplete = baseline(&p);
        assert!(incomplete.unknown_reason.is_some());
        p["metadata"]["unsupported"] = json!(["ml"]);
        let recovered = baseline(&p);
        assert!(recovered.unknown_reason.is_none());
        assert_ne!(incomplete.signature, recovered.signature);
    }
    #[test]
    fn unknown_state_survives_baseline_reload() {
        let fixture = ScanFixture::new();
        let path = fixture.path("a.php");
        fs::write(&path, vec![b'a'; 128]).unwrap();
        fixture.scan();
        fixture.shared.unknown_scans.lock().unwrap().clear();
        *fixture.shared.health.lock().unwrap() = Health::default();
        load_baseline(&fixture.config, &fixture.shared).unwrap();
        assert!(fixture.unknown());
        fs::write(&path, b"<?php echo 1;").unwrap();
        fixture.scan();
        assert!(!fixture.unknown());
    }
    #[test]
    fn unknown_tracking_budget_is_fail_closed_and_reconciles() {
        let mut fixture = ScanFixture::new();
        fixture.config.max_files = 1;
        let a = fixture.path("a.php");
        let b = fixture.path("b.php");
        record_scan(
            &fixture.config,
            &fixture.shared,
            &a,
            Some("READ_FAILED".into()),
        );
        record_scan(
            &fixture.config,
            &fixture.shared,
            &b,
            Some("READ_FAILED".into()),
        );
        assert_eq!(fixture.shared.unknown_scans.lock().unwrap().len(), 1);
        assert!(
            fixture
                .shared
                .health
                .lock()
                .unwrap()
                .degraded
                .contains("scan_unknown_tracking_limit")
        );
        record_scan(&fixture.config, &fixture.shared, &a, None);
        assert!(
            fixture
                .shared
                .health
                .lock()
                .unwrap()
                .degraded
                .contains("scan_unknown_tracking_limit")
        );
        fixture.scan();
        assert!(
            !fixture
                .shared
                .health
                .lock()
                .unwrap()
                .degraded
                .contains("scan_unknown_tracking_limit")
        );
    }
    #[test]
    fn state_alias_rejected_before_permission_change() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let dir = std::env::temp_dir().join(format!("appmon-state-{}", Uuid::new_v4()));
        fs::create_dir(&dir).unwrap();
        let dir = fs::canonicalize(dir).unwrap();
        let root = dir.join("watch");
        fs::create_dir(&root).unwrap();
        fs::set_permissions(&root, fs::Permissions::from_mode(0o755)).unwrap();
        let alias = dir.join("alias");
        symlink(&root, &alias).unwrap();
        let c = Config {
            watch_roots: vec![root.clone()],
            state_dir: alias.join("state"),
            ..Default::default()
        };
        assert!(prepare(&c).is_err());
        assert!(!root.join("state").exists());
        assert_eq!(
            fs::metadata(&root).unwrap().permissions().mode() & 0o777,
            0o755
        );
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn full_callback_requests_reconciliation() {
        let (tx, _rx) = mpsc::sync_channel(1);
        let overflow = AtomicBool::new(false);
        queue_event(&tx, &overflow, "/a.php".into());
        queue_event(&tx, &overflow, "/b.php".into());
        assert!(overflow.load(Ordering::Relaxed));
    }
    #[test]
    fn baseline_ignores_event_delivery_identity() {
        let p = json!({"event_id":Uuid::new_v4(),"file_hash":"a","event_type":"file_content"});
        let mut q = p.clone();
        q["event_id"] = json!(Uuid::new_v4());
        assert_eq!(baseline(&p).signature, baseline(&q).signature);
    }
}
