use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use time::macros::date;
use tower::ServiceExt;
use vab_api::{AppState, router};
use vab_app::trade::*;
use vab_catalog::Catalog;
use vab_reports::preclose::{self, Level, Outcome, PreCloseReport};
use vab_testkit::*;

fn find<'a>(rep: &'a PreCloseReport, code: &str) -> &'a preclose::PreCloseCheck {
    rep.checks
        .iter()
        .find(|c| c.code == code)
        .unwrap_or_else(|| panic!("không có kiểm tra {code}"))
}

async fn period_at(env: &TestEnv, start: time::Date) -> vab_domain::PeriodId {
    env.db
        .catalog_ops()
        .list_periods(&env.admin)
        .await
        .unwrap()
        .into_iter()
        .find(|p| p.start == start)
        .expect("kỳ")
        .id
}

async fn run(env: &TestEnv, start: time::Date) -> PreCloseReport {
    let cat = Catalog::tt99().unwrap();
    let id = period_at(env, start).await;
    preclose::pre_close_check(&env.db, &env.admin, &cat, id)
        .await
        .unwrap()
}

async fn post(env: &TestEnv, d: time::Date, debit: &str, credit: &str, amount: i64) {
    env.db
        .save_and_post(
            &env.admin,
            &voucher("PKT", d, vec![line(debit, credit, amount)]),
            None,
        )
        .await
        .expect("voucher");
}

fn invoice(number: &str, d: time::Date) -> TradeInvoice {
    TradeInvoice {
        form_no: "1".into(),
        series: "C26TAA".into(),
        number: number.into(),
        date: d,
        kind: String::new(),
    }
}

async fn buy_on_credit(env: &TestEnv, d: time::Date, number: &str) {
    let input = TradeInput {
        invoice: Some(invoice(number, d)),
        memo: "Mua dịch vụ".into(),
        ..TradeInput::new(
            d,
            "NCC1".into(),
            vec![TradeLine {
                seller: None,
                filled: Vec::new(),
                cogs_account: None,
                vat_account: None,
                lot_no: String::new(),
                expiry: None,
                antidumping_duty: None,
                antidumping_account: None,
                unreasonable: None,
                discount: None,
                original: None,
                import_duty: None,
                excise_duty: None,
                env_duty: None,
                import_vat_code: None,
                import_vat_amount: None,
                unit: None,
                unit_price: None,
                dims: Default::default(),
                description: "Dịch vụ".into(),
                item: None,
                warehouse: None,
                qty: None,
                amount: 5_000_000,
                vat_code: Some("10".into()),
                account: Some("6428".into()),
                vat_amount: None,
                non_deductible: None,
                mode: None,
                stock_account: None,
            }],
        )
    };
    env.db
        .trade()
        .post_purchase(&env.admin, &input, None)
        .await
        .expect("purchase");
}

async fn pay_supplier(
    env: &TestEnv,
    supplier: vab_domain::ObjectId,
    d: time::Date,
    cash_account: &str,
    amount: i64,
) {
    let mut l = line("331", cash_account, amount);
    l.debit_object = Some(supplier);
    let ty = if cash_account == "111" { "PC" } else { "BN" };
    env.db
        .save_and_post(&env.admin, &voucher(ty, d, vec![l]), None)
        .await
        .expect("payment");
}

