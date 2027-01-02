use crate::common::Api;
use axum::http::StatusCode;
use serde_json::{Value, json};

mod insurance;

const M: i64 = 1_000_000;
const PASS: &str = "matkhau-456";

async fn employee(api: &Api, code: &str, more: Value) -> i64 {
    let mut body = json!({
        "code": code, "name": format!("Người {code}"), "group": "admin", "base_salary": 30 * M,
        "insurance_salary": 5_310_000, "insured": true, "unemployment": true, "start_date": "2026-01-01",
        "tax_code": "8000000001"
    });
    for (k, v) in more.as_object().unwrap() {
        body[k] = v.clone();
    }
    api.ok("POST", "/api/v1/payroll/employees", Some(body))
        .await["id"]
        .as_i64()
        .unwrap()
}

async fn sheet(api: &Api, month: &str) -> Value {
    api.ok(
        "POST",
        "/api/v1/payroll/runs",
        Some(json!({ "month": month })),
    )
    .await
}

async fn post_sheet(api: &Api, run: &Value) -> Value {
    api.ok(
        "POST",
        &format!("/api/v1/payroll/runs/{}/post", run["id"]),
        Some(json!({ "acknowledge_warnings": true })),
    )
    .await
}

fn line<'a>(run: &'a Value, code: &str) -> &'a Value {
    run["lines"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["code"] == code)
        .unwrap_or_else(|| panic!("không có dòng {code}: {run}"))
}

fn flags(v: &Value) -> Vec<&str> {
    v["warnings"]
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default()
}

fn says(v: &Value, words: &[&str]) -> bool {
    flags(v).iter().any(|t| words.iter().all(|w| t.contains(w)))
}

