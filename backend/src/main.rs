use app_mon_backend::{
    app::{self, AppState},
    config::Settings,
    database,
};
use std::{process::ExitCode, time::Duration};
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
    let settings = Settings::load()?;
    let pool = database::pool(&settings);
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args == ["migrate"] {
        database::MIGRATOR
            .run(&pool)
            .await
            .map_err(|_| "MIGRATION_FAILED")?;
        pool.close().await;
        return Ok(());
    }
    if !args.is_empty() {
        return Err("usage: app-mon-backend [migrate]");
    }
    let state = AppState::new(pool.clone());
    let listener = TcpListener::bind(settings.bind)
        .await
        .map_err(|_| "HTTP_BIND_FAILED")?;
    let metrics = TcpListener::bind(settings.metrics_bind)
        .await
        .map_err(|_| "METRICS_BIND_FAILED")?;
    let api_cancel = state.cancel.clone();
    let metrics_cancel = state.cancel.clone();
    let api = axum::serve(listener, app::router(state.clone()))
        .with_graceful_shutdown(api_cancel.cancelled_owned());
    let metrics = axum::serve(metrics, app::metrics_router(state.clone()))
        .with_graceful_shutdown(metrics_cancel.cancelled_owned());
    let servers = async {
        tokio::try_join!(api, metrics)
            .map(|_| ())
            .map_err(|_| "SERVER_FAILED")
    };
    tokio::pin!(servers);
    tokio::select! {
        result = &mut servers => { state.cancel.cancel(); return result; }
        _ = signal() => { state.cancel.cancel(); tracing::info!("draining"); }
    }
    let result = tokio::time::timeout(Duration::from_secs(29), async {
        let result = servers.await;
        pool.close().await;
        result
    })
    .await
    .map_err(|_| "SHUTDOWN_TIMEOUT")?;
    tracing::info!("shutdown complete");
    result
}
