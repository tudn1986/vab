use crate::common::Api;
use axum::http::StatusCode;
use serde_json::{Value, json};
use time::macros::date;
use vab_app::bank::*;
use vab_app::input::{ObjectSplitInput, ObjectSplitPart, UpdateAccountInput};
use vab_store_sqlite::Db;
use vab_testkit::*;

pub(crate) const WITHOUT_0068: [&str; 25] = [
    "DROP INDEX voucher_type_date",
    "DROP TABLE request_log",
    "DROP TABLE user_branch_access",
    "DROP TABLE voucher_flag",
    "DROP TABLE employee_pit_year",
    "DROP TABLE salary_advance_doc",
    "DROP TABLE tax_override",
    "ALTER TABLE advance_settlement DROP COLUMN version",
    "ALTER TABLE payroll_line DROP COLUMN version",
    "ALTER TABLE role DROP COLUMN version",
    "ALTER TABLE company_profile DROP COLUMN version",
    "ALTER TABLE asset DROP COLUMN version",
    "ALTER TABLE order_doc DROP COLUMN version",
    "ALTER TABLE loan_contract DROP COLUMN version",
    "ALTER TABLE deferred_revenue DROP COLUMN version",
    "ALTER TABLE cost_alloc DROP COLUMN version",
    "ALTER TABLE app_user DROP COLUMN all_branches",
    "ALTER TABLE employee DROP COLUMN deduct_elsewhere_from",
    "ALTER TABLE trade_adjust_doc DROP COLUMN source_voucher_id",
    "ALTER TABLE trade_adjust_doc DROP COLUMN source_line",
    "ALTER TABLE trade_adjust_doc DROP COLUMN currency",
    "ALTER TABLE trade_adjust_doc DROP COLUMN exchange_rate",
    "ALTER TABLE trade_adjust_doc DROP COLUMN original_amount",
    "ALTER TABLE trade_adjust_doc DROP COLUMN vat_manual",
    "ALTER TABLE stock_move DROP COLUMN inventory_account_was",
];

pub(crate) const WITHOUT_0073: [&str; 8] = [
    "DROP TABLE fx_reval_line",
    "DROP TABLE fx_reval_run",
    "DROP TABLE fx_reval_skip",
    "DROP TABLE fx_reval_rate",
    "DROP TABLE fx_reval_exclusion",
    "DROP TABLE fx_reval_doc",
    "DROP TABLE fx_closing_rate",
    "ALTER TABLE accounting_settings DROP COLUMN fx_reval_mode",
];

pub(crate) const WITHOUT_0072: [&str; 11] = [
    "DROP TRIGGER ledger_entry_append_only_u",
    "DROP TRIGGER ledger_entry_seal_i",
    "DROP TRIGGER ledger_entry_seal_u",
    "DROP TRIGGER ledger_line_sealed_i",
    "DROP TRIGGER ledger_entry_period_i",
    "DROP TRIGGER ledger_entry_period_void",
    "DROP TRIGGER stock_move_period_i",
    "DROP TRIGGER stock_move_period_u",
    "DROP TRIGGER stock_move_period_d",
    "ALTER TABLE ledger_entry DROP COLUMN sealed",
    r"CREATE TRIGGER ledger_entry_append_only_u BEFORE UPDATE ON ledger_entry
WHEN NOT (
  OLD.voided = 0 AND NEW.voided = 1
  AND NEW.id = OLD.id AND NEW.entry_no = OLD.entry_no AND NEW.kind = OLD.kind
  AND NEW.voucher_id IS OLD.voucher_id AND NEW.voucher_no IS OLD.voucher_no
  AND NEW.period_id = OLD.period_id AND NEW.posting_date = OLD.posting_date
  AND NEW.source = OLD.source AND NEW.source_key = OLD.source_key
  AND NEW.reverses IS OLD.reverses AND NEW.reason = OLD.reason
  AND NEW.posted_by = OLD.posted_by AND NEW.posted_at = OLD.posted_at
)
BEGIN SELECT RAISE(ABORT, 'ledger_append_only'); END",
];

