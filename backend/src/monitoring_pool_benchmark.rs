//! TimescaleDB fixture for comparing connection pool policies under concurrent API and probe load.
use super::*;
use axum::{body::Body, http::Request};
use sqlx::postgres::PgPoolOptions;
use std::sync::Arc;
use tokio::time::Instant;
use tower::ServiceExt;

#[derive(Clone, Copy)]
struct Profile {
    label: &'static str,
    api: u32,
    workers: Option<u32>,
    api_timeout_ms: u64,
    worker_timeout_ms: u64,
}

fn fixture_pool(url: &str, schema: &str, max: u32, timeout_ms: u64) -> PgPool {
    let search = format!("{schema},public");
    PgPoolOptions::new()
        .max_connections(max)
        .acquire_timeout(Duration::from_millis(timeout_ms))
        .after_connect(move |conn, _| {
            let search = search.clone();
            Box::pin(async move {
                sqlx::query("SELECT set_config('search_path',$1,false),set_config('statement_timeout','5s',false),set_config('lock_timeout','2s',false),set_config('TimeZone','UTC',false)")
                    .bind(search)
                    .execute(conn)
                    .await?;
                Ok(())
            })
        })
        .connect_lazy(url)
        .unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires isolated TimescaleDB and wildcard TLS fixture"]
async fn scheduler_api_pool_be06() {
    let url = std::env::var("TEST_DATABASE_URL").unwrap();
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
    let profiles = [
        Profile {
            label: "shared10",
            api: 10,
            workers: None,
            api_timeout_ms: 2000,
            worker_timeout_ms: 2000,
        },
        Profile {
            label: "api6_worker6",
            api: 6,
            workers: Some(6),
            api_timeout_ms: 1200,
            worker_timeout_ms: 800,
        },
        Profile {
            label: "api8_worker6",
            api: 8,
            workers: Some(6),
            api_timeout_ms: 1200,
            worker_timeout_ms: 800,
        },
        Profile {
            label: "api8_worker8",
            api: 8,
            workers: Some(8),
            api_timeout_ms: 1200,
            worker_timeout_ms: 800,
        },
    ];
    for profile in profiles {
        run_profile(&url, &admin, profile, false).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires isolated TimescaleDB and wildcard TLS fixture"]
async fn scheduler_api_pool_be06_verify_selected() {
    let url = isolated_url();
    let admin = PgPoolOptions::new()
        .max_connections(1)
        .connect(&url)
        .await
        .unwrap();
    let baseline = run_profile(
        &url,
        &admin,
        Profile {
            label: "verify_shared10",
            api: 10,
            workers: None,
            api_timeout_ms: 2000,
            worker_timeout_ms: 2000,
        },
        false,
    )
    .await;
    let chosen = run_profile(
        &url,
        &admin,
        Profile {
            label: "verify_runtime",
            api: 6,
            workers: Some(6),
            api_timeout_ms: 1200,
            worker_timeout_ms: 800,
        },
        true,
    )
    .await;
    assert_eq!(chosen["api_failures"], 0);
    assert_eq!(chosen["api_pool"]["acquire_timeouts"], 0);
    assert_eq!(chosen["worker_pool"]["acquire_timeouts"], 0);
    assert!(
        chosen["scheduled_results"].as_i64().unwrap()
            >= baseline["scheduled_results"].as_i64().unwrap()
    );
}

#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL database"]
async fn runtime_pool_reserve_and_acquire_timeouts_be06() {
    let url = isolated_url();
    let settings =
        crate::config::Settings::parse(|key| (key == "DATABASE_URL").then(|| url.clone())).unwrap();
    let api = crate::database::api_pool(&settings);
    let worker = crate::database::worker_pool(&settings);
    for (role, blocked, reserved, timeout) in [
        ("api", &api, &worker, Duration::from_millis(1200)),
        ("worker", &worker, &api, Duration::from_millis(800)),
    ] {
        assert_eq!(blocked.options().get_max_connections(), 6);
        let mut holds = Vec::new();
        for _ in 0..6 {
            holds.push(blocked.acquire().await.unwrap());
        }
        let start = Instant::now();
        let (failed, reserved_probe) = tokio::join!(
            async {
                assert!(matches!(
                    blocked.acquire().await,
                    Err(sqlx::Error::PoolTimedOut)
                ));
                start.elapsed()
            },
            async {
                let acquired = Instant::now();
                let one = tokio::time::timeout(
                    Duration::from_millis(500),
                    sqlx::query_scalar::<_, i32>("SELECT 1").fetch_one(reserved),
                )
                .await
                .expect("the other role must retain a connection")
                .unwrap();
                assert_eq!(one, 1);
                acquired.elapsed()
            },
        );
        assert!(failed >= timeout && failed <= timeout + Duration::from_secs(1));
        println!(
            "POOL_RESERVE {role} {} {}",
            failed.as_millis(),
            reserved_probe.as_millis()
        );
        drop(holds);
        assert_eq!(
            sqlx::query_scalar::<_, i32>("SELECT 1")
                .fetch_one(blocked)
                .await
                .unwrap(),
            1
        );
    }
    tokio::join!(api.close(), worker.close());
}

fn isolated_url() -> String {
    let url = std::env::var("TEST_DATABASE_URL").unwrap();
    assert!(
        url::Url::parse(&url)
            .unwrap()
            .path()
            .starts_with("/phase3_")
    );
    url
}

async fn run_profile(url: &str, admin: &PgPool, profile: Profile, runtime: bool) -> Value {
    let schema = format!("pool_pressure_{}", Uuid::new_v4().simple());
    sqlx::query(&format!("CREATE SCHEMA {schema}"))
        .execute(admin)
        .await
        .unwrap();
    let (api_pool, worker_pool) = if runtime {
        let mut settings =
            crate::config::Settings::parse(|key| (key == "DATABASE_URL").then(|| url.to_owned()))
                .unwrap();
        settings.database = settings
            .database
            .options([("search_path", format!("{schema},public"))]);
        (
            crate::database::api_pool(&settings),
            crate::database::worker_pool(&settings),
        )
    } else {
        let api = fixture_pool(url, &schema, profile.api, profile.api_timeout_ms);
        let workers = profile.workers.map_or_else(
            || api.clone(),
            |max| fixture_pool(url, &schema, max, profile.worker_timeout_ms),
        );
        (api, workers)
    };
    crate::database::MIGRATOR.run(&api_pool).await.unwrap();
    let auth = Arc::new(
        crate::auth::AuthService::new(crate::auth::AuthOptions {
            signing_keys: [("pool-test".into(), vec![17; 32])].into(),
            active_kid: "pool-test".into(),
            issuer: "pool-test".into(),
            audience: "pool-test".into(),
            argon2_enabled: false,
            ttl_seconds: 3600,
        })
        .unwrap(),
    );
    crate::auth::bootstrap(
        &api_pool,
        &auth,
        "pool-test",
        "fixture-admin-password".into(),
    )
    .await
    .unwrap();
    let (user_id, revision) = sqlx::query_as::<_, (Uuid, i64)>(
        "SELECT user_id,auth_revision FROM users WHERE username='pool-test'",
    )
    .fetch_one(&api_pool)
    .await
    .unwrap();
    let token = auth
        .issue_token("pool-test", user_id, "admin", revision)
        .unwrap();
    let configuration = Arc::new(
        crate::configuration::ConfigurationService::new([23; 32], "pool-test".into()).unwrap(),
    );
    configuration.initialize(&api_pool).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO monitored_domains(domain,added_at)
         SELECT 'app-'||n||'.fixture.example',now()-interval '10 days' FROM generate_series(1,500) n;
         INSERT INTO check_history(domain,domain_id,generation,checked_at,http_online,http_status_code,
                                   http_latency_ms,result_json)
         SELECT d.domain,d.domain_id,1,date_trunc('day',now())-make_interval(mins=>n*45),
                n%40<>0,200,50+n%100,
                CASE WHEN n<=200 AND substring(d.domain from '[0-9]+')::int<=450
                     THEN jsonb_build_object('domain',d.domain,'http',jsonb_build_object('online',true,
                      'status_code',200),'evidence',repeat('x',100)) END
         FROM monitored_domains d CROSS JOIN generate_series(1,400) n;
         INSERT INTO monitor_latest_results(domain_id,generation,history_id,checked_at,result_json)
         SELECT DISTINCT ON (domain_id) domain_id,1,id,checked_at,result_json
         FROM check_history WHERE result_json IS NOT NULL
         ORDER BY domain_id,checked_at DESC,id DESC;
         ANALYZE;",
    ).execute(&api_pool).await.unwrap();
    let (checker, server) =
        crate::network::NetworkChecker::baseline_fixture(Duration::from_millis(750)).await;
    let mut state = AppState::new(api_pool.clone(), auth, configuration);
    state.monitoring = Arc::new(MonitoringService::with_checker(checker));
    if profile.workers.is_some() {
        state = state.with_worker_pool(worker_pool.clone());
    }
    let router = crate::app::router(state.clone());
    let background = state.for_background();
    if runtime {
        let request = Request::builder()
            .uri("/metrics")
            .body(Body::empty())
            .unwrap();
        let response = crate::app::metrics_router(state.clone())
            .oneshot(request)
            .await
            .unwrap();
        let bytes = axum::body::to_bytes(response.into_body(), 8192)
            .await
            .unwrap();
        let metrics = std::str::from_utf8(&bytes).unwrap();
        for role in ["api", "worker"] {
            assert!(metrics.contains(&format!(
                "app_mon_db_pool_connections{{role=\"{role}\",state=\"limit\"}} 6"
            )));
        }
    }
    reconcile_schedules(&background).await.unwrap();
    sqlx::query("UPDATE monitor_schedules SET next_due_at=statement_timestamp()")
        .execute(&worker_pool)
        .await
        .unwrap();

    let started: chrono::DateTime<chrono::Utc> = sqlx::query_scalar("SELECT clock_timestamp()")
        .fetch_one(&api_pool)
        .await
        .unwrap();
    let until = Instant::now() + Duration::from_secs(15);
    let worker = tokio::spawn(run(background));
    let api_samples = tokio::spawn(sample_pool(api_pool.clone(), until));
    let worker_samples = profile
        .workers
        .map(|_| tokio::spawn(sample_pool(worker_pool.clone(), until)));
    let mut requests = tokio::task::JoinSet::new();
    for client in 0..24 {
        let router = router.clone();
        let token = token.clone();
        requests.spawn(async move {
            let mut samples = Vec::new();
            while Instant::now() < until {
                let path = match (client + samples.len()) % 12 {
                    0 => "/history?limit=20&with_total=true",
                    1..=4 => "/history?domain=app-321.fixture.example&limit=40&with_total=true",
                    5..=8 => "/monitor/status",
                    _ => "/monitor/results",
                };
                let request = Request::builder()
                    .uri(path)
                    .header("authorization", format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap();
                let start = Instant::now();
                let response = router.clone().oneshot(request).await.unwrap();
                samples.push((
                    start.elapsed().as_secs_f64() * 1000.0,
                    response.status().as_u16(),
                ));
            }
            samples
        });
    }
    let mut api_times = Vec::new();
    let mut api_failures = 0;
    while let Some(result) = requests.join_next().await {
        for (elapsed, status) in result.unwrap() {
            api_times.push(elapsed);
            api_failures += usize::from(status != 200);
        }
    }
    state.cancel.cancel();
    worker.await.unwrap();
    let committed: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM check_history WHERE completed_at BETWEEN $1 AND $1+interval '15 seconds'",
    ).bind(started).fetch_one(&api_pool).await.unwrap();
    let api_sample = api_samples.await.unwrap();
    let worker_sample = if let Some(task) = worker_samples {
        task.await.unwrap()
    } else {
        Value::Null
    };
    let outcome = json!({"api_pool":api_sample,"worker_pool":worker_sample,"api_requests":api_times.len(),
            "api_failures":api_failures,"api_p95_ms":p95(&mut api_times),
            "scheduled_results":committed});
    println!("POOL_RESULT {} {outcome}", profile.label);
    assert!(committed > 0 && !api_times.is_empty());
    server.abort();
    api_pool.close().await;
    if profile.workers.is_some() {
        worker_pool.close().await;
    }
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(admin)
        .await
        .unwrap();
    outcome
}

async fn sample_pool(pool: PgPool, until: Instant) -> Value {
    let mut peak_open = 0;
    let mut peak_busy = 0;
    let mut saturated = 0;
    let mut samples = 0;
    let mut timeouts = 0;
    let mut waits = Vec::new();
    while Instant::now() < until {
        let open = pool.size();
        let busy = open.saturating_sub(pool.num_idle() as u32);
        peak_open = peak_open.max(open);
        peak_busy = peak_busy.max(busy);
        saturated += u32::from(busy == pool.options().get_max_connections());
        samples += 1;
        let start = Instant::now();
        match pool.acquire().await {
            Ok(connection) => drop(connection),
            Err(sqlx::Error::PoolTimedOut) => timeouts += 1,
            Err(error) => panic!("pool sample failed: {error}"),
        }
        waits.push(start.elapsed().as_secs_f64() * 1000.0);
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    json!({"peak_open":peak_open,"peak_busy":peak_busy,"saturated_samples":saturated,"samples":samples,
        "acquire_timeouts":timeouts,"acquire_p95_ms":p95(&mut waits)})
}

fn p95(samples: &mut [f64]) -> f64 {
    samples.sort_by(f64::total_cmp);
    samples[(samples.len() * 95).div_ceil(100) - 1]
}
