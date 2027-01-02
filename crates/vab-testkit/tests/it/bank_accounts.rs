use super::common::Api;
use axum::http::StatusCode;
use serde_json::json;
use time::macros::date;
use vab_app::bankacct::{BankAccountRow, NewBankAccountInput, UpdateBankAccountInput};
use vab_app::input::NewAccountInput;
use vab_reports::books::{BookOptions, general_ledger};
use vab_reports::deposit::{deposit_book, deposit_summary};
use vab_testkit::*;

fn input(code: &str, gl: &str) -> NewBankAccountInput {
    NewBankAccountInput {
        code: code.into(),
        bank_name: "Vietcombank".into(),
        branch: "Thái Nguyên".into(),
        number: "0011004123456".into(),
        holder: "CÔNG TY".into(),
        gl_account: gl.into(),
        note: String::new(),
    }
}

async fn two_children(env: &TestEnv) {
    let parent = env.account("112").await;
    for (code, name) in [("1121", "VCB 001"), ("1122", "BIDV 002")] {
        env.db
            .catalog_ops()
            .add_account(
                &env.admin,
                &NewAccountInput {
                    move_balance: None,
                    code: code.into(),
                    name: name.into(),
                    parent,
                    policy_note: String::new(),
                },
            )
            .await
            .unwrap();
    }
}

