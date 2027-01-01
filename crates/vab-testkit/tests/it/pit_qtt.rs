use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use time::macros::date;
use tower::ServiceExt;
use vab_api::{AppState, router};
use vab_app::payroll::*;
use vab_reports::qtt05;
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

async fn run(env: &TestEnv, month: &str) -> i64 {
    env.db
        .payroll()
        .create_payroll_run(
            &env.admin,
            &PayrollRunInput {
                month: month.into(),
                note: String::new(),
            },
        )
        .await
        .unwrap()
        .id
}

#[tokio::test]
async fn the_year_is_added_up_from_twelve_posted_sheets_and_settled_for_the_authorised() {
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
        .add_employee(a, &emp("NV02", 20 * M, "", true))
        .await
        .unwrap();
    env.db
        .payroll()
        .add_employee(a, &emp("NV03", 20 * M, "", true))
        .await
        .unwrap();
    env.db
        .payroll()
        .add_employee(a, &emp("NV04", 5 * M, "flat", false))
        .await
        .unwrap();
    env.db
        .payroll()
        .add_employee(a, &emp("NV05", 10 * M, "nonresident", false))
        .await
        .unwrap();
    env.db
        .payroll()
        .add_employee(a, &emp("NV06", 8 * M, "", true))
        .await
        .unwrap();
    let nv7 = env
        .db
        .payroll()
        .add_employee(a, &emp("NV07", 10 * M, "flat", false))
        .await
        .unwrap();
    env.db
        .payroll()
        .add_dependent(
            a,
            nv1.id,
            &DependentInput {
                name: "Nguyễn Thị Con".into(),
                relation: "con".into(),
                tax_code: String::new(),
                birth_date: "2018-03-09".into(),
                id_type: "cccd".into(),
                id_number: "001218000123".into(),
                from_month: "2026-01".into(),
                to_month: None,
            },
        )
        .await
        .unwrap();
    for m in 1..=12 {
        let month = format!("2026-{m:02}");
        let id = run(&env, &month).await;
        if m == 12 {
            env.db
                .payroll()
                .put_payroll_line(
                    a,
                    id,
                    nv1.id,
                    &PayrollLineInput {
                        salary: 30 * M,
                        taxable_other: 60 * M,
                        exempt_other: 0,
                        advance: 0,
                        include: true,
                    },
                )
                .await
                .unwrap();
        }
        env.db.payroll().post_payroll_run(a, id).await.unwrap();
        if m == 1 {
            env.db
                .payroll()
                .update_employee(a, nv7.id, &emp("NV07", 10 * M, "", false))
                .await
                .unwrap();
        }
    }
    let ids: Vec<i64> = {
        let mut v = Vec::new();
        for code in ["NV01", "NV02", "NV06", "NV07"] {
            let list = env.db.payroll().list_employees(a, None).await.unwrap();
            v.push(list.iter().find(|e| e.code == code).unwrap().id);
        }
        v
    };
    let inp = env.db.payroll().payroll_qtt_inputs(a, 2026).await.unwrap();
    assert_eq!(inp.posted_months.len(), 12);
    assert!(inp.draft_months.is_empty() && inp.authorized.is_empty());
    let f = qtt05::build(&inp, &qtt05::Manual::new()).unwrap();
    assert_eq!(
        (f.amount("37"), f.amount("40"), f.amount("45")),
        (Some(0), Some(0), Some(0))
    );
    assert!(
        f.warnings.iter().all(|w| !w.contains("Các tháng chưa có")),
        "{:?}",
        f.warnings
    );

    let set = env
        .db
        .payroll()
        .set_pit_authorization(
            a,
            &PitAuthorizationInput {
                year: 2026,
                employee_ids: ids.clone(),
                authorized: true,
            },
        )
        .await
        .unwrap();
    assert_eq!(set.employee_ids.len(), 4);
    env.db
        .payroll()
        .set_pit_authorization(
            a,
            &PitAuthorizationInput {
                year: 2026,
                employee_ids: ids.clone(),
                authorized: true,
            },
        )
        .await
        .unwrap();
    assert_eq!(
        env.db
            .payroll()
            .pit_authorizations(a, 2026)
            .await
            .unwrap()
            .employee_ids
            .len(),
        4
    );
    assert!(
        env.db
            .payroll()
            .pit_authorizations(a, 2027)
            .await
            .unwrap()
            .employee_ids
            .is_empty()
    );

    let inp = env.db.payroll().payroll_qtt_inputs(a, 2026).await.unwrap();
    let f = qtt05::build(&inp, &qtt05::Manual::new()).unwrap();
    assert_eq!((f.version, f.deadline.as_str()), ("tt89", "2027-03-31"));
    for (code, v) in [
        ("15", 7),
        ("16", 5),
        ("17", 6),
        ("18", 5),
        ("19", 1),
        ("21", 1),
        ("22", 1_296 * M),
        ("23", 1_176 * M),
        ("24", 120 * M),
        ("30", 1_200 * M),
        ("31", 1_080 * M),
        ("32", 120 * M),
        ("33", 46_757_500),
        ("34", 22_757_500),
        ("35", 24 * M),
        ("37", 4),
        ("38", 15_317_500),
        ("40", 7_620_000),
        ("41", 0),
        ("44", 0),
        ("45", 7_697_500),
    ] {
        assert_eq!(f.amount(code), Some(v), "chỉ tiêu [{code}]");
    }
    let r1 = &f.appendix1.rows;
    assert_eq!(
        r1.iter().map(|r| r.code.as_str()).collect::<Vec<_>>(),
        ["NV01", "NV02", "NV03", "NV06", "NV07"]
    );
    let by = |c: &str| r1.iter().find(|r| r.code == c).unwrap();
    let (n1, n2, n3, n6, n7) = (by("NV01"), by("NV02"), by("NV03"), by("NV06"), by("NV07"));
    assert_eq!(
        (
            n1.income,
            n1.insurance,
            n1.deduction,
            n1.taxable,
            n1.withheld
        ),
        (420 * M, 37_800_000, 260_400_000, 121_800_000, 12_877_500)
    );
    assert_eq!(
        (
            n1.tax_due,
            n1.overpaid,
            n1.payable,
            n1.dependents,
            n1.months
        ),
        (6_180_000, 6_697_500, 0, 1, 12)
    );
    assert_eq!(
        (n2.taxable, n2.withheld, n2.tax_due, n2.overpaid, n2.payable),
        (28_800_000, 1_440_000, 1_440_000, 0, 0)
    );
    assert!(!n3.authorized && n3.eligible);
    assert_eq!(
        (n3.taxable, n3.withheld, n3.tax_due),
        (28_800_000, 1_440_000, 0)
    );
    assert_eq!(
        (n6.income, n6.taxable, n6.withheld, n6.tax_due),
        (96 * M, 0, 0, 0)
    );
    assert_eq!(
        (
            n7.income,
            n7.deduction,
            n7.taxable,
            n7.withheld,
            n7.tax_due,
            n7.overpaid,
            n7.months
        ),
        (120 * M, 170_500_000, 0, 1_000_000, 0, 1_000_000, 11)
    );
    let r2 = &f.appendix2.rows;
    assert_eq!(
        r2.iter()
            .map(|r| (r.code.as_str(), r.nonresident, r.income, r.withheld))
            .collect::<Vec<_>>(),
        [
            ("NV04", false, 60 * M, 6_000_000),
            ("NV05", true, 120 * M, 24 * M)
        ]
    );
    let r3 = &f.appendix3.rows;
    assert_eq!(r3.len(), 1);
    assert_eq!(
        (
            r3[0].employee_code.as_str(),
            r3[0].name.as_str(),
            r3[0].from_month.as_str(),
            r3[0].to_month.as_str(),
            r3[0].id_number.as_str()
        ),
        (
            "NV01",
            "Nguyễn Thị Con",
            "01/2026",
            "12/2026",
            "001218000123"
        )
    );
    assert_eq!(f.appendix1.totals["tax_due"], 7_620_000);
    let sum_wh: i64 =
        r1.iter().map(|r| r.withheld).sum::<i64>() + r2.iter().map(|r| r.withheld).sum::<i64>();
    assert_eq!(Some(sum_wh), f.amount("33"));

    env.db
        .payroll()
        .set_pit_authorization(
            a,
            &PitAuthorizationInput {
                year: 2026,
                employee_ids: vec![ids[3]],
                authorized: false,
            },
        )
        .await
        .unwrap();
    let inp = env.db.payroll().payroll_qtt_inputs(a, 2026).await.unwrap();
    let f = qtt05::build(&inp, &qtt05::Manual::new()).unwrap();
    let n7 = f.appendix1.rows.iter().find(|r| r.code == "NV07").unwrap();
    assert_eq!((n7.authorized, n7.income, n7.withheld), (false, 110 * M, 0));
    assert!(
        f.appendix2
            .rows
            .iter()
            .any(|r| r.code == "NV07" && r.income == 10 * M && r.withheld == M)
    );
    assert_eq!((f.amount("37"), f.amount("45")), (Some(3), Some(6_697_500)));
    assert_eq!(f.amount("18"), Some(5));

    let h = vab_reports::export::Header {
        company: "Cty".into(),
        address: String::new(),
        tax_code: String::new(),
        form: "05/QTT-TNCN".into(),
        title: "TỜ KHAI".into(),
        period: "Năm 2026".into(),
    };
    let bytes = vab_reports::export::qtt05_xlsx(&h, &f).unwrap();
    assert_eq!(&bytes[..2], b"PK");
}

