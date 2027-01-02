use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use time::macros::date;
use tower::ServiceExt;
use vab_api::{AppState, router};
use vab_app::payroll::*;
use vab_reports::kk05;
use vab_testkit::*;

const M: i64 = 1_000_000;

fn emp(code: &str, salary: i64, mode: &str, insured: bool) -> EmployeeInput {
    EmployeeInput {
        code: code.into(),
        name: format!("Nhân viên {code}"),
        tax_code: format!("08000000{:0>4}", code.trim_start_matches("NV")),
        id_number: String::new(),
        bhxh_no: String::new(),
        group: "admin".into(),
        pit_mode: mode.into(),
        insured,
        unemployment: insured,
        union_member: false,
        base_salary: salary,
        insurance_salary: if insured { salary } else { 0 },
        start_date: date!(2026 - 01 - 05),
        end_date: None,
        note: String::new(),
    }
}

async fn run(env: &TestEnv, month: &str, post: bool) -> i64 {
    let r = env
        .db
        .payroll()
        .create_payroll_run(
            &env.admin,
            &PayrollRunInput {
                month: month.into(),
                note: String::new(),
            },
        )
        .await
        .unwrap();
    if post {
        env.db
            .payroll()
            .post_payroll_run(&env.admin, r.id)
            .await
            .unwrap();
    }
    r.id
}

#[tokio::test]
async fn quarter_three_uses_the_new_form_and_adds_up_the_posted_sheets() {
    let env = env_with(false).await;
    let a = &env.admin;
    let nv1 = env
        .db
        .payroll()
        .add_employee(a, &emp("NV01", 30 * M, "", true))
        .await
        .unwrap();
    env.db
        .payroll()
        .add_employee(a, &emp("NV02", 5 * M, "flat", false))
        .await
        .unwrap();
    env.db
        .payroll()
        .add_employee(a, &emp("NV03", 10 * M, "nonresident", false))
        .await
        .unwrap();
    env.db
        .payroll()
        .add_employee(a, &emp("NV04", 8 * M, "", true))
        .await
        .unwrap();
    for (i, m) in ["2026-07", "2026-08", "2026-09"].iter().enumerate() {
        let id = run(&env, m, false).await;
        if i == 1 {
            env.db
                .payroll()
                .put_payroll_line(
                    a,
                    id,
                    nv1.id,
                    &PayrollLineInput {
                        salary: 30 * M,
                        taxable_other: 0,
                        exempt_other: M,
                        advance: 0,
                        include: true,
                    },
                )
                .await
                .unwrap();
        }
        env.db.payroll().post_payroll_run(a, id).await.unwrap();
    }
    let (from, to) = (date!(2026 - 07 - 01), date!(2026 - 09 - 30));
    let inp = env
        .db
        .payroll()
        .payroll_pit_return_inputs(a, from, to)
        .await
        .unwrap();
    assert_eq!(inp.runs.len(), 3);
    let f = kk05::build(&inp, from, to, &kk05::Manual::new()).unwrap();
    assert_eq!(
        (f.version, f.period_label.as_str(), f.deadline.as_str()),
        ("tt89", "Quý 3/2026", "2026-10-31")
    );
    for (code, v) in [
        ("15", 4),
        ("16", 2),
        ("17", 3),
        ("18", 2),
        ("19", 1),
        ("21", 130 * M),
        ("22", 30 * M),
        ("20", 160 * M),
        ("23", 0),
        ("24", M),
        ("28", M),
        ("30", 106 * M),
        ("31", 30 * M),
        ("29", 136 * M),
        ("33", 49_050_000),
        ("34", 30 * M),
        ("32", 79_050_000),
        ("35", 9_405_000),
        ("36", 0),
    ] {
        assert_eq!(f.amount(code), Some(v), "chỉ tiêu [{code}]");
    }
    assert!(
        f.warnings.iter().all(|w| !w.contains("nháp")),
        "{:?}",
        f.warnings
    );
    assert_eq!(f.people.len(), 4);
    let nv4 = f.people.iter().find(|p| p.code == "NV04").unwrap();
    assert!((nv4.in_scope, nv4.withheld, nv4.income) == (false, 0, 24 * M));
    assert_eq!(f.people.iter().map(|p| p.withheld).sum::<i64>(), 9_405_000);
    let mut m = kk05::Manual::new();
    m.insert("26".into(), 600_000);
    m.insert("36".into(), 250_000);
    let f = kk05::build(&inp, from, to, &m).unwrap();
    assert_eq!(
        (
            f.amount("26"),
            f.amount("28"),
            f.amount("24"),
            f.amount("36")
        ),
        (Some(600_000), Some(400_000), Some(M), Some(250_000))
    );
    let h = vab_reports::export::Header {
        company: "Cty".into(),
        address: String::new(),
        tax_code: String::new(),
        form: "05/KK-TNCN".into(),
        title: "TỜ KHAI".into(),
        period: "Quý 3/2026".into(),
    };
    let bytes = vab_reports::export::kk05_xlsx(&h, &f).unwrap();
    assert_eq!(&bytes[..2], b"PK");
}

