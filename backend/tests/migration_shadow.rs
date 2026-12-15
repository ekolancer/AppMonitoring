use app_mon_backend::{
    app::AppState,
    auth::{AuthOptions, AuthService},
    configuration::ConfigurationService,
    database,
    history::{self, JobFence},
    importer,
};
use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::{PgPool, Row};
use std::{collections::BTreeMap, sync::Arc, time::Duration};
use uuid::Uuid;

async fn proof(pool: &PgPool) -> Value {
    let tables: Value = serde_json::from_str(include_str!("../src/import-schema.json")).unwrap();
    let mut counts = serde_json::Map::new();
    for table in tables.as_array().unwrap() {
        let name = table["name"].as_str().unwrap();
        let row:Value=sqlx::query_scalar(&format!("SELECT jsonb_build_object('count',count(*),'sum_hash',coalesce(sum(hashtextextended(to_jsonb(t)::text,0)::numeric),0)::text) FROM {name} t")).fetch_one(pool).await.unwrap();
        counts.insert(name.into(), row);
    }
    Value::Object(counts)
}
#[tokio::test]
#[ignore = "TEST-056 requires isolated phase3_ PostgreSQL database"]
async fn shadow_replay_preserves_legacy_snapshot_and_pending_sent_outbox() {
    let url = std::env::var("TEST_DATABASE_URL").unwrap();
    let parsed = url::Url::parse(&url).unwrap();
    assert!(parsed.path().starts_with("/phase3_"));
    assert!(matches!(parsed.host_str(), Some("127.0.0.1" | "localhost")));
    let admin = sqlx::postgres::PgPoolOptions::new()
        .max_connections(2)
        .connect(&url)
        .await
        .unwrap();
    let suffix = Uuid::new_v4().simple();
    let source_name = format!("phase3_shadow_source_{suffix}");
    let target_name = format!("phase3_shadow_target_{suffix}");
    for name in [&source_name, &target_name] {
        sqlx::query(&format!("CREATE DATABASE {name}"))
            .execute(&admin)
            .await
            .unwrap();
    }
    let mut u = parsed.clone();
    u.set_path(&format!("/{source_name}"));
    let source = sqlx::postgres::PgPoolOptions::new()
        .max_connections(3)
        .connect(u.as_str())
        .await
        .unwrap();
    u.set_path(&format!("/{target_name}"));
    let target = sqlx::postgres::PgPoolOptions::new()
        .max_connections(4)
        .connect(u.as_str())
        .await
        .unwrap();
    sqlx::raw_sql(include_str!("fixtures/legacy-schema.sql"))
        .execute(&source)
        .await
        .unwrap();
    database::MIGRATOR.run(&target).await.unwrap();
    let mut fixture: Value =
        serde_json::from_str(include_str!("fixtures/legacy-snapshot.json")).unwrap();
    let mut sent = fixture["tables"]["alert_outbox"][0].clone();
    sent["id"] = json!(18);
    sent["status"] = json!("sent");
    sent["sent_at"] = json!("2026-11-01T00:00:02Z");
    fixture["tables"]["alert_outbox"]
        .as_array_mut()
        .unwrap()
        .push(sent);
    for (key, value) in [
        ("telegram_alerts_enabled", "false"),
        ("alert_failure_threshold", "1"),
    ] {
        let rows = fixture["tables"]["app_config"].as_array_mut().unwrap();
        if let Some(row) = rows.iter_mut().find(|r| r["key"] == key) {
            row["value"] = json!(value);
        } else {
            rows.push(json!({"key":key,"value":value}));
        }
    }
    let specs: Value = serde_json::from_str(include_str!("../src/import-schema.json")).unwrap();
    for spec in specs.as_array().unwrap() {
        let name = spec["name"].as_str().unwrap();
        let columns = spec["columns"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| format!("\"{}\"", c["name"].as_str().unwrap()))
            .collect::<Vec<_>>()
            .join(",");
        let query = format!(
            "INSERT INTO {name} ({columns}) SELECT {columns} FROM jsonb_populate_record(NULL::{name},$1)"
        );
        for row in fixture["tables"][name].as_array().unwrap() {
            sqlx::query(&query)
                .bind(row)
                .execute(&source)
                .await
                .unwrap();
        }
    }
    let old_before = proof(&source).await;
    let mut zones: BTreeMap<String, String> =
        serde_json::from_value(fixture["naive_timezones"].clone()).unwrap();
    zones.insert("alert_outbox.sent_at".into(), "UTC".into());
    let snapshot = importer::export_snapshot(&source, zones).await.unwrap();
    let snapshot_hash = format!("{:x}", Sha256::digest(&snapshot));
    let config = Arc::new(ConfigurationService::new([73; 32], "shadow-fixture".into()).unwrap());
    importer::apply(
        &target,
        importer::parse_snapshot(&snapshot).unwrap(),
        &config,
    )
    .await
    .unwrap();
    config.initialize(&target).await.unwrap();
    let imported_before: Value = sqlx::query_scalar(
        "SELECT jsonb_agg(to_jsonb(o) ORDER BY id) FROM alert_outbox o WHERE id IN(17,18)",
    )
    .fetch_one(&target)
    .await
    .unwrap();
    assert_eq!(imported_before[0]["status"], "pending");
    assert_eq!(imported_before[0]["import_hold"], true);
    assert_eq!(imported_before[1]["status"], "sent");
    let auth = Arc::new(
        AuthService::new(AuthOptions {
            signing_keys: BTreeMap::from([("shadow".into(), vec![31; 32])]),
            active_kid: "shadow".into(),
            issuer: "shadow".into(),
            audience: "shadow".into(),
            argon2_enabled: false,
            ttl_seconds: 3600,
        })
        .unwrap(),
    );
    let state = AppState::new(target.clone(), auth, config);
    assert!(!app_mon_backend::alert_delivery::enabled(&state).await);
    let d = sqlx::query("SELECT domain,domain_id,generation FROM monitored_domains LIMIT 1")
        .fetch_one(&target)
        .await
        .unwrap();
    let domain: String = d.get("domain");
    let did: Uuid = d.get("domain_id");
    let generation: i64 = d.get("generation");
    let revision: i64 = sqlx::query_scalar("SELECT revision FROM config_state WHERE singleton")
        .fetch_one(&target)
        .await
        .unwrap();
    sqlx::query("INSERT INTO monitor_domain_state(domain_id,generation) VALUES($1,$2)")
        .bind(did)
        .bind(generation)
        .execute(&target)
        .await
        .unwrap();
    let timeline: Value = serde_json::from_str(include_str!(
        "../../docs/migration/phase-0/fixtures/incidents-sla.json"
    ))
    .unwrap();
    let events = timeline["cases"][0]["events"].as_array().unwrap();
    let mut committed = Vec::new();
    for (i, event) in events.iter().enumerate() {
        let seq = i as i64 + 1;
        let job = Uuid::new_v4();
        let owner = Uuid::new_v4();
        let observed = DateTime::parse_from_rfc3339(event["at"].as_str().unwrap())
            .unwrap()
            .with_timezone(&Utc);
        sqlx::query("INSERT INTO jobs(job_id,job_role,job_type,source_kind,owner_id,owner_name,payload_hash,domain,domain_id,generation,config_revision,timeout_seconds,tls_port,status,lease_owner,lease_token,lease_until,network_not_after,observation_seq,observed_at) VALUES($1,'standalone','monitoring','manual',$2,'shadow-fixture','shadow',$3,$4,$5,$6,20,443,'running',$2,1,clock_timestamp()+interval '30 seconds',clock_timestamp()+interval '20 seconds',$7,$8)").bind(job).bind(owner).bind(&domain).bind(did).bind(generation).bind(revision).bind(seq).bind(observed).execute(&target).await.unwrap();
        sqlx::query("UPDATE monitor_domain_state SET active_job_id=$2,active_lease_owner=$3,active_lease_token=1,active_lease_until=clock_timestamp()+interval '30 seconds',last_allocated_seq=$4 WHERE domain_id=$1").bind(did).bind(job).bind(owner).bind(seq).execute(&target).await.unwrap();
        let result = json!({"checked_at":event["at"],"http":{"online":event["online"],"status_code":if event["online"]==true{200}else{503},"latency_ms":5.0},"ssl":{"valid":true},"evidence":{"total_duration_ms":5.0}});
        let fence = JobFence {
            job_id: job,
            owner,
            token: 1,
        };
        let stored = history::commit_job(
            &target,
            &domain,
            did,
            generation,
            revision,
            result.clone(),
            fence,
        )
        .await
        .unwrap();
        committed.push((fence, result, stored));
    }
    let incident:(i64,Option<f64>)=sqlx::query_as("SELECT count(*)::bigint,max(extract(epoch FROM(resolved_at-opened_at))::double precision) FROM monitor_incidents").fetch_one(&target).await.unwrap();
    assert_eq!(incident, (1, Some(120.0)));
    let before_count: i64 = sqlx::query_scalar("SELECT count(*) FROM check_history")
        .fetch_one(&target)
        .await
        .unwrap();
    let (last, result, stored) = committed.last().unwrap();
    let duplicate = history::commit_job(
        &target,
        &domain,
        did,
        generation,
        revision,
        result.clone(),
        *last,
    )
    .await
    .unwrap();
    assert_eq!(&duplicate, stored);
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM check_history")
            .fetch_one(&target)
            .await
            .unwrap(),
        before_count
    );
    let late = Uuid::new_v4();
    let owner = Uuid::new_v4();
    sqlx::query("INSERT INTO jobs(job_id,job_role,job_type,source_kind,owner_id,owner_name,payload_hash,domain,domain_id,generation,config_revision,timeout_seconds,tls_port,status,lease_owner,lease_token,lease_until,network_not_after,observation_seq,observed_at) VALUES($1,'standalone','monitoring','manual',$2,'shadow-fixture','late',$3,$4,$5,$6,20,443,'running',$2,1,clock_timestamp()+interval '30 seconds',clock_timestamp()+interval '20 seconds',2,'2026-11-26T00:01:00Z')").bind(late).bind(owner).bind(&domain).bind(did).bind(generation).bind(revision).execute(&target).await.unwrap();
    sqlx::query("UPDATE monitor_domain_state SET active_job_id=$2,active_lease_owner=$3,active_lease_token=1 WHERE domain_id=$1").bind(did).bind(late).bind(owner).execute(&target).await.unwrap();
    assert_eq!(
        history::commit_job(
            &target,
            &domain,
            did,
            generation,
            revision,
            committed[1].1.clone(),
            JobFence {
                job_id: late,
                owner,
                token: 1
            }
        )
        .await
        .err()
        .unwrap()
        .code,
        "STALE_JOB"
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM monitor_incidents WHERE resolved_at IS NULL"
        )
        .fetch_one(&target)
        .await
        .unwrap(),
        0
    );
    let sender = tokio::spawn(app_mon_backend::alert_delivery::run(state.clone()));
    tokio::time::sleep(Duration::from_millis(1200)).await;
    state.cancel.cancel();
    sender.await.unwrap();
    let imported_after: Value = sqlx::query_scalar(
        "SELECT jsonb_agg(to_jsonb(o) ORDER BY id) FROM alert_outbox o WHERE id IN(17,18)",
    )
    .fetch_one(&target)
    .await
    .unwrap();
    assert_eq!(imported_before, imported_after);
    assert_eq!(state.monitoring.active_probes(), 0);
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT coalesce(sum(attempts),0)::bigint FROM alert_outbox")
            .fetch_one(&target)
            .await
            .unwrap(),
        0
    );
    assert_eq!(old_before, proof(&source).await);
    let report = json!({"status":"PASS","test_id":"TEST-056","legacy_snapshot_sha256":snapshot_hash,"timeline":"phase-0/fixtures/incidents-sla.json INCIDENT-RECOVERY, domain remapped to synthetic imported domain","replayed_observations":events.len(),"runtime_incidents":1,"runtime_incident_duration_seconds":120,"duplicate_job_kept_row_count":true,"late_lower_sequence_rejected":true,"old_db_unchanged":true,"imported_pending_held":true,"imported_sent_not_resent":true,"outbox_attempts":0,"scheduler_started":false,"sender_gate_enabled":false,"production_sender_loop_exercised":true,"active_target_probes":0,"live_provider_disabled_in_test_binary":true,"production_accessed":false,"mismatch_ledger":[{"difference":"Incident time source","legacy":"processing wall clock per F0 source; requires frozen clock for deterministic replay","rust":"committed observation time/fence; actual replay resolved120seconds","classification":"intended reliability change"},{"difference":"Imported unresolved legacy episode","legacy":"retained in legacy incidents table","rust":"not silently merged with new runtime monitor_incidents","classification":"operator episode reconciliation remains explicit"}]});
    if let Ok(path) = std::env::var("PHASE10_SHADOW_REPORT") {
        std::fs::write(path, serde_json::to_vec_pretty(&report).unwrap()).unwrap();
    }
    source.close().await;
    target.close().await;
    for name in [&source_name, &target_name] {
        // PostgreSQL may retain a backend briefly after the pool closes.
        sqlx::query(&format!("DROP DATABASE {name} WITH (FORCE)"))
            .execute(&admin)
            .await
            .unwrap();
    }
    admin.close().await;
}
