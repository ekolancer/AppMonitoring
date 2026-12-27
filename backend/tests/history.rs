use app_mon_backend::{
    app::{self, AppState},
    auth::{self, AuthOptions, AuthService},
    configuration::ConfigurationService,
    database, history,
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
async fn get(router: &Router, path: &str, token: Option<&str>) -> (StatusCode, Value) {
    let mut request = Request::builder().uri(path);
    if let Some(token) = token {
        request = request.header("authorization", format!("Bearer {token}"));
    }
    let response = router
        .clone()
        .oneshot(request.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let data = to_bytes(response.into_body(), 1_048_576).await.unwrap();
    (status, serde_json::from_slice(&data).unwrap())
}
async fn isolated() -> (PgPool, PgPool, String, AppState, String) {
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
    let schema = format!("history_{}", Uuid::new_v4().simple());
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
            issuer: "phase4-test".into(),
            audience: "phase4-ui".into(),
            argon2_enabled: false,
            ttl_seconds: 3600,
        })
        .unwrap(),
    );
    auth::bootstrap(&pool, &auth, "owner", "fixture-password-admin".into())
        .await
        .unwrap();
    let id: Uuid = sqlx::query_scalar("SELECT user_id FROM users WHERE username='owner'")
        .fetch_one(&pool)
        .await
        .unwrap();
    let token = auth.issue_token("owner", id, "admin", 1).unwrap();
    let configuration = Arc::new(ConfigurationService::new([23; 32], "test".into()).unwrap());
    configuration.initialize(&pool).await.unwrap();
    let state = AppState::new(pool.clone(), auth, configuration);
    (admin, pool, schema, state, token)
}
fn result(checked_at: &str, status: i32) -> Value {
    json!({"domain":"untrusted.example","checked_at":checked_at,"error":null,"http":{"online":true,"status_code":status,"latency_ms":12.25,"http_version":"HTTP/1.1","server":"fixture","content_type":"text/plain","response_size_bytes":12,"redirect_count":0,"final_url":"https://example.com/","note":null,"error":null,"resolved_ip":"93.184.216.34","headers":{},"redirect_chain":[]},"ssl":{"valid":true,"subject":"example.com","issuer":"fixtureCA","expiry_date":"2030-01-01","issued_date":"2026-01-01","days_remaining":100,"tls_version":"TLSv1.3","cipher_suite":"TLS_AES_128_GCM_SHA256","grade":"A","wildcard":false,"self_signed":false,"verified":true,"note":null,"error":null},"evidence":{"total_duration_ms":15.5,"failure_stage":null,"connected_ip":"93.184.216.34"}})
}
#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL database"]
async fn history_commit_reload_parity_pagination_stale_and_rollback() {
    let (admin, pool, schema, state, token) = isolated().await;
    let domain_id:Uuid=sqlx::query_scalar("INSERT INTO monitored_domains(domain,added_at) VALUES('example.com',now()) RETURNING domain_id").fetch_one(&pool).await.unwrap();
    let revision: i64 = sqlx::query_scalar("SELECT revision FROM config_state")
        .fetch_one(&pool)
        .await
        .unwrap();
    let router = app::router(state.clone());
    assert_eq!(
        get(&router, "/history", None).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        get(&router, "/monitor/results", Some(&token)).await.1["results"][0]["checked_at"],
        Value::Null
    );
    let first = history::commit(
        &pool,
        "example.com",
        domain_id,
        1,
        revision,
        result("2026-01-01T16:59:59Z", 404),
    )
    .await
    .unwrap();
    assert_eq!(first["domain"], "example.com");
    assert!(first["history_id"].is_number());
    let second = history::commit(
        &pool,
        "example.com",
        domain_id,
        1,
        revision,
        result("2026-01-01T17:00:00Z", 200),
    )
    .await
    .unwrap();
    let stored: Value = sqlx::query_scalar("SELECT to_jsonb(h) FROM check_history h WHERE id=$1")
        .bind(second["history_id"].as_i64().unwrap() as i32)
        .fetch_one(&pool)
        .await
        .unwrap();
    for (column, expected) in [
        ("http_online", json!(true)),
        ("http_status_code", json!(200)),
        ("http_latency_ms", json!(12.25)),
        ("http_version", json!("HTTP/1.1")),
        ("http_server", json!("fixture")),
        ("http_content_type", json!("text/plain")),
        ("http_response_size", json!(12)),
        ("http_redirect_count", json!(0)),
        ("http_final_url", json!("https://example.com/")),
        ("http_note", Value::Null),
        ("http_error", Value::Null),
        ("ssl_valid", json!(true)),
        ("ssl_subject", json!("example.com")),
        ("ssl_issuer", json!("fixtureCA")),
        ("ssl_expiry_date", json!("2030-01-01")),
        ("ssl_issued_date", json!("2026-01-01")),
        ("ssl_days_remaining", json!(100)),
        ("ssl_tls_version", json!("TLSv1.3")),
        ("ssl_cipher_suite", json!("TLS_AES_128_GCM_SHA256")),
        ("ssl_grade", json!("A")),
        ("ssl_wildcard", json!(false)),
        ("ssl_self_signed", json!(false)),
        ("ssl_verified", json!(true)),
        ("ssl_note", Value::Null),
        ("ssl_error", Value::Null),
    ] {
        assert_eq!(stored[column], expected, "legacy storage field {column}");
    }
    assert_eq!(stored["total_duration_ms"], 15.5);
    assert_eq!(
        history::commit(
            &pool,
            "example.com",
            domain_id,
            1,
            revision + 1,
            result("2026-01-02T00:00:00Z", 200)
        )
        .await
        .unwrap_err()
        .code,
        "STALE_OBSERVATION"
    );
    let fresh = app::router(AppState::new(
        pool.clone(),
        state.auth.clone(),
        state.configuration.clone(),
    ));
    let (_, latest) = get(&fresh, "/monitor/results/example.com", Some(&token)).await;
    assert_eq!(latest["history_id"], second["history_id"]);
    assert_eq!(latest["http"]["status_code"], 200);
    assert_eq!(latest["ssl"]["subject"], "example.com");
    assert_eq!(latest["stale"], false);
    let (_, page) = get(
        &fresh,
        "/history?domain=example.com&limit=1&with_total=true",
        Some(&token),
    )
    .await;
    assert_eq!(page["total"], 2);
    assert_eq!(page["has_more"], true);
    assert_eq!(page["results"][0]["http"]["status_code"], 200);
    assert_eq!(page["results"][0]["ssl"]["tls_version"], "TLSv1.3");
    let (_, page) = get(&fresh, "/history?limit=1&offset=1", Some(&token)).await;
    assert_eq!(page["total"], Value::Null);
    assert_eq!(page["has_more"], false);
    assert_eq!(page["results"][0]["http"]["status_code"], 404);
    for query in [
        "limit=0",
        "limit=1001",
        "offset=-1",
        "offset=100001",
        "unknown=x",
    ] {
        assert_eq!(
            get(&fresh, &format!("/history?{query}"), Some(&token))
                .await
                .0,
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }
    let (_, stats) = get(&fresh, "/history/stats?domain=example.com", Some(&token)).await;
    assert_eq!(stats["online"], 2);
    assert_eq!(stats["avg_latency"], 12.25);
    let (_, daily) = get(
        &fresh,
        "/history/daily-summary?domain=example.com&year=2026",
        Some(&token),
    )
    .await;
    assert_eq!(daily["days"][0]["date"], "2026-01-01");
    assert_eq!(daily["days"][1]["date"], "2026-01-02");
    sqlx::query(
        "UPDATE monitored_domains SET generation=2,in_use=false WHERE domain='example.com'",
    )
    .execute(&pool)
    .await
    .unwrap();
    let (_, latest) = get(&fresh, "/monitor/results/example.com", Some(&token)).await;
    assert_eq!(latest["stale"], true);
    assert_eq!(latest["monitoring_paused"], true);
    assert_eq!(
        history::commit(
            &pool,
            "example.com",
            domain_id,
            1,
            revision,
            result("2026-01-02T00:00:00Z", 200)
        )
        .await
        .unwrap_err()
        .code,
        "STALE_OBSERVATION"
    );
    // A storage failure after INSERT must roll back history and preserve the old latest.
    sqlx::query("CREATE FUNCTION reject_latest() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'fixture'; END $$").execute(&pool).await.unwrap();
    sqlx::query("CREATE TRIGGER reject_latest BEFORE UPDATE ON monitor_latest_results FOR EACH ROW EXECUTE FUNCTION reject_latest()").execute(&pool).await.unwrap();
    assert_eq!(
        history::commit(
            &pool,
            "example.com",
            domain_id,
            2,
            revision,
            result("2026-01-02T00:00:00Z", 500)
        )
        .await
        .unwrap_err()
        .code,
        "STORAGE_UNAVAILABLE"
    );
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM check_history")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 2);
    let (_, latest) = get(&fresh, "/monitor/results/example.com", Some(&token)).await;
    assert_eq!(latest["history_id"], second["history_id"]);
    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}

#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL database"]
async fn history_filters_and_dashboard_legacy_fallback_remain_compatible() {
    let (admin, pool, schema, state, token) = isolated().await;
    sqlx::query(
        "INSERT INTO monitored_domains(domain,added_at)
         VALUES ('native.example',now()), ('legacy.example',now()), ('empty.example',now())",
    )
    .execute(&pool)
    .await
    .unwrap();
    let job = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO check_history(domain,checked_at,http_online,http_status_code,job_id)
         VALUES ('native.example','2026-01-03',false,500,NULL),
                ('legacy.example','2026-01-02',true,202,$1),
                ('legacy.example','2026-01-01',true,201,NULL)",
    )
    .bind(job)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO monitor_latest_results(domain_id,generation,history_id,checked_at,result_json)
         SELECT domain_id,generation,1,'2026-01-01',
                '{\"domain\":\"native.example\",\"checked_at\":\"2026-01-01T00:00:00Z\",\"http\":{\"status_code\":200}}'
         FROM monitored_domains WHERE domain='native.example'",
    )
    .execute(&pool)
    .await
    .unwrap();
    let router = app::router(state);
    for (filter, total, first_status) in [
        (String::new(), 3, Some(500)),
        ("&domain=legacy.example".into(), 2, Some(202)),
        (format!("&job_id={job}"), 1, Some(202)),
        (format!("&job_id={job}&domain=legacy.example"), 1, Some(202)),
        (format!("&job_id={job}&domain=native.example"), 0, None),
    ] {
        let (status, page) = get(
            &router,
            &format!("/history?limit=1&with_total=true{filter}"),
            Some(&token),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{page}");
        assert_eq!(page["total"], total);
        assert_eq!(page["has_more"], total > 1);
        assert_eq!(
            page["results"][0]["http"]["status_code"].as_i64(),
            first_status
        );
    }
    let (status, latest) = get(&router, "/monitor/results", Some(&token)).await;
    assert_eq!(status, StatusCode::OK, "{latest}");
    let rows = latest["results"].as_array().unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0]["domain"], "empty.example");
    assert!(rows[0]["checked_at"].is_null());
    assert_eq!(rows[1]["domain"], "legacy.example");
    assert_eq!(rows[1]["http"]["status_code"], 202);
    assert_eq!(rows[2]["domain"], "native.example");
    assert_eq!(rows[2]["http"]["status_code"], 200);
    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}

