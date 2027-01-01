use super::common::Api;
use axum::http::StatusCode;
use serde_json::{Value, json};
use vab_api::{AppState, router};
use vab_testkit::*;

fn bodies(rows: &[vab_app::notetext::NoteTextRow]) -> Vec<(String, String)> {
    rows.iter()
        .map(|r| (r.section.clone(), r.body.clone()))
        .collect()
}

fn pair(s: &str, b: &str) -> (String, String) {
    (s.to_owned(), b.to_owned())
}

#[tokio::test]
async fn annual_text_is_copied_into_empty_sections_only_unless_overwriting() {
    let env = env().await;
    let (db, a) = (&env.db, &env.admin);
    for (s, b) in [
        ("I.1", "Công ty cổ phần"),
        ("I.2", "May mặc 2025"),
        ("II.2", "VND"),
        ("IV.1", "Giá gốc"),
    ] {
        db.notetext().save_note_text(a, 2025, s, b).await.unwrap();
    }
    db.notetext()
        .save_note_text(a, 2026, "I.2", "May mặc 2026")
        .await
        .unwrap();

    assert_eq!(
        db.notetext()
            .copy_note_texts(a, 2025, 2026, false)
            .await
            .unwrap(),
        3
    );
    let got = bodies(&db.notetext().list_note_texts(a, 2026).await.unwrap());
    assert_eq!(
        got,
        [
            pair("I.1", "Công ty cổ phần"),
            pair("I.2", "May mặc 2026"),
            pair("II.2", "VND"),
            pair("IV.1", "Giá gốc"),
        ]
    );
    assert_eq!(
        db.notetext().list_note_texts(a, 2025).await.unwrap().len(),
        4
    );
    assert!(
        db.notetext()
            .list_note_texts(a, 2026)
            .await
            .unwrap()
            .iter()
            .all(|r| r.updated_by == "admin")
    );
    assert_eq!(
        db.notetext()
            .copy_note_texts(a, 2025, 2026, false)
            .await
            .unwrap(),
        0
    );

    assert_eq!(
        db.notetext()
            .copy_note_texts(a, 2025, 2026, true)
            .await
            .unwrap(),
        4
    );
    let got = bodies(&db.notetext().list_note_texts(a, 2026).await.unwrap());
    assert!(got.contains(&pair("I.2", "May mặc 2025")));
    assert_eq!(
        db.notetext()
            .copy_note_texts(a, 2020, 2026, true)
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        db.notetext().list_note_texts(a, 2026).await.unwrap().len(),
        4
    );

    assert!(
        db.notetext()
            .copy_note_texts(a, 2026, 2026, false)
            .await
            .is_err()
    );
    assert!(
        db.notetext()
            .copy_note_texts(a, 1999, 2026, false)
            .await
            .is_err()
    );
    assert!(
        db.notetext()
            .copy_note_texts(a, 2025, 2101, false)
            .await
            .is_err()
    );

    let log = db.catalog_ops().list_audit(a, 200).await.unwrap();
    assert_eq!(
        log.iter().filter(|e| e.kind == "note_text_copied").count(),
        4,
        "bốn lần chép thành công được ghi nhật ký"
    );
}

