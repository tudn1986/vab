use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use std::io::Read;
use time::macros::date;
use tower::ServiceExt;
use vab_api::{AppState, router};
use vab_app::notetext::{NoteFacts, NoteTextRow};
use vab_reports::notes_text::{SECTIONS, build, fiscal_range, is_item, suggest};
use vab_testkit::*;

fn facts() -> NoteFacts {
    NoteFacts {
        name: "Công ty ACME".into(),
        tax_code: "0101234567".into(),
        address: "Hà Nội".into(),
        regime: "TT99".into(),
        fy_start_month: 1,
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
fn the_outline_has_five_groups_and_forty_one_items() {
    let codes: Vec<&str> = SECTIONS.iter().map(|(c, _)| *c).collect();
    let mut sorted = codes.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(sorted.len(), codes.len(), "mã mục không được trùng");
    let groups = codes.iter().filter(|c| !c.contains('.')).count();
    let items = codes.iter().filter(|c| c.contains('.')).count();
    assert_eq!((groups, items), (5, 41));
    for (c, _) in SECTIONS.iter().filter(|(c, _)| c.contains('.')) {
        let group = c.split('.').next().unwrap();
        assert!(codes.contains(&group), "{c} thiếu nhóm {group}");
    }
    assert!(is_item("I.1") && is_item("IV.22") && is_item("VIII.7"));
    assert!(
        !is_item("I") && !is_item("IV") && !is_item("IX.1") && !is_item("IV.23") && !is_item("")
    );
}

#[test]
fn the_fiscal_year_runs_from_the_start_month() {
    assert_eq!(
        fiscal_range(1, 2026),
        Some((date!(2026 - 01 - 01), date!(2026 - 12 - 31)))
    );
    assert_eq!(
        fiscal_range(4, 2026),
        Some((date!(2026 - 04 - 01), date!(2027 - 03 - 31)))
    );
    assert_eq!(
        fiscal_range(7, 2023),
        Some((date!(2023 - 07 - 01), date!(2024 - 06 - 30)))
    );
    assert_eq!(fiscal_range(13, 2026), None);
    assert_eq!(fiscal_range(0, 2026), None);
}

#[test]
fn suggestions_come_only_from_what_the_system_knows() {
    let s = suggest(&facts(), 2026);
    assert_eq!(
        s["II.1"],
        "Kỳ kế toán năm bắt đầu từ ngày 01/01/2026 và kết thúc vào ngày 31/12/2026."
    );
    assert_eq!(
        s["II.2"],
        "Đơn vị tiền tệ sử dụng trong kế toán là Đồng Việt Nam (VND)."
    );
    assert!(s["III.1"].contains("Thông tư số 99/2025/TT-BTC"));
    assert_eq!(
        s["IV.2"],
        "Doanh nghiệp không có nghiệp vụ phát sinh bằng ngoại tệ."
    );
    assert_eq!(
        s["IV.22"],
        "Doanh nghiệp tính thuế giá trị gia tăng theo phương pháp khấu trừ; kê khai theo tháng."
    );
    assert!(!s.contains_key("IV.7") && !s.contains_key("IV.8"));
    for code in ["I.1", "I.2", "I.3", "I.8", "IV.16", "VIII.2", "VIII.3"] {
        assert!(!s.contains_key(code), "{code} không được tự gợi ý");
    }

    let f = NoteFacts {
        foreign_enabled: true,
        vat_method: "direct".into(),
        vat_period: "quarter".into(),
        stock_methods: vec!["fifo".into(), "moving_average".into()],
        fixed_assets: 3,
        signers: Default::default(),
        books_start_date: "2026-04-01".into(),
        ..facts()
    };
    let s = suggest(&f, 2026);
    assert!(s["II.1"].ends_with("Năm đầu tiên ghi sổ trên VAB từ ngày 01/04/2026."));
    assert!(s["IV.2"].contains("đánh giá lại theo tỷ giá cuối kỳ"));
    assert!(s["IV.7"].contains("nhập trước, xuất trước; bình quân gia quyền liên tục"));
    assert!(s["IV.8"].contains("đường thẳng"));
    assert!(s["IV.22"].contains("trực tiếp") && s["IV.22"].ends_with("kê khai theo quý."));
    assert!(!suggest(&f, 2027)["II.1"].contains("Năm đầu tiên"));
    let usd = NoteFacts {
        functional_currency: "USD".into(),
        ..facts()
    };
    assert_eq!(
        suggest(&usd, 2026)["II.2"],
        "Đơn vị tiền tệ sử dụng trong kế toán là USD."
    );
}

#[test]
fn the_form_marks_saved_suggested_and_empty_items() {
    let saved = vec![
        row("I.2", "Sản xuất và gia công hàng may mặc."),
        row("II.2", "Đồng Việt Nam."),
        row("IV", "Tiêu đề nhóm không có chữ"),
        row("IX.1", "Mã lạ"),
        row("I.3", "   "),
    ];
    let f = build(2026, &facts(), &saved);
    assert_eq!((f.items.len(), f.total), (46, 41));
    assert_eq!(f.saved, 2);
    let item = |c: &str| f.items.iter().find(|i| i.code == c).unwrap();
    assert_eq!(item("I.2").status, "saved");
    assert_eq!(item("I.2").text, "Sản xuất và gia công hàng may mặc.");
    assert_eq!(item("II.2").status, "saved");
    assert!(item("II.2").suggestion.contains("Đồng Việt Nam"));
    assert_eq!(item("II.1").status, "suggested");
    assert_eq!(item("II.1").text, "");
    assert_eq!(item("I.3").status, "empty");
    assert_eq!(item("IV").kind, "heading");
    assert_eq!(item("IV").status, "");
    assert_eq!(item("IV").level, 1);
    assert_eq!(item("I.2").level, 2);
    assert!(f.items.iter().all(|i| i.code != "IX.1"));
    assert_eq!(
        item("I.2").export_text(),
        "Sản xuất và gia công hàng may mặc."
    );
    assert!(
        item("II.1")
            .export_text()
            .starts_with("[Gợi ý, chưa lưu] Kỳ kế toán năm")
    );
    assert_eq!(item("I.3").export_text(), "");
    assert!(!f.review.is_empty() && !f.review.contains("DRAFT"));
}

#[tokio::test]
async fn texts_are_saved_per_year_overwritten_and_cleared() {
    let env = env().await;
    let a = &env.admin;
    let facts = env.db.notetext().note_facts(a).await.unwrap();
    assert_eq!(facts.name, "Công ty TNHH Thử Nghiệm");
    assert_eq!(
        (
            facts.regime.as_str(),
            facts.fy_start_month,
            facts.functional_currency.as_str()
        ),
        ("TT99", 1, "VND")
    );
    assert!(facts.foreign_enabled);
    assert_eq!(
        (facts.vat_method.as_str(), facts.vat_period.as_str()),
        ("deduction", "month")
    );
    assert!(facts.stock_methods.is_empty());
    assert_eq!(facts.fixed_assets, 0);

    assert!(
        env.db
            .notetext()
            .list_note_texts(a, 2026)
            .await
            .unwrap()
            .is_empty()
    );
    let saved = env
        .db
        .notetext()
        .save_note_text(a, 2026, "I.2", "  Sản xuất may mặc  ")
        .await
        .unwrap()
        .expect("đã lưu");
    assert_eq!(
        (
            saved.section.as_str(),
            saved.body.as_str(),
            saved.updated_by.as_str()
        ),
        ("I.2", "Sản xuất may mặc", "admin")
    );
    env.db
        .notetext()
        .save_note_text(a, 2027, "I.2", "Năm sau")
        .await
        .unwrap();
    let y26 = env.db.notetext().list_note_texts(a, 2026).await.unwrap();
    assert_eq!(y26.len(), 1);
    assert_eq!(y26[0].body, "Sản xuất may mặc");
    env.db
        .notetext()
        .save_note_text(a, 2026, "I.2", "Sản xuất và gia công")
        .await
        .unwrap();
    assert_eq!(
        env.db.notetext().list_note_texts(a, 2026).await.unwrap()[0].body,
        "Sản xuất và gia công"
    );
    assert!(
        env.db
            .notetext()
            .save_note_text(a, 2026, "I.2", "   ")
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        env.db
            .notetext()
            .list_note_texts(a, 2026)
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        env.db
            .notetext()
            .list_note_texts(a, 2027)
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(
        env.db
            .notetext()
            .save_note_text(a, 2026, "I.5", "")
            .await
            .unwrap()
            .is_none()
    );

    assert!(
        env.db
            .notetext()
            .save_note_text(a, 1999, "I.2", "x")
            .await
            .is_err()
    );
    assert!(
        env.db
            .notetext()
            .save_note_text(a, 2101, "I.2", "x")
            .await
            .is_err()
    );
    assert!(
        env.db
            .notetext()
            .save_note_text(a, 2026, "I.2; DROP", "x")
            .await
            .is_err()
    );
    assert!(
        env.db
            .notetext()
            .save_note_text(a, 2026, "", "x")
            .await
            .is_err()
    );
    let long = "a".repeat(20_001);
    assert!(
        env.db
            .notetext()
            .save_note_text(a, 2026, "I.2", &long)
            .await
            .is_err()
    );
    let max = "b".repeat(20_000);
    assert!(
        env.db
            .notetext()
            .save_note_text(a, 2026, "I.2", &max)
            .await
            .is_ok()
    );

    let log = env.db.catalog_ops().list_audit(a, 200).await.unwrap();
    assert!(log.iter().any(|e| e.kind == "note_text_saved"));
    assert!(log.iter().any(|e| e.kind == "note_text_cleared"));
}

#[tokio::test]
async fn rights_follow_the_financial_statements_function() {
    let env = env().await;
    let ketoan = env.user("ketoan", &["KTT"], false).await;
    let viewer = env.user("xem", &["XEM"], false).await;
    let cashier = env.user("tq", &["TQ"], false).await;
    env.db
        .notetext()
        .save_note_text(&ketoan, 2026, "I.2", "Sản xuất")
        .await
        .unwrap();
    assert_eq!(
        env.db
            .notetext()
            .list_note_texts(&viewer, 2026)
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(env.db.notetext().note_facts(&viewer).await.is_ok());
    assert!(
        env.db
            .notetext()
            .save_note_text(&viewer, 2026, "I.2", "Sửa")
            .await
            .is_err()
    );
    assert_eq!(
        env.db
            .notetext()
            .list_note_texts(&viewer, 2026)
            .await
            .unwrap()[0]
            .body,
        "Sản xuất"
    );
    assert!(
        env.db
            .notetext()
            .list_note_texts(&cashier, 2026)
            .await
            .is_err()
    );
    assert!(env.db.notetext().note_facts(&cashier).await.is_err());
    assert!(
        env.db
            .notetext()
            .save_note_text(&cashier, 2026, "I.2", "x")
            .await
            .is_err()
    );
}

struct Api {
    app: Router,
    token: String,
}

impl Api {
    async fn call(&self, method: &str, path: &str, body: Option<Value>) -> (StatusCode, Vec<u8>) {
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
        (
            status,
            resp.into_body()
                .collect()
                .await
                .unwrap()
                .to_bytes()
                .to_vec(),
        )
    }

    async fn json(&self, method: &str, path: &str, body: Option<Value>) -> (StatusCode, Value) {
        let (s, b) = self.call(method, path, body).await;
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

#[tokio::test]
async fn the_api_saves_text_and_the_excel_file_carries_it() {
    let dir = temp_dir("notes-text");
    let mut api = Api {
        app: router(AppState::new(&dir)),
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

    let (s, v) = api
        .json("GET", "/api/v1/reports/notes-b09/text?year=2026", None)
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(
        (v["year"].as_i64(), v["saved"].as_i64(), v["total"].as_i64()),
        (Some(2026), Some(0), Some(41))
    );
    assert_eq!(v["items"].as_array().unwrap().len(), 46);
    assert_eq!(
        (
            v["company"]["name"].as_str(),
            v["company"]["tax_code"].as_str(),
            v["company"]["address"].as_str()
        ),
        (Some("Công ty ACME"), Some("0101234567"), Some("Hà Nội"))
    );
    let item = |v: &Value, code: &str| {
        v["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["code"] == code)
            .unwrap()
            .clone()
    };
    assert_eq!(item(&v, "II.2")["status"], "suggested");
    assert_eq!(item(&v, "I.2")["status"], "empty");

    let (s, v) = api
        .json(
            "PUT",
            "/api/v1/reports/notes-b09/text/I.2",
            Some(json!({ "year": 2026, "body": "Gia công hàng may mặc xuất khẩu." })),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["saved"], 1);
    assert_eq!(item(&v, "I.2")["status"], "saved");
    assert_eq!(item(&v, "I.2")["updated_by"], "admin");
    let (s, _) = api
        .json(
            "PUT",
            "/api/v1/reports/notes-b09/text/II.2",
            Some(json!({ "year": 2026, "body": "VND" })),
        )
        .await;
    assert_eq!(s, StatusCode::OK);

    let (_, v) = api
        .json("GET", "/api/v1/reports/notes-b09/text?year=2027", None)
        .await;
    assert_eq!(v["saved"], 0);

    for (path, body) in [
        (
            "/api/v1/reports/notes-b09/text/IV",
            json!({ "year": 2026, "body": "x" }),
        ),
        (
            "/api/v1/reports/notes-b09/text/IX.1",
            json!({ "year": 2026, "body": "x" }),
        ),
        (
            "/api/v1/reports/notes-b09/text/I.2",
            json!({ "year": 1900, "body": "x" }),
        ),
    ] {
        let (s, _) = api.json("PUT", path, Some(body)).await;
        assert!(s.is_client_error(), "{path}: {s}");
    }
    let (s, _) = api
        .json("GET", "/api/v1/reports/notes-b09/text", None)
        .await;
    assert!(s.is_client_error(), "thiếu năm");
    let anon = Api {
        app: api.app.clone(),
        token: String::new(),
    };
    let (s, _) = anon
        .json("GET", "/api/v1/reports/notes-b09/text?year=2026", None)
        .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);

    let (s, bytes) = api
        .call(
            "GET",
            "/api/v1/reports/export/b09?from=2026-01-01&to=2026-12-31",
            None,
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let strings = part(&bytes, "xl/sharedStrings.xml");
    assert!(part(&bytes, "xl/workbook.xml").contains("B09-Phan-chu"));
    assert!(strings.contains("Gia công hàng may mặc xuất khẩu."));
    assert!(strings.contains("[Gợi ý, chưa lưu] Kỳ kế toán năm bắt đầu từ ngày 01/01/2026"));
    assert!(strings.contains("Hình thức sở hữu vốn"));
    let (s, v) = api
        .json(
            "PUT",
            "/api/v1/reports/notes-b09/text/I.2",
            Some(json!({ "year": 2026, "body": "" })),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(item(&v, "I.2")["status"], "empty");
    assert_eq!(v["saved"], 1);
}