#[tokio::test]
async fn a_clean_period_passes_and_a_draft_voucher_and_negative_cash_warn() {
    let env = env_with(false).await;
    post(&env, date!(2026 - 02 - 02), "111", "4118", 100_000_000).await;
    post(&env, date!(2026 - 02 - 10), "6428", "111", 30_000_000).await;
    let rep = run(&env, date!(2026 - 02 - 01)).await;
    assert_eq!(
        (rep.from.as_str(), rep.to.as_str()),
        ("2026-02-01", "2026-02-28")
    );
    assert!(!rep.last_of_year);
    assert_eq!(rep.blocking, 0, "{:?}", rep.checks);
    assert_eq!(find(&rep, "PC-01").outcome, Outcome::Ok);
    assert_eq!(find(&rep, "PC-01").level, Level::Block);
    assert_eq!(find(&rep, "PC-02").outcome, Outcome::Ok);
    assert_eq!(find(&rep, "PC-04").outcome, Outcome::Ok);
    assert_eq!(find(&rep, "PC-06").outcome, Outcome::Ok);
    assert_eq!(find(&rep, "PC-07").outcome, Outcome::Skip);
    assert_eq!(find(&rep, "PC-08").outcome, Outcome::Skip);
    assert_eq!(find(&rep, "PC-12").level, Level::Warn);

    let d = env
        .db
        .save_voucher(
            &env.admin,
            None,
            &voucher(
                "PKT",
                date!(2026 - 02 - 20),
                vec![line("6428", "111", 1_000_000)],
            ),
            None,
        )
        .await
        .expect("draft");
    let rep = run(&env, date!(2026 - 02 - 01)).await;
    let c = find(&rep, "PC-02");
    assert_eq!(c.outcome, Outcome::Fail);
    assert_eq!(c.level, Level::Warn);
    assert_eq!(c.details.len(), 1, "{:?}", c.details);
    assert!(c.details[0].contains("nháp"), "{:?}", c.details);
    assert!(c.details[0].contains("20/02/2026"), "{:?}", c.details);
    assert_eq!(rep.blocking, 0, "chứng từ nháp chỉ cảnh báo");
    drop(d);

    post(&env, date!(2026 - 02 - 25), "6428", "111", 80_000_000).await;
    let rep = run(&env, date!(2026 - 02 - 01)).await;
    let c = find(&rep, "PC-04");
    assert_eq!(c.outcome, Outcome::Fail);
    assert_eq!(c.details.len(), 1, "{:?}", c.details);
    assert!(c.details[0].contains("TK 111"), "{:?}", c.details);
    assert!(c.details[0].contains("10.000.000"), "{:?}", c.details);
    assert!(c.details[0].contains("25/02/2026"), "{:?}", c.details);
    let rep = run(&env, date!(2026 - 03 - 01)).await;
    let c = find(&rep, "PC-04");
    assert_eq!(c.outcome, Outcome::Fail, "{c:?}");
    assert!(c.details[0].contains("TK 111"), "{:?}", c.details);
    assert!(c.details[0].contains("10.000.000"), "{:?}", c.details);
    post(&env, date!(2026 - 04 - 05), "111", "511", 4_000_000).await;
    let rep = run(&env, date!(2026 - 04 - 01)).await;
    let c = find(&rep, "PC-04");
    assert_eq!(c.outcome, Outcome::Fail, "{c:?}");
    assert!(c.details[0].contains("từ trước đầu kỳ"), "{:?}", c.details);
    post(&env, date!(2026 - 05 - 05), "111", "511", 20_000_000).await;
    let rep = run(&env, date!(2026 - 05 - 01)).await;
    assert_eq!(
        find(&rep, "PC-04").outcome,
        Outcome::Fail,
        "âm trong đầu tháng 5 đến ngày 05/05"
    );
    let rep = run(&env, date!(2026 - 06 - 01)).await;
    assert_eq!(
        find(&rep, "PC-04").outcome,
        Outcome::Ok,
        "{:?}",
        find(&rep, "PC-04")
    );
    env.verify_clean().await;
}

