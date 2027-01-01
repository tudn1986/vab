use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use calamine::{Data, Reader, Xlsx, open_workbook_from_rs};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use std::io::Cursor;
use time::macros::date;
use tower::ServiceExt;
use vab_api::{AppState, router};
use vab_app::payroll::*;
use vab_testkit::*;

const M: i64 = 1_000_000;

fn emp(code: &str, salary: i64) -> EmployeeInput {
    EmployeeInput {
        code: code.into(),
        name: format!("Nhân viên {code}"),
        tax_code: String::new(),
        id_number: String::new(),
        bhxh_no: String::new(),
        group: "admin".into(),
        pit_mode: String::new(),
        insured: true,
        unemployment: true,
        union_member: false,
        base_salary: salary,
        insurance_salary: salary,
        start_date: date!(2026 - 01 - 05),
        end_date: None,
        note: String::new(),
    }
}

fn run_in(month: &str) -> PayrollRunInput {
    PayrollRunInput {
        month: month.into(),
        note: String::new(),
    }
}

fn kinds(v: &InsuranceChangeView) -> Vec<(String, String)> {
    v.rows
        .iter()
        .map(|r| (r.code.clone(), r.kind.clone()))
        .collect()
}

#[tokio::test]
async fn increases_decreases_and_adjustments_are_found_between_two_months() {
    let env = env_with(false).await;
    let a = &env.admin;
    let nv01 = env
        .db
        .payroll()
        .add_employee(a, &emp("NV01", 20 * M))
        .await
        .unwrap();
    let mut e2 = emp("NV02", 10 * M);
    e2.bhxh_no = "0123456789".into();
    let nv02 = env.db.payroll().add_employee(a, &e2).await.unwrap();
    let nv04 = env
        .db
        .payroll()
        .add_employee(a, &emp("NV04", 8 * M))
        .await
        .unwrap();
    let nv05 = env
        .db
        .payroll()
        .add_employee(a, &emp("NV05", 9 * M))
        .await
        .unwrap();
    let mut e6 = emp("NV06", 5 * M);
    e6.insured = false;
    e6.unemployment = false;
    e6.insurance_salary = 0;
    env.db.payroll().add_employee(a, &e6).await.unwrap();
    let nv07 = env
        .db
        .payroll()
        .add_employee(a, &emp("NV07", 7 * M))
        .await
        .unwrap();
    env.db
        .payroll()
        .create_payroll_run(a, &run_in("2026-10"))
        .await
        .unwrap();

    let mut e2n = e2.clone();
    e2n.insurance_salary = 12 * M;
    env.db
        .payroll()
        .update_employee(a, nv02.id, &e2n)
        .await
        .unwrap();
    let mut e4 = emp("NV04", 8 * M);
    e4.end_date = Some(date!(2026 - 10 - 31));
    env.db
        .payroll()
        .update_employee(a, nv04.id, &e4)
        .await
        .unwrap();
    let mut e5 = emp("NV05", 9 * M);
    e5.insured = false;
    e5.unemployment = false;
    e5.insurance_salary = 0;
    env.db
        .payroll()
        .update_employee(a, nv05.id, &e5)
        .await
        .unwrap();
    let mut e7 = emp("NV07", 7 * M);
    e7.unemployment = false;
    env.db
        .payroll()
        .update_employee(a, nv07.id, &e7)
        .await
        .unwrap();
    let mut e3 = emp("NV03", 6 * M);
    e3.start_date = date!(2026 - 11 - 03);
    env.db.payroll().add_employee(a, &e3).await.unwrap();
    env.db
        .payroll()
        .create_payroll_run(a, &run_in("2026-11"))
        .await
        .unwrap();
    let _ = nv01;

    let v = env
        .db
        .payroll()
        .insurance_changes(a, "2026-11")
        .await
        .unwrap();
    assert_eq!(
        (v.month.as_str(), v.previous_month.as_str()),
        ("2026-11", "2026-10")
    );
    assert_eq!(v.run_status, "draft");
    assert_eq!(v.previous_status.as_deref(), Some("draft"));
    assert!(v.warnings.is_empty());
    assert_eq!(
        kinds(&v),
        vec![
            ("NV03".to_owned(), "increase".to_owned()),
            ("NV02".to_owned(), "adjust".to_owned()),
            ("NV07".to_owned(), "adjust".to_owned()),
            ("NV04".to_owned(), "decrease".to_owned()),
            ("NV05".to_owned(), "decrease".to_owned()),
        ]
    );
    let by = |code: &str| v.rows.iter().find(|r| r.code == code).unwrap();
    let n3 = by("NV03");
    assert_eq!((n3.from_salary, n3.to_salary), (0, 6 * M));
    assert_eq!((n3.from_unemployment, n3.to_unemployment), (false, true));
    assert_eq!(n3.reason, "Mới tham gia");
    assert_eq!(n3.warnings, vec!["missing_bhxh_no"]);
    let n2 = by("NV02");
    assert_eq!((n2.from_salary, n2.to_salary), (10 * M, 12 * M));
    assert_eq!(n2.reason, "Đổi mức lương đóng");
    assert_eq!(n2.bhxh_no, "0123456789");
    assert!(n2.warnings.is_empty());
    let n7 = by("NV07");
    assert_eq!((n7.from_salary, n7.to_salary), (7 * M, 7 * M));
    assert_eq!((n7.from_unemployment, n7.to_unemployment), (true, false));
    assert_eq!(n7.reason, "Đổi diện đóng BHTN");
    let n4 = by("NV04");
    assert_eq!((n4.from_salary, n4.to_salary), (8 * M, 0));
    assert_eq!(n4.reason, "Nghỉ việc");
    let n5 = by("NV05");
    assert_eq!(n5.reason, "Thôi đóng bảo hiểm");
    assert_eq!((n5.from_salary, n5.to_salary), (9 * M, 0));

    let s = &v.summary;
    assert_eq!((s.increase, s.decrease, s.adjust), (1, 2, 2));
    assert_eq!((s.insured_before, s.insured_after), (5, 4));
    assert_eq!((s.fund_before, s.fund_after), (54 * M, 45 * M));
}

