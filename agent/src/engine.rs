use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    ffi::CString,
    fs::{self, File},
    io::{self, Read},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::{ffi::OsStrExt, fs::MetadataExt},
    },
    path::{Component, Path, PathBuf},
    time::Duration,
};

#[derive(Debug, Clone)]
pub struct EngineConfig {
    pub roots: Vec<PathBuf>,
    pub exclusions: Vec<PathBuf>,
    pub max_file_bytes: u64,
    pub max_files: usize,
    pub scan_timeout_secs: u64,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanOutcome {
    pub path: PathBuf,
    pub event_type: String,
    pub hash: Option<String>,
    pub size: u64,
    pub score: u8,
    pub level: String,
    pub yara_matches: Vec<Value>,
    pub ast_findings: Vec<Value>,
    pub entropy: Option<f64>,
    pub metadata: Value,
}
#[derive(Debug, Default)]
pub struct Discovery {
    pub paths: Vec<PathBuf>,
    pub directories: Vec<PathBuf>,
    pub complete: bool,
    pub reasons: Vec<String>,
}
pub struct Engine {
    pub config: EngineConfig,
    rules: yara_x::Rules,
}

pub fn compile_rules(sources: &[(String, String)]) -> Result<yara_x::Rules, String> {
    if sources.len() > 256 || sources.iter().map(|(_, s)| s.len()).sum::<usize>() > 1_048_576 {
        return Err("RULE_LIMIT".into());
    }
    let mut compiler = yara_x::Compiler::new();
    for (_, source) in sources {
        if source.len() > 65_536 || source.to_ascii_lowercase().contains("include") {
            return Err("RULE_LIMIT_OR_INCLUDE".into());
        }
        compiler
            .add_source(source.as_str())
            .map_err(|e| e.to_string())?;
    }
    if !compiler.warnings().is_empty() {
        return Err("RULE_COMPILER_WARNING".into());
    }
    Ok(compiler.build())
}
impl Engine {
    pub fn new(config: EngineConfig, rules: yara_x::Rules) -> Result<Self, String> {
        if config.roots.is_empty()
            || config.roots.len() > 32
            || config.max_files == 0
            || config.max_files > 10_000
            || config.max_file_bytes == 0
            || config.max_file_bytes > 8_388_608
            || config.scan_timeout_secs == 0
            || config.scan_timeout_secs > 5
        {
            return Err("ENGINE_LIMIT".into());
        }
        for root in &config.roots {
            validate_absolute(root).map_err(|_| "INVALID_ROOT")?;
            if root == Path::new("/") {
                return Err("ROOT_TOO_BROAD".into());
            }
            open_absolute(root, true).map_err(|_| "UNSAFE_ROOT")?;
        }
        for exclusion in &config.exclusions {
            validate_absolute(exclusion).map_err(|_| "INVALID_EXCLUSION")?;
        }
        Ok(Self { config, rules })
    }
    pub fn replace_rules(&mut self, sources: &[(String, String)]) -> Result<(), String> {
        let rules = compile_rules(sources)?;
        self.rules = rules;
        Ok(())
    }
    pub fn discover(&self) -> Discovery {
        let mut result = Discovery {
            complete: true,
            ..Default::default()
        };
        let mut entries = 0;
        for (root_index, root) in self.config.roots.iter().enumerate() {
            match open_absolute(root, true) {
                Ok(fd) => self.walk(&fd, root, 0, &mut entries, &mut result),
                Err(_) => {
                    result.complete = false;
                    result.reasons.push("ROOT_UNAVAILABLE".into());
                }
            }
            if result.paths.len() >= self.config.max_files {
                if root_index + 1 < self.config.roots.len() {
                    result.complete = false;
                    result.reasons.push("ENTRY_LIMIT".into());
                }
                break;
            }
        }
        result.directories.sort();
        result.directories.dedup();
        result.paths.sort();
        result.paths.dedup();
        result.reasons.sort();
        result.reasons.dedup();
        result
    }
    fn walk(&self, fd: &File, path: &Path, depth: usize, entries: &mut usize, out: &mut Discovery) {
        if out.directories.len() >= 1024 {
            out.complete = false;
            out.reasons.push("WATCH_DIRECTORY_LIMIT".into());
            return;
        }
        out.directories.push(path.to_path_buf());
        if depth >= 32 {
            out.complete = false;
            out.reasons.push("DEPTH_LIMIT".into());
            return;
        }
        #[cfg(target_os = "linux")]
        let dirpath = PathBuf::from(format!("/proc/self/fd/{}", fd.as_raw_fd()));
        #[cfg(not(target_os = "linux"))]
        let dirpath = path.to_path_buf();
        let listing = match fs::read_dir(dirpath) {
            Ok(x) => x,
            Err(_) => {
                out.complete = false;
                out.reasons.push("DIRECTORY_UNREADABLE".into());
                return;
            }
        };
        for entry in listing {
            if *entries >= self.config.max_files.saturating_mul(8)
                || out.paths.len() >= self.config.max_files
            {
                out.complete = false;
                out.reasons.push("ENTRY_LIMIT".into());
                return;
            }
            *entries += 1;
            let entry = match entry {
                Ok(e) => e,
                Err(_) => {
                    out.complete = false;
                    out.reasons.push("DIRECTORY_UNREADABLE".into());
                    continue;
                }
            };
            let name = entry.file_name();
            let child = path.join(&name);
            if child.to_str().is_none() {
                out.complete = false;
                out.reasons.push("PATH_ENCODING".into());
                continue;
            }
            if self.config.exclusions.iter().any(|x| child.starts_with(x)) {
                continue;
            }
            // Open the child relative to the anchored descriptor; symlinks and special files never enter scan data.
            let childfd = match open_child(fd, &name, false) {
                Ok(f) => f,
                Err(e) => {
                    if e.raw_os_error() != Some(libc::ELOOP)
                        && e.kind() != io::ErrorKind::NotFound
                        && e.kind() != io::ErrorKind::InvalidInput
                    {
                        out.complete = false;
                        out.reasons.push("ENTRY_UNREADABLE".into());
                    }
                    continue;
                }
            };
            let meta = match childfd.metadata() {
                Ok(m) => m,
                Err(_) => {
                    out.complete = false;
                    out.reasons.push("ENTRY_UNREADABLE".into());
                    continue;
                }
            };
            if meta.is_dir() {
                self.walk(&childfd, &child, depth + 1, entries, out);
            } else if meta.is_file() && supported(&child) {
                out.paths.push(child);
            }
        }
    }
    pub fn scan_path(&self, path: &Path, previous_hash: Option<&str>) -> ScanOutcome {
        self.scan_with_hook(path, previous_hash, || {})
    }
    fn scan_with_hook(
        &self,
        path: &Path,
        previous_hash: Option<&str>,
        hook: impl FnOnce(),
    ) -> ScanOutcome {
        let unknown = |reason: &str| ScanOutcome {
            path: path.to_path_buf(),
            event_type: "unreadable".into(),
            hash: None,
            size: 0,
            score: 0,
            level: "low".into(),
            yara_matches: vec![],
            ast_findings: vec![],
            entropy: None,
            metadata: json!({"source":"rust_agent","reason":reason,"unsupported":["ml"]}),
        };
        if validate_absolute(path).is_err()
            || !supported(path)
            || self.config.exclusions.iter().any(|x| path.starts_with(x))
        {
            return unknown("PATH_POLICY");
        }
        let Some(root) = self
            .config
            .roots
            .iter()
            .filter(|r| path.starts_with(r))
            .max_by_key(|r| r.components().count())
        else {
            return unknown("OUTSIDE_ROOT");
        };
        let mut file = match open_under(root, path) {
            Ok(f) => f,
            Err(e) => {
                let mut v = unknown("OPEN_FAILED");
                if e.kind() == io::ErrorKind::NotFound {
                    v.event_type = "deleted".into();
                }
                return v;
            }
        };
        let before = match file.metadata() {
            Ok(m) => m,
            Err(_) => return unknown("STAT_FAILED"),
        };
        if !before.is_file() {
            return unknown("NOT_REGULAR");
        }
        if before.len() > self.config.max_file_bytes {
            return unknown("FILE_TOO_LARGE");
        }
        let mut data = Vec::with_capacity(before.len() as usize);
        if (&mut file)
            .take(self.config.max_file_bytes + 1)
            .read_to_end(&mut data)
            .is_err()
        {
            return unknown("READ_FAILED");
        }
        hook();
        let after = match file.metadata() {
            Ok(m) => m,
            Err(_) => return unknown("STAT_FAILED"),
        };
        let reopened = match open_under(root, path).and_then(|f| f.metadata()) {
            Ok(m) => m,
            Err(_) => return unknown("FILE_CHANGED_DURING_SCAN"),
        };
        if data.len() as u64 > self.config.max_file_bytes
            || fingerprint(&before) != fingerprint(&after)
            || fingerprint(&after) != fingerprint(&reopened)
            || data.len() as u64 != after.len()
        {
            return unknown("FILE_CHANGED_DURING_SCAN");
        }
        let hash = format!("{:x}", Sha256::digest(&data));
        let mut scanner = yara_x::Scanner::new(&self.rules);
        scanner.set_timeout(Duration::from_secs(self.config.scan_timeout_secs));
        scanner.max_matches_per_pattern(16);
        scanner.fast_scan(true);
        let hits = match scanner.scan(&data) {
            Ok(r) => r,
            Err(_) => return unknown("YARA_SCAN_FAILED"),
        };
        let mut yara_matches = vec![];
        let mut yara_score = 0u8;
        let mut yara_count = 0usize;
        for rule in hits.matching_rules() {
            yara_count += 1;
            let severity = rule
                .metadata()
                .find_map(|(k, v)| {
                    if let ("severity", yara_x::MetaValue::String(value)) = (k, v) {
                        Some(value.to_ascii_lowercase())
                    } else {
                        None
                    }
                })
                .unwrap_or_default();
            yara_score = yara_score.max(if severity == "critical" {
                40
            } else if severity == "high" {
                30
            } else {
                15
            });
            if yara_matches.len() < 128 {
                yara_matches.push(json!({"rule":rule.identifier(),"severity":if severity == "critical"{"critical"}else if severity == "high"{"high"}else{"medium"}}));
            }
        }
        let (ast_findings, ast_complete) = php_findings(path, &data);
        let ast_score = ast_findings
            .iter()
            .map(|v| match v["severity"].as_str() {
                Some("high") => 30,
                Some("medium") => 15,
                _ => 5,
            })
            .max()
            .unwrap_or(0);
        let entropy = entropy(&data);
        let entropy_score = if entropy > 5.8 {
            15
        } else if entropy > 5.5 {
            10
        } else {
            0
        };
        let anomalous = after.mode() & 0o113 != 0;
        let changed = previous_hash != Some(hash.as_str());
        let meta_score = if anomalous {
            15
        } else if changed {
            5
        } else {
            0
        };
        let score = (yara_score + ast_score + entropy_score + meta_score).min(100);
        if file
            .metadata()
            .map_or(true, |m| fingerprint(&after) != fingerprint(&m))
            || open_under(root, path)
                .and_then(|f| f.metadata())
                .map_or(true, |m| fingerprint(&after) != fingerprint(&m))
        {
            return unknown("FILE_CHANGED_DURING_SCAN");
        }
        let unsupported = if ast_complete {
            vec!["ml"]
        } else {
            vec!["ml", "php_ast_parse_error"]
        };
        let ast_at_limit = ast_findings.len() == 128;
        ScanOutcome {
            path: path.to_path_buf(),
            event_type: "file_content".into(),
            hash: Some(hash),
            size: data.len() as u64,
            score,
            level: risk_level(score).into(),
            yara_matches,
            ast_findings,
            entropy: Some((entropy * 1000.).round() / 1000.),
            metadata: json!({"source":"rust_agent","analyzers":{"fim_changed":changed,"yara":true,"yara_matches_truncated":yara_count>128,"ast_findings_at_limit":ast_at_limit,"php_ast":ast_complete,"entropy":true,"metadata":{"uid":after.uid(),"mode":format!("{:o}",after.mode()&0o777),"world_writable":after.mode()&2!=0,"executable":after.mode()&0o111!=0}},"unsupported":unsupported,"file_extension":path.extension().and_then(|s|s.to_str()).unwrap_or("")}),
        }
    }
}
pub fn risk_level(score: u8) -> &'static str {
    if score >= 80 {
        "critical"
    } else if score >= 60 {
        "high"
    } else if score >= 40 {
        "medium"
    } else {
        "low"
    }
}
pub fn supported(path: &Path) -> bool {
    path.file_name().is_some_and(|n| n == ".htaccess")
        || path.extension().and_then(|s| s.to_str()).is_some_and(|s| {
            ["php", "phtml", "php5", "php7", "phar"].contains(&s.to_ascii_lowercase().as_str())
        })
}
fn entropy(data: &[u8]) -> f64 {
    if data.is_empty() {
        return 0.;
    }
    let mut counts = [0usize; 256];
    for b in data {
        counts[*b as usize] += 1;
    }
    counts
        .iter()
        .filter(|n| **n > 0)
        .map(|n| {
            let p = *n as f64 / data.len() as f64;
            -p * p.log2()
        })
        .sum()
}
fn fingerprint(m: &fs::Metadata) -> (u64, u64, u64, i64, i64, i64, i64) {
    (
        m.dev(),
        m.ino(),
        m.len(),
        m.mtime(),
        m.mtime_nsec(),
        m.ctime(),
        m.ctime_nsec(),
    )
}
fn validate_absolute(path: &Path) -> io::Result<()> {
    if path.to_str().is_none()
        || !path.is_absolute()
        || path.as_os_str().len() > 1024
        || path
            .components()
            .any(|c| !matches!(c, Component::RootDir | Component::Normal(_)))
    {
        Err(io::Error::other("invalid path"))
    } else {
        Ok(())
    }
}
fn open_child(parent: &File, name: &std::ffi::OsStr, directory: bool) -> io::Result<File> {
    let name = CString::new(name.as_bytes())?;
    #[cfg(target_os = "linux")]
    {
        // O_PATH prevents opening a raced-in device/FIFO. Reopen only the anchored, verified regular inode or directory.
        let raw = unsafe {
            libc::openat(
                parent.as_raw_fd(),
                name.as_ptr(),
                libc::O_PATH | libc::O_NOFOLLOW | libc::O_CLOEXEC,
            )
        };
        if raw < 0 {
            return Err(io::Error::last_os_error());
        }
        let anchor = unsafe { File::from_raw_fd(raw) };
        let meta = anchor.metadata()?;
        if meta.file_type().is_symlink() {
            return Err(io::Error::from_raw_os_error(libc::ELOOP));
        }
        if (!meta.is_file() && !meta.is_dir()) || (directory && !meta.is_dir()) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "not regular/directory",
            ));
        }
        return File::open(format!("/proc/self/fd/{}", anchor.as_raw_fd()));
    }
    #[cfg(not(target_os = "linux"))]
    {
        let flags = libc::O_RDONLY
            | libc::O_CLOEXEC
            | libc::O_NOFOLLOW
            | libc::O_NONBLOCK
            | if directory { libc::O_DIRECTORY } else { 0 };
        let fd = unsafe { libc::openat(parent.as_raw_fd(), name.as_ptr(), flags) };
        if fd < 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(unsafe { File::from_raw_fd(fd) })
        }
    }
}
fn open_absolute(path: &Path, directory: bool) -> io::Result<File> {
    validate_absolute(path)?;
    let mut fd = File::open("/")?;
    let parts: Vec<_> = path
        .components()
        .filter_map(|c| {
            if let Component::Normal(n) = c {
                Some(n)
            } else {
                None
            }
        })
        .collect();
    for (i, p) in parts.iter().enumerate() {
        fd = open_child(&fd, p, directory || i + 1 < parts.len())?;
    }
    Ok(fd)
}
fn open_under(root: &Path, path: &Path) -> io::Result<File> {
    // Only absence below an opened watch root proves deletion.
    let mut fd = open_absolute(root, true).map_err(|e| {
        if e.kind() == io::ErrorKind::NotFound {
            io::Error::other("watch root unavailable")
        } else {
            e
        }
    })?;
    let rel = path.strip_prefix(root).map_err(io::Error::other)?;
    let parts: Vec<_> = rel.components().collect();
    if parts.is_empty() {
        return Err(io::Error::other("not file"));
    }
    for (i, p) in parts.iter().enumerate() {
        let Component::Normal(n) = p else {
            return Err(io::Error::other("invalid path"));
        };
        fd = open_child(&fd, n, i + 1 < parts.len())?;
    }
    Ok(fd)
}
fn php_findings(path: &Path, data: &[u8]) -> (Vec<Value>, bool) {
    if path.file_name().is_some_and(|n| n == ".htaccess") {
        return (vec![], true);
    }
    let mut parser = tree_sitter::Parser::new();
    if parser
        .set_language(&tree_sitter_php::LANGUAGE_PHP.into())
        .is_err()
    {
        return (vec![], false);
    }
    #[allow(deprecated)]
    parser.set_timeout_micros(250_000);
    let Some(tree) = parser.parse(data, None) else {
        return (vec![], false);
    };
    if tree.root_node().has_error() {
        return (vec![], false);
    }
    let mut findings = vec![];
    let mut cursor = tree.walk();
    let mut count = 0;
    loop {
        count += 1;
        if count > 100_000 {
            return (findings, false);
        }
        let node = cursor.node();
        if node.kind() == "function_call_expression"
            && let Some(f) = node.child_by_field_name("function")
            && f.kind() == "name"
        {
            let name = f.utf8_text(data).unwrap_or("").to_ascii_lowercase();
            let kind = match name.as_str() {
                "eval" => Some(("dynamic_execution", "high")),
                "exec" | "system" | "passthru" | "shell_exec" | "popen" | "proc_open" => {
                    Some(("shell_execution", "high"))
                }
                "assert" | "create_function" | "call_user_func" | "call_user_func_array" => {
                    Some(("dynamic_execution", "medium"))
                }
                "base64_decode" | "gzinflate" | "str_rot13" => Some(("encoded_payload", "low")),
                _ => None,
            };
            if let Some((kind, severity)) = kind {
                let finding = json!({"type":kind,"severity":severity,"detail":format!("{name}() call"),"lineno":node.start_position().row+1});
                if findings.len() < 128 {
                    findings.push(finding);
                } else {
                    let weight = |v: &Value| match v["severity"].as_str() {
                        Some("high") => 3,
                        Some("medium") => 2,
                        _ => 1,
                    };
                    if let Some((index, minimum)) =
                        findings.iter().enumerate().min_by_key(|(_, v)| weight(v))
                        && weight(&finding) > weight(minimum)
                    {
                        findings[index] = finding;
                    }
                }
            }
        }
        if cursor.goto_first_child() {
            continue;
        }
        loop {
            if cursor.goto_next_sibling() {
                break;
            }
            if !cursor.goto_parent() {
                return (findings, true);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    fn fixture() -> (PathBuf, Engine) {
        let root = std::env::temp_dir().join(format!("appmon-engine-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&root).unwrap();
        let root = fs::canonicalize(root).unwrap();
        let rules = compile_rules(&[(
            "test".into(),
            "rule Test { meta: severity=\"critical\" strings: $a=\"IndoXploit\" condition: $a }"
                .into(),
        )])
        .unwrap();
        let e = Engine::new(
            EngineConfig {
                roots: vec![root.clone()],
                exclusions: vec![],
                max_file_bytes: 1024,
                max_files: 100,
                scan_timeout_secs: 1,
            },
            rules,
        )
        .unwrap();
        (root, e)
    }
    #[test]
    fn missing_root_is_not_deletion_proof() {
        let (root, engine) = fixture();
        let path = root.join("a.php");
        fs::write(&path, b"<?php echo 1;").unwrap();
        let moved = root.with_extension("offline");
        fs::rename(&root, &moved).unwrap();
        let outcome = engine.scan_path(&path, None);
        fs::rename(&moved, &root).unwrap();
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(outcome.event_type, "unreadable");
    }
    #[test]
    fn scanner_ast_entropy_fim_and_unknown() {
        let (root, e) = fixture();
        let p = root.join("a.php");
        fs::write(&p, b"<?php eval(base64_decode('IndoXploit')); system('x');").unwrap();
        let s = e.scan_path(&p, None);
        assert_eq!(s.event_type, "file_content");
        assert_eq!(s.yara_matches.len(), 1);
        assert!(s.ast_findings.len() >= 3, "{:?}", s.ast_findings);
        assert!(s.score >= 75);
        assert_eq!(s.metadata["analyzers"]["fim_changed"], true);
        assert_eq!(
            e.scan_path(&p, s.hash.as_deref()).metadata["analyzers"]["fim_changed"],
            false
        );
        fs::write(&p, vec![0; 1025]).unwrap();
        assert_eq!(e.scan_path(&p, None).metadata["reason"], "FILE_TOO_LARGE");
        fs::remove_file(&p).unwrap();
        assert_eq!(e.scan_path(&p, None).event_type, "deleted");
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn symlinks_and_changed_during_scan() {
        let (root, e) = fixture();
        let p = root.join("a.php");
        fs::write(&p, b"<?php echo 1;").unwrap();
        symlink(&p, root.join("link.php")).unwrap();
        assert_eq!(
            e.scan_path(&root.join("link.php"), None).event_type,
            "unreadable"
        );
        assert_eq!(e.discover().paths, vec![p.clone()]);
        let outside = root.with_extension("outside");
        fs::create_dir(&outside).unwrap();
        fs::write(outside.join("escape.php"), b"IndoXploit").unwrap();
        symlink(&outside, root.join("escape")).unwrap();
        assert_eq!(
            e.scan_path(&root.join("escape/escape.php"), None)
                .event_type,
            "unreadable"
        );
        fs::remove_dir_all(outside).unwrap();
        let s = e.scan_with_hook(&p, None, || fs::write(&p, b"<?php echo 2;").unwrap());
        assert_eq!(s.metadata["reason"], "FILE_CHANGED_DURING_SCAN");
        assert!(s.hash.is_none());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn invalid_rules_preserve_known_good() {
        let (root, mut e) = fixture();
        assert!(
            e.replace_rules(&[("bad".into(), "rule broken {".into())])
                .is_err()
        );
        let p = root.join("a.php");
        fs::write(&p, b"IndoXploit").unwrap();
        assert_eq!(e.scan_path(&p, None).yara_matches.len(), 1);
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn baseline_yara_rules_compile_and_match_corpus() {
        let (root, mut engine) = fixture();
        engine
            .replace_rules(&[(
                "baseline".into(),
                include_str!("../rules/default.yar").into(),
            )])
            .unwrap();
        let cases: &[(&[u8], &str)] = &[
            (b"<?php echo 'IndoXploit';", "IndoXploit_Webshell"),
            (
                b"<?php eval(base64_decode($x)); shell_exec($x);",
                "PHP_Backdoor_Obfuscated",
            ),
            (
                b"<?php /* slot gacor togel online */",
                "Judi_Online_Injection",
            ),
        ];
        for (body, expected) in cases {
            let path = root.join("fixture.php");
            fs::write(&path, body).unwrap();
            let scan = engine.scan_path(&path, None);
            assert!(
                scan.yara_matches.iter().any(|x| x["rule"] == *expected),
                "{scan:?}"
            );
        }
        let path = root.join("clean.php");
        fs::write(&path, b"<?php echo 'Hello world';").unwrap();
        assert!(engine.scan_path(&path, None).yara_matches.is_empty());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn limits_exclusions_and_directory_symlinks() {
        let (root, mut engine) = fixture();
        let sub = root.join("sub");
        fs::create_dir(&sub).unwrap();
        fs::write(sub.join("a.php"), b"<?php echo 1;").unwrap();
        symlink(&sub, root.join("linked")).unwrap();
        let discovery = engine.discover();
        assert!(discovery.complete);
        assert_eq!(discovery.paths, vec![sub.join("a.php")]);
        engine.config.exclusions.push(sub.clone());
        assert!(engine.discover().paths.is_empty());
        assert_eq!(
            engine.scan_path(&sub.join("a.php"), None).metadata["reason"],
            "PATH_POLICY"
        );
        engine.config.exclusions.clear();
        engine.config.max_files = 1;
        fs::write(root.join("second.php"), b"test").unwrap();
        assert!(!engine.discover().complete);
        fs::remove_dir_all(root).unwrap();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn special_files_and_root_symlinks_never_scanned() {
        let (root, engine) = fixture();
        let pipe = root.join("pipe.php");
        let c = CString::new(pipe.as_os_str().as_bytes()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
        assert_eq!(engine.scan_path(&pipe, None).event_type, "unreadable");
        assert!(engine.discover().paths.is_empty());
        let alias = root.with_extension("alias");
        symlink(&root, &alias).unwrap();
        let mut config = engine.config.clone();
        config.roots = vec![alias.clone()];
        assert!(Engine::new(config, compile_rules(&[]).unwrap()).is_err());
        fs::remove_file(alias).unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn directory_watch_inventory_is_bounded() {
        let (root, mut engine) = fixture();
        engine.config.max_files = 10000;
        for i in 0..1026 {
            fs::create_dir(root.join(format!("d{i}"))).unwrap();
        }
        let discovery = engine.discover();
        assert!(!discovery.complete);
        assert_eq!(discovery.directories.len(), 1024);
        assert!(discovery.directories.contains(&root));
        assert!(
            discovery
                .reasons
                .iter()
                .any(|s| s == "WATCH_DIRECTORY_LIMIT")
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn capped_evidence_preserves_highest_scoring_severity() {
        let (root, mut engine) = fixture();
        let rules = (0..129)
            .map(|n| {
                (
                    format!("r{n}"),
                    format!(
                        "rule r{n} {{ meta: severity=\"{}\" strings: $a=\"base64_decode\" condition: $a }}",
                        if n == 128 { "critical" } else { "low" }
                    ),
                )
            })
            .collect::<Vec<_>>();
        engine.replace_rules(&rules).unwrap();
        let mut data = String::from("<?php ");
        for _ in 0..130 {
            data.push_str("base64_decode($x);");
        }
        data.push_str("eval($x);");
        engine.config.max_file_bytes = 8192;
        let path = root.join("a.php");
        fs::write(&path, data).unwrap();
        let scan = engine.scan_path(&path, None);
        assert_eq!(scan.yara_matches.len(), 128);
        assert_eq!(scan.metadata["analyzers"]["yara_matches_truncated"], true);
        assert_eq!(scan.ast_findings.len(), 128);
        assert!(scan.ast_findings.iter().any(|x| x["severity"] == "high"));
        assert!(scan.score >= 75, "{scan:?}");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn actual_yara_timeout_is_unknown_without_content_ack() {
        let (root, mut engine) = fixture();
        let source = "rule Slow { strings: $a=\"timeout-fixture\" condition: $a and for all i in (0..1000000000) : (uint8(i % filesize) != 255) }";
        assert!(
            engine
                .replace_rules(&[("slow".into(), source.into())])
                .is_err()
        );
        // Force the compiler-warning fixture only inside this test to exercise the scanner's timeout defense.
        let mut compiler = yara_x::Compiler::new();
        compiler.add_source(source).unwrap();
        engine.rules = compiler.build();
        let path = root.join("slow.php");
        fs::write(&path, b"timeout-fixture").unwrap();
        let start = std::time::Instant::now();
        let scan = engine.scan_path(&path, None);
        assert_eq!(scan.metadata["reason"], "YARA_SCAN_FAILED");
        assert!(scan.hash.is_none());
        assert_eq!(scan.event_type, "unreadable");
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "best effort timeout overran test allowance"
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn ast_does_not_match_comment_or_string_and_parse_errors_unknown() {
        let p = Path::new("/a.php");
        let (f, ok) = php_findings(p, b"<?php // system('x');\n$x=\"eval('x')\";");
        assert!(ok);
        assert!(f.is_empty());
        assert!(!php_findings(p, b"<?php eval(").1);
        assert_eq!(risk_level(39), "low");
        assert_eq!(risk_level(40), "medium");
        assert_eq!(risk_level(60), "high");
        assert_eq!(risk_level(80), "critical");
    }
}
