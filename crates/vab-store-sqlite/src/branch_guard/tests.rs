use super::*;
use std::collections::BTreeSet;

async fn schema() -> (SqliteConnection, Vec<String>) {
    use sqlx::{ConnectOptions, sqlite::SqliteConnectOptions};
    let mut c = SqliteConnectOptions::new()
        .filename(":memory:")
        .connect()
        .await
        .unwrap();
    for (_, script) in crate::MIGRATIONS {
        sqlx::raw_sql(*script).execute(&mut c).await.unwrap();
    }
    let tables = sqlx::query_scalar(
        "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name",
    )
    .fetch_all(&mut c)
    .await
    .unwrap();
    (c, tables)
}

#[tokio::test]
async fn every_table_that_points_at_a_voucher_is_classified() {
    let (mut c, tables) = schema().await;
    let known: BTreeSet<&str> = RULES
        .iter()
        .map(|r| r.table)
        .chain(SHARED.iter().map(|s| s.0))
        .collect();
    assert_eq!(
        known.len(),
        RULES.len() + SHARED.len(),
        "một bảng có hai dòng"
    );
    for t in &known {
        assert!(tables.iter().any(|x| x == t), "không có bảng {t}");
    }
    let covered: BTreeSet<&str> = RULES
        .iter()
        .filter(|r| r.see.is_some())
        .map(|r| r.table)
        .collect();
    let mut missing = Vec::new();
    for t in &tables {
        let cols: Vec<String> = sqlx::query_scalar("SELECT name FROM pragma_table_info(?1)")
            .bind(t)
            .fetch_all(&mut c)
            .await
            .unwrap();
        let parents: Vec<String> =
            sqlx::query_scalar("SELECT \"table\" FROM pragma_foreign_key_list(?1)")
                .bind(t)
                .fetch_all(&mut c)
                .await
                .unwrap();
        let points = cols.iter().any(|n| {
            n.contains("voucher")
                || [
                    "entry_id",
                    "entry_no",
                    "raise_ref",
                    "source_ref",
                    "doc_id",
                    "run_id",
                    "count_id",
                    "move_id",
                ]
                .contains(&n.as_str())
        }) || parents.iter().any(|p| covered.contains(p.as_str()));
        if points && !known.contains(t.as_str()) {
            missing.push(format!("{t} ({})", cols.join(", ")));
        }
    }
    assert!(
        missing.is_empty(),
        "xếp loại các bảng này trong RULES (là một phần của chứng từ) hoặc SHARED (dùng chung, nêu lý do):\n{}",
        missing.join("\n")
    );
}

#[tokio::test]
async fn covers_and_locks_build_and_keep_every_column() {
    for facts in [false, true] {
        let (mut c, _) = schema().await;
        let head: Vec<u8> = sqlx::query_scalar("SELECT id FROM branch WHERE is_head = 1")
            .fetch_one(&mut c)
            .await
            .unwrap();
        let g = Guard {
            ids: vec![head],
            codes: vec!["TSC".into()],
            facts,
        };
        cover(&mut c, &g).await.unwrap();
        for r in RULES.iter().filter(|r| r.see.is_some()) {
            let count = |schema: &'static str| {
                sqlx::query_scalar::<_, String>(
                    "SELECT group_concat(name) FROM pragma_table_info(?1, ?2)",
                )
                .bind(r.table)
                .bind(schema)
            };
            let (a, b) = (
                count("temp").fetch_one(&mut c).await.unwrap(),
                count("main").fetch_one(&mut c).await.unwrap(),
            );
            assert_eq!(a, b, "{}", r.table);
            let read = ["SELECT COUNT(*) FROM ", r.table];
            let n: i64 = sqlx::query_scalar(crate::sqlsafe::sql(&read))
                .fetch_one(&mut c)
                .await
                .unwrap();
            assert_eq!(n, 0, "{}", r.table);
        }
        let (mut c, _) = schema().await;
        lock_down(&mut c, &g).await.unwrap();
    }
}

#[test]
fn ids_are_found_in_any_form() {
    let id = "01a2cae9-5e0e-772a-b0d1-0744300c1f0a";
    let bare = id.replace('-', "").to_uppercase();
    for text in [
        id.to_owned(),
        format!("/api/v1/stock/docs/v{id}/cancel"),
        format!("e:{id}:D"),
        bare.to_lowercase(),
        format!("d{bare}"),
        unescape("%301a2cae9%2D5e0e-772a-b0d1-0744300c1f0a"),
    ] {
        let mut out = Vec::new();
        ids_in(&text, &mut out);
        assert!(out.contains(&bare), "{text}: {out:?}");
    }
    let mut out = Vec::new();
    let v =
        serde_json::from_str("{\"a\":[{\"b\":\"\\u0030\\u0031a2cae95e0e772ab0d10744300c1f0a\"}]}");
    strings_of(&v.unwrap(), &mut out);
    assert_eq!(out, [bare]);
    ids_in("số 2026-03-05, 100000", &mut out);
    assert_eq!(out.len(), 1);
}

#[test]
fn ledger_lines_are_read_with_their_entry() {
    const COUNT_ONLY: &str = "FROM ledger_line WHERE fc_currency IS NOT NULL";
    fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs")
                && !p.to_string_lossy().contains("branch_guard")
            {
                out.push(p);
            }
        }
    }
    let mut files = Vec::new();
    walk(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut files,
    );
    let (mut seen, mut bad) = (0, Vec::new());
    for f in files {
        let src = std::fs::read_to_string(&f).unwrap();
        for text in src.split('"') {
            if text.contains("FROM ledger_line") || text.contains("JOIN ledger_line") {
                seen += 1;
                let ok = text.contains("ledger_entry")
                    || text.contains("entry_id = ?")
                    || text.contains(COUNT_ONLY);
                if !ok {
                    bad.push(format!("{}: {}", f.display(), &text[..text.len().min(200)]));
                }
            }
        }
    }
    assert!(seen > 20, "không đọc được câu SQL nào: {seen}");
    assert!(
        bad.is_empty(),
        "câu đọc ledger_line phải nối với ledger_entry:\n{}",
        bad.join("\n")
    );
}
