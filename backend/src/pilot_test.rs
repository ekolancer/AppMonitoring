//! Long-running local fixture entry point; absent from the production executable.
use crate::{
    app::{self, AppState},
    auth::AuthService,
    config::{SecuritySettings, Settings},
    configuration::ConfigurationService,
    database,
};
use std::{sync::Arc, time::Duration};
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "7-hour isolated pilot server, invoked only by phase-10 runner"]
async fn serve() {
    assert_eq!(
        std::env::var("PILOT_TEST_NAMESPACE").as_deref(),
        Ok("appmon-phase10")
    );
    tracing_subscriber::fmt()
        .with_env_filter("app_mon_backend::monitoring=warn,app_mon_backend::history=info,app_mon_backend::error=warn")
        .with_ansi(false)
        .try_init()
        .expect("pilot tracing subscriber must initialize");
    tracing::warn!(
        target: "app_mon_backend::monitoring",
        pilot_logger_initialized = true,
        "Pilot monitoring diagnostics initialized"
    );
    let settings = Settings::load().unwrap();
    let security = SecuritySettings::load().unwrap();
    let pool = database::pool(&settings);
    let auth = Arc::new(AuthService::new(security.auth).unwrap());
    let configuration =
        Arc::new(ConfigurationService::new(security.master_key, security.master_key_id).unwrap());
    configuration.initialize(&pool).await.unwrap();
    let path = std::env::var("PILOT_TEST_CA_DER").unwrap();
    let der = std::fs::read(path).unwrap();
    let mut state = AppState::new(pool, auth, configuration);
    state.monitoring = Arc::new(crate::monitoring::MonitoringService::with_checker(
        crate::network::NetworkChecker::with_pilot_ca(der),
    ));
    let api = tokio::net::TcpListener::bind(settings.bind).await.unwrap();
    let metrics = tokio::net::TcpListener::bind(settings.metrics_bind)
        .await
        .unwrap();
    let monitor = tokio::spawn(crate::monitoring::run(state.clone()));
    let security = tokio::spawn(crate::security_scanning::run(state.clone()));
    let backup = tokio::spawn(crate::backup::run(state.clone()));
    let delivery = tokio::spawn(crate::alert_delivery::run(state.clone()));
    let alerts = tokio::spawn(crate::alert_jobs::run(state.clone()));
    let cancel = state.cancel.clone();
    let c2 = cancel.clone();
    let api = axum::serve(
        api,
        app::router(state.clone()).into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .with_graceful_shutdown(cancel.clone().cancelled_owned());
    let metrics = axum::serve(metrics, app::metrics_router(state.clone()))
        .with_graceful_shutdown(c2.cancelled_owned());
    let servers = async {
        tokio::try_join!(api, metrics).unwrap();
    };
    tokio::pin!(servers);
    #[cfg(unix)]
    let mut term =
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).unwrap();
    tokio::select! {_=&mut servers=>{},_=term.recv()=>{}}
    cancel.cancel();
    tokio::time::timeout(Duration::from_secs(29), async {
        servers.await;
        monitor.await.unwrap();
        security.await.unwrap();
        backup.await.unwrap();
        delivery.await.unwrap();
        alerts.await.unwrap();
    })
    .await
    .unwrap();
}
