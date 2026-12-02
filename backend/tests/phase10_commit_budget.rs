use app_mon_backend::{
    config::Settings,
    database,
    history::{JobFence, commit_job},
};
use serde_json::{Value, json};
use sqlx::{PgPool, Row};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use uuid::Uuid;

async fn fixture(domain: &str) -> (PgPool, Uuid, Uuid, Uuid, i64) {
    let url = std::env::var("TEST_DATABASE_URL").unwrap();
    assert!(
        url::Url::parse(&url)
            .unwrap()
            .path()
            .starts_with("/phase3_")
    );
    let settings = Settings::parse(|key| {
        if key == "DATABASE_URL" {
            Some(url.clone())
        } else {
            None
        }
    })
    .unwrap();
    let pool = database::pool(&settings);
    database::MIGRATOR.run(&pool).await.unwrap();
    let did = Uuid::new_v4();
    let jid = Uuid::new_v4();
    let owner = Uuid::new_v4();
    let uid = Uuid::new_v4();
    sqlx::query("INSERT INTO monitored_domains(domain,added_at,domain_id,generation,schedule_revision,is_active,in_use,managed) VALUES($1,clock_timestamp(),$2,1,1,true,true,true)").bind(domain).bind(did).execute(&pool).await.unwrap();
    let revision: i64 = sqlx::query_scalar("SELECT revision FROM config_state WHERE singleton")
        .fetch_one(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO jobs(job_id,job_role,job_type,source_kind,owner_id,owner_name,payload_hash,domain,domain_id,generation,config_revision,timeout_seconds,tls_port,status,started_at,network_not_after,lease_owner,lease_token,lease_until,observation_seq,observed_at,claim_count) VALUES($1,'standalone','monitoring','manual',$2,'fixture','fixture',$3,$4,1,$5,20,443,'running',clock_timestamp(),clock_timestamp()+interval '20seconds',$6,1,clock_timestamp()+interval '45seconds',1,clock_timestamp(),1)").bind(jid).bind(uid).bind(domain).bind(did).bind(revision).bind(owner).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO monitor_domain_state(domain_id,generation,last_allocated_seq,last_applied_seq,active_job_id,active_lease_token,active_lease_owner,active_lease_until) VALUES($1,1,1,0,$2,1,$3,clock_timestamp()+interval '45seconds')").bind(did).bind(jid).bind(owner).execute(&pool).await.unwrap();
    (pool, did, jid, owner, revision)
}
fn observation() -> Value {
    json!({"checked_at":chrono::Utc::now(),"http":{"online":true,"status_code":200},"ssl":{"valid":true,"days_remaining":365},"evidence":{}})
}
async fn assert_not_published(pool: &PgPool, jid: Uuid) {
    let row=sqlx::query("SELECT (SELECT count(*) FROM check_commit_ledger WHERE job_id=$1) ledger,(SELECT count(*) FROM check_history WHERE job_id=$1) history,(SELECT status FROM jobs WHERE job_id=$1) status").bind(jid).fetch_one(pool).await.unwrap();
    assert_eq!(row.get::<i64, _>("ledger"), 0);
    assert_eq!(row.get::<i64, _>("history"), 0);
    assert_eq!(row.get::<String, _>("status"), "running");
}
#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL; total commit deadline"]
async fn total_commit_budget_includes_sequential_lock_waits() {
    let domain = "commit-budget.limits.test";
    let (pool, did, jid, owner, revision) = fixture(domain).await;
    let mut blockers = Vec::new();
    for query in [
        "SELECT singleton FROM config_state WHERE singleton FOR UPDATE",
        "SELECT domain FROM monitored_domains WHERE domain='commit-budget.limits.test' FOR UPDATE",
        "SELECT domain_id FROM monitor_domain_state WHERE domain_id=(SELECT domain_id FROM monitored_domains WHERE domain='commit-budget.limits.test') FOR UPDATE",
        "SELECT job_id FROM jobs WHERE domain='commit-budget.limits.test' FOR UPDATE",
    ] {
        let mut tx = pool.begin().await.unwrap();
        sqlx::query(query).fetch_one(&mut *tx).await.unwrap();
        blockers.push(tx);
    }
    let start = Instant::now();
    let mut releases = Vec::new();
    for (i, tx) in blockers.into_iter().enumerate() {
        releases.push(tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(1500 * (i as u64 + 1))).await;
            tx.commit().await.unwrap();
        }));
    }
    let result = commit_job(
        &pool,
        domain,
        did,
        1,
        revision,
        observation(),
        JobFence {
            job_id: jid,
            owner,
            token: 1,
        },
    )
    .await;
    let elapsed = start.elapsed();
    for task in releases {
        task.await.unwrap();
    }
    println!(
        "PHASE10_COMMIT_PROBE elapsed_seconds={} result_ok={}",
        elapsed.as_secs_f64(),
        result.is_ok()
    );
    assert!(elapsed <= Duration::from_millis(5500));
    assert_eq!(result.unwrap_err().code, "COMMIT_DEADLINE_EXCEEDED");
    assert_not_published(&pool, jid).await;
    pool.close().await;
}
#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL; pool wait included in commit deadline"]
async fn pool_wait_and_locks_share_one_budget() {
    let domain = "pool-and-locks.limits.test";
    let (pool, did, jid, owner, revision) = fixture(domain).await;
    let mut blockers = Vec::new();
    for query in [
        "SELECT singleton FROM config_state WHERE singleton FOR UPDATE",
        "SELECT domain FROM monitored_domains WHERE domain='pool-and-locks.limits.test' FOR UPDATE",
        "SELECT domain_id FROM monitor_domain_state WHERE domain_id=(SELECT domain_id FROM monitored_domains WHERE domain='pool-and-locks.limits.test') FOR UPDATE",
    ] {
        let mut tx = pool.begin().await.unwrap();
        sqlx::query(query).fetch_one(&mut *tx).await.unwrap();
        blockers.push(tx);
    }
    let mut held = Vec::new();
    for _ in 0..7 {
        held.push(pool.acquire().await.unwrap());
    }
    assert_eq!(pool.size(), 10);
    let first = held.pop().unwrap();
    let release_first = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(1500)).await;
        drop(first);
    });
    let mut releases = Vec::new();
    for (i, tx) in blockers.into_iter().enumerate() {
        releases.push(tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(3000 + 1500 * i as u64)).await;
            tx.commit().await.unwrap();
        }));
    }
    let start = Instant::now();
    let result = commit_job(
        &pool,
        domain,
        did,
        1,
        revision,
        observation(),
        JobFence {
            job_id: jid,
            owner,
            token: 1,
        },
    )
    .await;
    let elapsed = start.elapsed();
    drop(held);
    release_first.await.unwrap();
    for task in releases {
        task.await.unwrap();
    }
    println!("PHASE10_POOL_PLUS_LOCKS seconds={}", elapsed.as_secs_f64());
    assert!(elapsed <= Duration::from_millis(5500));
    assert_eq!(result.unwrap_err().code, "COMMIT_DEADLINE_EXCEEDED");
    assert_not_published(&pool, jid).await;
    pool.close().await;
}
#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL; pool exhaustion recovery"]
async fn exhausted_pool_fails_bounded_and_recovers() {
    let domain = "pool-exhausted.limits.test";
    let (pool, did, jid, owner, revision) = fixture(domain).await;
    let mut held = Vec::new();
    for _ in 0..10 {
        held.push(pool.acquire().await.unwrap());
    }
    let start = Instant::now();
    let fence = JobFence {
        job_id: jid,
        owner,
        token: 1,
    };
    let result = commit_job(&pool, domain, did, 1, revision, observation(), fence).await;
    let elapsed = start.elapsed();
    assert!(result.is_err());
    assert!(elapsed <= Duration::from_secs(3));
    drop(held);
    assert_not_published(&pool, jid).await;
    commit_job(&pool, domain, did, 1, revision, observation(), fence)
        .await
        .unwrap();
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM check_commit_ledger WHERE job_id=$1")
        .bind(jid)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(n, 1);
    assert!(pool.size() <= 10);
    println!(
        "PHASE10_POOL_EXHAUSTION bounded_seconds={} recovered=true",
        elapsed.as_secs_f64()
    );
    pool.close().await;
}
#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL; lost COMMIT acknowledgement and receipt replay"]
async fn delayed_commit_ack_uses_durable_receipt_and_deduplicates() {
    let domain = "ambiguous-commit.limits.test";
    let (pool, did, jid, owner, revision) = fixture(domain).await;
    let target = url::Url::parse(&std::env::var("TEST_DATABASE_URL").unwrap()).unwrap();
    let upstream = std::net::SocketAddr::new(
        target.host_str().unwrap().parse().unwrap(),
        target.port().unwrap_or(5432),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let delayed = Arc::new(AtomicBool::new(false));
    let seen = delayed.clone();
    let proxy = tokio::spawn(async move {
        loop {
            let Ok((client, _)) = listener.accept().await else {
                break;
            };
            let server = tokio::net::TcpStream::connect(upstream).await.unwrap();
            let (mut cr, mut cw) = client.into_split();
            let (mut sr, mut sw) = server.into_split();
            let seen = seen.clone();
            tokio::spawn(async move {
                let _ = tokio::io::copy(&mut cr, &mut sw).await;
            });
            tokio::spawn(async move {
                loop {
                    let mut head = [0u8; 5];
                    if sr.read_exact(&mut head).await.is_err() {
                        break;
                    }
                    let len = u32::from_be_bytes(head[1..5].try_into().unwrap()) as usize;
                    if !(4..=16 * 1024 * 1024).contains(&len) {
                        break;
                    }
                    let mut body = vec![0; len - 4];
                    if sr.read_exact(&mut body).await.is_err() {
                        break;
                    }
                    if head[0] == b'C' && body == b"COMMIT\0" && !seen.swap(true, Ordering::SeqCst)
                    {
                        tokio::time::sleep(Duration::from_secs(6)).await;
                    }
                    if cw.write_all(&head).await.is_err() || cw.write_all(&body).await.is_err() {
                        break;
                    }
                }
            });
        }
    });
    let mut routed = target;
    routed.set_host(Some("127.0.0.1")).unwrap();
    routed.set_port(Some(address.port())).unwrap();
    routed.query_pairs_mut().append_pair("sslmode", "disable");
    let settings = Settings::parse(|key| {
        if key == "DATABASE_URL" {
            Some(routed.to_string())
        } else {
            None
        }
    })
    .unwrap();
    let routed_pool = database::pool(&settings);
    let fence = JobFence {
        job_id: jid,
        owner,
        token: 1,
    };
    let start = Instant::now();
    let result = commit_job(&routed_pool, domain, did, 1, revision, observation(), fence).await;
    assert!(start.elapsed() <= Duration::from_millis(5500));
    assert_eq!(result.unwrap_err().code, "COMMIT_DEADLINE_EXCEEDED");
    assert!(
        delayed.load(Ordering::SeqCst),
        "server COMMIT ack was not actually intercepted"
    );
    let row=sqlx::query("SELECT result,status,(SELECT count(*) FROM check_commit_ledger WHERE job_id=$1) ledger FROM jobs WHERE job_id=$1").bind(jid).fetch_one(&pool).await.unwrap();
    assert_eq!(row.get::<String, _>("status"), "completed");
    assert_eq!(row.get::<i64, _>("ledger"), 1);
    let stored: Value = row.get("result");
    let replay = commit_job(&pool, domain, did, 1, revision, observation(), fence)
        .await
        .unwrap();
    assert_eq!(stored, replay);
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM check_history WHERE job_id=$1")
        .bind(jid)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(n, 1);
    println!(
        "PHASE10_AMBIGUOUS_COMMIT timeout=true durable_completed=true replay_same=true history=1"
    );
    tokio::time::timeout(Duration::from_secs(5), routed_pool.close())
        .await
        .unwrap();
    proxy.abort();
    pool.close().await;
}
