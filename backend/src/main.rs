use app_mon_backend::{
    app::{self, AppState},
    auth::{self, AuthService},
    config::{SecuritySettings, Settings},
    configuration::ConfigurationService,
    database, importer,
};
use std::{path::Path, process::ExitCode, sync::Arc, time::Duration};
use tokio::net::TcpListener;
async fn signal() {
    #[cfg(unix)]
    {
        let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("install SIGTERM");
        tokio::select! { _ = tokio::signal::ctrl_c() => {}, _ = term.recv() => {} }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}
fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .json()
        .with_env_filter("info,sqlx=off")
        .with_target(false)
        .init();
    let args: Vec<_> = std::env::args().skip(1).collect();
    if let Some(result) = app_mon_backend::production::early(&args) {
        return match result {
            Ok(()) => ExitCode::SUCCESS,
            Err(code) => {
                tracing::error!(code, "production command failed");
                ExitCode::FAILURE
            }
        };
    }
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .max_blocking_threads(2)
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(_) => return ExitCode::FAILURE,
    };
    let outcome = runtime.block_on(run());
    // Reserve one second for blocking workers within the total 30-second drain budget.
    runtime.shutdown_timeout(Duration::from_secs(1));
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            tracing::error!(code = message, "backend stopped");
            ExitCode::FAILURE
        }
    }
}
async fn run() -> Result<(), &'static str> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|s| s == "config-key") {
        return app_mon_backend::production::config_key(&args[1..]).await;
    }
    if args.first().is_some_and(|s| s == "setup-production") {
        return app_mon_backend::production::setup().await;
    }
    if args == ["restore-service"] {
        return tokio::select! {
            _ = signal() => Ok(()),
            result = app_mon_backend::netwatch_restore_worker::serve(tokio_util::sync::CancellationToken::new()) => result,
        };
    }
    if args.first().is_some_and(|s| s == "netwatch-restore-worker") {
        let id = args
            .get(1)
            .and_then(|s| uuid::Uuid::parse_str(s).ok())
            .ok_or("RESTORE_JOB_INVALID")?;
        return app_mon_backend::netwatch_restore_worker::restore(id).await;
    }
    if args.is_empty() && std::env::var("APPMON_MAINTENANCE").as_deref() == Ok("1") {
        return Err("MAINTENANCE_REQUIRES_OFFLINE_COMMAND");
    }
    if app_mon_backend::backup::cli(&args).await? {
        return Ok(());
    }
    if args.first().is_some_and(|arg| arg == "storage-policy") {
        let mut raw = None;
        let mut summary = None;
        let mut compression = None;
        let mut confirm = false;
        let mut disable = false;
        for option in &args[1..] {
            if option == "--confirm-purge" {
                confirm = true;
            } else if option == "--disable" {
                disable = true;
            } else if let Some(value) = option.strip_prefix("--raw-days=") {
                raw = Some(value.parse::<i32>().map_err(|_| "INVALID_STORAGE_POLICY")?);
            } else if let Some(value) = option.strip_prefix("--summary-days=") {
                summary = Some(value.parse::<i32>().map_err(|_| "INVALID_STORAGE_POLICY")?);
            } else if let Some(value) = option.strip_prefix("--compression-days=") {
                compression = Some(value.parse::<i32>().map_err(|_| "INVALID_STORAGE_POLICY")?);
            } else {
                return Err("INVALID_STORAGE_POLICY_OPTION");
            }
        }
        if (disable && (raw.is_some() || summary.is_some() || compression.is_some()))
            || (!disable && raw.is_none() && summary.is_none() && compression.is_none())
        {
            return Err("INVALID_STORAGE_POLICY");
        }
        let settings = Settings::load()?;
        let pool = database::pool(&settings);
        let report = app_mon_backend::analytics::configure_storage_policies(
            &pool,
            raw,
            summary,
            compression,
            confirm,
        )
        .await
        .map_err(|_| "STORAGE_POLICY_FAILED")?;
        println!(
            "{}",
            serde_json::to_string(&report).map_err(|_| "STORAGE_POLICY_REPORT_FAILED")?
        );
        pool.close().await;
        return Ok(());
    }
    if args
        .first()
        .is_some_and(|arg| arg == "import-legacy-stream")
    {
        if args.len() != 3 || !["--dry-run", "--apply"].contains(&args[2].as_str()) {
            return Err(
                "usage: app-mon-backend import-legacy-stream <manifest.json> [--dry-run|--apply]",
            );
        }
        let (prepared, history) = importer::prepare_stream(Path::new(&args[1])).map_err(|e| {
            eprintln!("STREAM_VALIDATION: {e}");
            "STREAM_SNAPSHOT_INVALID"
        })?;
        if args[2] == "--dry-run" {
            println!(
                "{}",
                serde_json::to_string(prepared.report()).map_err(|_| "IMPORT_REPORT_FAILED")?
            );
            return Ok(());
        }
        if std::env::var("APPMON_MAINTENANCE").as_deref() != Ok("1") {
            return Err("MAINTENANCE_REQUIRED");
        }
        let settings = Settings::load()?;
        let security = SecuritySettings::load()?;
        let configuration = ConfigurationService::new(security.master_key, security.master_key_id)?;
        let pool = database::pool(&settings);
        let report = importer::apply_stream(&pool, prepared, &configuration, &history)
            .await
            .map_err(|_| "IMPORT_FAILED")?;
        println!(
            "{}",
            serde_json::to_string(&report).map_err(|_| "IMPORT_REPORT_FAILED")?
        );
        pool.close().await;
        return Ok(());
    }
    if args.first().is_some_and(|arg| arg == "import-legacy") {
        if !(args.len() == 2
            || (args.len() == 3 && ["--dry-run", "--apply"].contains(&args[2].as_str())))
        {
            return Err("usage: app-mon-backend import-legacy <snapshot.json> [--dry-run|--apply]");
        }
        let path = Path::new(&args[1]);
        if std::fs::metadata(path)
            .map_err(|_| "SNAPSHOT_READ_FAILED")?
            .len()
            > 50 * 1024 * 1024
        {
            return Err("SNAPSHOT_TOO_LARGE");
        }
        let bytes = std::fs::read(path).map_err(|_| "SNAPSHOT_READ_FAILED")?;
        let prepared = importer::parse_snapshot(&bytes).map_err(|_| "SNAPSHOT_INVALID")?;
        if args.get(2).map(String::as_str) != Some("--apply") {
            println!(
                "{}",
                serde_json::to_string(&prepared.report()).map_err(|_| "IMPORT_REPORT_FAILED")?
            );
            return Ok(());
        }
        let settings = Settings::load()?;
        let security = SecuritySettings::load()?;
        let configuration = ConfigurationService::new(security.master_key, security.master_key_id)?;
        let pool = database::pool(&settings);
        let report = importer::apply(&pool, prepared, &configuration)
            .await
            .map_err(|_| "IMPORT_FAILED")?;
        println!(
            "{}",
            serde_json::to_string(&report).map_err(|_| "IMPORT_REPORT_FAILED")?
        );
        pool.close().await;
        return Ok(());
    }
    if args.first().is_some_and(|arg| arg == "export-legacy") {
        // Credentials belong to a separately restored legacy snapshot, never the application destination.
        if args.len() != 3 {
            return Err("usage: app-mon-backend export-legacy <output.json> <mapping.json>");
        }
        let output = Path::new(&args[1]);
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let file = options
            .open(output)
            .map_err(|_| "EXPORT_PATH_EXISTS_OR_INVALID")?;
        let legacy_url =
            std::env::var("LEGACY_DATABASE_URL").map_err(|_| "LEGACY_DATABASE_URL is required")?;
        let settings = Settings::parse(|key| (key == "DATABASE_URL").then(|| legacy_url.clone()))?;
        let pool = database::pool(&settings);
        let mapping = std::fs::read(&args[2]).map_err(|_| "MAPPING_READ_FAILED")?;
        let timezones: std::collections::BTreeMap<String, String> =
            serde_json::from_slice(&mapping).map_err(|_| "MAPPING_INVALID")?;
        let snapshot = importer::export_snapshot(&pool, timezones)
            .await
            .map_err(|_| "EXPORT_FAILED")?;
        use std::io::Write;
        let mut file = file;
        file.write_all(&snapshot)
            .map_err(|_| "EXPORT_WRITE_FAILED")?;
        file.sync_all().map_err(|_| "EXPORT_WRITE_FAILED")?;
        pool.close().await;
        return Ok(());
    }
    let settings = Settings::load()?;
    let pool = if args.is_empty() {
        database::api_pool(&settings)
    } else {
        database::pool(&settings)
    };
    if args == ["migrate"] {
        database::MIGRATOR
            .run(&pool)
            .await
            .map_err(|_| "MIGRATION_FAILED")?;
        pool.close().await;
        return Ok(());
    }
    let security = SecuritySettings::load()?;
    let peer_budget = std::env::var("APPMON_LOGIN_PEER_BUDGET").map_or(Ok(10), |raw| {
        raw.parse()
            .map_err(|_| "APPMON_LOGIN_PEER_BUDGET is invalid")
    })?;
    let auth = Arc::new(AuthService::new(security.auth)?.with_login_peer_budget(peer_budget)?);
    let configuration = Arc::new(ConfigurationService::new(
        security.master_key,
        security.master_key_id,
    )?);
    if args.first().is_some_and(|arg| arg == "dev-network-policy") {
        if std::env::var("APPMON_MAINTENANCE").as_deref() != Ok("1") {
            return Err("OFFLINE_POLICY_REQUIRES_MAINTENANCE");
        }
        let report =
            app_mon_backend::configuration::dev_network_policy(&pool, &configuration, &args[1..])
                .await
                .map_err(|_| "DEV_NETWORK_POLICY_FAILED")?;
        println!("{report}");
        pool.close().await;
        return Ok(());
    }
    if args.first().is_some_and(|arg| arg == "mfa-enroll") {
        if std::env::var("APPMON_MAINTENANCE").as_deref() != Ok("1") {
            return Err("MFA_ENROLL_REQUIRES_MAINTENANCE");
        }
        let (username, reset) = match &args[1..] {
            [username] => (username, false),
            [username, flag] if flag == "--reset" => (username, true),
            _ => return Err("usage: mfa-enroll <administrator> [--reset]"),
        };
        let enrollment =
            app_mon_backend::admin_mfa::provision(&pool, &configuration, username, reset)
                .await
                .map_err(|error| error.code)?;
        println!("{enrollment}");
        pool.close().await;
        return Ok(());
    }
    if args == ["bootstrap-admin"] {
        let username = std::env::var("BOOTSTRAP_ADMIN_USERNAME")
            .map_err(|_| "BOOTSTRAP_ADMIN_USERNAME is required")?;
        let password = std::env::var("BOOTSTRAP_ADMIN_PASSWORD")
            .map_err(|_| "BOOTSTRAP_ADMIN_PASSWORD is required")?;
        auth::bootstrap(&pool, &auth, &username, password)
            .await
            .map_err(|_| "BOOTSTRAP_FAILED")?;
        pool.close().await;
        return Ok(());
    }
    if !args.is_empty() {
        return Err(
            "usage: app-mon-backend [migrate|bootstrap-admin|import-legacy|export-legacy|storage-policy|backup-create|backup-verify|backup-restore|config-key]",
        );
    }
    app_mon_backend::netwatch_restore::recover().await?;
    app_mon_backend::netwatch_restore::wait_for_role_handoff(&pool).await?;
    // An unavailable DB does not take down liveness; readiness retries initialization.
    if !matches!(
        tokio::time::timeout(Duration::from_secs(2), configuration.initialize(&pool)).await,
        Ok(Ok(()))
    ) {
        tracing::warn!(
            code = "CONFIG_NOT_READY",
            "configuration pending database availability"
        );
    }
    let worker_pool = database::worker_pool(&settings);
    let state =
        AppState::new(pool.clone(), auth, configuration).with_worker_pool(worker_pool.clone());
    let background = state.for_background();
    let listener = TcpListener::bind(settings.bind)
        .await
        .map_err(|_| "HTTP_BIND_FAILED")?;
    let metrics = TcpListener::bind(settings.metrics_bind)
        .await
        .map_err(|_| "METRICS_BIND_FAILED")?;
    let security_scans = tokio::spawn(app_mon_backend::security_scanning::run(background.clone()));
    let backup = tokio::spawn(app_mon_backend::backup::run(background.clone()));
    let worker = tokio::spawn(app_mon_backend::monitoring::run(background.clone()));
    let delivery = tokio::spawn(app_mon_backend::alert_delivery::run(background.clone()));
    let alert_jobs = tokio::spawn(app_mon_backend::alert_jobs::run(background.clone()));
    let result_events = tokio::spawn(app_mon_backend::history::watch_result_revisions(
        background.clone(),
    ));
    let storage_forecast = tokio::spawn(app_mon_backend::storage_forecast::run(background));
    let heartbeat = tokio::spawn(app_mon_backend::heartbeat::run(state.clone()));
    let api_cancel = state.cancel.clone();
    let metrics_cancel = state.cancel.clone();
    let api = axum::serve(
        listener,
        app::router(state.clone()).into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .with_graceful_shutdown(api_cancel.cancelled_owned());
    let metrics = axum::serve(metrics, app::metrics_router(state.clone()))
        .with_graceful_shutdown(metrics_cancel.cancelled_owned());
    let servers = async {
        tokio::try_join!(api, metrics)
            .map(|_| ())
            .map_err(|_| "SERVER_FAILED")
    };
    tokio::pin!(servers);
    let completed = tokio::select! {
        result = &mut servers => Some(result),
        _ = signal() => None,
        _ = state.cancel.cancelled() => None,
    };
    state.cancel.cancel();
    tracing::info!("draining");
    let result = tokio::time::timeout(Duration::from_secs(29), async {
        let result = match completed {
            Some(result) => result,
            None => servers.await,
        };
        worker.await.map_err(|_| "WORKER_FAILED")?;
        security_scans.await.map_err(|_| "SECURITY_WORKER_FAILED")?;
        backup.await.map_err(|_| "BACKUP_WORKER_FAILED")?;
        alert_jobs.await.map_err(|_| "ALERT_JOBS_FAILED")?;
        delivery.await.map_err(|_| "ALERT_DELIVERY_FAILED")?;
        result_events.await.map_err(|_| "RESULT_EVENTS_FAILED")?;
        heartbeat.await.map_err(|_| "HEARTBEAT_TASK_FAILED")?;
        storage_forecast
            .await
            .map_err(|_| "STORAGE_FORECAST_TASK_FAILED")?;
        tokio::join!(pool.close(), worker_pool.close());
        result
    })
    .await
    .map_err(|_| "SHUTDOWN_TIMEOUT")?;
    tracing::info!("shutdown complete");
    result
}
