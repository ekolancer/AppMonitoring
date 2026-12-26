use app_mon_backend::{
    app::{self, AppState},
    auth::{self, AuthOptions, AuthService},
    configuration::ConfigurationService,
    database,
};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use serde_json::{Value, json};
use sqlx::{PgPool, postgres::PgPoolOptions};
use std::{collections::BTreeMap, sync::Arc};
use tower::ServiceExt;
use uuid::Uuid;

async fn request(
    router: &Router,
    method: &str,
    path: &str,
    token: Option<&str>,
    body: Option<Value>,
    revision: Option<i64>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder().method(method).uri(path);
    if let Some(token) = token {
        builder = builder.header("authorization", format!("Bearer {token}"));
    }
    if let Some(revision) = revision {
        builder = builder.header("if-match", format!("\"{revision}\""));
    }
    let body = if let Some(value) = body {
        builder = builder.header("content-type", "application/json");
        Body::from(value.to_string())
    } else {
        Body::empty()
    };
    let response = router
        .clone()
        .oneshot(builder.body(body).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let data = to_bytes(response.into_body(), 1048576).await.unwrap();
    (
        status,
        serde_json::from_slice(&data).unwrap_or_else(|_| json!({"raw":"non-json"})),
    )
}
async fn isolated() -> (PgPool, PgPool, String, AppState, String, String) {
    let url = std::env::var("TEST_DATABASE_URL").expect("isolated TEST_DATABASE_URL");
    assert!(
        url::Url::parse(&url)
            .unwrap()
            .path()
            .starts_with("/phase3_")
    );
    let admin = PgPoolOptions::new()
        .max_connections(2)
        .connect(&url)
        .await
        .unwrap();
    let schema = format!("config_domains_{}", Uuid::new_v4().simple());
    sqlx::query(&format!("CREATE SCHEMA {schema}"))
        .execute(&admin)
        .await
        .unwrap();
    let search = schema.clone();
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .after_connect(move |conn, _| {
            let search = search.clone();
            Box::pin(async move {
                sqlx::query("SELECT set_config('search_path',$1,false)")
                    .bind(format!("{search},public"))
                    .execute(conn)
                    .await?;
                Ok(())
            })
        })
        .connect(&url)
        .await
        .unwrap();
    database::MIGRATOR.run(&pool).await.unwrap();
    let auth = Arc::new(
        AuthService::new(AuthOptions {
            signing_keys: BTreeMap::from([("test".into(), vec![17; 32])]),
            active_kid: "test".into(),
            issuer: "phase3-test".into(),
            audience: "phase3-ui".into(),
            argon2_enabled: false,
            ttl_seconds: 3600,
        })
        .unwrap(),
    );
    auth::bootstrap(&pool, &auth, "owner", "fixture-password-admin".into())
        .await
        .unwrap();
    sqlx::query("INSERT INTO users(username,password_hash,role,is_active,created_at) SELECT 'reader',password_hash,'user',true,now() FROM users WHERE username='owner'").execute(&pool).await.unwrap();
    let owner: Uuid = sqlx::query_scalar("SELECT user_id FROM users WHERE username='owner'")
        .fetch_one(&pool)
        .await
        .unwrap();
    let reader: Uuid = sqlx::query_scalar("SELECT user_id FROM users WHERE username='reader'")
        .fetch_one(&pool)
        .await
        .unwrap();
    let admin_token = auth.issue_token("owner", owner, "admin", 1).unwrap();
    let user_token = auth.issue_token("reader", reader, "user", 1).unwrap();
    let configuration = Arc::new(ConfigurationService::new([23; 32], "test-key".into()).unwrap());
    configuration.initialize(&pool).await.unwrap();
    let state = AppState::new(pool.clone(), auth, configuration);
    (admin, pool, schema, state, admin_token, user_token)
}
#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL database"]
async fn configuration_domain_permissions_revisions_encryption_and_lifecycle() {
    let (admin, pool, schema, state, admin_token, user_token) = isolated().await;
    let router = app::router(state.clone());
    for (method, path, body) in [
        ("PATCH", "/config", Some(json!({"settings":{"timeout":8}}))),
        ("PUT", "/config", Some(json!({"config":{"timeout":8}}))),
        (
            "POST",
            "/monitor/domains",
            Some(json!({"domains":["example.com"]})),
        ),
        (
            "PUT",
            "/monitor/domains/example.com",
            Some(json!({"in_use":false})),
        ),
        ("DELETE", "/monitor/domains/example.com", None),
    ] {
        assert_eq!(
            request(&router, method, path, None, body.clone(), Some(1))
                .await
                .0,
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            request(&router, method, path, Some(&user_token), body, Some(1))
                .await
                .0,
            StatusCode::FORBIDDEN
        );
    }
    assert_eq!(
        request(&router, "GET", "/config", None, None, None).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        request(
            &router,
            "GET",
            "/monitor/domains",
            Some(&user_token),
            None,
            None
        )
        .await
        .0,
        StatusCode::OK
    );
    let (status,config)=request(&router,"PATCH","/config",Some(&admin_token),Some(json!({"settings":{"timeout":8},"secrets":{"telegram_bot_token":{"op":"set","value":"fixture-telegram-secret"},"telegram_chat_id":{"op":"set","value":"fixture-chat-id"}}})),Some(1)).await;
    assert_eq!(status, StatusCode::OK, "{config}");
    assert_eq!(config["revision"], 2);
    assert_eq!(
        config["secret_status"]["telegram_bot_token_configured"],
        true
    );
    assert!(!config.to_string().contains("fixture-telegram-secret"));
    let stored: String =
        sqlx::query_scalar("SELECT value FROM app_config WHERE key='telegram_bot_token'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(!stored.contains("fixture-telegram-secret"));
    assert_eq!(
        state
            .configuration
            .decrypt_secret("telegram_bot_token", &stored)
            .unwrap(),
        "fixture-telegram-secret"
    );
    let (_, public) = request(&router, "GET", "/config", Some(&user_token), None, None).await;
    assert!(public.get("secret_status").is_none());
    assert!(public["settings"].get("network_policy").is_none());
    assert_eq!(
        request(
            &router,
            "PATCH",
            "/config",
            Some(&admin_token),
            Some(json!({"settings":{"timeout":7}})),
            Some(1)
        )
        .await
        .0,
        StatusCode::CONFLICT
    );
    assert_eq!(
        request(
            &router,
            "PATCH",
            "/config",
            Some(&admin_token),
            Some(json!({"settings":{"timeout":7}})),
            None
        )
        .await
        .0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    for value in [
        json!(null),
        json!({"op":"set","value":"***"}),
        json!({"op":"set","value":""}),
    ] {
        assert_eq!(
            request(
                &router,
                "PATCH",
                "/config",
                Some(&admin_token),
                Some(json!({"secrets":{"telegram_bot_token":value}})),
                Some(2)
            )
            .await
            .0,
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }
    let (status, legacy) = request(
        &router,
        "PUT",
        "/config",
        Some(&admin_token),
        Some(json!({"config":{"telegram_bot_token":"","telegram_chat_id":null,"timeout":9}})),
        Some(2),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{legacy}");
    assert_eq!(legacy["revision"], 3);
    assert_eq!(
        legacy["secret_status"]["telegram_bot_token_configured"],
        true
    );
    let (status, added) = request(
        &router,
        "POST",
        "/monitor/domains",
        Some(&admin_token),
        Some(json!({"domains":["https://ExAmPle.COM./","example.com"]})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{added}");
    assert_eq!(added["added"], json!(["example.com"]));
    let (_, before) = request(
        &router,
        "GET",
        "/monitor/domains/example.com",
        Some(&user_token),
        None,
        None,
    )
    .await;
    for path in [
        "/config",
        "/config/intervals",
        "/monitor/domains",
        "/monitor/domains/example.com",
    ] {
        assert_eq!(
            request(&router, "GET", path, None, None, None).await.0,
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            request(&router, "GET", path, Some(&user_token), None, None)
                .await
                .0,
            StatusCode::OK
        );
        assert_eq!(
            request(&router, "GET", path, Some(&admin_token), None, None)
                .await
                .0,
            StatusCode::OK
        );
    }
    let identity = before["domain_id"].clone();
    let generation = before["generation"].as_i64().unwrap();
    let (status, paused) = request(
        &router,
        "PUT",
        "/monitor/domains/example.com",
        Some(&admin_token),
        Some(json!({"in_use":false,"pic_name":"Fixture Owner","scan_interval_override":120})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{paused}");
    assert_eq!(paused["in_use"], false);
    assert_eq!(paused["generation"], generation + 1);
    let (status, cleared) = request(
        &router,
        "PUT",
        "/monitor/domains/example.com",
        Some(&admin_token),
        Some(json!({"pic_name":null,"scan_interval_override":null})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{cleared}");
    assert!(cleared["pic_name"].is_null());
    assert!(cleared["scan_interval_override"].is_null());
    assert_eq!(cleared["in_use"], false);
    assert_eq!(cleared["generation"], generation + 1);
    assert_eq!(
        request(
            &router,
            "DELETE",
            "/monitor/domains/example.com?purge_data=true",
            Some(&admin_token),
            None,
            None
        )
        .await
        .0,
        StatusCode::CONFLICT
    );
    assert_eq!(
        request(
            &router,
            "GET",
            "/monitor/domains/example.com",
            Some(&user_token),
            None,
            None
        )
        .await
        .0,
        StatusCode::OK
    );
    let (status, removed) = request(
        &router,
        "DELETE",
        "/monitor/domains/example.com",
        Some(&admin_token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{removed}");
    assert_eq!(
        request(
            &router,
            "GET",
            "/monitor/domains/example.com",
            Some(&user_token),
            None,
            None
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        request(
            &router,
            "POST",
            "/monitor/domains",
            Some(&admin_token),
            Some(json!({"domains":["example.com"]})),
            None
        )
        .await
        .0,
        StatusCode::OK
    );
    let (_, readded) = request(
        &router,
        "GET",
        "/monitor/domains/example.com",
        Some(&user_token),
        None,
        None,
    )
    .await;
    assert_eq!(readded["domain_id"], identity);
    assert_eq!(readded["in_use"], true);
    assert!(readded["generation"].as_i64().unwrap() > generation + 1);
    let revision = state.configuration.snapshot().await.revision;
    let (status,policy)=request(&router,"PATCH","/config",Some(&admin_token),Some(json!({"settings":{"network_policy":{"private_target_allowlist":[{"host":"example.com","cidrs":["10.0.0.0/8"],"ports":[443],"schemes":["https"]}]}}})),Some(revision)).await;
    assert_eq!(status, StatusCode::OK, "{policy}");
    let (_, policy_domain) = request(
        &router,
        "GET",
        "/monitor/domains/example.com",
        Some(&user_token),
        None,
        None,
    )
    .await;
    assert!(
        policy_domain["generation"].as_i64().unwrap() > readded["generation"].as_i64().unwrap()
    );
    let (_, public) = request(&router, "GET", "/config", Some(&user_token), None, None).await;
    assert!(!public.to_string().contains("10.0.0.0/8"));
    let snapshot = state.configuration.snapshot().await;
    sqlx::query("ALTER TABLE app_config ADD CONSTRAINT test_forced_failure CHECK (key <> 'timeout') NOT VALID").execute(&pool).await.unwrap();
    let (status, _) = request(
        &router,
        "PATCH",
        "/config",
        Some(&admin_token),
        Some(json!({"settings":{"timeout":6}})),
        Some(snapshot.revision),
    )
    .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    let current = state.configuration.snapshot().await;
    assert_eq!(current.revision, snapshot.revision);
    assert_eq!(current.settings["timeout"], snapshot.settings["timeout"]);
    let persisted: i64 =
        sqlx::query_scalar("SELECT revision FROM config_state WHERE singleton=true")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(persisted, snapshot.revision);
    sqlx::query("ALTER TABLE app_config DROP CONSTRAINT test_forced_failure")
        .execute(&pool)
        .await
        .unwrap();
    let (status, cleared) = request(
        &router,
        "PATCH",
        "/config",
        Some(&admin_token),
        Some(json!({"secrets":{"telegram_bot_token":{"op":"clear"}}})),
        Some(snapshot.revision),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{cleared}");
    assert_eq!(
        cleared["secret_status"]["telegram_bot_token_configured"],
        false
    );
    let events: i64 = sqlx::query_scalar("SELECT count(*) FROM monitor_lifecycle_events")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(events >= 5);
    let non_monotonic:i64=sqlx::query_scalar("SELECT count(*) FROM (SELECT effective_at,lag(effective_at) OVER(PARTITION BY domain_id ORDER BY id) previous FROM monitor_lifecycle_events) events WHERE previous IS NOT NULL AND effective_at<=previous").fetch_one(&pool).await.unwrap();
    assert_eq!(non_monotonic, 0);
    let wrong_revisions:i64=sqlx::query_scalar("SELECT count(*) FROM monitor_lifecycle_events WHERE schedule_revision<1 OR config_revision<1 OR action=''").fetch_one(&pool).await.unwrap();
    assert_eq!(wrong_revisions, 0);
    let policy_revision:i64=sqlx::query_scalar("SELECT config_revision FROM monitor_lifecycle_events WHERE action='config.policy' ORDER BY id DESC LIMIT 1").fetch_one(&pool).await.unwrap();
    assert_eq!(policy_revision, revision + 1);

    let (_, before_network_options) = request(
        &router,
        "GET",
        "/monitor/domains/example.com",
        Some(&admin_token),
        None,
        None,
    )
    .await;
    assert!(before_network_options["accepted_http_status_codes"].is_null());
    let (status, network_options) = request(
        &router,
        "PUT",
        "/monitor/domains/example.com",
        Some(&admin_token),
        Some(json!({"allow_http_fallback":true,"health_policy":"healthy_2xx3xx","accepted_http_status_codes":[404,200,404]})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{network_options}");
    assert_eq!(network_options["allow_http_fallback"], true);
    assert_eq!(
        network_options["accepted_http_status_codes"],
        json!([200, 404])
    );
    assert_eq!(
        network_options["generation"].as_i64(),
        before_network_options["generation"].as_i64().map(|v| v + 1)
    );
    let (status, _) = request(
        &router,
        "PUT",
        "/monitor/domains/example.com",
        Some(&admin_token),
        Some(json!({"health_policy":"accept_everything"})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _) = request(
        &router,
        "PUT",
        "/monitor/domains/example.com",
        Some(&user_token),
        Some(json!({"allow_http_fallback":false})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    for invalid in [
        json!([]),
        json!([99]),
        json!([600]),
        json!(["200"]),
        json!([200.5]),
    ] {
        let (status, _) = request(
            &router,
            "PUT",
            "/monitor/domains/example.com",
            Some(&admin_token),
            Some(json!({"accepted_http_status_codes":invalid})),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    }
    let (status, cleared) = request(
        &router,
        "PUT",
        "/monitor/domains/example.com",
        Some(&admin_token),
        Some(json!({"accepted_http_status_codes":null})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{cleared}");
    assert!(cleared["accepted_http_status_codes"].is_null());
    assert_eq!(
        cleared["generation"].as_i64(),
        network_options["generation"].as_i64().map(|v| v + 1)
    );

    let mut cleared = cleared;
    for (field, limit) in [
        ("required_http_keyword", 256),
        ("forbidden_http_keyword", 256),
        ("expected_http_title", 512),
    ] {
        assert!(cleared[field].is_null());
        for invalid in [
            json!(""),
            json!("  "),
            json!("é".repeat(limit / 2 + 1)),
            json!(42),
        ] {
            let (status, _) = request(
                &router,
                "PUT",
                "/monitor/domains/example.com",
                Some(&admin_token),
                Some(json!({(field): invalid})),
                None,
            )
            .await;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        }
        let (status, configured) = request(
            &router,
            "PUT",
            "/monitor/domains/example.com",
            Some(&admin_token),
            Some(json!({(field):"Siap ✓"})),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{configured}");
        assert_eq!(configured[field], "Siap ✓");
        assert_eq!(
            configured["generation"].as_i64(),
            cleared["generation"].as_i64().map(|value| value + 1)
        );
        let (status, reset) = request(
            &router,
            "PUT",
            "/monitor/domains/example.com",
            Some(&admin_token),
            Some(json!({(field):null})),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{reset}");
        assert!(reset[field].is_null());
        cleared = reset;
    }

    for rules in [
        json!("pattern"),
        json!(["("]),
        json!([".*"]),
        json!(["a", "b", "c", "d"]),
    ] {
        let (status, _) = request(
            &router,
            "PUT",
            "/monitor/domains/example.com",
            Some(&admin_token),
            Some(json!({"http_title_tracking":rules})),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    }
    let (status, tracked) = request(
        &router,
        "PUT",
        "/monitor/domains/example.com",
        Some(&admin_token),
        Some(json!({"http_title_tracking":[r"\d+"]})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{tracked}");
    assert_eq!(tracked["http_title_tracking"], json!([r"\d+"]));
    let (status, cleared) = request(
        &router,
        "PUT",
        "/monitor/domains/example.com",
        Some(&admin_token),
        Some(json!({"http_title_tracking":null})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{cleared}");
    assert!(cleared["http_title_tracking"].is_null());
    for invalid in [
        json!(["#notice", "#notice"]),
        json!(["a[href]"]),
        json!(["a", "b", "c", "d"]),
    ] {
        let (status, _) = request(
            &router,
            "PUT",
            "/monitor/domains/example.com",
            Some(&admin_token),
            Some(json!({"stable_html_selectors":invalid})),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    }
    let (status, configured_selectors) = request(
        &router,
        "PUT",
        "/monitor/domains/example.com",
        Some(&admin_token),
        Some(json!({"stable_html_selectors":["#notice","h1.status"]})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{configured_selectors}");
    assert_eq!(
        configured_selectors["stable_html_selectors"],
        json!(["#notice", "h1.status"])
    );
    let (status, cleared) = request(
        &router,
        "PUT",
        "/monitor/domains/example.com",
        Some(&admin_token),
        Some(json!({"stable_html_selectors":[]})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{cleared}");
    assert_eq!(cleared["stable_html_selectors"], json!([]));

    for invalid in [
        "/health",
        "file:///tmp/health",
        "https://user:pass@example.com/health",
        "https://example.com/health?token=fixture",
        "https://example.com/health#fragment",
    ] {
        let (status, _) = request(
            &router,
            "PUT",
            "/monitor/domains/example.com",
            Some(&admin_token),
            Some(json!({"expected_http_final_url": invalid})),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    }
    let (status, configured) = request(
        &router,
        "PUT",
        "/monitor/domains/example.com",
        Some(&admin_token),
        Some(json!({"expected_http_final_url":"https://example.com/health"})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{configured}");
    assert_eq!(
        configured["expected_http_final_url"],
        "https://example.com/health"
    );
    assert_eq!(
        configured["generation"].as_i64(),
        cleared["generation"].as_i64().map(|value| value + 1)
    );
    let (status, reset) = request(
        &router,
        "PUT",
        "/monitor/domains/example.com",
        Some(&admin_token),
        Some(json!({"expected_http_final_url":null})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{reset}");
    assert!(reset["expected_http_final_url"].is_null());

    for invalid in [
        json!([{"path":"//other.example/path"}]),
        json!([{"path":"/login?secret=fixture"}]),
        json!([{"path":"/a/../b"}]),
        json!([{"path":"/%2fredirect"}]),
        json!([{"path":"/login","required":"yes"}]),
        json!([{"path":"/api","json_validation":{"pointer":"status","expected":"ok"}}]),
        json!([{"path":"/api","json_validation":{"pointer":"/bad~2","expected":"ok"}}]),
        json!([{"path":"/api","json_validation":{"pointer":"/status","expected":{"state":"ok"}}}]),
        json!([{"path":"/login"},{"path":"/login"}]),
        json!([{"path":"/a"},{"path":"/b"},{"path":"/c"},{"path":"/d"}]),
    ] {
        let (status, _) = request(
            &router,
            "PUT",
            "/monitor/domains/example.com",
            Some(&admin_token),
            Some(json!({"monitoring_endpoints":invalid})),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    }
    let endpoints = json!([{"path":"/login","required":false},{"path":"/api/health","required":true,"json_validation":{"pointer":"/status","expected":"ok"}}]);
    let (status, configured) = request(
        &router,
        "PUT",
        "/monitor/domains/example.com",
        Some(&admin_token),
        Some(json!({"monitoring_endpoints":endpoints})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{configured}");
    assert_eq!(configured["monitoring_endpoints"], endpoints);
    assert_eq!(
        configured["generation"].as_i64(),
        reset["generation"].as_i64().map(|value| value + 1)
    );
    let (status, read) = request(
        &router,
        "GET",
        "/monitor/domains/example.com",
        Some(&admin_token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{read}");
    assert_eq!(read["monitoring_endpoints"], endpoints);
    let (status, reset) = request(
        &router,
        "PUT",
        "/monitor/domains/example.com",
        Some(&admin_token),
        Some(json!({"monitoring_endpoints":[]})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{reset}");
    assert_eq!(reset["monitoring_endpoints"], json!([]));

    for invalid in [
        json!({"min_response_size_bytes":-1}),
        json!({"max_response_size_bytes":1048577}),
        json!({"min_response_size_bytes":3,"max_response_size_bytes":2}),
        json!({"max_response_size_bytes":0.5}),
    ] {
        let (status, _) = request(
            &router,
            "PUT",
            "/monitor/domains/example.com",
            Some(&admin_token),
            Some(invalid),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    }
    let (status, limits) = request(
        &router,
        "PUT",
        "/monitor/domains/example.com",
        Some(&admin_token),
        Some(json!({"min_response_size_bytes":0,"max_response_size_bytes":2})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{limits}");
    assert_eq!(limits["min_response_size_bytes"], 0);
    assert_eq!(limits["max_response_size_bytes"], 2);
    assert_eq!(
        limits["generation"].as_i64(),
        reset["generation"]
            .as_i64()
            .map(|generation| generation + 1)
    );
    let (status, rejected) = request(
        &router,
        "PUT",
        "/monitor/domains/example.com",
        Some(&admin_token),
        Some(json!({"min_response_size_bytes":3})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{rejected}");
    let (status, limits) = request(
        &router,
        "GET",
        "/monitor/domains/example.com",
        Some(&admin_token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{limits}");
    assert_eq!(limits["min_response_size_bytes"], 0);
    assert_eq!(limits["max_response_size_bytes"], 2);
    let (status, reset) = request(
        &router,
        "PUT",
        "/monitor/domains/example.com",
        Some(&admin_token),
        Some(json!({"min_response_size_bytes":null,"max_response_size_bytes":null})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{reset}");
    assert!(reset["min_response_size_bytes"].is_null());
    assert!(reset["max_response_size_bytes"].is_null());

    for invalid in [
        json!({"check_timeout_override":21}),
        json!({"latency_threshold_ms":0}),
        json!({"ssl_warn_days_override":3,"ssl_critical_days_override":4}),
        json!({"ssl_critical_days_override":-1}),
        json!({"failure_confirmations_override":1.5}),
    ] {
        let (status, _) = request(
            &router,
            "PUT",
            "/monitor/domains/example.com",
            Some(&admin_token),
            Some(invalid),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    }
    let overrides = json!({
        "scan_interval_override": 180,
        "check_timeout_override": 7,
        "latency_threshold_ms": 250,
        "ssl_warn_days_override": 4,
        "ssl_critical_days_override": 0,
        "failure_confirmations_override": 3
    });
    let (status, saved) = request(
        &router,
        "PUT",
        "/monitor/domains/example.com",
        Some(&admin_token),
        Some(overrides.clone()),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    for (field, value) in overrides.as_object().unwrap() {
        assert_eq!(&saved[field], value);
    }
    assert_eq!(
        saved["generation"].as_i64(),
        reset["generation"].as_i64().map(|n| n + 1)
    );
    assert_eq!(
        saved["schedule_revision"].as_i64(),
        reset["schedule_revision"].as_i64().map(|n| n + 1)
    );
    let clear = Value::Object(
        overrides
            .as_object()
            .unwrap()
            .keys()
            .map(|key| (key.clone(), Value::Null))
            .collect(),
    );
    let (status, inherited) = request(
        &router,
        "PUT",
        "/monitor/domains/example.com",
        Some(&admin_token),
        Some(clear),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{inherited}");
    for field in overrides.as_object().unwrap().keys() {
        assert_eq!(inherited[field], Value::Null);
    }

    for (profile, interval, timeout, latency) in [
        ("standard", 60, 20, Value::Null),
        ("critical", 60, 5, json!(500)),
        ("api", 60, 5, json!(800)),
        ("slow_response", 120, 20, json!(3000)),
        ("low_priority", 300, 10, json!(2000)),
        ("custom", 60, 20, Value::Null),
    ] {
        let (status, row) = request(
            &router,
            "PUT",
            "/monitor/domains/example.com",
            Some(&admin_token),
            Some(json!({"monitoring_profile":profile})),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{row}");
        assert_eq!(row["monitoring_profile"], profile);
        assert_eq!(row["effective_monitoring"]["interval_seconds"], interval);
        assert_eq!(row["effective_monitoring"]["timeout_seconds"], timeout);
        assert_eq!(row["effective_monitoring"]["latency_threshold_ms"], latency);
    }
    let (status, row) = request(
        &router,
        "PUT",
        "/monitor/domains/example.com",
        Some(&admin_token),
        Some(
            json!({"monitoring_profile":"critical","scan_interval_override":180,
                    "check_timeout_override":9,"ssl_warn_days_override":5}),
        ),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{row}");
    assert_eq!(
        row["effective_monitoring"],
        json!({"interval_seconds":180,"timeout_seconds":9,
        "latency_threshold_ms":500,"ssl_warn_days":5,"ssl_critical_days":5,"failure_confirmations":1})
    );
    let (_, listed) = request(
        &router,
        "GET",
        "/monitor/domains/example.com",
        Some(&admin_token),
        None,
        None,
    )
    .await;
    assert_eq!(listed["effective_monitoring"], row["effective_monitoring"]);

    let (status, tagged) = request(
        &router,
        "PUT",
        "/monitor/domains/example.com",
        Some(&admin_token),
        Some(json!({"tags":"Portal, API, monitor-critical"})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{tagged}");
    assert_eq!(tagged["tags"], "Portal, API, monitor-critical");
    let (_, read) = request(
        &router,
        "GET",
        "/monitor/domains/example.com",
        Some(&user_token),
        None,
        None,
    )
    .await;
    assert_eq!(read["tags"], tagged["tags"]);
    let (status, cleared_tags) = request(
        &router,
        "PUT",
        "/monitor/domains/example.com",
        Some(&admin_token),
        Some(json!({"tags":""})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{cleared_tags}");
    assert_eq!(cleared_tags["tags"], "");
    assert_eq!(cleared_tags["generation"], tagged["generation"]);
    assert_eq!(
        cleared_tags["schedule_revision"],
        tagged["schedule_revision"]
    );

    for environment in [
        Some("production"),
        Some("staging"),
        Some("internal"),
        Some("development"),
        None,
    ] {
        let (status, grouped) = request(
            &router,
            "PUT",
            "/monitor/domains/example.com",
            Some(&admin_token),
            Some(json!({"environment":environment,"service_type":"Portal"})),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{grouped}");
        let (_, read) = request(
            &router,
            "GET",
            "/monitor/domains/example.com",
            Some(&user_token),
            None,
            None,
        )
        .await;
        assert_eq!(read["environment"], json!(environment));
        assert_eq!(read["service_type"], "Portal");
        assert_eq!(read["is_public"], cleared_tags["is_public"]);
        assert_eq!(read["tags"], cleared_tags["tags"]);
        assert_eq!(read["generation"], cleared_tags["generation"]);
        assert_eq!(read["schedule_revision"], cleared_tags["schedule_revision"]);
    }

    for (level, boost, severity) in [
        (Some("critical"), 5, "critical"),
        (Some("high"), 3, "high"),
        (Some("normal"), 0, "medium"),
        (Some("low"), -3, "low"),
        (None, 5, "critical"),
    ] {
        let (status, row) = request(
            &router,
            "PUT",
            "/monitor/domains/example.com",
            Some(&admin_token),
            Some(json!({"criticality":level,"tags":"monitor-critical"})),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{row}");
        assert_eq!(row["criticality"], json!(level));
        assert_eq!(row["priority_boost_seconds"], boost);
        assert_eq!(row["default_incident_severity"], severity);
        assert_eq!(row["generation"], cleared_tags["generation"]);
        assert_eq!(row["schedule_revision"], cleared_tags["schedule_revision"]);
    }
    let (status, _) = request(
        &router,
        "PUT",
        "/monitor/domains/example.com",
        Some(&admin_token),
        Some(json!({"criticality":"emergency"})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}

#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL database"]
async fn bnpb_offline_update_is_audited_idempotent_and_reversible() {
    use app_mon_backend::configuration::dev_network_policy;
    use base64::{Engine, engine::general_purpose::STANDARD};
    let (admin, pool, schema, state, token, reader) = isolated().await;
    let router = app::router(state.clone());
    let legacy = json!({"private_target_allowlist":[{"host":"legacy.example","cidrs":["10.0.0.0/8"],"ports":[8443],"schemes":["https"]}]});
    let (status, config) = request(&router,"PATCH","/config",Some(&token),Some(json!({"settings":{"network_policy":legacy},"secrets":{"telegram_bot_token":{"op":"set","value":"preserved-fixture-token"}}})),Some(state.configuration.snapshot().await.revision)).await;
    assert_eq!(status, StatusCode::OK, "{config}");
    let (status, _) = request(
        &router,
        "POST",
        "/monitor/domains",
        Some(&token),
        Some(json!({"domains":["app.bnpb.go.id"]})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let encrypted: String =
        sqlx::query_scalar("SELECT value FROM app_config WHERE key='telegram_bot_token'")
            .fetch_one(&pool)
            .await
            .unwrap();
    let generation: i64 = sqlx::query_scalar(
        "SELECT generation FROM monitored_domains WHERE domain='app.bnpb.go.id'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let before = dev_network_policy(&pool, &state.configuration, &["snapshot".into()])
        .await
        .unwrap();
    let args = ["enable".into(), before["revision"].to_string()];
    let after = dev_network_policy(&pool, &state.configuration, &args)
        .await
        .unwrap();
    assert_eq!(after["revision"], before["revision"].as_i64().unwrap() + 1);
    assert_eq!(
        after["network_policy"]["private_target_allowlist"],
        legacy["private_target_allowlist"]
    );
    assert_eq!(
        after["network_policy"]["domain_suffix_allowlist"],
        json!([{"root":"bnpb.go.id"}])
    );
    assert!(
        dev_network_policy(&pool, &state.configuration, &args)
            .await
            .is_err()
    );
    let unchanged = dev_network_policy(
        &pool,
        &state.configuration,
        &["enable".into(), after["revision"].to_string()],
    )
    .await
    .unwrap();
    assert_eq!(unchanged, after);
    let (status, _) = request(
        &router,
        "PATCH",
        "/config",
        Some(&reader),
        Some(json!({"settings":{"network_policy":legacy}})),
        after["revision"].as_i64(),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let encoded = STANDARD.encode(before["network_policy"].to_string());
    let restored = dev_network_policy(
        &pool,
        &state.configuration,
        &["restore".into(), after["revision"].to_string(), encoded],
    )
    .await
    .unwrap();
    assert_eq!(restored["network_policy"], legacy);
    assert_eq!(
        restored["revision"],
        after["revision"].as_i64().unwrap() + 1
    );
    let now_encrypted: String =
        sqlx::query_scalar("SELECT value FROM app_config WHERE key='telegram_bot_token'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(encrypted, now_encrypted);
    let now_generation: i64 = sqlx::query_scalar(
        "SELECT generation FROM monitored_domains WHERE domain='app.bnpb.go.id'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(now_generation, generation + 2);
    let audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE actor='dev-updater' AND action='config.update'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(audits, 2);
    let policies: Vec<(String, String, Value, chrono::DateTime<chrono::Utc>)> = sqlx::query_as(
        "SELECT actor,object_id,details,created_at FROM audit_events WHERE action='config.network_policy' ORDER BY id",
    ).fetch_all(&pool).await.unwrap();
    assert!(
        policies
            .iter()
            .any(|(actor, object, detail, at)| actor == "dev-updater"
                && object == "network_policy"
                && *at <= chrono::Utc::now()
                && detail["outcome"] == "succeeded"
                && detail["changed"]["domain_suffix_allowlist"]["added"] == 1
                && detail["affected_domains"].as_i64().unwrap_or_default() > 0)
    );
    assert!(
        policies
            .iter()
            .any(|(actor, _, detail, _)| actor == "dev-updater"
                && detail["changed"]["domain_suffix_allowlist"]["removed"] == 1)
    );
    assert!(
        policies
            .iter()
            .any(|(actor, _, detail, _)| actor == "reader" && detail["outcome"] == "denied")
    );
    assert!(
        policies
            .iter()
            .any(|(actor, _, detail, _)| actor == "dev-updater"
                && detail["outcome"] == "rejected"
                && detail["error_code"] == "CONFIG_REVISION_CONFLICT")
    );
    let logged = format!("{policies:?}");
    for secret in [
        "preserved-fixture-token",
        "app.bnpb.go.id",
        "bnpb.go.id",
        "10.0.0.0/8",
    ] {
        assert!(!logged.contains(secret));
    }
    let lifecycle: i64 = sqlx::query_scalar("SELECT count(*) FROM monitor_lifecycle_events WHERE actor='dev-updater' AND action='config.policy'").fetch_one(&pool).await.unwrap();
    assert_eq!(lifecycle, 2);
    sqlx::raw_sql(
        "CREATE FUNCTION fixture_reject_policy_audit() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN
           IF NEW.action='config.network_policy' AND NEW.details->>'outcome'='succeeded' THEN
             RAISE EXCEPTION 'fixture audit storage failure';
           END IF;
           RETURN NEW;
         END $$;
         CREATE TRIGGER fixture_reject_policy_audit BEFORE INSERT ON audit_events
         FOR EACH ROW EXECUTE FUNCTION fixture_reject_policy_audit();",
    )
    .execute(&pool)
    .await
    .unwrap();
    let change = json!({"config":{"network_policy":{"private_target_allowlist":[]}}});
    let revision = restored["revision"].as_i64().unwrap();
    assert_eq!(
        request(
            &router,
            "PUT",
            "/config",
            Some(&token),
            Some(change.clone()),
            Some(revision)
        )
        .await
        .0,
        StatusCode::SERVICE_UNAVAILABLE
    );
    let snapshot = state.configuration.snapshot().await;
    assert_eq!(snapshot.revision, revision);
    assert_eq!(snapshot.settings["network_policy"], legacy);
    let database_revision: i64 = sqlx::query_scalar("SELECT revision FROM config_state")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(database_revision, revision);
    let failure: Value = sqlx::query_scalar("SELECT details FROM audit_events WHERE actor='owner' AND action='config.network_policy' ORDER BY id DESC LIMIT 1")
        .fetch_one(&pool).await.unwrap();
    assert_eq!(failure["outcome"], "failed");
    assert_eq!(failure["error_code"], "STORAGE_UNAVAILABLE");
    sqlx::raw_sql("DROP TRIGGER fixture_reject_policy_audit ON audit_events; DROP FUNCTION fixture_reject_policy_audit()")
        .execute(&pool).await.unwrap();
    assert_eq!(
        request(
            &router,
            "PUT",
            "/config",
            Some(&token),
            Some(change),
            Some(revision)
        )
        .await
        .0,
        StatusCode::OK
    );
    let success: Value = sqlx::query_scalar("SELECT details FROM audit_events WHERE actor='owner' AND action='config.network_policy' ORDER BY id DESC LIMIT 1")
        .fetch_one(&pool).await.unwrap();
    assert_eq!(success["outcome"], "succeeded");
    assert_eq!(success["changed"]["private_target_allowlist"]["removed"], 1);
    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}

async fn metadata_read(
    router: &Router,
    path: &str,
    token: Option<&str>,
    etag: Option<&str>,
) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
    let mut builder = Request::builder().uri(path);
    if let Some(token) = token {
        builder = builder.header("authorization", format!("Bearer {token}"));
    }
    if let Some(etag) = etag {
        builder = builder.header("if-none-match", etag);
    }
    let response = router
        .clone()
        .oneshot(builder.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let body = to_bytes(response.into_body(), 1_048_576)
        .await
        .unwrap()
        .to_vec();
    (status, headers, body)
}

async fn cache_tag(router: &Router, path: &str, token: &str) -> String {
    let (status, headers, body) = metadata_read(router, path, Some(token), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["cache-control"], "no-store");
    assert_eq!(headers["vary"], "Authorization");
    assert!(serde_json::from_slice::<Value>(&body).is_ok());
    let tag = headers["etag"].to_str().unwrap().to_owned();
    let (status, headers, body) = metadata_read(router, path, Some(token), Some(&tag)).await;
    assert_eq!(status, StatusCode::NOT_MODIFIED);
    assert_eq!(headers["cache-control"], "no-store");
    assert_eq!(headers["etag"], tag.as_str());
    assert!(body.is_empty());
    tag
}

#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL database"]
async fn metadata_validators_follow_edits_and_only_validate_an_authenticated_session() {
    let (admin, pool, schema, state, owner, reader) = isolated().await;
    let router = app::router(state);
    assert_eq!(
        request(
            &router,
            "POST",
            "/monitor/domains",
            Some(&owner),
            Some(json!({"domains":["cache.example"]})),
            None
        )
        .await
        .0,
        StatusCode::OK
    );
    let config = cache_tag(&router, "/config", &owner).await;
    let intervals = cache_tag(&router, "/config/intervals", &owner).await;
    let domains = cache_tag(&router, "/monitor/domains", &owner).await;
    let domain = cache_tag(&router, "/monitor/domains/cache.example", &owner).await;

    let (status, _, _) = metadata_read(&router, "/config", None, Some(&config)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, headers, body) =
        metadata_read(&router, "/config", Some(&reader), Some(&config)).await;
    assert_eq!(status, StatusCode::OK);
    assert_ne!(headers["etag"], config.as_str());
    let reader_config: Value = serde_json::from_slice(&body).unwrap();
    assert!(reader_config.get("secret_status").is_none());
    assert!(reader_config["settings"].get("network_policy").is_none());
    assert_ne!(
        cache_tag(&router, "/monitor/domains", &reader).await,
        domains
    );

    let (status, written) = request(
        &router,
        "PATCH",
        "/config",
        Some(&owner),
        Some(json!({"settings":{"scheduler_interval": 300}})),
        Some(1),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{written}");
    let (status, _, body) = metadata_read(&router, "/config", Some(&owner), Some(&config)).await;
    assert_eq!(status, StatusCode::OK);
    let read: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(read["revision"], written["revision"]);
    assert_eq!(read["instance_epoch"], written["instance_epoch"]);
    let (status, _, body) =
        metadata_read(&router, "/config/intervals", Some(&owner), Some(&intervals)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        serde_json::from_slice::<Value>(&body).unwrap()["current_seconds"],
        300
    );

    let before_tags = cache_tag(&router, "/monitor/domains", &owner).await;
    assert_eq!(
        request(
            &router,
            "PUT",
            "/monitor/domains/cache.example",
            Some(&owner),
            Some(json!({"tags":"production"})),
            None
        )
        .await
        .0,
        StatusCode::OK
    );
    let (status, _, body) = metadata_read(
        &router,
        "/monitor/domains",
        Some(&owner),
        Some(&before_tags),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        serde_json::from_slice::<Value>(&body).unwrap()[0]["tags"],
        "production"
    );
    let (status, _, body) = metadata_read(
        &router,
        "/monitor/domains/cache.example",
        Some(&owner),
        Some(&domain),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        serde_json::from_slice::<Value>(&body).unwrap()["tags"],
        "production"
    );
    let updated_domain = cache_tag(&router, "/monitor/domains/cache.example", &owner).await;
    assert_eq!(
        request(
            &router,
            "DELETE",
            "/monitor/domains/cache.example",
            Some(&owner),
            None,
            None
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        metadata_read(
            &router,
            "/monitor/domains/cache.example",
            Some(&owner),
            Some(&updated_domain)
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    sqlx::query("UPDATE users SET auth_revision=auth_revision+1 WHERE username='owner'")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        metadata_read(&router, "/monitor/domains", Some(&owner), Some(&domains))
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}

#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL database"]
async fn metadata_cache_reloads_after_switching_to_restored_data_with_an_older_revision() {
    let (admin, pool, schema, state, token, _) = isolated().await;
    let original = app::router(state);
    let (restore_admin, restore_pool, restore_schema, restore_state, restore_token, _) =
        isolated().await;
    let restored = app::router(restore_state);
    for (router, credential, domain) in [
        (&original, &token, "current.example"),
        (&restored, &restore_token, "restored.example"),
    ] {
        assert_eq!(
            request(
                router,
                "POST",
                "/monitor/domains",
                Some(credential),
                Some(json!({"domains":[domain]})),
                None
            )
            .await
            .0,
            StatusCode::OK
        );
    }
    let (status, current_config) = request(
        &original,
        "PATCH",
        "/config",
        Some(&token),
        Some(json!({"settings":{"timeout":8}})),
        Some(1),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let validators = [
        cache_tag(&original, "/config", &token).await,
        cache_tag(&original, "/config/intervals", &token).await,
        cache_tag(&original, "/monitor/domains", &token).await,
    ];

    // An archive can restore the original user identity while returning an older config revision.
    let owner: Uuid = sqlx::query_scalar("SELECT user_id FROM users WHERE username='owner'")
        .fetch_one(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE users SET user_id=$1 WHERE username='owner'")
        .bind(owner)
        .execute(&restore_pool)
        .await
        .unwrap();
    let mut bodies = Vec::new();
    for (path, tag) in ["/config", "/config/intervals", "/monitor/domains"]
        .into_iter()
        .zip(validators)
    {
        let (status, headers, body) =
            metadata_read(&restored, path, Some(&token), Some(&tag)).await;
        assert_eq!(status, StatusCode::OK);
        assert_ne!(headers["etag"], tag.as_str());
        bodies.push(serde_json::from_slice::<Value>(&body).unwrap());
    }
    assert_eq!(current_config["revision"], 2);
    assert_eq!(bodies[0]["revision"], 1);
    assert_ne!(
        bodies[0]["instance_epoch"],
        current_config["instance_epoch"]
    );
    assert_eq!(bodies[1]["current_seconds"], 60);
    assert_eq!(bodies[2][0]["domain"], "restored.example");

    for (admin, pool, schema) in [
        (admin, pool, schema),
        (restore_admin, restore_pool, restore_schema),
    ] {
        pool.close().await;
        sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
            .execute(&admin)
            .await
            .unwrap();
        admin.close().await;
    }
}

#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL database"]
async fn bulk_metadata_preview_validates_and_fences_each_domain() {
    let (admin, pool, schema, state, admin_token, user_token) = isolated().await;
    let router = app::router(state);
    sqlx::query("INSERT INTO monitored_domains(domain,added_at,tags,ssl_warn_days_override,ssl_critical_days_override) VALUES
        ('bulk-a.example',now(),'keep',NULL,NULL),
        ('bulk-b.example',now(),'keep',30,7),
        ('bulk-c.example',now(),'keep',5,NULL),
        ('bulk-d.example',now(),'keep',NULL,NULL)")
        .execute(&pool).await.unwrap();
    let body = json!({
        "domains":["bulk-a.example","bulk-b.example","bulk-c.example","bulk-d.example","absent.example"],
        "changes":{"ssl_warn_days_override":5}
    });
    let preview_path = "/monitor/domains/bulk/preview";
    let apply_path = "/monitor/domains/bulk/apply";
    let (status, _) = request(
        &router,
        "POST",
        preview_path,
        Some(&user_token),
        Some(body.clone()),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, preview) = request(
        &router,
        "POST",
        preview_path,
        Some(&admin_token),
        Some(body),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{preview}");
    assert_eq!(
        preview["results"][0]["changes"]["ssl_warn_days_override"],
        json!({"before":null,"after":5})
    );
    assert_eq!(preview["results"][1]["code"], "INVALID_SSL_THRESHOLDS");
    assert_eq!(preview["results"][2]["status"], "unchanged");
    assert_eq!(preview["results"][4]["status"], "failed");
    assert_eq!(
        sqlx::query_scalar::<_, Option<i32>>(
            "SELECT ssl_warn_days_override FROM monitored_domains WHERE domain='bulk-a.example'"
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        None
    );
    let target_a = json!({"domain":"bulk-a.example","version":preview["results"][0]["version"]});
    let target_d = json!({"domain":"bulk-d.example","version":preview["results"][3]["version"]});
    let (_, tampered) = request(
        &router,
        "POST",
        apply_path,
        Some(&admin_token),
        Some(json!({"targets":[target_a.clone()],"changes":{"ssl_warn_days_override":6}})),
        None,
    )
    .await;
    assert_eq!(tampered["results"][0]["code"], "STALE_DOMAIN_PREVIEW");
    sqlx::query("UPDATE monitored_domains SET tags='newer' WHERE domain='bulk-d.example'")
        .execute(&pool)
        .await
        .unwrap();
    let (status, applied) = request(
        &router,
        "POST",
        apply_path,
        Some(&admin_token),
        Some(json!({"targets":[target_a,target_d],"changes":{"ssl_warn_days_override":5}})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{applied}");
    assert_eq!(applied["results"][0]["status"], "applied");
    assert_eq!(applied["results"][0]["metadata"]["tags"], "keep");
    assert_eq!(applied["results"][0]["metadata"]["generation"], 2);
    assert_eq!(applied["results"][1]["code"], "STALE_DOMAIN_PREVIEW");
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM monitor_lifecycle_events WHERE domain_id=(SELECT domain_id FROM monitored_domains WHERE domain='bulk-a.example')")
        .fetch_one(&pool).await.unwrap(), 1);
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM audit_events WHERE object_id='bulk-a.example'"
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        1
    );
    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}

#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL database"]
async fn bulk_profiles_keep_or_reset_overrides_and_preview_effective_impact() {
    let (admin, pool, schema, state, admin_token, _) = isolated().await;
    let router = app::router(state);
    sqlx::query(
        "INSERT INTO monitored_domains(domain,added_at,tags,criticality,scan_interval_override,ssl_warn_days_override)
         VALUES('profile-a.example',now(),'keep','high',180,5),('profile-b.example',now(),'other',NULL,NULL,NULL)",
    ).execute(&pool).await.unwrap();
    let preview_path = "/monitor/domains/bulk/preview";
    let apply_path = "/monitor/domains/bulk/apply";
    let names = ["profile-a.example", "profile-b.example"];
    let keep = json!({"monitoring_profile":"critical"});
    let (status, preview) = request(
        &router,
        "POST",
        preview_path,
        Some(&admin_token),
        Some(json!({"domains":names,"changes":keep})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{preview}");
    assert_eq!(
        preview["summary"],
        json!({"ready":2,"unchanged":0,"failed":0,
        "effective_changed":2,"overrides_kept":2,"overrides_cleared":0})
    );
    assert!(
        preview["results"][0]["effective_changes"]
            .get("interval_seconds")
            .is_none()
    );
    assert_eq!(
        preview["results"][0]["effective_changes"]["timeout_seconds"],
        json!({"before":20,"after":5})
    );
    assert_eq!(
        preview["results"][1]["effective_changes"]["ssl_critical_days"],
        json!({"before":7,"after":14})
    );
    let targets = |response: &Value| {
        response["results"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| json!({"domain":row["domain"],"version":row["version"]}))
            .collect::<Vec<_>>()
    };
    let (_, applied) = request(
        &router,
        "POST",
        apply_path,
        Some(&admin_token),
        Some(json!({"targets":targets(&preview),"changes":keep})),
        None,
    )
    .await;
    assert_eq!(applied["results"][0]["status"], "applied");
    assert_eq!(
        applied["results"][0]["metadata"]["effective_monitoring"],
        json!({
        "interval_seconds":180,"timeout_seconds":5,"latency_threshold_ms":500,
        "ssl_warn_days":5,"ssl_critical_days":5,"failure_confirmations":1})
    );
    let reset = json!({"monitoring_profile":"api","scan_interval_override":null,
        "check_timeout_override":null,"latency_threshold_ms":null,
        "ssl_warn_days_override":null,"ssl_critical_days_override":null,
        "failure_confirmations_override":null});
    let (_, preview) = request(
        &router,
        "POST",
        preview_path,
        Some(&admin_token),
        Some(json!({"domains":[names[0]],"changes":reset})),
        None,
    )
    .await;
    assert_eq!(preview["summary"]["overrides_cleared"], 2);
    assert_eq!(
        preview["results"][0]["effective_changes"]["interval_seconds"],
        json!({"before":180,"after":60})
    );
    sqlx::query("UPDATE config_state SET revision=revision+1")
        .execute(&pool)
        .await
        .unwrap();
    let (_, stale) = request(
        &router,
        "POST",
        apply_path,
        Some(&admin_token),
        Some(json!({"targets":targets(&preview),"changes":reset})),
        None,
    )
    .await;
    assert_eq!(stale["results"][0]["code"], "STALE_DOMAIN_PREVIEW");
    let (_, preview) = request(
        &router,
        "POST",
        preview_path,
        Some(&admin_token),
        Some(json!({"domains":[names[0]],"changes":reset})),
        None,
    )
    .await;
    let (_, applied) = request(
        &router,
        "POST",
        apply_path,
        Some(&admin_token),
        Some(json!({"targets":targets(&preview),"changes":reset})),
        None,
    )
    .await;
    let metadata = &applied["results"][0]["metadata"];
    assert_eq!(applied["results"][0]["status"], "applied");
    assert_eq!(metadata["monitoring_profile"], "api");
    assert!(metadata["scan_interval_override"].is_null());
    assert!(metadata["ssl_warn_days_override"].is_null());
    assert_eq!(metadata["effective_monitoring"]["interval_seconds"], 60);
    assert_eq!(metadata["effective_monitoring"]["ssl_warn_days"], 30);
    assert_eq!(metadata["tags"], "keep");
    assert_eq!(metadata["criticality"], "high");
    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}

#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL database"]
async fn revision_history_records_safe_global_and_domain_diffs() {
    let (admin, pool, schema, state, admin_token, user_token) = isolated().await;
    let initial = state.configuration.snapshot().await.revision;
    let router = app::router(state);
    let history = "/config/revisions";
    let (status, _) = request(&router, "GET", history, Some(&user_token), None, None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let secret = "fixture-unpublished-secret-APP20";
    let policy_host = "fixture-private-policy.example";
    let (status, saved) = request(
        &router, "PATCH", "/config", Some(&admin_token),
        Some(json!({"settings":{"timeout":9,
            "network_policy":{"private_target_allowlist":[{"host":policy_host,"ports":[443],"schemes":["https"],"cidrs":["10.20.30.0/24"]}]}},
            "secrets":{"telegram_bot_token":{"op":"set","value":secret}}})),
        Some(initial),
    ).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    let (_, global) = request(&router, "GET", history, Some(&admin_token), None, None).await;
    let item = &global["revisions"][0];
    assert_eq!(item["revision"], initial + 1);
    assert_eq!(item["previous_revision"], initial);
    assert_eq!(item["actor"], "owner");
    assert!(
        item["changes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row == &json!({"field":"timeout","before":10.0,"after":9}))
    );
    assert!(
        item["changes"]
            .as_array()
            .unwrap()
            .contains(&json!({"field":"network_policy","redacted":true}))
    );
    assert_eq!(item["changed_secrets"], json!(["telegram_bot_token"]));

    sqlx::query("INSERT INTO monitored_domains(domain,added_at) VALUES('revision.example',now())")
        .execute(&pool)
        .await
        .unwrap();
    let contact = "fixture-personal-contact@example.invalid";
    let body = json!({"scan_interval_override":120,"monitoring_profile":"critical","pic_contact":contact,
        "required_http_keyword":"fixture-private-content","expected_http_final_url":"https://revision.example/fixture-private-path"});
    for _ in 0..2 {
        let (status, saved) = request(
            &router,
            "PUT",
            "/monitor/domains/revision.example",
            Some(&admin_token),
            Some(body.clone()),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{saved}");
        assert_eq!(saved["metadata_revision"], 1);
    }
    let (status, saved) = request(
        &router,
        "PUT",
        "/monitor/domains/revision.example",
        Some(&admin_token),
        Some(json!({"criticality":"high"})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["metadata_revision"], 2);
    let (_, newest) = request(
        &router,
        "GET",
        "/config/revisions?domain=revision.example&limit=1",
        Some(&admin_token),
        None,
        None,
    )
    .await;
    assert_eq!(newest["revisions"][0]["revision"], 2);
    let cursor = newest["next_before_id"].as_i64().unwrap();
    let (_, older) = request(
        &router,
        "GET",
        &format!("/config/revisions?domain=revision.example&limit=1&before_id={cursor}"),
        Some(&admin_token),
        None,
        None,
    )
    .await;
    let item = &older["revisions"][0];
    assert_eq!(item["revision"], 1);
    assert_eq!(item["global_revision"], initial + 1);
    assert_eq!(item["actor"], "owner");
    let changes = item["changes"].as_array().unwrap();
    assert!(changes.contains(&json!({"field":"scan_interval_override","before":null,"after":120})));
    assert!(
        changes.contains(
            &json!({"field":"monitoring_profile","before":"standard","after":"critical"})
        )
    );
    for field in [
        "pic_contact",
        "required_http_keyword",
        "expected_http_final_url",
    ] {
        assert!(changes.contains(&json!({"field":field,"redacted":true})));
    }
    assert!(older["next_before_id"].is_null());
    let audit_values: String = sqlx::query_scalar(
        "SELECT jsonb_agg(details)::text FROM audit_events WHERE action IN ('config.update','domain.update')"
    ).fetch_one(&pool).await.unwrap();
    for needle in [
        secret,
        policy_host,
        "10.20.30.0/24",
        contact,
        "fixture-private-content",
        "fixture-private-path",
    ] {
        assert!(!audit_values.contains(needle), "{needle}");
        assert!(!global.to_string().contains(needle), "{needle}");
        assert!(!older.to_string().contains(needle), "{needle}");
    }
    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}

#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL database"]
async fn copy_domain_configuration_uses_reviewed_snapshot_without_identity_secrets_or_history() {
    let (admin, pool, schema, state, admin_token, user_token) = isolated().await;
    let router = app::router(state);
    sqlx::raw_sql(
        "INSERT INTO monitored_domains(
            domain,added_at,tags,pic_name,is_public,in_use,expected_http_final_url,
            required_http_keyword,monitoring_endpoints,monitoring_profile,check_timeout_override,
            accepted_http_status_codes,min_response_size_bytes,max_response_size_bytes
        ) VALUES
        ('source.example','2026-01-01T00:00:00Z','source-tag','Source PIC',true,true,
         'https://source.example/source-only','synthetic-source-secret',
         '[{\"path\":\"/source-only\",\"json_validation\":{\"pointer\":\"/status\",\"expected\":\"synthetic-source-secret\"}}]',
         'api',5,ARRAY[200,204]::smallint[],NULL,256),
        ('target.example','2026-02-01T00:00:00Z','target-tag','Target PIC',false,false,
         'https://target.example/target-only','synthetic-target-secret',
         '[{\"path\":\"/target-only\"}]','standard',9,NULL,10,100),
        ('stale.example','2026-02-01T00:00:00Z','stale-tag',NULL,false,true,
         NULL,NULL,'[]','standard',9,NULL,NULL,NULL);
        INSERT INTO check_history(domain,checked_at,http_status_code,domain_id,generation)
            SELECT domain,'2026-06-01T00:00:00Z',CASE WHEN domain='source.example' THEN 200 ELSE 503 END,domain_id,generation
            FROM monitored_domains WHERE domain IN ('source.example','target.example');"
,
    )
    .execute(&pool).await.unwrap();
    let identity = || {
        sqlx::query_scalar::<_, Value>(
            "SELECT to_jsonb(s) FROM (
            SELECT domain_id,domain,added_at,tags,pic_name,is_public,in_use,expected_http_final_url,
                   required_http_keyword,monitoring_endpoints
            FROM monitored_domains WHERE domain='target.example'
        ) s",
        )
        .fetch_one(&pool)
    };
    let history = || {
        sqlx::query_scalar::<_, Value>(
            "SELECT jsonb_agg(to_jsonb(check_history) ORDER BY domain,id) FROM check_history",
        )
        .fetch_one(&pool)
    };
    let identity_before = identity().await.unwrap();
    let history_before = history().await.unwrap();

    let preview_path = "/monitor/domains/bulk/copy-preview";
    let apply_path = "/monitor/domains/bulk/apply";
    let request_body = json!({
        "source":"SOURCE.example.","domains":["target.example","stale.example","missing.example"]
    });
    let (status, _) = request(
        &router,
        "POST",
        preview_path,
        Some(&user_token),
        Some(request_body.clone()),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = request(
        &router,
        "POST",
        preview_path,
        Some(&admin_token),
        Some(json!({"source":"source.example","domains":["SOURCE.example."]})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    let (status, preview) = request(
        &router,
        "POST",
        preview_path,
        Some(&admin_token),
        Some(request_body),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{preview}");
    assert_eq!(preview["source"], "source.example");
    assert_eq!(preview["changes"]["monitoring_profile"], "api");
    assert_eq!(preview["changes"]["check_timeout_override"], 5);
    assert_eq!(
        preview["changes"]["accepted_http_status_codes"],
        json!([200, 204])
    );
    assert_eq!(
        preview["results"][0]["changes"]["min_response_size_bytes"],
        json!({"before":10,"after":null})
    );
    assert_eq!(preview["results"][0]["status"], "ready");
    assert_eq!(preview["results"][2]["status"], "failed");
    for key in [
        "domain_id",
        "tags",
        "pic_name",
        "is_public",
        "in_use",
        "required_http_keyword",
        "expected_http_final_url",
        "monitoring_endpoints",
        "generation",
        "metadata_revision",
    ] {
        assert!(preview["changes"].get(key).is_none(), "{key}");
    }
    assert!(!preview.to_string().contains("synthetic-"));
    let timeout = || {
        sqlx::query_scalar::<_, i32>(
            "SELECT check_timeout_override FROM monitored_domains WHERE domain='target.example'",
        )
        .fetch_one(&pool)
    };
    assert_eq!(timeout().await.unwrap(), 9);
    let targets = json!([
        {"domain":"target.example","version":preview["results"][0]["version"]},
        {"domain":"stale.example","version":preview["results"][1]["version"]},
    ]);
    let mut tampered = preview["changes"].clone();
    tampered["tags"] = json!("must-not-copy");
    let (status, denied) = request(
        &router,
        "POST",
        apply_path,
        Some(&admin_token),
        Some(json!({"targets":targets,"changes":tampered})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{denied}");
    assert_eq!(denied["results"][0]["code"], "STALE_DOMAIN_PREVIEW");
    assert_eq!(timeout().await.unwrap(), 9);

    sqlx::raw_sql(
        "UPDATE monitored_domains SET check_timeout_override=6 WHERE domain='source.example';
         UPDATE monitored_domains SET tags='recent edit' WHERE domain='stale.example';",
    )
    .execute(&pool)
    .await
    .unwrap();
    let (status, applied) = request(
        &router,
        "POST",
        apply_path,
        Some(&admin_token),
        Some(json!({"targets":targets,"changes":preview["changes"]})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{applied}");
    assert_eq!(applied["results"][0]["status"], "applied");
    assert_eq!(applied["results"][1]["code"], "STALE_DOMAIN_PREVIEW");
    assert_eq!(timeout().await.unwrap(), 5);
    assert_eq!(
        applied["results"][0]["metadata"]["max_response_size_bytes"],
        256
    );
    assert!(applied["results"][0]["metadata"]["min_response_size_bytes"].is_null());
    assert_eq!(identity().await.unwrap(), identity_before);
    assert_eq!(history().await.unwrap(), history_before);
    let audit_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE action='domain.update' AND object_id='target.example' AND details ? 'revision'",
    ).fetch_one(&pool).await.unwrap();
    assert_eq!(audit_count, 1);
    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}

#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL database"]
async fn operational_note_keeps_last_editor_only_on_changes_and_redacts_audit_values() {
    let (admin, pool, schema, state, admin_token, user_token) = isolated().await;
    let second: Uuid = sqlx::query_scalar(
        "INSERT INTO users(username,password_hash,role,is_active,created_at)
         SELECT 'note-editor',password_hash,'admin',true,now() FROM users WHERE username='owner'
         RETURNING user_id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let second_token = state
        .auth
        .issue_token("note-editor", second, "admin", 1)
        .unwrap();
    let router = app::router(state);
    sqlx::query("INSERT INTO monitored_domains(domain,added_at,description) VALUES('notes.example',now(),'Existing description')")
        .execute(&pool).await.unwrap();
    let path = "/monitor/domains/notes.example";

    let (status, empty) = request(&router, "GET", path, Some(&user_token), None, None).await;
    assert_eq!(status, StatusCode::OK, "{empty}");
    assert!(empty["operational_note"].is_null());
    assert!(empty["operational_note_updated_at"].is_null());
    assert!(empty["operational_note_updated_by"].is_null());
    let (status, _) = request(
        &router,
        "PUT",
        path,
        Some(&user_token),
        Some(json!({"operational_note":"unauthorized"})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    for invalid in [
        json!({"operational_note_updated_by":"forged"}),
        json!({"operational_note_updated_at":"2026-01-01T00:00:00Z"}),
        json!({"operational_note":"é".repeat(2001)}),
    ] {
        let (status, _) = request(
            &router,
            "PUT",
            path,
            Some(&admin_token),
            Some(invalid),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    }

    let note = "fixture-note-private\n<em>plain text</em>";
    let (status, first) = request(
        &router,
        "PUT",
        path,
        Some(&admin_token),
        Some(json!({"operational_note":format!("  {note}  ")})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{first}");
    assert_eq!(first["operational_note"], note);
    assert_eq!(first["operational_note_updated_by"], "owner");
    assert_eq!(first["description"], "Existing description");
    assert_eq!(first["generation"], empty["generation"]);
    assert_eq!(first["schedule_revision"], empty["schedule_revision"]);
    let revision = first["metadata_revision"].as_i64().unwrap();
    assert_eq!(
        Some(revision),
        empty["metadata_revision"].as_i64().map(|value| value + 1)
    );
    let (status, same) = request(
        &router,
        "PUT",
        path,
        Some(&second_token),
        Some(json!({"operational_note":format!("{note}\n")})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{same}");
    assert_eq!(same["operational_note_updated_by"], "owner");
    assert_eq!(
        same["operational_note_updated_at"],
        first["operational_note_updated_at"]
    );
    assert_eq!(same["metadata_revision"], revision);

    let (status, _) = request(
        &router,
        "PUT",
        path,
        Some(&second_token),
        Some(json!({"description":"Updated description"})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, saved) = request(&router, "GET", path, Some(&user_token), None, None).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["operational_note_updated_by"], "owner");
    assert_eq!(
        saved["operational_note_updated_at"],
        first["operational_note_updated_at"]
    );
    assert_eq!(saved["description"], "Updated description");
    let (status, cleared) = request(
        &router,
        "PUT",
        path,
        Some(&second_token),
        Some(json!({"operational_note":null})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{cleared}");
    assert!(cleared["operational_note"].is_null());
    assert_eq!(cleared["operational_note_updated_by"], "note-editor");
    let time = |value: &Value| {
        value["operational_note_updated_at"]
            .as_str()
            .unwrap()
            .parse::<chrono::DateTime<chrono::Utc>>()
            .unwrap()
    };
    assert!(time(&cleared) > time(&first));
    assert_eq!(cleared["generation"], empty["generation"]);
    let (status, list) = request(
        &router,
        "GET",
        "/monitor/domains",
        Some(&user_token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{list}");
    assert_eq!(list[0]["operational_note_updated_by"], "note-editor");

    let audit: Value = sqlx::query_scalar(
        "SELECT jsonb_agg(change ORDER BY e.id) FROM audit_events e
         CROSS JOIN LATERAL jsonb_array_elements(e.details->'config_changes') change
         WHERE e.object_id='notes.example' AND change->>'field'='operational_note'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        audit,
        json!([
            {"field":"operational_note","redacted":true},
            {"field":"operational_note","redacted":true},
        ])
    );
    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}

#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL database"]
async fn domain_favorites_are_per_account_and_idempotent() {
    let (admin, pool, schema, state, owner, reader) = isolated().await;
    let router = app::router(state);
    let list = "/monitor/domains";
    let path = "/monitor/domains/app.example/favorite";
    let add = Some(json!({"domains":["app.example"]}));
    let (status, _) = request(&router, "POST", list, Some(&owner), add, None).await;
    assert_eq!(status, StatusCode::OK);
    let mark = Some(json!({"favorite":true}));
    let (status, _) = request(&router, "PUT", path, None, mark.clone(), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    for (actor, favorite, owner_flag, reader_flag) in [
        (&reader, true, false, true),
        (&reader, true, false, true),
        (&owner, true, true, true),
        (&reader, false, true, false),
        (&reader, false, true, false),
    ] {
        let body = Some(json!({"favorite":favorite}));
        let (status, result) = request(&router, "PUT", path, Some(actor), body, None).await;
        assert_eq!(status, StatusCode::OK, "{result}");
        assert_eq!(result["favorite"], favorite);
        for (token, expected) in [(&reader, reader_flag), (&owner, owner_flag)] {
            let (status, rows) = request(&router, "GET", list, Some(token), None, None).await;
            assert_eq!(status, StatusCode::OK);
            assert_eq!(rows.as_array().unwrap().len(), 1);
            assert_eq!(rows[0]["favorite"], expected);
        }
    }
    let (status, _) = request(
        &router,
        "PUT",
        "/monitor/domains/absent.example/favorite",
        Some(&reader),
        mark,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}

#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL database"]
async fn dashboard_filters_are_private_and_reject_archived_domains() {
    let (admin, pool, schema, state, owner, reader) = isolated().await;
    let router = app::router(state);
    let path = "/monitor/dashboard-filter";
    let list = "/monitor/domains";
    let add = Some(json!({"domains":["app.example"]}));
    let (status, _) = request(&router, "POST", list, Some(&owner), add, None).await;
    assert_eq!(status, StatusCode::OK);
    let (_, domains) = request(&router, "GET", list, Some(&reader), None, None).await;
    let id = &domains[0]["domain_id"];
    assert!(id.is_string());
    let filter = json!({"status":"healthy","tag":"portal","domain_id":id});
    for method in ["GET", "PUT"] {
        let body = (method == "PUT").then(|| filter.clone());
        let (status, _) = request(&router, method, path, None, body, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
    let put = |value| request(&router, "PUT", path, Some(&reader), Some(value), None);
    let (status, saved) = put(filter.clone()).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved, filter);
    for (account, expected) in [(&owner, Value::Null), (&reader, filter.clone())] {
        let (status, data) = request(&router, "GET", path, Some(account), None, None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(data, expected);
    }
    assert!(put(json!({"status":"bogus"})).await.0.is_client_error());
    let archive = "/monitor/domains/app.example";
    let (status, _) = request(&router, "DELETE", archive, Some(&owner), None, None).await;
    assert!(status.is_success());
    assert_eq!(put(filter).await.0, StatusCode::NOT_FOUND);
    let reset = json!({"status":"all","tag":null,"domain_id":null});
    assert_eq!(put(reset.clone()).await.1, reset);
    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}
