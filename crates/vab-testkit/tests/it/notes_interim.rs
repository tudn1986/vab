use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::Read;
use time::macros::date;
use tower::ServiceExt;
use vab_api::{AppState, router};
use vab_app::notetext::{NoteFacts, NoteTextRow};
use vab_reports::notes_interim::{SECTIONS, build, build_form, is_item, suggest};
use vab_testkit::*;

const M: i64 = 1_000_000;

fn facts(fy_start_month: u8) -> NoteFacts {
    NoteFacts {
        name: "Công ty ACME".into(),
        tax_code: "0101234567".into(),
        address: "Hà Nội".into(),
        regime: "TT99".into(),
        fy_start_month,
        books_start_date: "2026-01-01".into(),
        functional_currency: "VND".into(),
        foreign_enabled: false,
        vat_method: "deduction".into(),
        vat_period: "month".into(),
        stock_methods: vec![],
        fixed_assets: 0,
        signers: Default::default(),
    }
}

fn row(section: &str, body: &str) -> NoteTextRow {
    NoteTextRow {
        section: section.into(),
        body: body.into(),
        updated_by: "admin".into(),
        updated_at: "2026-11-26T10:00:00Z".into(),
    }
}

#[test]
fn the_outline_follows_the_form_and_has_no_section_v() {
    let codes: Vec<&str> = SECTIONS.iter().map(|s| s.code).collect();
    assert_eq!(
        codes,
        [
            "I", "I.1", "I.2", "I.3", "I.4", "II", "II.1", "II.2", "III", "III.1", "III.2",
            "III.3", "IV", "VI", "VI.1", "VI.2", "VI.3", "VI.4", "VI.5", "VI.6", "VI.7", "VI.8",
            "VI.9", "VI.10"
        ]
    );
    assert_eq!(SECTIONS.iter().filter(|s| !s.item).count(), 4);
    assert_eq!(SECTIONS.iter().filter(|s| s.item).count(), 20);
    assert!(is_item("I.1") && is_item("IV") && is_item("VI.10"));
    assert!(
        !is_item("I")
            && !is_item("VI")
            && !is_item("V")
            && !is_item("V.1")
            && !is_item("VI.11")
            && !is_item("")
    );
    let applies: Vec<&str> = SECTIONS
        .iter()
        .filter(|s| !s.applies.is_empty())
        .map(|s| s.code)
        .collect();
    assert_eq!(applies, ["VI.6", "VI.7"]);
}

#[test]
fn suggestions_come_from_the_settings_and_the_annual_notes() {
    let none = BTreeMap::new();
    let s = suggest(
        &facts(1),
        date!(2026 - 04 - 01),
        date!(2026 - 06 - 30),
        &none,
    );
    let ii1 = &s["II.1"];
    assert!(
        ii1.contains("từ ngày 01/01/2026 và kết thúc vào ngày 31/12/2026"),
        "{ii1}"
    );
    assert!(
        ii1.contains("kỳ kế toán từ ngày 01/04/2026 đến ngày 30/06/2026"),
        "{ii1}"
    );
    assert!(s["II.2"].contains("Đồng Việt Nam"));
    assert!(s["III.1"].contains("Thông tư số 99/2025/TT-BTC"));
    assert!(s.contains_key("III.2") && s.contains_key("III.3") && s.contains_key("IV"));
    for c in ["I.1", "I.2", "I.3", "I.4", "VI.1", "VI.3", "VI.10"] {
        assert!(!s.contains_key(c), "{c}");
    }

    let s = suggest(
        &facts(4),
        date!(2026 - 07 - 01),
        date!(2026 - 09 - 30),
        &none,
    );
    assert!(
        s["II.1"].contains("từ ngày 01/04/2026 và kết thúc vào ngày 31/03/2027"),
        "{}",
        s["II.1"]
    );
    let s = suggest(
        &facts(4),
        date!(2026 - 01 - 01),
        date!(2026 - 02 - 28),
        &none,
    );
    assert!(
        s["II.1"].contains("từ ngày 01/04/2025 và kết thúc vào ngày 31/03/2026"),
        "{}",
        s["II.1"]
    );

    let mut annual = BTreeMap::new();
    annual.insert("I.2".to_owned(), "  Sản xuất may mặc  ".to_owned());
    annual.insert("I.5".to_owned(), "Đơn hàng tập trung quý 4.".to_owned());
    annual.insert("I.4".to_owned(), "Chu kỳ 12 tháng".to_owned());
    annual.insert("I.3".to_owned(), "   ".to_owned());
    let s = suggest(
        &facts(1),
        date!(2026 - 04 - 01),
        date!(2026 - 06 - 30),
        &annual,
    );
    assert_eq!(s["I.2"], "Sản xuất may mặc");
    assert_eq!(
        s["I.4"], "Đơn hàng tập trung quý 4.",
        "I.4 lấy từ I.5 của năm, không phải I.4"
    );
    assert!(!s.contains_key("I.1") && !s.contains_key("I.3"));
    annual.insert("II.2".to_owned(), "Khác".to_owned());
    let s = suggest(
        &facts(1),
        date!(2026 - 04 - 01),
        date!(2026 - 06 - 30),
        &annual,
    );
    assert!(s["II.2"].contains("Đồng Việt Nam"));
}