#[tokio::test]
async fn interim_text_is_copied_between_periods() {
    let env = env().await;
    let (db, a) = (&env.db, &env.admin);
    for (s, b) in [
        ("I.1", "Công ty TNHH"),
        ("IV", "Như báo cáo năm"),
        ("VI.1", "Mùa cao điểm"),
    ] {
        db.notetext()
            .save_interim_note_text(a, "2026-03-31", s, b)
            .await
            .unwrap();
    }
    db.notetext()
        .save_interim_note_text(a, "2026-06-30", "VI.1", "Quý 2 có Tết?")
        .await
        .unwrap();

    assert_eq!(
        db.notetext()
            .copy_interim_note_texts(a, "2026-03-31", "2026-06-30", false)
            .await
            .unwrap(),
        2,
        "VI.1 của kỳ đích đã có nên không bị đè"
    );
    let got = bodies(
        &db.notetext()
            .list_interim_note_texts(a, "2026-06-30")
            .await
            .unwrap(),
    );
    assert_eq!(
        got,
        [
            pair("I.1", "Công ty TNHH"),
            pair("IV", "Như báo cáo năm"),
            pair("VI.1", "Quý 2 có Tết?"),
        ]
    );
    assert_eq!(
        db.notetext()
            .copy_interim_note_texts(a, "2026-03-31", "2026-06-30", false)
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        db.notetext()
            .copy_interim_note_texts(a, "2026-03-31", "2026-06-30", true)
            .await
            .unwrap(),
        3
    );
    assert!(
        bodies(
            &db.notetext()
                .list_interim_note_texts(a, "2026-06-30")
                .await
                .unwrap()
        )
        .contains(&pair("VI.1", "Mùa cao điểm"))
    );
    assert_eq!(
        db.notetext()
            .list_interim_note_texts(a, "2026-03-31")
            .await
            .unwrap()
            .len(),
        3
    );
    assert_eq!(
        db.notetext()
            .copy_interim_note_texts(a, "2026-03-31", "2027-03-31", false)
            .await
            .unwrap(),
        3
    );
    assert!(
        db.notetext()
            .copy_interim_note_texts(a, "2026-06-30", "2026-06-30", false)
            .await
            .is_err()
    );
    assert!(
        db.notetext()
            .copy_interim_note_texts(a, "30/06/2026", "2026-09-30", false)
            .await
            .is_err()
    );
    let log = db.catalog_ops().list_audit(a, 200).await.unwrap();
    assert_eq!(
        log.iter()
            .filter(|e| e.kind == "interim_note_text_copied")
            .count(),
        4
    );
}

#[tokio::test]
async fn only_users_who_may_save_text_may_copy_it() {
    let env = env().await;
    let ketoan = env.user("ketoan", &["KTT"], false).await;
    let viewer = env.user("xem", &["XEM"], false).await;
    let cashier = env.user("tq", &["TQ"], false).await;
    env.db
        .notetext()
        .save_note_text(&ketoan, 2025, "I.2", "Sản xuất")
        .await
        .unwrap();
    env.db
        .notetext()
        .save_interim_note_text(&ketoan, "2026-03-31", "I.1", "TNHH")
        .await
        .unwrap();
    for who in [&viewer, &cashier] {
        assert!(
            env.db
                .notetext()
                .copy_note_texts(who, 2025, 2026, false)
                .await
                .is_err()
        );
        assert!(
            env.db
                .notetext()
                .copy_interim_note_texts(who, "2026-03-31", "2026-06-30", false)
                .await
                .is_err()
        );
    }
    assert!(
        env.db
            .notetext()
            .list_note_texts(&ketoan, 2026)
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        env.db
            .notetext()
            .copy_note_texts(&ketoan, 2025, 2026, false)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        env.db
            .notetext()
            .copy_interim_note_texts(&ketoan, "2026-03-31", "2026-06-30", false)
            .await
            .unwrap(),
        1
    );
}

