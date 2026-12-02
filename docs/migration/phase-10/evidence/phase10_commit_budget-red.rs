use app_mon_backend::{
    config::Settings,
    database,
    history::{JobFence, commit_job},
};
use serde_json::json;
use sqlx::Row;
use std::time::{Duration, Instant};
use uuid::Uuid;

#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL; staged locks test total commit deadline"]
async fn total_commit_budget_includes_sequential_lock_waits() {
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
    let domain = "commit-budget.limits.test";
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
    let result=commit_job(&pool,domain,did,1,revision,json!({"checked_at":chrono::Utc::now(),"http":{"online":true,"status_code":200},"ssl":{"valid":true,"days_remaining":365},"evidence":{}}),JobFence{job_id:jid,owner,token:1}).await;
    let elapsed = start.elapsed();
    for task in releases {
        task.await.unwrap();
    }
    let row=sqlx::query("SELECT (SELECT count(*) FROM check_commit_ledger WHERE job_id=$1) ledger,(SELECT count(*) FROM check_history WHERE job_id=$1) history,(SELECT status FROM jobs WHERE job_id=$1) status").bind(jid).fetch_one(&pool).await.unwrap();
    println!(
        "PHASE10_COMMIT_PROBE elapsed_seconds={} result_ok={} ledger={} history={} status={}",
        elapsed.as_secs_f64(),
        result.is_ok(),
        row.get::<i64, _>("ledger"),
        row.get::<i64, _>("history"),
        row.get::<String, _>("status")
    );
    assert!(
        elapsed <= Duration::from_millis(5500),
        "whole commit operation exceeded5s budget: {elapsed:?}"
    );
    assert!(
        result.is_err(),
        "sequential waits beyond5s mustnotpublish success"
    );
    assert_eq!(row.get::<i64, _>("ledger"), 0);
    assert_eq!(row.get::<i64, _>("history"), 0);
    pool.close().await;
}
