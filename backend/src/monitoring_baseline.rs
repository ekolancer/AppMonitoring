//! Isolated scheduler baseline. Run the ignored test with a disposable phase3_ database.
use super::*;
use sqlx::postgres::PgPoolOptions;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires isolated TimescaleDB and wildcard TLS fixture"]
async fn scheduler_baseline_be01() {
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
    for count in [100, 500, 1000] {
        for (profile, delay) in [("normal", 10), ("slow", 750), ("timeout", 30_000)] {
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
            sqlx::query("INSERT INTO monitored_domains(domain,added_at,is_public,is_active,in_use) SELECT 'app-'||n||'.fixture.example',now(),true,true,true FROM generate_series(1,$1) n")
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
            let started: chrono::DateTime<chrono::Utc> =
                sqlx::query_scalar("SELECT clock_timestamp()")
                    .fetch_one(&pool)
                    .await
                    .unwrap();
            println!("BASELINE_START {count} {profile} {started}");
            let worker = tokio::spawn(run(state.clone()));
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
                tokio::time::sleep_until(
                    until.min(tokio::time::Instant::now() + Duration::from_secs(1)),
                )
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
            assert!(lag_count >= result["started"].as_u64().unwrap());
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