fn cell(form: &Value, code: &str) -> i64 {
    form["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["cell"]["code"] == code)
        .and_then(|r| r["cell"]["amount"].as_i64())
        .unwrap()
}

async fn authorise(api: &Api, ids: &[i64]) {
    api.ok(
        "PUT",
        "/api/v1/payroll/pit-authorizations",
        Some(json!({ "year": 2026, "employee_ids": ids, "authorized": true })),
    )
    .await;
}

async fn qtt(api: &Api) -> Value {
    api.ok("GET", "/api/v1/payroll/pit-qtt?year=2026", None)
        .await
}

async fn as_user(api: &Api, name: &str, role: &str, grants: Value) -> Api {
    api.ok(
        "PUT",
        &format!("/api/v1/roles/{role}"),
        Some(json!({ "grants": grants })),
    )
    .await;
    api.ok(
        "POST",
        "/api/v1/users",
        Some(json!({ "username": name, "password": PASS, "role_codes": [role], "self_posting": true })),
    )
    .await;
    let mut other = Api {
        app: api.app.clone(),
        token: String::new(),
    };
    other.login(name, PASS).await;
    other
}

async fn balance_141(api: &Api, date: &str) -> Value {
    api.ok(
        "GET",
        &format!("/api/v1/payroll/advances?date={date}"),
        None,
    )
    .await
}

async fn advance(api: &Api, path: &str, id: i64, date: &str, amount: i64) -> (StatusCode, Value) {
    api.json(
        "POST",
        path,
        Some(json!({ "employee_id": id, "date": date, "amount": amount, "account": "111" })),
    )
    .await
}

const GIVE: &str = "/api/v1/payroll/advances";
const REFUND: &str = "/api/v1/payroll/advances/refund";

#[tokio::test]
async fn pay_002_the_months_of_personal_deduction_are_confirmed_by_the_preparer() {
    let api = Api::setup("pgv09-002a").await;
    let id = employee(&api, "NV1", json!({ "base_salary": 100 * M })).await;
    for month in ["2026-01", "2026-02", "2026-03"] {
        let run = sheet(&api, month).await;
        post_sheet(&api, &run).await;
    }
    authorise(&api, &[id]).await;

    let form = qtt(&api).await;
    let row = &form["appendix1"]["rows"][0];
    assert_eq!(
        (&row["own_months"], &row["confirmed"]),
        (&json!(3), &json!(false))
    );
    assert!(
        says(&form, &["chưa xác nhận", "NV1"]),
        "{}",
        form["warnings"]
    );
    let tax_before = row["tax_due"].as_i64().unwrap();

    let months = api
        .ok("GET", "/api/v1/payroll/pit-months?year=2026", None)
        .await;
    let one = &months["rows"][0];
    assert_eq!(
        (
            &one["authorized"],
            &one["paid_months"],
            &one["deducted_months"]
        ),
        (&json!(true), &json!(3), &json!(3))
    );
    assert_eq!(flags(one), ["unconfirmed"]);

    let body = |here: Value, elsewhere: i64| {
        Some(
            json!({ "year": 2026, "employee_id": id, "confirmed_months": here, "months_elsewhere": elsewhere }),
        )
    };
    let v = api
        .ok("PUT", "/api/v1/payroll/pit-months", body(json!(12), 0))
        .await;
    assert_eq!(v["rows"][0]["confirmed_by"], "admin");
    assert!(flags(&v["rows"][0]).is_empty());
    let form = qtt(&api).await;
    let row = &form["appendix1"]["rows"][0];
    let year = api
        .ok("GET", "/api/v1/payroll/pit-settlement?year=2026", None)
        .await;
    let settled = &year["rows"][0];
    for r in [row, settled] {
        assert_eq!(
            (&r["own_months"], &r["confirmed"]),
            (&json!(12), &json!(true)),
            "{r}"
        );
        assert_eq!(r["deduction"], 12 * 15_500_000);
    }
    assert_eq!(row["tax_due"], settled["tax_due"]);
    assert_eq!(cell(&form, "40"), settled["tax_due"].as_i64().unwrap());
    assert!(row["tax_due"].as_i64().unwrap() < tax_before);
    assert!(!says(&form, &["chưa xác nhận"]));

    let v = api
        .ok("PUT", "/api/v1/payroll/pit-months", body(json!(12), 5))
        .await;
    assert_eq!(flags(&v["rows"][0]), ["over_12"]);
    assert!(says(&qtt(&api).await, &["trừ trùng", "NV1"]));
    let (s, e) = api
        .json("PUT", "/api/v1/payroll/pit-months", body(json!(13), 0))
        .await;
    assert_eq!(
        (s, &e["code"]),
        (StatusCode::BAD_REQUEST, &json!("invalid_input"))
    );

    api.ok("PUT", "/api/v1/payroll/pit-months", body(Value::Null, 0))
        .await;
    assert_eq!(
        qtt(&api).await["appendix1"]["rows"][0]["tax_due"],
        tax_before
    );
    let runs = api.ok("GET", "/api/v1/payroll/runs", None).await;
    let run = api
        .ok(
            "GET",
            &format!("/api/v1/payroll/runs/{}", runs[0]["id"]),
            None,
        )
        .await;
    assert_eq!(line(&run, "NV1")["deduction"], 15_500_000);
}

#[tokio::test]
async fn pay_002_no_personal_deduction_from_the_month_registered_elsewhere() {
    let api = Api::setup("pgv09-002b").await;
    let id = employee(&api, "NV1", json!({ "deduct_elsewhere_from": "2026-03" })).await;
    api.ok(
        "POST",
        &format!("/api/v1/payroll/employees/{id}/dependents"),
        Some(json!({ "name": "Con Một", "relation": "con", "from_month": "2026-01" })),
    )
    .await;
    let feb = sheet(&api, "2026-02").await;
    let mar = sheet(&api, "2026-03").await;
    assert_eq!(line(&feb, "NV1")["deduction"], 15_500_000 + 6_200_000);
    assert_eq!(line(&mar, "NV1")["deduction"], 6_200_000);
    let detail = api
        .ok("GET", &format!("/api/v1/payroll/employees/{id}"), None)
        .await;
    assert_eq!(detail["employee"]["deduct_elsewhere_from"], "2026-03");
    post_sheet(&api, &feb).await;
    post_sheet(&api, &mar).await;
    let v = api
        .ok("GET", "/api/v1/payroll/pit-months?year=2026", None)
        .await;
    assert_eq!(
        (
            &v["rows"][0]["paid_months"],
            &v["rows"][0]["deducted_months"]
        ),
        (&json!(2), &json!(1))
    );
}

#[tokio::test]
async fn pay_003_attendance_clerks_do_not_see_the_pay() {
    let api = Api::setup("pgv09-003").await;
    let id = employee(&api, "NV1", json!({})).await;
    let days = |worked: &str, extra: i64| {
        Some(
            json!({ "month": "2026-11", "employee_id": id, "std_days": "26", "worked_days": worked, "extra_taxable": extra }),
        )
    };
    let seen = api
        .ok("PUT", "/api/v1/payroll/attendance", days("26", 700_000))
        .await;
    assert_eq!(seen["salary"], 30 * M);
    let clerk = as_user(
        &api,
        "chamcong",
        "KTTH",
        json!([{ "function": "attendance", "actions": 7 }, { "function": "payroll", "actions": 0 }]),
    )
    .await;
    let list = clerk
        .ok("GET", "/api/v1/payroll/attendance?month=2026-11", None)
        .await;
    assert_eq!(list[0]["worked_days"], "26");
    let saved = clerk
        .ok("PUT", "/api/v1/payroll/attendance", days("25", 0))
        .await;
    for v in [&list[0], &saved] {
        for money in [
            "base_salary",
            "salary",
            "hourly",
            "ot_taxable",
            "ot_exempt",
            "extra_taxable",
            "extra_exempt",
        ] {
            assert!(v.get(money).is_none(), "{money}: {v}");
        }
    }
    let (s, e) = clerk
        .json("PUT", "/api/v1/payroll/attendance", days("25", 900_000))
        .await;
    assert_eq!(
        (s, &e["code"]),
        (StatusCode::FORBIDDEN, &json!("payroll_restricted"))
    );
    let list = api
        .ok("GET", "/api/v1/payroll/attendance?month=2026-11", None)
        .await;
    assert_eq!(
        (&list[0]["worked_days"], &list[0]["extra_taxable"]),
        (&json!("25"), &json!(700_000))
    );
}

#[tokio::test]
async fn pay_005_a_dependent_is_not_deducted_twice() {
    let api = Api::setup("pgv09-005").await;
    let a = employee(&api, "NV1", json!({})).await;
    let b = employee(&api, "NV2", json!({ "tax_code": "8000000002" })).await;
    let add = |id: i64, body: Value| {
        let api = &api;
        async move {
            api.json(
                "POST",
                &format!("/api/v1/payroll/employees/{id}/dependents"),
                Some(body),
            )
            .await
        }
    };
    let child = json!({ "name": "Nguyễn Bé", "relation": "con", "tax_code": "8000000009", "from_month": "2026-01", "to_month": "2026-06" });
    assert_eq!(add(a, child.clone()).await.0, StatusCode::OK);
    let (s, e) = add(a, child.clone()).await;
    assert_eq!(
        (s, &e["code"]),
        (StatusCode::CONFLICT, &json!("object_exists"))
    );
    let mut other = child.clone();
    other["name"] = json!("Bé");
    other["from_month"] = json!("2026-06");
    other["to_month"] = Value::Null;
    let (s, e) = add(b, other.clone()).await;
    assert_eq!(s, StatusCode::CONFLICT, "{e}");
    assert!(e["message_vi"].as_str().unwrap().contains("NV1"), "{e}");
    other["from_month"] = json!("2026-07");
    let (s, e) = add(b, other).await;
    assert_eq!(s, StatusCode::OK, "{e}");
}

#[tokio::test]
async fn pay_006_a_backdated_refund_leaves_enough_for_later_deductions() {
    let api = Api::setup("pgv09-006").await;
    let id = employee(&api, "NV1", json!({})).await;
    assert_eq!(
        advance(&api, GIVE, id, "2026-05-10", 5 * M).await.0,
        StatusCode::OK
    );
    let run = sheet(&api, "2026-06").await;
    api.ok(
        "PUT",
        &format!("/api/v1/payroll/runs/{}/lines/{id}", run["id"]),
        Some(json!({ "salary": 30 * M, "advance": 4 * M })),
    )
    .await;
    post_sheet(&api, &run).await;
    let (s, e) = advance(&api, REFUND, id, "2026-06-20", 5 * M).await;
    assert_eq!(
        (s, &e["code"]),
        (StatusCode::CONFLICT, &json!("advance_over_balance"))
    );
    assert_eq!(
        advance(&api, REFUND, id, "2026-06-20", M).await.0,
        StatusCode::OK
    );
    let may = sheet(&api, "2026-05").await;
    let v = api
        .ok(
            "PUT",
            &format!("/api/v1/payroll/runs/{}/lines/{id}", may["id"]),
            Some(json!({ "salary": 30 * M, "advance": M })),
        )
        .await;
    assert_eq!(line(&v, "NV1")["advance_balance"], 0);
    let (s, e) = api
        .json(
            "POST",
            &format!("/api/v1/payroll/runs/{}/post", may["id"]),
            Some(json!({ "acknowledge_warnings": true })),
        )
        .await;
    assert_eq!(
        (s, &e["code"]),
        (StatusCode::CONFLICT, &json!("payroll_blocked"))
    );
    assert_eq!(balance_141(&api, "2026-12-31").await["total"], 0);
}

#[tokio::test]
async fn pay_006_a_deducted_salary_advance_is_not_unposted_or_cancelled() {
    let api = Api::setup("pgv09-006h").await;
    let id = employee(&api, "NV1", json!({})).await;
    let (s, given) = advance(&api, GIVE, id, "2026-05-10", 5 * M).await;
    assert_eq!(s, StatusCode::OK, "{given}");
    let run = sheet(&api, "2026-06").await;
    api.ok(
        "PUT",
        &format!("/api/v1/payroll/runs/{}/lines/{id}", run["id"]),
        Some(json!({ "salary": 30 * M, "advance": 4 * M })),
    )
    .await;
    post_sheet(&api, &run).await;
    let listed = api
        .ok(
            "GET",
            "/api/v1/vouchers?from=2026-05-01&to=2026-05-31",
            None,
        )
        .await;
    let voucher = listed
        .as_array()
        .or_else(|| listed["items"].as_array())
        .or_else(|| listed["rows"].as_array())
        .unwrap()
        .iter()
        .find(|v| v["voucher_no"] == given["voucher_no"])
        .unwrap_or_else(|| panic!("{listed}"))["id"]
        .as_str()
        .unwrap()
        .to_owned();
    for action in ["unpost", "cancel"] {
        let (s, e) = api
            .json(
                "POST",
                &format!("/api/v1/vouchers/{voucher}/actions/{action}"),
                Some(json!({ "reason": "thử" })),
            )
            .await;
        assert_eq!(
            (s, &e["code"]),
            (StatusCode::CONFLICT, &json!("advance_over_balance")),
            "{action}: {e}"
        );
    }
    let check = api
        .ok(
            "GET",
            &format!("/api/v1/vouchers/{voucher}/cancel-check"),
            None,
        )
        .await;
    assert_eq!(check["blocked"]["code"], "advance_over_balance", "{check}");
    assert_eq!(balance_141(&api, "2026-12-31").await["total"], M);
}

#[tokio::test]
async fn pay_007_cash_vouchers_and_no_second_payment() {
    let api = Api::setup("pgv09-007").await;
    let id = employee(&api, "NV1", json!({})).await;
    let other = employee(&api, "NV2", json!({ "tax_code": "8000000002" })).await;
    let (_, v) = advance(&api, GIVE, id, "2026-10-05", 2 * M).await;
    assert!(v["voucher_no"].as_str().unwrap().starts_with("PC"), "{v}");
    let (_, v) = advance(&api, REFUND, id, "2026-10-06", 2 * M).await;
    assert!(v["voucher_no"].as_str().unwrap().starts_with("PT"), "{v}");
    let run = post_sheet(&api, &sheet(&api, "2026-11").await).await;
    let objects = api.ok("GET", "/api/v1/objects", None).await;
    let object = objects
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["code"] == "NV1")
        .unwrap()["id"]
        .clone();
    let net = line(&run, "NV1")["net"].clone();
    api.ok(
        "POST",
        "/api/v1/vouchers/save-and-post",
        Some(json!({
            "voucher_type": "PC", "voucher_date": "2026-12-05", "posting_date": "2026-12-05", "memo": "Trả lương tay",
            "lines": [{ "debit_code": "334", "credit_code": "111", "amount": net, "debit_object": object }]
        })),
    )
    .await;
    let path = format!("/api/v1/payroll/runs/{}/pay", run["id"]);
    let pay =
        |who: Value| Some(json!({ "date": "2026-12-06", "account": "112", "employees": who }));
    let (s, e) = api.json("POST", &path, pay(json!([]))).await;
    assert_eq!(
        (s, &e["code"]),
        (StatusCode::CONFLICT, &json!("payroll_overpaid")),
        "{e}"
    );
    let msg = e["message_vi"].as_str().unwrap();
    assert!(msg.contains("NV1") && !msg.contains("NV2"), "{msg}");
    let v = api.ok("POST", &path, pay(json!([other]))).await;
    assert_eq!(v["payments"].as_array().unwrap().len(), 1);
    assert!(
        v["payments"][0]["voucher_no"]
            .as_str()
            .unwrap()
            .starts_with("BN"),
        "{v}"
    );
}

