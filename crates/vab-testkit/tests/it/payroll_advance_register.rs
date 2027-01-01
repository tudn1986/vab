use super::common::Api;
use axum::http::StatusCode;
use serde_json::json;
use time::macros::date;
use vab_api::{AppState, router};
use vab_app::payroll::*;
use vab_app::stock::StockCancelInput;
use vab_testkit::*;

fn emp(code: &str) -> EmployeeInput {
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
        base_salary: 30_000_000,
        insurance_salary: 30_000_000,
        start_date: date!(2026 - 01 - 05),
        end_date: None,
        note: String::new(),
    }
}

fn cash(employee_id: i64, d: time::Date, amount: i64) -> AdvanceCashInput {
    AdvanceCashInput {
        employee_id,
        date: d,
        amount,
        account: "112".into(),
        memo: String::new(),
    }
}

async fn object_of(env: &TestEnv, code: &str) -> vab_domain::ObjectId {
    env.db
        .catalog_ops()
        .list_objects(&env.admin)
        .await
        .unwrap()
        .iter()
        .find(|o| o.code == code)
        .expect("employee object")
        .id
}

#[tokio::test]
async fn the_register_gives_the_balance_and_the_age_of_each_open_advance_oldest_first() {
    let env = env_with(false).await;
    let a = &env.admin;
    let nv1 = env
        .db
        .payroll()
        .add_employee(a, &emp("NV01"))
        .await
        .unwrap();
    let nv2 = env
        .db
        .payroll()
        .add_employee(a, &emp("NV02"))
        .await
        .unwrap();

    let v = env
        .db
        .payroll()
        .give_advance(a, &cash(nv1.id, date!(2026 - 09 - 01), 5_000_000))
        .await
        .unwrap();
    assert_eq!((v.amount, v.balance), (5_000_000, 5_000_000));
    assert!(!v.voucher_no.is_empty());
    env.db
        .payroll()
        .give_advance(a, &cash(nv1.id, date!(2026 - 10 - 10), 3_000_000))
        .await
        .unwrap();
    env.db
        .payroll()
        .give_advance(a, &cash(nv2.id, date!(2026 - 11 - 01), 1_000_000))
        .await
        .unwrap();
    assert_eq!(env.nets().await["141"], 9_000_000);

    let r = env
        .db
        .payroll()
        .advance_register(a, date!(2026 - 11 - 30), 30)
        .await
        .unwrap();
    assert_eq!(r.rows.len(), 2);
    let r1 = &r.rows[0];
    assert_eq!(
        (
            r1.code.as_str(),
            r1.balance,
            r1.last_date.as_deref(),
            r1.oldest_date.as_deref(),
            r1.age_days,
            r1.overdue
        ),
        (
            "NV01",
            8_000_000,
            Some("2026-10-10"),
            Some("2026-09-01"),
            Some(90),
            true
        )
    );
    let r2 = &r.rows[1];
    assert_eq!(
        (r2.code.as_str(), r2.balance, r2.age_days, r2.overdue),
        ("NV02", 1_000_000, Some(29), false)
    );
    assert_eq!((r.total, r.overdue_total), (9_000_000, 8_000_000));
    let r = env
        .db
        .payroll()
        .advance_register(a, date!(2026 - 11 - 30), 28)
        .await
        .unwrap();
    assert_eq!(r.overdue_total, 9_000_000);
    let r = env
        .db
        .payroll()
        .advance_register(a, date!(2026 - 10 - 31), 30)
        .await
        .unwrap();
    assert_eq!(r.rows.len(), 1);
    assert_eq!(
        (r.rows[0].code.as_str(), r.rows[0].age_days),
        ("NV01", Some(60))
    );

    let mut settle = line("6422", "141", 6_000_000);
    settle.credit_object = Some(object_of(&env, "NV01").await);
    env.db
        .save_and_post(
            a,
            &voucher("PKT", date!(2026 - 11 - 15), vec![settle]),
            None,
        )
        .await
        .unwrap();
    let r = env
        .db
        .payroll()
        .advance_register(a, date!(2026 - 11 - 30), 30)
        .await
        .unwrap();
    let r1 = &r.rows[0];
    assert_eq!(
        (
            r1.balance,
            r1.oldest_date.as_deref(),
            r1.age_days,
            r1.overdue
        ),
        (2_000_000, Some("2026-10-10"), Some(51), true)
    );

    let e = env
        .db
        .payroll()
        .refund_advance(a, &cash(nv1.id, date!(2026 - 11 - 20), 2_500_000))
        .await
        .expect_err("over the balance");
    assert_eq!(e.code, "advance_over_balance");
    let v = env
        .db
        .payroll()
        .refund_advance(a, &cash(nv1.id, date!(2026 - 11 - 20), 2_000_000))
        .await
        .unwrap();
    assert_eq!(v.balance, 0);
    let r = env
        .db
        .payroll()
        .advance_register(a, date!(2026 - 11 - 30), 30)
        .await
        .unwrap();
    assert_eq!(r.rows.len(), 1);
    assert_eq!(r.rows[0].code, "NV02");

    let mut over = line("112", "141", 1_500_000);
    over.credit_object = Some(object_of(&env, "NV02").await);
    env.db
        .save_and_post(a, &voucher("PKT", date!(2026 - 11 - 22), vec![over]), None)
        .await
        .unwrap();
    let r = env
        .db
        .payroll()
        .advance_register(a, date!(2026 - 11 - 30), 30)
        .await
        .unwrap();
    let r2 = &r.rows[0];
    assert_eq!(
        (
            r2.balance,
            r2.oldest_date.as_deref(),
            r2.age_days,
            r2.overdue
        ),
        (-500_000, None, None, false)
    );
    assert_eq!((r.total, r.overdue_total), (-500_000, 0));
    env.db
        .payroll()
        .give_advance(a, &cash(nv2.id, date!(2026 - 11 - 25), 800_000))
        .await
        .unwrap();
    let r = env
        .db
        .payroll()
        .advance_register(a, date!(2026 - 11 - 30), 30)
        .await
        .unwrap();
    assert_eq!(
        (
            r.rows[0].balance,
            r.rows[0].oldest_date.as_deref(),
            r.rows[0].age_days
        ),
        (300_000, Some("2026-11-25"), Some(5))
    );
    assert_eq!(env.nets().await["141"], 300_000);

    let bad_amount = env
        .db
        .payroll()
        .give_advance(a, &cash(nv1.id, date!(2026 - 11 - 26), 0))
        .await;
    assert_eq!(bad_amount.expect_err("zero").code, "invalid_input");
    let mut wrong_acct = cash(nv1.id, date!(2026 - 11 - 26), 1);
    wrong_acct.account = "331".into();
    assert_eq!(
        env.db
            .payroll()
            .give_advance(a, &wrong_acct)
            .await
            .expect_err("331")
            .code,
        "invalid_input"
    );
    let mut long_memo = cash(nv1.id, date!(2026 - 11 - 26), 1);
    long_memo.memo = "x".repeat(201);
    assert_eq!(
        env.db
            .payroll()
            .give_advance(a, &long_memo)
            .await
            .expect_err("memo")
            .code,
        "invalid_input"
    );
    assert_eq!(
        env.db
            .payroll()
            .give_advance(a, &cash(9999, date!(2026 - 11 - 26), 1))
            .await
            .expect_err("employee")
            .code,
        "not_found"
    );
    assert_eq!(
        env.db
            .payroll()
            .advance_register(a, date!(2026 - 11 - 30), 0)
            .await
            .expect_err("days")
            .code,
        "invalid_input"
    );
    assert_eq!(env.nets().await["141"], 300_000);
    env.verify_clean().await;
}

