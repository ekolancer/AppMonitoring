use app_mon_backend::{
    app::{self, AppState},
    auth::{AuthOptions, AuthService},
    config::Settings,
    configuration::ConfigurationService,
    database,
};
use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use std::{collections::BTreeMap, sync::Arc};
use tower::ServiceExt;
fn state() -> AppState {
    let settings = Settings::parse(|key| {
        (key == "DATABASE_URL")
            .then(|| "postgres://test:isolated-phase3-password@127.0.0.1:1/phase3_boundary".into())
    })
    .unwrap();
    AppState::new(
        database::pool(&settings),
        Arc::new(
            AuthService::new(AuthOptions {
                signing_keys: BTreeMap::from([("test".into(), vec![33; 32])]),
                active_kid: "test".into(),
                issuer: "test".into(),
                audience: "test".into(),
                argon2_enabled: false,
                ttl_seconds: 3600,
            })
            .unwrap(),
        ),
        Arc::new(ConfigurationService::new([34; 32], "test".into()).unwrap()),
    )
}
#[tokio::test]
async fn all_implemented_protected_actions_reject_anonymous_and_attach_server_request_id() {
    let router = app::router(state());
    for (method, path) in [
        ("GET", "/check/example.com"),
        ("POST", "/check/bulk"),
        ("POST", "/monitor/trigger"),
        ("POST", "/jobs/monitoring"),
        ("GET", "/jobs/00000000-0000-0000-0000-000000000001"),
        ("GET", "/history"),
        ("GET", "/alerts/state"),
        ("GET", "/monitor/status"),
        ("GET", "/incidents"),
        ("GET", "/sla"),
        ("GET", "/sla/example.com"),
        ("GET", "/timeseries/example.com/aggregated"),
        ("GET", "/report/pdf"),
        ("GET", "/report/sla/pdf"),
        ("GET", "/backup"),
        ("POST", "/backup"),
        ("POST", "/alerts/test"),
        ("POST", "/alerts/ssl-digest/trigger"),
        ("DELETE", "/alerts/state/example.com"),
        ("GET", "/alerts/outbox"),
        ("POST", "/alerts/outbox/1/retry"),
        ("GET", "/history/stats"),
        ("GET", "/history/daily-summary?domain=example.com"),
        ("GET", "/monitor/results"),
        ("GET", "/monitor/results/summary"),
        ("GET", "/monitor/results/example.com"),
        ("GET", "/auth/me"),
        ("GET", "/auth/users"),
        ("POST", "/auth/users"),
        ("PUT", "/auth/users/example"),
        ("DELETE", "/auth/users/example"),
        ("GET", "/config"),
        ("GET", "/config/intervals"),
        ("PATCH", "/config"),
        ("PUT", "/config"),
        ("GET", "/monitor/domains"),
        ("POST", "/monitor/domains"),
        ("GET", "/monitor/domains/example.com"),
        ("PUT", "/monitor/domains/example.com"),
        ("DELETE", "/monitor/domains/example.com"),
    ] {
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header("content-type", "application/json")
            .header("x-request-id", "attacker-controlled")
            .body(Body::from("{}"))
            .unwrap();
        let response = router.clone().oneshot(request).await.unwrap();
        assert_eq!(
            response.status(),
            StatusCode::UNAUTHORIZED,
            "{method} {path}"
        );
        let id = response.headers()["x-request-id"]
            .to_str()
            .unwrap()
            .to_string();
        uuid::Uuid::parse_str(&id).unwrap();
        assert_ne!(id, "attacker-controlled");
        let json: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap();
        assert_eq!(json["request_id"], id);
    }
}
#[tokio::test]
async fn extractor_failures_and_body_limit_never_echo_request_secrets() {
    let router = app::router(state());
    let request = Request::builder()
        .method("POST")
        .uri("/auth/login")
        .header("content-type", "application/json")
        .body(Body::from(
            r#"{"username":"sample","password":{"secret":"PRIVATE-PASSWORD"}}"#,
        ))
        .unwrap();
    let response = router.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let body =
        String::from_utf8(to_bytes(response.into_body(), 4096).await.unwrap().to_vec()).unwrap();
    assert!(!body.contains("PRIVATE-PASSWORD"));
    assert!(body.contains("VALIDATION_FAILED"));
    let request = Request::builder()
        .method("POST")
        .uri("/auth/login")
        .header("content-type", "application/json")
        .body(Body::from(format!(
            r#"{{"username":"sample","password":"{}"}}"#,
            "x".repeat(1024 * 1024)
        )))
        .unwrap();
    let response = router.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    let json: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(json["code"], "PAYLOAD_TOO_LARGE");
}