#[tokio::test]
async fn pay_008_posting_a_stale_sheet_asks_first() {
    let api = Api::setup("pgv09-008").await;
    let a = employee(&api, "NV1", json!({})).await;
    let b = employee(&api, "NV2", json!({ "tax_code": "8000000002" })).await;
    let days = |worked: &str| {
        Some(
            json!({ "month": "2026-11", "employee_id": a, "std_days": "26", "worked_days": worked }),
        )
    };
    api.ok("PUT", "/api/v1/payroll/attendance", days("26"))
        .await;
    let run = sheet(&api, "2026-11").await;
    let path = format!("/api/v1/payroll/runs/{}", run["id"]);
    assert!(flags(&run).is_empty(), "{}", run["warnings"]);

    api.ok("PUT", "/api/v1/payroll/attendance", days("13"))
        .await;
    let detail = api
        .ok("GET", &format!("/api/v1/payroll/employees/{b}"), None)
        .await;
    let mut card = detail["employee"].clone();
    card["base_salary"] = json!(35 * M);
    api.ok("PUT", &format!("/api/v1/payroll/employees/{b}"), Some(card))
        .await;
    employee(
        &api,
        "NV3",
        json!({ "tax_code": "8000000003", "start_date": "2026-11-01" }),
    )
    .await;

    let v = api.ok("GET", &path, None).await;
    assert!(flags(line(&v, "NV1")).contains(&"attendance_differs"));
    assert!(flags(line(&v, "NV2")).contains(&"contract_changed"));
    let (s, e) = api
        .json("POST", &format!("{path}/post"), Some(json!({})))
        .await;
    assert_eq!(
        (s, &e["code"]),
        (StatusCode::CONFLICT, &json!("payroll_blocked"))
    );
    let msg = e["message_vi"].as_str().unwrap();
    for word in ["NV1", "bảng công", "NV2", "lương hợp đồng", "NV3"] {
        assert!(msg.contains(word), "{word}: {msg}");
    }
    assert_eq!(e["details"]["can_confirm"], true);
    assert_eq!(api.ok("GET", &path, None).await["status"], "draft");

    let v = api
        .ok(
            "PUT",
            &format!("{path}/lines/{b}"),
            Some(json!({ "salary": 35 * M })),
        )
        .await;
    assert!(!flags(line(&v, "NV2")).contains(&"contract_changed"));
    assert_eq!(post_sheet(&api, &run).await["status"], "posted");
}