#[tokio::test]
async fn missing_and_draft_months_are_reported_and_only_posted_sheets_count() {
    let env = env_with(false).await;
    let a = &env.admin;
    env.db
        .payroll()
        .add_employee(a, &emp("NV01", 20 * M, "", true))
        .await
        .unwrap();
    let r1 = run(&env, "2026-01").await;
    env.db.payroll().post_payroll_run(a, r1).await.unwrap();
    run(&env, "2026-02").await;
    let r3 = run(&env, "2026-03").await;
    env.db.payroll().post_payroll_run(a, r3).await.unwrap();
    let inp = env.db.payroll().payroll_qtt_inputs(a, 2026).await.unwrap();
    assert_eq!(inp.posted_months, ["2026-01", "2026-03"]);
    assert_eq!(inp.draft_months, ["2026-02"]);
    let f = qtt05::build(&inp, &qtt05::Manual::new()).unwrap();
    assert_eq!(f.amount("34"), Some(240_000));
    assert_eq!(f.appendix1.rows[0].months, 2);
    let w = f.warnings.join("\n");
    assert!(w.contains("nháp") && w.contains("02/2026"), "{w}");
    assert!(
        w.contains("Các tháng chưa có bảng lương đã ghi sổ") && w.contains("12/2026"),
        "{w}"
    );
    let f = qtt05::build(
        &env.db.payroll().payroll_qtt_inputs(a, 2027).await.unwrap(),
        &qtt05::Manual::new(),
    )
    .unwrap();
    assert!(
        f.warnings
            .iter()
            .any(|w| w.contains("chưa có bảng lương nào"))
    );
    assert!(env.db.payroll().payroll_qtt_inputs(a, 1999).await.is_err());
}