pub(crate) const WITHOUT_0069: [&str; 14] = [
    "ALTER TABLE voucher DROP COLUMN cash_functional",
    "ALTER TABLE loan_contract DROP COLUMN currency",
    "ALTER TABLE loan_contract DROP COLUMN amount_fc",
    "ALTER TABLE loan_installment DROP COLUMN principal_fc",
    "ALTER TABLE loan_voucher DROP COLUMN principal_fc",
    "ALTER TABLE loan_voucher DROP COLUMN accrued_fc",
    "ALTER TABLE loan_voucher DROP COLUMN interest_fc",
    "ALTER TABLE loan_voucher DROP COLUMN rate",
    "ALTER TABLE loan_interest DROP COLUMN amount_fc",
    "ALTER TABLE loan_interest DROP COLUMN rate_fx",
    "ALTER TABLE opening_invoice DROP COLUMN fc_currency",
    "ALTER TABLE opening_invoice DROP COLUMN fc_original",
    "ALTER TABLE opening_invoice DROP COLUMN fc_rate",
    "ALTER TABLE debt_offset DROP COLUMN fc_original",
];
pub(crate) const WITHOUT_0067: [&str; 3] = [
    "DROP TABLE bank_stmt_balance",
    "DROP TABLE einv_skip",
    "DROP TABLE user_pref",
];

async fn post(
    env: &TestEnv,
    ty: &str,
    d: time::Date,
    debit: &str,
    credit: &str,
    amount: i64,
) -> String {
    env.db
        .save_and_post(
            &env.admin,
            &voucher(ty, d, vec![line(debit, credit, amount)]),
            None,
        )
        .await
        .expect("voucher")
        .voucher
        .voucher_no
        .to_string()
}

fn split(kind: &str, d: time::Date, parts: &[(vab_domain::ObjectId, i64)]) -> ObjectSplitInput {
    ObjectSplitInput {
        object_kind: kind.into(),
        date: d,
        parts: parts
            .iter()
            .map(|(object, amount)| ObjectSplitPart {
                object: *object,
                amount: *amount,
            })
            .collect(),
    }
}

#[tokio::test]
async fn an_untracked_balance_is_shared_out_before_objects_are_tracked() {
    let env = env().await;
    let a = &env.admin;
    let svc = env.db.catalog_ops();
    post(&env, "PKT", date!(2026 - 03 - 05), "1388", "111", 1_000_000).await;
    post(&env, "PKT", date!(2026 - 03 - 10), "111", "1388", 100_000).await;
    let acc = env.account("1388").await;
    let (e1, e2) = (
        env.object("NV1", "employee").await,
        env.object("NV2", "employee").await,
    );
    let nets = env.nets().await;
    let upd = UpdateAccountInput {
        name: "Phải thu khác".into(),
        nature: "both".into(),
        is_contra: false,
        object_kind: Some("employee".into()),
        track_fx: false,
        dim_required: vec![],
    };
    assert_eq!(
        svc.update_account(a, acc, &upd).await.unwrap_err().code,
        "account_in_use"
    );

    let v = svc.object_split(a, acc, "employee").await.unwrap();
    assert_eq!(
        (
            v.balance,
            v.lines,
            v.last_date.as_deref(),
            v.blocked.as_str()
        ),
        (900_000, 2, Some("2026-03-10"), "")
    );
    let cus = env.object("KH1", "customer").await;
    for bad in [
        split("employee", date!(2026 - 03 - 31), &[(e1, 600_000)]),
        split(
            "employee",
            date!(2026 - 03 - 08),
            &[(e1, 600_000), (e2, 300_000)],
        ),
        split(
            "employee",
            date!(2026 - 03 - 31),
            &[(e1, 600_000), (cus, 300_000)],
        ),
        split(
            "employee",
            date!(2026 - 03 - 31),
            &[(e1, 600_000), (e1, 300_000)],
        ),
    ] {
        assert_eq!(
            svc.apply_object_split(a, acc, &bad).await.unwrap_err().code,
            "invalid_input"
        );
    }
    assert_eq!(env.nets().await, nets);
    let out = svc
        .apply_object_split(
            a,
            acc,
            &split(
                "employee",
                date!(2026 - 03 - 31),
                &[(e1, 1_000_000), (e2, -100_000)],
            ),
        )
        .await
        .unwrap();
    assert_eq!(out.object_kind.map(|k| k.as_str()), Some("employee"));
    assert_eq!(env.nets().await, nets, "số dư tài khoản không đổi");
    env.verify_clean().await;
    let per: Vec<(String, i64)> = {
        let mut c = env.db.write_conn().await.unwrap();
        sqlx::query_as("SELECT o.code, SUM(b.debit - b.credit) FROM object_balance b JOIN accounting_object o ON o.id = b.object_id WHERE b.account_id = (SELECT id FROM account WHERE code = '1388') GROUP BY o.code ORDER BY o.code")
            .fetch_all(&mut *c).await.unwrap()
    };
    assert_eq!(
        per,
        [("NV1".to_owned(), 1_000_000), ("NV2".to_owned(), -100_000)]
    );
    assert_eq!(
        svc.object_split(a, acc, "employee").await.unwrap().balance,
        0
    );

    let id: Vec<u8> = {
        let mut c = env.db.write_conn().await.unwrap();
        sqlx::query_scalar("SELECT id FROM voucher WHERE source = 'object_split'")
            .fetch_one(&mut *c)
            .await
            .unwrap()
    };
    let vid = vab_domain::VoucherId::from_uuid(uuid_from(&id));
    let unpost = |db: Db, a: vab_domain::permission::Actor| async move {
        db.voucher_action(
            &a,
            vid,
            vab_domain::workflow::WorkflowAction::Unpost,
            "chia lại",
            None,
        )
        .await
    };
    assert_eq!(
        unpost(env.db.clone(), a.clone()).await.unwrap_err().code,
        "object_split_in_use"
    );
    svc.update_account(
        a,
        acc,
        &UpdateAccountInput {
            object_kind: None,
            ..upd.clone()
        },
    )
    .await
    .unwrap();
    env.verify_clean().await;
    unpost(env.db.clone(), a.clone())
        .await
        .expect("bỏ ghi được khi tài khoản không còn theo dõi");
    env.verify_clean().await;
}

