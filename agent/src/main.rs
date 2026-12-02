use appmon_agent::{config::Config, engine::compile_rules, runtime};
use std::path::Path;
#[tokio::main(flavor = "multi_thread", worker_threads = 2)]
async fn main() {
    if let Err(e) = execute().await {
        eprintln!("appmon-agent: {e}");
        std::process::exit(1);
    }
}
async fn execute() -> Result<(), String> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args == ["--version"] {
        println!("appmon-agent {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if args.len() != 3 {
        return Err("usage: appmon-agent <run|scan-once|check-config> --config PATH; compile-rules --rules PATH".into());
    }
    if args[0] == "compile-rules" && args[1] == "--rules" {
        use std::io::Read;
        let mut bytes = String::new();
        std::fs::File::open(&args[2])
            .map_err(|_| "rules unavailable")?
            .take(65537)
            .read_to_string(&mut bytes)
            .map_err(|_| "rules read failed")?;
        compile_rules(&[("input".into(), bytes)])?;
        println!("rules compile valid (YARA-X)");
        return Ok(());
    }
    if args[1] != "--config" {
        return Err("expected --config".into());
    }
    let c = Config::load(Path::new(&args[2]))?;
    match args[0].as_str() {
        "check-config" => {
            c.credential()?;
            appmon_agent::hub::Hub::new(
                &c.hub_url,
                "configuration-check-placeholder-key",
                c.allow_insecure_loopback,
            )
            .map_err(|_| "invalid hub configuration")?;
            println!("config valid");
            Ok(())
        }
        "scan-once" => {
            let s = runtime::prepare(&c)?;
            runtime::scan_once(&c, &s)?;
            println!("scan complete; durable spool retained");
            Ok(())
        }
        "run" => runtime::run(c).await,
        _ => Err("unknown command".into()),
    }
}
