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
use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::{Row, postgres::PgPoolOptions};
use std::{collections::BTreeMap, sync::Arc};
use tower::ServiceExt;
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::var("APPMON_REHEARSAL_READONLY").as_deref() != Ok("1") {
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
            assert_eq!(&observed, expected);
            matched += 1;
        }
    }
    assert_eq!(matched, expected.len());
    let sample = expected.keys().next().ok_or("sample domain absent")?;
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/sla/{sample}?year=2026&month=6"))
                .header("authorization", format!("Bearer {token}"))
                .body(Body::empty())?,
        )
        .await?;
    assert_eq!(response.status(), 200);
    let sla: Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 2 * 1024 * 1024).await?)?;
    let count:i64=sqlx::query_scalar("SELECT count(*) FROM check_history WHERE domain=$1 AND checked_at>='2026-05-31T17:00:00Z' AND checked_at<'2026-06-30T17:00:00Z'").bind(sample).fetch_one(&pool).await?;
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
        json!({"status":"PASS","latest_domains_matched":matched,"sample_sla_raw_checks":count,"sample_sla_completeness":sla["completeness"],"sample_sla_quality_reasons":sla["quality_reasons"],"lifecycle_history_complete":sla["method"]["lifecycle_history_complete"],"pdf_bytes":pdf.len(),"pdf_sha256":format!("{:x}",Sha256::digest(&pdf)),"worker_started":false,"outbound_target_requests":false,"actual_names_redacted":true})
    );
    pool.close().await;
    Ok(())
}
