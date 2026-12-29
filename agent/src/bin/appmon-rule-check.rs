// Source-only WebShield validator. Never deserialize compiled rules or scan files.
use std::io::{self, Read};
use std::process::ExitCode;

fn validate(input: impl Read) -> Result<(), ()> {
    // JSON escapes can expand a byte sixfold plus array delimiters.
    const LIMIT: u64 = 6 * 1_048_576 + 1024;
    let mut bytes = Vec::new();
    input
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| ())?;
    if bytes.len() as u64 > LIMIT {
        return Err(());
    }
    let batch: Vec<String> = serde_json::from_slice(&bytes).map_err(|_| ())?;
    if batch.is_empty()
        || batch
            .iter()
            .any(|s| s.trim().is_empty() || s.contains('\0'))
    {
        return Err(());
    }
    let sources: Vec<_> = batch.into_iter().map(|s| (String::new(), s)).collect();
    appmon_agent::engine::compile_rules(&sources)
        .map(|_| ())
        .map_err(|_| ())
}

fn main() -> ExitCode {
    if validate(io::stdin().lock()).is_ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