#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL database"]
async fn summary_delta_recovers_from_missed_revisions_and_tracks_commit_order() {
    let (admin, pool, schema, state, token) = isolated().await;
    let router = app::router(state.clone());
    let alpha: Uuid = sqlx::query_scalar(
        "INSERT INTO monitored_domains(domain,added_at) VALUES('alpha.example',now()) RETURNING domain_id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO monitored_domains(domain,added_at) VALUES('beta.example',now())")
        .execute(&pool)
        .await
        .unwrap();

    let (status, initial) = get(&router, "/monitor/results/summary", Some(&token)).await;
    assert_eq!(status, StatusCode::OK, "{initial}");
    assert_eq!(initial["mode"], "full");
    assert_eq!(initial["total"], 2);
    let initial_cursor = initial["revision"].as_str().unwrap();
    let empty = summary_since(&router, &token, initial_cursor).await;
    assert_eq!(empty["mode"], "delta");
    assert_eq!(empty["revision"], initial_cursor);
    assert_eq!(empty["results"], json!([]));

    let config_revision = state.configuration.snapshot().await.revision;
    history::commit(
        &pool,
        "alpha.example",
        alpha,
        1,
        config_revision,
        result("2026-01-01T00:00:00Z", 200),
    )
    .await
    .unwrap();
    let update = summary_since(&router, &token, initial_cursor).await;
    assert_eq!(update["base_revision"], initial_cursor);
    assert_eq!(update["total"], 2);
    assert_eq!(update["results"].as_array().unwrap().len(), 1);
    assert_eq!(update["results"][0]["domain"], "alpha.example");
    assert_eq!(update["results"][0]["http"]["status_code"], 200);
    assert_eq!(update["removed_domains"], json!([]));
    let native_cursor = update["revision"].as_str().unwrap();

    assert!(update["results"][0]["security_grade"].is_null());
    sqlx::query(
        r#"INSERT INTO security_scans(domain,overall_grade,result_json) VALUES
           ('alpha.example','A','{"completeness":"complete"}'),
           ('alpha.example',NULL,'{"completeness":"partial","issues":["private"]}')"#,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("SELECT mark_monitor_result_change('alpha.example')")
        .execute(&pool)
        .await
        .unwrap();
    let scan = summary_since(&router, &token, native_cursor).await;
    assert_eq!(scan["results"].as_array().unwrap().len(), 1);
    assert_eq!(scan["results"][0]["security_grade"], "partial");
    assert!(!scan.to_string().contains("private"));
    let native_cursor = scan["revision"].as_str().unwrap();

    let mut early = pool.begin().await.unwrap();
    sqlx::query("UPDATE monitored_domains SET in_use=false WHERE domain='alpha.example'")
        .execute(&mut *early)
        .await
        .unwrap();
    sqlx::query("UPDATE monitored_domains SET in_use=false WHERE domain='beta.example'")
        .execute(&pool)
        .await
        .unwrap();
    let while_open = summary_since(&router, &token, native_cursor).await;
    assert_eq!(while_open["results"].as_array().unwrap().len(), 1);
    assert_eq!(while_open["results"][0]["domain"], "beta.example");
    early.commit().await.unwrap();
    let after_commit =
        summary_since(&router, &token, while_open["revision"].as_str().unwrap()).await;
    assert_eq!(after_commit["results"].as_array().unwrap().len(), 1);
    assert_eq!(after_commit["results"][0]["domain"], "alpha.example");
    assert_eq!(after_commit["results"][0]["monitoring_paused"], true);

    let mut rollback = pool.begin().await.unwrap();
    sqlx::query("UPDATE monitored_domains SET managed=false WHERE domain='beta.example'")
        .execute(&mut *rollback)
        .await
        .unwrap();
    rollback.rollback().await.unwrap();
    let before_delete = after_commit["revision"].as_str().unwrap();
    assert_eq!(
        summary_since(&router, &token, before_delete).await["revision"],
        before_delete
    );

    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri("/monitor/domains/alpha.example")
                .header("authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let removed = summary_since(&router, &token, before_delete).await;
    assert_eq!(removed["mode"], "delta");
    assert_eq!(removed["total"], 1);
    assert_eq!(removed["results"], json!([]));
    assert_eq!(removed["removed_domains"], json!(["alpha.example"]));

    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/monitor/domains")
                .header("content-type", "application/json")
                .header("authorization", format!("Bearer {token}"))
                .body(Body::from(r#"{"domains":["alpha.example"]}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let restored = summary_since(&router, &token, before_delete).await;
    assert_eq!(restored["removed_domains"], json!([]));
    assert_eq!(restored["results"][0]["domain"], "alpha.example");
    assert_eq!(restored["results"][0]["stale"], true);
    let restored_cursor = restored["revision"].as_str().unwrap();

    let scope = restored_cursor.split_once(':').unwrap().0;
    assert_eq!(
        summary_since(&router, &token, &format!("{scope}:9223372036854775807")).await["mode"],
        "full"
    );
    assert_eq!(
        summary_since(&router, &token, "bad-cursor").await["mode"],
        "full"
    );
    sqlx::query("UPDATE monitor_result_revision SET revision=revision+4097")
        .execute(&pool)
        .await
        .unwrap();
    let expired = summary_since(&router, &token, restored_cursor).await;
    assert_eq!(expired["mode"], "full");
    assert_eq!(expired["results"].as_array().unwrap().len(), 2);

    sqlx::query("TRUNCATE monitor_latest_results")
        .execute(&pool)
        .await
        .unwrap();
    let reset = summary_since(&router, &token, expired["revision"].as_str().unwrap()).await;
    assert_eq!(reset["mode"], "full");
    assert_eq!(reset["results"][0]["checked_at"], Value::Null);
    let restarted = app::router(AppState::new(
        pool.clone(),
        state.auth.clone(),
        state.configuration.clone(),
    ));
    assert_eq!(
        summary_since(&restarted, &token, reset["revision"].as_str().unwrap()).await["mode"],
        "full"
    );

    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}

async fn summary_since(router: &Router, token: &str, since: &str) -> Value {
    let (status, result) = get(
        router,
        &format!("/monitor/results/summary?since={since}"),
        Some(token),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{result}");
    result
}

async fn open_result_events(
    router: &Router,
    token: &str,
    since: Option<&str>,
) -> axum::response::Response {
    let mut request = Request::builder()
        .uri("/monitor/results/events")
        .header("authorization", format!("Bearer {token}"));
    if let Some(since) = since {
        request = request.header("last-event-id", since);
    }
    router
        .clone()
        .oneshot(request.body(Body::empty()).unwrap())
        .await
        .unwrap()
}

async fn read_result_event(body: &mut axum::body::BodyDataStream) -> (String, String) {
    use futures_util::StreamExt;
    let bytes = tokio::time::timeout(std::time::Duration::from_secs(5), body.next())
        .await
        .expect("event within five seconds")
        .expect("stream still open")
        .unwrap();
    let frame = std::str::from_utf8(&bytes).unwrap();
    let event = frame
        .lines()
        .find_map(|line| line.strip_prefix("event: "))
        .unwrap();
    let id = frame
        .lines()
        .find_map(|line| line.strip_prefix("id: "))
        .unwrap();
    assert!(frame.contains("data: {}"));
    (event.into(), id.into())
}

#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL database"]
async fn monitoring_sse_authorizes_reconnects_and_resyncs() {
    use futures_util::StreamExt;
    let (admin, pool, schema, state, token) = isolated().await;
    let router = app::router(state.clone());
    let watcher = tokio::spawn(history::watch_result_revisions(state.clone()));
    assert_eq!(
        get(&router, "/monitor/results/events", None).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        open_result_events(&router, "invalid", None).await.status(),
        StatusCode::UNAUTHORIZED
    );

    let user_id: Uuid = sqlx::query_scalar(
        "INSERT INTO users(username,password_hash,role) VALUES('viewer','fixture','user') RETURNING user_id",
    ).fetch_one(&pool).await.unwrap();
    let viewer = state
        .auth
        .issue_token("viewer", user_id, "user", 1)
        .unwrap();
    let stream = open_result_events(&router, &viewer, None).await;
    assert_eq!(stream.status(), StatusCode::OK);
    assert_eq!(stream.headers()["content-type"], "text/event-stream");
    assert_eq!(stream.headers()["cache-control"], "no-store");
    assert_eq!(stream.headers()["x-accel-buffering"], "no");
    let mut stream = stream.into_body().into_data_stream();
    let (event, start) = read_result_event(&mut stream).await;
    assert_eq!(event, "resync");

    sqlx::query("INSERT INTO monitored_domains(domain,added_at) VALUES('first.example',now())")
        .execute(&pool)
        .await
        .unwrap();
    let (event, applied) = read_result_event(&mut stream).await;
    assert_eq!(event, "revision");
    assert_ne!(start, applied);
    let summary = summary_since(&router, &viewer, &start).await;
    assert_eq!(summary["revision"], applied);
    assert_eq!(summary["results"][0]["domain"], "first.example");
    drop(stream);

    sqlx::raw_sql(
        "DELETE FROM monitored_domains WHERE domain='first.example';
                   INSERT INTO monitored_domains(domain,added_at) VALUES('second.example',now())",
    )
    .execute(&pool)
    .await
    .unwrap();
    let mut resumed = open_result_events(&router, &viewer, Some(&applied))
        .await
        .into_body()
        .into_data_stream();
    let (event, resumed_id) = read_result_event(&mut resumed).await;
    assert_eq!(event, "revision");
    let delta = summary_since(&router, &viewer, &applied).await;
    assert_eq!(delta["revision"], resumed_id);
    assert_eq!(delta["removed_domains"], json!(["first.example"]));
    assert_eq!(delta["results"][0]["domain"], "second.example");
    drop(resumed);

    sqlx::query("TRUNCATE monitor_latest_results")
        .execute(&pool)
        .await
        .unwrap();
    let mut reset = open_result_events(&router, &viewer, Some(&resumed_id))
        .await
        .into_body()
        .into_data_stream();
    let (event, reset_id) = read_result_event(&mut reset).await;
    assert_eq!(event, "resync");
    let full = summary_since(&router, &viewer, &resumed_id).await;
    assert_eq!(full["mode"], "full");
    assert_eq!(full["revision"], reset_id);

    sqlx::raw_sql(
        "UPDATE users SET auth_revision=auth_revision+1 WHERE username='viewer';
                   INSERT INTO monitored_domains(domain,added_at) VALUES('revoked.example',now())",
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(
        tokio::time::timeout(std::time::Duration::from_secs(5), reset.next())
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(
        open_result_events(&router, &viewer, Some(&reset_id))
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );

    let other = AppState::new(
        pool.clone(),
        state.auth.clone(),
        state.configuration.clone(),
    );
    let mut restarted = open_result_events(&app::router(other), &token, Some(&reset_id))
        .await
        .into_body()
        .into_data_stream();
    let (event, id) = read_result_event(&mut restarted).await;
    assert_eq!(event, "resync");
    assert_ne!(
        id.split_once(':').unwrap().0,
        reset_id.split_once(':').unwrap().0
    );
    drop(restarted);
    state.cancel.cancel();
    watcher.await.unwrap();
    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .unwrap();
}

#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL database"]
async fn dashboard_latency_samples_are_bounded_and_generation_scoped() {
    let (admin, pool, schema, state, token) = isolated().await;
    sqlx::query(
        "INSERT INTO monitored_domains(domain,added_at)
         VALUES ('a.example',now()),('b.example',now()),('empty.example',now())",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO check_history(domain,domain_id,generation,checked_at,http_latency_ms)
         SELECT domain,domain_id,generation,now()-n*interval '1 minute',
                CASE WHEN n=2 THEN NULL ELSE n-1 END
         FROM monitored_domains CROSS JOIN generate_series(1,20) n WHERE domain='a.example'
         UNION ALL
         SELECT domain,domain_id,generation+1,now(),999 FROM monitored_domains
         UNION ALL
         SELECT domain,domain_id,generation,now()-interval '25 hours',777 FROM monitored_domains
         UNION ALL
         SELECT domain,domain_id,generation,now(),88 FROM monitored_domains WHERE domain='b.example'",
    )
    .execute(&pool)
    .await
    .unwrap();
    let router = app::router(state);
    let path = "/monitor/results/summary";
    assert_eq!(get(&router, path, None).await.0, StatusCode::UNAUTHORIZED);
    let (status, data) = get(&router, path, Some(&token)).await;
    assert_eq!(status, StatusCode::OK, "{data}");
    let rows = &data["results"];
    let points = rows[0]["latency_samples"].as_array().unwrap();
    assert_eq!(points.len(), 16);
    assert_eq!(points[0][1].as_f64(), Some(0.0));
    assert!(points[1][1].is_null());
    assert_eq!(points[15][1].as_f64(), Some(15.0));
    assert_eq!(rows[1]["latency_samples"][0][1].as_f64(), Some(88.0));
    assert_eq!(rows[2]["latency_samples"], json!([]));
    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}
