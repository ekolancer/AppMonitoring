use app_mon_backend::{configuration::ConfigurationService, importer};
use serde_json::{Value, json};

fn fixture() -> Value {
    serde_json::from_str(include_str!("fixtures/legacy-snapshot.json")).unwrap()
}
fn parse(value: &Value) -> Result<importer::PreparedImport, importer::ImportError> {
    importer::parse_snapshot(&serde_json::to_vec(value).unwrap())
}

#[test]
fn legacy_import_accepts_unassigned_and_internal_environments() {
    let mut source = fixture();
    for environment in ["", "production", "staging", "development", "internal"] {
        source["tables"]["monitored_domains"][0]["environment"] = json!(environment);
        parse(&source).unwrap();
    }
    source["tables"]["monitored_domains"][0]["environment"] = json!("invalid");
    assert_eq!(parse(&source).err().unwrap().code, "INVALID_ENVIRONMENT");
}

#[test]
fn dry_run_validates_all_tables_without_database_or_secret_echo() {
    let import = parse(&fixture()).unwrap();
    assert_eq!(import.report().table_counts.len(), 15);
    assert_eq!(import.report().table_counts["check_history"], 1);
    assert!(!import.report().applied);
    let report = serde_json::to_string(import.report()).unwrap();
    assert!(!report.contains("synthetic-import-bot-token"));
    assert!(!report.contains("$2b$"));
    assert!(report.contains("resource cap 8"));
}
#[test]
fn schema_drift_and_missing_foreign_keys_fail_before_any_writes() {
    let mut source = fixture();
    source["tables"]["scan_jobs"][0]["agent_id"] = json!("99999999-9999-4999-8999-999999999999");
    assert_eq!(parse(&source).err().unwrap().code, "FOREIGN_KEY_MISSING");
    let mut source = fixture();
    source["tables"]["users"][0]["unknown_column"] = json!("credential-must-not-echo");
    let error = parse(&source).err().unwrap();
    assert_eq!(error.code, "COLUMN_SET_MISMATCH");
    assert!(!error.to_string().contains("credential-must-not-echo"));
    let mut source = fixture();
    source["tables"]
        .as_object_mut()
        .unwrap()
        .remove("backup_log");
    assert_eq!(parse(&source).err().unwrap().code, "TABLE_SET_MISMATCH");
}
#[test]
fn timestamps_require_column_mapping_and_reject_dst_ambiguity() {
    let mut source = fixture();
    source["naive_timezones"]
        .as_object_mut()
        .unwrap()
        .remove("monitored_domains.added_at");
    assert_eq!(
        parse(&source).err().unwrap().code,
        "NAIVE_TIMEZONE_REQUIRED"
    );
    let mut source = fixture();
    source["tables"]["monitored_domains"][0]["added_at"] = json!("2026-10-25T02:30:00");
    source["naive_timezones"]["monitored_domains.added_at"] = json!("Europe/Berlin");
    assert_eq!(parse(&source).err().unwrap().code, "AMBIGUOUS_LOCAL_TIME");
}
#[test]
fn composite_history_ids_and_canonical_domain_collisions_are_distinct() {
    let mut source = fixture();
    let row = source["tables"]["check_history"][0].clone();
    source["tables"]["check_history"]
        .as_array_mut()
        .unwrap()
        .push(row);
    assert_eq!(parse(&source).err().unwrap().code, "DUPLICATE_IDENTITY");
    source["tables"]["check_history"][1]["checked_at"] = json!("2026-11-01T00:02:00Z");
    assert!(parse(&source).is_ok());
    let mut source = fixture();
    let mut row = source["tables"]["monitored_domains"][0].clone();
    row["domain"] = json!("example.com");
    source["tables"]["monitored_domains"]
        .as_array_mut()
        .unwrap()
        .push(row);
    assert_eq!(parse(&source).err().unwrap().code, "DUPLICATE_IDENTITY");
}
#[test]
fn unsupported_roles_are_disabled_and_unreviewed_statuses_are_rejected() {
    let mut source = fixture();
    source["tables"]["users"][0]["role"] = json!("operator");
    assert!(
        parse(&source)
            .unwrap()
            .report()
            .decisions
            .iter()
            .any(|x| x.contains("unsupported roles disabled as user: 1"))
    );
    source["role_mapping"]["operator"] = json!({"role":"user","is_active":false});
    assert!(parse(&source).is_ok());
    source["tables"]["scan_results"][0]["status"] = json!("reviewed_legacy");
    assert_eq!(
        parse(&source).err().unwrap().code,
        "UNKNOWN_STATUS_REQUIRES_REVIEW"
    );
    source["reviewed_status_values"]["scan_results.status"] = json!(["reviewed_legacy"]);
    assert!(parse(&source).is_ok());
}
#[test]
fn import_mappings_can_only_preserve_or_reduce_access() {
    for (legacy, role, active) in [
        ("user", "admin", true),
        ("user", "admin", false),
        ("operator", "admin", true),
        ("operator", "user", true),
        ("viewer", "user", true),
        ("unrecognized", "user", true),
    ] {
        let mut source = fixture();
        source["role_mapping"][legacy] = json!({"role":role,"is_active":active});
        assert_eq!(
            parse(&source).err().unwrap().code,
            "ROLE_MAPPING_PRIVILEGE_EXPANSION",
            "{legacy} -> {role}",
        );
    }
    for (legacy, role, active) in [
        ("admin", "admin", true),
        ("admin", "user", true),
        ("user", "user", false),
        ("viewer", "user", false),
    ] {
        let mut source = fixture();
        source["tables"]["users"][0]["role"] = json!(legacy);
        source["role_mapping"][legacy] = json!({"role":role,"is_active":active});
        assert!(parse(&source).is_ok(), "{legacy} -> {role}");
    }
}