fn uuid_from(b: &[u8]) -> uuid::Uuid {
    uuid::Uuid::from_slice(b).unwrap()
}

#[tokio::test]
async fn switching_object_tracking_keeps_the_object_balances_in_step() {
    let env = env().await;
    let a = &env.admin;
    let e1 = env.object("NV1", "employee").await;
    let mut l = line("1388", "111", 500_000);
    l.debit_object = Some(e1);
    env.db
        .save_and_post(a, &voucher("PKT", date!(2026 - 03 - 05), vec![l]), None)
        .await
        .unwrap();
    let acc = env.account("1388").await;
    let upd = |k: Option<&str>| UpdateAccountInput {
        name: "Phải thu khác".into(),
        nature: "both".into(),
        is_contra: false,
        object_kind: k.map(str::to_owned),
        track_fx: false,
        dim_required: vec![],
    };
    for k in [Some("employee"), None, Some("other"), Some("employee")] {
        if k == Some("other") {
            continue;
        }
        env.db
            .catalog_ops()
            .update_account(a, acc, &upd(k))
            .await
            .unwrap();
        env.verify_clean().await;
    }
}

#[tokio::test]
async fn an_ordinary_voucher_still_cannot_use_one_account_on_both_sides() {
    let env = env().await;
    let (c1, c2) = (
        env.object("K1", "customer").await,
        env.object("K2", "customer").await,
    );
    let mut l = line("131", "131", 1_000);
    (l.debit_object, l.credit_object) = (Some(c1), Some(c2));
    let e = env
        .db
        .save_and_post(
            &env.admin,
            &voucher("PKT", date!(2026 - 03 - 05), vec![l]),
            None,
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "invalid_line");
}

