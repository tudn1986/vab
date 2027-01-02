use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use calamine::{Data, Range, Reader, Xlsx, open_workbook_from_rs};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use std::io::Cursor;
use tower::ServiceExt;
use vab_api::{AppState, router};
use vab_testkit::*;

const M: i64 = 1_000_000;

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
    ) -> (StatusCode, Vec<u8>, String, String) {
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
        let header = |name: &str| {
            resp.headers()
                .get(name)
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .to_owned()
        };
        let (ct, disp) = (header("content-type"), header("content-disposition"));
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        (status, bytes.to_vec(), ct, disp)
    }

    async fn call(&self, method: &str, path: &str, body: Option<Value>) -> (StatusCode, Value) {
        let (s, bytes, _, _) = self.raw(method, path, body).await;
        (s, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
    }

    async fn ok(&self, method: &str, path: &str, body: Option<Value>) -> Value {
        let (s, v) = self.call(method, path, body).await;
        assert_eq!(s, StatusCode::OK, "{method} {path}: {v}");
        v
    }
}

async fn api_setup() -> Api {
    let dir = temp_dir("payexp");
    let mut api = Api {
        app: router(AppState::new(&dir)),
        token: String::new(),
    };
    let (s, v) = api
        .call(
            "POST",
            "/api/v1/setup/data-files",
            Some(json!({
                "code": "acme", "company_name": "Công ty ACME", "tax_code": "0101234567", "address": "Hà Nội",
                "books_start_date": "2026-01-01", "admin_username": "admin", "admin_password": "matkhau-123"
            })),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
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

async fn employee(api: &Api, code: &str, salary: i64, insured: bool, tax_code: &str) -> i64 {
    api.ok(
        "POST",
        "/api/v1/payroll/employees",
        Some(json!({
            "code": code, "name": format!("Nhân viên {code}"), "tax_code": tax_code, "id_number": "",
            "group": "admin", "pit_mode": "", "insured": insured, "unemployment": insured, "union_member": false,
            "base_salary": salary, "insurance_salary": if insured { salary } else { 0 },
            "start_date": "2026-01-05", "note": ""
        })),
    )
    .await["id"]
        .as_i64()
        .unwrap()
}

fn sheets(bytes: &[u8]) -> Xlsx<Cursor<Vec<u8>>> {
    open_workbook_from_rs(Cursor::new(bytes.to_vec())).expect("a readable xlsx")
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

fn row_of<'a>(range: &'a Range<Data>, col: usize, key: &str) -> &'a [Data] {
    range
        .rows()
        .find(|r| text(r, col) == key)
        .unwrap_or_else(|| panic!("không có dòng {key} ở cột {col}"))
}

#[tokio::test]
async fn the_payroll_sheet_is_exported_with_the_employee_company_and_payslip_parts() {
    let api = api_setup().await;
    employee(&api, "NV01", 30 * M, true, "080000000001").await;
    employee(&api, "NV02", 5 * M, false, "080000000002").await;
    let run = api
        .ok(
            "POST",
            "/api/v1/payroll/runs",
            Some(json!({ "month": "2026-11", "note": "" })),
        )
        .await;
    let id = run["id"].as_i64().unwrap();
    let lines = run["lines"].as_array().unwrap();
    assert_eq!(lines.len(), 2);

    let (s, bytes, ct, disp) = api
        .raw("GET", &format!("/api/v1/payroll/runs/{id}/export"), None)
        .await;
    assert_eq!(s, StatusCode::OK);
    assert!(ct.contains("spreadsheetml"), "{ct}");
    assert_eq!(disp, "attachment; filename=\"bang-luong-2026-11.xlsx\"");
    assert_eq!(&bytes[..2], b"PK");

    let mut wb = sheets(&bytes);
    assert_eq!(
        wb.sheet_names(),
        vec!["Bang-thanh-toan-luong", "Phan-don-vi", "Phieu-luong"]
    );

    let pay = wb.worksheet_range("Bang-thanh-toan-luong").unwrap();
    let all: String = pay
        .rows()
        .flat_map(|r| r.iter().map(|d| d.to_string()))
        .collect::<Vec<_>>()
        .join("|");
    assert!(all.contains("Công ty ACME"), "{all}");
    assert!(all.contains("Tháng 11/2026"), "{all}");
    assert!(all.contains("bảng nháp, chưa ghi sổ"), "{all}");
    let nv1 = row_of(&pay, 1, "NV01");
    assert_eq!(amount(nv1, 0), 1);
    assert_eq!(text(nv1, 2), "Nhân viên NV01");
    assert_eq!(
        (
            amount(nv1, 3),
            amount(nv1, 6),
            amount(nv1, 7),
            amount(nv1, 8),
            amount(nv1, 9),
            amount(nv1, 10),
            amount(nv1, 11),
            amount(nv1, 12),
            amount(nv1, 13),
            amount(nv1, 14),
            amount(nv1, 15),
            amount(nv1, 16)
        ),
        (
            30_000_000, 30_000_000, 2_400_000, 450_000, 300_000, 0, 15_500_000, 11_350_000,
            635_000, 0, 0, 26_215_000
        )
    );
    let nv2 = row_of(&pay, 1, "NV02");
    assert_eq!(
        (
            amount(nv2, 3),
            amount(nv2, 7),
            amount(nv2, 13),
            amount(nv2, 16)
        ),
        (5_000_000, 0, 0, 5_000_000)
    );
    let total = row_of(&pay, 2, "Cộng");
    assert_eq!(
        (
            amount(total, 3),
            amount(total, 7),
            amount(total, 13),
            amount(total, 16)
        ),
        (35_000_000, 2_400_000, 635_000, 31_215_000)
    );

    let ent = wb.worksheet_range("Phan-don-vi").unwrap();
    let e1 = row_of(&ent, 1, "NV01");
    let api_line = lines.iter().find(|l| l["code"] == "NV01").unwrap();
    let g = |k: &str| api_line[k].as_i64().unwrap();
    assert_eq!(
        (
            amount(e1, 3),
            amount(e1, 4),
            amount(e1, 5),
            amount(e1, 6),
            amount(e1, 7),
            amount(e1, 8),
            amount(e1, 9),
            amount(e1, 10)
        ),
        (
            30_000_000,
            30_000_000,
            g("er_bhxh"),
            g("er_tnld"),
            g("er_bhyt"),
            g("er_bhtn"),
            g("er_kpcd"),
            g("er_bhxh") + g("er_tnld") + g("er_bhyt") + g("er_bhtn") + g("er_kpcd")
        )
    );
    assert!(g("er_bhxh") > 0 && g("er_kpcd") > 0);
    let due = row_of(&ent, 2, "BHXH và TNLĐ-BNN");
    assert_eq!(amount(due, 3), 2_400_000 + g("er_bhxh") + g("er_tnld"));
    let tax = row_of(&ent, 2, "Thuế TNCN đã khấu trừ");
    assert_eq!(amount(tax, 3), 635_000);

    let slips = wb.worksheet_range("Phieu-luong").unwrap();
    let titles = slips
        .rows()
        .filter(|r| text(r, 0) == "PHIẾU LƯƠNG THÁNG 11/2026")
        .count();
    assert_eq!(titles, 2);
    let slip1 = slips
        .rows()
        .find(|r| text(r, 0).contains("Mã nhân viên: NV01"))
        .expect("slip of NV01");
    assert!(text(slip1, 0).contains("Nhân viên NV01"));
    let net_rows: Vec<i64> = slips
        .rows()
        .filter(|r| text(r, 1) == "Thực lĩnh")
        .map(|r| amount(r, 2))
        .collect();
    assert_eq!(net_rows, vec![26_215_000, 5_000_000]);
    let pit_rows: Vec<i64> = slips
        .rows()
        .filter(|r| text(r, 1) == "Thuế TNCN")
        .map(|r| amount(r, 2))
        .collect();
    assert_eq!(pit_rows, vec![-635_000, 0]);
}

#[tokio::test]
async fn an_advance_and_a_warning_show_in_the_export_and_a_posted_sheet_says_so() {
    let api = api_setup().await;
    let nv1 = employee(&api, "NV01", 30 * M, true, "080000000001").await;
    let run = api
        .ok(
            "POST",
            "/api/v1/payroll/runs",
            Some(json!({ "month": "2026-11", "note": "" })),
        )
        .await;
    let id = run["id"].as_i64().unwrap();
    api.ok(
        "PUT",
        &format!("/api/v1/payroll/runs/{id}/lines/{nv1}"),
        Some(json!({ "salary": 30 * M, "taxable_other": 0, "exempt_other": 0, "advance": M, "include": true })),
    )
    .await;
    let v = api
        .ok(
            "PUT",
            &format!("/api/v1/payroll/runs/{id}/lines/{nv1}/deductions"),
            Some(json!({ "items": [{ "kind": "fine", "amount": 300_000, "note": "Đi muộn" }], "expected_version": 2 })),
        )
        .await;
    assert_eq!(v["lines"][0]["other_deduction"], 300_000);
    assert_eq!(v["lines"][0]["deductions"][0]["kind"], "fine");
    let (s, bytes, _, _) = api
        .raw("GET", &format!("/api/v1/payroll/runs/{id}/export"), None)
        .await;
    assert_eq!(s, StatusCode::OK);
    let mut wb = sheets(&bytes);
    let pay = wb.worksheet_range("Bang-thanh-toan-luong").unwrap();
    let nv = row_of(&pay, 1, "NV01");
    assert_eq!(
        (amount(nv, 14), amount(nv, 15), amount(nv, 16)),
        (1_000_000, 300_000, 24_915_000)
    );
    let slips = wb.worksheet_range("Phieu-luong").unwrap();
    let slip_ded = slips
        .rows()
        .find(|r| text(r, 1) == "Khấu trừ khác")
        .expect("slip line");
    assert_eq!(amount(slip_ded, 2), -300_000);
    let warn = pay
        .rows()
        .find(|r| text(r, 2).starts_with("NV01: "))
        .expect("warning row");
    assert!(text(warn, 2).contains("Trừ tạm ứng vượt số dư TK 141"));

    api.ok(
        "PUT",
        &format!("/api/v1/payroll/runs/{id}/lines/{nv1}"),
        Some(json!({ "salary": 30 * M, "taxable_other": 0, "exempt_other": 0, "advance": 0, "include": true, "expected_version": 3 })),
    )
    .await;
    api.ok("POST", &format!("/api/v1/payroll/runs/{id}/post"), None)
        .await;
    let (_, bytes, _, _) = api
        .raw("GET", &format!("/api/v1/payroll/runs/{id}/export"), None)
        .await;
    let mut wb = sheets(&bytes);
    let pay = wb.worksheet_range("Bang-thanh-toan-luong").unwrap();
    let head: String = pay
        .rows()
        .take(6)
        .flat_map(|r| r.iter().map(|d| d.to_string()))
        .collect::<Vec<_>>()
        .join("|");
    assert!(head.contains("đã ghi sổ"), "{head}");
    assert!(pay.rows().all(|r| !text(r, 2).starts_with("NV01: ")));

    let (s, v) = api
        .call("GET", "/api/v1/payroll/runs/9999/export", None)
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND, "{v}");
    let (s, _) = api
        .call("GET", "/api/v1/payroll/runs/abc/export", None)
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let anon = Api {
        app: api.app.clone(),
        token: String::new(),
    };
    let (s, _, _, _) = anon
        .raw("GET", &format!("/api/v1/payroll/runs/{id}/export"), None)
        .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
}
