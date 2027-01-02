use serde_json::Value;
use sqlx::{Connection, SqliteConnection, sqlite::SqliteConnectOptions};
use std::path::{Path, PathBuf};
use vab_store_sqlite::{Db, SCHEMA_VERSION};
use vab_testkit::*;

fn fixtures() -> Vec<PathBuf> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/releases");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "vab"))
        .collect();
    files.sort();
    files
}

async fn on_disk_schema_version(path: &Path) -> i64 {
    let options = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(false);
    let mut c = SqliteConnection::connect_with(&options).await.unwrap();
    let v: (String,) = sqlx::query_as("SELECT value FROM meta WHERE key = 'schema_version'")
        .fetch_one(&mut c)
        .await
        .unwrap();
    c.close().await.unwrap();
    v.0.parse().unwrap()
}

async fn scalar(db: &Db, sql: &'static str) -> i64 {
    let mut c = db.write_conn().await.unwrap();
    let row: (i64,) = sqlx::query_as(sql).fetch_one(&mut *c).await.unwrap();
    row.0
}

async fn company_name(db: &Db) -> String {
    let mut c = db.write_conn().await.unwrap();
    let row: (String,) = sqlx::query_as("SELECT name FROM company_profile")
        .fetch_one(&mut *c)
        .await
        .unwrap();
    row.0
}

fn backup_names(dir: &Path) -> Vec<String> {
    std::fs::read_dir(vab_store_sqlite::backup::backups_dir(dir))
        .map(|rd| {
            rd.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default()
}

#[tokio::test]
async fn req_1_8_every_released_data_file_migrates_and_verifies() {
    let files = fixtures();
    assert!(
        files.len() >= 3,
        "expected the fixtures of 0.2.0-alpha.1, 0.2.0-alpha.2 and 0.2.1-alpha.1: {files:?}"
    );
    for file in files {
        let release = file.file_stem().unwrap().to_string_lossy().into_owned();
        let expect: Value =
            serde_json::from_slice(&std::fs::read(file.with_extension("expect.json")).unwrap())
                .unwrap();
        let root = temp_dir("release-fixture");
        let dir = root.join("data");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("fixture.vab");
        std::fs::copy(&file, &path).unwrap();

        let found = on_disk_schema_version(&path).await;
        assert_eq!(
            found,
            expect["schema_version"].as_i64().unwrap(),
            "{release}: the fixture does not carry the schema version of that release"
        );

        let db = Db::open_file(&path)
            .await
            .unwrap_or_else(|e| panic!("{release}: does not open: {e:?}"));
        assert_eq!(
            scalar(
                &db,
                "SELECT CAST(value AS INTEGER) FROM meta WHERE key = 'schema_version'"
            )
            .await,
            SCHEMA_VERSION,
            "{release}: not migrated to the current schema"
        );
        assert!(db.verify().await.unwrap().ok(), "{release}: verify");
        assert!(
            company_name(&db).await.starts_with("Fixture Co (synthetic"),
            "{release}: not a synthetic fixture; real data must never be committed"
        );
        assert_eq!(
            scalar(&db, "SELECT COUNT(*) FROM ledger_entry WHERE voided = 0").await,
            expect["entries"].as_i64().unwrap(),
            "{release}: entries"
        );
        let debit = scalar(
            &db,
            "SELECT COALESCE(SUM(amount), 0) FROM ledger_line WHERE side = 'D'",
        )
        .await;
        let credit = scalar(
            &db,
            "SELECT COALESCE(SUM(amount), 0) FROM ledger_line WHERE side = 'C'",
        )
        .await;
        assert_eq!(debit, credit, "{release}: debit and credit totals differ");
        assert_eq!(
            debit,
            expect["total_debit"].as_i64().unwrap(),
            "{release}: total debit"
        );
        db.close().await;

        let backups = backup_names(&dir);
        if found < SCHEMA_VERSION {
            let wanted = format!("before-migrate-v{found}");
            let backup = backups
                .iter()
                .find(|n| n.contains(&wanted))
                .unwrap_or_else(|| panic!("{release}: no {wanted} backup in {backups:?}"));
            let copy = dir.join("from-backup.vab");
            std::fs::copy(
                vab_store_sqlite::backup::backups_dir(&dir).join(backup),
                &copy,
            )
            .unwrap();
            assert_eq!(on_disk_schema_version(&copy).await, found, "{release}");
            let again = Db::open_file(&copy).await.unwrap();
            assert!(again.verify().await.unwrap().ok(), "{release}: backup");
            again.close().await;
        } else {
            assert!(
                backups.is_empty(),
                "{release}: no migration was needed, yet {backups:?}"
            );
        }

        let before = backup_names(&dir).len();
        let again = Db::open_file(&path).await.unwrap();
        assert!(again.verify().await.unwrap().ok(), "{release}: reopen");
        again.close().await;
        assert_eq!(backup_names(&dir).len(), before, "{release}: reopen");
        let _ = std::fs::remove_dir_all(root);
    }
}