#[tokio::test]
async fn identity_fields_are_validated_and_authorisation_is_guarded() {
    let env = env_with(false).await;
    let a = &env.admin;
    let mut e = emp("NV01", 20 * M, "", true);
    e.id_number = "001 090 000 1".into();
    assert!(env.db.payroll().add_employee(a, &e).await.is_err());
    e.id_number = "0010900001234567890123456789012".into();
    assert!(env.db.payroll().add_employee(a, &e).await.is_err());
    e.id_number = " 001090000123 ".into();
    let v = env.db.payroll().add_employee(a, &e).await.unwrap();
    assert_eq!(v.id_number, "001090000123");
    e.id_number = "B1234567".into();
    assert_eq!(
        env.db
            .payroll()
            .update_employee(a, v.id, &e)
            .await
            .unwrap()
            .id_number,
        "B1234567"
    );
    let dep = |birth: &str, kind: &str, num: &str| DependentInput {
        name: "Con".into(),
        relation: "con".into(),
        tax_code: String::new(),
        birth_date: birth.into(),
        id_type: kind.into(),
        id_number: num.into(),
        from_month: "2026-01".into(),
        to_month: None,
    };
    assert!(
        env.db
            .payroll()
            .add_dependent(a, v.id, &dep("09/03/2018", "cccd", ""))
            .await
            .is_err()
    );
    assert!(
        env.db
            .payroll()
            .add_dependent(a, v.id, &dep("2018-03-09", "the-xanh", ""))
            .await
            .is_err()
    );
    assert!(
        env.db
            .payroll()
            .add_dependent(a, v.id, &dep("2018-03-09", "cccd", "ab#12"))
            .await
            .is_err()
    );
    let d = env
        .db
        .payroll()
        .add_dependent(a, v.id, &dep("2018-03-09", "birth_cert", "KS-123/2018"))
        .await
        .unwrap();
    let got = &d.dependents[0];
    assert_eq!(
        (
            got.birth_date.as_str(),
            got.id_type.as_str(),
            got.id_number.as_str()
        ),
        ("2018-03-09", "birth_cert", "KS-123/2018")
    );
    let set = |ids: Vec<i64>, year: i32, on: bool| PitAuthorizationInput {
        year,
        employee_ids: ids,
        authorized: on,
    };
    assert!(
        env.db
            .payroll()
            .set_pit_authorization(a, &set(vec![], 2026, true))
            .await
            .is_err()
    );
    assert!(
        env.db
            .payroll()
            .set_pit_authorization(a, &set(vec![9999], 2026, true))
            .await
            .is_err()
    );
    assert!(
        env.db
            .payroll()
            .set_pit_authorization(a, &set(vec![v.id], 1999, true))
            .await
            .is_err()
    );
    assert!(
        env.db
            .payroll()
            .set_pit_authorization(a, &set(vec![v.id, 9999], 2026, true))
            .await
            .is_err()
    );
    assert!(
        env.db
            .payroll()
            .pit_authorizations(a, 2026)
            .await
            .unwrap()
            .employee_ids
            .is_empty()
    );
    env.db
        .payroll()
        .set_pit_authorization(a, &set(vec![v.id], 2026, true))
        .await
        .unwrap();
    assert_eq!(
        env.db
            .payroll()
            .pit_authorizations(a, 2026)
            .await
            .unwrap()
            .employee_ids,
        [v.id]
    );
    env.db
        .payroll()
        .set_pit_authorization(a, &set(vec![v.id], 2026, false))
        .await
        .unwrap();
    assert!(
        env.db
            .payroll()
            .pit_authorizations(a, 2026)
            .await
            .unwrap()
            .employee_ids
            .is_empty()
    );
    let viewer = env.user("xem", &["XEM"], false).await;
    for code in [
        env.db
            .payroll()
            .pit_authorizations(&viewer, 2026)
            .await
            .map(|_| ())
            .expect_err("no right")
            .code,
        env.db
            .payroll()
            .set_pit_authorization(&viewer, &set(vec![v.id], 2026, true))
            .await
            .map(|_| ())
            .expect_err("no right")
            .code,
        env.db
            .payroll()
            .payroll_qtt_inputs(&viewer, 2026)
            .await
            .map(|_| ())
            .expect_err("no right")
            .code,
    ] {
        assert_eq!(code, "forbidden");
    }
    let log = env.db.catalog_ops().list_audit(a, 200).await.unwrap();
    let acts: Vec<&str> = log.iter().map(|l| l.kind.as_str()).collect();
    assert!(
        acts.contains(&"pit_authorized") && acts.contains(&"pit_unauthorized"),
        "{acts:?}"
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
    let dir = temp_dir("pitqtt");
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
async fn the_return_is_authorised_built_exported_saved_and_filed_through_the_api() {
    let api = api_setup().await;
    let emp = api
        .ok(
            "POST",
            "/api/v1/payroll/employees",
            Some(json!({
                "code": "NV01", "name": "Nhân viên 1", "tax_code": "080000000001", "id_number": "001090000999",
                "group": "admin", "pit_mode": "", "insured": true, "unemployment": true, "union_member": false,
                "base_salary": 20 * M, "insurance_salary": 20 * M, "start_date": "2026-01-05", "note": ""
            })),
        )
        .await;
    assert_eq!(emp["id_number"], "001090000999");
    let eid = emp["id"].as_i64().unwrap();
    api.ok(
        "POST",
        &format!("/api/v1/payroll/employees/{eid}/dependents"),
        Some(json!({
            "name": "Con", "relation": "con", "birth_date": "2019-01-02", "id_type": "birth_cert",
            "id_number": "KS1", "from_month": "2026-02"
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
            api.ok(
                "POST",
                &format!("/api/v1/payroll/runs/{id}/post"),
                Some(json!({ "acknowledge_warnings": true })),
            )
            .await;
        }
    };
    post_month("2026-01").await;
    post_month("2026-02").await;
    let cell = |f: &Value, code: &str| -> Option<i64> {
        f["rows"].as_array().unwrap().iter().find_map(|r| {
            (r["cell"]["code"] == code)
                .then(|| r["cell"]["amount"].as_i64())
                .flatten()
        })
    };

    let f = api
        .ok("GET", "/api/v1/payroll/pit-qtt?year=2026&m20=2", None)
        .await;
    assert_eq!(f["version"], "tt89");
    assert_eq!(
        (
            cell(&f, "15"),
            cell(&f, "16"),
            cell(&f, "21"),
            cell(&f, "34"),
            cell(&f, "20"),
            cell(&f, "37")
        ),
        (Some(1), Some(1), Some(1), Some(120_000), Some(2), Some(0))
    );
    assert_eq!(f["appendix1"]["rows"].as_array().unwrap().len(), 1);
    assert_eq!(f["appendix1"]["rows"][0]["authorized"], false);
    assert_eq!(f["appendix1"]["rows"][0]["id_number"], "001090000999");
    assert_eq!(f["appendix3"]["rows"][0]["from_month"], "02/2026");
    assert!(
        f["warnings"]
            .to_string()
            .contains("chưa có bảng lương đã ghi sổ")
    );
    assert_eq!(f["appendix1"]["columns"][0]["key"], "stt");

    let v = api
        .ok(
            "PUT",
            "/api/v1/payroll/pit-authorizations",
            Some(json!({ "year": 2026, "employee_ids": [eid], "authorized": true })),
        )
        .await;
    assert_eq!(v["employee_ids"], json!([eid]));
    let g = api
        .ok("GET", "/api/v1/payroll/pit-authorizations?year=2026", None)
        .await;
    assert_eq!(g["employee_ids"], json!([eid]));
    for (m, p, b) in [
        (
            "PUT",
            "/api/v1/payroll/pit-authorizations",
            Some(json!({ "year": 2026, "employee_ids": [], "authorized": true })),
        ),
        (
            "PUT",
            "/api/v1/payroll/pit-authorizations",
            Some(json!({ "year": 2026, "employee_ids": [99999], "authorized": true })),
        ),
        ("GET", "/api/v1/payroll/pit-authorizations", None),
        ("GET", "/api/v1/payroll/pit-qtt", None),
        ("GET", "/api/v1/payroll/pit-qtt?year=1999", None),
        ("GET", "/api/v1/payroll/pit-qtt?year=2026&m20=-3", None),
    ] {
        let (s, _) = api.call(m, p, b).await;
        assert!(
            s == StatusCode::BAD_REQUEST || s == StatusCode::NOT_FOUND,
            "{m} {p}: {s}"
        );
    }

    let f = api
        .ok("GET", "/api/v1/payroll/pit-qtt?year=2026", None)
        .await;
    assert_eq!(
        (
            cell(&f, "37"),
            cell(&f, "38"),
            cell(&f, "40"),
            cell(&f, "44"),
            cell(&f, "45")
        ),
        (Some(1), Some(120_000), Some(0), Some(0), Some(120_000))
    );
    assert_eq!(f["appendix1"]["rows"][0]["overpaid"], 120_000);

    let (s, bytes, ct) = api
        .raw(
            "GET",
            "/api/v1/reports/export/qtt05?from=2026-01-01&to=2026-12-31",
            None,
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    assert!(ct.contains("spreadsheetml"), "{ct}");
    assert_eq!(&bytes[..2], b"PK");

    let (s, v) = api
        .call(
            "POST",
            "/api/v1/tax-returns",
            Some(json!({ "kind": "qtt05", "from": "2026-01-01", "to": "2026-06-30", "manual": {}, "note": "" })),
        )
        .await;
    assert_eq!(
        (s, v["code"].as_str()),
        (StatusCode::BAD_REQUEST, Some("invalid_input"))
    );

    let draft = api
        .ok(
            "POST",
            "/api/v1/tax-returns",
            Some(
                json!({ "kind": "qtt05", "from": "2026-01-01", "to": "2026-12-31",
                "manual": { "20": 2, "ZZ": 5 }, "note": "Quyết toán 2026" }),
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
            Some("qtt05"),
            Some("Năm 2026"),
            Some(120_000),
            Some("draft")
        )
    );
    assert!(draft["headline_label"].as_str().unwrap().contains("[45]"));
    assert_eq!(draft["manual"], json!({ "20": 2 }));
    let d = api
        .ok("GET", &format!("/api/v1/tax-returns/{id}"), None)
        .await;
    assert!(d["changes"].as_array().unwrap().is_empty());

    post_month("2026-03").await;
    let d = api
        .ok("GET", &format!("/api/v1/tax-returns/{id}"), None)
        .await;
    let changed: Vec<&str> = d["changes"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|c| c["code"].as_str())
        .collect();
    assert!(
        changed.contains(&"22")
            && changed.contains(&"31")
            && !changed.contains(&"15")
            && !changed.contains(&"34"),
        "{changed:?}"
    );

    let filed = api
        .ok(
            "POST",
            &format!("/api/v1/tax-returns/{id}/file"),
            Some(json!({ "filed_date": "2027-03-20", "filed_ref": "KQ-2026-001" })),
        )
        .await;
    assert_eq!(filed["status"], "filed");
}
