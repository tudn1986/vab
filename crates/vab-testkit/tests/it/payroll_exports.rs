use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use calamine::{Data, Reader, Xlsx, open_workbook_from_rs};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use std::io::Cursor;
use tower::ServiceExt;
use vab_api::{AppState, router};
use vab_testkit::*;

struct Api {
    app: Router,
    token: String,
}

impl Api {
    async fn raw(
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
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        (status, bytes.to_vec(), disp)
    }

    async fn ok(&self, method: &str, path: &str, body: Option<Value>) -> Value {
        let (s, bytes, _) = self.raw(method, path, body).await;
        let v: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        assert_eq!(s, StatusCode::OK, "{method} {path}: {v}");
        v
    }
}

async fn api_setup() -> Api {
    let dir = temp_dir("pexp");
    let mut api = Api {
        app: router(AppState::new(&dir)),
        token: String::new(),
    };
    api.ok(
        "POST",
        "/api/v1/setup/data-files",
        Some(json!({
            "code": "acme", "company_name": "Công ty ACME", "tax_code": "0101234567", "address": "Hà Nội",
            "books_start_date": "2026-01-01", "admin_username": "admin", "admin_password": "matkhau-123"
        })),
    )
    .await;
    let v = api
        .ok(
            "POST",
            "/api/v1/auth/login",
            Some(json!({ "data": "acme", "username": "admin", "password": "matkhau-123" })),
        )
        .await;
    api.token = v["token"].as_str().unwrap().to_owned();
    api
}

async fn employee(api: &Api, code: &str) -> i64 {
    api.ok(
        "POST",
        "/api/v1/payroll/employees",
        Some(json!({
            "code": code, "name": format!("Nhân viên {code}"), "tax_code": "", "id_number": "", "bhxh_no": "",
            "group": "admin", "pit_mode": "", "insured": true, "unemployment": true, "union_member": false,
            "base_salary": 20_000_000, "insurance_salary": 20_000_000, "start_date": "2026-01-05", "note": ""
        })),
    )
    .await["id"]
        .as_i64()
        .unwrap()
}

fn text(r: &[Data], c: usize) -> String {
    match r.get(c) {
        Some(Data::String(s)) => s.clone(),
        _ => String::new(),
    }
}

fn amount(r: &[Data], c: usize) -> i64 {
    match r.get(c) {
        Some(Data::Float(f)) => f.round() as i64,
        Some(Data::Int(i)) => *i,
        other => panic!("cột {c} không phải số: {other:?}"),
    }
}

fn open(bytes: Vec<u8>) -> Xlsx<Cursor<Vec<u8>>> {
    assert_eq!(&bytes[..2], b"PK");
    open_workbook_from_rs(Cursor::new(bytes)).unwrap()
}