#[tokio::test]
async fn paying_a_large_invoice_in_cash_is_flagged_but_a_bank_transfer_is_not() {
    let env = env_with(false).await;
    let ncc = env.object("NCC1", "supplier").await;
    post(&env, date!(2026 - 03 - 01), "111", "4118", 50_000_000).await;
    post(&env, date!(2026 - 03 - 01), "112", "4118", 50_000_000).await;

    let small = TradeInput {
        invoice: Some(invoice("0000001", date!(2026 - 03 - 03))),
        settlement: "cash".into(),
        ..TradeInput::new(
            date!(2026 - 03 - 03),
            "NCC1".into(),
            vec![TradeLine {
                seller: None,
                filled: Vec::new(),
                cogs_account: None,
                vat_account: None,
                lot_no: String::new(),
                expiry: None,
                antidumping_duty: None,
                antidumping_account: None,
                unreasonable: None,
                discount: None,
                original: None,
                import_duty: None,
                excise_duty: None,
                env_duty: None,
                import_vat_code: None,
                import_vat_amount: None,
                unit: None,
                unit_price: None,
                dims: Default::default(),
                description: "Dịch vụ".into(),
                item: None,
                warehouse: None,
                qty: None,
                amount: 1_000_000,
                vat_code: Some("10".into()),
                account: Some("6428".into()),
                vat_amount: None,
                non_deductible: None,
                mode: None,
                stock_account: None,
            }],
        )
    };
    env.db
        .trade()
        .post_purchase(&env.admin, &small, None)
        .await
        .unwrap();
    let rep = run(&env, date!(2026 - 03 - 01)).await;
    assert_eq!(
        find(&rep, "PC-06").outcome,
        Outcome::Ok,
        "{:?}",
        find(&rep, "PC-06")
    );

    buy_on_credit(&env, date!(2026 - 03 - 05), "0000002").await;
    pay_supplier(&env, ncc, date!(2026 - 03 - 06), "112", 5_500_000).await;
    let rep = run(&env, date!(2026 - 03 - 01)).await;
    assert_eq!(
        find(&rep, "PC-06").outcome,
        Outcome::Ok,
        "{:?}",
        find(&rep, "PC-06")
    );

    buy_on_credit(&env, date!(2026 - 03 - 10), "0000003").await;
    pay_supplier(&env, ncc, date!(2026 - 03 - 11), "111", 5_500_000).await;
    let rep = run(&env, date!(2026 - 03 - 01)).await;
    let c = find(&rep, "PC-06");
    assert_eq!(c.outcome, Outcome::Fail, "{c:?}");
    assert_eq!(c.details.len(), 1, "{:?}", c.details);
    assert!(c.details[0].contains("0000003"), "{:?}", c.details);
    assert!(c.details[0].contains("5.500.000"), "{:?}", c.details);
    assert_eq!(rep.blocking, 0, "PC-06 chỉ cảnh báo");

    let cash = TradeInput {
        invoice: Some(invoice("0000004", date!(2026 - 03 - 15))),
        settlement: "cash".into(),
        ..TradeInput::new(
            date!(2026 - 03 - 15),
            "NCC1".into(),
            vec![TradeLine {
                seller: None,
                filled: Vec::new(),
                cogs_account: None,
                vat_account: None,
                lot_no: String::new(),
                expiry: None,
                antidumping_duty: None,
                antidumping_account: None,
                unreasonable: None,
                discount: None,
                original: None,
                import_duty: None,
                excise_duty: None,
                env_duty: None,
                import_vat_code: None,
                import_vat_amount: None,
                unit: None,
                unit_price: None,
                dims: Default::default(),
                description: "Dịch vụ".into(),
                item: None,
                warehouse: None,
                qty: None,
                amount: 6_000_000,
                vat_code: Some("10".into()),
                account: Some("6428".into()),
                vat_amount: None,
                non_deductible: None,
                mode: None,
                stock_account: None,
            }],
        )
    };
    env.db
        .trade()
        .post_purchase(&env.admin, &cash, None)
        .await
        .unwrap();
    let rep = run(&env, date!(2026 - 03 - 01)).await;
    let c = find(&rep, "PC-06");
    assert_eq!(c.outcome, Outcome::Fail);
    assert_eq!(c.details.len(), 2, "{:?}", c.details);
    assert!(
        c.details.iter().any(|d| d.contains("0000004")),
        "{:?}",
        c.details
    );
    env.verify_clean().await;
}