#[tokio::test]
async fn pay_009_part_months_without_attendance_are_flagged() {
    let api = Api::setup("pgv09-009").await;
    employee(&api, "NV1", json!({ "start_date": "2026-11-23" })).await;
    employee(
        &api,
        "NV2",
        json!({ "end_date": "2026-11-07", "tax_code": "8000000002" }),
    )
    .await;
    let c = employee(&api, "NV3", json!({ "tax_code": "8000000003" })).await;
    employee(&api, "NV4", json!({ "tax_code": "8000000004" })).await;
    api.ok(
        "POST",
        "/api/v1/payroll/leaves",
        Some(json!({ "employee_id": c, "kind": "unpaid", "from_date": "2026-11-01", "to_date": "2026-11-30" })),
    )
    .await;
    let run = sheet(&api, "2026-11").await;
    for (code, flag, suggested) in [
        ("NV1", "partial_month", 30 * M * 7 / 25),
        ("NV2", "partial_month", 30 * M * 6 / 25),
        ("NV3", "full_unpaid_leave", 0),
    ] {
        let l = line(&run, code);
        assert!(flags(l).contains(&flag), "{l}");
        assert_eq!(l["suggested_salary"], suggested, "{l}");
        assert_eq!(l["salary"], 30 * M);
    }
    assert!(flags(line(&run, "NV4")).is_empty());
    assert!(says(&run, &["NV1", "NV2", "không đủ tháng"]));
    assert!(says(&run, &["NV3", "nghỉ không lương"]));
    let nv1 = line(&run, "NV1")["employee_id"].clone();
    let v = api
        .ok(
            "PUT",
            &format!("/api/v1/payroll/runs/{}/lines/{nv1}", run["id"]),
            Some(json!({ "salary": 30 * M * 7 / 25 })),
        )
        .await;
    assert!(!flags(line(&v, "NV1")).contains(&"partial_month"));
}

