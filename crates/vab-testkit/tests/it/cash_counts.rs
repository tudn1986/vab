use super::common::Api;
use axum::http::StatusCode;
use serde_json::json;
use time::macros::date;
use vab_app::cashcount::{CashCancelInput, CashCountInput, DenomLine};
use vab_domain::workflow::WorkflowAction;
use vab_reports::books::{BookOptions, general_ledger};
use vab_reports::cashbook::cash_book;
use vab_testkit::*;

fn denom(denom: i64, qty: i64) -> DenomLine {
    DenomLine { denom, qty }
}

fn count(d: time::Date) -> CashCountInput {
    CashCountInput {
        date: d,
        gl_account: "111".into(),
        denominations: vec![denom(200_000, 10), denom(500_000, 15)],
        other_amount: 100_000,
        surplus_account: None,
        shortage_account: None,
        counter: "Nguyễn Văn A".into(),
        treasurer: "Trần Thị B".into(),
        accountant: "Lê Văn C".into(),
        explanation: String::new(),
        resolution: String::new(),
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

fn cancel(reason: &str) -> CashCancelInput {
    CashCancelInput {
        reason: reason.into(),
        date: None,
    }
}

async fn cash_balance(env: &TestEnv, to: time::Date) -> i64 {
    let snap = env.db.ledger_snapshot().await.unwrap();
    let g = general_ledger(
        &snap,
        "111",
        date!(2026 - 01 - 01),
        to,
        BookOptions::default(),
    )
    .await
    .unwrap();
    g.close_debit - g.close_credit
}

#[tokio::test]
async fn a_draft_adds_up_the_denominations_and_numbers_the_count() {
    let env = env().await;
    post(&env, date!(2026 - 03 - 02), "111", "3388", 10_000_000).await;
    let svc = env.db.cash_counts();
    let v = svc
        .add_cash_count(&env.admin, &count(date!(2026 - 03 - 31)))
        .await
        .unwrap();
    assert_eq!(v.count_no, "KKQ2026-0001");
    assert_eq!(v.status, "draft");
    assert_eq!(v.counted, 9_600_000);
    assert_eq!(v.book_balance, 10_000_000);
    assert_eq!(v.difference, -400_000, "thiếu 400.000");
    assert_eq!(v.denominations[0].denom, 500_000, "mệnh giá lớn trước");
    assert_eq!(
        (v.surplus_account.as_str(), v.shortage_account.as_str()),
        ("3381", "1381")
    );
    assert!(v.voucher_id.is_none() && !v.stale);
    let second = svc
        .add_cash_count(&env.admin, &count(date!(2026 - 04 - 30)))
        .await
        .unwrap();
    assert_eq!(second.count_no, "KKQ2026-0002");

    let mut i = count(date!(2026 - 03 - 31));
    i.denominations = vec![denom(500_000, 20)];
    i.other_amount = 0;
    let up = svc.update_cash_count(&env.admin, v.id, &i).await.unwrap();
    assert_eq!((up.counted, up.difference), (10_000_000, 0));
    assert_eq!(up.count_no, "KKQ2026-0001", "cùng năm giữ số");
    let (all, one) = (
        svc.list_cash_counts(&env.admin, None, None).await.unwrap(),
        svc.list_cash_counts(&env.admin, Some(date!(2026 - 04 - 01)), None)
            .await
            .unwrap(),
    );
    assert_eq!((all.len(), one.len()), (2, 1));
    let b = svc
        .cash_book_balance(&env.admin, "111", date!(2026 - 03 - 31))
        .await
        .unwrap();
    assert_eq!(b.balance, 10_000_000);
}

#[tokio::test]
async fn bad_input_is_refused_before_anything_is_saved() {
    let env = env().await;
    let svc = env.db.cash_counts();
    let d = date!(2026 - 03 - 31);
    let mut cases: Vec<(&str, CashCountInput)> = Vec::new();
    let mut i = count(d);
    i.denominations = vec![denom(300_000, 1)];
    cases.push(("mệnh giá lạ", i));
    let mut i = count(d);
    i.denominations = vec![denom(500_000, 0)];
    cases.push(("số tờ 0", i));
    let mut i = count(d);
    i.denominations = vec![denom(500_000, 1), denom(500_000, 2)];
    cases.push(("mệnh giá hai lần", i));
    let mut i = count(d);
    i.other_amount = -1;
    cases.push(("số tiền âm", i));
    let mut i = count(d);
    i.denominations = vec![denom(500_000, 1_000_000_000)];
    i.other_amount = 600_000_000_000_000;
    cases.push(("quá 10^15", i));
    let mut i = count(d);
    i.gl_account = "112".into();
    cases.push(("không phải tiền mặt", i));
    let mut i = count(d);
    i.gl_account = "11199".into();
    cases.push(("tài khoản không có", i));
    let mut i = count(d);
    i.surplus_account = Some("1111".into());
    cases.push(("TK thừa là tiền mặt", i));
    let mut i = count(d);
    i.shortage_account = Some("99999".into());
    cases.push(("TK thiếu không có", i));
    let mut i = count(d);
    i.counter = "x".repeat(121);
    cases.push(("tên dài", i));
    let mut i = count(d);
    i.explanation = "y".repeat(1001);
    cases.push(("nguyên nhân dài", i));
    for (why, i) in cases {
        let e = svc.add_cash_count(&env.admin, &i).await.unwrap_err();
        assert_eq!(e.code, "invalid_input", "{why}: {}", e.message_vi);
    }
    assert!(
        svc.list_cash_counts(&env.admin, None, None)
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        svc.get_cash_count(&env.admin, 99).await.unwrap_err().code,
        "not_found"
    );
}

#[tokio::test]
async fn confirming_a_shortage_posts_dr_1381_cr_cash_and_cancelling_reverses_it() {
    let env = env().await;
    post(&env, date!(2026 - 03 - 02), "111", "3388", 10_000_000).await;
    let svc = env.db.cash_counts();
    let c = svc
        .add_cash_count(&env.admin, &count(date!(2026 - 03 - 31)))
        .await
        .unwrap();
    let ok = svc.confirm_cash_count(&env.admin, c.id).await.unwrap();
    assert_eq!(ok.status, "confirmed");
    assert_eq!((ok.book_balance, ok.difference), (10_000_000, -400_000));
    let vno = ok.voucher_no.clone().expect("có chứng từ");
    assert!(ok.confirmed_by.is_some() && !ok.stale);
    assert_eq!(
        cash_balance(&env, date!(2026 - 03 - 31)).await,
        9_600_000,
        "quỹ khớp số đếm"
    );
    let snap = env.db.ledger_snapshot().await.unwrap();
    let g = general_ledger(
        &snap,
        "1381",
        date!(2026 - 03 - 01),
        date!(2026 - 03 - 31),
        BookOptions::default(),
    )
    .await
    .unwrap();
    assert_eq!(g.period_debit, 400_000);

    assert_eq!(
        svc.update_cash_count(&env.admin, c.id, &count(date!(2026 - 03 - 31)))
            .await
            .unwrap_err()
            .code,
        "cash_count_not_draft"
    );
    assert_eq!(
        svc.confirm_cash_count(&env.admin, c.id)
            .await
            .unwrap_err()
            .code,
        "cash_count_not_draft"
    );
    let vid = ok.voucher_id.unwrap();
    let e = env
        .db
        .voucher_action(&env.admin, vid, WorkflowAction::Cancel, "sai", None)
        .await
        .unwrap_err();
    assert_eq!(e.code, "owned_by_module", "chứng từ thuộc biên bản kiểm kê");

    post(&env, date!(2026 - 03 - 30), "111", "3388", 1_000).await;
    assert!(svc.get_cash_count(&env.admin, c.id).await.unwrap().stale);

    assert_eq!(
        svc.cancel_cash_count(&env.admin, c.id, &cancel("  "))
            .await
            .unwrap_err()
            .code,
        "reason_required"
    );
    let gone = svc
        .cancel_cash_count(&env.admin, c.id, &cancel("đếm nhầm"))
        .await
        .unwrap();
    assert_eq!(gone.status, "cancelled");
    assert_eq!(gone.cancel_reason, "đếm nhầm");
    assert_eq!(cash_balance(&env, date!(2026 - 03 - 31)).await, 10_001_000);
    assert_eq!(
        svc.cancel_cash_count(&env.admin, c.id, &cancel("lại"))
            .await
            .unwrap_err()
            .code,
        "cash_count_cancelled"
    );
    assert!(!vno.is_empty());
}

#[tokio::test]
async fn a_surplus_posts_dr_cash_cr_3381_and_equal_counts_make_no_voucher() {
    let env = env().await;
    post(&env, date!(2026 - 03 - 02), "111", "3388", 9_000_000).await;
    let svc = env.db.cash_counts();
    let c = svc
        .add_cash_count(&env.admin, &count(date!(2026 - 03 - 31)))
        .await
        .unwrap();
    assert_eq!(c.difference, 600_000);
    let ok = svc.confirm_cash_count(&env.admin, c.id).await.unwrap();
    assert!(ok.voucher_no.is_some());
    assert_eq!(cash_balance(&env, date!(2026 - 03 - 31)).await, 9_600_000);
    let snap = env.db.ledger_snapshot().await.unwrap();
    let g = general_ledger(
        &snap,
        "3381",
        date!(2026 - 03 - 01),
        date!(2026 - 03 - 31),
        BookOptions::default(),
    )
    .await
    .unwrap();
    assert_eq!(g.period_credit, 600_000);

    let mut i = count(date!(2026 - 04 - 15));
    i.denominations = vec![denom(500_000, 19), denom(100_000, 1)];
    i.other_amount = 0;
    let eq = svc.add_cash_count(&env.admin, &i).await.unwrap();
    assert_eq!(eq.difference, 0);
    let done = svc.confirm_cash_count(&env.admin, eq.id).await.unwrap();
    assert_eq!(done.status, "confirmed");
    assert!(done.voucher_id.is_none());
    let before = cash_balance(&env, date!(2026 - 04 - 30)).await;
    svc.cancel_cash_count(&env.admin, eq.id, &cancel("nhập sai ngày"))
        .await
        .unwrap();
    assert_eq!(cash_balance(&env, date!(2026 - 04 - 30)).await, before);

    let d = svc
        .add_cash_count(&env.admin, &count(date!(2026 - 05 - 31)))
        .await
        .unwrap();
    let gone = svc
        .cancel_cash_count(&env.admin, d.id, &cancel("không dùng"))
        .await
        .unwrap();
    assert!(gone.voucher_id.is_none() && gone.status == "cancelled");
}

#[tokio::test]
async fn only_whoever_may_post_can_confirm() {
    let env = env().await;
    post(&env, date!(2026 - 03 - 02), "111", "3388", 5_000_000).await;
    let svc = env.db.cash_counts();
    let c = svc
        .add_cash_count(&env.admin, &count(date!(2026 - 03 - 31)))
        .await
        .unwrap();
    let tq = env.user("thuquy", &["TQ"], false).await;
    assert_eq!(
        svc.list_cash_counts(&tq, None, None).await.unwrap().len(),
        1
    );
    assert_eq!(
        svc.add_cash_count(&tq, &count(date!(2026 - 03 - 31)))
            .await
            .unwrap_err()
            .code,
        "forbidden"
    );
    assert_eq!(
        svc.confirm_cash_count(&tq, c.id).await.unwrap_err().code,
        "forbidden"
    );
    let tt = env.user("thanhtoan", &["KTTT"], false).await;
    let mine = svc
        .add_cash_count(&tt, &count(date!(2026 - 03 - 31)))
        .await
        .unwrap();
    svc.update_cash_count(&tt, mine.id, &count(date!(2026 - 03 - 31)))
        .await
        .unwrap();
    assert_eq!(
        svc.confirm_cash_count(&tt, mine.id).await.unwrap_err().code,
        "forbidden"
    );
    let xem = env.user("xem", &["XEM"], false).await;
    assert!(svc.get_cash_count(&xem, c.id).await.is_ok());
    assert_eq!(
        svc.cancel_cash_count(&xem, c.id, &cancel("x"))
            .await
            .unwrap_err()
            .code,
        "forbidden"
    );
    assert_eq!(cash_balance(&env, date!(2026 - 03 - 31)).await, 5_000_000);
    let ktt = env.user("ktt", &["KTT"], true).await;
    assert_eq!(
        svc.confirm_cash_count(&ktt, c.id).await.unwrap().status,
        "confirmed"
    );
    assert_eq!(
        svc.cancel_cash_count(&tt, c.id, &cancel("x"))
            .await
            .unwrap_err()
            .code,
        "forbidden"
    );
}

#[tokio::test]
async fn the_cash_book_has_a_running_balance_daily_balances_and_ties_to_the_ledger() {
    let env = env().await;
    post(&env, date!(2026 - 02 - 10), "111", "3388", 50_000_000).await;
    post(&env, date!(2026 - 03 - 05), "6428", "111", 8_000_000).await;
    post(&env, date!(2026 - 03 - 05), "111", "3388", 3_000_000).await;
    post(&env, date!(2026 - 03 - 20), "6428", "111", 60_000_000).await;
    let (from, to) = (date!(2026 - 03 - 01), date!(2026 - 03 - 31));
    let snap = env.db.ledger_snapshot().await.unwrap();
    let b = cash_book(&snap, "111", from, to, BookOptions::default())
        .await
        .unwrap();
    assert_eq!(b.opening, 50_000_000);
    assert_eq!(b.rows.len(), 3);
    assert_eq!(b.rows[0].balance, 42_000_000);
    assert_eq!(b.rows[1].balance, 45_000_000);
    assert_eq!(b.rows[2].balance, -15_000_000);
    assert_eq!((b.total_receipt, b.total_payment), (3_000_000, 68_000_000));
    assert_eq!(b.closing, -15_000_000);
    assert_eq!(b.days.len(), 2, "hai ngày có phát sinh");
    assert_eq!(
        (b.days[0].receipt, b.days[0].payment, b.days[0].closing),
        (3_000_000, 8_000_000, 45_000_000)
    );
    assert_eq!(b.days[1].closing, -15_000_000);
    assert_eq!(b.negative_days, vec!["2026-03-20".to_owned()]);
    let g = general_ledger(&snap, "111", from, to, BookOptions::default())
        .await
        .unwrap();
    assert_eq!(b.closing, g.close_debit - g.close_credit);
    assert_eq!(
        cash_book(&snap, "112", from, to, BookOptions::default())
            .await
            .unwrap_err()
            .code,
        "invalid_input"
    );
}

#[tokio::test]
async fn the_api_runs_the_count_end_to_end_and_exports_excel() {
    let api = Api::setup("cash_counts").await;
    let v = api
        .json(
            "POST",
            "/api/v1/vouchers",
            Some(json!({
                "voucher_type": "PKT", "voucher_date": "2026-03-02", "posting_date": "2026-03-02", "memo": "Góp vốn",
                "lines": [{ "debit_code": "111", "credit_code": "3388", "amount": 10_000_000 }]
            })),
        )
        .await
        .1;
    let vid = v["voucher"]["id"].as_str().unwrap();
    api.ok(
        "POST",
        &format!("/api/v1/vouchers/{vid}/actions/self_post"),
        None,
    )
    .await;
    let bal = api
        .ok(
            "GET",
            "/api/v1/cash-counts/book-balance?gl_account=111&date=2026-03-31",
            None,
        )
        .await;
    assert_eq!(bal["balance"], 10_000_000);
    let (s, e) = api
        .json(
            "GET",
            "/api/v1/cash-counts/book-balance?gl_account=112&date=2026-03-31",
            None,
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{e}");

    let body = json!({
        "date": "2026-03-31", "gl_account": "111",
        "denominations": [{ "denom": 500000, "qty": 19 }, { "denom": 100000, "qty": 4 }],
        "other_amount": 0, "counter": "A", "treasurer": "B", "accountant": "C",
        "explanation": "Chi nhầm chưa lập phiếu"
    });
    let c = api
        .ok("POST", "/api/v1/cash-counts", Some(body.clone()))
        .await;
    assert_eq!(c["counted"], 9_900_000);
    assert_eq!(c["difference"], -100_000);
    let id = c["id"].as_i64().unwrap();
    let c = api
        .ok("POST", &format!("/api/v1/cash-counts/{id}/confirm"), None)
        .await;
    assert_eq!(c["status"], "confirmed");
    assert!(c["voucher_no"].is_string());
    let (s, e) = api
        .json("PUT", &format!("/api/v1/cash-counts/{id}"), Some(body))
        .await;
    assert_eq!(s, StatusCode::CONFLICT, "{e}");
    assert_eq!(e["code"], "cash_count_not_draft");

    let list = api
        .ok(
            "GET",
            "/api/v1/cash-counts?from=2026-03-01&to=2026-03-31",
            None,
        )
        .await;
    assert_eq!(list.as_array().unwrap().len(), 1);
    let (s, xlsx, _) = api
        .bytes("GET", &format!("/api/v1/cash-counts/{id}/export"), None)
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(&xlsx[..2], b"PK");

    let q = "gl_account=111&from=2026-03-01&to=2026-03-31";
    let book = api
        .ok("GET", &format!("/api/v1/reports/cash-book?{q}"), None)
        .await;
    assert_eq!(book["closing"], 9_900_000, "sau điều chỉnh quỹ khớp số đếm");
    assert_eq!(book["rows"].as_array().unwrap().len(), 2);
    let (s, xlsx, _) = api
        .bytes(
            "GET",
            &format!("/api/v1/reports/export/cash-book?{q}"),
            None,
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(&xlsx[..2], b"PK");
    let (s, _) = api
        .json(
            "GET",
            "/api/v1/reports/cash-book?from=2026-03-01&to=2026-03-31",
            None,
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    let c = api
        .ok(
            "POST",
            &format!("/api/v1/cash-counts/{id}/cancel"),
            Some(json!({ "reason": "đếm lại" })),
        )
        .await;
    assert_eq!(c["status"], "cancelled");
    let book = api
        .ok("GET", &format!("/api/v1/reports/cash-book?{q}"), None)
        .await;
    assert_eq!(book["closing"], 10_000_000);
}