#[test]
fn malformed_credentials_and_unknown_config_never_echo_values() {
    let mut source = fixture();
    source["tables"]["users"][0]["password_hash"] =
        json!("$2b$31$abcdefghijklmnopqrstuu59Pomk.UzZObHQIoUfe1L7a70JicTzC");
    assert_eq!(
        parse(&source).err().unwrap().code,
        "UNSUPPORTED_PASSWORD_HASH"
    );
    let mut source = fixture();
    source["tables"]["app_config"][0] =
        json!({"key":"private-do-not-print","value":"INVALID-PRIVATE-JSON"});
    let error = parse(&source).err().unwrap();
    assert_eq!(error.code, "UNKNOWN_CONFIG_KEY");
    assert!(!error.to_string().contains("private"));
    let mut source = fixture();
    source["tables"]["users"][0]["password_hash"] =
        json!("$2b$04éabcdefghijklmnopqrstuu59Pomk.UzZObHQIoUfe1L7a70JicTz");
    assert_eq!(
        parse(&source).err().unwrap().code,
        "UNSUPPORTED_PASSWORD_HASH"
    );
}

#[tokio::test]
#[ignore = "requires fresh isolated PostgreSQL TEST_IMPORT_DATABASE_URL with phase3_ database name"]
async fn import_preserves_ids_timezones_uuid_and_rolls_back_failures() {
    let url = std::env::var("TEST_IMPORT_DATABASE_URL").expect("TEST_IMPORT_DATABASE_URL");
    assert!(
        url::Url::parse(&url)
            .unwrap()
            .path()
            .starts_with("/phase3_")
    );
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(3)
        .connect(&url)
        .await
        .unwrap();
    app_mon_backend::database::MIGRATOR
        .run(&pool)
        .await
        .unwrap();
    let service = ConfigurationService::new([73; 32], "fixture-key".into()).unwrap();
    // A database trigger fails after early tables were inserted. No partial rows survive.
    sqlx::raw_sql("CREATE FUNCTION reject_import() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'test failure'; END $$; CREATE TRIGGER reject_import BEFORE INSERT ON users FOR EACH ROW EXECUTE FUNCTION reject_import();").execute(&pool).await.unwrap();
    assert_eq!(
        importer::apply(&pool, parse(&fixture()).unwrap(), &service)
            .await
            .err()
            .unwrap()
            .code,
        "IMPORT_ROW_FAILED"
    );
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM check_history")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 0);
    let (last, called): (i64, bool) =
        sqlx::query_as("SELECT last_value,is_called FROM check_history_id_seq")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(last, 1);
    assert!(!called);
    sqlx::raw_sql("DROP TRIGGER reject_import ON users; DROP FUNCTION reject_import();")
        .execute(&pool)
        .await
        .unwrap();
    let mut source = fixture();
    let users = source["tables"]["users"].as_array_mut().unwrap();
    let original = users[0].clone();
    for (name, role, active) in [
        ("legacy-user", "user", true),
        ("legacy-disabled", "user", false),
        ("legacy-unrecognized", "viewer", true),
        ("legacy-mapped-disabled", "operator", true),
    ] {
        let mut row = original.clone();
        row["username"] = json!(name);
        row["role"] = json!(role);
        row["is_active"] = json!(active);
        users.push(row);
    }
    source["role_mapping"]["user"] = json!({"role":"user","is_active":true});
    source["role_mapping"]["operator"] = json!({"role":"user","is_active":false});
    let report = importer::apply(&pool, parse(&source).unwrap(), &service)
        .await
        .unwrap();
    assert!(report.applied);
    let (id, domain): (i32, String) = sqlx::query_as("SELECT id,domain FROM check_history")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(id, 41);
    assert_eq!(domain, "example.com");
    let utc: chrono::DateTime<chrono::Utc> =
        sqlx::query_scalar("SELECT added_at FROM monitored_domains")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(utc.to_rfc3339(), "2026-10-31T17:00:00+00:00");
    let hash: String =
        sqlx::query_scalar("SELECT password_hash FROM users WHERE username='legacy-admin'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(bcrypt::verify("Legacy-Fixture-Password!", &hash).unwrap());
    let stored: String =
        sqlx::query_scalar("SELECT value FROM app_config WHERE key='telegram_bot_token'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(!stored.contains("synthetic-import-bot-token"));
    assert_eq!(
        service
            .decrypt_secret("telegram_bot_token", &stored)
            .unwrap(),
        "synthetic-import-bot-token"
    );
    let next: i32 = sqlx::query_scalar(
        "INSERT INTO check_history(domain,checked_at) VALUES ('example.com',now()) RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(next, 42);
    let foreign_id: uuid::Uuid = sqlx::query_scalar("SELECT agent_id FROM scan_results")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(
        foreign_id.to_string(),
        "11111111-1111-4111-8111-111111111111"
    );
    let status: String = sqlx::query_scalar("SELECT status FROM alert_outbox")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(status, "pending");
    let held: bool = sqlx::query_scalar("SELECT import_hold FROM alert_outbox")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(held);
    let lifecycle: chrono::DateTime<chrono::Utc> =
        sqlx::query_scalar("SELECT effective_at FROM monitor_lifecycle_events")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(lifecycle.to_rfc3339(), "2026-11-26T00:00:00+00:00");
    let interval: i32 = sqlx::query_scalar("SELECT interval_seconds FROM monitor_lifecycle_events")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(interval, 60);
    assert_eq!(
        importer::apply(&pool, parse(&fixture()).unwrap(), &service)
            .await
            .err()
            .unwrap()
            .code,
        "DESTINATION_NOT_EMPTY"
    );
    let imported_roles: Vec<(String, String, bool)> =
        sqlx::query_as("SELECT username,role,is_active FROM users ORDER BY username")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(
        imported_roles,
        [
            ("legacy-admin".into(), "admin".into(), true),
            ("legacy-disabled".into(), "user".into(), false),
            ("legacy-mapped-disabled".into(), "user".into(), false),
            ("legacy-unrecognized".into(), "user".into(), false),
            ("legacy-user".into(), "user".into(), true),
        ]
    );
    pool.close().await;
}

#[test]
fn null_types_uuid_and_capture_order_are_validated() {
    let mut source = fixture();
    source["tables"]["monitored_domains"][0]["in_use"] = Value::Null;
    assert_eq!(parse(&source).err().unwrap().code, "NULL_NOT_ALLOWED");
    let mut source = fixture();
    source["tables"]["agents"][0]["id"] = json!("invalid-private-uuid");
    assert_eq!(parse(&source).err().unwrap().code, "INVALID_UUID");
    let mut source = fixture();
    source["captured_at"] = json!("2026-01-01T00:00:00Z");
    assert_eq!(
        parse(&source).err().unwrap().code,
        "CAPTURE_PRECEDES_DOMAIN_CREATION"
    );
}

#[test]
fn imported_bcrypt_cost_must_be_supported_by_runtime_verifier() {
    let mut source = fixture();
    let mut hash = source["tables"]["users"][0]["password_hash"]
        .as_str()
        .unwrap()
        .to_string();
    hash.replace_range(4..6, "15");
    source["tables"]["users"][0]["password_hash"] = json!(hash);
    assert_eq!(
        parse(&source).err().unwrap().code,
        "UNSUPPORTED_PASSWORD_HASH"
    );
}

#[test]
fn importer_does_not_accept_usernames_that_cannot_authenticate() {
    let mut source = fixture();
    source["tables"]["users"][0]["username"] = json!(" legacy-admin ");
    assert_eq!(parse(&source).err().unwrap().code, "UNSUPPORTED_USERNAME");
}
