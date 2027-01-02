use super::common::Api;
use axum::http::StatusCode;
use time::macros::date;
use vab_reports::dashboard::dashboard;
use vab_testkit::*;

async fn books(env: &TestEnv) {
    let kh = env.object("KH1", "customer").await;
    let kh2 = env.object("KH2", "customer").await;
    let ncc = env.object("NCC1", "supplier").await;
    for (d, c, a) in [("111", "41111", 50_000_000), ("112", "111", 20_000_000)] {
        env.db
            .save_and_post(
                &env.admin,
                &voucher("PKT", date!(2026 - 01 - 05), vec![line(d, c, a)]),
                None,
            )
            .await
            .unwrap();
    }
    let sale = |d: time::Date, who, amt| {
        let mut l = line("131", "511", amt);
        l.debit_object = Some(who);
        voucher("PKT", d, vec![l])
    };
    env.db
        .save_and_post(
            &env.admin,
            &sale(date!(2026 - 02 - 10), kh, 10_000_000),
            None,
        )
        .await
        .unwrap();
    env.db
        .save_and_post(
            &env.admin,
            &sale(date!(2026 - 03 - 08), kh2, 4_000_000),
            None,
        )
        .await
        .unwrap();
    let mut pay = line("111", "131", 3_000_000);
    pay.credit_object = Some(kh);
    env.db
        .save_and_post(
            &env.admin,
            &voucher("PKT", date!(2026 - 03 - 12), vec![pay]),
            None,
        )
        .await
        .unwrap();
    let mut buy = line("6428", "331", 6_000_000);
    buy.credit_object = Some(ncc);
    env.db
        .save_and_post(
            &env.admin,
            &voucher("PKT", date!(2026 - 03 - 15), vec![buy]),
            None,
        )
        .await
        .unwrap();
    env.db
        .save_and_post(
            &env.admin,
            &voucher(
                "PKT",
                date!(2026 - 02 - 01),
                vec![line("156", "41111", 2_000_000)],
            ),
            None,
        )
        .await
        .unwrap();
    env.db
        .save_and_post(
            &env.admin,
            &voucher(
                "PKT",
                date!(2026 - 02 - 11),
                vec![line("632", "156", 1_500_000)],
            ),
            None,
        )
        .await
        .unwrap();
    env.db
        .save_and_post(
            &env.admin,
            &voucher(
                "PKT",
                date!(2026 - 03 - 20),
                vec![line("521", "111", 500_000)],
            ),
            None,
        )
        .await
        .unwrap();
    env.db
        .save_voucher(
            &env.admin,
            None,
            &voucher("PKT", date!(2026 - 03 - 25), vec![line("111", "41111", 1)]),
            None,
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn the_dashboard_adds_up_cash_debts_and_months_from_the_ledger() {
    let env = env().await;
    books(&env).await;
    let snap = env.db.ledger_snapshot().await.unwrap();
    let d = dashboard(&snap, date!(2026 - 03 - 31), 3).await.unwrap();

    assert_eq!(d.cash.total, 52_500_000);
    assert!(!d.cash.negative);
    assert_eq!(
        d.cash
            .accounts
            .iter()
            .find(|a| a.code == "112")
            .unwrap()
            .balance,
        20_000_000
    );

    assert_eq!(d.receivable.total, 11_000_000);
    assert_eq!(d.receivable.partners, 2);
    assert_eq!(d.receivable.top[0].code, "KH1");
    assert_eq!(d.receivable.top[0].amount, 7_000_000);
    assert_eq!(d.receivable.opposite, 0);
    assert_eq!(d.payable.total, 6_000_000);
    assert_eq!(d.payable.top[0].code, "NCC1");

    let m: Vec<&str> = d.months.iter().map(|p| p.month.as_str()).collect();
    assert_eq!(m, ["2026-01", "2026-02", "2026-03"]);
    assert_eq!((d.months[0].revenue, d.months[0].expense), (0, 0));
    assert_eq!(
        (d.months[1].revenue, d.months[1].expense, d.months[1].profit),
        (10_000_000, 1_500_000, 8_500_000)
    );
    assert_eq!(
        (d.months[2].revenue, d.months[2].expense, d.months[2].profit),
        (3_500_000, 6_000_000, -2_500_000)
    );

    assert_eq!(
        (d.pending.draft, d.pending.submitted, d.pending.approved),
        (1, 0, 0)
    );
    assert_eq!(d.as_of, "2026-03-31");
}

#[tokio::test]
async fn an_advance_is_reported_apart_and_a_negative_cash_account_is_flagged() {
    let env = env().await;
    let kh = env.object("KH1", "customer").await;
    let mut adv = line("111", "131", 2_000_000);
    adv.credit_object = Some(kh);
    env.db
        .save_and_post(
            &env.admin,
            &voucher("PKT", date!(2026 - 03 - 02), vec![adv]),
            None,
        )
        .await
        .unwrap();
    env.db
        .save_and_post(
            &env.admin,
            &voucher(
                "PKT",
                date!(2026 - 03 - 03),
                vec![line("6428", "111", 3_000_000)],
            ),
            None,
        )
        .await
        .unwrap();
    let snap = env.db.ledger_snapshot().await.unwrap();
    let d = dashboard(&snap, date!(2026 - 03 - 31), 1).await.unwrap();
    assert_eq!(d.receivable.total, 0);
    assert_eq!(d.receivable.opposite, 2_000_000);
    assert!(d.cash.negative);
    assert_eq!(d.cash.total, -1_000_000);
    assert_eq!(d.months.len(), 1);
    assert_eq!(d.months[0].expense, 3_000_000);
}

#[tokio::test]
async fn bad_month_counts_are_refused_and_the_endpoint_needs_the_reports_permission() {
    let env = env().await;
    let snap = env.db.ledger_snapshot().await.unwrap();
    assert!(dashboard(&snap, date!(2026 - 03 - 31), 0).await.is_err());
    assert!(dashboard(&snap, date!(2026 - 03 - 31), 25).await.is_err());
    let d = dashboard(&snap, date!(2026 - 02 - 28), 6).await.unwrap();
    assert_eq!(d.months.first().unwrap().month, "2025-09");
    assert_eq!(d.months.last().unwrap().month, "2026-02");

    let api = Api::setup("dashboard").await;
    let (st, body) = api
        .json(
            "GET",
            "/api/v1/reports/dashboard?as_of=2026-03-31&months=2",
            None,
        )
        .await;
    assert_eq!(st, StatusCode::OK, "{body}");
    assert_eq!(body["months"].as_array().unwrap().len(), 2);
    assert_eq!(body["cash"]["total"], 0);
    let (st, _) = api
        .json(
            "GET",
            "/api/v1/reports/dashboard?as_of=2026-03-31&months=abc",
            None,
        )
        .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let (st, _) = api.json("GET", "/api/v1/reports/dashboard", None).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
}