#[tokio::test]
async fn without_a_previous_run_everyone_insured_counts_as_new_and_a_missing_run_is_refused() {
    let env = env_with(false).await;
    let a = &env.admin;
    env.db
        .payroll()
        .add_employee(a, &emp("NV01", 20 * M))
        .await
        .unwrap();
    let mut e2 = emp("NV02", 5 * M);
    e2.insured = false;
    e2.unemployment = false;
    e2.insurance_salary = 0;
    env.db.payroll().add_employee(a, &e2).await.unwrap();
    let e = env
        .db
        .payroll()
        .insurance_changes(a, "2026-11")
        .await
        .unwrap_err();
    assert_eq!(e.code, "no_payroll_run");
    assert!(
        env.db
            .payroll()
            .insurance_changes(a, "2026-13")
            .await
            .is_err()
    );
    assert!(env.db.payroll().insurance_changes(a, "").await.is_err());
    env.db
        .payroll()
        .create_payroll_run(a, &run_in("2026-11"))
        .await
        .unwrap();
    let v = env
        .db
        .payroll()
        .insurance_changes(a, "2026-11")
        .await
        .unwrap();
    assert_eq!(v.previous_status, None);
    assert_eq!(v.warnings, vec!["no_previous_run"]);
    assert_eq!(kinds(&v), vec![("NV01".to_owned(), "increase".to_owned())]);
    assert_eq!((v.summary.insured_before, v.summary.insured_after), (0, 1));
    assert_eq!((v.summary.fund_before, v.summary.fund_after), (0, 20 * M));
}

#[tokio::test]
async fn the_social_insurance_number_has_ten_digits_or_is_empty_and_can_be_changed() {
    let env = env_with(false).await;
    let a = &env.admin;
    for bad in ["12345", "12345678901", "12345678ab", "0123 56789"] {
        let mut e = emp("NV01", 10 * M);
        e.bhxh_no = bad.into();
        assert!(env.db.payroll().add_employee(a, &e).await.is_err(), "{bad}");
    }
    let mut e = emp("NV01", 10 * M);
    e.bhxh_no = " 0123456789 ".into();
    let v = env.db.payroll().add_employee(a, &e).await.unwrap();
    assert_eq!(v.bhxh_no, "0123456789");
    e.bhxh_no = "9876543210".into();
    let v = env.db.payroll().update_employee(a, v.id, &e).await.unwrap();
    assert_eq!(v.bhxh_no, "9876543210");
    e.bhxh_no = String::new();
    let v = env.db.payroll().update_employee(a, v.id, &e).await.unwrap();
    assert_eq!(v.bhxh_no, "");
    e.bhxh_no = "12ab".into();
    assert!(env.db.payroll().update_employee(a, v.id, &e).await.is_err());
    let list = env.db.payroll().list_employees(a, None).await.unwrap();
    assert_eq!(list[0].bhxh_no, "");
}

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
        let b = Request::builder()
            .method(method)
            .uri(path)
            .header("authorization", format!("Bearer {}", self.token));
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
    let dir = temp_dir("insch");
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