#[tokio::test]
async fn pay_010_an_employee_with_ledger_lines_cannot_be_deleted() {
    let api = Api::setup("pgv09-010").await;
    let id = employee(&api, "NV9", json!({})).await;
    assert_eq!(
        advance(&api, GIVE, id, "2026-11-05", 3 * M).await.0,
        StatusCode::OK
    );
    let (s, e) = api
        .json("DELETE", &format!("/api/v1/payroll/employees/{id}"), None)
        .await;
    assert_eq!(
        (s, &e["code"]),
        (StatusCode::CONFLICT, &json!("employee_in_use"))
    );
    let book = balance_141(&api, "2026-11-30").await;
    assert_eq!(
        (&book["total"], &book["rows"][0]["code"]),
        (&json!(3 * M), &json!("NV9"))
    );
}

#[tokio::test]
async fn pay_012_leaves_and_authorizations_go_with_the_employee() {
    let api = Api::setup("pgv09-012").await;
    let id = employee(&api, "NV1", json!({})).await;
    api.ok(
        "POST",
        "/api/v1/payroll/leaves",
        Some(json!({ "employee_id": id, "kind": "unpaid", "from_date": "2026-11-01", "to_date": "2026-11-05" })),
    )
    .await;
    authorise(&api, &[id]).await;
    let (s, e) = api
        .json("DELETE", &format!("/api/v1/payroll/employees/{id}"), None)
        .await;
    assert_eq!(s, StatusCode::OK, "{e}");
    assert_eq!(
        api.ok("GET", "/api/v1/payroll/employees", None).await,
        json!([])
    );
}