#[tokio::test]
async fn an_advance_taken_from_the_pay_settles_it_in_the_register_and_cancelling_the_sheet_brings_it_back()
 {
    let env = env_with(false).await;
    let a = &env.admin;
    let nv1 = env
        .db
        .payroll()
        .add_employee(a, &emp("NV01"))
        .await
        .unwrap();
    env.db
        .payroll()
        .give_advance(a, &cash(nv1.id, date!(2026 - 10 - 05), 5_000_000))
        .await
        .unwrap();
    let run = env
        .db
        .payroll()
        .create_payroll_run(
            a,
            &PayrollRunInput {
                month: "2026-11".into(),
                note: String::new(),
            },
        )
        .await
        .unwrap();
    env.db
        .payroll()
        .put_payroll_line(
            a,
            run.id,
            nv1.id,
            &PayrollLineInput {
                salary: 30_000_000,
                taxable_other: 0,
                exempt_other: 0,
                advance: 3_000_000,
                include: true,
            },
        )
        .await
        .unwrap();
    env.db.payroll().post_payroll_run(a, run.id).await.unwrap();
    let r = env
        .db
        .payroll()
        .advance_register(a, date!(2026 - 11 - 30), 30)
        .await
        .unwrap();
    assert_eq!(
        (
            r.rows[0].balance,
            r.rows[0].oldest_date.as_deref(),
            r.rows[0].age_days
        ),
        (2_000_000, Some("2026-10-05"), Some(56))
    );
    let r = env
        .db
        .payroll()
        .advance_register(a, date!(2026 - 11 - 29), 30)
        .await
        .unwrap();
    assert_eq!(r.rows[0].balance, 5_000_000);
    env.db
        .payroll()
        .cancel_payroll_run(
            a,
            run.id,
            &StockCancelInput {
                reason: "Lập nhầm".into(),
                date: Some(date!(2026 - 11 - 30)),
            },
        )
        .await
        .unwrap();
    let r = env
        .db
        .payroll()
        .advance_register(a, date!(2026 - 11 - 30), 30)
        .await
        .unwrap();
    assert_eq!(r.rows[0].balance, 5_000_000);
    env.verify_clean().await;
}

