//! Isolated scheduler baseline. Run the ignored test with a disposable phase3_ database.
use super::*;
use sqlx::postgres::PgPoolOptions;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires isolated TimescaleDB and wildcard TLS fixture"]
async fn phase_one_comparison() {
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
    for count in [12, 100, 500, 1000] {
        for (profile, delay) in if count == 12 {
            [("manual", 750), ("digest", 750), ("restart", 750)]
        } else {
            [("normal", 10), ("slow", 750), ("timeout", 30_000)]
        } {
            if !std::env::var("P1_FILTER").unwrap_or_default().is_empty()
                && !std::env::var("P1_FILTER").unwrap().contains(profile)
            {
                continue;
            }
            crate::network::P1_RECOVER.store(false, std::sync::atomic::Ordering::SeqCst);
            let window = if profile == "restart" {
                55
            } else if count == 12 {
                15
            } else {
                window
            };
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
                crate::configuration::ConfigurationService::new([23; 32], "baseline".into())
                    .unwrap(),
            );
            configuration.initialize(&pool).await.unwrap();
            sqlx::query("INSERT INTO monitored_domains(domain_id,domain,added_at,is_public,is_active,in_use) SELECT md5(n::text)::uuid, 'app-'||n||'.fixture.example',now(),true,true,true FROM generate_series(1,$1) n")
                .bind(count)
                .execute(&pool)
                .await
                .unwrap();
            let (checker, fixture) =
                crate::network::NetworkChecker::baseline_fixture(Duration::from_millis(delay))
                    .await;
            let mut state = AppState::new(pool.clone(), Arc::new(auth), configuration);
            state.monitoring = Arc::new(MonitoringService::with_checker(checker));
            // Hold the BE-01 synchronized burst constant while testing production dispatch.
            reconcile_schedules(&state).await.unwrap();
            sqlx::query(
                "UPDATE monitor_schedules s SET next_due_at=statement_timestamp(),
                    anchor_at=date_trunc('day',statement_timestamp())+make_interval(secs=>
                      (get_byte(uuid_send(s.domain_id),0)*256+
                       get_byte(uuid_send(s.domain_id),1)+s.schedule_revision)%s.interval_seconds)",
            )
            .execute(&pool)
            .await
            .unwrap();
            if count == 12 {
                sqlx::query("UPDATE monitor_schedules SET anchor_at=statement_timestamp(),next_due_at=statement_timestamp()").execute(&pool).await.unwrap();
            }
            if profile == "digest" {
                sqlx::raw_sql("CREATE SEQUENCE fixture_digest_attempts;
                 CREATE FUNCTION pg_advisory_xact_lock(integer) RETURNS void LANGUAGE plpgsql AS $$
                 BEGIN IF $1 = 746521905 THEN PERFORM nextval('fixture_digest_attempts'); RAISE EXCEPTION 'fixture SSL digest failure'; END IF;
                 PERFORM pg_catalog.pg_advisory_xact_lock($1::bigint); END; $$;").execute(&pool).await.unwrap();
            }
            if profile == "manual" || profile == "digest" {
                crate::auth::bootstrap(
                    &pool,
                    &state.auth,
                    "baseline",
                    "baseline-fixture-password".into(),
                )
                .await
                .unwrap();
                let (user_id, auth_revision): (Uuid, i64) = sqlx::query_as(
                    "SELECT user_id,auth_revision FROM users WHERE username='baseline'",
                )
                .fetch_one(&pool)
                .await
                .unwrap();
                let actor = Principal {
                    user_id,
                    auth_revision,
                    username: "baseline".into(),
                    role: "admin".into(),
                    session_id: None,
                };
                for n in 1..=12 {
                    let key = format!("p1-verify-job-{n:04}");
                    let input = || Submit {
                        domains: vec![format!("app-{n}.fixture.example")],
                        timeout_seconds: 20,
                        tls_port: 443,
                        override_pause: false,
                    };
                    let id = submit(&state, &actor, input(), key.clone(), "p1-fixture")
                        .await
                        .unwrap();
                    let replay = submit(&state, &actor, input(), key, "p1-fixture")
                        .await
                        .unwrap();
                    assert_eq!(id["job_id"], replay["job_id"]);
                }
            }
            let started: chrono::DateTime<chrono::Utc> =
                sqlx::query_scalar("SELECT clock_timestamp()")
                    .fetch_one(&pool)
                    .await
                    .unwrap();
            println!("BASELINE_START {count} {profile} {started}");
            let mut child = if profile == "restart" {
                Some(
                    std::process::Command::new(std::env::current_exe().unwrap())
                        .args(["--ignored", "--nocapture", "p1_child"])
                        .env("P1_SCHEMA", &schema)
                        .spawn()
                        .unwrap(),
                )
            } else {
                None
            };
            let mut worker = if child.is_none() {
                Some(tokio::spawn(run(state.clone())))
            } else {
                None
            };
            let mut restarted = false;
            let mut failures = 0i64;
            let mut done_at = None;
            let mut peak_manual = 0i64;
            let mut during = 0i64;
            let start = tokio::time::Instant::now();
            let until = tokio::time::Instant::now() + Duration::from_secs(window);
            let mut peak_pending = 0;
            let mut peak_running = 0;
            while tokio::time::Instant::now() < until {
                let (pending, running) = sqlx::query_as::<_, (i64, i64)>(
                    "SELECT count(*) FILTER (WHERE status='pending'),count(*) FILTER (WHERE status='running') FROM jobs",
                )
                .fetch_one(&pool)
                .await
                .unwrap();
                peak_pending = peak_pending.max(pending);
                peak_running = peak_running.max(running);
                if count == 12 {
                    let (done,manual,due):(i64,i64,i64)=sqlx::query_as("SELECT (SELECT count(*) FROM check_history),(SELECT count(*) FROM jobs WHERE source_kind='manual' AND status='running'),(SELECT count(*) FROM monitor_schedules WHERE enabled AND next_due_at<=clock_timestamp())").fetch_one(&pool).await.unwrap();
                    peak_manual = peak_manual.max(manual);
                    if profile == "restart" && running > 0 && !restarted {
                        let mut process = child.take().unwrap();
                        process.kill().unwrap();
                        process.wait().unwrap();
                        worker = Some(tokio::spawn(run(state.clone())));
                        restarted = true;
                    }
                    if profile == "digest" && start.elapsed().as_secs() >= 5 && failures == 0 {
                        during = done;
                        failures = sqlx::query_scalar(
                            "SELECT last_value FROM fixture_digest_attempts WHERE is_called",
                        )
                        .fetch_one(&pool)
                        .await
                        .unwrap();
                        sqlx::query("DROP FUNCTION pg_advisory_xact_lock(integer)")
                            .execute(&pool)
                            .await
                            .unwrap();
                    }
                    if pending + running + due == 0 && done > 0 && done_at.is_none() {
                        done_at = Some(start.elapsed().as_millis());
                    }
                }
                tokio::time::sleep_until(until.min(
                    tokio::time::Instant::now()
                        + Duration::from_millis(if count == 12 { 100 } else { 1000 }),
                ))
                .await;
            }
            let result: Value = sqlx::query_scalar(
                "WITH observed AS (
                    SELECT domain_id,http_online,http_error,total_duration_ms FROM check_history
                    WHERE completed_at < $1 + make_interval(secs=>$2)
                ), started AS (
                    SELECT EXTRACT(EPOCH FROM started_at-$1)*1000 AS burst_wait_ms
                    FROM jobs WHERE started_at < $1 + make_interval(secs=>$2)
                )
                SELECT jsonb_build_object(
                    'completed', (SELECT count(*) FROM observed),
                    'domains_observed', (SELECT count(DISTINCT domain_id) FROM observed),
                    'online', (SELECT count(*) FROM observed WHERE http_online),
                    'timeouts', (SELECT count(*) FROM observed WHERE http_error LIKE '%TIMEOUT%'),
                    'p95_probe_ms', (SELECT round(percentile_cont(0.95) WITHIN GROUP (ORDER BY total_duration_ms)::numeric,1) FROM observed),
                    'started', (SELECT count(*) FROM started),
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
            if count != 12 {
                // Stop new arrivals only after measuring the full burst. Leave queued and claimed jobs intact.
                crate::network::P1_RECOVER.store(true, std::sync::atomic::Ordering::SeqCst);
                if count == 1000 && profile == "timeout" {
                    // Continue real schedules during the recovery window.
                    for seconds in [0, 10, 20, 30, 40, 50, 60] {
                        tokio::time::sleep_until(until + Duration::from_secs(seconds)).await;
                        let snapshot:Value=sqlx::query_scalar("SELECT jsonb_build_object(
                            'due',(SELECT count(*) FROM monitor_schedules WHERE enabled AND next_due_at<=clock_timestamp()),
                            'pending',(SELECT count(*) FROM jobs WHERE status='pending'),
                            'running',(SELECT count(*) FROM jobs WHERE status='running'),
                            'fresh',(SELECT count(DISTINCT domain_id) FROM check_history WHERE completed_at>clock_timestamp()-interval '60 seconds' AND http_online))").fetch_one(&pool).await.unwrap();
                        println!("RECOVERY {seconds} {snapshot}");
                    }
                }
                let drain_start = tokio::time::Instant::now();
                let mut drained = false;
                for _ in 0..600 {
                    sqlx::query("UPDATE monitor_schedules SET next_due_at=clock_timestamp()+interval '1 hour' WHERE next_due_at<=clock_timestamp()").execute(&pool).await.unwrap();
                    let active: i64 = sqlx::query_scalar(
                        "SELECT count(*) FROM jobs WHERE status IN ('pending','running')",
                    )
                    .fetch_one(&pool)
                    .await
                    .unwrap();
                    if active == 0 {
                        drained = true;
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(250)).await;
                }
                assert!(drained);
                done_at = Some(drain_start.elapsed().as_millis());
            }
            state.cancel.cancel();
            worker.unwrap().await.unwrap();
            let audit:Value=sqlx::query_scalar("SELECT jsonb_build_object(
                'jobs',(SELECT count(*) FROM jobs WHERE job_type='monitoring'),
                'coalesced',(SELECT count(*) FROM jobs WHERE status='cancelled' AND error_code='COALESCED'),
                'completed',(SELECT count(*) FROM jobs WHERE status='completed' AND job_type='monitoring'),
                'active',(SELECT count(*) FROM jobs WHERE status IN ('pending','running')),
                'leases',(SELECT count(*) FROM monitor_domain_state WHERE active_job_id IS NOT NULL),
                'recovered',(SELECT sum(recovery_count) FROM jobs),
                'manual',(SELECT count(*) FROM jobs WHERE source_kind='manual'),
                'history',(SELECT count(*) FROM check_history),
                'ledger',(SELECT count(*) FROM check_commit_ledger),
                'matched',(SELECT count(DISTINCT j.job_id) FROM jobs j JOIN check_history h USING(job_id) JOIN check_commit_ledger l ON l.job_id=j.job_id AND l.history_id=h.id AND l.checked_at=h.checked_at))").fetch_one(&pool).await.unwrap();
            println!(
                "AUDIT {count} {profile} drain_ms={done_at:?} peak_manual={peak_manual} failures={failures} during={during} {audit}"
            );
            assert!(done_at.is_some());
            assert_eq!(audit["active"], 0);
            assert_eq!(audit["leases"], 0);
            assert_eq!(
                audit["jobs"].as_i64().unwrap(),
                audit["completed"].as_i64().unwrap() + audit["coalesced"].as_i64().unwrap()
            );
            for k in ["history", "ledger", "matched"] {
                assert_eq!(audit[k], audit["completed"]);
            }
            if profile == "restart" {
                assert!(restarted && audit["recovered"].as_i64().unwrap() > 0);
            }
            if profile == "manual" || profile == "digest" {
                assert_eq!(audit["manual"], 12);
                assert!(peak_manual <= 2);
            }
            if profile == "digest" {
                assert!(failures > 0);
            }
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
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore]
async fn p1_child() {
    let url = std::env::var("TEST_DATABASE_URL").unwrap();
    let schema = std::env::var("P1_SCHEMA").unwrap();
    assert!(schema.starts_with("baseline_"));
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
    let (checker, _fixture) =
        crate::network::NetworkChecker::baseline_fixture(Duration::from_millis(750)).await;
    let mut state = AppState::new(pool.clone(), Arc::new(auth), configuration);
    state.monitoring = Arc::new(MonitoringService::with_checker(checker));

    run(state).await;
}