#[tokio::test]
async fn pay_011_a_dependent_used_in_a_posted_sheet_is_ended_not_deleted() {
    let api = Api::setup("pgv09-011").await;
    let id = employee(&api, "NV1", json!({})).await;
    let child = json!({ "name": "Nguyễn Bé", "relation": "con", "tax_code": "8000000009", "from_month": "2026-01" });
    let v = api
        .ok(
            "POST",
            &format!("/api/v1/payroll/employees/{id}/dependents"),
            Some(child.clone()),
        )
        .await;
    let dep = v["dependents"][0]["id"].clone();
    let run = sheet(&api, "2026-03").await;
    post_sheet(&api, &run).await;
    let path = format!("/api/v1/payroll/dependents/{dep}");
    let (s, e) = api.json("DELETE", &path, None).await;
    assert_eq!(s, StatusCode::CONFLICT, "{e}");
    assert!(e["message_vi"].as_str().unwrap().contains("03/2026"), "{e}");
    let until = |m: &str| {
        let mut b = child.clone();
        b["to_month"] = json!(m);
        Some(b)
    };
    assert_eq!(
        api.json("PUT", &path, until("2026-02")).await.0,
        StatusCode::CONFLICT
    );
    let v = api.ok("PUT", &path, until("2026-03")).await;
    assert_eq!(v["dependents"][0]["to_month"], "2026-03");
    let next = sheet(&api, "2026-04").await;
    assert_eq!(line(&next, "NV1")["dependents"], 0);
    let log = api
        .ok("GET", "/api/v1/audit/search?q=dependent_updated", None)
        .await;
    let row = &log["rows"][0];
    let all = row.to_string();
    for word in ["NV1", "Nguyễn Bé", "2026-03"] {
        assert!(all.contains(word), "{word}: {all}");
    }
}