#[tokio::test]
async fn the_advance_register_works_through_the_api() {
    let dir = temp_dir("advreg");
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
    let e = api
        .ok(
            "POST",
            "/api/v1/payroll/employees",
            Some(json!({
                "code": "NV01", "name": "Nhân viên 1", "tax_code": "", "id_number": "", "group": "admin", "pit_mode": "",
                "insured": true, "unemployment": true, "union_member": false, "base_salary": 20_000_000,
                "insurance_salary": 20_000_000, "start_date": "2026-01-05", "note": ""
            })),
        )
        .await;
    let id = e["id"].as_i64().unwrap();

    let v = api
        .ok(
            "POST",
            "/api/v1/payroll/advances",
            Some(json!({ "employee_id": id, "date": "2026-11-02", "amount": 4_000_000, "account": "111", "memo": "Đi công tác" })),
        )
        .await;
    assert_eq!(
        (v["amount"].as_i64(), v["balance"].as_i64()),
        (Some(4_000_000), Some(4_000_000))
    );
    let r = api
        .ok(
            "GET",
            "/api/v1/payroll/advances?date=2026-11-30&overdue_days=20",
            None,
        )
        .await;
    assert_eq!(
        (
            r["rows"][0]["code"].as_str(),
            r["rows"][0]["balance"].as_i64(),
            r["rows"][0]["age_days"].as_i64(),
            r["rows"][0]["overdue"].as_bool(),
            r["total"].as_i64(),
            r["overdue_total"].as_i64()
        ),
        (
            Some("NV01"),
            Some(4_000_000),
            Some(28),
            Some(true),
            Some(4_000_000),
            Some(4_000_000)
        )
    );
    let v = api
        .ok(
            "POST",
            "/api/v1/payroll/advances/refund",
            Some(json!({ "employee_id": id, "date": "2026-11-10", "amount": 1_500_000, "account": "111" })),
        )
        .await;
    assert_eq!(v["balance"], 2_500_000);
    let (s, v) = api
        .call(
            "POST",
            "/api/v1/payroll/advances/refund",
            Some(json!({ "employee_id": id, "date": "2026-11-11", "amount": 9_000_000, "account": "111" })),
        )
        .await;
    assert_eq!(
        (s, v["code"].as_str()),
        (StatusCode::CONFLICT, Some("advance_over_balance"))
    );
    for path in [
        "/api/v1/payroll/advances?date=hôm-nay",
        "/api/v1/payroll/advances?overdue_days=abc",
        "/api/v1/payroll/advances?overdue_days=0",
    ] {
        let (s, v) = api.call("GET", path, None).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{path}: {v}");
    }
    let anon = Api {
        app: api.app.clone(),
        token: String::new(),
    };
    let (s, _) = anon.call("GET", "/api/v1/payroll/advances", None).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
}
