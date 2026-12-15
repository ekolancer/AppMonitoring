use app_mon_backend::{
    app::{self, AppState},
    auth::AuthService,
    config::SecuritySettings,
    configuration::ConfigurationService,
};
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use chrono::{DateTime, Datelike, Utc};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::{Row, postgres::PgPoolOptions};
use std::{collections::BTreeMap, sync::Arc};
use tower::ServiceExt;
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::var("APPMON_PRODUCTION_CONTINUITY_FIXTURE").as_deref() != Ok("1") {
        return Err("explicit rehearsal flag required".into());
    }
    let url = std::env::var("DATABASE_URL")?;
    let parsed = url::Url::parse(&url)?;
    if parsed.path() != "/rust_import"
        && parsed.path() != "/rust_import_amd64"
        && !parsed.path().starts_with("/appmon_restore_phase10")
    {
        return Err("owned rehearsal database required".into());
    }
    let pool = PgPoolOptions::new()
        .max_connections(3)
        .connect(&url)
        .await?;
    let security = SecuritySettings::load().map_err(std::io::Error::other)?;
    let auth = Arc::new(AuthService::new(security.auth).map_err(std::io::Error::other)?);
    let config = Arc::new(
        ConfigurationService::new(security.master_key, security.master_key_id)
            .map_err(std::io::Error::other)?,
    );
    let user=sqlx::query("SELECT username,user_id,role,auth_revision FROM users WHERE is_active AND role='admin' ORDER BY username LIMIT 1").fetch_one(&pool).await?;
    let token = auth.issue_token(
        user.get("username"),
        user.get("user_id"),
        user.get("role"),
        user.get("auth_revision"),
    )?;
    // Only this owned local fixture may append the continuity sample.
    let before: i64 = sqlx::query_scalar("SELECT count(*) FROM check_history").fetch_one(&pool).await?;
    let imported_hash: String = sqlx::query_scalar("SELECT coalesce(sum(hashtextextended(to_jsonb(h)::text,0)::numeric),0)::text FROM check_history h").fetch_one(&pool).await?;
    let target = sqlx::query("SELECT domain,domain_id,generation FROM monitored_domains WHERE is_active AND retired_at IS NULL ORDER BY domain LIMIT 1").fetch_one(&pool).await?;
    let domain: String = target.get("domain");
    let revision: i64 = sqlx::query_scalar("SELECT revision FROM config_state WHERE singleton").fetch_one(&pool).await?;
    let result = app_mon_backend::history::commit(&pool, &domain, target.get("domain_id"), target.get("generation"), revision,
        json!({"checked_at":Utc::now().to_rfc3339(),"http":{"online":true,"status_code":200,"latency_ms":12.5},"ssl":{},"evidence":{}})).await.map_err(|_| "continuity commit failed")?;
    let appended_id = result["history_id"].as_i64();
    let after: i64 = sqlx::query_scalar("SELECT count(*) FROM check_history").fetch_one(&pool).await?;
    assert_eq!(after,before+1);
    let new_id: i32 = sqlx::query_scalar("SELECT id FROM check_history WHERE domain=$1 ORDER BY checked_at DESC,id DESC LIMIT 1").bind(&domain).fetch_one(&pool).await?;
    let unchanged_hash: String = sqlx::query_scalar("SELECT coalesce(sum(hashtextextended(to_jsonb(h)::text,0)::numeric),0)::text FROM check_history h WHERE id<>$1").bind(new_id).fetch_one(&pool).await?;
    assert_eq!(imported_hash,unchanged_hash);
    let _ = appended_id;
    let app = app::router(AppState::new(pool.clone(), auth, config));
    let expected:Vec<(String,DateTime<Utc>)>=sqlx::query_as("SELECT DISTINCT ON(d.domain) d.domain,h.checked_at FROM monitored_domains d JOIN check_history h ON h.domain=d.domain ORDER BY d.domain,h.checked_at DESC,h.id DESC").fetch_all(&pool).await?;
    let expected: BTreeMap<_, _> = expected.into_iter().collect();
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/monitor/results")
                .header("authorization", format!("Bearer {token}"))
                .body(Body::empty())?,
        )
        .await?;
    assert_eq!(response.status(), 200);
    let latest: Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 2 * 1024 * 1024).await?)?;
    let rows = latest["results"]
        .as_array()
        .ok_or("latest array expected")?;
    let mut matched = 0;
    for row in rows {
        let domain = row["domain"].as_str().ok_or("domain missing")?;
        if let Some(expected) = expected.get(domain) {
            let observed = DateTime::parse_from_rfc3339(
                row["checked_at"].as_str().ok_or("timestamp missing")?,
            )?
            .with_timezone(&Utc);
            assert!((observed.timestamp_micros() - expected.timestamp_micros()).abs() <= 1, "timestamp differs beyond PostgreSQL microsecond rounding");
            matched += 1;
        }
    }
    assert_eq!(matched, expected.len());
    let sample = expected.keys().next().ok_or("sample domain absent")?;
    let newest = expected[sample].with_timezone(&chrono_tz::Asia::Jakarta);
    let year = newest.year(); let month = newest.month();
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/sla/{sample}?year={year}&month={month}"))
                .header("authorization", format!("Bearer {token}"))
                .body(Body::empty())?,
        )
        .await?;
    assert_eq!(response.status(), 200);
    let sla: Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 2 * 1024 * 1024).await?)?;
    let count:i64=sqlx::query_scalar("SELECT count(*) FROM check_history WHERE domain=$1 AND extract(year from checked_at AT TIME ZONE 'Asia/Jakarta')::int=$2 AND extract(month from checked_at AT TIME ZONE 'Asia/Jakarta')::int=$3").bind(sample).bind(year).bind(month as i32).fetch_one(&pool).await?;
    assert_eq!(sla["raw_checks"].as_i64(), Some(count));
    assert_eq!(sla["completeness"], "partial");
    let response = app
        .oneshot(
            Request::builder()
                .uri("/report/pdf?limit=10")
                .header("authorization", format!("Bearer {token}"))
                .body(Body::empty())?,
        )
        .await?;
    assert_eq!(response.status(), 200);
    let pdf = to_bytes(response.into_body(), 2 * 1024 * 1024).await?;
    assert!(pdf.starts_with(b"%PDF-"));
    println!(
        "{}",
        json!({"status":"PASS","history_before_continuity":before,"history_after_continuity":after,"old_history_hash_unchanged":true,"production_commit_path_used":true,"synthetic_observation":true,"latest_domains_matched":matched,"sample_sla_raw_checks":count,"sample_sla_completeness":sla["completeness"],"sample_sla_quality_reasons":sla["quality_reasons"],"lifecycle_history_complete":sla["method"]["lifecycle_history_complete"],"pdf_bytes":pdf.len(),"pdf_sha256":format!("{:x}",Sha256::digest(&pdf)),"worker_started":false,"outbound_target_requests":false,"actual_names_redacted":true})
    );
    pool.close().await;
    Ok(())
}