#[tokio::test]
async fn pay_013_part_two_takes_the_personal_id_as_the_tax_code() {
    let api = Api::setup("pgv09-013").await;
    let id = "001099012345";
    let a = employee(
        &api,
        "NV1",
        json!({ "tax_code": "", "id_number": id, "base_salary": 60 * M }),
    )
    .await;
    let b = employee(&api, "NV2", json!({ "base_salary": 60 * M })).await;
    let d = employee(
        &api,
        "NV3",
        json!({ "tax_code": "", "id_number": "B1234567", "base_salary": 60 * M }),
    )
    .await;
    let run = sheet(&api, "2026-11").await;
    post_sheet(&api, &run).await;
    authorise(&api, &[a, b, d]).await;
    let form = qtt(&api).await;
    let rows = form["appendix1"]["rows"].as_array().unwrap();
    let sum = |k: &str| rows[0][k].as_i64().unwrap() + rows[1][k].as_i64().unwrap();
    assert_eq!(cell(&form, "37"), 2);
    assert_eq!(cell(&form, "38"), sum("withheld"));
    assert_eq!(cell(&form, "40"), sum("tax_due"));
    assert!(rows[0]["tax_due"].as_i64().unwrap() > 0);
    assert_eq!(
        (&rows[0]["eligible"], &rows[0]["tax_code"]),
        (&json!(true), &json!(id))
    );
    assert_eq!(rows[2]["eligible"], false);
    assert!(says(&form, &["chưa có mã số thuế", "NV3"]));
    assert!(!says(&form, &["chưa có mã số thuế", "NV1"]));
    for path in ["pit-settlement", "pit-year"] {
        let v = api
            .ok("GET", &format!("/api/v1/payroll/{path}?year=2026"), None)
            .await;
        let rows = v.get("rows").unwrap_or(&v).as_array().unwrap();
        assert_eq!(rows[0]["tax_code"], id, "{path}");
    }
}