fn item(v: &Value, code: &str) -> Value {
    v["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["code"] == code)
        .unwrap_or_else(|| panic!("không có mục {code}"))
        .clone()
}

#[tokio::test]
async fn the_api_copies_text_and_reports_how_many_sections() {
    let dir = temp_dir("notes-copy");
    let mut api = Api {
        app: router(AppState::new(&dir)),
        token: String::new(),
    };
    let (s, v) = api
        .json(
            "POST",
            "/api/v1/setup/data-files",
            Some(json!({
                "code": "acme", "company_name": "Công ty ACME", "tax_code": "0101234567", "address": "Hà Nội",
                "books_start_date": "2026-01-01", "admin_username": "admin", "admin_password": "matkhau-123"
            })),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    api.login("admin", "matkhau-123").await;

    for (code, body) in [("I.1", "TNHH hai thành viên"), ("I.2", "May mặc")] {
        let (s, v) = api
            .json(
                "PUT",
                &format!("/api/v1/reports/notes-b09/text/{code}"),
                Some(json!({ "year": 2025, "body": body })),
            )
            .await;
        assert_eq!(s, StatusCode::OK, "{v}");
    }
    api.json(
        "PUT",
        "/api/v1/reports/notes-b09/text/I.2",
        Some(json!({ "year": 2026, "body": "Dệt" })),
    )
    .await;
    let (s, v) = api
        .json(
            "POST",
            "/api/v1/reports/notes-b09/copy-text",
            Some(json!({ "from_year": 2025, "year": 2026 })),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(
        (v["copied"].as_i64(), v["year"].as_i64()),
        (Some(1), Some(2026))
    );
    assert_eq!(item(&v, "I.1")["text"], "TNHH hai thành viên");
    assert_eq!(item(&v, "I.2")["text"], "Dệt", "mục đã có chữ không bị đè");
    let (_, v) = api
        .json(
            "POST",
            "/api/v1/reports/notes-b09/copy-text",
            Some(json!({ "from_year": 2025, "year": 2026, "overwrite": true })),
        )
        .await;
    assert_eq!(v["copied"], 2);
    assert_eq!(item(&v, "I.2")["text"], "May mặc");
    let (s, _) = api
        .json(
            "POST",
            "/api/v1/reports/notes-b09/copy-text",
            Some(json!({ "year": 2026 })),
        )
        .await;
    assert!(s.is_client_error());
    let (s, _) = api
        .json(
            "POST",
            "/api/v1/reports/notes-b09/copy-text",
            Some(json!({ "from_year": 2026, "year": 2026 })),
        )
        .await;
    assert!(s.is_client_error());

    for (code, body) in [("I.1", "TNHH"), ("VI.1", "Mùa cao điểm")] {
        let (s, v) = api
            .json(
                "PUT",
                &format!("/api/v1/reports/notes-b09a/text/{code}"),
                Some(json!({ "to": "2026-03-31", "from": "2026-01-01", "body": body })),
            )
            .await;
        assert_eq!(s, StatusCode::OK, "{v}");
    }
    let (s, v) = api
        .json(
            "POST",
            "/api/v1/reports/notes-b09a/copy-text",
            Some(json!({ "from_to": "2026-03-31", "to": "2026-06-30" })),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["copied"], 2);
    assert_eq!(
        (v["from"].as_str(), v["to"].as_str()),
        (Some("2026-01-01"), Some("2026-06-30"))
    );
    assert_eq!(item(&v, "VI.1")["text"], "Mùa cao điểm");
    assert_eq!(item(&v, "I.1")["status"], "saved");
    let (s, _) = api
        .json(
            "POST",
            "/api/v1/reports/notes-b09a/copy-text",
            Some(json!({ "from_to": "2026-03-31", "to": "2026-09-30", "from": "2025-12-01" })),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (_, v) = api
        .json(
            "GET",
            "/api/v1/reports/notes-b09a?from=2026-01-01&to=2026-09-30",
            None,
        )
        .await;
    assert_eq!(v["saved"], 0);

    let (s, v) = api
        .json(
            "POST",
            "/api/v1/users",
            Some(json!({
                "username": "xem", "display_name": "Người xem", "password": "matkhau-456",
                "self_posting": false, "role_codes": ["XEM"]
            })),
        )
        .await;
    assert!(s.is_success(), "{s} {v}");
    api.login("xem", "matkhau-456").await;
    for (path, body) in [
        (
            "/api/v1/reports/notes-b09/copy-text",
            json!({ "from_year": 2025, "year": 2027 }),
        ),
        (
            "/api/v1/reports/notes-b09a/copy-text",
            json!({ "from_to": "2026-03-31", "to": "2026-06-30" }),
        ),
    ] {
        let (s, _) = api.json("POST", path, Some(body)).await;
        assert_eq!(s, StatusCode::FORBIDDEN, "{path}");
    }
}
