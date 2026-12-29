use app_mon_backend::{
    admin_mfa,
    app::{self, AppState},
    auth::{self, AuthOptions, AuthService},
    configuration::ConfigurationService,
    database,
};
use axum::{
    body::{Body, to_bytes},
    extract::ConnectInfo,
    http::{Request, StatusCode},
};
use serde_json::{Value, json};
use sqlx::{PgPool, postgres::PgPoolOptions};
use std::{
    collections::BTreeMap,
    net::{Ipv4Addr, SocketAddr},
    sync::{
        Arc,
        atomic::{AtomicU16, Ordering},
    },
};
use tower::ServiceExt;
static SOURCE: AtomicU16 = AtomicU16::new(1);
fn auth_service() -> AuthService {
    AuthService::new(AuthOptions {
        signing_keys: BTreeMap::from([("test".into(), vec![41; 32])]),
        active_kid: "test".into(),
        issuer: "auth-tests".into(),
        audience: "dashboard".into(),
        argon2_enabled: false,
        ttl_seconds: 3600,
    })
    .unwrap()
}
async fn request(
    router: &axum::Router,
    method: &str,
    path: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder()
        .method(method)
        .uri(path)
        .header("content-type", "application/json")
        .header("idempotency-key", "role-matrix");
    if let Some(token) = token {
        builder = builder.header("authorization", format!("Bearer {token}"));
    }
    let mut request = builder
        .body(
            body.map(|v| Body::from(v.to_string()))
                .unwrap_or_else(Body::empty),
        )
        .unwrap();
    let source = SOURCE.fetch_add(1, Ordering::Relaxed);
    request
        .extensions_mut()
        .insert(ConnectInfo(SocketAddr::from((
            Ipv4Addr::new(198, 51, (source >> 8) as u8, source as u8),
            40000,
        ))));
    let response = router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 1048576).await.unwrap();
    let data = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap()
    };
    (status, data)
}
async fn login(router: &axum::Router, username: &str, password: &str) -> String {
    let (status, value) = request(
        router,
        "POST",
        "/auth/login",
        None,
        Some(json!({"username":username,"password":password})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{value}");
    value["access_token"].as_str().unwrap().to_owned()
}
fn fixture_totp(seed: &str) -> String {
    use hmac::{Hmac, Mac};
    let seed = data_encoding::BASE32_NOPAD.decode(seed.as_bytes()).unwrap();
    let step = (chrono::Utc::now().timestamp() / 30) as u64;
    let mut mac = Hmac::<sha1::Sha1>::new_from_slice(&seed).unwrap();
    mac.update(&step.to_be_bytes());
    let digest = mac.finalize().into_bytes();
    let offset = (digest[19] & 15) as usize;
    let value = u32::from_be_bytes(digest[offset..offset + 4].try_into().unwrap()) & 0x7fff_ffff;
    format!("{:06}", value % 1_000_000)
}

async fn login_admin(
    router: &axum::Router,
    state: &AppState,
    username: &str,
    password: &str,
) -> String {
    let enrollment = admin_mfa::provision(&state.pool, &state.configuration, username, false)
        .await
        .unwrap();
    let code = fixture_totp(enrollment["setup_key"].as_str().unwrap());
    let (status, response) = request(
        router,
        "POST",
        "/auth/login",
        None,
        Some(json!({"username":username,"password":password,"mfa_code":code})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{response}");
    let token = response["access_token"].as_str().unwrap();
    let code = response["recovery_codes"][0].as_str().unwrap();
    assert_eq!(
        request(
            router,
            "POST",
            "/auth/reauthenticate",
            Some(token),
            Some(json!({"password":password,"mfa_code":code}))
        )
        .await
        .0,
        StatusCode::NO_CONTENT
    );
    token.into()
}

async fn isolated_pool() -> (PgPool, PgPool, String) {
    let url = std::env::var("TEST_DATABASE_URL")
        .expect("TEST_DATABASE_URL must point to disposable phase3_ database");
    assert!(
        url::Url::parse(&url)
            .unwrap()
            .path()
            .starts_with("/phase3_")
    );
    let admin = PgPoolOptions::new()
        .max_connections(1)
        .connect(&url)
        .await
        .unwrap();
    let schema = format!("auth_phase3_{}", uuid::Uuid::new_v4().simple());
    sqlx::query(&format!("CREATE SCHEMA {schema}"))
        .execute(&admin)
        .await
        .unwrap();
    let search_path = schema.clone();
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .after_connect(move |conn, _| {
            let query = format!("SET search_path TO {search_path}");
            Box::pin(async move {
                sqlx::query(&query).execute(conn).await?;
                Ok(())
            })
        })
        .connect(&url)
        .await
        .unwrap();
    database::MIGRATOR.run(&pool).await.unwrap();
    (pool, admin, schema)
}
#[tokio::test]
#[ignore = "requires isolated PostgreSQL TEST_DATABASE_URL phase3_ database"]
async fn auth_role_matrix_revocation_recreation_and_last_admin_transactions() {
    let (pool, admin, schema) = isolated_pool().await;
    let auth = Arc::new(auth_service());
    auth::bootstrap(&pool, &auth, "owner", "owner-fixture-password".into())
        .await
        .unwrap();
    assert!(
        auth::bootstrap(
            &pool,
            &auth,
            "unexpected",
            "another-fixture-password".into()
        )
        .await
        .is_err()
    );
    let state = AppState::new(
        pool.clone(),
        auth,
        Arc::new(ConfigurationService::new([2; 32], "test".into()).unwrap()),
    );
    let router = app::router(state.clone());
    let fixture: Value = serde_json::from_str(include_str!("fixtures/legacy-bcrypt.json")).unwrap();
    sqlx::query("INSERT INTO users(username,password_hash,role,is_active,created_at) VALUES($1,$2,'user',true,now())")
  .bind(fixture["username"].as_str().unwrap()).bind(fixture["password_hash"].as_str().unwrap()).execute(&pool).await.unwrap();
    let legacy = login(&router, "legacy-fixture", "legacy-fixture-password").await;
    let owner = login_admin(&router, &state, "owner", "owner-fixture-password").await;
    for (method, path, body) in [
        ("GET", "/auth/me", None),
        ("GET", "/auth/users", None),
        (
            "POST",
            "/auth/users",
            Some(json!({"username":"reader","password":"reader-fixture-password"})),
        ),
        (
            "PUT",
            "/auth/users/legacy-fixture",
            Some(json!({"is_active":false})),
        ),
        ("DELETE", "/auth/users/legacy-fixture", None),
    ] {
        assert_eq!(
            request(&router, method, path, None, body.clone()).await.0,
            StatusCode::UNAUTHORIZED
        );
        let expected = if path == "/auth/me" {
            StatusCode::OK
        } else {
            StatusCode::FORBIDDEN
        };
        assert_eq!(
            request(&router, method, path, Some(&legacy), body).await.0,
            expected
        );
    }
    assert_eq!(
        request(&router, "GET", "/auth/me", Some("invalid"), None)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    for path in [
        "/monitor/domains",
        "/monitor/results/summary",
        "/history",
        "/incidents",
        "/alerts/outbox",
        "/sla",
        "/auth/sessions",
    ] {
        for token in [&legacy, &owner] {
            let (status, _) = request(&router, "GET", path, Some(token), None).await;
            assert_eq!(status, StatusCode::OK, "GET {path}");
        }
    }
    let (_, operator_config) = request(&router, "GET", "/config", Some(&legacy), None).await;
    let (_, admin_config) = request(&router, "GET", "/config", Some(&owner), None).await;
    assert!(operator_config.get("secret_status").is_none());
    assert!(admin_config.get("secret_status").is_some());
    assert_eq!(
        request(&router, "GET", "/backup", Some(&owner), None)
            .await
            .0,
        StatusCode::OK,
    );
    for (method, path, input) in [
        (
            "POST",
            "/monitor/domains",
            json!({"domains":["fixture.invalid"]}),
        ),
        ("DELETE", "/monitor/domains/fixture.invalid", json!({})),
        (
            "POST",
            "/jobs/monitoring",
            json!({"domains":["fixture.invalid"]}),
        ),
        ("GET", "/check/fixture.invalid", json!({})),
        ("PATCH", "/config", json!({"settings":{}})),
        (
            "POST",
            "/timeseries/refresh",
            json!({"start":"2026-12-01T00:00:00Z","end":"2026-12-02T00:00:00Z"}),
        ),
        ("POST", "/alerts/test", json!({})),
        ("POST", "/alerts/outbox/1/retry", json!({})),
        ("GET", "/backup", json!({})),
        ("POST", "/backup", json!({})),
        ("GET", "/backup/netwatch", json!({})),
        (
            "POST",
            "/backup/netwatch/00000000-0000-0000-0000-000000000001/activate",
            json!({"confirmed":true}),
        ),
        (
            "POST",
            "/jobs/security",
            json!({"domains":["fixture.invalid"]}),
        ),
        (
            "POST",
            "/v1/webshield/agents/register",
            json!({"name":"fixture"}),
        ),
    ] {
        let (status, error) = request(&router, method, path, Some(&legacy), Some(input)).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path}: {error}");
    }

    let (status, users) = request(&router, "GET", "/auth/users", Some(&owner), None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(!users.to_string().contains("password_hash"));
    assert!(
        !users
            .to_string()
            .contains(fixture["password_hash"].as_str().unwrap())
    );
    assert_eq!(
        request(
            &router,
            "POST",
            "/auth/users",
            Some(&owner),
            Some(
                json!({"username":"reader","password":"reader-fixture-password","role":"operator"})
            )
        )
        .await
        .0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        request(
            &router,
            "POST",
            "/auth/users",
            Some(&owner),
            Some(json!({"username":"reader","password":"short"}))
        )
        .await
        .0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        request(
            &router,
            "POST",
            "/auth/users",
            Some(&owner),
            Some(json!({"username":"reader","password":"reader-fixture-password"}))
        )
        .await
        .0,
        StatusCode::OK
    );
    let reader = login(&router, "reader", "reader-fixture-password").await;
    for patch in [
        json!({"role":null}),
        json!({"is_active":null}),
        json!({"password":null}),
        json!({"unexpected":true}),
    ] {
        assert_eq!(
            request(
                &router,
                "PUT",
                "/auth/users/reader",
                Some(&owner),
                Some(patch)
            )
            .await
            .0,
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }
    assert_eq!(
        request(
            &router,
            "PUT",
            "/auth/users/reader",
            Some(&owner),
            Some(json!({"password":"replacement-fixture-password"}))
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        request(&router, "GET", "/auth/me", Some(&reader), None)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        request(
            &router,
            "POST",
            "/auth/login",
            None,
            Some(json!({"username":"reader","password":"reader-fixture-password"}))
        )
        .await
        .0,
        StatusCode::UNAUTHORIZED
    );
    let changed = login(&router, "reader", "replacement-fixture-password").await;
    assert_eq!(
        request(
            &router,
            "PUT",
            "/auth/users/reader",
            Some(&owner),
            Some(json!({"is_active":false}))
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        request(&router, "GET", "/auth/me", Some(&changed), None)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        request(
            &router,
            "POST",
            "/auth/login",
            None,
            Some(json!({"username":"reader","password":"replacement-fixture-password"}))
        )
        .await
        .0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        request(
            &router,
            "PUT",
            "/auth/users/reader",
            Some(&owner),
            Some(json!({"is_active":true}))
        )
        .await
        .0,
        StatusCode::OK
    );
    let before_delete = login(&router, "reader", "replacement-fixture-password").await;
    assert_eq!(
        request(&router, "DELETE", "/auth/users/reader", Some(&owner), None)
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(
        request(&router, "GET", "/auth/me", Some(&before_delete), None)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        request(
            &router,
            "POST",
            "/auth/users",
            Some(&owner),
            Some(json!({"username":"reader","password":"replacement-fixture-password"}))
        )
        .await
        .0,
        StatusCode::OK
    );
    // Initial revision=1 token must stay revoked after recreating the same username.
    assert_eq!(
        request(&router, "GET", "/auth/me", Some(&reader), None)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    for patch in [json!({"role":"user"}), json!({"is_active":false})] {
        assert_eq!(
            request(
                &router,
                "PUT",
                "/auth/users/owner",
                Some(&owner),
                Some(patch)
            )
            .await
            .0,
            StatusCode::CONFLICT
        );
    }
    assert_eq!(
        request(&router, "DELETE", "/auth/users/owner", Some(&owner), None)
            .await
            .0,
        StatusCode::CONFLICT
    );
    assert_eq!(
        request(
            &router,
            "POST",
            "/auth/users",
            Some(&owner),
            Some(
                json!({"username":"coowner","password":"coowner-fixture-password","role":"admin"})
            )
        )
        .await
        .0,
        StatusCode::OK
    );
    let coowner = login_admin(&router, &state, "coowner", "coowner-fixture-password").await;
    let first = request(&router, "DELETE", "/auth/users/owner", Some(&owner), None);
    let second = request(
        &router,
        "DELETE",
        "/auth/users/coowner",
        Some(&coowner),
        None,
    );
    let (a, b) = tokio::join!(first, second);
    let statuses = [a.0, b.0];
    assert_eq!(statuses.iter().filter(|s| **s == StatusCode::OK).count(), 1);
    assert_eq!(
        statuses
            .iter()
            .filter(|s| **s == StatusCode::CONFLICT)
            .count(),
        1
    );
    let remaining: i64 =
        sqlx::query_scalar("SELECT count(*) FROM users WHERE role='admin' AND is_active=true")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(remaining, 1);
    let active_token = if a.0 == StatusCode::OK {
        &coowner
    } else {
        &owner
    };
    let active_name = if a.0 == StatusCode::OK {
        "coowner"
    } else {
        "owner"
    };
    // Admin role change also invalidates prior sessions.
    assert_eq!(request(&router,"POST","/auth/users",Some(active_token),Some(json!({"username":"temporary-admin","password":"temporary-admin-password","role":"admin"}))).await.0,StatusCode::OK);
    let temporary = login_admin(
        &router,
        &state,
        "temporary-admin",
        "temporary-admin-password",
    )
    .await;
    assert_eq!(
        request(
            &router,
            "PUT",
            "/auth/users/temporary-admin",
            Some(active_token),
            Some(json!({"role":"user"}))
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        request(&router, "GET", "/auth/me", Some(&temporary), None)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    let hash: String = sqlx::query_scalar("SELECT password_hash FROM users WHERE username=$1")
        .bind(active_name)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(hash.starts_with("$2b$"));
    let audits: Vec<(String, String, String, Value, chrono::DateTime<chrono::Utc>)> =
        sqlx::query_as("SELECT actor,action,object_id,details,created_at FROM audit_events
                        WHERE action IN ('auth.user_create','auth.user_update','auth.user_delete') ORDER BY id")
            .fetch_all(&pool).await.unwrap();
    for (action, flag) in [
        ("auth.user_create", "created"),
        ("auth.user_delete", "deleted"),
    ] {
        assert!(
            audits
                .iter()
                .any(|(actor, actual, object, details, at)| actor == "owner"
                    && actual == action
                    && object == "reader"
                    && *at <= chrono::Utc::now()
                    && details["outcome"] == "succeeded"
                    && details["changed"][flag] == true
                    && details["user_id"].as_str().is_some())
        );
    }
    assert!(
        audits
            .iter()
            .any(|(actor, action, object, details, _)| actor == active_name
                && action == "auth.user_update"
                && object == "temporary-admin"
                && details["changed"]["before"]["role"] == "admin"
                && details["changed"]["after"]["role"] == "user")
    );
    assert!(audits.iter().any(
        |(_, action, object, details, _)| action == "auth.user_update"
            && object == "reader"
            && details["changed"]["password_changed"] == true
    ));
    assert!(
        audits
            .iter()
            .any(|(actor, _, object, details, _)| actor == "legacy-fixture"
                && object == "users"
                && details["outcome"] == "denied"
                && details["error_code"] == "FORBIDDEN")
    );
    assert!(
        audits
            .iter()
            .any(|(actor, _, object, details, _)| actor == "owner"
                && object == "users"
                && details["outcome"] == "rejected"
                && details["error_code"] == "LAST_ADMIN_REQUIRED")
    );
    let logged = format!("{audits:?}");
    for secret in [
        "reader-fixture-password",
        "temporary-admin-password",
        "$2b$",
        owner.as_str(),
    ] {
        assert!(!logged.contains(secret));
    }
    sqlx::raw_sql(
        "CREATE FUNCTION fixture_reject_account_audit() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN
           IF NEW.action='auth.user_create' AND NEW.details->>'outcome'='succeeded' THEN
             RAISE EXCEPTION 'fixture audit storage failure';
           END IF;
           RETURN NEW;
         END $$;
         CREATE TRIGGER fixture_reject_account_audit BEFORE INSERT ON audit_events
         FOR EACH ROW EXECUTE FUNCTION fixture_reject_account_audit();",
    )
    .execute(&pool)
    .await
    .unwrap();
    let (status, _) = request(
        &router,
        "POST",
        "/auth/users",
        Some(active_token),
        Some(json!({"username":"rejected-account","password":"synthetic-audit-failure-password"})),
    )
    .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    let created: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM users WHERE username='rejected-account')")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(!created);
    let failure: Value = sqlx::query_scalar(
        "SELECT details FROM audit_events WHERE action='auth.user_create' ORDER BY id DESC LIMIT 1",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(failure["outcome"], "failed");
    assert_eq!(failure["error_code"], "STORAGE_UNAVAILABLE");
    // DB failure must fail closed even with a valid signed token.
    pool.close().await;
    assert_eq!(
        request(&router, "GET", "/auth/me", Some(active_token), None)
            .await
            .0,
        StatusCode::SERVICE_UNAVAILABLE
    );
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}

#[tokio::test]
#[ignore = "requires isolated PostgreSQL TEST_DATABASE_URL phase3_ database"]
async fn admin_mfa_enrollment_recovery_replay_and_reset() {
    let (pool, admin, schema) = isolated_pool().await;
    let auth = Arc::new(auth_service());
    let password = "fixture-sec02-password";
    auth::bootstrap(&pool, &auth, "administrator", password.into())
        .await
        .unwrap();
    let state = AppState::new(
        pool.clone(),
        auth,
        Arc::new(ConfigurationService::new([2; 32], "test".into()).unwrap()),
    );
    let router = app::router(state.clone());
    let login = |code: Option<&str>| {
        request(
            &router,
            "POST",
            "/auth/login",
            None,
            Some(json!({"username":"administrator","password":password,"mfa_code":code})),
        )
    };

    let before = login(None).await;
    assert_eq!(before.0, StatusCode::OK);
    assert_eq!(before.1["mfa_enabled"], false);
    let original = before.1["access_token"].as_str().unwrap();
    assert_eq!(
        request(
            &router,
            "POST",
            "/auth/reauthenticate",
            Some(original),
            Some(json!({"password":password}))
        )
        .await
        .0,
        StatusCode::NO_CONTENT
    );
    let id: uuid::Uuid =
        sqlx::query_scalar("SELECT user_id FROM users WHERE username='administrator'")
            .fetch_one(&pool)
            .await
            .unwrap();
    let now = chrono::Utc::now().timestamp();
    let mut header = jsonwebtoken::Header::new(jsonwebtoken::Algorithm::HS256);
    header.kid = Some("test".into());
    let legacy = jsonwebtoken::encode(
        &header,
        &json!({
            "sub":"administrator","user_id":id,"role":"admin","auth_revision":1,
            "iat":now,"exp":now+3600,"iss":"auth-tests","aud":"dashboard",
        }),
        &jsonwebtoken::EncodingKey::from_secret(&[41; 32]).unwrap(),
    )
    .unwrap();
    assert_eq!(
        request(&router, "GET", "/auth/me", Some(&legacy), None)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );

    let setup = admin_mfa::provision(&pool, &state.configuration, "administrator", false)
        .await
        .unwrap();
    assert_eq!(
        request(&router, "GET", "/auth/me", Some(original), None)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    let seed = setup["setup_key"].as_str().unwrap();
    assert!(setup["otpauth_uri"].as_str().unwrap().contains(seed));
    assert!(
        admin_mfa::provision(&pool, &state.configuration, "administrator", false)
            .await
            .is_err()
    );
    assert_eq!(login(None).await.1["code"], "MFA_CODE_REQUIRED");
    let code = fixture_totp(seed);
    let (status, enrollment) = login(Some(&code)).await;
    assert_eq!(status, StatusCode::OK, "{enrollment}");
    let recovery = enrollment["recovery_codes"].as_array().unwrap();
    assert_eq!(recovery.len(), 8);
    let code1 = recovery[0].as_str().unwrap();
    let code2 = recovery[1].as_str().unwrap();
    let token = enrollment["access_token"].as_str().unwrap();
    assert_eq!(
        request(&router, "GET", "/auth/me", Some(token), None)
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(login(Some(&code)).await.1["code"], "MFA_CODE_INVALID");
    let (a, b) = tokio::join!(login(Some(code1)), login(Some(code1)));
    let recovered = match (a, b) {
        ((StatusCode::OK, accepted), (StatusCode::FORBIDDEN, rejected))
        | ((StatusCode::FORBIDDEN, rejected), (StatusCode::OK, accepted)) => {
            assert_eq!(rejected["code"], "MFA_CODE_INVALID");
            accepted
        }
        other => panic!("exactly one recovery attempt must succeed: {other:?}"),
    };
    assert!(recovered.get("recovery_codes").is_none());
    let recovered_token = recovered["access_token"].as_str().unwrap();
    assert_eq!(
        request(&router, "GET", "/auth/me", Some(recovered_token), None)
            .await
            .0,
        StatusCode::OK
    );
    let stored: (String, i64) = sqlx::query_as(
        "SELECT seed_envelope,(SELECT count(*) FROM admin_mfa_recovery_codes WHERE user_id=$1) FROM admin_mfa WHERE user_id=$1",
    ).bind(id).fetch_one(&pool).await.unwrap();
    assert!(!stored.0.contains(seed));
    assert_eq!(stored.1, 7);

    let new_setup = admin_mfa::provision(&pool, &state.configuration, "administrator", true)
        .await
        .unwrap();
    assert_eq!(
        request(&router, "GET", "/auth/me", Some(recovered_token), None)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(login(Some(code2)).await.1["code"], "MFA_CODE_INVALID");
    let replacement = fixture_totp(new_setup["setup_key"].as_str().unwrap());
    let (status, response) = login(Some(&replacement)).await;
    assert_eq!(status, StatusCode::OK, "{response}");
    assert_eq!(response["recovery_codes"].as_array().unwrap().len(), 8);
    let audit: String =
        sqlx::query_scalar("SELECT json_agg(to_jsonb(a))::text FROM audit_events a")
            .fetch_one(&pool)
            .await
            .unwrap();
    for secret in [
        seed,
        code1,
        code2,
        password,
        new_setup["setup_key"].as_str().unwrap(),
    ] {
        assert!(!audit.contains(secret));
    }

    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}

#[tokio::test]
#[ignore = "requires isolated PostgreSQL TEST_DATABASE_URL phase3_ database"]
async fn session_history_expiry_revocation_and_sensitive_step_up() {
    let (pool, admin, schema) = isolated_pool().await;
    let auth = Arc::new(auth_service());
    let password = "fixture-sec03-password";
    auth::bootstrap(&pool, &auth, "owner", password.into())
        .await
        .unwrap();
    let state = AppState::new(
        pool.clone(),
        auth.clone(),
        Arc::new(ConfigurationService::new([2; 32], "test".into()).unwrap()),
    );
    let router = app::router(state.clone());
    let setup = admin_mfa::provision(&pool, &state.configuration, "owner", false)
        .await
        .unwrap();
    let login_owner = |code: String| {
        request(
            &router,
            "POST",
            "/auth/login",
            None,
            Some(json!({"username":"owner","password":password,"mfa_code":code})),
        )
    };
    let login1 = login_owner(fixture_totp(setup["setup_key"].as_str().unwrap())).await;
    assert_eq!(login1.0, StatusCode::OK, "admin enrollment failed");
    let codes = login1.1["recovery_codes"].as_array().unwrap();
    let code = |index: usize| codes[index].as_str().unwrap().to_owned();
    let first = login1.1["access_token"].as_str().unwrap();
    let login2 = login_owner(code(0)).await;
    assert_eq!(login2.0, StatusCode::OK, "second login failed");
    let second = login2.1["access_token"].as_str().unwrap();
    assert_ne!(first, second);
    let router_ref = &router;
    let perform =
        |token: String| async move {
            request(
        router_ref, "POST", "/auth/users", Some(&token),
        Some(json!({"username":"observer","password":"observer-fixture-password","role":"user"})),
    ).await
        };
    let reauth = |token: String, pwd: String, mfa: Option<String>| async move {
        request(
            router_ref,
            "POST",
            "/auth/reauthenticate",
            Some(&token),
            Some(json!({"password":pwd,"mfa_code":mfa})),
        )
        .await
    };
    let (status, listed) = request(&router, "GET", "/auth/sessions", Some(first), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listed["active"].as_array().unwrap().len(), 2);
    assert_eq!(listed["history"].as_array().unwrap().len(), 2);
    assert_eq!(listed["active"][0]["current"], true);
    assert_eq!(listed["active"][1]["current"], false);
    let first_id = listed["active"][0]["id"]
        .as_str()
        .unwrap()
        .parse::<uuid::Uuid>()
        .unwrap();
    let second_id = listed["active"][1]["id"]
        .as_str()
        .unwrap()
        .parse::<uuid::Uuid>()
        .unwrap();

    assert_eq!(perform(first.to_owned()).await.1["code"], "REAUTH_REQUIRED");
    assert_eq!(
        reauth(
            first.to_owned(),
            "incorrect-fixture-password".to_owned(),
            Some(code(1))
        )
        .await
        .1["code"],
        "REAUTH_INVALID"
    );
    assert_eq!(
        reauth(first.to_owned(), password.to_owned(), None).await.1["code"],
        "MFA_CODE_REQUIRED"
    );
    assert_eq!(
        reauth(first.to_owned(), password.to_owned(), Some(code(1)))
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        perform(second.to_owned()).await.1["code"],
        "REAUTH_REQUIRED"
    );
    assert_eq!(
        reauth(second.to_owned(), password.to_owned(), Some(code(1)))
            .await
            .1["code"],
        "MFA_CODE_INVALID"
    );
    sqlx::query(
        "UPDATE auth_sessions SET reauthenticated_at=now()-interval '5 minutes' WHERE id=$1",
    )
    .bind(first_id)
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(perform(first.to_owned()).await.1["code"], "REAUTH_REQUIRED");
    assert_eq!(
        reauth(first.to_owned(), password.to_owned(), Some(code(2)))
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(perform(first.to_owned()).await.0, StatusCode::OK);

    let reader = login(&router, "observer", "observer-fixture-password").await;
    let list = request(&router, "GET", "/auth/sessions", Some(&reader), None).await;
    assert_eq!(list.1["history"].as_array().unwrap().len(), 1);
    assert_eq!(list.1["active"][0]["factor"], "password");

    // The DB can expire a session even while its signed token is within its original lifetime.
    sqlx::query("UPDATE auth_sessions SET signed_in_at=now()-interval '2 minutes',expires_at=now()-interval '1 minute' WHERE id=$1")
        .bind(second_id).execute(&pool).await.unwrap();
    assert_eq!(
        request(&router, "GET", "/auth/me", Some(second), None)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    let listed = request(&router, "GET", "/auth/sessions", Some(first), None)
        .await
        .1;
    assert_eq!(listed["active"].as_array().unwrap().len(), 1);
    assert_eq!(listed["history"].as_array().unwrap().len(), 2);

    let third = login_owner(code(3)).await.1["access_token"]
        .as_str()
        .unwrap()
        .to_owned();
    let fourth = login_owner(code(4)).await.1["access_token"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        request(&router, "POST", "/auth/logout", Some(&third), None)
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        request(&router, "GET", "/auth/me", Some(&third), None)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        request(&router, "GET", "/auth/me", Some(&fourth), None)
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(
        request(
            &router,
            "POST",
            "/auth/sessions/revoke-all",
            Some(&fourth),
            None
        )
        .await
        .1["code"],
        "REAUTH_REQUIRED"
    );
    assert_eq!(
        request(
            &router,
            "POST",
            "/auth/sessions/revoke-all",
            Some(first),
            None
        )
        .await
        .0,
        StatusCode::NO_CONTENT
    );
    for token in [first, second, &third, &fourth] {
        assert_eq!(
            request(&router, "GET", "/auth/me", Some(token), None)
                .await
                .0,
            StatusCode::UNAUTHORIZED
        );
    }
    assert_eq!(
        request(&router, "GET", "/auth/me", Some(&reader), None)
            .await
            .0,
        StatusCode::OK
    );

    let after = login_owner(code(5)).await;
    assert_eq!(after.0, StatusCode::OK);
    let new_token = after.1["access_token"].as_str().unwrap();
    let history = request(&router, "GET", "/auth/sessions", Some(new_token), None)
        .await
        .1;
    assert_eq!(history["active"].as_array().unwrap().len(), 1);
    assert_eq!(history["history"].as_array().unwrap().len(), 5);

    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}

#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL database"]
async fn optional_mfa_self_service_and_session_binding() {
    let (pool, admin, schema) = isolated_pool().await;
    let auth = Arc::new(auth_service());
    let password = "fixture-optional-mfa-password";
    auth::bootstrap(&pool, &auth, "owner", password.into())
        .await
        .unwrap();
    let router = app::router(AppState::new(
        pool.clone(),
        auth,
        Arc::new(ConfigurationService::new([2; 32], "test".into()).unwrap()),
    ));
    let owner = login(&router, "owner", password).await;
    let post = |path: &'static str, token: String, body: Value| {
        let router = router.clone();
        async move { request(&router, "POST", path, Some(&token), Some(body)).await }
    };
    let creds = json!({"password":password});
    assert_eq!(
        post("/auth/reauthenticate", owner.clone(), creds.clone())
            .await
            .0,
        204
    );
    assert_eq!(
        post(
            "/auth/users",
            owner.clone(),
            json!({"username":"reader","password":password,"role":"user"})
        )
        .await
        .0,
        200
    );
    let reader = login(&router, "reader", password).await;
    let setup = post("/auth/mfa/setup", reader.clone(), creds.clone()).await;
    assert_eq!(setup.0, 200);
    let setup = setup.1;
    let second = login(&router, "reader", password).await;
    let seed = setup["setup_key"].as_str().unwrap();
    let confirm = json!({"challenge":setup["challenge"],"mfa_code":fixture_totp(seed)});
    assert_eq!(
        post("/auth/mfa/confirm", second.clone(), confirm.clone())
            .await
            .1["code"],
        "MFA_SETUP_EXPIRED"
    );
    assert_eq!(
        post(
            "/auth/mfa/confirm",
            reader.clone(),
            json!({"challenge":setup["challenge"],"mfa_code":"invalid"})
        )
        .await
        .1["code"],
        "MFA_CODE_INVALID"
    );
    let enabled = post("/auth/mfa/confirm", reader.clone(), confirm).await;
    assert_eq!(enabled.0, 200);
    let codes = enabled.1["recovery_codes"].as_array().unwrap();
    assert_eq!(codes.len(), 8);
    for token in [&reader, &second] {
        assert_eq!(
            request(&router, "GET", "/auth/me", Some(token), None)
                .await
                .0,
            401
        );
    }
    assert_eq!(
        request(&router, "GET", "/auth/sessions", Some(&owner), None)
            .await
            .1["mfa_enabled"],
        false
    );
    let signin = |code: Value| {
        request(
            &router,
            "POST",
            "/auth/login",
            None,
            Some(json!({"username":"reader","password":password,"mfa_code":code})),
        )
    };
    assert_eq!(signin(Value::Null).await.1["code"], "MFA_CODE_REQUIRED");
    let active = signin(codes[0].clone()).await.1;
    assert_eq!(active["mfa_enabled"], true);
    let token = active["access_token"].as_str().unwrap().to_owned();
    assert_eq!(
        post("/auth/reauthenticate", token.clone(), creds.clone())
            .await
            .1["code"],
        "MFA_CODE_REQUIRED"
    );
    assert_eq!(
        post("/auth/mfa/disable", token.clone(), creds.clone())
            .await
            .1["code"],
        "MFA_CODE_REQUIRED"
    );
    assert_eq!(
        post(
            "/auth/mfa/disable",
            token.clone(),
            json!({"password":password,"mfa_code":codes[1]})
        )
        .await
        .0,
        204
    );
    assert_eq!(
        request(&router, "GET", "/auth/me", Some(&token), None)
            .await
            .0,
        401
    );
    assert_eq!(signin(Value::Null).await.1["mfa_enabled"], false);
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM admin_mfa_recovery_codes")
            .fetch_one(&pool)
            .await
            .unwrap(),
        0
    );
    let audit: String = sqlx::query_scalar("SELECT json_agg(a)::text FROM audit_events a")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(
        audit.contains("auth.mfa.enable")
            && audit.contains("auth.mfa.disable")
            && !audit.contains(seed)
            && !audit.contains(password)
            && !audit.contains(codes[1].as_str().unwrap())
    );
    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .unwrap();
}