async fn post(env: &TestEnv, d: time::Date, debit: &str, credit: &str, amount: i64) {
    env.db
        .save_and_post(
            &env.admin,
            &voucher("PKT", d, vec![line(debit, credit, amount)]),
            None,
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn a_bank_account_points_at_one_free_leaf_deposit_account() {
    let env = env().await;
    let a = &env.admin;
    let svc = env.db.bank_accounts();
    two_children(&env).await;
    let e = svc
        .add_bank_account(a, &input("TH", "112"))
        .await
        .unwrap_err();
    assert_eq!(
        e.code, "invalid_bank_account",
        "TK tổng hợp còn tài khoản con"
    );
    let first = svc
        .add_bank_account(a, &input("VCB", "1121"))
        .await
        .unwrap();
    assert!(first.active);
    assert_eq!(first.gl_account, "1121");
    let e = svc
        .add_bank_account(a, &input("VCB2", "1121"))
        .await
        .unwrap_err();
    assert_eq!(e.code, "bank_account_gl_used", "một TK sổ chỉ gắn một lần");
    let e = svc
        .add_bank_account(a, &input("vcb", "1122"))
        .await
        .unwrap_err();
    assert_eq!(
        e.code, "bank_account_exists",
        "mã không phân biệt hoa thường"
    );
    for (gl, why) in [
        ("111", "không phải 112x"),
        ("11299", "không có trong hệ thống"),
        ("", "trống"),
    ] {
        let e = svc.add_bank_account(a, &input("X", gl)).await.unwrap_err();
        assert_eq!(e.code, "invalid_bank_account", "{why}");
    }
    svc.set_bank_account_active(a, first.id, false)
        .await
        .unwrap();
    let e = svc
        .add_bank_account(a, &input("VCB3", "1121"))
        .await
        .unwrap_err();
    assert_eq!(
        e.code, "bank_account_gl_used",
        "ngừng dùng không giải phóng TK sổ"
    );

    for bad in ["", "12 34", "ab#c", &"1".repeat(31)] {
        let mut i = input("N1", "1122");
        i.number = bad.into();
        assert_eq!(
            svc.add_bank_account(a, &i).await.unwrap_err().code,
            "invalid_input",
            "{bad:?}"
        );
    }
    for bad in ["", "a b", &"x".repeat(21)] {
        assert_eq!(
            svc.add_bank_account(a, &input(bad, "1122"))
                .await
                .unwrap_err()
                .code,
            "invalid_input",
            "{bad:?}"
        );
    }

    let b = svc
        .add_bank_account(a, &input("BIDV", "1122"))
        .await
        .unwrap();
    let up = svc
        .update_bank_account(
            a,
            b.id,
            &UpdateBankAccountInput {
                bank_name: "  BIDV  ".into(),
                branch: String::new(),
                number: "123-456".into(),
                holder: String::new(),
                note: "tài khoản lương".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!((up.code.as_str(), up.gl_account.as_str()), ("BIDV", "1122"));
    assert_eq!(
        (up.bank_name.as_str(), up.number.as_str()),
        ("BIDV", "123-456")
    );
    assert_eq!(svc.list_bank_accounts(a).await.unwrap().len(), 2);
}

#[tokio::test]
async fn a_viewer_may_list_but_not_change_the_catalog() {
    let env = env().await;
    env.db
        .bank_accounts()
        .add_bank_account(&env.admin, &input("VCB", "112"))
        .await
        .unwrap();
    let viewer = env.user("xem", &["XEM"], false).await;
    assert_eq!(
        env.db
            .bank_accounts()
            .list_bank_accounts(&viewer)
            .await
            .unwrap()
            .len(),
        1
    );
    let e = env
        .db
        .bank_accounts()
        .add_bank_account(&viewer, &input("X", "112"))
        .await
        .unwrap_err();
    assert_eq!(e.code, "forbidden");
}

fn by_code<'a>(l: &'a [BankAccountRow], code: &str) -> &'a BankAccountRow {
    l.iter().find(|a| a.code == code).unwrap()
}

#[tokio::test]
async fn the_deposit_book_has_a_running_balance_and_ties_to_the_ledger() {
    let env = env().await;
    two_children(&env).await;
    let svc = env.db.bank_accounts();
    svc.add_bank_account(&env.admin, &input("VCB", "1121"))
        .await
        .unwrap();
    let list = svc.list_bank_accounts(&env.admin).await.unwrap();
    let vcb = by_code(&list, "VCB");

    post(&env, date!(2026 - 02 - 05), "1121", "3388", 100_000_000).await;
    post(&env, date!(2026 - 02 - 06), "1122", "3388", 40_000_000).await;
    post(&env, date!(2026 - 03 - 10), "6428", "1121", 30_000_000).await;
    post(&env, date!(2026 - 03 - 20), "1121", "3388", 10_000_000).await;

    let (from, to) = (date!(2026 - 03 - 01), date!(2026 - 03 - 31));
    let snap = env.db.ledger_snapshot().await.unwrap();
    let book = deposit_book(&snap, vcb, from, to, BookOptions::default())
        .await
        .unwrap();
    assert_eq!(book.opening, 100_000_000);
    assert_eq!(book.rows.len(), 2);
    assert_eq!(book.rows[0].credit, 30_000_000);
    assert_eq!(book.rows[0].balance, 70_000_000);
    assert_eq!(book.rows[0].contra_code.as_deref(), Some("6428"));
    assert_eq!(book.rows[1].debit, 10_000_000);
    assert_eq!(book.rows[1].balance, 80_000_000);
    assert_eq!(
        (book.total_debit, book.total_credit),
        (10_000_000, 30_000_000)
    );
    assert_eq!(book.closing, 80_000_000);
    let g = general_ledger(&snap, "1121", from, to, BookOptions::default())
        .await
        .unwrap();
    assert_eq!(book.closing, g.close_debit - g.close_credit);
    let empty = deposit_book(
        &snap,
        vcb,
        date!(2026 - 06 - 01),
        date!(2026 - 06 - 30),
        BookOptions::default(),
    )
    .await
    .unwrap();
    assert!(empty.rows.is_empty());
    assert_eq!((empty.opening, empty.closing), (80_000_000, 80_000_000));

    let sum = deposit_summary(&snap, &list, from, to, BookOptions::default())
        .await
        .unwrap();
    assert_eq!(sum.rows.len(), 1);
    assert_eq!(sum.rows[0].closing, 80_000_000);
    assert_eq!(
        (sum.rest.opening, sum.rest.closing),
        (40_000_000, 40_000_000)
    );
    assert_eq!(sum.total.closing, 120_000_000);
    let all = general_ledger(&snap, "112", from, to, BookOptions::default())
        .await
        .unwrap();
    assert_eq!(sum.total.closing, all.close_debit - all.close_credit);
    assert_eq!(sum.total.opening, 140_000_000);
    assert_eq!(
        sum.rows[0].opening + sum.rest.opening,
        sum.total.opening,
        "mở đầu: từng phần cộng lại bằng tổng"
    );
}

#[tokio::test]
async fn a_disabled_bank_account_without_figures_leaves_the_summary() {
    let env = env().await;
    two_children(&env).await;
    let svc = env.db.bank_accounts();
    let a = svc
        .add_bank_account(&env.admin, &input("VCB", "1121"))
        .await
        .unwrap();
    let b = svc
        .add_bank_account(&env.admin, &input("BIDV", "1122"))
        .await
        .unwrap();
    post(&env, date!(2026 - 03 - 02), "1122", "3388", 5_000_000).await;
    svc.set_bank_account_active(&env.admin, a.id, false)
        .await
        .unwrap();
    svc.set_bank_account_active(&env.admin, b.id, false)
        .await
        .unwrap();
    let list = svc.list_bank_accounts(&env.admin).await.unwrap();
    let snap = env.db.ledger_snapshot().await.unwrap();
    let sum = deposit_summary(
        &snap,
        &list,
        date!(2026 - 03 - 01),
        date!(2026 - 03 - 31),
        BookOptions::default(),
    )
    .await
    .unwrap();
    assert_eq!(sum.rows.len(), 1);
    assert_eq!(sum.rows[0].code, "BIDV");
    assert_eq!(sum.rest.closing, 0);
}

#[tokio::test]
async fn the_api_serves_the_catalog_the_book_and_the_excel_files() {
    let api = Api::setup("bank_accounts").await;
    let created = api
        .ok(
            "POST",
            "/api/v1/bank-accounts",
            Some(json!({ "code": "VCB", "bank_name": "Vietcombank", "number": "001100", "gl_account": "112" })),
        )
        .await;
    let id = created["id"].as_str().unwrap().to_owned();
    let (s, v) = api
        .json(
            "POST",
            "/api/v1/bank-accounts",
            Some(json!({ "code": "X", "bank_name": "B", "number": "1", "gl_account": "112" })),
        )
        .await;
    assert_eq!(s, StatusCode::CONFLICT, "{v}");
    assert_eq!(v["code"], "bank_account_gl_used");
    let (s, v) = api
        .json(
            "POST",
            "/api/v1/bank-accounts",
            Some(json!({ "code": "Y", "bank_name": "B", "number": "1", "gl_account": "111" })),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    assert_eq!(v["code"], "invalid_bank_account");
    let list = api.ok("GET", "/api/v1/bank-accounts", None).await;
    assert_eq!(list.as_array().unwrap().len(), 1);

    let (s, v) = api
        .json(
            "POST",
            "/api/v1/vouchers",
            Some(json!({
                "voucher_type": "PKT", "voucher_date": "2026-03-10", "posting_date": "2026-03-10", "memo": "Thu khác",
                "lines": [{ "debit_code": "112", "credit_code": "3388", "amount": 2_000_000 }]
            })),
        )
        .await;
    assert!(s.is_success(), "{s} {v}");
    let vid = v["voucher"]["id"].as_str().unwrap();
    api.ok(
        "POST",
        &format!("/api/v1/vouchers/{vid}/actions/self_post"),
        None,
    )
    .await;
    let q = format!("bank_account={id}&from=2026-03-01&to=2026-03-31");
    let book = api
        .ok("GET", &format!("/api/v1/reports/deposit-book?{q}"), None)
        .await;
    assert_eq!(book["closing"], 2_000_000);
    assert_eq!(book["rows"][0]["balance"], 2_000_000);
    assert_eq!(book["bank_account"]["code"], "VCB");
    let sum = api
        .ok(
            "GET",
            "/api/v1/reports/deposit-summary?from=2026-03-01&to=2026-03-31",
            None,
        )
        .await;
    assert_eq!(sum["total"]["closing"], 2_000_000);
    assert_eq!(sum["rest"]["closing"], 0);
    for kind in ["deposit-book", "deposit-summary"] {
        let (s, body, _) = api
            .bytes("GET", &format!("/api/v1/reports/export/{kind}?{q}"), None)
            .await;
        assert_eq!(s, StatusCode::OK, "{kind}");
        assert_eq!(&body[..2], b"PK");
    }
    let (s, _) = api
        .json(
            "GET",
            "/api/v1/reports/deposit-book?from=2026-03-01&to=2026-03-31",
            None,
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, _) = api
        .json(
            "GET",
            &format!(
                "/api/v1/reports/deposit-book?bank_account={}&from=2026-03-01&to=2026-03-31",
                "0190b3f0-0000-7000-8000-000000000000"
            ),
            None,
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    api.ok(
        "PUT",
        &format!("/api/v1/bank-accounts/{id}/active"),
        Some(json!({ "active": false })),
    )
    .await;
}