async fn employee(api: &Api, code: &str, salary: i64, bhxh: &str, start: &str) -> i64 {
    api.ok(
        "POST",
        "/api/v1/payroll/employees",
        Some(json!({
            "code": code, "name": format!("Nhân viên {code}"), "tax_code": "", "id_number": "001200000001",
            "bhxh_no": bhxh, "group": "admin", "pit_mode": "", "insured": true, "unemployment": true,
            "union_member": false, "base_salary": salary, "insurance_salary": salary,
            "start_date": start, "note": ""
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

#[tokio::test]
async fn the_changes_are_served_and_exported_as_excel() {
    let api = api_setup().await;
    employee(&api, "NV01", 20 * M, "0123456789", "2026-01-05").await;
    api.ok(
        "POST",
        "/api/v1/payroll/runs",
        Some(json!({ "month": "2026-10", "note": "" })),
    )
    .await;
    employee(&api, "NV02", 15 * M, "", "2026-11-02").await;
    api.ok(
        "POST",
        "/api/v1/payroll/runs",
        Some(json!({ "month": "2026-11", "note": "" })),
    )
    .await;

    let v = api
        .ok(
            "GET",
            "/api/v1/payroll/insurance-changes?month=2026-11",
            None,
        )
        .await;
    assert_eq!(v["summary"]["increase"], 1);
    assert_eq!(v["rows"][0]["code"], "NV02");
    assert_eq!(v["rows"][0]["kind"], "increase");
    assert_eq!(v["rows"][0]["warnings"][0], "missing_bhxh_no");
    let (s, _, _) = api
        .raw("GET", "/api/v1/payroll/insurance-changes", None)
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, _, _) = api
        .raw("GET", "/api/v1/payroll/insurance-changes?month=abc", None)
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, _, _) = api
        .raw(
            "GET",
            "/api/v1/payroll/insurance-changes?month=2027-05",
            None,
        )
        .await;
    assert_eq!(s, StatusCode::CONFLICT);

    let (s, bytes, disp) = api
        .raw(
            "GET",
            "/api/v1/payroll/insurance-changes/export?month=2026-11",
            None,
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(disp, "attachment; filename=\"bien-dong-bhxh-2026-11.xlsx\"");
    assert_eq!(&bytes[..2], b"PK");
    let mut wb: Xlsx<_> = open_workbook_from_rs(Cursor::new(bytes)).unwrap();
    assert_eq!(wb.sheet_names(), vec!["Bien-dong-BHXH"]);
    let ws = wb.worksheet_range("Bien-dong-BHXH").unwrap();
    let all: String = ws
        .rows()
        .flat_map(|r| r.iter().map(|d| d.to_string()))
        .collect::<Vec<_>>()
        .join("|");
    assert!(all.contains("Công ty ACME"), "{all}");
    assert!(all.contains("Tháng 11/2026 so với tháng 10/2026"), "{all}");
    let row = ws.rows().find(|r| text(r, 1) == "NV02").expect("dòng NV02");
    assert_eq!(text(row, 5), "Tăng lao động");
    assert_eq!((amount(row, 6), amount(row, 7)), (0, 15 * M));
    assert_eq!(
        (text(row, 8), text(row, 9)),
        ("Không".to_owned(), "Có".to_owned())
    );
    assert_eq!(text(row, 10), "Mới tham gia");
    assert_eq!(text(row, 11), "Chưa có mã số BHXH");
    assert_eq!(text(row, 4), "001200000001");
    let fund = ws
        .rows()
        .find(|r| text(r, 2) == "Quỹ lương đóng BHXH tháng này")
        .expect("dòng quỹ lương");
    assert_eq!(amount(fund, 3), 35 * M);
    let before = ws
        .rows()
        .find(|r| text(r, 2) == "Quỹ lương đóng BHXH tháng trước")
        .unwrap();
    assert_eq!(amount(before, 3), 20 * M);
    let (s, _, _) = api
        .raw("GET", "/api/v1/payroll/insurance-changes/export", None)
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
}
