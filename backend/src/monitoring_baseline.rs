//! Isolated scheduler baseline. Run the ignored test with a disposable phase3_ database.
use super::*;
use sqlx::postgres::PgPoolOptions;

struct Scenario {
    domains: i32,
    profile: &'static str,
    delay_ms: u64,
    concurrency: Option<i64>,
    manual: bool,
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires isolated TimescaleDB and wildcard TLS fixture"]
async fn scheduler_baseline_be01() {
    let mut scenarios = Vec::new();
    for domains in [100, 500, 1000] {
        for (profile, delay_ms) in [("normal", 10), ("slow", 750), ("timeout", 30_000)] {
            scenarios.push(Scenario {
                domains,
                profile,
                delay_ms,
                concurrency: None,
                manual: false,
            });
        }
    }
    run_scenarios(scenarios).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires isolated TimescaleDB and wildcard TLS fixture"]
async fn scheduler_concurrency_be03() {
    let mut scenarios = Vec::new();
    for limit in [4, 6, 8] {
        for (profile, delay_ms, manual) in [("normal", 10, false), ("timeout", 30_000, true)] {
            scenarios.push(Scenario {
                domains: 500,
                profile,
                delay_ms,
                concurrency: Some(limit),
                manual,
            });
        }
    }
    run_scenarios(scenarios).await;
}

async fn configure_concurrency(state: &AppState, limit: i64) -> Principal {
    use tower::ServiceExt;
    crate::auth::bootstrap(
        &state.pool,
        &state.auth,
        "baseline",
        "baseline-fixture-password".into(),
    )
    .await
    .unwrap();
    let (user_id, auth_revision) = sqlx::query_as::<_, (Uuid, i64)>(
        "SELECT user_id,auth_revision FROM users WHERE username='baseline'",
    )
    .fetch_one(&state.pool)
    .await
    .unwrap();
    let token = state
        .auth
        .issue_token("baseline", user_id, "admin", auth_revision)
        .unwrap();
    let request = axum::http::Request::builder()
        .method("PUT")
        .uri("/config")
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(axum::body::Body::from(
            json!({"config":{"scheduler_max_concurrent":limit}}).to_string(),
        ))
        .unwrap();
    let response = crate::app::router(state.clone())
        .oneshot(request)
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    Principal {
        user_id,
        username: "baseline".into(),
        role: "admin".into(),
        auth_revision,
        session_id: None,
    }
}

async fn run_scenarios(scenarios: Vec<Scenario>) {
    let url = std::env::var("TEST_DATABASE_URL").unwrap();
    assert!(
        url::Url::parse(&url)
            .unwrap()
            .path()
            .starts_with("/phase3_")
    );
    let admin = PgPoolOptions::new().connect(&url).await.unwrap();
    let window = std::env::var("APPMON_BASELINE_SECONDS")
        .map(|s| s.parse::<u64>().unwrap())
        .unwrap_or(30);
    for scenario in scenarios {
        let count = scenario.domains;
        let profile = scenario.profile;
        let window = if scenario.manual {
            window.max(45)
        } else {
            window
        };
        let limit = scenario.concurrency.unwrap_or(8);
        let schema = format!("baseline_{}", Uuid::new_v4().simple());
        sqlx::query(&format!("CREATE SCHEMA {schema}"))
            .execute(&admin)
            .await
            .unwrap();
        let search = format!("{schema},public");
        let pool = PgPoolOptions::new()
            .max_connections(10)
            .after_connect(move |connection, _| {
                let search = search.clone();
                Box::pin(async move {
                    sqlx::query("SELECT set_config('search_path',$1,false)")
                        .bind(search)
                        .execute(connection)
                        .await?;
                    Ok(())
                })
            })
            .connect(&url)
            .await
            .unwrap();
        crate::database::MIGRATOR.run(&pool).await.unwrap();
        let auth = crate::auth::AuthService::new(crate::auth::AuthOptions {
            signing_keys: [("baseline".into(), vec![17; 32])].into(),
            active_kid: "baseline".into(),
            issuer: "baseline".into(),
            audience: "baseline".into(),
            argon2_enabled: false,
            ttl_seconds: 3600,
        })
        .unwrap();
        let configuration = Arc::new(
            crate::configuration::ConfigurationService::new([23; 32], "baseline".into()).unwrap(),
        );
        configuration.initialize(&pool).await.unwrap();
        sqlx::query("INSERT INTO monitored_domains(domain,added_at,is_public,is_active,in_use) SELECT 'app-'||n||'.fixture.example',now(),true,true,true FROM generate_series(1,$1) n")
                .bind(count)
                .execute(&pool)
                .await
                .unwrap();
        let (checker, fixture) = crate::network::NetworkChecker::baseline_fixture(
            Duration::from_millis(scenario.delay_ms),
        )
        .await;
        let mut state = AppState::new(pool.clone(), Arc::new(auth), configuration);
        state.monitoring = Arc::new(MonitoringService::with_checker(checker));
        let actor = if scenario.concurrency.is_some() {
            let actor = configure_concurrency(&state, limit).await;
            let status = crate::monitor_status::snapshot(&state).await.unwrap();
            assert_eq!(status["limits"]["monitoring"], limit);
            assert_eq!(status["limits"]["manual"], 2);
            Some(actor)
        } else {
            None
        };
        if scenario.manual {
            sqlx::query("INSERT INTO monitored_domains(domain,added_at) SELECT 'manual-'||n||'.fixture.example',now() FROM generate_series(1,3) n")
                    .execute(&pool).await.unwrap();
        }
        // Hold the BE-01 synchronized burst constant while testing production dispatch.
        reconcile_schedules(&state).await.unwrap();
        sqlx::query(
            "UPDATE monitor_schedules s SET next_due_at=statement_timestamp(),
                    anchor_at=date_trunc('day',statement_timestamp())+make_interval(secs=>
                      (get_byte(uuid_send(s.domain_id),0)*256+
                       get_byte(uuid_send(s.domain_id),1)+s.schedule_revision)%s.interval_seconds)
                 FROM monitored_domains d WHERE s.domain_id=d.domain_id AND d.domain LIKE 'app-%'",
        )
        .execute(&pool)
        .await
        .unwrap();
        if scenario.manual {
            sqlx::query("UPDATE monitor_schedules s SET next_due_at=statement_timestamp()+interval '2 minutes' FROM monitored_domains d WHERE s.domain_id=d.domain_id AND d.domain LIKE 'manual-%'")
                    .execute(&pool).await.unwrap();
        }
        if scenario.concurrency.is_some() {
            println!("CONCURRENCY_PROFILE {limit} {profile}");
        }
        let started: chrono::DateTime<chrono::Utc> = sqlx::query_scalar("SELECT clock_timestamp()")
            .fetch_one(&pool)
            .await
            .unwrap();
        println!("BASELINE_START {count} {profile} {started}");
        let worker = tokio::spawn(run(state.clone()));
        let until = tokio::time::Instant::now() + Duration::from_secs(window);
        let mut peak_pending = 0;
        let mut peak_running = 0;
        let mut manual_job = None;
        let mut peak_manual = 0;
        let mut scheduled_with_two_manual = 0;
        while tokio::time::Instant::now() < until {
            let (pending, running, running_manual) = sqlx::query_as::<_, (i64, i64, i64)>(
                "SELECT count(*) FILTER (WHERE status='pending'),
                            count(*) FILTER (WHERE status='running'),
                            count(*) FILTER (WHERE status='running' AND source_kind='manual')
                     FROM jobs",
            )
            .fetch_one(&pool)
            .await
            .unwrap();
            peak_pending = peak_pending.max(pending);
            peak_running = peak_running.max(running);
            peak_manual = peak_manual.max(running_manual);
            if running_manual == 2 {
                scheduled_with_two_manual = scheduled_with_two_manual.max(running - running_manual);
            }
            assert!(running <= limit);
            assert!(running_manual <= 2);
            if scenario.manual
                && manual_job.is_none()
                && running == limit
                && pending + running == JOB_QUEUE_CAPACITY - MANUAL_QUEUE_RESERVE
            {
                let accepted = submit(
                    &state,
                    actor.as_ref().unwrap(),
                    Submit {
                        domains: (1..=3)
                            .map(|n| format!("manual-{n}.fixture.example"))
                            .collect(),
                        timeout_seconds: 20,
                        tls_port: 443,
                        override_pause: false,
                    },
                    "be03-mixed-timeout".into(),
                    "be03-fixture",
                )
                .await
                .expect(
                    "manual batch must be admitted when scheduled jobs use their full queue budget",
                );
                manual_job =
                    Some(serde_json::from_value::<Uuid>(accepted["job_id"].clone()).unwrap());
            }
            tokio::time::sleep_until(until.min(
                tokio::time::Instant::now()
                    + Duration::from_millis(if scenario.manual { 250 } else { 1000 }),
            ))
            .await;
        }
        if scenario.manual {
            let parent = manual_job.expect("scheduled queue must reach its reservation boundary");
            let (finished, first_wait_seconds, timed_out): (i64, Option<f64>, i64) = sqlx::query_as(
                    "SELECT count(*) FILTER(WHERE h.job_id IS NOT NULL),
                            min(EXTRACT(EPOCH FROM (j.started_at-j.submitted_at)))::double precision,
                            count(*) FILTER(WHERE h.http_error LIKE '%TIMEOUT%')
                     FROM jobs j LEFT JOIN check_history h ON h.job_id=j.job_id
                     WHERE j.parent_job_id=$1",
                ).bind(parent).fetch_one(&pool).await.unwrap();
            println!(
                "MANUAL_RESULT limit={limit} completed={finished} peak_manual={peak_manual} scheduled_with_two_manual={scheduled_with_two_manual} first_wait_seconds={first_wait_seconds:?}"
            );
            assert_eq!(finished, 3);
            assert_eq!(timed_out, 3);
            assert_eq!(peak_manual, 2);
            assert_eq!(scheduled_with_two_manual, limit - 2);
        }
        let result: Value = sqlx::query_scalar(
                "WITH observed AS (
                    SELECT domain_id,http_online,http_error,total_duration_ms FROM check_history
                    WHERE completed_at < $1 + make_interval(secs=>$2)
                ), started AS (
                    SELECT source_kind, EXTRACT(EPOCH FROM started_at-$1)*1000 AS burst_wait_ms
                    FROM jobs WHERE started_at < $1 + make_interval(secs=>$2)
                )
                SELECT jsonb_build_object(
                    'completed', (SELECT count(*) FROM observed),
                    'domains_observed', (SELECT count(DISTINCT domain_id) FROM observed),
                    'online', (SELECT count(*) FROM observed WHERE http_online),
                    'timeouts', (SELECT count(*) FROM observed WHERE http_error LIKE '%TIMEOUT%'),
                    'p95_probe_ms', (SELECT round(percentile_cont(0.95) WITHIN GROUP (ORDER BY total_duration_ms)::numeric,1) FROM observed),
                    'started', (SELECT count(*) FROM started),
                    'scheduled_started', (SELECT count(*) FROM started WHERE source_kind='scheduled'),
                    'p95_burst_wait_ms', (SELECT round(percentile_cont(0.95) WITHIN GROUP (ORDER BY burst_wait_ms)::numeric,1) FROM started)
                )",
            )
            .bind(started)
            .bind(window as f64)
            .fetch_one(&pool)
            .await
            .unwrap();
        println!(
            "BASELINE_RESULT {count} {profile} pending={peak_pending} running={peak_running} {result}"
        );
        state.cancel.cancel();
        worker.await.unwrap();
        let lag_count = state
            .monitoring
            .metric_text()
            .lines()
            .find_map(|line| {
                line.strip_prefix(
                    "app_mon_scheduler_start_lag_seconds_count{outcome=\"scheduled\"} ",
                )
                .map(|count| count.parse::<u64>().unwrap())
            })
            .expect("scheduler lag histogram must be exported");
        assert!(lag_count >= result["scheduled_started"].as_u64().unwrap());
        fixture.abort();
        pool.close().await;
        sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
            .execute(&admin)
            .await
            .unwrap();
        assert!(result["completed"].as_u64().unwrap() > 0);
        if profile == "timeout" {
            assert_eq!(result["completed"], result["timeouts"]);
        } else {
            assert_eq!(result["completed"], result["online"]);
        }
    }
}
