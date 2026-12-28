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
use sqlx::{PgPool, Row, postgres::PgPoolOptions};
use std::{collections::BTreeMap, sync::Arc};
use tower::ServiceExt;
use uuid::Uuid;

async fn request(
    router: &Router,
    method: &str,
    path: &str,
    token: Option<&str>,
) -> (StatusCode, Value) {
    let mut request = Request::builder().method(method).uri(path);
    if let Some(token) = token {
        request = request.header("authorization", format!("Bearer {token}"));
    }
    let response = router
        .clone()
        .oneshot(request.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let body = to_bytes(response.into_body(), 1_048_576).await.unwrap();
    (status, serde_json::from_slice(&body).unwrap())
}
async fn isolated() -> (PgPool, PgPool, String, Router, String, String) {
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
    let schema = format!("alerts_{}", Uuid::new_v4().simple());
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
            issuer: "phase5-test".into(),
            audience: "phase5-ui".into(),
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
    let router = app::router(AppState::new(pool.clone(), auth, configuration));
    (admin, pool, schema, router, admin_token, user_token)
}
#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL database"]
async fn alert_inspection_retry_permissions_hold_redaction_and_atomic_audit() {
    let (admin, pool, schema, router, admin_token, user_token) = isolated().await;
    sqlx::query("INSERT INTO alert_state(domain,last_status,consecutive_failures,alerted_offline) VALUES('down.example','offline',3,true)").execute(&pool).await.unwrap();
    let failed: i32 = sqlx::query_scalar("INSERT INTO alert_outbox(domain,payload,severity,event_type,status,attempts,last_error_code,terminal_reason) VALUES('down.example','private-message-body','critical','offline','failed',8,'PROVIDER_400','permanent') RETURNING id").fetch_one(&pool).await.unwrap();
    let held: i32 = sqlx::query_scalar("INSERT INTO alert_outbox(domain,payload,severity,status,import_hold) VALUES('held.example','held-private-message','info','failed',true) RETURNING id").fetch_one(&pool).await.unwrap();
    for path in ["/alerts/state", "/alerts/outbox"] {
        assert_eq!(
            request(&router, "GET", path, None).await.0,
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            request(&router, "GET", path, Some(&user_token)).await.0,
            StatusCode::OK
        );
    }
    let (_, states) = request(
        &router,
        "GET",
        "/alerts/state?domain=DOWN.EXAMPLE",
        Some(&admin_token),
    )
    .await;
    assert_eq!(states["states"][0]["domain"], "down.example");
    assert_eq!(states["states"][0]["consecutive_failures"], 3);
    assert_eq!(states["states"][0]["offline"], true);
    let (_, outbox) = request(&router, "GET", "/alerts/outbox", Some(&admin_token)).await;
    assert_eq!(outbox["delivery_enabled"], false);
    assert_eq!(outbox["held_import"], 1);
    assert_eq!(outbox["items"].as_array().unwrap().len(), 1);
    assert!(!outbox.to_string().contains("private-message"));
    assert!(!outbox.to_string().contains("held.example"));
    let path = format!("/alerts/outbox/{failed}/retry");
    assert_eq!(
        request(&router, "POST", &path, None).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        request(&router, "POST", &path, Some(&user_token)).await.0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        request(
            &router,
            "POST",
            &format!("/alerts/outbox/{held}/retry"),
            Some(&admin_token)
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        request(
            &router,
            "POST",
            "/alerts/outbox/2147483647/retry",
            Some(&admin_token)
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    let audit_count = || {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM audit_events WHERE action='alert.retry'")
            .fetch_one(&pool)
    };
    assert_eq!(audit_count().await.unwrap(), 0);
    // A failed audit insert must roll back the preceding outbox reset.
    sqlx::query(
        "ALTER TABLE audit_events ADD CONSTRAINT reject_retry CHECK(action <> 'alert.retry')",
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        request(&router, "POST", &path, Some(&admin_token)).await.0,
        StatusCode::SERVICE_UNAVAILABLE
    );
    assert_eq!(
        sqlx::query_scalar::<_, String>("SELECT status FROM alert_outbox WHERE id=$1")
            .bind(failed)
            .fetch_one(&pool)
            .await
            .unwrap(),
        "failed"
    );
    sqlx::query("ALTER TABLE audit_events DROP CONSTRAINT reject_retry")
        .execute(&pool)
        .await
        .unwrap();
    let (status, retried) = request(&router, "POST", &path, Some(&admin_token)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        retried,
        json!({"id":failed,"status":"pending","delivery_enabled":false})
    );
    let row=sqlx::query("SELECT status,attempts,last_error_code,terminal_reason,next_attempt_at<=clock_timestamp() AS due FROM alert_outbox WHERE id=$1").bind(failed).fetch_one(&pool).await.unwrap();
    assert_eq!(row.get::<String, _>("status"), "pending");
    assert_eq!(row.get::<i32, _>("attempts"), 0);
    assert!(row.get::<Option<String>, _>("last_error_code").is_none());
    assert!(row.get::<Option<String>, _>("terminal_reason").is_none());
    assert!(row.get::<bool, _>("due"));
    assert_eq!(audit_count().await.unwrap(), 1);
    let audit = sqlx::query("SELECT actor,object_id FROM audit_events WHERE action='alert.retry'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(audit.get::<String, _>("actor"), "owner");
    assert_eq!(audit.get::<String, _>("object_id"), failed.to_string());
    assert_eq!(
        request(&router, "POST", &path, Some(&admin_token)).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(audit_count().await.unwrap(), 1);
    assert!(
        sqlx::query_scalar::<_, bool>(
            "SELECT import_hold AND status='failed' FROM alert_outbox WHERE id=$1"
        )
        .bind(held)
        .fetch_one(&pool)
        .await
        .unwrap()
    );
    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}

async fn staged_job(
    pool: &PgPool,
    did: Uuid,
    seq: i64,
    minute: i64,
    online: bool,
    latency: f64,
) -> (app_mon_backend::history::JobFence, Value, i64) {
    let job = Uuid::new_v4();
    let owner = Uuid::new_v4();
    let at = chrono::DateTime::parse_from_rfc3339("2026-11-27T00:00:00Z")
        .unwrap()
        .with_timezone(&chrono::Utc)
        + chrono::Duration::minutes(minute);
    let revision: i64 = sqlx::query_scalar("SELECT revision FROM config_state")
        .fetch_one(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO jobs(job_id,job_role,job_type,source_kind,owner_id,owner_name,payload_hash,domain,domain_id,generation,config_revision,timeout_seconds,tls_port,status,lease_owner,lease_token,lease_until,network_not_after,observation_seq,observed_at) VALUES($1,'standalone','monitoring','manual',$2,'owner','fixture','timeline.example',$3,1,$4,20,443,'running',$2,$5,clock_timestamp()+interval '45 seconds',clock_timestamp()+interval '20 seconds',$5,$6)").bind(job).bind(owner).bind(did).bind(revision).bind(seq).bind(at).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO monitor_domain_state(domain_id,generation,last_allocated_seq,active_job_id,active_lease_owner,active_lease_token,active_lease_until) VALUES($1,1,$2,$3,$4,$2,clock_timestamp()+interval '45 seconds') ON CONFLICT(domain_id) DO UPDATE SET last_allocated_seq=$2,active_job_id=$3,active_lease_owner=$4,active_lease_token=$2,active_lease_until=clock_timestamp()+interval '45 seconds'").bind(did).bind(seq).bind(job).bind(owner).execute(pool).await.unwrap();
    let result = json!({"domain":"timeline.example","checked_at":at.to_rfc3339(),"http":{"online":online,"status_code":if online{200}else{503},"latency_ms":latency},"ssl":{"valid":true,"days_remaining":50,"grade":"A"},"evidence":{"total_duration_ms":1.0}});
    (
        app_mon_backend::history::JobFence {
            job_id: job,
            owner,
            token: seq,
        },
        result,
        revision,
    )
}
async fn observed(
    pool: &PgPool,
    did: Uuid,
    seq: i64,
    minute: i64,
    online: bool,
    latency: f64,
) -> Value {
    let (fence, result, revision) = staged_job(pool, did, seq, minute, online, latency).await;
    app_mon_backend::history::commit_job(pool, "timeline.example", did, 1, revision, result, fence)
        .await
        .unwrap()
}
#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL database"]
async fn alert_timeline_mad_sustained_cooldown_debounce_recovery_and_atomic_rollback() {
    let (admin, pool, schema, router, admin_token, user_token) = isolated().await;
    let did:Uuid=sqlx::query_scalar("INSERT INTO monitored_domains(domain,added_at) VALUES('timeline.example',clock_timestamp()) RETURNING domain_id").fetch_one(&pool).await.unwrap();
    sqlx::query("INSERT INTO app_config(key,value) VALUES('alert_failure_threshold','2') ON CONFLICT(key) DO UPDATE SET value='2'")
        .execute(&pool)
        .await
        .unwrap();
    for seq in 1..=5 {
        observed(&pool, did, seq, seq, true, 100.0).await;
    }
    observed(&pool, did, 6, 6, true, 500.0).await;
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM alert_outbox WHERE event_type='latency'"
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        0
    );
    observed(&pool, did, 7, 7, true, 500.0).await;
    observed(&pool, did, 8, 8, true, 500.0).await;
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM alert_outbox WHERE event_type='latency'"
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        1
    );
    sqlx::query(
        "INSERT INTO monitor_lifecycle_events(domain_id,generation,effective_at,is_active,in_use,retired,interval_seconds,actor)
         VALUES($1,1,'2026-11-27T00:00:00Z',true,true,false,60,'fixture')",
    ).bind(did).execute(&pool).await.unwrap();
    let (status, trend) = request(
        &router,
        "GET",
        "/timeseries/timeline.example/latency?start=2026-11-27T00:00:00Z&end=2026-11-27T00:09:00Z",
        Some(&user_token),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(trend["anomaly_evaluated_count"], 3);
    assert_eq!(trend["spike_count"], 3);
    assert_eq!(trend["anomaly_points"][0]["median_ms"], 100.0);
    assert_eq!(trend["anomaly_points"][0]["mad_ms"], 0.0);
    assert_eq!(trend["anomaly_points"][0]["threshold_ms"], 300.0);
    observed(&pool, did, 9, 9, false, 0.0).await;
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM monitor_incidents")
            .fetch_one(&pool)
            .await
            .unwrap(),
        0
    );
    observed(&pool, did, 10, 10, false, 0.0).await;
    observed(&pool, did, 11, 11, false, 0.0).await;
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM monitor_incidents WHERE NOT resolved")
            .fetch_one(&pool)
            .await
            .unwrap(),
        1
    );
    observed(&pool, did, 12, 12, true, 5000.0).await;
    observed(&pool, did, 13, 13, true, 5000.0).await;
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM monitor_incidents WHERE NOT resolved")
            .fetch_one(&pool)
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM alert_outbox WHERE event_type='recovery'"
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        1
    );
    assert_eq!(
        sqlx::query_scalar::<_, i32>(
            "SELECT consecutive_anomalies FROM alert_state WHERE domain='timeline.example'"
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        0
    );
    observed(&pool, did, 14, 14, false, 0.0).await;
    let (fence, result, revision) = staged_job(&pool, did, 15, 15, false, 0.0).await;
    let before: i64 = sqlx::query_scalar("SELECT count(*) FROM check_history")
        .fetch_one(&pool)
        .await
        .unwrap();
    sqlx::query("ALTER TABLE alert_outbox ADD CONSTRAINT deny_offline CHECK(event_type <> 'offline') NOT VALID").execute(&pool).await.unwrap();
    assert!(
        app_mon_backend::history::commit_job(
            &pool,
            "timeline.example",
            did,
            1,
            revision,
            result.clone(),
            fence
        )
        .await
        .is_err()
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM check_history")
            .fetch_one(&pool)
            .await
            .unwrap(),
        before
    );
    assert_eq!(
        sqlx::query_scalar::<_, String>("SELECT status FROM jobs WHERE job_id=$1")
            .bind(fence.job_id)
            .fetch_one(&pool)
            .await
            .unwrap(),
        "running"
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM monitor_incidents")
            .fetch_one(&pool)
            .await
            .unwrap(),
        1
    );
    sqlx::query("ALTER TABLE alert_outbox DROP CONSTRAINT deny_offline")
        .execute(&pool)
        .await
        .unwrap();
    let committed = app_mon_backend::history::commit_job(
        &pool,
        "timeline.example",
        did,
        1,
        revision,
        result.clone(),
        fence,
    )
    .await
    .unwrap();
    let replayed = app_mon_backend::history::commit_job(
        &pool,
        "timeline.example",
        did,
        1,
        revision,
        result,
        fence,
    )
    .await
    .unwrap();
    assert_eq!(committed, replayed);
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM check_history")
            .fetch_one(&pool)
            .await
            .unwrap(),
        before + 1
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM monitor_incidents")
            .fetch_one(&pool)
            .await
            .unwrap(),
        2
    );
    let before_mute: i64 = sqlx::query_scalar("SELECT count(*) FROM alert_outbox")
        .fetch_one(&pool)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE alert_state SET muted_until='2026-11-27T01:00:00Z' WHERE domain='timeline.example'",
    )
    .execute(&pool)
    .await
    .unwrap();
    observed(&pool, did, 16, 16, true, 100.0).await;
    observed(&pool, did, 17, 17, false, 0.0).await;
    observed(&pool, did, 18, 18, false, 0.0).await;
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM alert_outbox")
            .fetch_one(&pool)
            .await
            .unwrap(),
        before_mute
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM monitor_incidents WHERE NOT resolved")
            .fetch_one(&pool)
            .await
            .unwrap(),
        1
    );
    sqlx::query("UPDATE alert_state SET muted_until=NULL WHERE domain='timeline.example'")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO app_config(key,value) VALUES('flap_threshold','2'),('flap_alert_enabled','true') ON CONFLICT(key) DO UPDATE SET value=EXCLUDED.value").execute(&pool).await.unwrap();
    observed(&pool, did, 19, 19, true, 100.0).await;
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM alert_outbox WHERE event_type='flapping'"
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        1
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM alert_outbox WHERE event_type='recovery'"
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        1
    );
    observed(&pool, did, 20, 20, false, 0.0).await;
    observed(&pool, did, 21, 21, false, 0.0).await;
    let events_before_reset: i64 = sqlx::query_scalar("SELECT count(*) FROM alert_outbox")
        .fetch_one(&pool)
        .await
        .unwrap();
    let incidents_before_reset: i64 = sqlx::query_scalar("SELECT count(*) FROM monitor_incidents")
        .fetch_one(&pool)
        .await
        .unwrap();
    let reset_path = "/alerts/state/timeline.example";
    assert_eq!(
        request(&router, "DELETE", reset_path, None).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        request(&router, "DELETE", reset_path, Some(&user_token))
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    let (status, reset) = request(&router, "DELETE", reset_path, Some(&admin_token)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(reset, json!({"reset":"timeline.example"}));
    let reset_state=sqlx::query("SELECT alerted_offline,is_flapping,consecutive_failures,consecutive_anomalies FROM alert_state WHERE domain='timeline.example'").fetch_one(&pool).await.unwrap();
    assert!(reset_state.get::<bool, _>("alerted_offline"));
    assert!(!reset_state.get::<bool, _>("is_flapping"));
    assert_eq!(reset_state.get::<i32, _>("consecutive_failures"), 0);
    assert_eq!(reset_state.get::<i32, _>("consecutive_anomalies"), 0);
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM alert_outbox")
            .fetch_one(&pool)
            .await
            .unwrap(),
        events_before_reset
    );
    assert_eq!(sqlx::query_scalar::<_,i64>("SELECT count(*) FROM audit_events WHERE action='alert.reset' AND actor='owner' AND object_id='timeline.example'").fetch_one(&pool).await.unwrap(),1);
    observed(&pool, did, 22, 22, false, 0.0).await;
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM monitor_incidents")
            .fetch_one(&pool)
            .await
            .unwrap(),
        incidents_before_reset
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM monitor_incidents WHERE NOT resolved")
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

async fn command_request(
    router: &Router,
    path: &str,
    token: Option<&str>,
    secret: Option<&str>,
    key: Option<&str>,
    body: Value,
) -> (StatusCode, Value) {
    let mut builder = Request::builder()
        .method("POST")
        .uri(path)
        .header("content-type", "application/json");
    if let Some(token) = token {
        builder = builder.header("authorization", format!("Bearer {token}"));
    }
    if let Some(secret) = secret {
        builder = builder.header("x-telegram-bot-api-secret-token", secret);
    }
    if let Some(key) = key {
        builder = builder.header("idempotency-key", key);
    }
    let response = router
        .clone()
        .oneshot(builder.body(Body::from(body.to_string())).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 1048576).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}
#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL database"]
async fn durable_alert_commands_webhook_auth_roles_replay_and_atomic_admission() {
    let (admin, pool, schema, router, admin_token, user_token) = isolated().await;
    for path in ["/alerts/test", "/alerts/ssl-digest/trigger"] {
        assert_eq!(
            command_request(&router, path, None, None, None, json!({}))
                .await
                .0,
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            command_request(&router, path, Some(&user_token), None, None, json!({}))
                .await
                .0,
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            command_request(
                &router,
                path,
                Some(&admin_token),
                None,
                None,
                json!({"token":"inline-secret"})
            )
            .await
            .0,
            StatusCode::UNPROCESSABLE_ENTITY
        );
        let (status, accepted) = command_request(
            &router,
            path,
            Some(&admin_token),
            None,
            Some("same-command"),
            json!({}),
        )
        .await;
        assert_eq!(status, StatusCode::ACCEPTED);
        assert_eq!(accepted["status"], "pending");
        let (_, repeated) = command_request(
            &router,
            path,
            Some(&admin_token),
            None,
            Some("same-command"),
            json!({}),
        )
        .await;
        assert_eq!(accepted["job_id"], repeated["job_id"]);
        let id = Uuid::parse_str(accepted["job_id"].as_str().unwrap()).unwrap();
        let payload: Value = sqlx::query_scalar("SELECT payload FROM alert_jobs WHERE id=$1")
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(
            payload,
            json!({"credential_reference":"configured_telegram"})
        );
    }
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM alert_jobs")
            .fetch_one(&pool)
            .await
            .unwrap(),
        2
    );
    let webhook = "/alerts/telegram-webhook";
    let update = |id: i64, user: i64, text: &str| json!({"update_id":id,"message":{"chat":{"id":-123},"from":{"id":user},"text":text}});
    assert_eq!(
        command_request(
            &router,
            webhook,
            None,
            None,
            None,
            update(1, 456, "/status")
        )
        .await
        .0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        command_request(
            &router,
            webhook,
            None,
            Some("webhook-secret"),
            None,
            update(1, 456, "/status")
        )
        .await
        .0,
        StatusCode::SERVICE_UNAVAILABLE
    );
    let config = ConfigurationService::new([23; 32], "test-key".into()).unwrap();
    let encrypted = config
        .encrypt_secret("telegram_webhook_secret", "webhook-secret")
        .unwrap();
    for (key,value) in [("telegram_webhook_secret",encrypted),("telegram_alerts_enabled","true".into()),("telegram_command_allowlist",json!([{"chat_id":"-123","user_id":"456","role":"user"},{"chat_id":"-123","user_id":"789","role":"admin"}]).to_string())]{
        sqlx::query("INSERT INTO app_config(key,value) VALUES($1,$2) ON CONFLICT(key) DO UPDATE SET value=EXCLUDED.value").bind(key).bind(value).execute(&pool).await.unwrap();
    }
    assert_eq!(
        command_request(
            &router,
            webhook,
            None,
            Some("incorrect"),
            None,
            update(1, 456, "/status")
        )
        .await
        .0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        command_request(
            &router,
            webhook,
            None,
            Some("webhook-secret"),
            None,
            update(1, 999, "/status")
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        command_request(
            &router,
            webhook,
            None,
            Some("webhook-secret"),
            None,
            update(1, 456, "/pause example.com")
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM alert_jobs")
            .fetch_one(&pool)
            .await
            .unwrap(),
        2
    );
    let (status, accepted) = command_request(
        &router,
        webhook,
        None,
        Some("webhook-secret"),
        None,
        update(1, 456, "/status"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(accepted["ok"], true);
    let (_, repeated) = command_request(
        &router,
        webhook,
        None,
        Some("webhook-secret"),
        None,
        update(1, 456, "/status"),
    )
    .await;
    assert_eq!(accepted["job_id"], repeated["job_id"]);
    assert_eq!(
        command_request(
            &router,
            webhook,
            None,
            Some("webhook-secret"),
            None,
            update(1, 456, "/help")
        )
        .await
        .0,
        StatusCode::CONFLICT
    );
    let (status, _) = command_request(
        &router,
        webhook,
        None,
        Some("webhook-secret"),
        None,
        update(2, 789, "/pause EXAMPLE.COM"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let payload: Value = sqlx::query_scalar(
        "SELECT payload FROM alert_jobs WHERE idempotency_key='telegram:update:2'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(payload["domain"], "example.com");
    assert_eq!(payload["role"], "admin");
    assert_eq!(
        command_request(
            &router,
            webhook,
            None,
            Some("webhook-secret"),
            None,
            update(3, 789, "/unknown")
        )
        .await
        .1,
        json!({"ok":true,"ignored":true})
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM alert_jobs")
            .fetch_one(&pool)
            .await
            .unwrap(),
        4
    );
    assert_eq!(sqlx::query_scalar::<_,i64>("SELECT count(*) FROM alert_jobs WHERE payload::text LIKE '%webhook-secret%' OR payload::text LIKE '%inline-secret%'").fetch_one(&pool).await.unwrap(),0);
    sqlx::query("ALTER TABLE audit_events ADD CONSTRAINT reject_command CHECK(action<>'alert.command.accept') NOT VALID").execute(&pool).await.unwrap();
    assert_eq!(
        command_request(
            &router,
            webhook,
            None,
            Some("webhook-secret"),
            None,
            update(4, 456, "/help")
        )
        .await
        .0,
        StatusCode::SERVICE_UNAVAILABLE
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM alert_jobs WHERE idempotency_key='telegram:update:4'"
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        0
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM audit_events WHERE action='alert.job.submit'"
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        2
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM audit_events WHERE action='alert.command.accept'"
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        2
    );
    sqlx::query("ALTER TABLE audit_events DROP CONSTRAINT reject_command")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        command_request(
            &router,
            webhook,
            None,
            Some("webhook-secret"),
            None,
            json!({"padding":"x".repeat(65536)})
        )
        .await
        .0,
        StatusCode::PAYLOAD_TOO_LARGE
    );
    for _ in 0..96 {
        sqlx::query("INSERT INTO alert_jobs(id,owner_id,kind,status,payload) VALUES($1,$2,'test','pending','{}')").bind(Uuid::new_v4()).bind(Uuid::nil()).execute(&pool).await.unwrap();
    }
    assert_eq!(
        command_request(
            &router,
            "/alerts/test",
            Some(&admin_token),
            None,
            Some("new-at-capacity"),
            json!({})
        )
        .await
        .0,
        StatusCode::TOO_MANY_REQUESTS
    );
    assert_eq!(
        command_request(
            &router,
            "/alerts/test",
            Some(&admin_token),
            None,
            Some("same-command"),
            json!({})
        )
        .await
        .0,
        StatusCode::ACCEPTED
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM alert_jobs")
            .fetch_one(&pool)
            .await
            .unwrap(),
        100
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
async fn domain_thresholds_drive_latency_and_failure_confirmation() {
    let (admin, pool, schema, _, _, _) = isolated().await;
    let did: Uuid = sqlx::query_scalar(
        "INSERT INTO monitored_domains(domain,added_at,latency_threshold_ms,failure_confirmations_override,criticality)
         VALUES('timeline.example',clock_timestamp(),250,3,'high') RETURNING domain_id",
    ).fetch_one(&pool).await.unwrap();
    let below = observed(&pool, did, 1, 1, true, 249.0).await;
    assert_eq!(below["http"]["latency_threshold_exceeded"], false);
    let threshold = observed(&pool, did, 2, 2, true, 250.0).await;
    assert_eq!(threshold["http"]["latency_threshold_ms"], 250);
    assert_eq!(threshold["http"]["latency_threshold_exceeded"], true);
    assert_eq!(threshold["http"]["online"], true);
    observed(&pool, did, 3, 3, true, 250.0).await;
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM alert_outbox WHERE event_type='latency'"
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        1
    );
    for seq in 4..=5 {
        observed(&pool, did, seq, seq, false, 0.0).await;
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM monitor_incidents")
                .fetch_one(&pool)
                .await
                .unwrap(),
            0
        );
    }
    observed(&pool, did, 6, 6, false, 0.0).await;
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM monitor_incidents WHERE NOT resolved")
            .fetch_one(&pool)
            .await
            .unwrap(),
        1
    );
    let severity: (String, String) = sqlx::query_as(
        "SELECT (SELECT severity FROM monitor_incidents),
                (SELECT severity FROM alert_outbox WHERE event_type='offline')",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(severity, ("high".into(), "high".into()));
    observed(&pool, did, 7, 7, true, 50.0).await;
    assert_eq!(
        sqlx::query_scalar::<_, String>(
            "SELECT severity FROM alert_outbox WHERE event_type='recovery'"
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        "info"
    );

    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM monitor_incidents WHERE NOT resolved")
            .fetch_one(&pool)
            .await
            .unwrap(),
        0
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
async fn dns_history_tracks_distinct_observations_without_exposing_address_sets() {
    let (admin, pool, schema, router, admin_token, user_token) = isolated().await;
    let did: Uuid = sqlx::query_scalar(
        "INSERT INTO monitored_domains(domain,added_at) VALUES('timeline.example',clock_timestamp()) RETURNING domain_id",
    ).fetch_one(&pool).await.unwrap();
    let mut observed_times = BTreeMap::new();
    for (offset, (addresses, expected)) in [
        (json!(["8.8.8.8", "9.9.9.9"]), Some("baseline")),
        (json!(["9.9.9.9", "8.8.8.8"]), Some("unchanged")),
        (json!(["9.9.9.9", "1.1.1.1"]), Some("rotation")),
        (json!(["208.67.222.222"]), Some("pending")),
        (Value::Null, None),
        (json!(["208.67.222.222"]), Some("changed")),
    ]
    .into_iter()
    .enumerate()
    {
        let seq = i64::try_from(offset + 1).unwrap();
        let (fence, mut result, revision) = staged_job(&pool, did, seq, seq, true, 100.0).await;
        result["_dns_addresses"] = addresses;
        let committed = app_mon_backend::history::commit_job(
            &pool,
            "timeline.example",
            did,
            1,
            revision,
            result,
            fence,
        )
        .await
        .unwrap();
        assert_eq!(
            committed["dns_comparison"]["a"]["status"].as_str(),
            expected
        );
        observed_times.insert(
            seq,
            committed["checked_at"]
                .as_str()
                .unwrap()
                .parse::<chrono::DateTime<chrono::Utc>>()
                .unwrap(),
        );
        assert!(committed.get("_dns_addresses").is_none());
        let persisted: Value =
            sqlx::query_scalar("SELECT result_json FROM check_history WHERE job_id=$1")
                .bind(fence.job_id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert!(!persisted.to_string().contains("208.67.222.222"));
    }
    let changes = sqlx::query_as::<_, (i64, chrono::DateTime<chrono::Utc>, Value, Option<Value>)>(
        "SELECT observation_seq,observed_at,addresses,previous_addresses
         FROM monitor_dns_history WHERE domain_id=$1 AND generation=1 ORDER BY observation_seq",
    )
    .bind(did)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        changes,
        vec![
            (1, observed_times[&1], json!(["8.8.8.8", "9.9.9.9"]), None),
            (
                3,
                observed_times[&3],
                json!(["1.1.1.1", "9.9.9.9"]),
                Some(json!(["8.8.8.8", "9.9.9.9"]))
            ),
            (
                4,
                observed_times[&4],
                json!(["208.67.222.222"]),
                Some(json!(["1.1.1.1", "9.9.9.9"]))
            ),
        ]
    );
    let working: Value = sqlx::query_scalar(
        "SELECT dns_comparison_state FROM monitor_domain_state WHERE domain_id=$1",
    )
    .bind(did)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(working["a"]["baseline"], json!(["208.67.222.222"]));
    assert!(working["a"]["candidate"].is_null());
    // Share the DNS event's timestamp to exercise cursor tie-breaking across sources.
    sqlx::query(
        "INSERT INTO audit_events(actor,action,object_id,created_at,details)
         VALUES('fixture','domain.update','timeline.example',$1,$2)",
    )
    .bind(observed_times[&4])
    .bind(json!({"revision":2,"config_changes":[
        {"field":"criticality","before":"normal","after":"critical"},
        {"field":"required_http_keyword","before":"private-before","after":"private-after"}
    ]}))
    .execute(&pool)
    .await
    .unwrap();
    let path = "/monitor/results/timeline.example/timeline";
    let (status, user) = request(&router, "GET", path, Some(&user_token)).await;
    assert_eq!(status, StatusCode::OK, "{user}");
    assert_eq!(user["events"].as_array().unwrap().len(), 2);
    assert_eq!(user["events"][0]["kind"], "dns");
    assert_eq!(
        user["events"][0]["changes"][0]["before"],
        json!(["1.1.1.1", "9.9.9.9"])
    );
    assert_eq!(
        user["events"][0]["changes"][0]["after"],
        json!(["208.67.222.222"])
    );

    let first_url = format!("{path}?limit=1");
    let (status, first) = request(&router, "GET", &first_url, Some(&admin_token)).await;
    assert_eq!(status, StatusCode::OK, "{first}");
    assert_eq!(first["events"][0]["id"], user["events"][0]["id"]);
    let query = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("before", first["next_cursor"].as_str().unwrap())
        .finish();
    let (status, tail) = request(
        &router,
        "GET",
        &format!("{path}?{query}"),
        Some(&admin_token),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{tail}");
    assert_eq!(tail["events"].as_array().unwrap().len(), 2);
    assert_eq!(tail["events"][0]["kind"], "config");
    assert_eq!(
        tail["events"][0]["changes"][0],
        json!({"field":"criticality","before":"normal","after":"critical"})
    );
    assert_eq!(
        tail["events"][0]["changes"][1],
        json!({"field":"required_http_keyword","redacted":true})
    );
    assert!(!tail.to_string().contains("private-before"));
    assert_eq!(tail["events"][1]["kind"], "dns");
    assert!(tail["next_cursor"].is_null());
    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}

#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL database"]
async fn ssl_inventory_change_survives_unchanged_unverified_and_alternate_port_checks() {
    let (admin, pool, schema, router, _, user_token) = isolated().await;
    let did: Uuid = sqlx::query_scalar(
        "INSERT INTO monitored_domains(domain,added_at) VALUES('timeline.example',clock_timestamp()) RETURNING domain_id",
    ).fetch_one(&pool).await.unwrap();
    let mut last_change = Value::Null;
    let flags = |event: &Value| {
        let mut event = event.clone();
        if let Some(event) = event.as_object_mut() {
            event.remove("before");
            event.remove("after");
        }
        event
    };
    for (offset, (identity, issuer, expiry, verified, port, expected)) in [
        ("a", "1", "00:00", true, 443, None),
        ("b", "1", "00:00", true, 443, Some((true, false, false))),
        ("x", "2", "12:00", false, 443, None),
        ("b", "1", "00:00", true, 443, None),
        ("x", "2", "12:00", true, 8443, None),
        ("c", "2", "00:00", true, 443, Some((true, true, false))),
        ("d", "2", "12:00", true, 443, Some((true, false, true))),
        ("d", "2", "12:00", true, 443, None),
    ]
    .into_iter()
    .enumerate()
    {
        let seq = i64::try_from(offset + 1).unwrap();
        let (fence, mut result, revision) = staged_job(&pool, did, seq, seq, true, 100.0).await;
        if port != 443 {
            sqlx::query("UPDATE jobs SET tls_port=$2 WHERE job_id=$1")
                .bind(fence.job_id)
                .bind(port)
                .execute(&pool)
                .await
                .unwrap();
        }
        result["ssl"]["verified"] = json!(verified);
        result["ssl"]["fingerprint_sha256"] = json!(identity.repeat(64));
        result["ssl"]["issuer_fingerprint_sha256"] = json!(issuer.repeat(64));
        result["ssl"]["not_before"] = json!("2026-11-01T11:00:00Z");
        result["ssl"]["not_after"] = json!(format!("2027-01-01T{expiry}:00Z"));
        let result = app_mon_backend::history::commit_job(
            &pool,
            "timeline.example",
            did,
            1,
            revision,
            result,
            fence,
        )
        .await
        .unwrap();
        if let Some((identity, issuer, validity)) = expected {
            last_change = json!({
                "observed_at": result["checked_at"],
                "identity": identity,
                "issuer": issuer,
                "validity": validity,
            });
        }
        assert_eq!(flags(&result["ssl_certificate_change"]), last_change);
    }
    type SslRenewalRow = (
        i64,
        String,
        String,
        chrono::DateTime<chrono::Utc>,
        chrono::DateTime<chrono::Utc>,
    );
    let history: Vec<SslRenewalRow> = sqlx::query_as(
        "SELECT observation_seq,previous_fingerprint,fingerprint,previous_not_after,not_after
             FROM monitor_ssl_renewals WHERE domain_id=$1 ORDER BY observation_seq",
    )
    .bind(did)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        history,
        vec![(
            7,
            "c".repeat(64),
            "d".repeat(64),
            "2027-01-01T00:00:00Z".parse().unwrap(),
            "2027-01-01T12:00:00Z".parse().unwrap(),
        )]
    );
    let latest: Value =
        sqlx::query_scalar("SELECT result_json FROM monitor_latest_results WHERE domain_id=$1")
            .bind(did)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(flags(&latest["ssl_certificate_change"]), last_change);
    let (status, summary) = request(
        &router,
        "GET",
        "/monitor/results/summary",
        Some(&user_token),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        flags(&summary["results"][0]["ssl_certificate_change"]),
        last_change
    );
    let (status, timeline) = request(
        &router,
        "GET",
        "/monitor/results/timeline.example/timeline",
        Some(&user_token),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{timeline}");
    let events = timeline["events"].as_array().unwrap();
    assert_eq!(events.len(), 3);
    assert_eq!(events[0]["kind"], "renewal");
    assert_eq!(events[0]["changes"][0]["before"], "c".repeat(64));
    assert_eq!(events[0]["changes"][0]["after"], "d".repeat(64));
    assert_eq!(events[1]["importance"], "high");
    assert_eq!(events[1]["changes"][0]["before"], "b".repeat(64));
    assert_eq!(events[1]["changes"][0]["after"], "c".repeat(64));
    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}

#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL database"]
async fn redirect_change_persists_safe_values_and_skips_unfinished_chains() {
    let (admin, pool, schema, router, _, user_token) = isolated().await;
    let did: Uuid = sqlx::query_scalar(
        "INSERT INTO monitored_domains(domain,added_at) VALUES('timeline.example',clock_timestamp()) RETURNING domain_id",
    ).fetch_one(&pool).await.unwrap();
    let first = "https://timeline.example/";
    let other = "https://next.example/";
    let mut last_change = Value::Null;
    for (offset, (destination, expected)) in [
        (Some((first, "a", false)), None),
        (
            Some((first, "b", true)),
            Some(("added", first, first, true)),
        ),
        (Some((first, "b", true)), None),
        (None, None),
        (
            Some((first, "c", true)),
            Some(("destination_changed", first, first, true)),
        ),
        (
            Some((other, "c", true)),
            Some(("destination_changed", first, other, false)),
        ),
        (
            Some((first, "a", false)),
            Some(("removed", other, first, true)),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let seq = i64::try_from(offset + 1).unwrap();
        let (fence, mut result, revision) = staged_job(&pool, did, seq, seq, true, 100.0).await;
        if let Some((origin, path, redirected)) = destination {
            result["_redirect_destination"] = json!({
                "origin":origin, "path_sha256":path.repeat(64), "redirected":redirected
            });
        }
        let result = app_mon_backend::history::commit_job(
            &pool,
            "timeline.example",
            did,
            1,
            revision,
            result,
            fence,
        )
        .await
        .unwrap();
        if let Some((kind, before, current, path_changed)) = expected {
            last_change = json!({
                "kind": kind, "observed_at": result["checked_at"],
                "previous_origin": before, "current_origin": current,
                "path_changed": path_changed,
            });
        }
        assert_eq!(result["redirect_change"], last_change);
        assert!(result.get("_redirect_destination").is_none());
        let persisted: Value =
            sqlx::query_scalar("SELECT result_json FROM check_history WHERE job_id=$1")
                .bind(fence.job_id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert!(!persisted.to_string().contains("path_sha256"));
    }
    let (status, detail) = request(
        &router,
        "GET",
        "/monitor/results/timeline.example",
        Some(&user_token),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(detail["redirect_change"], last_change);
    let (status, timeline) = request(
        &router,
        "GET",
        "/monitor/results/timeline.example/timeline",
        Some(&user_token),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{timeline}");
    assert_eq!(timeline["events"].as_array().unwrap().len(), 4);
    assert_eq!(timeline["events"][0]["importance"], "high");
    assert_eq!(
        timeline["events"][0]["changes"][0],
        json!({"field":"origin","before":other,"after":first})
    );
    assert_eq!(
        timeline["events"][2]["changes"][1],
        json!({"field":"path","redacted":true})
    );
    assert!(!timeline.to_string().contains("path_sha256"));
    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}

#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL database"]
async fn title_comparison_is_persisted_without_raw_title_or_fingerprint() {
    let (admin, pool, schema, router, _, user_token) = isolated().await;
    let did: Uuid = sqlx::query_scalar(
        "INSERT INTO monitored_domains(domain,added_at,http_title_tracking)
         VALUES('timeline.example',clock_timestamp(),'[]') RETURNING domain_id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    for (seq, fingerprint, expected) in [
        (1, Some("a"), "baseline"),
        (2, Some("a"), "unchanged"),
        (3, None, "incomplete"),
        (4, Some("b"), "changed"),
    ] {
        let (fence, mut result, revision) = staged_job(&pool, did, seq, seq, true, 100.0).await;
        if let Some(fingerprint) = fingerprint {
            result["_title_fingerprint"] = json!(fingerprint.repeat(64));
        } else {
            result["http"]["title_comparison"] = json!({"status":"incomplete"});
        }
        let result = app_mon_backend::history::commit_job(
            &pool,
            "timeline.example",
            did,
            1,
            revision,
            result,
            fence,
        )
        .await
        .unwrap();
        assert_eq!(result["http"]["title_comparison"]["status"], expected);
        assert_eq!(result["http"]["online"], true);
        assert!(result.get("_title_fingerprint").is_none());
        if expected == "changed" {
            assert_eq!(
                result["http"]["title_comparison"]["last_changed_at"],
                result["checked_at"]
            );
        }
    }
    let (status, latest) = request(
        &router,
        "GET",
        "/monitor/results/timeline.example",
        Some(&user_token),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{latest}");
    assert_eq!(latest["http"]["title_comparison"]["status"], "changed");
    let (status, history) = request(
        &router,
        "GET",
        "/history?domain=timeline.example",
        Some(&user_token),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{history}");
    assert_eq!(
        history["results"][0]["http"]["title_comparison"]["status"],
        "changed"
    );
    assert!(!history.to_string().contains("_title_fingerprint"));
    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}

#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL database"]
async fn response_size_comparison_ignores_partial_and_preserves_http_status() {
    let (admin, pool, schema, router, _, user_token) = isolated().await;
    let did: Uuid = sqlx::query_scalar(
        "INSERT INTO monitored_domains(domain,added_at)
         VALUES('timeline.example',clock_timestamp()) RETURNING domain_id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    for (seq, bytes, truncated, online, expected) in [
        (1, Some(1024), false, true, Some("warming_up")),
        (2, Some(1024), false, true, Some("warming_up")),
        (3, Some(1024), false, true, Some("warming_up")),
        (4, None, true, true, None),
        (5, Some(1536), false, true, Some("increased")),
        (6, Some(256), false, true, Some("decreased")),
        (7, Some(4000), false, false, None),
    ] {
        let (fence, mut result, revision) = staged_job(&pool, did, seq, seq, online, 100.0).await;
        result["http"]["response_size_actual_bytes"] = json!(bytes);
        result["http"]["response_size_bytes"] = json!(bytes.unwrap_or(8000));
        result["evidence"]["body_truncated"] = json!(truncated);
        let result = app_mon_backend::history::commit_job(
            &pool,
            "timeline.example",
            did,
            1,
            revision,
            result,
            fence,
        )
        .await
        .unwrap();
        assert_eq!(
            result["http"]["response_size_comparison"]["status"].as_str(),
            expected
        );
        assert_eq!(result["http"]["online"], online);
        if matches!(seq, 5 | 6) {
            assert_eq!(
                result["http"]["response_size_comparison"]["baseline_bytes"],
                1024
            );
        }
    }
    let state: Value = sqlx::query_scalar(
        "SELECT response_size_baseline FROM monitor_domain_state WHERE domain_id=$1",
    )
    .bind(did)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(state["samples"], json!([1024, 1024, 1024, 1536, 256]));
    let (status, history) = request(
        &router,
        "GET",
        "/history?domain=timeline.example",
        Some(&user_token),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{history}");
    assert!(
        history["results"][0]["http"]
            .get("response_size_comparison")
            .is_none()
    );
    assert_eq!(
        history["results"][1]["http"]["response_size_comparison"]["delta_bytes"],
        -768
    );
    assert_eq!(
        history["results"][2]["http"]["response_size_comparison"]["delta_bytes"],
        512
    );
    assert!(
        history["results"][3]["http"]
            .get("response_size_comparison")
            .is_none()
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
async fn content_elements_keep_independent_baselines_and_hide_fingerprints() {
    let (admin, pool, schema, router, _, user_token) = isolated().await;
    let did: Uuid = sqlx::query_scalar(
        "INSERT INTO monitored_domains(domain,added_at,stable_html_selectors)
         VALUES('timeline.example',clock_timestamp(),'[\"#notice\",\"#status\"]') RETURNING domain_id",
    ).fetch_one(&pool).await.unwrap();
    for (seq, first, second, expected) in [
        (1, Some("a"), Some("b"), ["baseline", "baseline"]),
        (2, Some("a"), None, ["unchanged", "missing"]),
        (3, Some("c"), Some("b"), ["changed", "unchanged"]),
    ] {
        let (fence, mut result, revision) = staged_job(&pool, did, seq, seq, true, 100.0).await;
        let observed = |selector, value: Option<&str>| {
            json!({
                "selector":selector, "status":if value.is_some() {"observed"} else {"missing"}
            })
        };
        result["http"]["content_elements"] =
            json!([observed("#notice", first), observed("#status", second)]);
        result["_html_element_fingerprints"] =
            json!([first.map(|s| s.repeat(64)), second.map(|s| s.repeat(64))]);
        let result = app_mon_backend::history::commit_job(
            &pool,
            "timeline.example",
            did,
            1,
            revision,
            result,
            fence,
        )
        .await
        .unwrap();
        for (element, expected) in result["http"]["content_elements"]
            .as_array()
            .unwrap()
            .iter()
            .zip(expected)
        {
            assert_eq!(element["status"], expected);
        }
        assert_eq!(result["http"]["online"], true);
        assert!(result.get("_html_element_fingerprints").is_none());
    }
    let (status, history) = request(
        &router,
        "GET",
        "/history?domain=timeline.example",
        Some(&user_token),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{history}");
    assert_eq!(
        history["results"][0]["http"]["content_elements"][0]["status"],
        "changed"
    );
    assert_eq!(
        history["results"][0]["http"]["content_elements"][0]["last_changed_at"],
        history["results"][0]["checked_at"]
    );
    assert!(!history.to_string().contains(&"c".repeat(64)));
    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}

#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL database"]
async fn safe_http_header_changes_are_recorded_once_in_the_domain_timeline() {
    let (admin, pool, schema, router, _, user_token) = isolated().await;
    let did: Uuid = sqlx::query_scalar(
        "INSERT INTO monitored_domains(domain,added_at)
         VALUES('timeline.example',clock_timestamp()) RETURNING domain_id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let expected = json!([
        {"field":"content-security-policy","redacted":true},
        {"field":"strict-transport-security","before":"max-age=60","after":"max-age=120"},
        {"field":"x-frame-options","before":"deny","after":null}
    ]);
    let mut changed_at = Value::Null;
    for seq in 1..=3 {
        let (fence, mut result, revision) = staged_job(&pool, did, seq, seq, true, 100.0).await;
        result["_http_headers"] = if seq == 1 {
            json!({
                "content-security-policy":{"digest":"a".repeat(64),"display":"present"},
                "strict-transport-security":{"digest":"b".repeat(64),"display":"max-age=60"},
                "x-frame-options":{"digest":"c".repeat(64),"display":"deny"}
            })
        } else {
            json!({
                "content-security-policy":{"digest":"d".repeat(64),"display":"present"},
                "strict-transport-security":{"digest":"e".repeat(64),"display":"max-age=120"},
                "x-frame-options":null
            })
        };
        let result = app_mon_backend::history::commit_job(
            &pool,
            "timeline.example",
            did,
            1,
            revision,
            result,
            fence,
        )
        .await
        .unwrap();
        assert!(result.get("_http_headers").is_none());
        assert_eq!(result["http"]["online"], true);
        if seq == 1 {
            assert!(result.get("http_header_change").is_none());
        } else {
            if seq == 2 {
                changed_at = result["checked_at"].clone();
            }
            assert_eq!(result["http_header_change"]["observed_at"], changed_at);
            assert_eq!(result["http_header_change"]["changes"], expected);
        }
    }
    let (status, timeline) = request(
        &router,
        "GET",
        "/monitor/results/timeline.example/timeline",
        Some(&user_token),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{timeline}");
    let events = timeline["events"].as_array().unwrap();
    assert_eq!(events.len(), 1, "{timeline}");
    assert_eq!(events[0]["kind"], "http_headers");
    assert_eq!(events[0]["observed_at"], changed_at);
    assert_eq!(events[0]["changes"], expected);
    assert!(!timeline.to_string().contains(&"d".repeat(64)));
    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}

#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL database"]
async fn confirmed_incident_keeps_first_failure_evidence_and_every_observation() {
    let (admin, pool, schema, router, admin_token, user_token) = isolated().await;
    let did: Uuid = sqlx::query_scalar(
        "INSERT INTO monitored_domains(domain,added_at,monitoring_profile)
         VALUES('timeline.example',clock_timestamp(),'api') RETURNING domain_id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    observed(&pool, did, 1, 1, false, 1.0).await;
    observed(&pool, did, 2, 2, true, 2.0).await;

    let (fence, mut result, revision) = staged_job(&pool, did, 3, 3, false, 3.0).await;
    result["http"]["resolved_ip"] = json!("192.0.2.31");
    result["http"]["redirect_chain"] =
        json!(["https://operator:private-marker@next.example/private-marker?token=private-marker"]);
    result["http"]["response_size_read_bytes"] = json!(17);
    result["http"]["keyword_validation"] = json!("incomplete");
    result["http"]["error"] = json!("private-marker");
    result["ssl"]["verified"] = json!(true);
    result["ssl"]["tls_version"] = json!("TLSv1.3");
    result["evidence"]["body_truncated"] = json!(true);
    result["evidence"]["error_code"] = json!("BODY_TOO_LARGE");
    result["evidence"]["failure_stage"] = json!("body");
    result["evidence"]["timings_ms"] = json!({"ttfb_ms":2.0});
    result["http"]["headers"] = json!({"set-cookie":"private-marker"});
    result["http"]["response_body"] = json!("private-marker");
    result["_http_headers"] = json!({
        "x-content-type-options":{"digest":"private-marker","display":"nosniff"},
        "set-cookie":{"digest":"private-marker","display":"private-marker"}
    });
    app_mon_backend::history::commit_job(
        &pool,
        "timeline.example",
        did,
        1,
        revision,
        result,
        fence,
    )
    .await
    .unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM monitor_incidents")
            .fetch_one(&pool)
            .await
            .unwrap(),
        0
    );
    observed(&pool, did, 4, 4, false, 4.0).await;
    observed(&pool, did, 5, 5, false, 5.0).await;
    observed(&pool, did, 6, 6, true, 6.0).await;

    assert_eq!(sqlx::query_scalar::<_, Vec<i64>>(
        "SELECT array_agg(observation_seq ORDER BY observation_seq) FROM check_history WHERE domain_id=$1"
    ).bind(did).fetch_one(&pool).await.unwrap(), vec![1, 2, 3, 4, 5, 6]);
    let (_, list) = request(&router, "GET", "/incidents", Some(&user_token)).await;
    assert_eq!(list["total"], 1);
    let incident = &list["incidents"][0];
    assert_eq!(incident["first_failed_at"], "2026-11-27T00:03:00Z");
    assert_eq!(incident["confirmed_at"], "2026-11-27T00:04:00Z");
    assert_eq!(incident["resolved"], true);
    assert!(incident.get("evidence").is_none());
    let incident_id = incident["incident_id"].as_str().unwrap();
    let path = format!("/incidents/{incident_id}/evidence");
    assert_eq!(
        request(&router, "GET", &path, Some(&user_token)).await.0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        request(&router, "GET", &path, None).await.0,
        StatusCode::UNAUTHORIZED
    );
    let (status, body) = request(&router, "GET", &path, Some(&admin_token)).await;
    assert_eq!(status, StatusCode::OK);
    let evidence = &body["evidence"];
    assert_eq!(evidence["observed_at"], incident["first_failed_at"]);
    assert_eq!(evidence["observation_seq"], 3);
    assert_eq!(evidence["config_revision"], revision);
    assert_eq!(evidence["http_status_code"], 503);
    assert_eq!(evidence["resolved_ip"], "192.0.2.31");
    assert_eq!(evidence["duration_ms"]["ttfb"], 2.0);
    assert!(evidence["duration_ms"]["dns"].is_null());
    assert_eq!(evidence["tls"]["version"], "TLSv1.3");
    assert_eq!(
        evidence["redirect"]["origins"],
        json!(["https://next.example/"])
    );
    assert_eq!(
        evidence["response_size"],
        json!({"actual_bytes":null,"read_bytes":17,"truncated":true})
    );
    assert_eq!(
        evidence["headers"],
        json!({"x-content-type-options":"nosniff"})
    );
    assert_eq!(evidence["validation"]["required_keyword"], "incomplete");
    assert_eq!(evidence["error_code"], "BODY_TOO_LARGE");
    assert!(!body.to_string().contains("private-marker"));
    assert_eq!(
        sqlx::query_scalar::<_, Value>("SELECT first_failure_evidence FROM monitor_incidents")
            .fetch_one(&pool)
            .await
            .unwrap(),
        *evidence
    );
    sqlx::query(
        "UPDATE monitor_incidents SET first_failure_evidence_expires_at=now()-interval '1 second'",
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        request(&router, "GET", &path, Some(&admin_token)).await.0,
        StatusCode::NOT_FOUND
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
async fn committed_success_recovers_open_incident_even_with_stale_alert_state() {
    let (admin, pool, schema, router, admin_token, user_token) = isolated().await;
    let did: Uuid = sqlx::query_scalar(
        "INSERT INTO monitored_domains(domain,added_at,monitoring_profile)
         VALUES('timeline.example',clock_timestamp(),'critical') RETURNING domain_id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    observed(&pool, did, 1, 1, false, 0.0).await;
    let path = "/incidents?status=open";
    let (_, open) = request(&router, "GET", path, Some(&user_token)).await;
    assert_eq!(open["total"], 1);
    let id = open["incidents"][0]["incident_id"].as_str().unwrap();
    let evidence_path = format!("/incidents/{id}/evidence");
    let (_, before) = request(&router, "GET", &evidence_path, Some(&admin_token)).await;

    let (fence, result, revision) = staged_job(&pool, did, 2, 2, true, 100.0).await;
    sqlx::query("UPDATE jobs SET diagnostic_only=true WHERE job_id=$1")
        .bind(fence.job_id)
        .execute(&pool)
        .await
        .unwrap();
    app_mon_backend::history::commit_job(
        &pool,
        "timeline.example",
        did,
        1,
        revision,
        result,
        fence,
    )
    .await
    .unwrap();
    let (_, open) = request(&router, "GET", path, Some(&user_token)).await;
    assert_eq!(open["total"], 1);

    sqlx::query("UPDATE alert_state SET alerted_offline=false WHERE domain_id=$1")
        .bind(did)
        .execute(&pool)
        .await
        .unwrap();
    observed(&pool, did, 3, 3, true, 100.0).await;
    observed(&pool, did, 4, 4, true, 100.0).await;
    let (_, resolved) = request(
        &router,
        "GET",
        "/incidents?status=resolved",
        Some(&user_token),
    )
    .await;
    assert_eq!(resolved["total"], 1);
    assert_eq!(resolved["incidents"][0]["incident_id"], id);
    assert_eq!(
        resolved["incidents"][0]["resolved_at"],
        "2026-11-27T00:03:00Z"
    );
    assert_eq!(resolved["incidents"][0]["duration_seconds"], 120.0);
    let closing: (i64, i64) = sqlx::query_as(
        "SELECT closing_generation,closing_seq FROM monitor_incidents WHERE domain_id=$1",
    )
    .bind(did)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(closing, (1, 3));
    let (status, after) = request(&router, "GET", &evidence_path, Some(&admin_token)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(before, after);
    let recovery_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM alert_outbox WHERE domain_id=$1 AND event_type='recovery'",
    )
    .bind(did)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(recovery_events, 1);

    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}

#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL database"]
async fn failed_routine_check_resets_incident_recovery_confirmation() {
    let (admin, pool, schema, router, admin_token, user_token) = isolated().await;
    let (_, config) = request(&router, "GET", "/config", Some(&admin_token)).await;
    assert_eq!(config["settings"]["alert_recovery_threshold"], 1);
    let revision = config["revision"].as_i64().unwrap();
    for (threshold, expected_status) in [(0, StatusCode::UNPROCESSABLE_ENTITY), (2, StatusCode::OK)]
    {
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("PATCH")
                    .uri("/config")
                    .header("authorization", format!("Bearer {admin_token}"))
                    .header("if-match", format!("\"{revision}\""))
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({"settings":{"alert_recovery_threshold":threshold}}).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), expected_status);
    }

    let did: Uuid = sqlx::query_scalar(
        "INSERT INTO monitored_domains(domain,added_at,monitoring_profile)
         VALUES('timeline.example',clock_timestamp(),'critical') RETURNING domain_id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    observed(&pool, did, 1, 1, false, 0.0).await;
    for (seq, online, expected_streak) in [(2, true, 1), (3, false, 0), (4, true, 1)] {
        observed(&pool, did, seq, seq, online, 100.0).await;
        let state: (bool, i32, bool, bool) = sqlx::query_as(
            "SELECT i.resolved,i.recovery_successes,a.alerted_offline,a.recovered_at IS NULL
             FROM monitor_incidents i JOIN alert_state a USING(domain_id) WHERE i.domain_id=$1",
        )
        .bind(did)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(state, (false, expected_streak, true, true));
    }
    let recovery_count = || {
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM alert_outbox WHERE domain_id=$1 AND event_type='recovery'",
        )
        .bind(did)
        .fetch_one(&pool)
    };
    assert_eq!(recovery_count().await.unwrap(), 0);
    observed(&pool, did, 5, 5, true, 100.0).await;
    observed(&pool, did, 6, 6, true, 100.0).await;
    let (_, list) = request(&router, "GET", "/incidents", Some(&user_token)).await;
    assert_eq!(list["total"], 1);
    assert_eq!(list["incidents"][0]["resolved"], true);
    assert_eq!(list["incidents"][0]["resolved_at"], "2026-11-27T00:05:00Z");
    assert_eq!(recovery_count().await.unwrap(), 1);

    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}

#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL database"]
async fn simultaneous_incident_acknowledgements_keep_one_operator_and_audit() {
    let (admin, pool, schema, router, _, first_token) = isolated().await;
    sqlx::query(
        "INSERT INTO users(username,password_hash,role,is_active,created_at)
         SELECT 'second-operator',password_hash,'user',true,now() FROM users WHERE username='reader'",
    )
    .execute(&pool)
    .await
    .unwrap();
    let (status, login) = command_request(
        &router,
        "/auth/login",
        None,
        None,
        None,
        json!({"username":"second-operator","password":"fixture-password-admin"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(login["role"], "user");
    let second_token = login["access_token"].as_str().unwrap();
    let did: Uuid = sqlx::query_scalar(
        "INSERT INTO monitored_domains(domain,added_at,monitoring_profile)
         VALUES('timeline.example',clock_timestamp(),'critical') RETURNING domain_id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    observed(&pool, did, 1, 1, false, 0.0).await;
    let id: Uuid =
        sqlx::query_scalar("SELECT incident_id FROM monitor_incidents WHERE domain_id=$1")
            .bind(did)
            .fetch_one(&pool)
            .await
            .unwrap();
    let path = format!("/incidents/{id}/acknowledge");
    assert_eq!(
        request(&router, "POST", &path, None).await.0,
        StatusCode::UNAUTHORIZED
    );

    // Hold the row until both authenticated requests are waiting on the same incident.
    let mut held = pool.begin().await.unwrap();
    sqlx::query("SELECT incident_id FROM monitor_incidents WHERE incident_id=$1 FOR UPDATE")
        .bind(id)
        .execute(&mut *held)
        .await
        .unwrap();
    let release = async {
        tokio::time::timeout(std::time::Duration::from_secs(10), async {
            loop {
                let waiting: i64 = sqlx::query_scalar(
                    "SELECT count(*) FROM pg_stat_activity WHERE wait_event_type='Lock'
                     AND query LIKE 'SELECT resolved,acknowledged_at IS NOT NULL FROM monitor_incidents%'",
                )
                .fetch_one(&admin)
                .await
                .unwrap();
                if waiting == 2 {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        }).await.unwrap();
        held.commit().await.unwrap();
    };
    let (first, second, ()) = tokio::join!(
        request(&router, "POST", &path, Some(&first_token)),
        request(&router, "POST", &path, Some(second_token)),
        release,
    );
    let ((winner, username), loser) = if first.0 == StatusCode::OK {
        ((first, "reader"), second)
    } else {
        ((second, "second-operator"), first)
    };
    assert_eq!(winner.0, StatusCode::OK);
    assert_eq!(winner.1["acknowledged_by"], username);
    assert_eq!(loser.0, StatusCode::CONFLICT);
    assert_eq!(loser.1["code"], "INCIDENT_ALREADY_ACKNOWLEDGED");
    let (_, open) = request(&router, "GET", "/incidents?status=open", Some(&first_token)).await;
    assert_eq!(open["total"], 1);
    let incident = &open["incidents"][0];
    let user_id: Uuid = sqlx::query_scalar("SELECT user_id FROM users WHERE username=$1")
        .bind(username)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(incident["acknowledged_by_user_id"], json!(user_id));
    assert_eq!(incident["acknowledged_by"], username);
    assert_eq!(incident["acknowledged_at"], winner.1["acknowledged_at"]);
    let audits: Vec<String> = sqlx::query_scalar(
        "SELECT actor FROM audit_events WHERE action='incident.acknowledge' AND object_id=$1",
    )
    .bind(id.to_string())
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(audits, vec![username]);

    observed(&pool, did, 2, 2, true, 100.0).await;
    let (_, recovered) = request(
        &router,
        "GET",
        "/incidents?status=resolved",
        Some(second_token),
    )
    .await;
    assert_eq!(
        recovered["incidents"][0]["acknowledged_at"],
        winner.1["acknowledged_at"]
    );
    observed(&pool, did, 3, 3, false, 0.0).await;
    let second_incident: Uuid = sqlx::query_scalar(
        "SELECT incident_id FROM monitor_incidents WHERE domain_id=$1 AND NOT resolved",
    )
    .bind(did)
    .fetch_one(&pool)
    .await
    .unwrap();
    observed(&pool, did, 4, 4, true, 100.0).await;
    let (status, late) = request(
        &router,
        "POST",
        &format!("/incidents/{second_incident}/acknowledge"),
        Some(second_token),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(late["code"], "INCIDENT_ALREADY_RECOVERED");

    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}

#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL database"]
async fn incident_timeline_merges_episode_events_in_stable_pages() {
    let (admin, pool, schema, router, _, operator) = isolated().await;
    let did: Uuid = sqlx::query_scalar(
        "INSERT INTO monitored_domains(domain,added_at,monitoring_profile)
         VALUES('timeline.example',clock_timestamp(),'api') RETURNING domain_id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    observed(&pool, did, 1, 1, true, 10.0).await;
    observed(&pool, did, 2, 2, false, 0.0).await;
    observed(&pool, did, 3, 3, false, 0.0).await;
    let id: Uuid =
        sqlx::query_scalar("SELECT incident_id FROM monitor_incidents WHERE domain_id=$1")
            .bind(did)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        request(
            &router,
            "POST",
            &format!("/incidents/{id}/acknowledge"),
            Some(&operator)
        )
        .await
        .0,
        StatusCode::OK
    );
    sqlx::query(
        "UPDATE monitor_incidents SET acknowledged_at='2026-11-27T00:03:30Z' WHERE incident_id=$1",
    )
    .bind(id)
    .execute(&pool)
    .await
    .unwrap();

    let (fence, result, revision) = staged_job(&pool, did, 4, 4, true, 10.0).await;
    sqlx::query("UPDATE jobs SET diagnostic_only=true WHERE job_id=$1")
        .bind(fence.job_id)
        .execute(&pool)
        .await
        .unwrap();
    app_mon_backend::history::commit_job(
        &pool,
        "timeline.example",
        did,
        1,
        revision,
        result,
        fence,
    )
    .await
    .unwrap();
    observed(&pool, did, 5, 5, true, 10.0).await;
    observed(&pool, did, 6, 6, false, 0.0).await;
    observed(&pool, did, 7, 7, false, 0.0).await;
    sqlx::query(
        "UPDATE alert_outbox SET created_at='2026-11-27T00:00:00Z'::timestamptz
             +source_seq*interval '1 minute',
         payload='private-payload',destination_chat_id='private-chat' WHERE domain_id=$1",
    )
    .bind(did)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("UPDATE check_history SET http_error='private-observation' WHERE domain_id=$1")
        .bind(did)
        .execute(&pool)
        .await
        .unwrap();

    let path = format!("/incidents/{id}/timeline");
    assert_eq!(
        request(&router, "GET", &path, None).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        request(
            &router,
            "GET",
            &format!("{path}?after=invalid"),
            Some(&operator)
        )
        .await
        .0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        request(
            &router,
            "GET",
            &format!("{path}?limit=101"),
            Some(&operator)
        )
        .await
        .0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        request(
            &router,
            "GET",
            &format!("/incidents/{}/timeline", Uuid::new_v4()),
            Some(&operator)
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    let (status, full) = request(&router, "GET", &path, Some(&operator)).await;
    assert_eq!(status, StatusCode::OK);
    let events = full["events"].as_array().unwrap();
    assert_eq!(
        events
            .iter()
            .map(|event| event["kind"].as_str().unwrap())
            .collect::<Vec<_>>(),
        [
            "observation",
            "observation",
            "confirmed",
            "alert",
            "acknowledged",
            "observation",
            "recovered",
            "alert"
        ],
    );
    assert_eq!(events[0]["details"]["observation_seq"], 2);
    assert_eq!(events[1]["details"]["status_code"], 503);
    assert_eq!(events[3]["details"]["type"], "offline");
    assert_eq!(events[4]["details"]["actor"], "reader");
    assert_eq!(events[5]["details"]["observation_seq"], 5);
    assert_eq!(events[7]["details"]["type"], "recovery");
    assert!(!full.to_string().contains("private-"));

    let mut pages = Vec::new();
    let mut cursor: Option<String> = None;
    for _ in 0..4 {
        let mut query = url::form_urlencoded::Serializer::new(String::new());
        query.append_pair("limit", "2");
        if let Some(after) = cursor.as_deref() {
            query.append_pair("after", after);
        }
        let (status, page) = request(
            &router,
            "GET",
            &format!("{path}?{}", query.finish()),
            Some(&operator),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        pages.extend(page["events"].as_array().unwrap().iter().cloned());
        cursor = page["next_cursor"].as_str().map(str::to_owned);
    }
    assert!(cursor.is_none());
    assert_eq!(pages, *events);

    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}

#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL database"]
async fn investigation_notes_keep_server_attribution_and_incident_scope() {
    let (admin, pool, schema, router, admin_token, operator) = isolated().await;
    let did: Uuid = sqlx::query_scalar(
        "INSERT INTO monitored_domains(domain,added_at,monitoring_profile)
         VALUES('timeline.example',clock_timestamp(),'critical') RETURNING domain_id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    observed(&pool, did, 1, 1, false, 0.0).await;
    let first_id: Uuid =
        sqlx::query_scalar("SELECT incident_id FROM monitor_incidents WHERE domain_id=$1")
            .bind(did)
            .fetch_one(&pool)
            .await
            .unwrap();
    let notes_path = format!("/incidents/{first_id}/notes");
    assert_eq!(
        command_request(
            &router,
            &notes_path,
            None,
            None,
            None,
            json!({"body":"Private note"})
        )
        .await
        .0,
        StatusCode::UNAUTHORIZED,
    );
    for body in [
        json!({"body":"   "}),
        json!({"body":"é".repeat(2001)}),
        json!({"body":"line\u{0000}followup"}),
        json!({"body":"Pemeriksaan","author":"someone else"}),
    ] {
        assert_eq!(
            command_request(&router, &notes_path, Some(&operator), None, None, body)
                .await
                .0,
            StatusCode::UNPROCESSABLE_ENTITY,
        );
    }
    let missing = format!("/incidents/{}/notes", Uuid::new_v4());
    assert_eq!(
        command_request(
            &router,
            &missing,
            Some(&operator),
            None,
            None,
            json!({"body":"Missing incident"})
        )
        .await
        .0,
        StatusCode::NOT_FOUND,
    );

    let (status, first) = command_request(
        &router,
        &notes_path,
        Some(&operator),
        None,
        None,
        json!({"body":"  Temuan rahasia fixture <tag>\r\nBaris kedua  "}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(first["author"], "reader");
    assert_eq!(first["incident_id"], json!(first_id));
    assert_eq!(first["body"], "Temuan rahasia fixture <tag>\nBaris kedua");
    let author_id: Uuid = sqlx::query_scalar("SELECT user_id FROM users WHERE username='reader'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(first["author_user_id"], json!(author_id));
    assert!(chrono::DateTime::parse_from_rfc3339(first["created_at"].as_str().unwrap()).is_ok());

    observed(&pool, did, 2, 2, true, 50.0).await;
    assert!(
        sqlx::query_scalar::<_, bool>(
            "SELECT resolved FROM monitor_incidents WHERE incident_id=$1"
        )
        .bind(first_id)
        .fetch_one(&pool)
        .await
        .unwrap(),
    );
    let (status, second) = command_request(
        &router,
        &notes_path,
        Some(&admin_token),
        None,
        None,
        json!({"body":"Tindak lanjut setelah pemulihan"}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(second["author"], "owner");
    assert_ne!(second["note_id"], first["note_id"]);

    observed(&pool, did, 3, 3, false, 0.0).await;
    let second_id: Uuid = sqlx::query_scalar(
        "SELECT incident_id FROM monitor_incidents WHERE domain_id=$1 AND NOT resolved",
    )
    .bind(did)
    .fetch_one(&pool)
    .await
    .unwrap();
    let timeline_path = format!("/incidents/{first_id}/timeline");
    let (status, timeline) = request(&router, "GET", &timeline_path, Some(&operator)).await;
    assert_eq!(status, StatusCode::OK);
    let notes: Vec<_> = timeline["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["kind"] == "note")
        .collect();
    assert_eq!(notes.len(), 2);
    assert_eq!(notes[0]["details"]["body"], first["body"]);
    assert_eq!(
        notes[0]["details"]["author_user_id"],
        first["author_user_id"]
    );
    assert_eq!(notes[0]["at"], first["created_at"]);
    let query = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("after", notes[0]["id"].as_str().unwrap())
        .finish();
    let (status, next) = request(
        &router,
        "GET",
        &format!("{timeline_path}?{query}"),
        Some(&operator),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let events = timeline["events"].as_array().unwrap();
    let first_note_index = events.iter().position(|event| event == notes[0]).unwrap();
    assert_eq!(
        next["events"].as_array().unwrap(),
        &events[first_note_index + 1..]
    );
    let (_, other) = request(
        &router,
        "GET",
        &format!("/incidents/{second_id}/timeline"),
        Some(&operator),
    )
    .await;
    assert!(
        !other["events"]
            .as_array()
            .unwrap()
            .iter()
            .any(|event| event["kind"] == "note")
    );

    let audit: Vec<Value> = sqlx::query_scalar(
        "SELECT details FROM audit_events WHERE action='incident.note.add' AND object_id=$1 ORDER BY id",
    ).bind(first_id.to_string()).fetch_all(&pool).await.unwrap();
    assert_eq!(audit.len(), 2);
    assert_eq!(
        audit[0],
        json!({"note_id":first["note_id"],"user_id":first["author_user_id"]})
    );
    assert_eq!(
        audit[1],
        json!({"note_id":second["note_id"],"user_id":second["author_user_id"]})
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
async fn incident_rca_distinguishes_draft_and_verified_with_revision_control() {
    async fn save(
        router: &Router,
        path: &str,
        token: Option<&str>,
        value: Value,
    ) -> (StatusCode, Value) {
        let mut req = Request::put(path).header("content-type", "application/json");
        if let Some(token) = token {
            req = req.header("authorization", format!("Bearer {token}"));
        }
        let response = router
            .clone()
            .oneshot(req.body(Body::from(value.to_string())).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 1_048_576).await.unwrap();
        (status, serde_json::from_slice(&bytes).unwrap())
    }

    let (admin, pool, schema, router, administrator, operator) = isolated().await;
    let did: Uuid = sqlx::query_scalar(
        "INSERT INTO monitored_domains(domain,added_at,monitoring_profile)
         VALUES('timeline.example',clock_timestamp(),'critical') RETURNING domain_id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    observed(&pool, did, 1, 1, false, 0.0).await;
    let incident_id: Uuid =
        sqlx::query_scalar("SELECT incident_id FROM monitor_incidents WHERE domain_id=$1")
            .bind(did)
            .fetch_one(&pool)
            .await
            .unwrap();
    let path = format!("/incidents/{incident_id}/rca");
    let timeline = format!("/incidents/{incident_id}/timeline");
    let (_, before) = request(&router, "GET", &timeline, Some(&operator)).await;
    assert_eq!(before["rca_revision"], 0);
    assert!(before["rca"].is_null());

    let draft =
        json!({"revision":0,"rca":{"status":"suspected","body":"  Penyebab awal fixture  "}});
    assert_eq!(
        save(&router, &path, None, draft.clone()).await.0,
        StatusCode::UNAUTHORIZED
    );
    for invalid in [
        json!({"revision":0}),
        json!({"revision":0,"rca":{"status":"confirmed","body":"Draft"}}),
        json!({"revision":0,"rca":{"status":"verified","body":"  "}}),
        json!({"revision":0,"rca":{"status":"suspected","body":"é".repeat(2001)}}),
        json!({"revision":0,"rca":{"status":"verified","body":"Draft","updated_by":"forged"}}),
    ] {
        assert_eq!(
            save(&router, &path, Some(&operator), invalid).await.0,
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }
    let (status, result) = save(&router, &path, Some(&operator), draft).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(result["rca_revision"], 1);
    assert_eq!(result["rca"]["status"], "suspected");
    assert_eq!(result["rca"]["body"], "Penyebab awal fixture");
    assert_eq!(result["rca"]["updated_by"], "reader");

    observed(&pool, did, 2, 2, true, 10.0).await;
    let verified =
        json!({"revision":1,"rca":{"status":"verified","body":"Penyebab terverifikasi fixture"}});
    let (status, result) = save(&router, &path, Some(&administrator), verified.clone()).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(result["rca_revision"], 2);
    assert_eq!(result["rca"]["status"], "verified");
    assert_eq!(result["rca"]["updated_by"], "owner");
    assert!(
        chrono::DateTime::parse_from_rfc3339(result["rca"]["updated_at"].as_str().unwrap()).is_ok()
    );
    let (status, stale) = save(
        &router,
        &path,
        Some(&operator),
        json!({"revision":1,"rca":null}),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(stale["code"], "INCIDENT_RCA_CONFLICT");
    let (_, current) = request(&router, "GET", &timeline, Some(&operator)).await;
    assert_eq!(current["rca"], result["rca"]);
    assert!(
        current["events"]
            .as_array()
            .unwrap()
            .iter()
            .any(|event| event["kind"] == "recovered")
    );

    let mut unchanged = verified;
    unchanged["revision"] = json!(2);
    assert_eq!(
        save(&router, &path, Some(&operator), unchanged).await,
        (StatusCode::OK, result)
    );
    let (status, cleared) = save(
        &router,
        &path,
        Some(&administrator),
        json!({"revision":2,"rca":null}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(cleared, json!({"rca_revision":3,"rca":null}));
    let audit: Vec<Value> = sqlx::query_scalar(
        "SELECT details FROM audit_events WHERE action='incident.rca.update' AND object_id=$1 ORDER BY id"
    ).bind(incident_id.to_string()).fetch_all(&pool).await.unwrap();
    assert_eq!(audit.len(), 3);
    assert_eq!(audit[0]["status"], "suspected");
    assert_eq!(audit[1]["previous_status"], "suspected");
    assert_eq!(audit[1]["status"], "verified");
    assert!(audit[2]["status"].is_null());
    assert!(!json!(audit).to_string().contains("fixture"));

    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}

#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL database"]
async fn incident_severity_tracks_criticality_and_failure_without_duplicate_changes() {
    let (admin, pool, schema, router, _, user_token) = isolated().await;
    let did: Uuid = sqlx::query_scalar(
        "INSERT INTO monitored_domains(domain,added_at,monitoring_profile,criticality)
         VALUES('timeline.example',clock_timestamp(),'critical','high') RETURNING domain_id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();

    for seq in 1..=6 {
        if seq == 2 {
            sqlx::query("UPDATE monitored_domains SET criticality='critical' WHERE domain_id=$1")
                .bind(did)
                .execute(&pool)
                .await
                .unwrap();
        }
        if seq == 5 {
            sqlx::query("UPDATE monitored_domains SET criticality='high' WHERE domain_id=$1")
                .bind(did)
                .execute(&pool)
                .await
                .unwrap();
        }
        let (fence, mut result, revision) = staged_job(&pool, did, seq, seq, false, 0.0).await;
        match seq {
            1 | 2 => {
                result["http"]["status_code"] = json!(200);
                result["http"]["keyword_validation"] = json!("missing");
            }
            3 | 4 => {
                result["http"]["status_code"] = Value::Null;
                result["evidence"]["failure_stage"] = json!("dns");
            }
            _ => {}
        }
        app_mon_backend::history::commit_job(
            &pool,
            "timeline.example",
            did,
            1,
            revision,
            result,
            fence,
        )
        .await
        .unwrap();
    }
    observed(&pool, did, 7, 7, true, 10.0).await;
    let (_, list) = request(&router, "GET", "/incidents", Some(&user_token)).await;
    assert_eq!(list["total"], 1);
    let incident = &list["incidents"][0];
    assert_eq!(incident["resolved"], true);
    assert_eq!(incident["severity"], "high");
    assert_eq!(incident["failure_kind"], "http_server");

    let alerts: Vec<(String, String)> = sqlx::query_as(
        "SELECT event_type,severity FROM alert_outbox WHERE domain_id=$1 ORDER BY source_seq",
    )
    .bind(did)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        alerts,
        vec![
            ("offline".into(), "medium".into()),
            ("recovery".into(), "info".into())
        ]
    );

    let id = incident["incident_id"].as_str().unwrap();
    let path = format!("/incidents/{id}/timeline");
    let (status, timeline) = request(&router, "GET", &path, Some(&user_token)).await;
    assert_eq!(status, StatusCode::OK);
    let changes: Vec<_> = timeline["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["kind"] == "severity_changed")
        .collect();
    assert_eq!(changes.len(), 3);
    for (event, (seq, old, new, kind, criticality)) in changes.iter().zip([
        (2, "medium", "high", "application_validation", "critical"),
        (3, "high", "critical", "dns", "critical"),
        (5, "critical", "high", "http_server", "high"),
    ]) {
        assert_eq!(event["details"]["observation_seq"], seq);
        assert_eq!(event["details"]["previous_severity"], old);
        assert_eq!(event["details"]["severity"], new);
        assert_eq!(event["details"]["failure_kind"], kind);
        assert_eq!(event["details"]["domain_criticality"], criticality);
    }
    let query = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("after", changes[0]["id"].as_str().unwrap())
        .finish();
    let (status, next) = request(
        &router,
        "GET",
        &format!("{path}?{query}"),
        Some(&user_token),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(next["events"][0]["details"]["observation_seq"], 3);

    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}

#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL database"]
async fn incident_history_combines_filters_before_pagination() {
    let (admin, pool, schema, router, _, operator) = isolated().await;
    sqlx::query(
        "INSERT INTO monitored_domains(domain,added_at)
         VALUES('timeline.example',now()),('other.example',now())",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO monitor_incidents(incident_id,domain_id,domain,opening_generation,opening_seq,
            opened_at,trigger_reason,resolved,resolved_at,severity,failure_kind,
            acknowledged_by_user_id,acknowledged_by,acknowledged_at)
         SELECT gen_random_uuid(),d.domain_id,v.domain,1,v.seq,v.at::timestamptz,'HTTP unavailable',
            v.resolved,CASE WHEN v.resolved THEN v.at::timestamptz+interval '30 seconds' END,v.severity,v.kind,
            CASE WHEN NOT v.resolved THEN u.user_id END,
            CASE WHEN NOT v.resolved THEN u.username END,
            CASE WHEN NOT v.resolved THEN v.at::timestamptz+interval '10 seconds' END
         FROM (VALUES
             ('timeline.example',1,'2026-11-27T01:00:00Z',true, 'high','dns'),
             ('timeline.example',2,'2026-11-27T02:00:00Z',true, 'high','dns'),
             ('timeline.example',3,'2026-11-27T03:00:00Z',true, 'high','dns'),
             ('timeline.example',4,'2026-11-27T00:59:59Z',true,'high','dns'),
             ('timeline.example',5,'2026-11-27T01:15:00Z',true, 'high','tls'),
             ('timeline.example',6,'2026-11-27T01:20:00Z',true, 'low', 'dns'),
             ('timeline.example',7,'2026-11-27T01:30:00Z',false,'high','dns'),
             ('timeline.example',8,'2026-11-27T01:45:00Z',true, 'high',NULL),
             ('other.example',   1,'2026-11-27T01:50:00Z',true, 'high','dns')
         ) AS v(domain,seq,at,resolved,severity,kind)
         JOIN monitored_domains d ON d.domain=v.domain CROSS JOIN users u WHERE u.username='reader'",
    ).execute(&pool).await.unwrap();

    let query = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("domain", "TIMELINE.EXAMPLE.")
        .append_pair("status", "resolved")
        .append_pair("severity", "high")
        .append_pair("failure_kind", "dns")
        .append_pair("from", "2026-11-27T08:00:00+07:00")
        .append_pair("to", "2026-11-27T10:00:00+07:00")
        .append_pair("limit", "1")
        .finish();
    for (offset, expected) in [
        (0, Some("2026-11-27T02:00:00Z")),
        (1, Some("2026-11-27T01:00:00Z")),
        (2, None),
    ] {
        let (status, page) = request(
            &router,
            "GET",
            &format!("/incidents?{query}&offset={offset}"),
            Some(&operator),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(page["total"], 2);
        assert_eq!(page["offset"], offset);
        let incidents = page["incidents"].as_array().unwrap();
        if let Some(at) = expected {
            assert_eq!(incidents.len(), 1);
            assert_eq!(incidents[0]["confirmed_at"], at);
            assert_eq!(incidents[0]["duration_seconds"], 30.0);
        } else {
            assert!(incidents.is_empty());
        }
    }
    for (filter, count) in [
        ("status=acknowledged", 1),
        ("status=open", 1),
        ("failure_kind=unclassified", 1),
        ("severity=low", 1),
        ("status=resolved", 8),
        ("from=2026-11-27T03:01:00Z", 0),
        ("to=2026-11-27T00:59:59Z", 0),
    ] {
        let (status, result) = request(
            &router,
            "GET",
            &format!("/incidents?{filter}"),
            Some(&operator),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(result["total"], count);
    }
    for invalid in [
        "severity=urgent",
        "failure_kind=unknown",
        "from=not-a-date",
        "from=2026-11-28T00:00:00Z&to=2026-11-27T00:00:00Z",
        "from=2026-11-27T00:00:00Z&to=2026-11-27T00:00:00Z",
        "status=acknowledged&resolved=true",
    ] {
        assert_eq!(
            request(
                &router,
                "GET",
                &format!("/incidents?{invalid}"),
                Some(&operator)
            )
            .await
            .0,
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }
    assert_eq!(
        request(&router, "GET", &format!("/incidents?{query}"), None)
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
async fn flapping_uses_recent_routine_transitions_until_a_stable_result() {
    let (admin, pool, schema, router, _, operator) = isolated().await;
    sqlx::query(
        "INSERT INTO app_config(key,value)
         VALUES('flap_threshold','3'),('flap_window_mins','5'),('flap_alert_enabled','false')
         ON CONFLICT(key) DO UPDATE SET value=EXCLUDED.value",
    )
    .execute(&pool)
    .await
    .unwrap();
    let did: Uuid = sqlx::query_scalar(
        "INSERT INTO monitored_domains(domain,added_at) VALUES('timeline.example',clock_timestamp()) RETURNING domain_id",
    ).fetch_one(&pool).await.unwrap();
    let result_path = "/monitor/results/timeline.example";
    let alert_state = "/alerts/state?domain=timeline.example";

    for (seq, minute, online, expected_count, unstable) in [
        (1, 0, true, 0, false),
        (2, 1, false, 1, false),
        (3, 4, true, 2, false),
        (4, 6, false, 2, false),
        (5, 7, true, 3, true),
        (6, 8, false, 4, true),
        (7, 10, false, 3, true),
    ] {
        observed(&pool, did, seq, minute, online, 100.0).await;
        let (status, result) = request(&router, "GET", result_path, Some(&operator)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(result["flapping"], unstable, "minute {minute}");
        let count: i32 =
            sqlx::query_scalar("SELECT status_change_count FROM alert_state WHERE domain_id=$1")
                .bind(did)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(count, expected_count, "minute {minute}");
    }

    let (fence, result, revision) = staged_job(&pool, did, 8, 12, true, 100.0).await;
    sqlx::query("UPDATE jobs SET diagnostic_only=true WHERE job_id=$1")
        .bind(fence.job_id)
        .execute(&pool)
        .await
        .unwrap();
    app_mon_backend::history::commit_job(
        &pool,
        "timeline.example",
        did,
        1,
        revision,
        result,
        fence,
    )
    .await
    .unwrap();
    observed(&pool, did, 9, 12, false, 100.0).await;
    let (_, state) = request(&router, "GET", alert_state, Some(&operator)).await;
    assert_eq!(state["states"][0]["flapping"], true);
    observed(&pool, did, 10, 13, false, 100.0).await;
    let (_, stable) = request(&router, "GET", result_path, Some(&operator)).await;
    assert_eq!(stable["flapping"], false);
    assert_eq!(stable["http"]["online"], false);

    for (seq, minute, online) in [(11, 14, true), (12, 15, false), (13, 16, true)] {
        observed(&pool, did, seq, minute, online, 100.0).await;
    }
    let (_, unstable) = request(&router, "GET", result_path, Some(&operator)).await;
    assert_eq!(unstable["flapping"], true);
    sqlx::query("UPDATE monitored_domains SET generation=2 WHERE domain_id=$1")
        .bind(did)
        .execute(&pool)
        .await
        .unwrap();
    let (_, stale) = request(&router, "GET", result_path, Some(&operator)).await;
    assert_eq!(stale["flapping"], false);
    let (_, stale_alert) = request(&router, "GET", alert_state, Some(&operator)).await;
    assert_eq!(stale_alert["states"][0]["flapping"], false);
    let (fence, result, revision) = staged_job(&pool, did, 1, 17, false, 100.0).await;
    sqlx::query("UPDATE jobs SET generation=2 WHERE job_id=$1")
        .bind(fence.job_id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE monitor_domain_state SET generation=2,last_applied_seq=0 WHERE domain_id=$1",
    )
    .bind(did)
    .execute(&pool)
    .await
    .unwrap();
    app_mon_backend::history::commit_job(
        &pool,
        "timeline.example",
        did,
        2,
        revision,
        result,
        fence,
    )
    .await
    .unwrap();
    let current: (i32, bool) = sqlx::query_as(
        "SELECT status_change_count,is_flapping FROM alert_state WHERE domain_id=$1",
    )
    .bind(did)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(current, (0, false));
    let sent: i64 =
        sqlx::query_scalar("SELECT count(*) FROM alert_outbox WHERE event_type='flapping'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(sent, 0);

    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}

#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL database"]
async fn incident_notifications_deduplicate_replays_and_block_uncertain_retry() {
    let (admin, pool, schema, router, admin_token, operator) = isolated().await;
    let did: Uuid = sqlx::query_scalar(
        "INSERT INTO monitored_domains(domain,added_at,monitoring_profile)
         VALUES('timeline.example',clock_timestamp(),'critical') RETURNING domain_id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    for (seq, minute, online) in [(1, 1, false), (2, 2, true), (3, 6, false), (4, 7, true)] {
        let (fence, result, revision) = staged_job(&pool, did, seq, minute, online, 10.0).await;
        for _ in 0..2 {
            app_mon_backend::history::commit_job(
                &pool,
                "timeline.example",
                did,
                1,
                revision,
                result.clone(),
                fence,
            )
            .await
            .unwrap();
        }
    }
    let events: Vec<(i32, String, Uuid)> = sqlx::query_as(
        "SELECT id,event_key,event_id FROM alert_outbox WHERE domain_id=$1 ORDER BY source_seq",
    )
    .bind(did)
    .fetch_all(&pool)
    .await
    .unwrap();
    let incidents: Vec<Uuid> = sqlx::query_scalar(
        "SELECT incident_id FROM monitor_incidents WHERE domain_id=$1 ORDER BY opening_seq",
    )
    .bind(did)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(events.len(), 4);
    assert_eq!(incidents.len(), 2);
    for (index, (incident, kind)) in incidents
        .into_iter()
        .flat_map(|id| [(id, "offline"), (id, "recovery")])
        .enumerate()
    {
        assert_eq!(events[index].1, format!("incident:{incident}:{kind}"));
    }

    let (id, _, event) = events[0];
    sqlx::query(
        "UPDATE alert_outbox SET status='failed',attempts=1,dispatch_started_at=clock_timestamp(),
            terminal_reason='DELIVERY_UNCONFIRMED',last_error_code='PROVIDER_TIMEOUT' WHERE id=$1",
    )
    .bind(id)
    .execute(&pool)
    .await
    .unwrap();
    let (status, result) = request(
        &router,
        "POST",
        &format!("/alerts/outbox/{id}/retry"),
        Some(&admin_token),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(result["code"], "DELIVERY_UNCONFIRMED");
    let stored: (String, Uuid, i32) =
        sqlx::query_as("SELECT status,event_id,attempts FROM alert_outbox WHERE id=$1")
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(stored, ("failed".into(), event, 1));
    let (_, queue) = request(&router, "GET", "/alerts/outbox", Some(&operator)).await;
    let item = queue["dead_letter"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["id"] == id)
        .unwrap();
    assert_eq!(item["retry_allowed"], false);
    assert_eq!(item["terminal_reason"], "DELIVERY_UNCONFIRMED");

    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}

#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL database"]
async fn routine_alert_cooldowns_are_per_domain_and_type_with_paired_recovery() {
    let (admin, pool, schema, _, _, _) = isolated().await;
    sqlx::query(
        "INSERT INTO app_config(key,value) VALUES
            ('latency_anomaly_consecutive','1'),('latency_recovery_grace_mins','0'),
            ('latency_alert_cooldown_mins','4'),('alert_offline_cooldown_mins','5'),
            ('flap_threshold','2'),('flap_alert_enabled','false')
         ON CONFLICT(key) DO UPDATE SET value=EXCLUDED.value",
    )
    .execute(&pool)
    .await
    .unwrap();
    let did: Uuid = sqlx::query_scalar(
        "INSERT INTO monitored_domains(domain,added_at,monitoring_profile,latency_threshold_ms)
         VALUES('timeline.example',clock_timestamp(),'critical',100) RETURNING domain_id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let other: Uuid = sqlx::query_scalar(
        "INSERT INTO monitored_domains(domain,added_at,monitoring_profile)
         VALUES('other.example',clock_timestamp(),'critical') RETURNING domain_id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();

    for (seq, minute, online) in [
        (1, 0, true),
        (2, 1, false),
        (3, 2, true),
        (4, 3, false),
        (5, 4, true),
        (6, 6, false),
    ] {
        observed(&pool, did, seq, minute, online, 200.0).await;
    }
    let (fence, result, revision) = staged_job(&pool, other, 1, 3, false, 0.0).await;
    sqlx::query("UPDATE jobs SET domain='other.example' WHERE job_id=$1")
        .bind(fence.job_id)
        .execute(&pool)
        .await
        .unwrap();
    app_mon_backend::history::commit_job(&pool, "other.example", other, 1, revision, result, fence)
        .await
        .unwrap();

    sqlx::query("UPDATE app_config SET value='true' WHERE key='flap_alert_enabled'")
        .execute(&pool)
        .await
        .unwrap();
    for (seq, minute, online) in [(7, 7, true), (8, 8, true), (9, 9, false), (10, 10, true)] {
        observed(&pool, did, seq, minute, online, 200.0).await;
    }
    let events: Vec<(String, i64)> = sqlx::query_as(
        "SELECT event_type,source_seq FROM alert_outbox WHERE domain_id=$1 ORDER BY source_seq,event_type",
    ).bind(did).fetch_all(&pool).await.unwrap();
    assert_eq!(
        events
            .iter()
            .map(|(kind, seq)| (kind.as_str(), *seq))
            .collect::<Vec<_>>(),
        [
            ("latency", 1),
            ("offline", 2),
            ("recovery", 3),
            ("latency", 5),
            ("recovery", 5),
            ("offline", 6),
            ("flapping", 7),
            ("recovery", 7),
            ("latency", 8),
        ]
    );
    let other: Vec<String> =
        sqlx::query_scalar("SELECT event_type FROM alert_outbox WHERE domain_id=$1")
            .bind(other)
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(other, ["offline"]);
    let incidents: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM monitor_incidents WHERE domain_id=$1 AND resolved",
    )
    .bind(did)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(incidents, 4);

    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}

#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL database"]
async fn incident_recovery_cancels_queued_reminders_and_prevents_manual_requeue() {
    let (admin, pool, schema, router, admin_token, operator) = isolated().await;
    let did: Uuid = sqlx::query_scalar(
        "INSERT INTO monitored_domains(domain,added_at,monitoring_profile)
         VALUES('timeline.example',clock_timestamp(),'critical') RETURNING domain_id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    observed(&pool, did, 1, 1, false, 0.0).await;
    let incident: Uuid = sqlx::query_scalar(
        "SELECT incident_id FROM monitor_incidents WHERE domain_id=$1 AND NOT resolved",
    )
    .bind(did)
    .fetch_one(&pool)
    .await
    .unwrap();
    let pending: i32 = sqlx::query_scalar(
        "INSERT INTO alert_outbox(domain,domain_id,event_type,payload,reminder_incident_id,lease_owner,lease_until)
         VALUES('timeline.example',$1,'downtime_reminder','private-payload',$2,gen_random_uuid(),clock_timestamp()+interval '30 seconds')
         RETURNING id",
    ).bind(did).bind(incident).fetch_one(&pool).await.unwrap();
    let failed: i32 = sqlx::query_scalar(
        "INSERT INTO alert_outbox(domain,domain_id,event_type,payload,reminder_incident_id,status,terminal_reason)
         VALUES('timeline.example',$1,'downtime_reminder','private-payload',$2,'failed','PROVIDER_REJECTED')
         RETURNING id",
    ).bind(did).bind(incident).fetch_one(&pool).await.unwrap();

    observed(&pool, did, 2, 2, true, 10.0).await;
    let cancelled: (String, String, Option<Uuid>) =
        sqlx::query_as("SELECT status,terminal_reason,lease_owner FROM alert_outbox WHERE id=$1")
            .bind(pending)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        cancelled,
        ("cancelled".into(), "INCIDENT_RECOVERED".into(), None)
    );
    let (status, _) = request(
        &router,
        "POST",
        &format!("/alerts/outbox/{failed}/retry"),
        Some(&admin_token),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (_, result) = request(
        &router,
        "GET",
        &format!("/incidents/{incident}/timeline"),
        Some(&operator),
    )
    .await;
    assert!(
        result["events"]
            .as_array()
            .unwrap()
            .iter()
            .any(|event| event["details"]["type"] == "downtime_reminder"
                && event["details"]["status"] == "cancelled")
    );
    assert!(!result.to_string().contains("private-payload"));

    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}

#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL database"]
async fn incident_correlations_explain_cross_domain_matches_without_exposing_evidence() {
    let (admin, pool, schema, router, _, operator) = isolated().await;
    let did: Uuid = sqlx::query_scalar(
        "INSERT INTO monitored_domains(domain,added_at,monitoring_profile,service_type)
         VALUES('timeline.example',clock_timestamp(),'critical','Payments') RETURNING domain_id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let (fence, mut result, revision) = staged_job(&pool, did, 1, 30, false, 0.0).await;
    result["http"]["resolved_ip"] = json!("::ffff:192.0.2.31");
    result["evidence"]["error_code"] = json!("HTTP_STATUS_UNEXPECTED");
    app_mon_backend::history::commit_job(
        &pool,
        "timeline.example",
        did,
        1,
        revision,
        result,
        fence,
    )
    .await
    .unwrap();
    let id: Uuid = sqlx::query_scalar(
        "SELECT incident_id FROM monitor_incidents WHERE domain_id=$1 AND NOT resolved",
    )
    .bind(did)
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query("UPDATE monitored_domains SET service_type='Changed category' WHERE domain_id=$1")
        .bind(did)
        .execute(&pool)
        .await
        .unwrap();

    for (domain, minute, status, ip, error, expires) in [
        (
            "strong.example",
            34,
            503,
            "192.0.2.31",
            "HTTP_STATUS_UNEXPECTED",
            true,
        ),
        (
            "mixed.example",
            32,
            503,
            "192.0.2.32",
            "CONNECT_FAILED",
            true,
        ),
        (
            "category-only.example",
            33,
            404,
            "192.0.2.32",
            "CONNECT_FAILED",
            true,
        ),
        (
            "expired.example",
            35,
            503,
            "192.0.2.31",
            "HTTP_STATUS_UNEXPECTED",
            false,
        ),
        (
            "outside.example",
            46,
            503,
            "192.0.2.31",
            "HTTP_STATUS_UNEXPECTED",
            true,
        ),
        (
            "timeline.example",
            29,
            503,
            "192.0.2.31",
            "HTTP_STATUS_UNEXPECTED",
            true,
        ),
    ] {
        let peer: Uuid = if domain == "timeline.example" {
            did
        } else {
            sqlx::query_scalar("INSERT INTO monitored_domains(domain,added_at) VALUES($1,now()) RETURNING domain_id")
                .bind(domain).fetch_one(&pool).await.unwrap()
        };
        let at = chrono::DateTime::parse_from_rfc3339("2026-11-27T00:00:00Z").unwrap()
            + chrono::TimeDelta::minutes(minute);
        sqlx::query(
            "INSERT INTO monitor_incidents(incident_id,domain_id,domain,opening_generation,opening_seq,opened_at,
                first_failed_at,trigger_reason,resolved,resolved_at,first_failure_evidence,first_failure_evidence_expires_at,opening_service_type)
             VALUES(gen_random_uuid(),$1,$2,1,2,$3::timestamptz+interval '10 minutes',$3,'HTTP unavailable',true,
                $3::timestamptz+interval '11 minutes',$4,now()+CASE WHEN $5 THEN interval '1 day' ELSE interval '-1 day' END,'payments')",
        ).bind(peer).bind(domain).bind(at)
            .bind(json!({"http_status_code":status,"resolved_ip":ip,"error_code":error,"secret":"hidden-fixture"}))
            .bind(expires).execute(&pool).await.unwrap();
    }
    let path = format!("/incidents/{id}/correlations");
    assert_eq!(
        request(&router, "GET", &path, None).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        request(
            &router,
            "GET",
            &format!("/incidents/{}/correlations", Uuid::new_v4()),
            Some(&operator)
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    let (status, response) = request(&router, "GET", &path, Some(&operator)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(response["window_minutes"], 15);
    assert_eq!(response["truncated"], false);
    let candidates = response["candidates"].as_array().unwrap();
    assert_eq!(candidates.len(), 2);
    assert_eq!(candidates[0]["domain"], "strong.example");
    let reasons = &candidates[0]["reasons"];
    assert_eq!(
        reasons,
        &json!([
            {"kind":"time","seconds":240.0},
            {"kind":"error_code","value":"HTTP_STATUS_UNEXPECTED"},
            {"kind":"http_status","value":503},
            {"kind":"observed_ip"},
            {"kind":"category","value":"Payments"},
        ])
    );
    assert_eq!(candidates[1]["domain"], "mixed.example");
    assert_eq!(candidates[1]["reasons"].as_array().unwrap().len(), 3);
    assert!(!response.to_string().contains("192.0.2."));
    assert!(!response.to_string().contains("hidden-fixture"));

    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}

#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL database"]
async fn notification_center_filters_groups_and_isolates_read_state_per_user() {
    async fn mark(router: &Router, id: i32, token: &str, body: Value) -> (StatusCode, Value) {
        let response = router
            .clone()
            .oneshot(
                Request::put(format!("/notifications/{id}/read"))
                    .header("authorization", format!("Bearer {token}"))
                    .header("content-type", "application/json")
                    .body(Body::from(body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 1_048_576).await.unwrap();
        (status, serde_json::from_slice(&bytes).unwrap())
    }

    let (admin, pool, schema, router, administrator, operator) = isolated().await;
    let mut incidents = Vec::new();
    for (domain, resolved) in [("leader.example", false), ("peer.example", true)] {
        let did: Uuid = sqlx::query_scalar(
            "INSERT INTO monitored_domains(domain,added_at) VALUES($1,now()) RETURNING domain_id",
        )
        .bind(domain)
        .fetch_one(&pool)
        .await
        .unwrap();
        let id: Uuid = sqlx::query_scalar(
            "INSERT INTO monitor_incidents(incident_id,domain_id,domain,opening_generation,opening_seq,
                opened_at,trigger_reason,resolved,resolved_at)
             VALUES(gen_random_uuid(),$1,$2,1,1,'2026-11-27T01:00:00Z','HTTP unavailable',$3,
                CASE WHEN $3 THEN '2026-11-27T01:02:00Z'::timestamptz END) RETURNING incident_id",
        ).bind(did).bind(domain).bind(resolved).fetch_one(&pool).await.unwrap();
        incidents.push(id);
    }
    let leader: i32 = sqlx::query_scalar(
        "INSERT INTO alert_outbox(domain,event_type,payload,severity,transition_incident_id,created_at)
         VALUES('leader.example','offline','private payload','high',$1,'2026-11-27T01:00:00Z') RETURNING id",
    ).bind(incidents[0]).fetch_one(&pool).await.unwrap();
    let grouped: i32 = sqlx::query_scalar(
        "INSERT INTO alert_outbox(domain,event_type,payload,severity,status,transition_incident_id,grouped_into_outbox_id,created_at)
         VALUES('peer.example','offline','private payload','medium','grouped',$1,$2,'2026-11-27T01:01:00Z') RETURNING id",
    ).bind(incidents[1]).bind(leader).fetch_one(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO alert_outbox(domain,event_type,payload,severity,transition_incident_id,created_at,import_hold)
         VALUES ('peer.example','recovery','private payload','info',$1,'2026-11-27T01:02:00Z',false),
                ('peer.example','ssl_digest','private payload','high',NULL,'2026-11-27T01:20:00Z',false),
                ('peer.example','offline','private payload','high',NULL,'2026-11-27T01:00:00Z',true),
                ('peer.example','alert_job','private command','high',NULL,'2026-11-27T01:00:00Z',false)",
    ).bind(incidents[1]).execute(&pool).await.unwrap();

    assert_eq!(
        request(&router, "GET", "/notifications", None).await.0,
        StatusCode::UNAUTHORIZED
    );
    let query = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("domain", "PEER.EXAMPLE.")
        .append_pair("severity", "high")
        .append_pair("incident_status", "open")
        .append_pair("read", "false")
        .append_pair("from", "2026-11-27T08:00:00+07:00")
        .append_pair("to", "2026-11-27T08:20:00+07:00")
        .append_pair("limit", "1")
        .finish();
    let path = format!("/notifications?{query}");
    let (status, initial) = request(&router, "GET", &path, Some(&operator)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(initial["total"], 1);
    assert_eq!(initial["items"][0]["id"], leader);
    assert_eq!(
        initial["items"][0]["incidents"].as_array().unwrap().len(),
        2
    );
    assert!(initial["items"][0]["read_at"].is_null());
    assert!(!initial.to_string().contains("private"));
    let (_, skipped) = request(&router, "GET", &format!("{path}&offset=1"), Some(&operator)).await;
    assert_eq!(skipped, json!({"total":1,"items":[]}));

    assert_eq!(
        mark(&router, grouped, &operator, json!({"read":true}))
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        mark(
            &router,
            leader,
            &operator,
            json!({"read":true,"user_id":Uuid::nil()})
        )
        .await
        .0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let (status, read) = mark(&router, leader, &operator, json!({"read":true})).await;
    assert_eq!(status, StatusCode::OK);
    assert!(chrono::DateTime::parse_from_rfc3339(read["read_at"].as_str().unwrap()).is_ok());
    assert_eq!(
        mark(&router, leader, &operator, json!({"read":true}))
            .await
            .1,
        read
    );
    let (_, hidden) = request(&router, "GET", &path, Some(&operator)).await;
    assert_eq!(hidden["total"], 0);
    let (_, other) = request(&router, "GET", &path, Some(&administrator)).await;
    assert_eq!(other["total"], 1);
    assert!(other["items"][0]["read_at"].is_null());
    let (_, read_only) = request(&router, "GET", "/notifications?read=true", Some(&operator)).await;
    assert_eq!(
        chrono::DateTime::parse_from_rfc3339(read_only["items"][0]["read_at"].as_str().unwrap())
            .unwrap(),
        chrono::DateTime::parse_from_rfc3339(read["read_at"].as_str().unwrap()).unwrap(),
    );
    assert_eq!(
        mark(&router, leader, &operator, json!({"read":false}))
            .await
            .1["read_at"],
        Value::Null
    );
    let (_, unread_again) = request(&router, "GET", &path, Some(&operator)).await;
    assert_eq!(unread_again["total"], 1);

    sqlx::query(
        "UPDATE monitor_incidents SET resolved=true,resolved_at=now() WHERE incident_id=$1",
    )
    .bind(incidents[0])
    .execute(&pool)
    .await
    .unwrap();
    let (_, resolved) = request(
        &router,
        "GET",
        "/notifications?incident_status=resolved",
        Some(&operator),
    )
    .await;
    assert_eq!(resolved["total"], 2);
    let (_, unlinked) = request(
        &router,
        "GET",
        "/notifications?incident_status=unlinked",
        Some(&operator),
    )
    .await;
    assert_eq!(unlinked["total"], 1);
    assert_eq!(unlinked["items"][0]["event_type"], "ssl_digest");

    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}

#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL database"]
async fn delivery_history_exposes_channel_totals_timestamps_and_safe_outcomes() {
    let (admin, pool, schema, router, _, operator) = isolated().await;
    let id: i32 = sqlx::query_scalar(
        "INSERT INTO alert_outbox(domain,payload,event_type,status,attempts,legacy_attempt_count,
             destination_chat_id,last_error_code,terminal_reason,created_at)
         VALUES('timeline.example','secret-fixture-payload','offline','failed',1,2,
             'secret-fixture-chat','secret-fixture-response','RETRY_EXHAUSTED','2026-11-27T01:00:00Z')
         RETURNING id",
    ).fetch_one(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO alert_delivery_attempts(outbox_id,lease_token,started_at,finished_at,status,error_code)
         VALUES($1,4,'2026-11-27T01:01:00Z','2026-11-27T01:01:02Z','retry_scheduled','PROVIDER_RATE_LIMIT'),
               ($1,5,'2026-11-27T01:02:00Z','2026-11-27T01:02:02Z','failed','secret-fixture-error')",
    ).bind(id).execute(&pool).await.unwrap();
    let held: i32 = sqlx::query_scalar(
        "INSERT INTO alert_outbox(domain,payload,import_hold) VALUES('held.example','secret-fixture-held',true) RETURNING id",
    ).fetch_one(&pool).await.unwrap();
    let (status, history) = request(
        &router,
        "GET",
        "/alerts/delivery-history?channel=telegram&limit=1",
        Some(&operator),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(history["total"], 1);
    let row = &history["items"][0];
    assert_eq!(row["id"], id);
    assert_eq!(row["channel"], "telegram");
    assert_eq!(row["attempt_count"], 4);
    assert_eq!(row["recorded_attempts"], 2);
    assert_eq!(row["historical_attempts"], 2);
    assert_eq!(row["last_error_code"], "DELIVERY_ERROR");
    assert_eq!(row["terminal_reason"], "RETRY_EXHAUSTED");
    assert!(!history.to_string().contains("secret-fixture"));

    let path = format!("/alerts/delivery-history/{id}/attempts");
    for (offset, code) in [(0, "DELIVERY_ERROR"), (1, "PROVIDER_RATE_LIMIT")] {
        let (status, page) = request(
            &router,
            "GET",
            &format!("{path}?limit=1&offset={offset}"),
            Some(&operator),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(page["total"], 2);
        let attempt = &page["items"][0];
        assert_eq!(attempt["error_code"], code);
        assert_eq!(
            attempt["status"],
            if offset == 0 {
                "failed"
            } else {
                "retry_scheduled"
            }
        );
        assert!(
            chrono::DateTime::parse_from_rfc3339(attempt["finished_at"].as_str().unwrap()).unwrap()
                > chrono::DateTime::parse_from_rfc3339(attempt["started_at"].as_str().unwrap())
                    .unwrap()
        );
        assert!(!page.to_string().contains("secret-fixture"));
    }
    assert_eq!(
        request(&router, "GET", &path, None).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        request(
            &router,
            "GET",
            &format!("/alerts/delivery-history/{held}/attempts"),
            Some(&operator)
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        request(
            &router,
            "GET",
            "/alerts/delivery-history?channel=email",
            Some(&operator)
        )
        .await
        .0,
        StatusCode::UNPROCESSABLE_ENTITY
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
async fn maintenance_schedules_groups_mutes_and_excludes_marked_sla_windows() {
    use chrono::{DateTime, TimeDelta, Utc};
    let (admin, pool, schema, router, administrator, operator) = isolated().await;
    let did: Uuid = sqlx::query_scalar(
        "INSERT INTO monitored_domains(domain,added_at,monitoring_profile,environment)
         VALUES('timeline.example',clock_timestamp(),'critical','production') RETURNING domain_id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO monitored_domains(domain,added_at,environment)
         VALUES('peer.example',now(),'production'),('stage.example',now(),'staging')",
    )
    .execute(&pool)
    .await
    .unwrap();
    let start = Utc::now() + TimeDelta::hours(1);
    let input = json!({
        "scope":"environment","target":"production","starts_at":start,
        "ends_at":start+TimeDelta::hours(1),"recurrence":"daily","occurrences":2,
        "reason":"Maintenance terjadwal","mute":true,"exclude_sla":true,
    });
    assert_eq!(
        command_request(
            &router,
            "/maintenance",
            Some(&operator),
            None,
            None,
            input.clone()
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    let (status, created) = command_request(
        &router,
        "/maintenance",
        Some(&administrator),
        None,
        None,
        input,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(created["domains"], 2);
    let schedule_id = Uuid::parse_str(created["id"].as_str().unwrap()).unwrap();
    let (_, listing) = request(&router, "GET", "/maintenance", Some(&operator)).await;
    let windows = listing["windows"].as_array().unwrap();
    assert_eq!(windows.len(), 2);
    let parse = |raw: &Value| {
        DateTime::parse_from_rfc3339(raw.as_str().unwrap())
            .unwrap()
            .with_timezone(&Utc)
    };
    assert_eq!(
        parse(&windows[0]["starts_at"]) - parse(&windows[1]["starts_at"]),
        TimeDelta::days(1)
    );
    assert_eq!(windows[1]["reason"], "Maintenance terjadwal");

    sqlx::query(
        "UPDATE monitor_maintenance_windows SET starts_at='2026-11-27T00:01:00Z',ends_at='2026-11-27T00:03:00Z'
         WHERE schedule_id=$1 AND starts_at=$2",
    ).bind(schedule_id).bind(start).execute(&pool).await.unwrap();
    let (status, overlap) = command_request(
        &router,
        "/maintenance",
        Some(&administrator),
        None,
        None,
        json!({
            "scope":"domain","target":"timeline.example","starts_at":start,
            "ends_at":start+TimeDelta::hours(1),"recurrence":"once","occurrences":1,
            "reason":"Pengecualian SLA","mute":false,"exclude_sla":true,
        }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let overlap_id = Uuid::parse_str(overlap["id"].as_str().unwrap()).unwrap();
    sqlx::query("UPDATE monitor_maintenance_windows SET starts_at='2026-11-27T00:02:00Z',ends_at='2026-11-27T00:04:00Z' WHERE schedule_id=$1")
        .bind(overlap_id).execute(&pool).await.unwrap();

    let (status, mute_only) = command_request(
        &router,
        "/maintenance",
        Some(&administrator),
        None,
        None,
        json!({
            "scope":"domain","target":"timeline.example","starts_at":start,
            "ends_at":start+TimeDelta::hours(1),"recurrence":"once","occurrences":1,
            "reason":"Mute tanpa pengecualian","mute":true,"exclude_sla":false,
        }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let mute_only_id = Uuid::parse_str(mute_only["id"].as_str().unwrap()).unwrap();
    sqlx::query("UPDATE monitor_maintenance_windows SET starts_at='2026-11-27T00:00:00Z',ends_at='2026-11-27T00:01:00Z' WHERE schedule_id=$1")
        .bind(mute_only_id).execute(&pool).await.unwrap();

    let mute: (bool,bool,bool) = sqlx::query_as(
        "SELECT maintenance_mutes($1,'2026-11-27T00:01:00Z'),
                maintenance_mutes($1,'2026-11-27T00:03:00Z'),
                maintenance_mutes((SELECT domain_id FROM monitored_domains WHERE domain='stage.example'),'2026-11-27T00:01:00Z')",
    ).bind(did).fetch_one(&pool).await.unwrap();
    assert_eq!(mute, (true, false, false));

    sqlx::query(
        "INSERT INTO monitor_lifecycle_events(domain_id,generation,effective_at,is_active,in_use,retired,interval_seconds,actor)
         VALUES($1,1,'2026-11-27T00:00:00Z',true,true,false,60,'fixture')",
    ).bind(did).execute(&pool).await.unwrap();
    for (seq, minute, online) in [
        (1, 0, true),
        (2, 1, false),
        (3, 2, false),
        (4, 3, false),
        (5, 4, true),
    ] {
        observed(&pool, did, seq, minute, online, 10.0).await;
    }
    // Muting notifications and excluding SLA windows must preserve every sample.
    let observations: Vec<bool> = sqlx::query_scalar(
        "SELECT http_online FROM check_history WHERE domain_id=$1 ORDER BY observation_seq",
    )
    .bind(did)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(observations, [true, false, false, false, true]);
    let alerts: Vec<String> =
        sqlx::query_scalar("SELECT event_type FROM alert_outbox WHERE domain_id=$1")
            .bind(did)
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(alerts, ["recovery"]);
    let report = app_mon_backend::analytics::sla_report(
        &pool,
        "timeline.example",
        parse(&json!("2026-11-27T00:00:00Z")),
        parse(&json!("2026-11-27T00:05:00Z")),
    )
    .await
    .unwrap();
    assert_eq!(report["maintenance_excluded_secs"], 180.0);
    assert_eq!(report["eligible_secs"], 120.0);
    assert_eq!(report["offline_checks"], 0);
    assert_eq!(
        report["sla_maintenance_exclusions"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        report["sla_maintenance_exclusions"],
        json!([["2026-11-27T00:01:00Z", "2026-11-27T00:04:00Z"]])
    );
    let policy = &report["sla_maintenance_policy"];
    assert_eq!(policy["version"], "marked_windows_v1");
    assert_eq!(policy["source_count"], 3);
    assert_eq!(policy["excluded_source_count"], 2);
    assert_eq!(policy["sources"][0]["schedule_id"], json!(mute_only_id));
    assert_eq!(policy["sources"][0]["exclude_sla"], false);
    assert_eq!(policy["sources"][0]["mute"], true);
    assert_eq!(policy["sources"][1]["schedule_id"], json!(schedule_id));
    assert_eq!(policy["sources"][1]["created_by"], "owner");
    assert_eq!(policy["sources"][2]["schedule_id"], json!(overlap_id));
    assert_eq!(policy["sources"][2]["exclude_sla"], true);
    let audit: Value = sqlx::query_scalar(
        "SELECT details FROM audit_events WHERE action='maintenance.schedule.create' AND object_id=$1",
    ).bind(mute_only_id.to_string()).fetch_one(&pool).await.unwrap();
    assert_eq!(audit["sla_policy_version"], "marked_windows_v1");
    assert_eq!(audit["exclude_sla"], false);
    assert_eq!(audit["recurrence"], "once");
    assert_eq!(audit["starts_at"], json!(start));

    assert_eq!(report["incident_record_count"], 1);

    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}

#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL database"]
async fn corrective_actions_record_results_and_author_without_approval() {
    let (admin, pool, schema, router, admin_token, operator) = isolated().await;
    let did: Uuid = sqlx::query_scalar(
        "INSERT INTO monitored_domains(domain,added_at,monitoring_profile)
         VALUES('timeline.example',clock_timestamp(),'critical') RETURNING domain_id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    observed(&pool, did, 1, 1, false, 0.0).await;
    let id: Uuid = sqlx::query_scalar(
        "SELECT incident_id FROM monitor_incidents WHERE domain_id=$1 AND NOT resolved",
    )
    .bind(did)
    .fetch_one(&pool)
    .await
    .unwrap();
    let path = format!("/incidents/{id}/corrective-actions");
    let action = json!({"action":"  Aksi privat fixture\r\nTahap kedua  ","outcome":"  Hasil privat fixture  "});
    assert_eq!(
        command_request(&router, &path, None, None, None, action.clone())
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    for invalid in [
        json!({"action":"Perbaikan","outcome":""}),
        json!({"action":"  ","outcome":"Selesai"}),
        json!({"action":"Perbaikan","outcome":"é".repeat(2001)}),
        json!({"action":"Perbaikan","outcome":"Selesai","author":"forged"}),
    ] {
        assert_eq!(
            command_request(&router, &path, Some(&operator), None, None, invalid)
                .await
                .0,
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }
    let (status, first) =
        command_request(&router, &path, Some(&operator), None, None, action).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(first["incident_id"], json!(id));
    assert_eq!(first["author"], "reader");
    let author: Uuid = sqlx::query_scalar("SELECT user_id FROM users WHERE username='reader'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(first["author_user_id"], json!(author));
    assert_eq!(first["action"], "Aksi privat fixture\nTahap kedua");
    assert_eq!(first["outcome"], "Hasil privat fixture");
    assert!(
        !sqlx::query_scalar::<_, bool>(
            "SELECT resolved FROM monitor_incidents WHERE incident_id=$1"
        )
        .bind(id)
        .fetch_one(&pool)
        .await
        .unwrap()
    );

    observed(&pool, did, 2, 2, true, 10.0).await;
    let (status, second) = command_request(
        &router,
        &path,
        Some(&admin_token),
        None,
        None,
        json!({"action":"Tinjau perubahan","outcome":"Stabil setelah pemulihan"}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(second["author"], "owner");
    assert_ne!(first["action_id"], second["action_id"]);

    let timeline = format!("/incidents/{id}/timeline");
    let (_, result) = request(&router, "GET", &timeline, Some(&operator)).await;
    let events = result["events"].as_array().unwrap();
    let actions: Vec<_> = events
        .iter()
        .filter(|event| event["kind"] == "corrective_action")
        .collect();
    assert_eq!(actions.len(), 2);
    assert_eq!(actions[0]["at"], first["created_at"]);
    assert_eq!(actions[0]["details"]["outcome"], first["outcome"]);
    assert_eq!(actions[1]["details"]["author"], "owner");
    let query = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("after", actions[0]["id"].as_str().unwrap())
        .finish();
    let (status, later) = request(
        &router,
        "GET",
        &format!("{timeline}?{query}"),
        Some(&operator),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(later["events"].as_array().unwrap().contains(actions[1]));
    assert!(!later["events"].as_array().unwrap().contains(actions[0]));
    let audited: Vec<Value> = sqlx::query_scalar(
        "SELECT details FROM audit_events WHERE action='incident.corrective_action.add' AND object_id=$1 ORDER BY id",
    ).bind(id.to_string()).fetch_all(&pool).await.unwrap();
    assert_eq!(
        audited,
        vec![
            json!({"action_id":first["action_id"],"user_id":first["author_user_id"]}),
            json!({"action_id":second["action_id"],"user_id":second["author_user_id"]}),
        ]
    );
    observed(&pool, did, 3, 3, false, 0.0).await;
    let next_id: Uuid = sqlx::query_scalar(
        "SELECT incident_id FROM monitor_incidents WHERE domain_id=$1 AND NOT resolved",
    )
    .bind(did)
    .fetch_one(&pool)
    .await
    .unwrap();
    let (_, next) = request(
        &router,
        "GET",
        &format!("/incidents/{next_id}/timeline"),
        Some(&operator),
    )
    .await;
    assert!(
        !next["events"]
            .as_array()
            .unwrap()
            .iter()
            .any(|event| event["kind"] == "corrective_action")
    );
    let missing = format!("/incidents/{}/corrective-actions", Uuid::new_v4());
    assert_eq!(
        command_request(
            &router,
            &missing,
            Some(&operator),
            None,
            None,
            json!({"action":"Tindakan","outcome":"Hasil"})
        )
        .await
        .0,
        StatusCode::NOT_FOUND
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
async fn incident_recurrence_matches_prior_episodes_by_domain_kind_and_window() {
    let (admin, pool, schema, router, _, operator) = isolated().await;
    sqlx::query(
        "INSERT INTO monitored_domains(domain,added_at)
         VALUES('repeat.example',now()),('other.example',now())",
    )
    .execute(&pool)
    .await
    .unwrap();
    let rows: Vec<(i64, uuid::Uuid)> = sqlx::query_as(
        "INSERT INTO monitor_incidents(incident_id,domain_id,domain,opening_generation,opening_seq,
            opened_at,trigger_reason,resolved,resolved_at,failure_kind,opening_failure_kind)
         SELECT gen_random_uuid(),d.domain_id,v.domain,1,v.seq,v.at::timestamptz,'HTTP unavailable',
            v.seq<>7,CASE WHEN v.seq<>7 THEN v.at::timestamptz+interval '30 seconds' END,
            CASE WHEN v.seq=7 THEN 'tls' ELSE v.kind END,v.kind
         FROM (VALUES
             ('repeat.example',1,'2026-11-20T00:59:59Z','dns'),
             ('repeat.example',2,'2026-11-20T01:00:00Z','dns'),
             ('repeat.example',3,'2026-11-26T01:00:00Z','dns'),
             ('repeat.example',4,'2026-11-26T02:00:00Z','tls'),
             ('repeat.example',5,'2026-11-26T03:00:00Z',NULL),
             ('other.example', 6,'2026-11-26T03:00:00Z','dns'),
             ('repeat.example',7,'2026-11-27T01:00:00Z','dns')
         ) AS v(domain,seq,at,kind)
         JOIN monitored_domains d ON d.domain=v.domain
         RETURNING opening_seq,incident_id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let ids: std::collections::HashMap<_, _> = rows.into_iter().collect();
    let current = ids[&7];
    let path = format!("/incidents/{current}/recurrence");
    assert_eq!(
        request(&router, "GET", &path, None).await.0,
        StatusCode::UNAUTHORIZED
    );
    let (status, listed) = request(
        &router,
        "GET",
        "/incidents?status=open&failure_kind=tls&limit=1",
        Some(&operator),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listed["total"], 1);
    assert_eq!(listed["incidents"][0]["incident_id"], json!(current));
    assert_eq!(listed["incidents"][0]["recurring"], true);

    let (status, result) = request(&router, "GET", &path, Some(&operator)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(result["failure_kind"], "dns");
    assert_eq!(result["window_hours"], 168);
    assert_eq!(result["truncated"], false);
    let prior = result["previous_incidents"].as_array().unwrap();
    assert_eq!(prior.len(), 2);
    assert_eq!(prior[0]["incident_id"], json!(ids[&3]));
    assert_eq!(prior[1]["incident_id"], json!(ids[&2]));
    for seq in [1, 4, 5, 6] {
        let (status, result) = request(
            &router,
            "GET",
            &format!("/incidents/{}/recurrence", ids[&seq]),
            Some(&operator),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(result["previous_incidents"], json!([]));
    }
    assert_eq!(
        request(
            &router,
            "GET",
            &format!("/incidents/{}/recurrence", uuid::Uuid::new_v4()),
            Some(&operator),
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    sqlx::query(
        "INSERT INTO monitor_incidents(incident_id,domain_id,domain,opening_generation,opening_seq,
            opened_at,trigger_reason,resolved,resolved_at,failure_kind,opening_failure_kind)
         SELECT gen_random_uuid(),domain_id,domain,1,seq,
            opened_at-seq*interval '1 minute','HTTP unavailable',true,
            opened_at-seq*interval '1 minute'+interval '30 seconds','dns','dns'
         FROM monitor_incidents CROSS JOIN generate_series(10,30) AS seq WHERE incident_id=$1",
    )
    .bind(current)
    .execute(&pool)
    .await
    .unwrap();
    let (_, result) = request(&router, "GET", &path, Some(&operator)).await;
    assert_eq!(result["truncated"], true);
    assert_eq!(result["previous_incidents"].as_array().unwrap().len(), 20);
    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .unwrap();
}

#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL database"]
async fn incident_change_markers_order_by_event_time_and_keep_server_attribution() {
    let (admin, pool, schema, router, admin_token, operator) = isolated().await;
    let did: Uuid = sqlx::query_scalar(
        "INSERT INTO monitored_domains(domain,added_at,monitoring_profile)
         VALUES('timeline.example',clock_timestamp(),'critical') RETURNING domain_id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    observed(&pool, did, 1, 1, false, 0.0).await;
    let id: Uuid = sqlx::query_scalar(
        "SELECT incident_id FROM monitor_incidents WHERE domain_id=$1 AND NOT resolved",
    )
    .bind(did)
    .fetch_one(&pool)
    .await
    .unwrap();
    let path = format!("/incidents/{id}/change-markers");
    let deployment = json!({
        "change_kind":"deployment","version":"  app-v1.2.3  ",
        "note":"  Catatan privat\r\nBaris kedua  ","occurred_at":"2026-11-26T07:00:00+07:00"
    });
    assert_eq!(
        command_request(&router, &path, None, None, None, deployment.clone())
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    for (key, value) in [
        ("change_kind", json!("unrecognized")),
        ("version", json!("")),
        ("version", json!("é".repeat(65))),
        ("version", json!("foo\nbar")),
        ("note", json!("é".repeat(2001))),
        ("occurred_at", json!("2099-01-01T00:00:00Z")),
        ("occurred_at", json!("2026-11-26T07:00:00")),
        ("author", json!("forged")),
    ] {
        let mut invalid = deployment.clone();
        invalid[key] = value;
        assert_eq!(
            command_request(&router, &path, Some(&operator), None, None, invalid)
                .await
                .0,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{key}"
        );
    }
    let (status, first) = command_request(
        &router,
        &path,
        Some(&operator),
        None,
        None,
        deployment.clone(),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(first["occurred_at"], "2026-11-26T00:00:00Z");
    assert_eq!(first["version"], "app-v1.2.3");
    assert_eq!(first["note"], "Catatan privat\nBaris kedua");
    assert_eq!(first["author"], "reader");
    let (status, rollback) = command_request(
        &router, &path, Some(&admin_token), None, None,
        json!({"change_kind":"rollback","version":"v1.2.2","note":"Pulihkan versi","occurred_at":"2026-11-26T00:00:00Z"}),
    ).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(rollback["author"], "owner");
    observed(&pool, did, 2, 2, true, 0.0).await;
    let (status, last) = command_request(
        &router,
        &path,
        Some(&operator),
        None,
        None,
        json!({"change_kind":"configuration","version":"rev-17","note":"Catat revisi"}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(last["occurred_at"], last["recorded_at"]);

    let timeline = format!("/incidents/{id}/timeline");
    let (_, page) = request(
        &router,
        "GET",
        &format!("{timeline}?limit=1"),
        Some(&operator),
    )
    .await;
    assert_eq!(page["events"][0]["kind"], "change_marker");
    assert_eq!(page["events"][0]["details"]["change_kind"], "deployment");
    assert_eq!(page["events"][0]["details"]["note"], first["note"]);
    let cursor = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("after", page["next_cursor"].as_str().unwrap())
        .finish();
    let (status, remaining) = request(
        &router,
        "GET",
        &format!("{timeline}?{cursor}"),
        Some(&operator),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(remaining["events"][0]["details"]["change_kind"], "rollback");
    assert_eq!(remaining["events"][0]["at"], rollback["occurred_at"]);
    let events = remaining["events"].as_array().unwrap();
    assert!(events.iter().any(|event| event["kind"] == "recovered"));
    assert_eq!(
        events.last().unwrap()["details"]["change_kind"],
        "configuration"
    );
    let audit: Value = sqlx::query_scalar(
        "SELECT details FROM audit_events WHERE action='incident.change_marker.add' AND object_id=$1 ORDER BY id LIMIT 1",
    ).bind(id.to_string()).fetch_one(&pool).await.unwrap();
    assert_eq!(
        audit,
        json!({"marker_id":first["marker_id"],"change_kind":"deployment","user_id":first["author_user_id"]})
    );

    observed(&pool, did, 3, 3, false, 0.0).await;
    let other: Uuid = sqlx::query_scalar(
        "SELECT incident_id FROM monitor_incidents WHERE domain_id=$1 AND NOT resolved",
    )
    .bind(did)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_ne!(other, id);
    let (_, isolated_timeline) = request(
        &router,
        "GET",
        &format!("/incidents/{other}/timeline"),
        Some(&operator),
    )
    .await;
    assert!(
        isolated_timeline["events"]
            .as_array()
            .unwrap()
            .iter()
            .all(|event| event["kind"] != "change_marker")
    );
    assert_eq!(
        command_request(
            &router,
            &format!("/incidents/{}/change-markers", Uuid::new_v4()),
            Some(&operator),
            None,
            None,
            deployment
        )
        .await
        .0,
        StatusCode::NOT_FOUND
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
async fn latency_percentiles_count_only_eligible_measured_samples_in_period() {
    let (admin, pool, schema, router, _, operator) = isolated().await;
    sqlx::query(
        "INSERT INTO monitored_domains(domain,added_at) VALUES
            ('latency.example','2026-10-01T00:00:00Z'),('other.example','2026-10-01T00:00:00Z')",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO monitor_lifecycle_events
            (domain_id,generation,effective_at,is_active,in_use,retired,interval_seconds,actor)
         SELECT domain_id,1,v.at::timestamptz,true,v.in_use,false,60,'fixture'
         FROM monitored_domains CROSS JOIN (VALUES
             ('2026-10-01T00:00:00Z',true),('2026-11-10T00:10:00Z',false),('2026-11-10T00:20:00Z',true)
         ) v(at,in_use)",
    ).execute(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO check_history(domain,domain_id,generation,checked_at,http_online,http_latency_ms)
         SELECT d.domain,CASE WHEN v.generation IS NOT NULL THEN d.domain_id END,v.generation,
                v.at::timestamptz,v.online,v.latency::float8
         FROM (VALUES
             ('latency.example',1,'2026-10-31T16:59:59Z',true, '800'),
             ('latency.example',1,'2026-10-31T17:00:00Z',true, '0'),
             ('latency.example',NULL,'2026-11-10T00:01:00Z',true, '10'),
             ('latency.example',1,'2026-11-10T00:02:00Z',false,'30'),
             ('latency.example',1,'2026-11-10T00:03:00Z',true, '100'),
             ('latency.example',1,'2026-11-10T00:04:00Z',NULL, '600'),
             ('latency.example',1,'2026-11-10T00:05:00Z',true, NULL),
             ('latency.example',1,'2026-11-10T00:06:00Z',true, '-1'),
             ('latency.example',1,'2026-11-10T00:07:00Z',true, 'NaN'),
             ('latency.example',1,'2026-11-10T00:08:00Z',true, 'Infinity'),
             ('latency.example',2,'2026-11-10T00:09:00Z',true, '700'),
             ('latency.example',1,'2026-11-10T00:11:00Z',true, '900'),
             ('latency.example',1,'2026-11-30T17:00:00Z',true, '1000'),
             ('other.example',1,'2026-11-10T00:03:00Z',true, '500')
         ) v(domain,generation,at,online,latency) JOIN monitored_domains d USING(domain)",
    ).execute(&pool).await.unwrap();
    let (status, monthly) =
        request(&router, "GET", "/sla?year=2026&month=11", Some(&operator)).await;
    assert_eq!(status, StatusCode::OK);
    let rows = monthly["domains"].as_array().unwrap();
    assert_eq!(rows[0]["domain"], "latency.example");
    assert_eq!(rows[0]["period_start"], "2026-10-31T17:00:00Z");
    assert_eq!(rows[0]["period_end"], "2026-11-30T17:00:00Z");
    assert_eq!(rows[0]["latency_sample_count"], 4);
    assert_eq!(rows[0]["p50_latency_ms"], 20.0);
    assert_eq!(rows[0]["p95_latency_ms"], 89.5);
    assert_eq!(rows[0]["p99_latency_ms"], 97.9);
    assert_eq!(rows[1]["latency_sample_count"], 1);
    for field in ["p50_latency_ms", "p95_latency_ms", "p99_latency_ms"] {
        assert_eq!(rows[1][field], 500.0);
    }

    let series = |start: &str, end: &str| {
        let query = url::form_urlencoded::Serializer::new(String::new())
            .append_pair("start", start)
            .append_pair("end", end)
            .finish();
        format!("/timeseries/latency.example/latency?{query}")
    };
    let end = "2026-11-10T00:03:00Z";
    let path = series("2026-11-10T00:01:00Z", end);
    let (status, trend) = request(&router, "GET", &path, Some(&operator)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(trend["period_start"], "2026-11-10T00:01:00Z");
    assert_eq!(trend["period_end"], end);
    assert_eq!(trend["timezone"], "Asia/Jakarta");
    assert_eq!(trend["latency_sample_count"], 2);
    assert_eq!(trend["p50_ms"], 20.0);
    assert_eq!(trend["p95_ms"], 29.0);
    assert_eq!(trend["p99_ms"], 29.8);

    let empty_path = series("2026-11-10T00:04:00Z", "2026-11-10T00:20:00Z");
    let (status, empty) = request(&router, "GET", &empty_path, Some(&operator)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(empty["latency_sample_count"], 0);
    for field in ["p50_ms", "p95_ms", "p99_ms"] {
        assert!(empty[field].is_null());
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
async fn dns_trend_groups_wib_days_and_counts_primary_resolution_failures() {
    let (admin, pool, schema, router, _, operator) = isolated().await;
    sqlx::query(
        "INSERT INTO monitored_domains(domain,added_at) VALUES
            ('dns-trend.example','2026-10-01T00:00:00Z'),('other.example','2026-10-01T00:00:00Z')",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO check_history(domain,domain_id,checked_at,failure_stage,evidence,result_json)
         SELECT d.domain,d.domain_id,v.at::timestamptz,v.stage,v.evidence::jsonb,v.result::jsonb
         FROM (VALUES
             ('dns-trend.example','2026-10-31T16:59:59Z','dns',NULL,NULL),
             ('dns-trend.example','2026-10-31T17:00:00Z',NULL,'{\"timings_ms\":{\"dns_ms\":0}}',NULL),
             ('dns-trend.example','2026-11-01T16:59:59Z','dns','{\"timings_ms\":{\"dns_ms\":60},\"error_code\":\"DNS_TIMEOUT\"}',NULL),
             ('dns-trend.example','2026-11-01T17:00:00Z',NULL,NULL,'{\"evidence\":{\"error_code\":\"DNS_FAILED\"}}'),
             ('dns-trend.example','2026-11-02T01:00:00Z','policy','{\"timings_ms\":{\"dns_ms\":12},\"error_code\":\"TARGET_NOT_ALLOWED\"}',NULL),
             ('dns-trend.example','2026-11-02T02:00:00Z','tls','{\"timings_ms\":{\"dns_ms\":null},\"ssl_error_code\":\"DNS_FAILED\"}',NULL),
             ('dns-trend.example','2026-11-02T03:00:00Z',NULL,'{\"timings_ms\":{\"dns_ms\":-5}}',NULL),
             ('dns-trend.example','2026-11-02T04:00:00Z',NULL,'{\"timings_ms\":{\"dns_ms\":\"unmeasured\"}}',NULL),
             ('dns-trend.example','2026-11-03T01:00:00Z',NULL,NULL,NULL),
             ('dns-trend.example','2026-11-04T01:00:00Z',NULL,'{\"timings_ms\":{\"dns_ms\":null}}',NULL),
             ('dns-trend.example','2026-11-30T17:00:00Z','dns',NULL,NULL),
             ('other.example','2026-11-02T01:00:00Z','dns',NULL,NULL)
         ) v(domain,at,stage,evidence,result) JOIN monitored_domains d USING(domain)",
    ).execute(&pool).await.unwrap();
    let path = "/timeseries/DNS-TREND.EXAMPLE./dns?year=2026&month=11";
    assert_eq!(
        request(&router, "GET", path, None).await.0,
        StatusCode::UNAUTHORIZED
    );
    let (status, body) = request(&router, "GET", path, Some(&operator)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["domain"], "dns-trend.example");
    assert_eq!(body["timezone"], "Asia/Jakarta");
    assert_eq!(body["period_start"], "2026-10-31T17:00:00Z");
    assert_eq!(body["period_end"], "2026-11-30T17:00:00Z");
    assert_eq!(body["observations"], 9);
    assert_eq!(body["evidence_count"], 8);
    assert_eq!(body["failure_count"], 2);
    assert_eq!(body["duration_count"], 3);
    let days = body["days"].as_array().unwrap();
    assert_eq!(days.len(), 30);
    assert_eq!(days[0]["day"], "2026-11-01");
    assert_eq!(days[0]["avg_ms"], 30.0);
    assert_eq!(days[0]["duration_count"], 2);
    assert_eq!(days[0]["failure_count"], 1);
    assert_eq!(days[1]["avg_ms"], 12.0);
    assert_eq!(days[1]["failure_count"], 1);
    assert!(days[2]["avg_ms"].is_null() && days[2]["failure_count"].is_null());
    assert!(days[3]["avg_ms"].is_null());
    assert_eq!(days[3]["failure_count"], 0);
    assert!(days[4]["avg_ms"].is_null() && days[4]["failure_count"].is_null());
    assert_eq!(days[4]["observations"], 0);
    let (_, empty) = request(
        &router,
        "GET",
        "/timeseries/dns-trend.example/dns?year=2026&month=9",
        Some(&operator),
    )
    .await;
    assert!(empty["failure_count"].is_null());
    assert_eq!(empty["duration_count"], 0);
    assert_eq!(
        request(
            &router,
            "GET",
            "/timeseries/missing.example/dns?year=2026&month=11",
            Some(&operator)
        )
        .await
        .0,
        StatusCode::NOT_FOUND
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
async fn tcp_trend_counts_connection_failures_and_keeps_unmeasured_days_distinct() {
    let (admin, pool, schema, router, _, operator) = isolated().await;
    sqlx::query(
        "INSERT INTO monitored_domains(domain,added_at) VALUES
            ('tcp-trend.example','2026-10-01T00:00:00Z'),('other.example','2026-10-01T00:00:00Z')",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO check_history(domain,domain_id,checked_at,failure_stage,evidence,result_json)
         SELECT d.domain,d.domain_id,v.at::timestamptz,v.stage,v.evidence::jsonb,v.result::jsonb
         FROM (VALUES
             ('tcp-trend.example','2026-10-31T16:59:59Z','connect',NULL,NULL),
             ('tcp-trend.example','2026-10-31T17:00:00Z',NULL,'{\"timings_ms\":{\"tcp_ms\":0,\"dns_ms\":13}}',NULL),
             ('tcp-trend.example','2026-11-01T16:59:59Z','connect','{\"timings_ms\":{\"tcp_ms\":40},\"error_code\":\"CONNECT_TIMEOUT\"}',NULL),
             ('tcp-trend.example','2026-11-01T17:00:00Z',NULL,NULL,'{\"evidence\":{\"error_code\":\"CONNECT_FAILED\"}}'),
             ('tcp-trend.example','2026-11-02T01:00:00Z','tls','{\"timings_ms\":{\"tcp_ms\":20},\"error_code\":\"TLS_TIMEOUT\"}',NULL),
             ('tcp-trend.example','2026-11-02T02:00:00Z','dns','{\"timings_ms\":{\"dns_ms\":10},\"error_code\":\"DNS_FAILED\"}',NULL),
             ('tcp-trend.example','2026-11-02T03:00:00Z','policy','{\"timings_ms\":{\"tcp_ms\":null},\"error_code\":\"TARGET_NOT_ALLOWED\",\"ssl_error_code\":\"CONNECT_FAILED\"}',NULL),
             ('tcp-trend.example','2026-11-02T04:00:00Z',NULL,'{\"timings_ms\":{\"tcp_ms\":-1}}',NULL),
             ('tcp-trend.example','2026-11-03T01:00:00Z',NULL,NULL,NULL),
             ('tcp-trend.example','2026-11-04T01:00:00Z',NULL,'{\"timings_ms\":{\"tcp_ms\":null}}',NULL),
             ('tcp-trend.example','2026-11-30T17:00:00Z','connect',NULL,NULL),
             ('other.example','2026-11-02T01:00:00Z','connect',NULL,NULL)
         ) v(domain,at,stage,evidence,result) JOIN monitored_domains d USING(domain)",
    ).execute(&pool).await.unwrap();

    let path = "/timeseries/TCP-TREND.EXAMPLE./tcp?year=2026&month=11";
    assert_eq!(
        request(&router, "GET", path, None).await.0,
        StatusCode::UNAUTHORIZED
    );
    let (status, body) = request(&router, "GET", path, Some(&operator)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["domain"], "tcp-trend.example");
    assert_eq!(body["timezone"], "Asia/Jakarta");
    assert_eq!(body["period_start"], "2026-10-31T17:00:00Z");
    assert_eq!(body["period_end"], "2026-11-30T17:00:00Z");
    assert_eq!(body["observations"], 9);
    assert_eq!(body["evidence_count"], 8);
    assert_eq!(body["failure_count"], 2);
    assert_eq!(body["duration_count"], 3);
    let days = body["days"].as_array().unwrap();
    assert_eq!(days.len(), 30);
    assert_eq!(days[0]["day"], "2026-11-01");
    assert_eq!(days[0]["avg_ms"], 20.0);
    assert_eq!(days[0]["duration_count"], 2);
    assert_eq!(days[0]["failure_count"], 1);
    assert_eq!(days[1]["avg_ms"], 20.0);
    assert_eq!(days[1]["duration_count"], 1);
    assert_eq!(days[1]["failure_count"], 1);
    assert!(days[2]["avg_ms"].is_null() && days[2]["failure_count"].is_null());
    assert!(days[3]["avg_ms"].is_null());
    assert_eq!(days[3]["failure_count"], 0);
    assert_eq!(days[4]["observations"], 0);
    assert!(days[4]["failure_count"].is_null());

    let (status, dns) = request(
        &router,
        "GET",
        "/timeseries/tcp-trend.example/dns?year=2026&month=11",
        Some(&operator),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(dns["failure_count"], 1);
    assert_eq!(dns["duration_count"], 2);
    assert_eq!(dns["days"][0]["avg_ms"], 13.0);
    let (status, empty) = request(
        &router,
        "GET",
        "/timeseries/tcp-trend.example/tcp?year=2026&month=9",
        Some(&operator),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(empty["duration_count"], 0);
    assert!(empty["failure_count"].is_null());

    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}

#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL database"]
async fn tls_trend_counts_https_handshake_failures_even_after_http_fallback() {
    let (admin, pool, schema, router, _, operator) = isolated().await;
    sqlx::query(
        "INSERT INTO monitored_domains(domain,added_at) VALUES
            ('tls-trend.example','2026-10-01T00:00:00Z'),('other.example','2026-10-01T00:00:00Z')",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO check_history(domain,domain_id,checked_at,failure_stage,evidence,result_json)
         SELECT d.domain,d.domain_id,v.at::timestamptz,v.stage,v.evidence::jsonb,v.result::jsonb
         FROM (VALUES
             ('tls-trend.example','2026-10-31T16:59:59Z','tls',NULL,NULL),
             ('tls-trend.example','2026-10-31T17:00:00Z',NULL,'{\"timings_ms\":{\"tls_ms\":20}}',NULL),
             ('tls-trend.example','2026-11-01T16:59:59Z','tls','{\"timings_ms\":{\"tls_ms\":60},\"error_code\":\"TLS_TIMEOUT\",\"https_handshake_failed\":true}',NULL),
             ('tls-trend.example','2026-11-01T17:00:00Z',NULL,NULL,'{\"evidence\":{\"error_code\":\"TLS_VERIFICATION_FAILED\"}}'),
             ('tls-trend.example','2026-11-02T01:00:00Z',NULL,'{\"timings_ms\":{\"tls_ms\":40},\"https_handshake_failed\":true}','{\"http\":{\"online\":true,\"final_url\":\"http://tls-trend.example/\"}}'),
             ('tls-trend.example','2026-11-02T02:00:00Z','connect','{\"timings_ms\":{\"tcp_ms\":12},\"error_code\":\"CONNECT_FAILED\"}',NULL),
             ('tls-trend.example','2026-11-02T03:00:00Z',NULL,'{\"timings_ms\":{\"tls_ms\":null},\"ssl_failure_stage\":\"tls\",\"ssl_error_code\":\"TLS_TIMEOUT\"}',NULL),
             ('tls-trend.example','2026-11-02T04:00:00Z',NULL,'{\"timings_ms\":{\"tls_ms\":null}}','{\"http\":{\"final_url\":\"http://tls-trend.example/\"}}'),
             ('tls-trend.example','2026-11-03T01:00:00Z',NULL,NULL,NULL),
             ('tls-trend.example','2026-11-04T01:00:00Z',NULL,'{\"timings_ms\":{\"tls_ms\":0}}',NULL),
             ('tls-trend.example','2026-11-30T17:00:00Z','tls',NULL,NULL),
             ('other.example','2026-11-02T01:00:00Z','tls',NULL,NULL)
         ) v(domain,at,stage,evidence,result) JOIN monitored_domains d USING(domain)",
    ).execute(&pool).await.unwrap();

    let path = "/timeseries/TLS-TREND.EXAMPLE./tls?year=2026&month=11";
    assert_eq!(
        request(&router, "GET", path, None).await.0,
        StatusCode::UNAUTHORIZED
    );
    let (status, body) = request(&router, "GET", path, Some(&operator)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["domain"], "tls-trend.example");
    assert_eq!(body["timezone"], "Asia/Jakarta");
    assert_eq!(body["period_start"], "2026-10-31T17:00:00Z");
    assert_eq!(body["period_end"], "2026-11-30T17:00:00Z");
    assert_eq!(body["observations"], 9);
    assert_eq!(body["evidence_count"], 5);
    assert_eq!(body["failure_count"], 3);
    assert_eq!(body["duration_count"], 4);
    let days = body["days"].as_array().unwrap();
    assert_eq!(days.len(), 30);
    assert_eq!(days[0]["day"], "2026-11-01");
    assert_eq!(days[0]["avg_ms"], 40.0);
    assert_eq!(days[0]["failure_count"], 1);
    assert_eq!(days[1]["avg_ms"], 40.0);
    assert_eq!(days[1]["duration_count"], 1);
    assert_eq!(days[1]["failure_count"], 2);
    assert!(days[2]["avg_ms"].is_null() && days[2]["failure_count"].is_null());
    assert_eq!(days[3]["avg_ms"], 0.0);
    assert_eq!(days[3]["failure_count"], 0);
    let (status, empty) = request(
        &router,
        "GET",
        "/timeseries/tls-trend.example/tls?year=2026&month=9",
        Some(&operator),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(empty["duration_count"], 0);
    assert!(empty["failure_count"].is_null());

    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}

#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL database"]
async fn ttfb_trend_preserves_measured_values_and_missing_samples_in_wib() {
    let (admin, pool, schema, router, _, operator) = isolated().await;
    sqlx::query(
        "INSERT INTO monitored_domains(domain,added_at) VALUES
            ('ttfb-trend.example','2026-10-01T00:00:00Z'),('other.example','2026-10-01T00:00:00Z')",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO check_history(domain,domain_id,checked_at,http_latency_ms,failure_stage,evidence,result_json)
         SELECT d.domain,d.domain_id,v.at::timestamptz,750,v.stage,v.evidence::jsonb,v.result::jsonb
         FROM (VALUES
             ('ttfb-trend.example','2026-10-31T16:59:59Z',NULL,'{\"timings_ms\":{\"ttfb_ms\":500}}',NULL),
             ('ttfb-trend.example','2026-10-31T17:00:00Z',NULL,'{\"timings_ms\":{\"ttfb_ms\":12,\"dns_ms\":25,\"tcp_ms\":50}}',NULL),
             ('ttfb-trend.example','2026-11-01T16:59:59Z','body','{\"timings_ms\":{\"ttfb_ms\":24,\"download_ms\":200}}',NULL),
             ('ttfb-trend.example','2026-11-01T17:00:00Z',NULL,NULL,'{\"evidence\":{\"timings_ms\":{\"ttfb_ms\":7.125}}}'),
             ('ttfb-trend.example','2026-11-03T00:00:00Z','header','{\"timings_ms\":{\"ttfb_ms\":null},\"error_code\":\"HEADER_TIMEOUT\"}',NULL),
             ('ttfb-trend.example','2026-11-03T01:00:00Z',NULL,'{\"timings_ms\":{\"ttfb_ms\":-1}}',NULL),
             ('ttfb-trend.example','2026-11-03T02:00:00Z',NULL,'{\"timings_ms\":{\"ttfb_ms\":\"18\"}}',NULL),
             ('ttfb-trend.example','2026-11-03T03:00:00Z',NULL,NULL,NULL),
             ('ttfb-trend.example','2026-11-30T17:00:00Z',NULL,'{\"timings_ms\":{\"ttfb_ms\":600}}',NULL),
             ('other.example','2026-11-01T00:00:00Z',NULL,'{\"timings_ms\":{\"ttfb_ms\":900}}',NULL)
         ) v(domain,at,stage,evidence,result) JOIN monitored_domains d USING(domain)",
    ).execute(&pool).await.unwrap();

    let path = "/timeseries/TTFB-TREND.EXAMPLE./ttfb?year=2026&month=11";
    assert_eq!(
        request(&router, "GET", path, None).await.0,
        StatusCode::UNAUTHORIZED
    );
    let (status, body) = request(&router, "GET", path, Some(&operator)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["domain"], "ttfb-trend.example");
    assert_eq!(body["timezone"], "Asia/Jakarta");
    assert_eq!(body["period_start"], "2026-10-31T17:00:00Z");
    assert_eq!(body["period_end"], "2026-11-30T17:00:00Z");
    assert_eq!(body["observations"], 7);
    assert_eq!(body["duration_count"], 3);
    assert_eq!(body["evidence_count"], 3);
    assert!(body["failure_count"].is_null());
    let days = body["days"].as_array().unwrap();
    assert_eq!(days.len(), 30);
    assert_eq!(days[0]["avg_ms"], 18.0);
    assert_eq!(days[0]["duration_count"], 2);
    assert!(days[0]["failure_count"].is_null());
    assert_eq!(days[1]["avg_ms"], 7.125);
    assert_eq!(days[2]["observations"], 4);
    assert_eq!(days[2]["duration_count"], 0);
    assert!(days[2]["avg_ms"].is_null());
    assert_eq!(days[3]["observations"], 0);
    assert!(days[3]["avg_ms"].is_null());

    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}

#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL database"]
async fn sla_target_revisions_preserve_prior_periods_and_reject_concurrent_overwrites() {
    use chrono::{Datelike, Duration, Months, Utc};
    let (admin, pool, schema, router, administrator, operator) = isolated().await;
    let domain_id: Uuid = sqlx::query_scalar(
        "INSERT INTO monitored_domains(domain,added_at) VALUES('target.example',now()) RETURNING domain_id",
    ).fetch_one(&pool).await.unwrap();
    let path = "/sla/TARGET.EXAMPLE./target";
    let put = |token: String, body: Value| {
        let router = router.clone();
        async move {
            let response = router
                .oneshot(
                    Request::put(path)
                        .header("content-type", "application/json")
                        .header("authorization", format!("Bearer {token}"))
                        .body(Body::from(body.to_string()))
                        .unwrap(),
                )
                .await
                .unwrap();
            let status = response.status();
            let bytes = to_bytes(response.into_body(), 1_048_576).await.unwrap();
            (status, serde_json::from_slice::<Value>(&bytes).unwrap())
        }
    };
    let (status, unset) = request(&router, "GET", path, Some(&operator)).await;
    assert_eq!(status, StatusCode::OK);
    assert!(unset["current"].is_null());
    assert_eq!(
        put(operator.clone(), json!({"target_pct":99.95})).await.0,
        StatusCode::FORBIDDEN
    );
    for invalid in [0.0, 100.01, 99.99999] {
        assert_eq!(
            put(administrator.clone(), json!({"target_pct":invalid}))
                .await
                .0,
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }
    let (status, original) = put(administrator.clone(), json!({"target_pct":99.95})).await;
    assert_eq!(status, StatusCode::OK);
    let first_effective: chrono::DateTime<Utc> = original["current"]["effective_from"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    let first = app_mon_backend::analytics::sla_report(
        &pool,
        "target.example",
        first_effective - Duration::seconds(1),
        first_effective,
    )
    .await
    .unwrap();
    assert!(first["sla_target_pct"].is_null());
    assert_eq!(first["sla_target_periods"].as_array().unwrap().len(), 1);
    assert!(first["sla_target_periods"][0]["target_pct"].is_null());

    let now = Utc::now();
    let previous_month = now
        .with_timezone(&chrono_tz::Asia::Jakarta)
        .date_naive()
        .checked_sub_months(Months::new(1))
        .unwrap();
    let (start, end) = app_mon_backend::analytics::month_period(
        Some(previous_month.year()),
        Some(previous_month.month()),
        now,
    )
    .unwrap();
    let pivot = start + Duration::days(10);
    sqlx::query(
        "INSERT INTO monitor_sla_target_versions(domain_id,target_ppm,effective_from,author_user_id)
         VALUES($1,999000,$2,gen_random_uuid()),($1,999500,$3,gen_random_uuid())",
    ).bind(domain_id).bind(start-Duration::days(1)).bind(pivot).execute(&pool).await.unwrap();
    let report_path = format!(
        "/sla/target.example?year={}&month={}",
        previous_month.year(),
        previous_month.month()
    );
    let (status, before) = request(&router, "GET", &report_path, Some(&operator)).await;
    assert_eq!(status, StatusCode::OK);
    assert!(before["sla_target_pct"].is_null());
    assert_eq!(
        before["sla_target_periods"],
        json!([
            {"target_pct":99.9,"period_start":start,"period_end":pivot},
            {"target_pct":99.95,"period_start":pivot,"period_end":end}
        ])
    );

    let revision = &original["current"]["revision"];
    let unchanged = put(
        administrator.clone(),
        json!({"target_pct":99.95,"expected_revision":revision}),
    )
    .await;
    assert_eq!(unchanged.0, StatusCode::OK);
    assert_eq!(unchanged.1, original);
    let (a, b) = tokio::join!(
        put(
            administrator.clone(),
            json!({"target_pct":99.99,"expected_revision":revision})
        ),
        put(
            administrator.clone(),
            json!({"target_pct":99.75,"expected_revision":revision})
        ),
    );
    let ((won, updated), (lost, conflict)) = if a.0 == StatusCode::OK {
        (a, b)
    } else {
        (b, a)
    };
    assert_eq!(won, StatusCode::OK);
    assert_eq!(lost, StatusCode::CONFLICT);
    assert_eq!(conflict["code"], "SLA_TARGET_CHANGED");
    let effective: chrono::DateTime<Utc> = updated["current"]["effective_from"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    assert!(effective > first_effective);
    let split = app_mon_backend::analytics::sla_report(
        &pool,
        "target.example",
        first_effective,
        effective + Duration::microseconds(1),
    )
    .await
    .unwrap();
    assert_eq!(split["sla_target_periods"][0]["target_pct"], 99.95);
    assert_eq!(
        split["sla_target_periods"][0]["period_end"],
        updated["current"]["effective_from"]
    );
    assert_eq!(
        split["sla_target_periods"][1]["target_pct"],
        updated["current"]["target_pct"]
    );
    let (_, after) = request(&router, "GET", &report_path, Some(&operator)).await;
    assert_eq!(after["sla_target_periods"], before["sla_target_periods"]);
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE object_id='target.example' AND action='sla.target.update'",
    ).fetch_one(&pool).await.unwrap();
    assert_eq!(count, 2);
    let pdf = router
        .clone()
        .oneshot(
            Request::get(format!(
                "/report/sla/pdf?domain=target.example&year={}&month={}&include=all",
                previous_month.year(),
                previous_month.month(),
            ))
            .header("authorization", format!("Bearer {operator}"))
            .body(Body::empty())
            .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(pdf.status(), StatusCode::OK);
    let bytes = to_bytes(pdf.into_body(), 1_048_576).await.unwrap();
    let content = String::from_utf8_lossy(&bytes);
    assert!(
        content.contains("SLA target %")
            && content.contains("99.9000")
            && content.contains("99.9500")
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
async fn downtime_tolerance_weights_target_periods_and_flags_confirmed_excess() {
    use chrono::{DateTime, Duration, Utc};
    let (admin, pool, schema, router, _, operator) = isolated().await;
    let start = "2026-10-31T17:00:00Z".parse::<DateTime<Utc>>().unwrap();
    sqlx::query(
        "INSERT INTO monitored_domains(domain,added_at) VALUES
            ('budget.example',$1),('unset.example',$1),('exact.example',$1)",
    )
    .bind(start)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO monitor_lifecycle_events
            (domain_id,generation,effective_at,is_active,in_use,retired,interval_seconds,actor)
         SELECT domain_id,1,$1,true,true,false,60,'fixture' FROM monitored_domains
         UNION ALL SELECT domain_id,1,$1::timestamptz+interval '10 minutes',true,false,false,60,'fixture'
         FROM monitored_domains",
    ).bind(start).execute(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO monitor_sla_target_versions(domain_id,target_ppm,effective_from,author_user_id)
         SELECT domain_id,800000,$1,gen_random_uuid() FROM monitored_domains WHERE domain='budget.example'
         UNION ALL SELECT domain_id,900000,$1::timestamptz+interval '5 minutes',gen_random_uuid()
           FROM monitored_domains WHERE domain='budget.example'
         UNION ALL SELECT domain_id,1000000,$1,gen_random_uuid() FROM monitored_domains WHERE domain='exact.example'",
    ).bind(start).execute(&pool).await.unwrap();
    let maintenance: Uuid = sqlx::query_scalar(
        "INSERT INTO monitor_maintenance_schedules(id,scope,target,reason,mute,exclude_sla,recurrence,created_by)
         VALUES(gen_random_uuid(),'domain','budget.example','Fixture overlap',false,true,'once','fixture')
         RETURNING id",
    ).fetch_one(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO monitor_maintenance_targets(schedule_id,domain_id)
         SELECT $1,domain_id FROM monitored_domains WHERE domain='budget.example'",
    )
    .bind(maintenance)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO monitor_maintenance_windows(schedule_id,starts_at,ends_at)
         VALUES ($1,$2::timestamptz+interval '240 seconds',$2::timestamptz+interval '310 seconds'),
                ($1,$2::timestamptz+interval '280 seconds',$2::timestamptz+interval '360 seconds')",
    )
    .bind(maintenance)
    .bind(start)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO check_history(domain,domain_id,generation,checked_at,http_online)
         SELECT domain,domain_id,1,$1::timestamptz+n*interval '1 minute',domain='exact.example' OR n NOT IN (1,4,5,6)
         FROM monitored_domains CROSS JOIN generate_series(0,9) n
         WHERE domain IN ('budget.example','exact.example')",
    ).bind(start).execute(&pool).await.unwrap();

    let path = "/sla/budget.example?year=2026&month=11";
    let (status, report) = request(&router, "GET", path, Some(&operator)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(report["eligible_secs"], 480.0);
    assert_eq!(report["maintenance_excluded_secs"], 120.0);
    assert_eq!(report["downtime_secs"], 120.0);
    assert_eq!(
        report["error_budget"],
        json!({
            "allowed_secs":72.0,"used_secs":120.0,"remaining_secs":0.0,"used_pct":166.6667,
            "burn_rate":1.6667,"used_secs_per_eligible_hour":900.0,"partial_observations":false,
            "status":"exceeded","reason":null
        })
    );
    assert_eq!(
        report["downtime_tolerance"],
        json!({
            "status":"exceeded","reason":null,"allowed_secs":72.0,"remaining_secs":0.0,"excess_secs":48.0
        })
    );
    assert_eq!(report["error_budget_projection"]["status"], "period_closed");
    let mut connection = pool.acquire().await.unwrap();
    let in_progress = app_mon_backend::analytics::monthly_sla_report_on(
        &mut connection,
        "budget.example",
        start,
        start + Duration::minutes(9),
    )
    .await
    .unwrap();
    drop(connection);
    let projection = &in_progress["error_budget_projection"];
    assert_eq!(projection["reason"], "insufficient_observations");
    assert_eq!(projection["period_end"], json!(start + Duration::days(30)));
    assert!(projection["projected_exhaustion_at"].is_null());
    let (_, unset) = request(
        &router,
        "GET",
        "/sla/unset.example?year=2026&month=11",
        Some(&operator),
    )
    .await;
    assert_eq!(unset["downtime_tolerance"]["status"], "unavailable");
    assert_eq!(unset["downtime_tolerance"]["reason"], "missing_sla_target");
    assert!(unset["downtime_tolerance"]["remaining_secs"].is_null());
    let (_, exact) = request(
        &router,
        "GET",
        "/sla/exact.example?year=2026&month=11",
        Some(&operator),
    )
    .await;
    assert_eq!(exact["downtime_tolerance"]["status"], "at_limit");
    assert_eq!(exact["downtime_tolerance"]["allowed_secs"], 0.0);
    assert_eq!(exact["downtime_tolerance"]["excess_secs"], 0.0);
    assert_eq!(exact["error_budget"]["used_secs"], 0.0);
    assert!(exact["error_budget"]["burn_rate"].is_null());
    assert!(exact["error_budget"]["used_pct"].is_null());
    assert!(unset["error_budget"]["used_secs"].is_null());
    assert!(unset["error_budget"]["remaining_secs"].is_null());

    let pdf = router
        .clone()
        .oneshot(
            Request::get("/report/sla/pdf?domain=budget.example&year=2026&month=11&include=all")
                .header("authorization", format!("Bearer {operator}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(pdf.status(), StatusCode::OK);
    let bytes = to_bytes(pdf.into_body(), 1_048_576).await.unwrap();
    let content = String::from_utf8_lossy(&bytes);
    assert!(
        content.contains("No-data seconds")
            && content.contains("Healthy seconds")
            && content.contains("Down seconds")
    );
    assert!(content.contains("Budget used s") && content.contains("Budget left s"));
    assert!(content.contains("Budget projection") && content.contains("Period closed"));
    assert!(content.contains("Budget burn x") && content.contains("1.6667"));
    assert!(content.contains("Allowed downtime s") && content.contains("72.0000"));
    assert!(
        content.contains("Excess downtime s")
            && content.contains("48.0000")
            && content.contains("exceeded")
    );

    sqlx::query(
        "UPDATE check_history SET http_online=true WHERE domain='budget.example' AND checked_at=$1",
    )
    .bind(start + Duration::minutes(6))
    .execute(&pool)
    .await
    .unwrap();
    let (_, within) = request(&router, "GET", path, Some(&operator)).await;
    assert_eq!(within["downtime_tolerance"]["status"], "within");
    assert_eq!(within["downtime_tolerance"]["remaining_secs"], 12.0);
    sqlx::query("DELETE FROM check_history WHERE domain='budget.example' AND checked_at>=$1")
        .bind(start + Duration::minutes(7))
        .execute(&pool)
        .await
        .unwrap();
    let (_, uncertain) = request(&router, "GET", path, Some(&operator)).await;
    assert_eq!(uncertain["unknown_secs"], 120.0);
    assert_eq!(uncertain["error_budget"]["partial_observations"], true);
    assert_eq!(uncertain["error_budget"]["used_secs"], 60.0);
    assert_eq!(uncertain["error_budget"]["remaining_secs"], 12.0);
    assert_eq!(uncertain["error_budget"]["burn_rate"], 0.8333);
    assert_eq!(
        uncertain["error_budget"]["used_secs_per_eligible_hour"],
        450.0
    );
    assert_eq!(uncertain["observed_secs"], 360.0);
    assert_eq!(uncertain["coverage_pct"], 75.0);
    assert_eq!(
        uncertain["no_data_periods"],
        json!([{
            "period_start":start+Duration::minutes(8),"period_end":start+Duration::minutes(10),
            "duration_secs":120.0,
        }])
    );
    assert_eq!(uncertain["downtime_tolerance"]["status"], "uncertain");
    assert_eq!(
        uncertain["downtime_tolerance"]["reason"],
        "incomplete_observations"
    );
    assert_eq!(uncertain["downtime_tolerance"]["remaining_secs"], 12.0);

    let prior = "2026-09-30T17:00:00Z".parse::<DateTime<Utc>>().unwrap();
    sqlx::query(
        "INSERT INTO monitor_lifecycle_events
            (domain_id,generation,effective_at,is_active,in_use,retired,interval_seconds,actor)
         SELECT domain_id,1,$1::timestamptz,true,true,false,60,'fixture' FROM monitored_domains WHERE domain='budget.example'
         UNION ALL SELECT domain_id,1,$1::timestamptz+interval '2 minutes',true,false,false,60,'fixture'
         FROM monitored_domains WHERE domain='budget.example'",
    ).bind(prior).execute(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO monitor_sla_target_versions(domain_id,target_ppm,effective_from,author_user_id)
         SELECT domain_id,950000,$1,gen_random_uuid() FROM monitored_domains WHERE domain='budget.example'",
    ).bind(prior).execute(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO check_history(domain,domain_id,generation,checked_at,http_online)
         SELECT domain,domain_id,1,$1,true FROM monitored_domains WHERE domain='budget.example'",
    )
    .bind(prior)
    .execute(&pool)
    .await
    .unwrap();
    let compare = "/sla/budget.example/compare?baseline=2026-10&period=2026-11";
    let (status, comparison) = request(&router, "GET", compare, Some(&operator)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(comparison["timezone"], "Asia/Jakarta");
    assert_eq!(comparison["baseline"]["period_start"], json!(prior));
    assert_eq!(comparison["baseline"]["coverage_pct"], 100.0);
    assert_eq!(
        comparison["baseline"]["sla_target_periods"][0]["target_pct"],
        95.0
    );
    assert_eq!(comparison["period"]["coverage_pct"], 75.0);
    assert_eq!(
        comparison["period"]["sla_target_periods"],
        uncertain["sla_target_periods"]
    );
    assert_eq!(comparison["period"]["maintenance_excluded_secs"], 120.0);
    assert_eq!(
        comparison["delta"],
        json!({"availability_pp":-16.6667,"coverage_pp":-25.0})
    );
    assert_eq!(
        comparison["method"]["coverage"],
        "known time / eligible time"
    );
    let (_, empty) = request(
        &router,
        "GET",
        "/sla/budget.example/compare?baseline=2026-09&period=2026-11",
        Some(&operator),
    )
    .await;
    assert!(empty["baseline"]["coverage_pct"].is_null());
    assert!(empty["delta"]["coverage_pp"].is_null() && empty["delta"]["availability_pp"].is_null());
    assert_eq!(
        request(
            &router,
            "GET",
            "/sla/budget.example/compare?baseline=2026-11&period=2026-11",
            Some(&operator)
        )
        .await
        .0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        request(&router, "GET", compare, None).await.0,
        StatusCode::UNAUTHORIZED
    );

    sqlx::query(
        "UPDATE check_history SET http_latency_ms=CASE WHEN checked_at<$1 THEN 100 ELSE 200 END
         WHERE domain='budget.example'",
    )
    .bind(start)
    .execute(&pool)
    .await
    .unwrap();
    let (status, equal) = request(
        &router,
        "GET",
        &format!("{compare}&equal_duration=true"),
        Some(&operator),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(equal["equal_duration"], true);
    assert_eq!(equal["duration_secs"], 2_592_000.0);
    assert_eq!(
        equal["baseline"]["period_end"],
        json!(prior + Duration::days(30))
    );
    assert_eq!(
        equal["period"]["period_end"],
        json!(start + Duration::days(30))
    );
    assert_eq!(equal["baseline"]["p95_latency_ms"], 100.0);
    assert_eq!(equal["period"]["p95_latency_ms"], 200.0);
    assert_eq!(
        equal["changes"]["p95_latency_ms"],
        json!({"absolute":100.0,"relative_pct":100.0})
    );
    assert_eq!(
        equal["changes"]["coverage_pct"],
        json!({"absolute":-25.0,"relative_pct":-25.0})
    );
    assert_eq!(
        equal["changes"]["known_down_secs"],
        json!({"absolute":60.0,"relative_pct":null})
    );
    let (_, empty) = request(
        &router,
        "GET",
        "/sla/budget.example/compare?baseline=2026-09&period=2026-11&equal_duration=true",
        Some(&operator),
    )
    .await;
    assert_eq!(
        empty["changes"]["p95_latency_ms"],
        json!({"absolute":null,"relative_pct":null})
    );
    assert_eq!(
        empty["changes"]["known_down_secs"],
        json!({"absolute":null,"relative_pct":null})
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
async fn monthly_incident_recap_clips_durations_and_reports_only_verified_causes() {
    let (admin, pool, schema, router, _, operator) = isolated().await;
    sqlx::query(
        "INSERT INTO monitored_domains(domain,added_at) VALUES
            ('recap.example','2026-10-01T00:00:00Z'),('other.example','2026-10-01T00:00:00Z')",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO monitor_incidents(incident_id,domain_id,domain,opening_generation,opening_seq,
            opened_at,trigger_reason,resolved,resolved_at,severity,
            rca_status,rca_body,rca_updated_by_user_id,rca_updated_by,rca_updated_at)
         SELECT gen_random_uuid(),d.domain_id,d.domain,1,v.seq,v.opened::timestamptz,
            'Observed trigger only',v.closed IS NOT NULL,v.closed::timestamptz,v.severity,
            v.rca_status,v.cause,gen_random_uuid(),'owner',now()
         FROM (VALUES
             ('recap.example',1,'2026-10-31T16:55:00Z','2026-10-31T17:02:00Z','high','verified','Verified database outage'),
             ('recap.example',2,'2026-11-30T16:58:00Z',NULL,'low','suspected','Unconfirmed private theory'),
             ('other.example',1,'2026-11-29T01:00:00Z',NULL,'critical','verified','Other domain cause')
         ) v(domain,seq,opened,closed,severity,rca_status,cause) JOIN monitored_domains d USING(domain)",
    ).execute(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO incidents(domain,started_at,resolved,trigger_reason)
         VALUES('recap.example','2026-11-20T00:00:00Z',false,'legacy trigger only')",
    )
    .execute(&pool)
    .await
    .unwrap();
    let (status, report) = request(
        &router,
        "GET",
        "/sla/recap.example?year=2026&month=11",
        Some(&operator),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        report["incident_summary_by_severity"],
        json!([
            {"severity":"high","count":1,"with_known_cause":1,"unknown_duration_count":0,"duration_secs":120.0},
            {"severity":"low","count":1,"with_known_cause":0,"unknown_duration_count":0,"duration_secs":120.0},
            {"severity":null,"count":1,"with_known_cause":0,"unknown_duration_count":1,"duration_secs":null},
        ])
    );
    assert_eq!(report["incidents"][0]["duration_secs"], 420.0);
    assert_eq!(
        report["incidents"][0]["known_cause"],
        "Verified database outage"
    );
    assert!(report["incidents"][1]["monthly_duration_secs"].is_null());
    assert!(!report.to_string().contains("Unconfirmed private theory"));
    assert!(!report.to_string().contains("Other domain cause"));
    let pdf = router
        .clone()
        .oneshot(
            Request::get(
                "/report/sla/pdf?domain=recap.example&year=2026&month=11&include=incidents",
            )
            .header("authorization", format!("Bearer {operator}"))
            .body(Body::empty())
            .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(pdf.status(), StatusCode::OK);
    let bytes = to_bytes(pdf.into_body(), 1_048_576).await.unwrap();
    let content = String::from_utf8_lossy(&bytes);
    assert!(
        content.contains("Verified database outage")
            && !content.contains("Unconfirmed private theory")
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
async fn monthly_repair_and_acknowledgement_metrics_use_explicit_period_boundaries() {
    let (admin, pool, schema, router, _, operator) = isolated().await;
    sqlx::query(
        "INSERT INTO monitored_domains(domain,added_at) VALUES('response.example','2026-10-01T00:00:00Z')",
    ).execute(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO monitor_incidents(incident_id,domain_id,domain,opening_generation,opening_seq,
            opened_at,trigger_reason,resolved,resolved_at,acknowledged_at,acknowledged_by_user_id,acknowledged_by)
         SELECT gen_random_uuid(),domain_id,domain,1,v.seq,v.opened::timestamptz,'fixture',true,v.closed::timestamptz,
            v.ack::timestamptz,CASE WHEN v.ack IS NOT NULL THEN gen_random_uuid() END,
            CASE WHEN v.ack IS NOT NULL THEN 'fixture' END
         FROM monitored_domains CROSS JOIN (VALUES
             (1,'2026-10-31T16:55:00Z','2026-10-31T17:02:00Z','2026-10-31T16:56:00Z'),
             (2,'2026-10-31T17:05:00Z','2026-10-31T17:06:30Z','2026-10-31T17:05:30Z'),
             (3,'2026-10-31T17:10:00Z','2026-10-31T17:12:00Z','2026-10-31T17:11:30Z'),
             (4,'2026-11-30T16:58:00Z','2026-11-30T17:01:00Z','2026-11-30T17:00:00Z'),
             (5,'2026-11-20T00:00:00Z','2026-11-20T00:03:00Z',NULL)
         ) v(seq,opened,closed,ack) WHERE domain='response.example'",
    ).execute(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO incidents(domain,started_at,resolved,resolved_at,trigger_reason)
         VALUES('response.example','2026-11-03T00:00:00Z',true,'2026-11-03T00:01:00Z','legacy')",
    )
    .execute(&pool)
    .await
    .unwrap();
    let (status, report) = request(
        &router,
        "GET",
        "/sla/response.example?year=2026&month=11",
        Some(&operator),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(report["mttr_secs"], 115.0);
    assert_eq!(report["mttr_sample_count"], 6);
    assert_eq!(report["mtta_secs"], 60.0);
    assert_eq!(report["mtta_sample_count"], 2);
    assert_eq!(report["unacknowledged_incident_count"], 2);
    assert_eq!(report["unknown_acknowledgement_count"], 1);
    let last = report["incidents"].as_array().unwrap().last().unwrap();
    assert_eq!(last["acknowledgement_status"], "unacknowledged");
    assert!(last["acknowledgement_secs"].is_null());
    let (_, following) = request(
        &router,
        "GET",
        "/sla/response.example?year=2026&month=12",
        Some(&operator),
    )
    .await;
    assert_eq!(
        following["incidents"][0]["acknowledgement_status"],
        "acknowledged"
    );
    assert!(following["mtta_secs"].is_null());
    assert_eq!(following["mtta_sample_count"], 0);
    let pdf = router
        .clone()
        .oneshot(
            Request::get("/report/sla/pdf?domain=response.example&year=2026&month=11&include=all")
                .header("authorization", format!("Bearer {operator}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(pdf.status(), StatusCode::OK);
    let bytes = to_bytes(pdf.into_body(), 1_048_576).await.unwrap();
    let content = String::from_utf8_lossy(&bytes);
    assert!(content.contains("MTTA seconds") && content.contains("60.0000"));
    assert!(content.contains("Without acknowledge") && content.contains("Acknowledge unknown"));
    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}

#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL database"]
async fn incident_pdf_uses_authorized_timeline_without_restricted_evidence() {
    let (admin, pool, schema, router, administrator, operator) = isolated().await;
    let did: Uuid = sqlx::query_scalar(
        "INSERT INTO monitored_domains(domain,added_at,monitoring_profile)
         VALUES('timeline.example',clock_timestamp(),'critical') RETURNING domain_id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    observed(&pool, did, 1, 1, false, 0.0).await;
    let id: Uuid = sqlx::query_scalar(
        "SELECT incident_id FROM monitor_incidents WHERE domain_id=$1 AND NOT resolved",
    )
    .bind(did)
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query(
        "UPDATE monitor_incidents SET first_failure_evidence='{\"marker\":\"restricted-fixture-only\"}',
         first_failure_evidence_expires_at=now()+interval '1 day' WHERE incident_id=$1",
    ).bind(id).execute(&pool).await.unwrap();
    let mut body = "Investigasi fixture ".to_string();
    body.push_str(&"日".repeat(1200));
    body.push_str(" tail-note-fixture");
    assert_eq!(
        command_request(
            &router,
            &format!("/incidents/{id}/notes"),
            Some(&operator),
            None,
            None,
            json!({"body":body})
        )
        .await
        .0,
        StatusCode::CREATED
    );
    assert_eq!(
        command_request(
            &router,
            &format!("/incidents/{id}/corrective-actions"),
            Some(&administrator),
            None,
            None,
            json!({"action":"Tindakan fixture","outcome":"Hasil fixture"})
        )
        .await
        .0,
        StatusCode::CREATED
    );
    observed(&pool, did, 2, 2, true, 0.0).await;
    observed(&pool, did, 3, 3, false, 0.0).await;
    let other: Uuid = sqlx::query_scalar(
        "SELECT incident_id FROM monitor_incidents WHERE domain_id=$1 AND NOT resolved",
    )
    .bind(did)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        command_request(
            &router,
            &format!("/incidents/{other}/notes"),
            Some(&operator),
            None,
            None,
            json!({"body":"other-incident-only"})
        )
        .await
        .0,
        StatusCode::CREATED
    );
    let fetch_pdf = |path: String, token: Option<String>| {
        let router = router.clone();
        async move {
            let mut request = Request::get(path);
            if let Some(token) = token {
                request = request.header("authorization", format!("Bearer {token}"));
            }
            router
                .oneshot(request.body(Body::empty()).unwrap())
                .await
                .unwrap()
        }
    };
    let url = format!("/report/incidents/{id}/pdf");
    assert_eq!(
        fetch_pdf(url.clone(), None).await.status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        request(
            &router,
            "GET",
            &format!("/incidents/{id}/evidence"),
            Some(&operator)
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    for token in [&operator, &administrator] {
        let pdf = fetch_pdf(url.clone(), Some(token.clone())).await;
        assert_eq!(pdf.status(), StatusCode::OK);
        assert_eq!(pdf.headers()["cache-control"], "no-store");
        assert_eq!(pdf.headers()["content-type"], "application/pdf");
        let data = to_bytes(pdf.into_body(), 2_097_152).await.unwrap();
        let text = String::from_utf8_lossy(&data);
        for marker in [
            "Observasi",
            "Konfirmasi",
            "Pulih",
            "Investigasi fixture",
            "Tindakan fixture",
            "tail-note-fixture",
        ] {
            assert!(text.contains(marker), "{marker}");
        }
        assert!(!text.contains("restricted-fixture-only"));
        assert!(!text.contains("other-incident-only"));
    }
    assert_eq!(
        fetch_pdf(
            format!("/report/incidents/{}/pdf", Uuid::new_v4()),
            Some(operator.clone())
        )
        .await
        .status(),
        StatusCode::NOT_FOUND
    );
    sqlx::query(
        "INSERT INTO monitor_incident_notes(incident_id,author_user_id,author,body)
         SELECT $1,gen_random_uuid(),'fixture','overflow' FROM generate_series(1,1001)",
    )
    .bind(id)
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        fetch_pdf(url, Some(operator)).await.status(),
        StatusCode::PAYLOAD_TOO_LARGE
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
async fn historical_latency_baseline_matches_wib_weekday_hour_and_requires_coverage() {
    let (admin, pool, schema, router, _, operator) = isolated().await;
    sqlx::query(
        "INSERT INTO monitored_domains(domain,added_at,generation) VALUES
            ('baseline.example','2026-10-01T00:00:00Z',2),('other.example','2026-10-01T00:00:00Z',2)",
    ).execute(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO monitor_lifecycle_events
            (domain_id,generation,effective_at,is_active,in_use,retired,interval_seconds,actor)
         SELECT domain_id,2,'2026-11-01T00:00:00Z',true,true,false,60,'fixture' FROM monitored_domains",
    ).execute(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO check_history(domain,domain_id,generation,checked_at,http_online,http_latency_ms)
         SELECT d.domain,d.domain_id,v.generation,v.at::timestamptz,v.online,v.ms
         FROM (VALUES
            ('baseline.example',2,'2026-12-14T03:00:00Z',true,9999),
            ('baseline.example',2,'2026-12-14T02:59:59Z',true,9999),
            ('baseline.example',2,'2026-12-14T04:00:00Z',true,9999),
            ('baseline.example',2,'2026-12-15T03:00:00Z',true,9999),
            ('baseline.example',1,'2026-12-07T03:55:00Z',true,9999),
            ('baseline.example',2,'2026-12-07T03:56:00Z',false,9999),
            ('baseline.example',2,'2026-12-14T03:50:00Z',true,9999),
            ('baseline.example',2,'2026-12-21T03:00:00Z',true,9999),
            ('other.example',2,'2026-12-07T03:58:00Z',true,9999)
         ) v(domain,generation,at,online,ms) JOIN monitored_domains d USING(domain)",
    ).execute(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO check_history(domain,domain_id,generation,checked_at,http_online,http_latency_ms)
         SELECT domain,domain_id,2,'2026-11-30T03:00:00Z'::timestamptz
                +week*interval '1 week'+sample*interval '10 minutes',true,(week*4+sample+1)*10
         FROM monitored_domains CROSS JOIN generate_series(0,2) week CROSS JOIN generate_series(0,3) sample
         WHERE domain='baseline.example'",
    ).execute(&pool).await.unwrap();
    let maintenance: Uuid = sqlx::query_scalar(
        "INSERT INTO monitor_maintenance_schedules(id,scope,target,reason,mute,exclude_sla,recurrence,created_by)
         VALUES(gen_random_uuid(),'domain','baseline.example','fixture',false,true,'once','fixture') RETURNING id",
    ).fetch_one(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO monitor_maintenance_targets(schedule_id,domain_id)
         SELECT $1,domain_id FROM monitored_domains WHERE domain='baseline.example'",
    )
    .bind(maintenance)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO monitor_maintenance_windows(schedule_id,starts_at,ends_at)
         VALUES($1,'2026-12-14T03:45:00Z','2026-12-14T04:00:00Z')",
    )
    .bind(maintenance)
    .execute(&pool)
    .await
    .unwrap();
    let path = "/timeseries/BASELINE.EXAMPLE./latency/baseline?at=2026-12-21T10:30:00%2B07:00";
    assert_eq!(
        request(&router, "GET", path, None).await.0,
        StatusCode::UNAUTHORIZED
    );
    let (status, baseline) = request(&router, "GET", path, Some(&operator)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(baseline["timezone"], "Asia/Jakarta");
    assert_eq!(baseline["weekday"], 0);
    assert_eq!(baseline["hour"], 10);
    assert_eq!(baseline["status"], "ready");
    assert_eq!(baseline["median_ms"], 65.0);
    assert_eq!(baseline["sample_count"], 12);
    assert_eq!(baseline["comparable_days"], 3);

    let (_, insufficient) = request(
        &router,
        "GET",
        "/timeseries/baseline.example/latency/baseline?at=2026-12-07T03:30:00Z",
        Some(&operator),
    )
    .await;
    assert_eq!(insufficient["status"], "insufficient");
    assert_eq!(insufficient["sample_count"], 4);
    assert!(insufficient["median_ms"].is_null());
    let (_, wrong_hour) = request(
        &router,
        "GET",
        "/timeseries/baseline.example/latency/baseline?at=2026-12-21T05:00:00Z",
        Some(&operator),
    )
    .await;
    assert_eq!(wrong_hour["sample_count"], 0);

    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}

#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL database"]
async fn deployment_comparison_aligns_windows_without_inferring_causation() {
    let (admin, pool, schema, router, _, operator) = isolated().await;
    let domain_id: Uuid = sqlx::query_scalar(
        "INSERT INTO monitored_domains(domain,added_at) VALUES('deploy.example','2026-11-26T22:00:00Z') RETURNING domain_id",
    ).fetch_one(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO monitor_lifecycle_events(domain_id,generation,effective_at,is_active,in_use,retired,interval_seconds,actor)
         VALUES($1,1,'2026-11-26T22:00:00Z',true,true,false,60,'fixture')",
    ).bind(domain_id).execute(&pool).await.unwrap();
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO monitor_incidents(incident_id,domain_id,domain,opening_generation,opening_seq,opened_at,trigger_reason)
         VALUES(gen_random_uuid(),$1,'deploy.example',1,1,'2026-11-27T00:00:00Z','fixture') RETURNING incident_id",
    ).bind(domain_id).fetch_one(&pool).await.unwrap();
    let marker: i64 = sqlx::query_scalar(
        "INSERT INTO monitor_incident_change_markers(incident_id,change_kind,version,note,author_user_id,author,occurred_at,recorded_at)
         VALUES($1,'deployment','v2','fixture',gen_random_uuid(),'fixture','2026-11-27T00:00:00Z',now()) RETURNING id",
    ).bind(id).fetch_one(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO check_history(domain,domain_id,generation,checked_at,http_online,http_latency_ms)
         SELECT 'deploy.example',$1,1,v.at::timestamptz,v.online,v.ms FROM (VALUES
             ('2026-11-26T23:58:00Z',true,100),
             ('2026-11-26T23:59:00Z',true,100),
             ('2026-11-27T00:00:00Z',false,NULL),
             ('2026-11-27T00:01:00Z',true,300),
             ('2026-11-27T01:00:00Z',false,900)
         ) v(at,online,ms)",
    ).bind(domain_id).execute(&pool).await.unwrap();
    let path = format!("/incidents/{id}/deployments/{marker}/compare?hours=1");
    assert_eq!(
        request(&router, "GET", &path, None).await.0,
        StatusCode::UNAUTHORIZED
    );
    let (status, report) = request(&router, "GET", &path, Some(&operator)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(report["duration_secs"], 3600.0);
    assert_eq!(report["before"]["period_end"], "2026-11-27T00:00:00Z");
    assert_eq!(
        report["after"]["period_start"],
        report["before"]["period_end"]
    );
    assert_eq!(report["after"]["period_end"], "2026-11-27T01:00:00Z");
    assert_eq!(report["before"]["availability_time_pct"], 100.0);
    assert_eq!(report["after"]["availability_time_pct"], 66.6667);
    assert_eq!(report["before"]["error_count"], 0);
    assert_eq!(report["after"]["error_count"], 1);
    assert_eq!(report["after"]["error_rate_pct"], 50.0);
    assert_eq!(report["before"]["started_incident_count"], 0);
    assert_eq!(report["after"]["started_incident_count"], 1);
    assert_eq!(
        report["changes"]["p95_latency_ms"],
        json!({"absolute":200.0,"relative_pct":200.0})
    );
    assert_eq!(report["interpretation"], "descriptive_only");
    let wrong = format!(
        "/incidents/{}/deployments/{marker}/compare?hours=1",
        Uuid::new_v4()
    );
    assert_eq!(
        request(&router, "GET", &wrong, Some(&operator)).await.0,
        StatusCode::NOT_FOUND
    );
    let recent: i64 = sqlx::query_scalar(
        "INSERT INTO monitor_incident_change_markers(incident_id,change_kind,version,note,author_user_id,author,occurred_at,recorded_at)
         VALUES($1,'deployment','v3','fixture',gen_random_uuid(),'fixture',now()-interval '2 minutes',now()) RETURNING id",
    ).bind(id).fetch_one(&pool).await.unwrap();
    let (_, shortened) = request(
        &router,
        "GET",
        &format!("/incidents/{id}/deployments/{recent}/compare?hours=24"),
        Some(&operator),
    )
    .await;
    assert_eq!(shortened["window_shortened"], true);
    assert!(shortened["before"]["error_rate_pct"].is_null());
    assert!(shortened["changes"]["p95_latency_ms"]["absolute"].is_null());

    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}

#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL database"]
async fn sla_calendar_applies_date_exceptions_without_rewriting_previous_months() {
    use chrono::{DateTime, Utc};
    let (admin, pool, schema, router, owner, reader) = isolated().await;
    let month: DateTime<Utc> = "2026-10-31T17:00:00Z".parse().unwrap();
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO monitored_domains(domain,added_at) VALUES('calendar.example',$1) RETURNING domain_id",
    ).bind(month).fetch_one(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO monitor_lifecycle_events
           (domain_id,generation,effective_at,is_active,in_use,retired,interval_seconds,actor)
         VALUES ($1,1,$2,true,false,false,60,'fixture'),
                ($1,1,'2026-11-02 13:00Z',true,true,false,60,'fixture'),
                ($1,1,'2026-11-02 17:00Z',true,false,false,60,'fixture')",
    )
    .bind(id)
    .bind(month)
    .execute(&pool)
    .await
    .unwrap();
    let calendar = json!({
        "timezone":"America/New_York","weekdays":[1,2,3,4,5],
        "hours":{"open_minute":540,"close_minute":660},
        "exceptions":{"2026-11-02":{"open_minute":570,"close_minute":630}}
    });
    let revision: Uuid = sqlx::query_scalar(
        "INSERT INTO monitor_sla_calendar_versions(domain_id,calendar,effective_from,author_user_id)
         VALUES ($1,$2,$3,gen_random_uuid()) RETURNING revision",
    ).bind(id).bind(&calendar).bind(month).fetch_one(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO monitor_sla_target_versions(domain_id,target_ppm,effective_from,author_user_id)
         VALUES ($1,990000,$2,gen_random_uuid())",
    ).bind(id).bind(month).execute(&pool).await.unwrap();
    let maintenance: Uuid = sqlx::query_scalar(
        "INSERT INTO monitor_maintenance_schedules(id,scope,target,reason,mute,exclude_sla,recurrence,created_by)
         VALUES(gen_random_uuid(),'domain','calendar.example','Fixture overlap',false,true,'once','fixture')
         RETURNING id",
    ).fetch_one(&pool).await.unwrap();
    sqlx::query("INSERT INTO monitor_maintenance_targets(schedule_id,domain_id) VALUES ($1,$2)")
        .bind(maintenance)
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO monitor_maintenance_windows(schedule_id,starts_at,ends_at)
                 VALUES ($1,'2026-11-02 14:15Z','2026-11-02 14:45Z')",
    )
    .bind(maintenance)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO check_history(domain,domain_id,generation,checked_at,http_online)
         SELECT 'calendar.example',$1,1,checked_at,
                checked_at >= '2026-11-02 15:00Z'::timestamptz AND checked_at < '2026-11-02 15:30Z'::timestamptz
         FROM generate_series('2026-11-02 13:00Z'::timestamptz,'2026-11-02 16:59Z'::timestamptz,
                              interval '1 minute') checked_at",
    ).bind(id).execute(&pool).await.unwrap();

    let path = "/sla/calendar.example?year=2026&month=11";
    let (status, report) = request(&router, "GET", path, Some(&reader)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(report["eligible_secs"], 2700.0);
    assert_eq!(report["downtime_secs"], 900.0);
    assert_eq!(report["unknown_secs"], 0.0);
    assert_eq!(report["maintenance_excluded_secs"], 1800.0);
    assert_eq!(report["calendar_excluded_secs"], 9900.0);
    assert_eq!(report["downtime_tolerance"]["allowed_secs"], 27.0);
    assert_eq!(
        report["sla_calendar_policy"]["periods"][0]["calendar"],
        calendar
    );
    let config_path = "/sla/calendar.example/calendar";
    let (status, config) = request(&router, "GET", config_path, Some(&reader)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(config["current"]["revision"], json!(revision));
    let put = |token: &str, body: Value| {
        let request = Request::put(config_path)
            .header("content-type", "application/json")
            .header("authorization", format!("Bearer {token}"))
            .body(Body::from(body.to_string()))
            .unwrap();
        router.clone().oneshot(request)
    };
    assert_eq!(
        put(
            &reader,
            json!({"calendar":null,"expected_revision":revision})
        )
        .await
        .unwrap()
        .status(),
        StatusCode::FORBIDDEN
    );
    let mut invalid = calendar.clone();
    invalid["timezone"] = json!("Invalid/Zone");
    assert_eq!(
        put(
            &owner,
            json!({"calendar":invalid,"expected_revision":revision})
        )
        .await
        .unwrap()
        .status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        put(
            &owner,
            json!({"calendar":null,"expected_revision":revision})
        )
        .await
        .unwrap()
        .status(),
        StatusCode::OK
    );
    assert_eq!(
        put(
            &owner,
            json!({"calendar":calendar,"expected_revision":revision})
        )
        .await
        .unwrap()
        .status(),
        StatusCode::CONFLICT
    );
    let (_, after) = request(&router, "GET", path, Some(&reader)).await;
    assert_eq!(report, after);

    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}

#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL database"]
async fn phase5_sla_reconciles_netwatch_and_runtime_history_with_pdf() {
    use chrono::{DateTime, Utc};
    let (admin, pool, schema, router, _, reader) = isolated().await;
    let start: DateTime<Utc> = "2026-10-31T17:00:00Z".parse().unwrap();
    sqlx::query(
        "INSERT INTO monitored_domains(domain,added_at)
         VALUES ('reconcile.example',$1),('no-observations.example',$1)",
    )
    .bind(start)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO monitor_lifecycle_events
            (domain_id,generation,effective_at,is_active,in_use,retired,interval_seconds,actor)
         SELECT domain_id,1,$1,true,true,false,60,'fixture' FROM monitored_domains
         UNION ALL
         SELECT domain_id,1,$1::timestamptz+interval '12 minutes',true,false,false,60,'fixture'
         FROM monitored_domains",
    )
    .bind(start)
    .execute(&pool)
    .await
    .unwrap();

    // Legacy input uses naive WIB times and has no monitor generation.
    let legacy_samples: (i64, i64) = sqlx::query_as(
        "WITH source(checked_at, online, latency) AS (
           VALUES (timestamp '2026-11-01 00:00:00',true,80.0),
                  (timestamp '2026-11-01 00:01:00',false,NULL)
         ), imported AS (
           INSERT INTO check_history(domain,domain_id,checked_at,http_online,http_latency_ms)
           SELECT domain,domain_id,checked_at AT TIME ZONE 'Asia/Jakarta',online,latency
           FROM monitored_domains CROSS JOIN source WHERE domain='reconcile.example'
           RETURNING http_online
         ) SELECT count(*),count(*) FILTER (WHERE http_online) FROM imported",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(legacy_samples, (2, 1));
    sqlx::query(
        "INSERT INTO incidents(domain,started_at,resolved,resolved_at,duration_secs,trigger_reason)
         VALUES ('reconcile.example',timestamp '2026-10-31 23:59:30' AT TIME ZONE 'Asia/Jakarta',
                 true,timestamp '2026-11-01 00:00:50' AT TIME ZONE 'Asia/Jakarta',81,'NetWatch fixture')",
    ).execute(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO check_history(domain,domain_id,generation,checked_at,http_online,http_latency_ms)
         SELECT domain,domain_id,1,$1::timestamptz+make_interval(secs=>offset_secs),online,latency
         FROM monitored_domains CROSS JOIN (VALUES(360,false,NULL),(540,true,100.0),(660,true,160.0))
            v(offset_secs,online,latency) WHERE domain='reconcile.example'",
    ).bind(start).execute(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO monitor_incidents(incident_id,domain_id,domain,opening_generation,opening_seq,
          opened_at,trigger_reason,resolved,resolved_at,acknowledged_at,acknowledged_by_user_id,acknowledged_by)
         SELECT gen_random_uuid(),domain_id,domain,1,seq,$1::timestamptz+make_interval(secs=>opened),'runtime fixture',
                true,$1::timestamptz+make_interval(secs=>closed),
                $1::timestamptz+make_interval(secs=>ack),CASE WHEN ack IS NOT NULL THEN gen_random_uuid() END,
                CASE WHEN ack IS NOT NULL THEN 'fixture' END
         FROM monitored_domains CROSS JOIN (VALUES(1,360,400,380),(2,420,451,NULL))
            v(seq,opened,closed,ack) WHERE domain='reconcile.example'",
    ).bind(start).execute(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO monitor_sla_target_versions(domain_id,target_ppm,effective_from,author_user_id)
         SELECT domain_id,ppm,$1::timestamptz+make_interval(secs=>offset_secs),gen_random_uuid()
         FROM monitored_domains CROSS JOIN (VALUES (900000,0),(950000,360)) v(ppm,offset_secs)
         WHERE domain='reconcile.example'",
    ).bind(start).execute(&pool).await.unwrap();
    let maintenance: Uuid = sqlx::query_scalar(
        "INSERT INTO monitor_maintenance_schedules(id,scope,target,reason,mute,exclude_sla,recurrence,created_by)
         VALUES(gen_random_uuid(),'domain','reconcile.example','Fixture overlap',false,true,'once','fixture')
         RETURNING id",
    ).fetch_one(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO monitor_maintenance_targets(schedule_id,domain_id)
                 SELECT $1,domain_id FROM monitored_domains WHERE domain='reconcile.example'",
    )
    .bind(maintenance)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO monitor_maintenance_windows(schedule_id,starts_at,ends_at)
                 VALUES ($1,$2::timestamptz+interval '40 seconds',$2::timestamptz+interval '100 seconds'),
                        ($1,$2::timestamptz+interval '80 seconds',$2::timestamptz+interval '130 seconds')")
        .bind(maintenance).bind(start).execute(&pool).await.unwrap();

    let (status, report) = request(
        &router,
        "GET",
        "/sla/reconcile.example?year=2026&month=11",
        Some(&reader),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    // Eligible 720 - union([40,100),[80,130)) = 630. Up 40+120+60,
    // down 50+120, and the two gaps are 180+60. MTTR clips the legacy incident.
    for (key, value) in [
        ("eligible_secs", 630.0),
        ("maintenance_excluded_secs", 90.0),
        ("observed_secs", 390.0),
        ("known_up_secs", 220.0),
        ("known_down_secs", 170.0),
        ("unknown_secs", 240.0),
        ("coverage_pct", 61.9048),
        ("availability_time_pct", 56.4103),
        ("uptime_pct", 75.0),
        ("mttr_secs", 40.3333),
        ("mtta_secs", 20.0),
        ("p50_latency_ms", 100.0),
        ("p95_latency_ms", 154.0),
        ("p99_latency_ms", 158.8),
    ] {
        assert_eq!(report[key].as_f64(), Some(value), "{key}");
    }
    assert_eq!(report["no_data_period_count"], 2);
    assert_eq!(report["raw_checks"], 5);
    assert_eq!(report["total_checks"], 4);
    assert_eq!(report["unacknowledged_incident_count"], 1);
    assert_eq!(report["mttr_sample_count"], 3);
    assert_eq!(report["mtta_sample_count"], 1);
    assert_eq!(report["downtime_tolerance"]["allowed_secs"], 45.0); // 270×10% + 360×5%
    assert_eq!(report["sla_target_periods"].as_array().unwrap().len(), 2);
    assert_eq!(report["incidents"][0]["source"], "legacy_import");
    assert_eq!(report["incidents"][0]["acknowledgement_status"], "unknown");
    assert_eq!(report["incidents"][0]["monthly_duration_secs"], 50.0);
    let (_, history) = request(
        &router,
        "GET",
        "/sla/reconcile.example/incidents",
        Some(&reader),
    )
    .await;
    let incidents = history["incidents"].as_array().unwrap();
    assert_eq!(incidents.len(), 3);
    assert_eq!(incidents[0]["source"], "monitoring");
    assert_eq!(incidents[0]["duration_secs"], 31);
    assert_eq!(incidents[2]["source"], "legacy_import");
    assert_eq!(incidents[2]["duration_secs"], 81); // Preserve stored NetWatch value in history.

    let (_, listing) = request(&router, "GET", "/sla?year=2026&month=11", Some(&reader)).await;
    assert_eq!(listing["domains"][1], report);
    let empty = &listing["domains"][0];
    assert_eq!(empty["domain"], "no-observations.example");
    assert_eq!(empty["coverage_pct"], 0.0);
    assert_eq!(empty["unknown_secs"], 720.0);
    for key in [
        "availability_time_pct",
        "uptime_pct",
        "mttr_secs",
        "mtta_secs",
        "p95_latency_ms",
    ] {
        assert!(empty[key].is_null(), "{key}");
    }

    let download = |query| {
        router.clone().oneshot(
            Request::get(format!("/report/sla/pdf?year=2026&month=11{query}"))
                .header("authorization", format!("Bearer {reader}"))
                .body(Body::empty())
                .unwrap(),
        )
    };
    let detailed = download("").await.unwrap();
    assert_eq!(detailed.status(), StatusCode::OK);
    let bytes = to_bytes(detailed.into_body(), 2_097_152).await.unwrap();
    let content = String::from_utf8_lossy(&bytes);
    for (label, value) in [
        ("Time availability %", "56.4103"),
        ("Time coverage %", "61.9048"),
        ("MTTR seconds", "40.3333"),
        ("MTTA seconds", "20.0000"),
        ("Latency P95 ms", "154.0000"),
        ("No-data seconds", "240.0000"),
        ("Allowed downtime s", "45.0000"),
        ("Without acknowledge", "1"),
        ("Latency P95 ms", "unknown"),
    ] {
        assert!(
            content
                .lines()
                .any(|line| line.contains(label) && line.contains(value)),
            "{label} {value}"
        );
    }
    let single = download("&domain=reconcile.example").await.unwrap();
    assert_eq!(single.status(), StatusCode::OK);
    let single = to_bytes(single.into_body(), 2_097_152).await.unwrap();
    let single_content = String::from_utf8_lossy(&single);
    assert!(content.contains("no-observations.example"));
    assert!(single_content.contains("reconcile.example"));
    assert!(!single_content.contains("no-observations.example"));
    for (label, key) in [
        ("Time availability %", "availability_time_pct"),
        ("Time coverage %", "coverage_pct"),
        ("MTTR seconds", "mttr_secs"),
        ("MTTA seconds", "mtta_secs"),
        ("Latency P95 ms", "p95_latency_ms"),
    ] {
        let value = format!("{:.4}", report[key].as_f64().unwrap());
        assert!(
            single_content
                .lines()
                .any(|line| line.contains(label) && line.contains(&value)),
            "{label} {value}"
        );
    }
    let summary = download("&include=sla").await.unwrap();
    assert_eq!(summary.status(), StatusCode::OK);
    let summary = to_bytes(summary.into_body(), 2_097_152).await.unwrap();
    assert!(String::from_utf8_lossy(&summary).lines().any(|line| {
        line.contains("reconcile.example")
            && line.contains("61.9048")
            && line.contains("56.4103")
            && line.contains("40.3333")
    }));
    if let Some(output) = std::env::var_os("APP_MON_PHASE5_FIXTURE_OUTPUT") {
        let output = std::path::PathBuf::from(output);
        std::fs::write(
            output.join("sla-list.json"),
            serde_json::to_vec(&listing).unwrap(),
        )
        .unwrap();
        std::fs::write(
            output.join("sla-detail.json"),
            serde_json::to_vec(&report).unwrap(),
        )
        .unwrap();
        std::fs::write(output.join("sla-domain.pdf"), &single).unwrap();
        std::fs::write(output.join("sla.pdf"), &bytes).unwrap();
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
async fn application_performance_pdf_reuses_percentiles_and_marks_important_changes() {
    let (admin, pool, schema, router, _, reader) = isolated().await;
    sqlx::raw_sql(
        "INSERT INTO monitored_domains(domain,added_at) VALUES('performance.example','2026-09-30 17:00Z'),
             ('empty.example','2026-09-30 17:00Z');
         INSERT INTO monitor_lifecycle_events
           (domain_id,generation,effective_at,is_active,in_use,retired,interval_seconds,actor)
         SELECT domain_id,1,'2026-09-30 17:00Z',true,true,false,60,'fixture' FROM monitored_domains;
         INSERT INTO check_history(domain,domain_id,generation,checked_at,http_online,http_latency_ms)
         SELECT domain,domain_id,1,start_at+make_interval(mins=>n),true,n*step
         FROM monitored_domains CROSS JOIN generate_series(1,5) n
         CROSS JOIN (VALUES ('2026-09-30 17:00Z'::timestamptz,10),('2026-10-31 17:00Z',20)) v(start_at,step)
         WHERE domain='performance.example';
         INSERT INTO check_history(domain,domain_id,generation,checked_at,http_online,http_latency_ms)
         SELECT domain,domain_id,1,checked_at,true,10000
         FROM monitored_domains CROSS JOIN (VALUES ('2026-10-30 17:00Z'::timestamptz),('2026-11-30 17:00Z')) v(checked_at)
         WHERE domain='performance.example';",
    ).execute(&pool).await.unwrap();

    let query = "/report/performance/pdf?domain=performance.example&year=2026&month=11";
    let (_, sla) = request(
        &router,
        "GET",
        "/sla/performance.example?year=2026&month=11",
        Some(&reader),
    )
    .await;
    assert_eq!(sla["p95_latency_ms"], 96.0);
    assert_eq!(sla["p99_latency_ms"], 99.2);
    assert_eq!(sla["latency_sample_count"], 5);
    let download = |path: &str, token: Option<&str>| {
        let mut builder = Request::get(path);
        if let Some(token) = token {
            builder = builder.header("authorization", format!("Bearer {token}"));
        }
        router.clone().oneshot(builder.body(Body::empty()).unwrap())
    };
    assert_eq!(
        download(query, None).await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
    let pdf = download(query, Some(&reader)).await.unwrap();
    assert_eq!(pdf.status(), StatusCode::OK);
    assert_eq!(pdf.headers()["content-type"], "application/pdf");
    let pdf = to_bytes(pdf.into_body(), 2_097_152).await.unwrap();
    let content = String::from_utf8_lossy(&pdf);
    for (label, value) in [
        ("Latency P50 ms", "60.0000"),
        ("Latency P95 ms", "96.0000"),
        ("Latency P99 ms", "99.2000"),
        ("48.0000 -> 96.0000", "PENTING"),
        ("2026-11-01", "P95 96.0000"),
        ("2026-11-02", "P95 unknown"),
        ("Availability", "data pembanding tidak cukup"),
    ] {
        assert!(
            content
                .lines()
                .any(|line| line.contains(label) && line.contains(value)),
            "{label} {value}"
        );
    }
    if let Some(output) = std::env::var_os("APP_MON_PHASE5_FIXTURE_OUTPUT") {
        std::fs::write(
            std::path::PathBuf::from(output).join("performance.pdf"),
            &pdf,
        )
        .unwrap();
    }
    let range = "start_date=2026-10-31&end_date=2026-11-01&as_of=2026-10-31T17%3A03%3A00Z";
    let (status, custom) = request(
        &router,
        "GET",
        &format!("/sla/performance.example?{range}"),
        Some(&reader),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(custom["period_start"], "2026-10-30T17:00:00Z");
    assert_eq!(custom["period_end"], "2026-10-31T17:03:00Z");
    assert_eq!(custom["latency_sample_count"], 3);
    assert_eq!(custom["p95_latency_ms"], 9004.0);
    assert!(custom.get("error_budget_projection").is_none());
    for endpoint in ["sla", "performance"] {
        let response = download(
            &format!("/report/{endpoint}/pdf?domain=performance.example&{range}"),
            Some(&reader),
        )
        .await
        .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = to_bytes(response.into_body(), 2_097_152).await.unwrap();
        let content = String::from_utf8_lossy(&bytes);
        assert!(content.contains("9004.0000"), "{endpoint}");
        assert!(
            content.contains("2026-10-31 00:00:00") && content.contains("2026-11-01 00:03:00"),
            "{endpoint}"
        );
    }
    for invalid in [
        "start_date=2026-10-31",
        "start_date=2026-10-31&end_date=2026-10-30",
        "start_date=2026-10-31&end_date=2026-12-01",
        "year=2026&month=11&start_date=2026-10-31&end_date=2026-11-01",
        "start_date=2026-10-31&end_date=2026-11-01&as_of=2026-10-31T16%3A59%3A00Z",
    ] {
        let path = format!("/sla/performance.example?{invalid}");
        let (status, _) = request(&router, "GET", &path, Some(&reader)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{invalid}");
        for endpoint in ["sla", "performance"] {
            let path = format!("/report/{endpoint}/pdf?domain=performance.example&{invalid}");
            assert_eq!(
                download(&path, Some(&reader)).await.unwrap().status(),
                StatusCode::UNPROCESSABLE_ENTITY,
                "{endpoint}: {invalid}"
            );
        }
    }
    let empty = download(
        "/report/performance/pdf?domain=empty.example&year=2026&month=11",
        Some(&reader),
    )
    .await
    .unwrap();
    assert_eq!(empty.status(), StatusCode::OK);
    let empty = to_bytes(empty.into_body(), 2_097_152).await.unwrap();
    assert!(
        String::from_utf8_lossy(&empty)
            .lines()
            .any(|line| line.contains("Latency P95 ms") && line.contains("unknown"))
    );
    for (path, status) in [
        (
            "/report/performance/pdf?year=2026&month=11",
            StatusCode::BAD_REQUEST,
        ),
        (
            "/report/performance/pdf?domain=performance.example&year=2026&month=13",
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            "/report/performance/pdf?domain=unregistered.example&year=2026&month=11",
            StatusCode::NOT_FOUND,
        ),
    ] {
        assert_eq!(
            download(path, Some(&reader)).await.unwrap().status(),
            status
        );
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
async fn http_distribution_partitions_eligible_samples_and_matches_pdf_exports() {
    use chrono::{DateTime, Utc};
    let (admin, pool, schema, router, _, reader) = isolated().await;
    let start: DateTime<Utc> = "2026-10-31T17:00:00Z".parse().unwrap();
    sqlx::query("INSERT INTO monitored_domains(domain,added_at) VALUES ('responses.example',$1),('empty.example',$1)")
        .bind(start).execute(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO monitor_lifecycle_events
                 (domain_id,generation,effective_at,is_active,in_use,retired,interval_seconds,actor)
                 SELECT domain_id,1,$1,true,true,false,60,'fixture' FROM monitored_domains",
    )
    .bind(start)
    .execute(&pool)
    .await
    .unwrap();
    let maintenance: Uuid = sqlx::query_scalar(
        "INSERT INTO monitor_maintenance_schedules(id,scope,target,reason,mute,exclude_sla,recurrence,created_by)
         VALUES(gen_random_uuid(),'domain','responses.example','Distribution fixture',false,true,'once','fixture')
         RETURNING id",
    ).fetch_one(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO monitor_maintenance_targets(schedule_id,domain_id)
                 SELECT $1,domain_id FROM monitored_domains WHERE domain='responses.example'",
    )
    .bind(maintenance)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO monitor_maintenance_windows(schedule_id,starts_at,ends_at)
                 VALUES ($1,$2::timestamptz+interval '6 minutes',$2::timestamptz+interval '7 minutes')")
        .bind(maintenance).bind(start).execute(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO check_history(domain,domain_id,generation,checked_at,http_online,http_status_code,http_error,evidence,result_json)
         SELECT domain,domain_id,v.generation,$1::timestamptz+make_interval(mins=>n),online,status,legacy_error,
                CASE WHEN primary_code IS NOT NULL THEN jsonb_build_object('error_code',primary_code) END,
                payload::jsonb
         FROM monitored_domains CROSS JOIN (VALUES
             (0,1,true,200,NULL,'BODY_TIMEOUT',NULL),
             (1,1,true,302,NULL,NULL,NULL),
             (2,1,true,404,NULL,NULL,NULL),
             (3,1,false,504,NULL,'DEADLINE_EXCEEDED',NULL),
             (4,1,false,NULL,NULL,'HEADER_TIMEOUT',NULL),
             (5,NULL,false,NULL,'Request timed out',NULL,NULL),
             (6,1,true,201,NULL,NULL,NULL),
             (7,1,false,NULL,NULL,'DNS_RESOLUTION_FAILED',NULL),
             (8,1,false,NULL,NULL,NULL,'{\"evidence\":{\"error_code\":\"TLS_VERIFICATION_FAILED\"}}'),
             (9,1,true,101,NULL,NULL,NULL),
             (10,1,NULL,NULL,NULL,NULL,NULL),
             (11,1,false,NULL,NULL,'CANCELLED',NULL),
             (12,0,false,503,NULL,NULL,NULL),
             (13,1,true,204,NULL,NULL,'{\"endpoints\":[{\"error\":\"ENDPOINT_TIMEOUT\"}]}'),
             (14,NULL,false,NULL,'opaque fixture error',NULL,NULL),
             (1440,1,true,200,NULL,NULL,NULL)
         ) v(n,generation,online,status,legacy_error,primary_code,payload) WHERE domain='responses.example'",
    ).bind(start).execute(&pool).await.unwrap();

    let range = "start_date=2026-11-01&end_date=2026-11-01";
    let (status, report) = request(
        &router,
        "GET",
        &format!("/sla/responses.example?{range}"),
        Some(&reader),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let distribution = &report["http_response_distribution"];
    assert_eq!(distribution["sample_count"], 13);
    assert_eq!(distribution["timeouts_with_status"], 2);
    let categories = &distribution["categories"];
    for (key, count) in [
        ("http_2xx", 2),
        ("http_3xx", 1),
        ("http_4xx", 1),
        ("http_5xx", 1),
        ("timeout", 2),
        ("no_response", 3),
        ("other_http_status", 1),
        ("unknown", 2),
    ] {
        assert_eq!(categories[key]["count"], count, "{key}");
    }
    assert_eq!(categories["no_response"]["pct"], 23.0769);
    let (_, empty) = request(
        &router,
        "GET",
        &format!("/sla/empty.example?{range}"),
        Some(&reader),
    )
    .await;
    assert_eq!(empty["http_response_distribution"]["sample_count"], 0);
    assert!(empty["http_response_distribution"]["categories"]["http_2xx"]["pct"].is_null());
    let (_, month) = request(
        &router,
        "GET",
        "/sla/responses.example?year=2026&month=11",
        Some(&reader),
    )
    .await;
    assert_eq!(month["http_response_distribution"]["sample_count"], 14);
    for endpoint in ["sla", "performance"] {
        let response = router
            .clone()
            .oneshot(
                Request::get(format!(
                    "/report/{endpoint}/pdf?domain=responses.example&{range}"
                ))
                .header("authorization", format!("Bearer {reader}"))
                .body(Body::empty())
                .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK, "{endpoint}");
        let bytes = to_bytes(response.into_body(), 2_097_152).await.unwrap();
        let content = String::from_utf8_lossy(&bytes);
        for (label, value) in [
            ("Sampel HTTP", "13 |"),
            ("HTTP 4xx", "1 | 7.6923%"),
            ("Timeout tanpa status", "2 | 15.3846%"),
            ("Tanpa respons lain", "3 | 23.0769%"),
            ("Timeout dengan status", "2 |"),
        ] {
            assert!(
                content
                    .lines()
                    .any(|line| line.contains(label) && line.contains(value)),
                "{endpoint}: {label}"
            );
        }
        assert!(!content.contains("opaque fixture error"), "{endpoint}");
    }

    if let Some(output) = std::env::var_os("APP_MON_PHASE5_FIXTURE_OUTPUT") {
        let output = std::path::PathBuf::from(output);
        std::fs::write(
            output.join("http-response.json"),
            serde_json::to_vec(&report).unwrap(),
        )
        .unwrap();
        std::fs::write(
            output.join("http-response-empty.json"),
            serde_json::to_vec(&empty).unwrap(),
        )
        .unwrap();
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
async fn hourly_heatmap_distinguishes_observed_zero_from_unknown_and_counts_incident_overlap() {
    use chrono::{DateTime, Utc};
    let (admin, pool, schema, router, _, reader) = isolated().await;
    let start: DateTime<Utc> = "2026-10-30T17:00:00Z".parse().unwrap();
    let domain_id: Uuid = sqlx::query_scalar(
        "INSERT INTO monitored_domains(domain,added_at) VALUES ('heatmap.example',$1) RETURNING domain_id",
    ).bind(start).fetch_one(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO monitor_lifecycle_events
         (domain_id,generation,effective_at,is_active,in_use,retired,interval_seconds,actor)
         VALUES($1,1,$2,true,true,false,3600,'fixture')",
    )
    .bind(domain_id)
    .bind(start)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO check_history(domain,domain_id,generation,checked_at,http_online,http_latency_ms)
         SELECT 'heatmap.example',$1,1,$2::timestamptz+make_interval(mins=>minute),online,latency
         FROM (VALUES(0,true,0.0),(75,false,100.0),(102,true,999.0),(105,false,300.0),(120,NULL,700.0)) sample(minute,online,latency)",
    ).bind(domain_id).bind(start).execute(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO monitor_incidents(incident_id,domain_id,domain,opening_generation,opening_seq,
           opened_at,trigger_reason,resolved,resolved_at)
         VALUES(gen_random_uuid(),$1,'heatmap.example',1,1,$2::timestamptz+interval '75 minutes',
            'fixture hour boundary',true,$2::timestamptz+interval '120 minutes')",
    )
    .bind(domain_id)
    .bind(start)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO incidents(domain,started_at,resolved,resolved_at,trigger_reason)
         VALUES('heatmap.example',$1::timestamptz+interval '23 hours 40 minutes',
            true,$1::timestamptz+interval '24 hours 20 minutes','fixture imported midnight')",
    )
    .bind(start)
    .execute(&pool)
    .await
    .unwrap();
    let schedule: Uuid = sqlx::query_scalar(
        "INSERT INTO monitor_maintenance_schedules(id,scope,target,reason,mute,exclude_sla,recurrence,created_by)
         VALUES(gen_random_uuid(),'domain','heatmap.example','fixture',false,true,'once','fixture') RETURNING id",
    ).fetch_one(&pool).await.unwrap();
    sqlx::query("INSERT INTO monitor_maintenance_targets(schedule_id,domain_id) VALUES($1,$2)")
        .bind(schedule)
        .bind(domain_id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO monitor_maintenance_windows(schedule_id,starts_at,ends_at)
         VALUES($1,$2::timestamptz+interval '100 minutes',$2::timestamptz+interval '104 minutes')",
    )
    .bind(schedule)
    .bind(start)
    .execute(&pool)
    .await
    .unwrap();

    let path = "/sla/heatmap.example?start_date=2026-10-31&end_date=2026-11-01";
    let (status, summary) = request(&router, "GET", path, Some(&reader)).await;
    assert_eq!(status, StatusCode::OK);
    assert!(summary.get("hourly_heatmap").is_none());
    let with_heatmap = format!("{path}&heatmap=true");
    let (status, report) = request(&router, "GET", &with_heatmap, Some(&reader)).await;
    assert_eq!(status, StatusCode::OK);
    let mut without_heatmap = report.clone();
    without_heatmap
        .as_object_mut()
        .unwrap()
        .remove("hourly_heatmap");
    assert_eq!(summary, without_heatmap);
    let heatmap = &report["hourly_heatmap"];
    assert_eq!(heatmap["timezone"], "Asia/Jakarta");
    let cells = heatmap["cells"].as_array().unwrap();
    assert_eq!(cells.len(), 48);
    assert_eq!(
        cells[0],
        json!({
            "date":"2026-10-31", "hour":0, "incident_count":0, "eligible_secs":3600.0,
            "observed_secs":3600.0, "p95_latency_ms":0.0, "latency_sample_count":1
        })
    );
    assert_eq!(cells[1]["incident_count"], 1);
    assert_eq!(cells[1]["eligible_secs"], 3360.0);
    assert_eq!(cells[1]["observed_secs"], 3360.0);
    assert_eq!(cells[1]["p95_latency_ms"], 290.0);
    assert_eq!(cells[1]["latency_sample_count"], 2);
    assert!(cells[2]["incident_count"].is_null());
    assert!(cells[2]["p95_latency_ms"].is_null());
    assert_eq!(cells[2]["observed_secs"], 0.0);
    assert_eq!(cells[23]["incident_count"], 1);
    assert_eq!(cells[23]["observed_secs"], 0.0);
    assert_eq!(cells[24]["date"], "2026-11-01");
    assert_eq!(cells[24]["hour"], 0);
    assert_eq!(cells[24]["incident_count"], 1);
    assert!(cells[25]["incident_count"].is_null());

    sqlx::query("UPDATE analytics_storage_state SET raw_removed_before=$1::timestamptz+interval '30 minutes'")
        .bind(start).execute(&pool).await.unwrap();
    let (_, partial) = request(&router, "GET", &with_heatmap, Some(&reader)).await;
    assert!(partial["hourly_heatmap"]["cells"][0]["incident_count"].is_null());
    assert_eq!(partial["hourly_heatmap"]["cells"][1]["incident_count"], 1);
    if let Some(output) = std::env::var_os("APP_MON_PHASE5_FIXTURE_OUTPUT") {
        std::fs::write(
            std::path::PathBuf::from(output).join("hourly-heatmap.json"),
            serde_json::to_vec(&report).unwrap(),
        )
        .unwrap();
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
async fn multi_domain_comparison_shares_the_period_and_preserves_unknown_metrics() {
    use chrono::{DateTime, Utc};
    let (admin, pool, schema, router, _, reader) = isolated().await;
    let start: DateTime<Utc> = "2026-10-31T17:00:00Z".parse().unwrap();
    sqlx::query(
        "INSERT INTO monitored_domains(domain,added_at)
                 VALUES ('alpha.example',$1),('beta.example',$1),('empty.example',$1)",
    )
    .bind(start)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO monitor_lifecycle_events
         (domain_id,generation,effective_at,is_active,in_use,retired,interval_seconds,actor)
         SELECT domain_id,1,$1,true,true,false,60,'fixture' FROM monitored_domains
         UNION ALL
         SELECT domain_id,1,$1::timestamptz+make_interval(secs=>CASE WHEN domain='alpha.example' THEN 120 ELSE 240 END),
                true,false,false,60,'fixture' FROM monitored_domains",
    ).bind(start).execute(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO check_history(domain,domain_id,generation,checked_at,http_online,http_latency_ms)
         SELECT d.domain,d.domain_id,1,$1::timestamptz+make_interval(secs=>v.offset_secs),v.online,v.latency
         FROM monitored_domains d JOIN (VALUES
           ('alpha.example',0,true,0.0),('alpha.example',60,false,100.0),('beta.example',0,true,30.0)
         ) v(domain,offset_secs,online,latency) USING(domain)",
    ).bind(start).execute(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO monitor_incidents(incident_id,domain_id,domain,opening_generation,opening_seq,
         opened_at,trigger_reason,resolved,resolved_at)
         SELECT gen_random_uuid(),domain_id,domain,1,1,$1::timestamptz+interval '60 seconds',
                'fixture',true,$1::timestamptz+interval '90 seconds'
         FROM monitored_domains WHERE domain='alpha.example'",
    )
    .bind(start)
    .execute(&pool)
    .await
    .unwrap();

    let path = "/analytics/domains/compare?domains=beta.example,alpha.example,empty.example&year=2026&month=11";
    assert_eq!(
        request(&router, "GET", path, None).await.0,
        StatusCode::UNAUTHORIZED
    );
    let (status, compared) = request(&router, "GET", path, Some(&reader)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(compared["timezone"], "Asia/Jakarta");
    assert_eq!(compared["period_start"], json!(start));
    assert_eq!(compared["period_end"], "2026-11-30T17:00:00Z");
    let rows = compared["domains"].as_array().unwrap();
    assert_eq!(
        rows.iter()
            .map(|row| row["domain"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["beta.example", "alpha.example", "empty.example"]
    );
    assert_eq!(rows[0]["availability_time_pct"], 100.0);
    assert_eq!(rows[0]["coverage_pct"], 50.0);
    assert_eq!(rows[0]["incident_count"], 0);
    assert!(rows[0]["mttr_secs"].is_null());
    assert_eq!(rows[1]["availability_time_pct"], 50.0);
    assert_eq!(rows[1]["avg_latency_ms"], 50.0);
    assert_eq!(rows[1]["p95_latency_ms"], 95.0);
    assert_eq!(rows[1]["latency_sample_count"], 2);
    assert_eq!(rows[1]["incident_count"], 1);
    assert_eq!(rows[1]["mttr_secs"], 30.0);
    assert_eq!(rows[1]["coverage_pct"], 100.0);
    assert_eq!(rows[2]["coverage_pct"], 0.0);
    for field in [
        "availability_time_pct",
        "avg_latency_ms",
        "p95_latency_ms",
        "incident_count",
        "mttr_secs",
    ] {
        assert!(rows[2][field].is_null(), "{field}");
    }
    let (_, single) = request(
        &router,
        "GET",
        "/sla/alpha.example?year=2026&month=11",
        Some(&reader),
    )
    .await;
    for key in [
        "availability_time_pct",
        "avg_latency_ms",
        "p95_latency_ms",
        "incident_count",
        "mttr_secs",
        "coverage_pct",
    ] {
        assert_eq!(rows[1][key], single[key], "{key}");
    }

    let (status, custom) = request(&router,"GET",
        "/analytics/domains/compare?domains=alpha.example,beta.example&start_date=2026-11-01&end_date=2026-11-01&as_of=2026-10-31T17%3A01%3A30Z",
        Some(&reader)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(custom["period_end"], "2026-10-31T17:01:30Z");
    assert_eq!(custom["domains"][0]["availability_time_pct"], 66.6667);
    assert_eq!(custom["domains"][1]["eligible_secs"], 90.0);

    for (query, expected) in [
        ("domains=alpha.example", StatusCode::UNPROCESSABLE_ENTITY),
        (
            "domains=alpha.example,ALPHA.EXAMPLE.",
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            "domains=alpha.example,missing.example",
            StatusCode::NOT_FOUND,
        ),
        (
            "domains=a.example,b.example,c.example,d.example,e.example,f.example,g.example,h.example,i.example",
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            "domains=alpha.example,beta.example&start_date=2026-11-01",
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
    ] {
        let (status, _) = request(
            &router,
            "GET",
            &format!("/analytics/domains/compare?{query}"),
            Some(&reader),
        )
        .await;
        assert_eq!(status, expected, "{query}");
    }

    sqlx::query("INSERT INTO incidents(domain,started_at,resolved,trigger_reason) VALUES('beta.example',$1,false,'legacy')")
        .bind(start).execute(&pool).await.unwrap();
    let (_, partial) = request(&router, "GET", path, Some(&reader)).await;
    assert_eq!(partial["domains"][0]["incident_record_count"], 1);
    assert_eq!(partial["domains"][0]["incident_metrics_complete"], false);
    assert!(partial["domains"][0]["incident_count"].is_null());

    if let Some(output) = std::env::var_os("APP_MON_PHASE5_FIXTURE_OUTPUT") {
        let output = std::path::PathBuf::from(output);
        std::fs::write(
            output.join("domain-comparison.json"),
            serde_json::to_vec(&compared).unwrap(),
        )
        .unwrap();
        std::fs::write(
            output.join("domain-comparison-custom.json"),
            serde_json::to_vec(&custom).unwrap(),
        )
        .unwrap();
    }
    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}