#[tokio::test]
async fn vouchers_are_found_by_what_they_do_not_by_their_memo() {
    let api = Api::setup("hoan-thien-loai").await;
    api.ok(
        "POST",
        "/api/v1/objects",
        Some(json!({ "code": "KH1", "name": "Khách 1", "kind": "customer", "tax_code": "" })),
    )
    .await;
    api.ok(
        "POST",
        "/api/v1/objects",
        Some(
            json!({ "code": "NCC1", "name": "Nhà cung cấp 1", "kind": "supplier", "tax_code": "" }),
        ),
    )
    .await;
    let objs = api.ok("GET", "/api/v1/objects", None).await;
    let id = |c: &str| {
        objs.as_array()
            .unwrap()
            .iter()
            .find(|o| o["code"] == c)
            .unwrap()["id"]
            .clone()
    };
    let mk = |ty: &str, memo: &str, lines: Value| json!({ "voucher_type": ty, "voucher_date": "2026-03-05", "posting_date": "2026-03-05", "memo": memo, "lines": lines });
    for b in [
        mk(
            "PT",
            "Rút tiền về quỹ",
            json!([{ "debit_code": "111", "credit_code": "112", "amount": 300_000 }]),
        ),
        mk(
            "PC",
            "Chuyển tiền nội bộ: phí",
            json!([{ "debit_code": "6422", "credit_code": "111", "amount": 5_000 }]),
        ),
        mk(
            "PT",
            "Thu nợ",
            json!([{ "debit_code": "111", "credit_code": "131", "credit_object": id("KH1"), "amount": 700_000 }]),
        ),
        mk(
            "PC",
            "Trả nợ",
            json!([{ "debit_code": "331", "debit_object": id("NCC1"), "credit_code": "111", "amount": 200_000 }]),
        ),
        mk(
            "PT",
            "Thu khác",
            json!([{ "debit_code": "111", "credit_code": "711", "amount": 10_000 }]),
        ),
    ] {
        api.ok("POST", "/api/v1/vouchers", Some(b)).await;
    }
    for (p, memo) in [
        ("transfer", "Rút tiền về quỹ"),
        ("customer_receipt", "Thu nợ"),
        ("supplier_payment", "Trả nợ"),
    ] {
        let v = api
            .ok("GET", &format!("/api/v1/vouchers?purpose={p}"), None)
            .await;
        let rows = v.as_array().unwrap();
        assert_eq!(
            rows.iter()
                .map(|r| r["memo"].as_str().unwrap())
                .collect::<Vec<_>>(),
            [memo],
            "{p}"
        );
        let g = api
            .ok("GET", &format!("/api/v1/vouchers/grid?purpose={p}"), None)
            .await;
        assert_eq!(g["rows"].as_array().unwrap().len(), 1, "{p}: {g}");
    }
    let (s, _) = api.json("GET", "/api/v1/vouchers?purpose=la", None).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn the_statement_balance_is_compared_with_the_book() {
    let env = env().await;
    let a = &env.admin;
    let svc = env.db.bank();
    let (from, to) = (date!(2026 - 03 - 01), date!(2026 - 03 - 31));
    post(&env, "PKT", date!(2026 - 03 - 05), "112", "111", 1_000_000).await;
    let v = svc.bank_view(a, "112", "", from, to).await.unwrap();
    assert_eq!(
        (
            v.expected_balance,
            v.stmt_balance.is_none(),
            v.balance_difference
        ),
        (1_000_000, true, None)
    );
    post(&env, "PKT", date!(2026 - 03 - 10), "621", "112", 300_000).await;
    post(&env, "PKT", date!(2026 - 03 - 20), "6428", "112", 50_000).await;
    let l = |d, x: &str, n| BankLineInput {
        date: d,
        description: x.into(),
        reference: x.into(),
        amount: n,
    };
    let input = BankImportInput {
        account: "112".into(),
        currency: String::new(),
        lines: vec![
            l(date!(2026 - 03 - 06), "A", 1_000_000),
            l(date!(2026 - 03 - 10), "B", -300_000),
            l(date!(2026 - 03 - 31), "C", -20_000),
            l(date!(2026 - 04 - 01), "D", -50_000),
        ],
    };
    svc.bank_import(a, &input).await.unwrap();
    svc.bank_auto_match(
        a,
        &BankAutoInput {
            account: "112".into(),
            currency: String::new(),
            from,
            to,
            days: Some(3),
        },
    )
    .await
    .unwrap();
    let v = svc.bank_view(a, "112", "", from, to).await.unwrap();
    assert_eq!((v.book_balance, v.expected_balance), (650_000, 680_000));
    let set = |b: Option<i64>| BankStmtBalanceInput {
        account: "112".into(),
        currency: String::new(),
        as_of: to,
        balance: b,
    };
    svc.bank_set_balance(a, &set(Some(675_000))).await.unwrap();
    assert_eq!(
        svc.bank_view(a, "112", "", from, to)
            .await
            .unwrap()
            .balance_difference,
        Some(-5_000)
    );
    svc.bank_set_balance(a, &set(Some(680_000))).await.unwrap();
    svc.bank_auto_match(
        a,
        &BankAutoInput {
            account: "112".into(),
            currency: String::new(),
            from,
            to: date!(2026 - 04 - 30),
            days: Some(20),
        },
    )
    .await
    .unwrap();
    let v = svc.bank_view(a, "112", "", from, to).await.unwrap();
    assert_eq!(
        (
            v.expected_balance,
            v.balance_difference,
            v.stmt_balance.unwrap().balance
        ),
        (680_000, Some(0), 680_000)
    );
    assert_eq!(
        svc.bank_view(a, "112", "", date!(2026 - 04 - 01), date!(2026 - 04 - 30))
            .await
            .unwrap()
            .expected_balance,
        630_000
    );
    svc.bank_set_balance(a, &set(None)).await.unwrap();
    assert!(
        svc.bank_view(a, "112", "", from, to)
            .await
            .unwrap()
            .stmt_balance
            .is_none()
    );
    assert_eq!(
        svc.bank_set_balance(
            a,
            &BankStmtBalanceInput {
                account: "111".into(),
                ..set(Some(1))
            }
        )
        .await
        .unwrap_err()
        .code,
        "invalid_input"
    );
    assert_eq!(
        env.nets().await["112"],
        650_000,
        "chỉ để đối chiếu, không ghi sổ"
    );
}

#[tokio::test]
async fn the_small_core_jobs_over_http() {
    let api = Api::setup("hoan-thien-nho").await;
    for (d, r) in [("2026-03-01", "25000"), ("2026-03-02", "99999")] {
        api.ok(
            "PUT",
            "/api/v1/exchange-rates",
            Some(json!({ "currency": "USD", "date": d, "rate": r })),
        )
        .await;
    }
    api.ok("DELETE", "/api/v1/exchange-rates/USD/2026-03-02", None)
        .await;
    let left = api
        .ok("GET", "/api/v1/exchange-rates?currency=USD", None)
        .await;
    assert_eq!(left.as_array().unwrap().len(), 1);
    assert_eq!(
        api.json("DELETE", "/api/v1/exchange-rates/USD/2026-03-02", None)
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    let v = api
        .ok("GET", "/api/v1/audit/search?q=RATE_deleted", None)
        .await;
    assert_eq!(
        (v["total"].as_i64(), v["rows"][0]["kind"].as_str()),
        (Some(1), Some("rate_deleted")),
        "{v}"
    );
    let all = v["all"].as_i64().unwrap();
    assert!(all > 3 && v["actors"].as_array().unwrap().iter().any(|a| a == "admin"));
    let p1 = api.ok("GET", "/api/v1/audit/search?limit=2", None).await;
    assert_eq!(
        (p1["total"].as_i64(), p1["rows"].as_array().unwrap().len()),
        (Some(all), 2)
    );
    let before = p1["rows"][1]["seq"].as_i64().unwrap();
    let p2 = api
        .ok(
            "GET",
            &format!("/api/v1/audit/search?limit=2&before={before}"),
            None,
        )
        .await;
    assert_eq!(p2["rows"][0]["seq"].as_i64(), Some(before - 1));
    assert_eq!(
        api.ok("GET", "/api/v1/audit/search?to=2020-01-01", None)
            .await["total"],
        0
    );
    assert_eq!(
        api.ok("GET", "/api/v1/audit/search?actor=la", None).await["total"],
        0
    );
    assert_eq!(
        api.ok("GET", "/api/v1/audit/search?q=khongco&kinds=rate_set", None)
            .await["total"],
        2
    );
    let today = vab_domain::dates::business_today().to_string();
    assert_eq!(
        api.ok(
            "GET",
            &format!("/api/v1/audit/search?from={today}&to={today}"),
            None
        )
        .await["total"]
            .as_i64(),
        Some(all),
        "ngày theo giờ Việt Nam"
    );
    api.ok(
        "POST",
        "/api/v1/stock/warehouses",
        Some(json!({ "code": "K1", "name": "Kho" })),
    )
    .await;
    for c in ["H1", "H2"] {
        api.ok("POST", "/api/v1/stock/items", Some(json!({ "code": c, "name": c, "unit": "cái", "method": "moving_average", "inventory_account": "156", "cogs_account": "632" }))).await;
    }
    api.ok(
        "POST",
        "/api/v1/objects",
        Some(json!({ "code": "NCC1", "name": "N", "kind": "supplier", "tax_code": "0100109106" })),
    )
    .await;
    api.ok("POST", "/api/v1/trade/purchases", Some(json!({ "date": "2026-03-10", "partner": "NCC1", "settlement": "credit", "lines": [{ "item": "H1", "warehouse": "K1", "qty": "1", "amount": 1000 }] }))).await;
    let items = api.ok("GET", "/api/v1/stock/items", None).await;
    assert_eq!(
        items
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["has_moves"].as_bool().unwrap())
            .collect::<Vec<_>>(),
        [true, false]
    );
    assert_eq!(api.ok("GET", "/api/v1/me/prefs", None).await, json!({}));
    api.ok(
        "PUT",
        "/api/v1/me/prefs/grid",
        Some(json!({ "value": "{\"a\":1}" })),
    )
    .await;
    assert_eq!(
        api.ok("GET", "/api/v1/me/prefs", None).await["grid"],
        "{\"a\":1}"
    );
    assert_eq!(
        api.json(
            "PUT",
            "/api/v1/me/prefs/grid",
            Some(json!({ "value": "{" }))
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        api.json("PUT", "/api/v1/me/prefs/la", Some(json!({ "value": "1" })))
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    api.ok("PUT", "/api/v1/me/prefs/grid", Some(json!({ "value": "" })))
        .await;
    assert_eq!(api.ok("GET", "/api/v1/me/prefs", None).await, json!({}));
    assert_eq!(
        api.ok("GET", "/api/v1/me/keep-session", None).await["on"],
        false
    );
    api.ok(
        "PUT",
        "/api/v1/settings/app/keep_session",
        Some(json!({ "value": "true" })),
    )
    .await;
    assert_eq!(
        api.ok("GET", "/api/v1/me/keep-session", None).await["on"],
        true
    );
    assert_eq!(
        api.json(
            "PUT",
            "/api/v1/settings/app/keep_session",
            Some(json!({ "value": "1" }))
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    let key = json!([{ "seller_tax_code": "0100109106-001", "series": "1c26tab", "number": "0000012" }, { "seller_tax_code": "0100109106", "series": "1C26TAB", "number": "13" }]);
    assert_eq!(
        api.json(
            "PUT",
            "/api/v1/gdt/skipped",
            Some(json!({ "direction": "purchase", "keys": key, "reason": " " }))
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    api.ok(
        "PUT",
        "/api/v1/gdt/skipped",
        Some(json!({ "direction": "purchase", "keys": [key[0]], "reason": "Chi phí cá nhân" })),
    )
    .await;
    let ask = json!({ "direction": "purchase", "keys": [{ "seller_tax_code": "0100109106", "series": "1C26TAB", "number": "12" }, key[1]] });
    let v = api
        .ok("POST", "/api/v1/gdt/skipped", Some(ask.clone()))
        .await;
    assert_eq!(
        (v[0]["reason"].as_str(), v[1].is_null()),
        (Some("Chi phí cá nhân"), true)
    );
    let sold = json!({ "direction": "sold", "keys": ask["keys"] });
    assert!(
        api.ok("POST", "/api/v1/gdt/skipped", Some(sold)).await[0].is_null(),
        "hướng khác là hóa đơn khác"
    );
    api.ok(
        "PUT",
        "/api/v1/gdt/skipped",
        Some(json!({ "direction": "purchase", "keys": [key[0]], "reason": null })),
    )
    .await;
    assert!(api.ok("POST", "/api/v1/gdt/skipped", Some(ask)).await[0].is_null());
}

#[tokio::test]
async fn booked_invoices_cannot_be_skipped_and_rates_add_up() {
    let api = Api::setup("hoan-thien-thue").await;
    api.ok(
        "POST",
        "/api/v1/objects",
        Some(json!({ "code": "NCC1", "name": "N", "kind": "supplier", "tax_code": "0100109106" })),
    )
    .await;
    api.ok(
        "POST",
        "/api/v1/stock/warehouses",
        Some(json!({ "code": "K1", "name": "Kho" })),
    )
    .await;
    api.ok("POST", "/api/v1/stock/items", Some(json!({ "code": "H1", "name": "H", "unit": "cái", "method": "moving_average", "inventory_account": "156", "cogs_account": "632" }))).await;
    for (no, rate, amount) in [
        ("21", "10", 1_000_000),
        ("22", "8", 500_000),
        ("23", "10", 200_000),
        ("24", "KCT", 70_000),
    ] {
        api.ok("POST", "/api/v1/trade/purchases", Some(json!({ "date": "2026-03-10", "partner": "NCC1", "settlement": "credit",
            "invoice": { "form_no": "1", "series": "C26TAB", "number": no, "date": "2026-03-10" },
            "lines": [{ "item": "H1", "warehouse": "K1", "qty": "1", "amount": amount, "vat_code": rate }] }))).await;
    }
    let v = api
        .ok(
            "GET",
            "/api/v1/reports/vat/invoices?from=2026-03-01&to=2026-03-31&direction=input",
            None,
        )
        .await;
    let rates: Vec<(String, i64, i64, i64)> = v["rates"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["vat_code"].as_str().unwrap().to_owned(),
                r["count"].as_i64().unwrap(),
                r["base"].as_i64().unwrap(),
                r["vat"].as_i64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        rates,
        [
            ("KCT".into(), 1, 70_000, 0),
            ("8".into(), 1, 500_000, 40_000),
            ("10".into(), 2, 1_200_000, 120_000)
        ],
        "{v}"
    );
    assert_eq!(
        rates.iter().map(|r| r.2).sum::<i64>(),
        v["total_base"].as_i64().unwrap()
    );
    assert_eq!(
        rates.iter().map(|r| r.3).sum::<i64>(),
        v["total_vat"].as_i64().unwrap()
    );
    let (s, e) = api.json("PUT", "/api/v1/gdt/skipped", Some(json!({ "direction": "purchase", "reason": "x", "keys": [{ "seller_tax_code": "0100109106", "series": "C26TAB", "number": "21" }] }))).await;
    assert_eq!(
        (s, e["code"].as_str()),
        (StatusCode::CONFLICT, Some("einv_booked")),
        "{e}"
    );
}

#[tokio::test]
async fn the_payroll_file_reads_the_employee_catalog() {
    let api = Api::setup("hoan-thien-luong").await;
    api.ok(
        "POST",
        "/api/v1/objects",
        Some(json!({ "code": "NV1", "name": "Người một", "kind": "employee", "tax_code": "" })),
    )
    .await;
    api.ok("POST", "/api/v1/payroll/employees", Some(json!({ "code": "NV1", "name": "Người một", "group": "admin", "insured": false, "unemployment": false, "base_salary": 5_000_000, "start_date": "2026-01-01" }))).await;
    let get = || async { api.ok("GET", "/api/v1/payroll/employees", None).await[0].clone() };
    let e = get().await;
    assert_eq!(
        (
            e["position"].as_str(),
            e["department"].as_str(),
            e["catalog_active"].as_bool()
        ),
        (Some(""), Some(""), Some(true)),
        "{e}"
    );
    api.ok(
        "POST",
        "/api/v1/dimensions",
        Some(json!({ "kind": "department", "code": "PKT", "name": "Phòng Kế toán", "note": "" })),
    )
    .await;
    api.ok(
        "PUT",
        "/api/v1/catalog/ext/object/NV1",
        Some(json!({ "data": { "position": "Kế toán viên", "dept": "PKT" } })),
    )
    .await;
    let e = get().await;
    assert_eq!(
        (e["position"].as_str(), e["department_name"].as_str()),
        (Some("Kế toán viên"), Some("Phòng Kế toán")),
        "{e}"
    );
    let n = api.ok("GET", "/api/v1/objects", None).await;
    assert_eq!(
        n.as_array()
            .unwrap()
            .iter()
            .filter(|o| o["code"] == "NV1")
            .count(),
        1,
        "không sinh thêm đối tượng"
    );
}

#[tokio::test]
async fn files_at_64_65_and_66_reach_67_with_nothing_changed() {
    for from in [64, 65, 66] {
        let env = env().await;
        let e1 = env.object("KH1", "customer").await;
        let mut l = line("131", "511", 1_000_000);
        l.debit_object = Some(e1);
        env.db
            .save_and_post(
                &env.admin,
                &voucher("PKT", date!(2026 - 03 - 05), vec![l]),
                None,
            )
            .await
            .unwrap();
        post(&env, "PKT", date!(2026 - 03 - 06), "112", "111", 5_000_000).await;
        let nets = env.nets().await;
        {
            let mut c = env.db.write_conn().await.unwrap();
            let mut all: Vec<&str> = WITHOUT_0073.to_vec();
            all.extend(WITHOUT_0072);
            all.extend(WITHOUT_0069);
            all.extend(WITHOUT_0068);
            all.extend(WITHOUT_0067);
            if from < 66 {
                all.push("DROP TABLE stock_doc_line_source");
            }
            if from < 65 {
                all.extend(crate::issue_links::WITHOUT_0065);
            }
            for sql in all {
                sqlx::query(sqlx::AssertSqlSafe(sql.to_owned()))
                    .execute(&mut *c)
                    .await
                    .unwrap();
            }
            sqlx::query("UPDATE meta SET value = ?1 WHERE key = 'schema_version'")
                .bind(from.to_string())
                .execute(&mut *c)
                .await
                .unwrap();
        }
        env.db.close().await;
        let db = Db::open_file(&env.dir.join("test.vab"))
            .await
            .unwrap_or_else(|e| panic!("{from}: {e:?}"));
        let mut c = db.write_conn().await.unwrap();
        let v: String = sqlx::query_scalar("SELECT value FROM meta WHERE key = 'schema_version'")
            .fetch_one(&mut *c)
            .await
            .unwrap();
        assert_eq!(v, vab_store_sqlite::SCHEMA_VERSION.to_string(), "{from}");
        let now: std::collections::HashMap<String, i64> = sqlx::query_as::<_, (String, i64)>(
            "SELECT a.code, SUM(CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END) FROM ledger_line l JOIN account a ON a.id = l.account_id JOIN ledger_entry e ON e.id = l.entry_id WHERE e.voided = 0 GROUP BY a.code",
        )
        .fetch_all(&mut *c)
        .await
        .unwrap()
        .into_iter()
        .collect();
        assert_eq!(now, nets, "{from}: số dư không đổi");
        for q in [
            "SELECT COUNT(*) FROM bank_stmt_balance",
            "SELECT COUNT(*) FROM einv_skip",
            "SELECT COUNT(*) FROM user_pref",
        ] {
            assert_eq!(
                sqlx::query_scalar::<_, i64>(q)
                    .fetch_one(&mut *c)
                    .await
                    .unwrap(),
                0
            );
        }
        drop(c);
        assert!(db.verify().await.unwrap().ok(), "{from}: verify");
        let kept = std::fs::read_dir(vab_store_sqlite::backup::backups_dir(&env.dir))
            .unwrap()
            .any(|f| {
                f.unwrap()
                    .file_name()
                    .to_string_lossy()
                    .contains(&format!("before-migrate-v{from}"))
            });
        assert!(kept, "{from}: có bản sao lưu trước khi lên cấu trúc");
        db.close().await;
    }
}

#[tokio::test]
async fn a_running_answer_can_be_stopped() {
    let slow = axum::Router::new().route(
        "/v1/chat/completions",
        axum::routing::post(|| async {
            tokio::time::sleep(std::time::Duration::from_secs(60)).await;
            axum::Json(json!({}))
        }),
    );
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/v1", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, slow).await.unwrap() });
    let (api, _dir, _secrets) = Api::setup_dirs("hoan-thien-ai").await;
    let mut st = api.ok("GET", "/api/v1/ai/settings", None).await;
    let grants = st["ai_role_grants"].take();
    api.ok("PUT", "/api/v1/ai/settings", Some(json!({ "enabled": true, "provider": "local", "base_url": base, "model": "m", "api_key": "k",
        "monthly_token_quota": 0, "max_drafts_per_turn": 5, "mask_pii": true, "ai_role_grants": grants }))).await;
    let conv = api
        .ok("POST", "/api/v1/ai/conversations", Some(json!({})))
        .await["id"]
        .as_i64()
        .unwrap();
    let turn = api
        .ok(
            "POST",
            &format!("/api/v1/ai/conversations/{conv}/turns"),
            Some(json!({ "text": "chào", "files": [], "context": {} })),
        )
        .await["turn_id"]
        .as_i64()
        .unwrap();
    api.ok("POST", &format!("/api/v1/ai/turns/{turn}/cancel"), None)
        .await;
    let mut t = Value::Null;
    for _ in 0..100 {
        t = api
            .ok("GET", &format!("/api/v1/ai/turns/{turn}"), None)
            .await;
        if t["turn"]["status"] != "running" {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert_eq!(t["turn"]["status"], "error", "{t}");
    assert!(
        t["turn"]["error"].as_str().unwrap().starts_with("Đã dừng"),
        "{t}"
    );
    let c = api
        .ok("GET", &format!("/api/v1/ai/conversations/{conv}"), None)
        .await;
    assert!(
        c["messages"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["text"].as_str().is_some_and(|x| x.starts_with("Đã dừng"))),
        "{c}"
    );
    let (s, v) = api
        .json("POST", &format!("/api/v1/ai/turns/{turn}/cancel"), None)
        .await;
    assert_eq!(
        (s, v["code"].as_str()),
        (StatusCode::CONFLICT, Some("ai_turn_done")),
        "{v}"
    );
}

#[tokio::test]
async fn a_branch_filtered_export_names_its_branch() {
    let api = Api::setup("hoan-thien-chi-nhanh").await;
    api.ok(
        "POST",
        "/api/v1/branches",
        Some(json!({ "code": "CN1", "name": "Chi nhánh 1", "parent": "" })),
    )
    .await;
    let sheet = async |path: &str| {
        let (st, bytes, _) = api.raw("GET", path, "application/json", Vec::new()).await;
        assert_eq!(st, StatusCode::OK, "{path}");
        crate::export::part(&bytes, "xl/sharedStrings.xml")
    };
    let q = "from=2026-03-01&to=2026-03-31";
    assert!(
        !sheet(&format!("/api/v1/reports/export/trial-balance?{q}"))
            .await
            .contains("Phạm vi")
    );
    assert!(
        sheet(&format!(
            "/api/v1/reports/export/trial-balance?{q}&branch=CN1"
        ))
        .await
        .contains("Phạm vi: chi nhánh CN1")
    );
    assert!(
        sheet(&format!(
            "/api/v1/reports/export/trial-balance?{q}&branch=CN1&branch_only=1"
        ))
        .await
        .contains("Phạm vi: chi nhánh CN1 (riêng)")
    );
    assert!(
        !sheet(&format!("/api/v1/reports/export/vat-input?{q}&branch=CN1"))
            .await
            .contains("Phạm vi")
    );
}