#[tokio::test]
async fn earlier_periods_use_the_old_form_and_warn_about_missing_sheets() {
    let env = env_with(false).await;
    let a = &env.admin;
    env.db
        .payroll()
        .add_employee(a, &emp("NV01", 30 * M, "", true))
        .await
        .unwrap();
    env.db
        .payroll()
        .add_employee(a, &emp("NV03", 10 * M, "nonresident", false))
        .await
        .unwrap();
    run(&env, "2026-05", true).await;
    run(&env, "2026-06", false).await;

    let (from, to) = (date!(2026 - 05 - 01), date!(2026 - 05 - 31));
    let inp = env
        .db
        .payroll()
        .payroll_pit_return_inputs(a, from, to)
        .await
        .unwrap();
    let f = kk05::build(&inp, from, to, &kk05::Manual::new()).unwrap();
    assert_eq!(
        (f.version, f.period_label.as_str(), f.deadline.as_str()),
        ("tt80", "Tháng 05/2026", "2026-06-20")
    );
    for (code, v) in [
        ("16", 2),
        ("17", 1),
        ("18", 2),
        ("19", 1),
        ("20", 1),
        ("21", 40 * M),
        ("22", 30 * M),
        ("23", 10 * M),
        ("26", 40 * M),
        ("29", 2_635_000),
        ("30", 635_000),
        ("31", 2_000_000),
        ("32", 0),
    ] {
        assert_eq!(f.amount(code), Some(v), "chỉ tiêu [{code}]");
    }

    let (from, to) = (date!(2026 - 04 - 01), date!(2026 - 06 - 30));
    let inp = env
        .db
        .payroll()
        .payroll_pit_return_inputs(a, from, to)
        .await
        .unwrap();
    let f = kk05::build(&inp, from, to, &kk05::Manual::new()).unwrap();
    assert_eq!(f.amount("29"), Some(2_635_000));
    assert!(
        f.warnings
            .iter()
            .any(|w| w.contains("2026-04") && w.contains("chưa có"))
    );
    assert!(
        f.warnings
            .iter()
            .any(|w| w.contains("2026-06") && w.contains("nháp"))
    );

    assert!(kk05::period_of(date!(2026 - 07 - 01), date!(2026 - 07 - 31)).is_err());
    assert!(kk05::period_of(date!(2026 - 02 - 01), date!(2026 - 04 - 30)).is_err());
    assert!(
        env.db
            .payroll()
            .payroll_pit_return_inputs(a, date!(2026 - 06 - 30), date!(2026 - 05 - 01))
            .await
            .is_err()
    );

    let viewer = env.user("xem", &["XEM"], false).await;
    let err = env
        .db
        .payroll()
        .payroll_pit_return_inputs(&viewer, from, to)
        .await
        .expect_err("no right");
    assert_eq!(err.code, "forbidden");
    let ktth = env.user("ktth", &["KTTH"], true).await;
    assert!(
        env.db
            .payroll()
            .payroll_pit_return_inputs(&ktth, from, to)
            .await
            .is_ok()
    );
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
        let mut b = Request::builder()
            .method(method)
            .uri(path)
            .header("authorization", format!("Bearer {}", self.token));
        let req = match body {
            Some(v) => b
                .header("content-type", "application/json")
                .body(Body::from(v.to_string()))
                .unwrap(),
            None => {
                b = b.header("x-none", "1");
                b.body(Body::empty()).unwrap()
            }
        };
        let resp = self.app.clone().oneshot(req).await.unwrap();
        let status = resp.status();
        let ct = resp
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_owned();
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        (status, bytes.to_vec(), ct)
    }

    async fn call(&self, method: &str, path: &str, body: Option<Value>) -> (StatusCode, Value) {
        let (s, bytes, _) = self.raw(method, path, body).await;
        (s, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
    }

    async fn ok(&self, method: &str, path: &str, body: Option<Value>) -> Value {
        let (s, v) = self.call(method, path, body).await;
        assert_eq!(s, StatusCode::OK, "{method} {path}: {v}");
        v
    }
}

