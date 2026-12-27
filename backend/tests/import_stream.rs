use app_mon_backend::{configuration::ConfigurationService, importer};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{fs, path::PathBuf};

fn bundle(rows: usize) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("appmon-stream-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&dir).unwrap();
    let mut meta: Value =
        serde_json::from_str(include_str!("fixtures/legacy-snapshot.json")).unwrap();
    let base = meta["tables"]["check_history"][0].clone();
    meta["tables"]["check_history"] = json!([]);
    fs::write(
        dir.join("metadata.json"),
        serde_json::to_vec(&meta).unwrap(),
    )
    .unwrap();
    let mut history = Vec::new();
    for id in 1..=rows {
        let mut row = base.clone();
        row["id"] = json!(id);
        history.extend(serde_json::to_vec(&row).unwrap());
        history.push(b'\n');
    }
    fs::write(dir.join("history.ndjson"), &history).unwrap();
    fs::write(dir.join("manifest.json"),serde_json::to_vec(&json!({"format_version":2,"metadata_file":"metadata.json","history_file":"history.ndjson","history_rows":rows,"history_bytes":history.len(),"history_sha256":format!("{:x}",Sha256::digest(&history))})).unwrap()).unwrap();
    dir
}
#[test]
fn manifest_bounds_digest_and_row_validation_fail_closed() {
    let dir = bundle(300);
    let (p, _) = importer::prepare_stream(&dir.join("manifest.json")).unwrap();
    assert_eq!(p.report().table_counts["check_history"], 300);
    let mut manifest: Value =
        serde_json::from_slice(&fs::read(dir.join("manifest.json")).unwrap()).unwrap();
    manifest["history_file"] = json!("../outside");
    fs::write(
        dir.join("manifest.json"),
        serde_json::to_vec(&manifest).unwrap(),
    )
    .unwrap();
    assert_eq!(
        importer::prepare_stream(&dir.join("manifest.json"))
            .err()
            .unwrap()
            .code,
        "INVALID_STREAM_MANIFEST"
    );
    fs::remove_dir_all(dir).unwrap();
    let dir = bundle(1);
    let mut bytes = fs::read(dir.join("history.ndjson")).unwrap();
    bytes[0] = b' ';
    fs::write(dir.join("history.ndjson"), bytes).unwrap();
    assert!(importer::prepare_stream(&dir.join("manifest.json")).is_err());
    fs::remove_dir_all(dir).unwrap();
}
async fn count(pool: &sqlx::PgPool, table: &str) -> i64 {
    sqlx::query_scalar(&format!("SELECT count(*) FROM {table}"))
        .fetch_one(pool)
        .await
        .unwrap()
}
#[tokio::test]
#[ignore = "requires isolated phase3_ PostgreSQL database"]
async fn streamed_import_is_atomic_tamper_resistant_and_empty_target_only() {
    let url = std::env::var("TEST_IMPORT_DATABASE_URL").unwrap();
    assert!(
        url::Url::parse(&url)
            .unwrap()
            .path()
            .starts_with("/phase3_")
    );
    let admin = sqlx::postgres::PgPoolOptions::new()
        .max_connections(2)
        .connect(&url)
        .await
        .unwrap();
    let database = format!("phase3_stream_{}", uuid::Uuid::new_v4().simple());
    sqlx::query(&format!("CREATE DATABASE {database}"))
        .execute(&admin)
        .await
        .unwrap();
    let mut isolated = url::Url::parse(&url).unwrap();
    isolated.set_path(&format!("/{database}"));
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(3)
        .connect(isolated.as_str())
        .await
        .unwrap();
    app_mon_backend::database::MIGRATOR
        .run(&pool)
        .await
        .unwrap();
    let service = ConfigurationService::new([73; 32], "fixture-key".into()).unwrap();
    let dir = bundle(300);
    let manifest = dir.join("manifest.json");
    let (p, h) = importer::prepare_stream(&manifest).unwrap();
    let original = fs::read(dir.join("history.ndjson")).unwrap();
    let mut changed = original.clone();
    let pos = changed.iter().rposition(|x| *x == b'1').unwrap();
    changed[pos] = b'2';
    fs::write(dir.join("history.ndjson"), changed).unwrap();
    assert!(
        importer::apply_stream(&pool, p, &service, &h)
            .await
            .is_err()
    );
    assert_eq!(count(&pool, "check_history").await, 0);
    assert_eq!(count(&pool, "users").await, 0);
    assert_eq!(count(&pool, "audit_events").await, 0);
    fs::write(dir.join("history.ndjson"), &original).unwrap();
    sqlx::raw_sql("CREATE FUNCTION reject_stream() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN IF NEW.id=200 THEN RAISE EXCEPTION 'fixture failure'; END IF; RETURN NEW; END $$; CREATE TRIGGER reject_stream BEFORE INSERT ON check_history FOR EACH ROW EXECUTE FUNCTION reject_stream();").execute(&pool).await.unwrap();
    let (p, h) = importer::prepare_stream(&manifest).unwrap();
    assert_eq!(
        importer::apply_stream(&pool, p, &service, &h)
            .await
            .err()
            .unwrap()
            .code,
        "IMPORT_ROW_FAILED"
    );
    assert_eq!(count(&pool, "check_history").await, 0);
    let (last, called): (i64, bool) =
        sqlx::query_as("SELECT last_value,is_called FROM check_history_id_seq")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!((last, called), (1, false));
    sqlx::raw_sql("DROP TRIGGER reject_stream ON check_history; DROP FUNCTION reject_stream();")
        .execute(&pool)
        .await
        .unwrap();
    let (p, h) = importer::prepare_stream(&manifest).unwrap();
    let report = importer::apply_stream(&pool, p, &service, &h)
        .await
        .unwrap();
    assert!(report.applied);
    assert_eq!(count(&pool, "check_history").await, 300);
    let next: i32 = sqlx::query_scalar("SELECT nextval('check_history_id_seq')::int")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(next, 301);
    let (p, h) = importer::prepare_stream(&manifest).unwrap();
    assert_eq!(
        importer::apply_stream(&pool, p, &service, &h)
            .await
            .err()
            .unwrap()
            .code,
        "DESTINATION_NOT_EMPTY"
    );
    assert_eq!(count(&pool, "check_history").await, 300);
    pool.close().await;
    // TimescaleDB can retain a worker after the client pool closes.
    // Only target the disposable UUID database created by this test.
    sqlx::query(&format!("DROP DATABASE {database} WITH (FORCE)"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
    fs::remove_dir_all(dir).unwrap();
}