#[tokio::test]
async fn the_cash_flow_check_passes_when_one_of_the_two_methods_balances() {
    let env = env_with(false).await;
    post(&env, date!(2026 - 02 - 02), "111", "4118", 10_000_000).await;
    post(&env, date!(2026 - 02 - 10), "6428", "111", 1_000_000).await;
    let rep = run(&env, date!(2026 - 02 - 01)).await;
    let c = find(&rep, "PC-11");
    assert_eq!(c.outcome, Outcome::Ok, "{c:?}");
    assert!(
        c.message.contains("trực tiếp và gián tiếp"),
        "{}",
        c.message
    );
    post(&env, date!(2026 - 02 - 20), "3521", "111", 400_000).await;
    let rep = run(&env, date!(2026 - 02 - 01)).await;
    let c = find(&rep, "PC-11");
    assert_eq!(c.outcome, Outcome::Ok, "{c:?}");
    assert!(
        c.message.contains("gián tiếp") && !c.message.contains("trực tiếp"),
        "{}",
        c.message
    );
}

#[tokio::test]
async fn the_last_period_of_the_year_is_blocked_until_the_year_is_carried_forward() {
    let env = env_with(false).await;
    post(&env, date!(2026 - 06 - 10), "111", "511", 20_000_000).await;
    post(&env, date!(2026 - 09 - 10), "6428", "111", 5_000_000).await;
    let dec = date!(2026 - 12 - 01);

    let rep = run(&env, dec).await;
    assert!(rep.last_of_year);
    let c = find(&rep, "PC-08");
    assert_eq!((c.outcome, c.level), (Outcome::Fail, Level::Block), "{c:?}");
    assert_eq!(rep.blocking, 1, "{:?}", rep.checks);
    let rep = run(&env, date!(2026 - 06 - 01)).await;
    assert_eq!(find(&rep, "PC-08").outcome, Outcome::Skip);
    assert_eq!(rep.blocking, 0);

    env.db
        .closing_ops()
        .closing_post(&env.admin, date!(2026 - 01 - 01), date!(2026 - 12 - 31))
        .await
        .expect("closing");
    let rep = run(&env, dec).await;
    assert_eq!(find(&rep, "PC-08").outcome, Outcome::Ok, "{:?}", rep.checks);
    assert_eq!(rep.blocking, 0);
    env.verify_clean().await;
}