#[tokio::test]
async fn the_leave_register_is_exported_with_a_monthly_sheet_and_the_same_filters() {
    let api = api_setup().await;
    let a = employee(&api, "NV01").await;
    let b = employee(&api, "NV02").await;
    api.ok(
        "POST",
        "/api/v1/payroll/leaves",
        Some(json!({ "employee_id": a, "kind": "maternity", "from_date": "2026-10-05", "to_date": "2026-11-10", "note": "Sinh con" })),
    )
    .await;
    api.ok(
        "POST",
        "/api/v1/payroll/leaves",
        Some(json!({ "employee_id": b, "kind": "unpaid", "from_date": "2026-10-12", "to_date": "2026-10-16", "note": "" })),
    )
    .await;

    let (s, bytes, disp) = api.raw("GET", "/api/v1/payroll/leaves/export", None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(disp, "attachment; filename=\"so-nghi-dai-ngay.xlsx\"");
    let mut wb = open(bytes);
    assert_eq!(wb.sheet_names(), vec!["So-nghi-dai-ngay", "Theo-thang"]);
    let ws = wb.worksheet_range("So-nghi-dai-ngay").unwrap();
    let all: String = ws
        .rows()
        .flat_map(|r| r.iter().map(|d| d.to_string()))
        .collect::<Vec<_>>()
        .join("|");
    assert!(all.contains("Công ty ACME"), "{all}");
    assert!(all.contains("Tất cả"), "{all}");
    let r1 = ws.rows().find(|r| text(r, 1) == "NV01").expect("dòng NV01");
    assert_eq!(text(r1, 3), "Nghỉ thai sản");
    assert_eq!(
        (text(r1, 4), text(r1, 5)),
        ("05/10/2026".to_owned(), "10/11/2026".to_owned())
    );
    assert_eq!(amount(r1, 6), 32);
    assert_eq!(text(r1, 7), "10/2026");
    assert_eq!(text(r1, 8), "Sinh con");
    let r2 = ws.rows().find(|r| text(r, 1) == "NV02").expect("dòng NV02");
    assert_eq!(text(r2, 3), "Nghỉ không lương");
    assert_eq!((amount(r2, 6), text(r2, 7)), (5, String::new()));

    let ws = wb.worksheet_range("Theo-thang").unwrap();
    let rows: Vec<&[Data]> = ws.rows().filter(|r| text(r, 0) == "NV01").collect();
    assert_eq!(rows.len(), 2);
    assert_eq!(
        (
            text(rows[0], 3),
            amount(rows[0], 4),
            amount(rows[0], 5),
            text(rows[0], 6)
        ),
        ("10/2026".to_owned(), 24, 24, "Có".to_owned())
    );
    assert_eq!(
        (text(rows[1], 3), amount(rows[1], 4), text(rows[1], 6)),
        ("11/2026".to_owned(), 8, "Không".to_owned())
    );
    assert_eq!(
        (text(rows[0], 7), text(rows[0], 8)),
        ("Chưa lập".to_owned(), "—".to_owned())
    );

    api.ok(
        "POST",
        "/api/v1/payroll/runs",
        Some(json!({ "month": "2026-10", "note": "" })),
    )
    .await;
    let (_, bytes, _) = api
        .raw("GET", "/api/v1/payroll/leaves/export?month=2026-10", None)
        .await;
    let mut wb = open(bytes);
    let ws = wb.worksheet_range("Theo-thang").unwrap();
    let row = ws
        .rows()
        .find(|r| text(r, 0) == "NV01" && text(r, 3) == "10/2026")
        .unwrap();
    assert_eq!(
        (text(row, 7), text(row, 8)),
        ("Nháp".to_owned(), "Có".to_owned())
    );

    let (s, bytes, disp) = api
        .raw("GET", "/api/v1/payroll/leaves/export?month=2026-11", None)
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(
        disp,
        "attachment; filename=\"so-nghi-dai-ngay-2026-11.xlsx\""
    );
    let mut wb = open(bytes);
    let ws = wb.worksheet_range("So-nghi-dai-ngay").unwrap();
    assert!(ws.rows().any(|r| text(r, 1) == "NV01"));
    assert!(!ws.rows().any(|r| text(r, 1) == "NV02"));
    let (s, bytes, _) = api
        .raw(
            "GET",
            &format!("/api/v1/payroll/leaves/export?employee_id={b}"),
            None,
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let mut wb = open(bytes);
    let ws = wb.worksheet_range("So-nghi-dai-ngay").unwrap();
    assert!(ws.rows().any(|r| text(r, 1) == "NV02") && !ws.rows().any(|r| text(r, 1) == "NV01"));
    for path in [
        "/api/v1/payroll/leaves/export?month=abc",
        "/api/v1/payroll/leaves/export?employee_id=x",
    ] {
        let (s, _, _) = api.raw("GET", path, None).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{path}");
    }
}

#[tokio::test]
async fn the_advance_register_is_exported_with_ages_overdue_marks_and_totals() {
    let api = api_setup().await;
    let a = employee(&api, "NV01").await;
    let b = employee(&api, "NV02").await;
    api.ok(
        "POST",
        "/api/v1/payroll/advances",
        Some(json!({ "employee_id": a, "date": "2026-11-02", "amount": 4_000_000, "account": "111", "memo": "Đi công tác" })),
    )
    .await;
    api.ok(
        "POST",
        "/api/v1/payroll/advances",
        Some(json!({ "employee_id": b, "date": "2026-11-20", "amount": 1_000_000, "account": "111" })),
    )
    .await;
    let (s, bytes, disp) = api
        .raw(
            "GET",
            "/api/v1/payroll/advances/export?date=2026-11-30&overdue_days=20",
            None,
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(disp, "attachment; filename=\"so-tam-ung-2026-11-30.xlsx\"");
    let mut wb = open(bytes);
    assert_eq!(wb.sheet_names(), vec!["So-tam-ung"]);
    let ws = wb.worksheet_range("So-tam-ung").unwrap();
    let all: String = ws
        .rows()
        .flat_map(|r| r.iter().map(|d| d.to_string()))
        .collect::<Vec<_>>()
        .join("|");
    assert!(all.contains("Công ty ACME"), "{all}");
    assert!(all.contains("Đến ngày 30/11/2026"), "{all}");
    assert!(all.contains("Quá hạn (> 20 ngày)"), "{all}");
    let r1 = ws.rows().find(|r| text(r, 1) == "NV01").expect("dòng NV01");
    assert_eq!(amount(r1, 3), 4_000_000);
    assert_eq!(
        (text(r1, 4), text(r1, 5)),
        ("02/11/2026".to_owned(), "02/11/2026".to_owned())
    );
    assert_eq!((amount(r1, 6), text(r1, 7)), (28, "Quá hạn".to_owned()));
    let r2 = ws.rows().find(|r| text(r, 1) == "NV02").expect("dòng NV02");
    assert_eq!(
        (amount(r2, 3), amount(r2, 6), text(r2, 7)),
        (1_000_000, 10, String::new())
    );
    let total = ws
        .rows()
        .find(|r| text(r, 2) == "Tổng số dư tạm ứng")
        .unwrap();
    assert_eq!(amount(total, 3), 5_000_000);
    let over = ws
        .rows()
        .find(|r| text(r, 2) == "Trong đó quá hạn")
        .unwrap();
    assert_eq!(amount(over, 3), 4_000_000);

    let (s, _, _) = api
        .raw("GET", "/api/v1/payroll/advances/export", None)
        .await;
    assert_eq!(s, StatusCode::OK);
    for path in [
        "/api/v1/payroll/advances/export?date=hôm-nay",
        "/api/v1/payroll/advances/export?overdue_days=abc",
        "/api/v1/payroll/advances/export?overdue_days=0",
    ] {
        let (s, _, _) = api.raw("GET", path, None).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{path}");
    }
    let anon = Api {
        app: api.app.clone(),
        token: String::new(),
    };
    for path in [
        "/api/v1/payroll/advances/export",
        "/api/v1/payroll/leaves/export",
    ] {
        let (s, _, _) = anon.raw("GET", path, None).await;
        assert_eq!(s, StatusCode::UNAUTHORIZED, "{path}");
    }
}

#[tokio::test]
async fn exporting_the_registers_needs_the_print_right_on_payroll() {
    let env = env_with(false).await;
    let state = AppState::new(&env.dir);
    state.insert("test", env.db.clone()).await;
    let app = router(state);
    let _viewer = env.user("xem", &["XEM"], false).await;
    let login = env.db.login("xem", "matkhau-456").await.unwrap();
    for path in [
        "/api/v1/payroll/advances/export",
        "/api/v1/payroll/leaves/export",
    ] {
        let req = Request::builder()
            .uri(path)
            .header("authorization", format!("Bearer test~{}", login.token))
            .body(Body::empty())
            .unwrap();
        let s = app.clone().oneshot(req).await.unwrap().status();
        assert_eq!(s, StatusCode::FORBIDDEN, "{path}");
    }
    let req = Request::builder()
        .uri("/api/v1/payroll/leaves/export")
        .header("authorization", format!("Bearer test~{}", env.admin_token))
        .body(Body::empty())
        .unwrap();
    assert_eq!(app.oneshot(req).await.unwrap().status(), StatusCode::OK);
}