#[test]
fn the_form_marks_saved_suggested_and_empty_items() {
    let saved = vec![
        row("VI.1", "Doanh thu tập trung vào quý 2."),
        row("II.2", "Đồng Việt Nam"),
        row("I.1", "   "),
        row("V.1", "mục không có trong khung"),
        row("VI.11", "mục không có trong khung"),
    ];
    let f = build_form(
        date!(2026 - 04 - 01),
        date!(2026 - 06 - 30),
        date!(2026 - 01 - 01),
        &facts(1),
        &saved,
        &BTreeMap::new(),
        vec![],
    );
    assert_eq!(f.items.len(), 24);
    assert_eq!((f.saved, f.total), (2, 20));
    assert_eq!(
        (f.from.as_str(), f.to.as_str(), f.year_start.as_str()),
        ("2026-04-01", "2026-06-30", "2026-01-01")
    );
    let it = |c: &str| f.items.iter().find(|i| i.code == c).unwrap();
    assert_eq!(it("VI.1").status, "saved");
    assert_eq!(it("VI.1").text, "Doanh thu tập trung vào quý 2.");
    assert_eq!(it("VI.1").export_text(), "Doanh thu tập trung vào quý 2.");
    assert_eq!(it("II.2").status, "saved");
    assert_eq!(it("II.1").status, "suggested");
    assert!(
        it("II.1")
            .export_text()
            .starts_with("[Gợi ý, chưa lưu] Kỳ kế toán năm")
    );
    assert_eq!(it("I.1").status, "empty");
    assert_eq!(it("I.1").export_text(), "");
    assert_eq!(
        (it("VI").kind, it("VI").level, it("VI").status),
        ("heading", 1, "")
    );
    assert_eq!((it("IV").kind, it("IV").level), ("item", 2));
    assert_eq!(it("VI.6").applies, "Chỉ áp dụng cho công ty cổ phần.");
    assert!(f.warnings.is_empty());
}

#[test]
fn a_period_ending_on_the_last_day_of_the_year_warns() {
    let f = build_form(
        date!(2026 - 10 - 01),
        date!(2026 - 12 - 31),
        date!(2026 - 01 - 01),
        &facts(1),
        &[],
        &BTreeMap::new(),
        vec![],
    );
    assert_eq!(f.warnings.len(), 1);
    assert!(f.warnings[0].contains("B 09-DN"));
    let f = build_form(
        date!(2027 - 01 - 01),
        date!(2027 - 03 - 31),
        date!(2026 - 04 - 01),
        &facts(4),
        &[],
        &BTreeMap::new(),
        vec![],
    );
    assert_eq!(f.warnings.len(), 1);
}

