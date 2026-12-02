use app_mon_backend::{
    app::{self, AppState},
    config::Settings,
    database,
};
use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use tower::ServiceExt;
fn state() -> AppState {
    use std::{collections::BTreeMap, sync::Arc};
    let auth = app_mon_backend::auth::AuthService::new(app_mon_backend::auth::AuthOptions {
        signing_keys: BTreeMap::from([("test".into(), vec![1; 32])]),
        active_kid: "test".into(),
        issuer: "test".into(),
        audience: "test".into(),
        argon2_enabled: false,
        ttl_seconds: 3600,
    })
    .unwrap();
    let configuration =
        app_mon_backend::configuration::ConfigurationService::new([2; 32], "test".into()).unwrap();
    AppState::new(
        database::pool(&settings()),
        Arc::new(auth),
        Arc::new(configuration),
    )
}
fn settings() -> Settings {
    Settings::parse(|k| {
        (k == "DATABASE_URL").then(|| "postgres://test:foundation-password@127.0.0.1:1/test".into())
    })
    .unwrap()
}
#[test]
fn invalid_config_is_rejected_without_echoing_secret() {
    assert!(Settings::parse(|_| None).is_err());
    let error = Settings::parse(|k| {
        (k == "DATABASE_URL").then(|| "postgres://test:SECRET@localhost/test".into())
    })
    .unwrap_err();
    assert!(!error.contains("SECRET"));
    assert!(!format!("{:?}", settings()).contains("foundation-password"));
}
#[tokio::test]
async fn liveness_and_readiness_are_independent_without_database() {
    let state = state();
    let router = app::router(state.clone());
    let live = router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/health/live")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(live.status(), StatusCode::OK);
    assert!(live.headers().contains_key("x-request-id"));
    let ready = router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/health/ready")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ready.status(), StatusCode::SERVICE_UNAVAILABLE);
    let value: serde_json::Value =
        serde_json::from_slice(&to_bytes(ready.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(value["code"], "NOT_READY");
    assert!(!value.to_string().contains("foundation-password"));
    state.cancel.cancel();
    let drain = router
        .oneshot(
            Request::builder()
                .uri("/health/ready")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(drain.status(), StatusCode::SERVICE_UNAVAILABLE);
}
#[tokio::test]
async fn metrics_are_separate_and_requests_do_not_reflect_untrusted_ids() {
    let state = state();
    let response = app::router(state.clone())
        .oneshot(
            Request::builder()
                .uri("/metrics")
                .header("x-request-id", "untrusted")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_ne!(response.headers()["x-request-id"], "untrusted");
    let response = app::metrics_router(state)
        .oneshot(
            Request::builder()
                .uri("/metrics")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
}
#[tokio::test]
#[ignore = "requires isolated PostgreSQL TEST_DATABASE_URL"]
async fn migration_and_schema_readiness() {
    let url = std::env::var("TEST_DATABASE_URL").expect("TEST_DATABASE_URL");
    assert!(
        url::Url::parse(&url)
            .unwrap()
            .path()
            .starts_with("/phase2_")
            || url::Url::parse(&url)
                .unwrap()
                .path()
                .starts_with("/phase3_"),
        "test database name must start with phase2_ or phase3_"
    );
    let settings = Settings::parse(|k| (k == "DATABASE_URL").then(|| url.clone())).unwrap();
    let pool = database::pool(&settings);
    assert!(!database::schema_ready(&pool).await);
    database::MIGRATOR.run(&pool).await.unwrap();
    assert!(database::schema_ready(&pool).await);
    database::MIGRATOR.run(&pool).await.unwrap();
    let checksums: Vec<(i64, Vec<u8>)> =
        sqlx::query_as("SELECT version, checksum FROM _sqlx_migrations")
            .fetch_all(&pool)
            .await
            .unwrap();
    sqlx::query("UPDATE _sqlx_migrations SET checksum = decode('00','hex')")
        .execute(&pool)
        .await
        .unwrap();
    assert!(!database::schema_ready(&pool).await);
    for (version, checksum) in checksums {
        sqlx::query("UPDATE _sqlx_migrations SET checksum=$1 WHERE version=$2")
            .bind(checksum)
            .bind(version)
            .execute(&pool)
            .await
            .unwrap();
    }
    assert!(database::schema_ready(&pool).await);
    pool.close().await;
}

#[tokio::test]
async fn unsupported_method_uses_safe_error_envelope() {
    let router = app::router(state());
    let response = router
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/health/live")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
    let value: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(value["code"], "METHOD_NOT_ALLOWED");
    assert!(value["request_id"].as_str().is_some());
}
