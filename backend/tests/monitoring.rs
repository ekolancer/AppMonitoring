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
use sqlx::postgres::PgPoolOptions;
use std::{collections::BTreeMap, sync::Arc};
use tower::ServiceExt;
use uuid::Uuid;
async fn call(
    router: &Router,
    method: &str,
    path: &str,
    token: &str,
    key: Option<&str>,
    body: Value,
) -> (StatusCode, Value) {
    let mut request = Request::builder()
        .method(method)
        .uri(path)
        .header("authorization", format!("Bearer {token}"));
    if let Some(key) = key {
        request = request.header("idempotency-key", key);
    }
    let request = if method == "POST" {
        request
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap()
    } else {
        request.body(Body::empty()).unwrap()
    };
    let response = router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 1048576).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}
#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL database"]
async fn durable_admission_tree_capacity_permissions_and_replay() {
    let url = std::env::var("TEST_DATABASE_URL").unwrap();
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
    let schema = format!("monitoring_{}", Uuid::new_v4().simple());
    sqlx::query(&format!("CREATE SCHEMA {schema}"))
        .execute(&admin)
        .await
        .unwrap();
    let search = schema.clone();
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .after_connect(move |connection, _| {
            let search = search.clone();
            Box::pin(async move {
                sqlx::query("SELECT set_config('search_path',$1,false)")
                    .bind(format!("{search},public"))
                    .execute(connection)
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
            issuer: "test".into(),
            audience: "test".into(),
            argon2_enabled: false,
            ttl_seconds: 3600,
        })
        .unwrap(),
    );
    auth::bootstrap(&pool, &auth, "owner", "fixture-password-admin".into())
        .await
        .unwrap();
    sqlx::query("INSERT INTO users(username,password_hash,role) SELECT 'reader',password_hash,'user' FROM users WHERE username='owner'").execute(&pool).await.unwrap();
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
    let configuration = Arc::new(ConfigurationService::new([23; 32], "test".into()).unwrap());
    configuration.initialize(&pool).await.unwrap();
    let state = AppState::new(pool.clone(), auth.clone(), configuration.clone());
    let router = app::router(state.clone());
    for path in [
        "/check/8.8.8.8?timeout=bad",
        "/check/8.8.8.8?unexpected=1",
        "/check/8.8.8.8?timeout=20.1",
    ] {
        assert_eq!(
            call(&router, "GET", path, &admin_token, None, Value::Null)
                .await
                .0,
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }
    let input = json!({"domains":["8.8.8.8"]});
    assert_eq!(
        call(
            &router,
            "POST",
            "/jobs/monitoring",
            &user_token,
            Some("reader"),
            input.clone()
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(
            &router,
            "POST",
            "/jobs/monitoring",
            &admin_token,
            None,
            input.clone()
        )
        .await
        .0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        call(
            &router,
            "POST",
            "/jobs/monitoring",
            &admin_token,
            Some("forbidden"),
            json!({"domains":["127.0.0.1"]})
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    let (status, accepted) = call(
        &router,
        "POST",
        "/jobs/monitoring",
        &admin_token,
        Some("single"),
        input.clone(),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{accepted}");
    let job_id = accepted["job_id"].as_str().unwrap();
    let (_, replay) = call(
        &router,
        "POST",
        "/jobs/monitoring",
        &admin_token,
        Some("single"),
        input,
    )
    .await;
    assert_eq!(accepted["job_id"], replay["job_id"]);
    assert_eq!(
        call(
            &router,
            "POST",
            "/jobs/monitoring",
            &admin_token,
            Some("single"),
            json!({"domains":["8.8.4.4"]})
        )
        .await
        .0,
        StatusCode::CONFLICT
    );
    assert_eq!(
        call(
            &router,
            "GET",
            &format!("/jobs/{job_id}"),
            &user_token,
            None,
            Value::Null
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    let restarted = app::router(AppState::new(pool.clone(), auth, configuration));
    let (status, persisted) = call(
        &restarted,
        "GET",
        &format!("/jobs/{job_id}"),
        &admin_token,
        None,
        Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(persisted["status"], "pending");
    let domains = (1..=50).map(|n| format!("8.9.1.{n}")).collect::<Vec<_>>();
    let (status, parent) = call(
        &router,
        "POST",
        "/jobs/monitoring",
        &admin_token,
        Some("bulk"),
        json!({"domains":domains}),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{parent}");
    let parent_id: Uuid = parent["job_id"].as_str().unwrap().parse().unwrap();
    let children: i64 = sqlx::query_scalar("SELECT count(*) FROM jobs WHERE parent_job_id=$1")
        .bind(parent_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(children, 50);
    let before: i64 = sqlx::query_scalar("SELECT count(*) FROM jobs")
        .fetch_one(&pool)
        .await
        .unwrap();
    let (status, _) = call(
        &router,
        "POST",
        "/jobs/monitoring",
        &admin_token,
        Some("capacity"),
        json!({"domains":domains}),
    )
    .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    let after: i64 = sqlx::query_scalar("SELECT count(*) FROM jobs")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(before, after);
    sqlx::query(
        "UPDATE jobs SET status='completed',result='{}',finished_at=now() WHERE parent_job_id=$1",
    )
    .bind(parent_id)
    .execute(&pool)
    .await
    .unwrap();
    let (_, view) = call(
        &router,
        "GET",
        &format!("/jobs/{parent_id}"),
        &admin_token,
        None,
        Value::Null,
    )
    .await;
    assert_eq!(view["status"], "completed");
    assert_eq!(view["progress"]["completed"], 50);
    // Parent state is derived: one terminal failure changes the next read without a parent update.
    sqlx::query("UPDATE jobs SET status='failed',error_code='TEST' WHERE job_id=(SELECT job_id FROM jobs WHERE parent_job_id=$1 LIMIT 1)").bind(parent_id).execute(&pool).await.unwrap();
    let (_, view) = call(
        &router,
        "GET",
        &format!("/jobs/{parent_id}"),
        &admin_token,
        None,
        Value::Null,
    )
    .await;
    assert_eq!(view["status"], "failed");
    assert_eq!(view["error_code"], "PARTIAL_BATCH_FAILURE");
    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}