async fn call(
    app: &axum::Router,
    method: &str,
    path: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut b = Request::builder().method(method).uri(path);
    if let Some(t) = token {
        b = b.header("authorization", format!("Bearer {t}"));
    }
    let req = match body {
        Some(v) => b
            .header("content-type", "application/json")
            .body(Body::from(v.to_string()))
            .unwrap(),
        None => b.body(Body::empty()).unwrap(),
    };
    let resp = app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

#[tokio::test]
async fn the_api_refuses_to_lock_a_blocked_period_and_records_the_confirmation_note() {
    let dir = temp_dir("preclose-api");
    let app = router(AppState::new(&dir));
    let (s, v) = call(
        &app,
        "POST",
        "/api/v1/setup/data-files",
        None,
        Some(json!({
            "code": "acme", "company_name": "Công ty ACME", "tax_code": "0101234567",
            "books_start_date": "2026-01-01",
            "admin_username": "admin", "admin_password": "matkhau-123"
        })),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let (s, v) = call(
        &app,
        "POST",
        "/api/v1/auth/login",
        None,
        Some(json!({ "data": "acme", "username": "admin", "password": "matkhau-123" })),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let token = v["token"].as_str().unwrap().to_owned();
    let t = Some(token.as_str());

    let vch = |d: &str, deb: &str, cre: &str, amt: i64| {
        json!({
            "voucher_type": "PKT", "voucher_date": d, "posting_date": d, "memo": "thử",
            "lines": [{ "debit_code": deb, "credit_code": cre, "amount": amt }]
        })
    };
    for (d, deb, cre, amt) in [
        ("2026-06-10", "111", "511", 20_000_000),
        ("2026-12-10", "6428", "111", 3_000_000),
    ] {
        let (s, v) = call(
            &app,
            "POST",
            "/api/v1/vouchers/save-and-post",
            t,
            Some(vch(d, deb, cre, amt)),
        )
        .await;
        assert_eq!(s, StatusCode::OK, "{v}");
    }

    let (s, periods) = call(&app, "GET", "/api/v1/periods", t, None).await;
    assert_eq!(s, StatusCode::OK, "{periods}");
    let id_of = |start: &str| {
        periods
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["start"] == start)
            .unwrap_or_else(|| panic!("kỳ {start}"))["id"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let (jun, dec) = (id_of("2026-06-01"), id_of("2026-12-01"));

    let (s, rep) = call(
        &app,
        "GET",
        &format!("/api/v1/periods/{dec}/pre-close-check"),
        t,
        None,
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{rep}");
    assert_eq!(rep["last_of_year"], true);
    assert_eq!(rep["blocking"], 1, "{rep}");
    let pc08 = rep["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["code"] == "PC-08")
        .unwrap();
    assert_eq!(
        (pc08["level"].as_str(), pc08["outcome"].as_str()),
        (Some("block"), Some("fail"))
    );

    let (s, e) = call(
        &app,
        "POST",
        &format!("/api/v1/periods/{dec}/lock"),
        t,
        Some(json!({ "reason": "đã xem" })),
    )
    .await;
    assert_eq!(s, StatusCode::CONFLICT, "{e}");
    assert_eq!(e["code"], "pre_close_blocked", "{e}");
    assert!(
        e["details"]["errors"][0]
            .as_str()
            .unwrap()
            .starts_with("PC-08"),
        "{e}"
    );
    let (_, periods) = call(&app, "GET", "/api/v1/periods", t, None).await;
    let locked = |start: &str| {
        periods
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["start"] == start)
            .unwrap()["locked"]
            .as_bool()
            .unwrap()
    };
    assert!(!locked("2026-12-01"));

    let lock_months = |months: std::ops::RangeInclusive<u8>| {
        let ids: Vec<String> = months.map(|m| id_of(&format!("2026-{m:02}-01"))).collect();
        let app = &app;
        async move {
            for id in ids {
                let path = format!("/api/v1/periods/{id}/lock");
                let body = json!({ "reason": "theo thứ tự" });
                let (s, v) = call(app, "POST", &path, t, Some(body)).await;
                assert_eq!(s, StatusCode::OK, "{v}");
            }
        }
    };
    lock_months(1..=5).await;

    let (s, v) = call(
        &app,
        "POST",
        &format!("/api/v1/periods/{jun}/lock"),
        t,
        Some(json!({ "reason": "Đã xem cảnh báo, chấp nhận" })),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let (_, periods) = call(&app, "GET", "/api/v1/periods", t, None).await;
    assert!(
        periods
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["start"] == "2026-06-01")
            .unwrap()["locked"]
            .as_bool()
            .unwrap()
    );

    let (s, audit) = call(&app, "GET", "/api/v1/audit?limit=50", t, None).await;
    assert_eq!(s, StatusCode::OK, "{audit}");
    assert!(
        audit.as_array().unwrap().iter().any(|a| {
            a["kind"] == "period_locked"
                && a["subject"] == "06/2026"
                && a["detail"] == "Đã xem cảnh báo, chấp nhận"
        }),
        "{audit}"
    );

    let (s, v) = call(
        &app,
        "POST",
        "/api/v1/closing",
        t,
        Some(json!({ "from": "2026-01-01", "to": "2026-12-31" })),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    lock_months(7..=11).await;
    let (s, v) = call(
        &app,
        "POST",
        &format!("/api/v1/periods/{dec}/lock"),
        t,
        Some(json!({ "acknowledged": true })),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let _ = std::fs::remove_dir_all(&dir);
}