#[tokio::test]
async fn web_010_the_second_save_of_a_line_is_refused() {
    let api = Api::setup("pgv09-w10").await;
    let id = employee(&api, "NV1", json!({})).await;
    let run = sheet(&api, "2026-11").await;
    let path = format!("/api/v1/payroll/runs/{}/lines/{id}", run["id"]);
    let seen = line(&run, "NV1")["version"].clone();
    assert_eq!(seen, 1);
    let v = api
        .ok(
            "PUT",
            &path,
            Some(json!({ "salary": 31 * M, "expected_version": seen })),
        )
        .await;
    let l = line(&v, "NV1");
    assert_eq!(
        (&l["version"], &l["edited_by"]),
        (&json!(2), &json!("admin"))
    );
    for body in [
        json!({ "salary": 32 * M, "expected_version": seen }),
        json!({ "salary": 32 * M }),
    ] {
        let (s, e) = api.json("PUT", &path, Some(body)).await;
        assert_eq!(
            (s, &e["code"]),
            (StatusCode::CONFLICT, &json!("version_conflict")),
            "{e}"
        );
        assert!(e["message_vi"].as_str().unwrap().contains("admin"), "{e}");
    }
    let items = json!([{ "kind": "fine", "amount": 100_000, "note": "" }]);
    let (s, _) = api
        .json(
            "PUT",
            &format!("{path}/deductions"),
            Some(json!({ "items": items, "expected_version": 1 })),
        )
        .await;
    assert_eq!(s, StatusCode::CONFLICT);
    let v = api
        .ok(
            "PUT",
            &format!("{path}/deductions"),
            Some(json!({ "items": items, "expected_version": 2 })),
        )
        .await;
    let l = line(&v, "NV1");
    assert_eq!((&l["version"], &l["salary"]), (&json!(3), &json!(31 * M)));
    let v = api
        .ok(
            "POST",
            &format!("/api/v1/payroll/runs/{}/recalc", run["id"]),
            None,
        )
        .await;
    assert_eq!(line(&v, "NV1")["version"], 3);
}

#[tokio::test]
async fn sec_007_salary_changes_are_logged_and_masked() {
    let api = Api::setup("pgv09-s07").await;
    let id = employee(&api, "NV1", json!({})).await;
    let detail = api
        .ok("GET", &format!("/api/v1/payroll/employees/{id}"), None)
        .await;
    let mut card = detail["employee"].clone();
    card["base_salary"] = json!(41_234_567);
    api.ok(
        "PUT",
        &format!("/api/v1/payroll/employees/{id}"),
        Some(card),
    )
    .await;
    let run = sheet(&api, "2026-11").await;
    api.ok(
        "PUT",
        &format!("/api/v1/payroll/runs/{}/lines/{id}", run["id"]),
        Some(json!({ "salary": 42_345_678 })),
    )
    .await;
    let find = |who: &Api, text: &str| {
        let path = format!("/api/v1/audit/search?q={text}");
        let who = Api {
            app: who.app.clone(),
            token: who.token.clone(),
        };
        async move { who.ok("GET", &path, None).await }
    };
    for (kind, before, after) in [
        ("employee_updated", 30 * M, 41_234_567),
        ("payroll_line_saved", 41_234_567, 42_345_678),
    ] {
        let v = find(&api, kind).await;
        let text = v["rows"][0]["detail"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        assert!(
            text.contains(&before.to_string()) && text.contains(&after.to_string()),
            "{kind}: {v}"
        );
    }
    let watcher = as_user(
        &api,
        "soatxet",
        "KTTH",
        json!([{ "function": "audit_log", "actions": 1 }, { "function": "payroll", "actions": 0 }]),
    )
    .await;
    let v = find(&watcher, "employee_updated").await;
    assert_eq!(v["rows"].as_array().unwrap().len(), 1, "{v}");
    assert!(!v.to_string().contains("41234567"), "{v}");
    assert_eq!(find(&watcher, "42345678").await["total"], 0);
}

#[tokio::test]
async fn req_001_the_form_carries_the_base_numbers_and_the_row_keys() {
    let api = Api::setup("pgv09-r01").await;
    let id = employee(&api, "NV1", json!({})).await;
    let run = sheet(&api, "2026-11").await;
    post_sheet(&api, &run).await;
    let form = qtt(&api).await;
    let codes = form["rows"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["cell"].is_object())
        .count();
    assert_eq!(form["base"].as_object().unwrap().len(), codes);
    assert_eq!(form["base"]["22"], cell(&form, "22"));
    assert_eq!(form["appendix1"]["rows"][0]["key"], id.to_string());
    assert!(
        form["responsibility"]
            .as_str()
            .unwrap()
            .contains("người lập chịu trách nhiệm")
    );
}