async fn on(env: &TestEnv, d: time::Date, debit: &str, credit: &str, amount: i64) {
    env.db
        .save_and_post(
            &env.admin,
            &voucher("PKT", d, vec![line(debit, credit, amount)]),
            None,
        )
        .await
        .expect("voucher");
}

fn cells(t: &vab_reports::notes::NoteTable, account: &str) -> Vec<Option<i64>> {
    t.rows
        .iter()
        .find(|r| r.account == account)
        .unwrap_or_else(|| panic!("không có dòng {account}"))
        .cells
        .clone()
}

async fn year() -> TestEnv {
    let env = env_with(false).await;
    on(&env, date!(2026 - 01 - 15), "112", "41111", 100 * M).await;
    on(&env, date!(2026 - 02 - 10), "112", "511", 20 * M).await;
    on(&env, date!(2026 - 05 - 10), "112", "41111", 30 * M).await;
    on(&env, date!(2026 - 05 - 20), "112", "511", 10 * M).await;
    on(&env, date!(2026 - 05 - 25), "6421", "112", 5 * M).await;
    on(&env, date!(2026 - 08 - 05), "112", "511", 40 * M).await;
    env
}

#[tokio::test]
async fn the_equity_table_accumulates_from_the_start_of_the_year() {
    let env = year().await;
    let a = &env.admin;
    let q2 = build(&env.db, a, date!(2026 - 04 - 01), date!(2026 - 06 - 30))
        .await
        .unwrap();
    assert_eq!(q2.equity.len(), 2);
    assert_eq!(
        (q2.equity[0].id, q2.equity[1].id),
        ("VI.3-nay", "VI.3-truoc")
    );
    assert_eq!(
        cells(&q2.equity[0], "4111"),
        [Some(0), Some(130 * M), Some(0), Some(130 * M)]
    );
    assert_eq!(
        cells(&q2.equity[0], "421"),
        [Some(0), Some(25 * M), Some(0), Some(25 * M)]
    );
    let q1 = build(&env.db, a, date!(2026 - 01 - 01), date!(2026 - 03 - 31))
        .await
        .unwrap();
    assert_eq!(cells(&q1.equity[0], "4111")[3], Some(100 * M));
    assert_eq!(cells(&q1.equity[0], "421")[3], Some(20 * M));
    let h1 = build(&env.db, a, date!(2026 - 01 - 01), date!(2026 - 06 - 30))
        .await
        .unwrap();
    let flat = |t: &vab_reports::notes::NoteTable| {
        t.rows
            .iter()
            .map(|r| (r.account.clone(), r.cells.clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(flat(&h1.equity[0]), flat(&q2.equity[0]));
    let q3 = build(&env.db, a, date!(2026 - 07 - 01), date!(2026 - 09 - 30))
        .await
        .unwrap();
    assert_eq!(cells(&q3.equity[0], "421")[3], Some(65 * M));
    let total = q2.equity[0]
        .rows
        .iter()
        .find(|r| r.kind == "total")
        .unwrap();
    assert_eq!(total.cells[3], Some(155 * M));
    assert_eq!(q2.equity[1].rows.len(), q2.equity[0].rows.len());
    assert!(
        q2.equity[1]
            .rows
            .iter()
            .flat_map(|r| r.cells.iter())
            .all(|c| matches!(c, None | Some(0)))
    );
}

#[tokio::test]
async fn the_period_must_sit_inside_the_fiscal_year_of_its_end_date() {
    let env = env_with(false).await;
    let a = &env.admin;
    assert!(
        build(&env.db, a, date!(2025 - 10 - 01), date!(2026 - 03 - 31))
            .await
            .is_err()
    );
    assert!(
        build(&env.db, a, date!(2026 - 07 - 01), date!(2026 - 06 - 30))
            .await
            .is_err()
    );
    assert!(
        build(&env.db, a, date!(2026 - 01 - 01), date!(2026 - 03 - 31))
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn texts_are_saved_per_period_end_overwritten_and_cleared() {
    let env = env_with(false).await;
    let a = &env.admin;
    assert!(
        env.db
            .notetext()
            .list_interim_note_texts(a, "2026-06-30")
            .await
            .unwrap()
            .is_empty()
    );
    let saved = env
        .db
        .notetext()
        .save_interim_note_text(a, "2026-06-30", "VI.1", "  Mùa cao điểm quý 2  ")
        .await
        .unwrap()
        .expect("đã lưu");
    assert_eq!(
        (
            saved.section.as_str(),
            saved.body.as_str(),
            saved.updated_by.as_str()
        ),
        ("VI.1", "Mùa cao điểm quý 2", "admin")
    );
    env.db
        .notetext()
        .save_interim_note_text(a, "2026-09-30", "VI.1", "Quý 3")
        .await
        .unwrap();
    let q2 = env
        .db
        .notetext()
        .list_interim_note_texts(a, "2026-06-30")
        .await
        .unwrap();
    assert_eq!((q2.len(), q2[0].body.as_str()), (1, "Mùa cao điểm quý 2"));
    env.db
        .notetext()
        .save_interim_note_text(a, "2026-06-30", "VI.1", "Sửa lại")
        .await
        .unwrap();
    assert_eq!(
        env.db
            .notetext()
            .list_interim_note_texts(a, "2026-06-30")
            .await
            .unwrap()[0]
            .body,
        "Sửa lại"
    );
    assert!(
        env.db
            .notetext()
            .list_note_texts(a, 2026)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        env.db
            .notetext()
            .save_interim_note_text(a, "2026-06-30", "VI.1", "  ")
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        env.db
            .notetext()
            .list_interim_note_texts(a, "2026-06-30")
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        env.db
            .notetext()
            .list_interim_note_texts(a, "2026-09-30")
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(
        env.db
            .notetext()
            .save_interim_note_text(a, "2026-06-30", "VI.9", "")
            .await
            .unwrap()
            .is_none()
    );

    for to in ["2026-13-45", "2026/06/30", "30/06/2026", "", "abc"] {
        assert!(
            env.db
                .notetext()
                .save_interim_note_text(a, to, "VI.1", "x")
                .await
                .is_err(),
            "{to}"
        );
        assert!(
            env.db
                .notetext()
                .list_interim_note_texts(a, to)
                .await
                .is_err(),
            "{to}"
        );
    }
    assert!(
        env.db
            .notetext()
            .save_interim_note_text(a, "1999-06-30", "VI.1", "x")
            .await
            .is_err()
    );
    assert!(
        env.db
            .notetext()
            .save_interim_note_text(a, "2026-06-30", "VI.1; DROP", "x")
            .await
            .is_err()
    );
    assert!(
        env.db
            .notetext()
            .save_interim_note_text(a, "2026-06-30", "", "x")
            .await
            .is_err()
    );
    let long = "a".repeat(20_001);
    assert!(
        env.db
            .notetext()
            .save_interim_note_text(a, "2026-06-30", "VI.1", &long)
            .await
            .is_err()
    );
    let max = "b".repeat(20_000);
    assert!(
        env.db
            .notetext()
            .save_interim_note_text(a, "2026-06-30", "VI.1", &max)
            .await
            .is_ok()
    );

    let log = env.db.catalog_ops().list_audit(a, 200).await.unwrap();
    assert!(log.iter().any(|e| e.kind == "interim_note_text_saved"));
    assert!(log.iter().any(|e| e.kind == "interim_note_text_cleared"));
}

#[tokio::test]
async fn rights_follow_the_financial_statements_function() {
    let env = env_with(false).await;
    let ketoan = env.user("ketoan", &["KTT"], false).await;
    let viewer = env.user("xem", &["XEM"], false).await;
    let cashier = env.user("tq", &["TQ"], false).await;
    env.db
        .notetext()
        .save_interim_note_text(&ketoan, "2026-06-30", "VI.1", "Mùa vụ")
        .await
        .unwrap();
    assert_eq!(
        env.db
            .notetext()
            .list_interim_note_texts(&viewer, "2026-06-30")
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(
        build(
            &env.db,
            &viewer,
            date!(2026 - 04 - 01),
            date!(2026 - 06 - 30)
        )
        .await
        .is_ok()
    );
    assert!(
        env.db
            .notetext()
            .save_interim_note_text(&viewer, "2026-06-30", "VI.1", "Sửa")
            .await
            .is_err()
    );
    assert!(
        env.db
            .notetext()
            .list_interim_note_texts(&cashier, "2026-06-30")
            .await
            .is_err()
    );
    assert!(
        build(
            &env.db,
            &cashier,
            date!(2026 - 04 - 01),
            date!(2026 - 06 - 30)
        )
        .await
        .is_err()
    );
    assert!(
        env.db
            .notetext()
            .save_interim_note_text(&cashier, "2026-06-30", "VI.1", "x")
            .await
            .is_err()
    );
}

struct Api {
    app: Router,
    token: String,
}

impl Api {
    async fn call(
        &self,
        method: &str,
        path: &str,
        body: Option<Value>,
    ) -> (StatusCode, Vec<u8>, String) {
        let mut b = Request::builder().method(method).uri(path);
        if !self.token.is_empty() {
            b = b.header("authorization", format!("Bearer {}", self.token));
        }
        let req = match body {
            Some(v) => b
                .header("content-type", "application/json")
                .body(Body::from(v.to_string()))
                .unwrap(),
            None => b.body(Body::empty()).unwrap(),
        };
        let resp = self.app.clone().oneshot(req).await.unwrap();
        let status = resp.status();
        let disp = resp
            .headers()
            .get("content-disposition")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_owned();
        (
            status,
            resp.into_body()
                .collect()
                .await
                .unwrap()
                .to_bytes()
                .to_vec(),
            disp,
        )
    }

    async fn json(&self, method: &str, path: &str, body: Option<Value>) -> (StatusCode, Value) {
        let (s, b, _) = self.call(method, path, body).await;
        (s, serde_json::from_slice(&b).unwrap_or(Value::Null))
    }
}

fn part(xlsx: &[u8], name: &str) -> String {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(xlsx)).expect("an xlsx is a zip");
    let mut f = z.by_name(name).unwrap_or_else(|_| panic!("{name} missing"));
    let mut s = String::new();
    f.read_to_string(&mut s).unwrap();
    s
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

async fn first_login(admin: &Api, user: &str) -> Value {
    let (s, v) = admin
        .json(
            "POST",
            "/api/v1/auth/login",
            Some(json!({ "data": "acme", "username": user, "password": "matkhau-456" })),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let me = Api {
        app: admin.app.clone(),
        token: v["token"].as_str().unwrap().to_owned(),
    };
    let (s, v) = me
        .json(
            "POST",
            "/api/v1/auth/change-password",
            Some(json!({ "old_password": "matkhau-456", "new_password": "matkhau-789" })),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    v
}

async fn login(dir: &std::path::Path) -> Api {
    let mut api = Api {
        app: router(AppState::new(dir)),
        token: String::new(),
    };
    let (s, _) = api
        .json(
            "POST",
            "/api/v1/setup/data-files",
            Some(json!({
                "code": "acme", "company_name": "Công ty ACME", "tax_code": "0101234567", "address": "Hà Nội",
                "books_start_date": "2026-01-01", "admin_username": "admin", "admin_password": "matkhau-123"
            })),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let (_, v) = api
        .json(
            "POST",
            "/api/v1/auth/login",
            Some(json!({ "data": "acme", "username": "admin", "password": "matkhau-123" })),
        )
        .await;
    api.token = v["token"].as_str().unwrap().to_owned();
    api
}

#[tokio::test]
async fn the_api_serves_saves_and_exports_the_selected_notes() {
    let dir = temp_dir("notes-interim");
    let api = login(&dir).await;
    let get = "/api/v1/reports/notes-b09a?from=2026-04-01&to=2026-06-30";

    let (s, v) = api.json("GET", get, None).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(
        (v["saved"].as_i64(), v["total"].as_i64()),
        (Some(0), Some(20))
    );
    assert_eq!(v["items"].as_array().unwrap().len(), 24);
    assert_eq!(v["equity"].as_array().unwrap().len(), 2);
    assert_eq!(
        (
            v["company"]["name"].as_str(),
            v["company"]["tax_code"].as_str()
        ),
        (Some("Công ty ACME"), Some("0101234567"))
    );
    assert_eq!(
        (
            v["from"].as_str(),
            v["to"].as_str(),
            v["year_start"].as_str()
        ),
        (Some("2026-04-01"), Some("2026-06-30"), Some("2026-01-01"))
    );
    assert_eq!(item(&v, "II.2")["status"], "suggested");
    assert_eq!(item(&v, "VI.1")["status"], "empty");

    let (s, _) = api
        .json(
            "PUT",
            "/api/v1/reports/notes-b09/text/I.5",
            Some(json!({ "year": 2026, "body": "Đơn hàng tập trung quý 4." })),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let (_, v) = api.json("GET", get, None).await;
    assert_eq!(item(&v, "I.4")["status"], "suggested");
    assert_eq!(item(&v, "I.4")["suggestion"], "Đơn hàng tập trung quý 4.");

    let (s, v) = api
        .json(
            "PUT",
            "/api/v1/reports/notes-b09a/text/VI.1",
            Some(json!({ "to": "2026-06-30", "from": "2026-04-01", "body": "Doanh thu tập trung vào cuối quý 2." })),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(
        (v["saved"].as_i64(), v["from"].as_str()),
        (Some(1), Some("2026-04-01"))
    );
    assert_eq!(item(&v, "VI.1")["status"], "saved");
    assert_eq!(item(&v, "VI.1")["updated_by"], "admin");
    let (s, v) = api
        .json(
            "PUT",
            "/api/v1/reports/notes-b09a/text/IV",
            Some(json!({ "to": "2026-06-30", "body": "Như báo cáo năm 2025." })),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(
        (v["saved"].as_i64(), v["from"].as_str()),
        (Some(2), Some("2026-01-01"))
    );
    let (_, v) = api
        .json(
            "GET",
            "/api/v1/reports/notes-b09a?from=2026-01-01&to=2026-06-30",
            None,
        )
        .await;
    assert_eq!(item(&v, "VI.1")["status"], "saved");
    let (_, v) = api
        .json(
            "GET",
            "/api/v1/reports/notes-b09a?from=2026-07-01&to=2026-09-30",
            None,
        )
        .await;
    assert_eq!(
        (v["saved"].as_i64(), item(&v, "VI.1")["status"].as_str()),
        (Some(0), Some("empty"))
    );

    for (path, body) in [
        (
            "/api/v1/reports/notes-b09a/text/V.1",
            json!({ "to": "2026-06-30", "body": "x" }),
        ),
        (
            "/api/v1/reports/notes-b09a/text/VI",
            json!({ "to": "2026-06-30", "body": "x" }),
        ),
        (
            "/api/v1/reports/notes-b09a/text/VI.11",
            json!({ "to": "2026-06-30", "body": "x" }),
        ),
        (
            "/api/v1/reports/notes-b09a/text/VI.1",
            json!({ "to": "30/06/2026", "body": "x" }),
        ),
        (
            "/api/v1/reports/notes-b09a/text/VI.1",
            json!({ "to": "2026-06-30", "from": "2025-01-01", "body": "x" }),
        ),
    ] {
        let (s, v) = api.json("PUT", path, Some(body)).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{path}: {v}");
        assert_eq!(v["code"], "invalid_input", "{path}");
    }
    let (_, v) = api.json("GET", get, None).await;
    assert_eq!(
        item(&v, "VI.1")["text"],
        "Doanh thu tập trung vào cuối quý 2."
    );
    for path in [
        "/api/v1/reports/notes-b09a",
        "/api/v1/reports/notes-b09a?to=2026-06-30",
        "/api/v1/reports/notes-b09a?from=2025-10-01&to=2026-03-31",
        "/api/v1/reports/notes-b09a?from=2026-07-01&to=2026-06-30",
    ] {
        let (s, _) = api.json("GET", path, None).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{path}");
    }
    let anon = Api {
        app: api.app.clone(),
        token: String::new(),
    };
    let (s, _) = anon.json("GET", get, None).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);

    let (s, bytes, disp) = api
        .call(
            "GET",
            "/api/v1/reports/export/b09a?from=2026-04-01&to=2026-06-30",
            None,
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    assert!(disp.contains("b09a-2026-06-30.xlsx"), "{disp}");
    let book = part(&bytes, "xl/workbook.xml");
    assert!(
        book.contains("B09a-Phan-chu")
            && book.contains("B09a-VI3-VCSH")
            && book.contains("B09a-VI5-VI6-CK"),
        "{book}"
    );
    let strings = part(&bytes, "xl/sharedStrings.xml");
    assert!(
        strings.contains("Phát hành trái phiếu") && strings.contains("Cổ tức bằng cổ phiếu"),
        "{strings}"
    );
    assert!(
        strings.contains("Doanh thu tập trung vào cuối quý 2."),
        "{strings}"
    );
    assert!(strings.contains("Như báo cáo năm 2025."));
    assert!(strings.contains("[Gợi ý, chưa lưu] Kỳ kế toán năm bắt đầu từ ngày 01/01/2026"));
    assert!(strings.contains("Chỉ áp dụng cho công ty cổ phần."));
    assert!(strings.contains("VI.3-nay") && strings.contains("VI.3-truoc"));
    assert!(strings.contains("Vốn góp của chủ sở hữu"));
    let (s, _, _) = api
        .call(
            "GET",
            "/api/v1/reports/export/b09a?from=2025-01-01&to=2026-06-30",
            None,
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_viewer_reads_and_exports_but_does_not_save() {
    let dir = temp_dir("notes-interim-viewer");
    let admin = login(&dir).await;
    let (s, v) = admin
        .json(
            "POST",
            "/api/v1/users",
            Some(json!({ "username": "xem", "display_name": "Người xem", "password": "matkhau-456", "self_posting": false, "role_codes": ["XEM"] })),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let v = first_login(&admin, "xem").await;
    let viewer = Api {
        app: admin.app.clone(),
        token: v["token"].as_str().unwrap().to_owned(),
    };
    let get = "/api/v1/reports/notes-b09a?from=2026-04-01&to=2026-06-30";
    let (s, _) = viewer.json("GET", get, None).await;
    assert_eq!(s, StatusCode::OK);
    let (s, _) = viewer
        .json(
            "PUT",
            "/api/v1/reports/notes-b09a/text/VI.1",
            Some(json!({ "to": "2026-06-30", "body": "x" })),
        )
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let export = "/api/v1/reports/export/b09a?from=2026-04-01&to=2026-06-30";
    let (s, _, _) = viewer.call("GET", export, None).await;
    assert_eq!(s, StatusCode::OK);
    let (s, v) = admin
        .json(
            "POST",
            "/api/v1/users",
            Some(json!({ "username": "tq", "display_name": "Thủ quỹ", "password": "matkhau-456", "self_posting": false, "role_codes": ["TQ"] })),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let v = first_login(&admin, "tq").await;
    let cashier = Api {
        app: admin.app.clone(),
        token: v["token"].as_str().unwrap().to_owned(),
    };
    let (s, _) = cashier.json("GET", get, None).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, _) = cashier
        .json(
            "PUT",
            "/api/v1/reports/notes-b09a/text/VI.1",
            Some(json!({ "to": "2026-06-30", "body": "x" })),
        )
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, _, _) = cashier.call("GET", export, None).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
}