async fn api_setup() -> Api {
    let dir = temp_dir("pitreturn");
    let mut api = Api {
        app: router(AppState::new(&dir)),
        token: String::new(),
    };
    let anon = api
        .call(
            "POST",
            "/api/v1/setup/data-files",
            Some(json!({
                "code": "acme", "company_name": "Công ty ACME", "tax_code": "0101234567", "address": "Hà Nội",
                "books_start_date": "2026-01-01", "admin_username": "admin", "admin_password": "matkhau-123"
            })),
        )
        .await;
    assert_eq!(anon.0, StatusCode::OK, "{}", anon.1);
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

#[tokio::test]
async fn the_return_is_built_exported_saved_and_filed_through_the_api() {
    let api = api_setup().await;
    api.ok(
        "POST",
        "/api/v1/payroll/employees",
        Some(json!({
            "code": "NV01", "name": "Nhân viên 1", "tax_code": "080000000001", "group": "admin", "pit_mode": "",
            "insured": true, "unemployment": true, "union_member": false, "base_salary": 30 * M,
            "insurance_salary": 30 * M, "start_date": "2026-01-05", "note": ""
        })),
    )
    .await;
    let post_month = |month: &'static str| {
        let api = &api;
        async move {
            let r = api
                .ok(
                    "POST",
                    "/api/v1/payroll/runs",
                    Some(json!({ "month": month, "note": "" })),
                )
                .await;
            let id = r["id"].as_i64().unwrap();
            api.ok("POST", &format!("/api/v1/payroll/runs/{id}/post"), None)
                .await;
        }
    };
    post_month("2026-07").await;
    post_month("2026-08").await;

    let q = "from=2026-07-01&to=2026-09-30";
    let f = api
        .ok(
            "GET",
            &format!("/api/v1/payroll/pit-return?{q}&m36=100000"),
            None,
        )
        .await;
    assert_eq!(f["version"], "tt89");
    let cell = |f: &Value, code: &str| -> Option<i64> {
        f["rows"].as_array().unwrap().iter().find_map(|r| {
            (r["cell"]["code"] == code)
                .then(|| r["cell"]["amount"].as_i64())
                .flatten()
        })
    };
    assert_eq!(
        (cell(&f, "15"), cell(&f, "35"), cell(&f, "36")),
        (Some(1), Some(1_270_000), Some(100_000))
    );
    assert!(f["warnings"].to_string().contains("2026-09"));

    let (s, v) = api
        .call(
            "GET",
            "/api/v1/payroll/pit-return?from=2026-08-01&to=2026-08-31",
            None,
        )
        .await;
    assert_eq!(
        (s, v["code"].as_str()),
        (StatusCode::BAD_REQUEST, Some("invalid_input"))
    );

    let (s, bytes, ct) = api
        .raw("GET", &format!("/api/v1/reports/export/kk05?{q}"), None)
        .await;
    assert_eq!(s, StatusCode::OK);
    assert!(ct.contains("spreadsheetml"), "{ct}");
    assert_eq!(&bytes[..2], b"PK");

    let draft = api
        .ok(
            "POST",
            "/api/v1/tax-returns",
            Some(
                json!({ "kind": "kk05", "from": "2026-07-01", "to": "2026-09-30",
                "manual": { "36": 100_000, "ZZ": 5 }, "note": "Quý 3" }),
            ),
        )
        .await;
    let id = draft["id"].as_i64().unwrap();
    assert_eq!(
        (
            draft["kind"].as_str(),
            draft["label"].as_str(),
            draft["headline_amount"].as_i64(),
            draft["status"].as_str()
        ),
        (
            Some("kk05"),
            Some("Quý 3/2026"),
            Some(1_270_000),
            Some("draft")
        )
    );
    assert_eq!(draft["manual"], json!({ "36": 100_000 }));
    assert!(draft["headline_label"].as_str().unwrap().contains("[35]"));
    let d = api
        .ok("GET", &format!("/api/v1/tax-returns/{id}"), None)
        .await;
    assert!(d["changes"].as_array().unwrap().is_empty());

    post_month("2026-09").await;
    let d = api
        .ok("GET", &format!("/api/v1/tax-returns/{id}"), None)
        .await;
    let c = d["changes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["code"] == "35")
        .expect("[35] lệch");
    assert_eq!(
        (c["saved"].as_i64(), c["current"].as_i64()),
        (Some(1_270_000), Some(1_905_000))
    );

    let filed = api
        .ok(
            "POST",
            &format!("/api/v1/tax-returns/{id}/file"),
            Some(json!({ "filed_date": "2026-10-28", "filed_ref": "ETAX-05" })),
        )
        .await;
    assert_eq!(
        (filed["status"].as_str(), filed["headline_amount"].as_i64()),
        (Some("filed"), Some(1_905_000))
    );

    for (from, to) in [("2026-08-01", "2026-08-31"), ("2026-07-01", "2026-12-31")] {
        let (s, _) = api
            .call(
                "POST",
                "/api/v1/tax-returns",
                Some(json!({ "kind": "kk05", "from": from, "to": to, "manual": {} })),
            )
            .await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{from}..{to}");
    }
}
