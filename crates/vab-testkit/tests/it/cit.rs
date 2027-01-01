use time::macros::date;
use vab_app::cit::*;
use vab_app::stock::StockCancelInput;
use vab_store_sqlite::create_data;
use vab_testkit::*;

fn run(year: i32, period: &str) -> CitRunInput {
    CitRunInput {
        year,
        period: period.into(),
    }
}

fn cancel(d: time::Date) -> StockCancelInput {
    StockCancelInput {
        reason: "Sửa số liệu".into(),
        date: Some(d),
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
        .expect("voucher");
}

#[tokio::test]
async fn quarters_accumulate_and_the_year_uses_last_years_loss() {
    let dir = temp_dir("cit");
    let mut input = create_input("cit", false);
    input.books_start_date = date!(2025 - 01 - 01);
    let db = create_data(&dir, &input).await.expect("create data");
    let login = db.login("admin", "matkhau-123").await.expect("login");
    let admin = db.authenticate(&login.token).await.expect("auth").actor;
    let env = TestEnv {
        dir,
        db,
        admin,
        admin_token: login.token,
    };
    let a = &env.admin;

    post(&env, date!(2025 - 06 - 10), "111", "511", 100_000_000).await;
    post(&env, date!(2025 - 08 - 10), "6421", "111", 300_000_000).await;
    let y25 = env.db.cit().cit_preview(a, &run(2025, "Y")).await.unwrap();
    assert_eq!(
        (
            y25.accounting_profit,
            y25.taxable_income,
            y25.due,
            y25.loss_carried
        ),
        (-200_000_000, -200_000_000, 0, 200_000_000)
    );

    env.db
        .closing_ops()
        .closing_post(a, date!(2025 - 01 - 01), date!(2025 - 12 - 31))
        .await
        .unwrap();
    assert_eq!(
        env.db
            .cit()
            .cit_preview(a, &run(2025, "Y"))
            .await
            .unwrap()
            .accounting_profit,
        -200_000_000
    );
    let y25 = env.db.cit().cit_post(a, &run(2025, "Y")).await.unwrap();
    assert_eq!(
        (y25.status.as_str(), y25.voucher_no.is_none()),
        ("posted", true)
    );
    for p in env.db.catalog_ops().list_periods(a).await.unwrap() {
        env.db.catalog_ops().lock_period(a, p.id).await.unwrap();
    }
    let first = env.db.closing_ops().list_years(a).await.unwrap()[0].id;
    env.db.closing_ops().close_year(a, first).await.unwrap();

    post(&env, date!(2026 - 02 - 10), "111", "511", 1_000_000_000).await;
    post(&env, date!(2026 - 03 - 01), "6421", "111", 400_000_000).await;
    post(&env, date!(2026 - 03 - 02), "6271", "111", 50_000_000).await;
    env.db
        .cit()
        .add_cit_adjustment(
            a,
            &CitAdjustmentInput {
                date: date!(2026 - 03 - 15),
                direction: "add".into(),
                amount: 20_000_000,
                reason: "Tiền phạt vi phạm hành chính".into(),
                category: String::new(),
            },
        )
        .await
        .unwrap();
    let q1 = env.db.cit().cit_post(a, &run(2026, "Q1")).await.unwrap();
    assert_eq!(
        (q1.accounting_profit, q1.add_total, q1.loss_used),
        (600_000_000, 20_000_000, 0)
    );
    assert_eq!(
        (q1.taxable_income, q1.tax_ytd, q1.paid_before, q1.due),
        (620_000_000, 124_000_000, 0, 124_000_000)
    );
    assert!(q1.voucher_no.is_some());

    post(&env, date!(2026 - 05 - 05), "111", "511", 300_000_000).await;
    post(&env, date!(2026 - 05 - 20), "6421", "111", 100_000_000).await;
    let q2 = env.db.cit().cit_post(a, &run(2026, "Q2")).await.unwrap();
    assert_eq!(
        (q2.taxable_income, q2.tax_ytd, q2.paid_before, q2.due),
        (820_000_000, 164_000_000, 124_000_000, 40_000_000)
    );

    assert_eq!(
        env.db
            .cit()
            .cit_post(a, &run(2026, "Q1"))
            .await
            .expect_err("order")
            .code,
        "cit_period_order"
    );
    let late = CitAdjustmentInput {
        date: date!(2026 - 02 - 01),
        direction: "sub".into(),
        amount: 1,
        reason: "x".into(),
        category: String::new(),
    };
    assert_eq!(
        env.db
            .cit()
            .add_cit_adjustment(a, &late)
            .await
            .expect_err("posted")
            .code,
        "cit_period_posted"
    );
    assert!(env.db.cit().cit_post(a, &run(2026, "Q5")).await.is_err());

    let y = env.db.cit().cit_post(a, &run(2026, "Y")).await.unwrap();
    assert_eq!(
        (
            y.loss_used,
            y.taxable_income,
            y.tax_ytd,
            y.paid_before,
            y.due
        ),
        (
            200_000_000,
            620_000_000,
            124_000_000,
            164_000_000,
            -40_000_000
        )
    );
    assert_eq!(
        (y.losses.len(), y.losses[0].year, y.losses[0].amount),
        (1, 2025, 200_000_000)
    );
    let n = env.nets().await;
    assert_eq!(n.get("82111").copied().unwrap_or(0), 124_000_000);
    assert_eq!(n.get("3334").copied().unwrap_or(0), -124_000_000);

    let id25 = env.db.cit().cit_runs(a, 2025).await.unwrap()[0].id;
    assert_eq!(
        env.db
            .cit()
            .cit_cancel(a, id25, &cancel(date!(2026 - 12 - 31)))
            .await
            .expect_err("in use")
            .code,
        "cit_loss_in_use"
    );
    let q1_id = env
        .db
        .cit()
        .cit_runs(a, 2026)
        .await
        .unwrap()
        .iter()
        .find(|r| r.period == "Q1")
        .unwrap()
        .id;
    assert_eq!(
        env.db
            .cit()
            .cit_cancel(a, q1_id, &cancel(date!(2026 - 12 - 31)))
            .await
            .expect_err("order")
            .code,
        "not_latest_cit"
    );

    let y_id = y.id;
    let cancelled = env
        .db
        .cit()
        .cit_cancel(a, y_id, &cancel(date!(2026 - 12 - 31)))
        .await
        .unwrap();
    assert_eq!(cancelled.status, "cancelled");
    let n = env.nets().await;
    assert_eq!(n.get("3334").copied().unwrap_or(0), -164_000_000);
    let again = env.db.cit().cit_preview(a, &run(2026, "Y")).await.unwrap();
    assert_eq!((again.loss_used, again.due), (200_000_000, -40_000_000));
    env.verify_clean().await;
}

#[tokio::test]
async fn rate_and_accounts_are_checked() {
    let env = env_with(false).await;
    let a = &env.admin;
    let s = env.db.cit().cit_setting(a).await.unwrap();
    assert_eq!(
        (s.rate_bp, s.acct_expense.as_str(), s.acct_payable.as_str()),
        (2000, "82111", "3334")
    );
    let bad = CitSetting {
        rate_bp: 20_000,
        ..s.clone()
    };
    assert!(env.db.cit().set_cit_setting(a, &bad).await.is_err());
    let wrong = CitSetting {
        acct_expense: "111".into(),
        ..s.clone()
    };
    assert!(env.db.cit().set_cit_setting(a, &wrong).await.is_err());
    let ok = CitSetting { rate_bp: 1700, ..s };
    assert_eq!(
        env.db.cit().set_cit_setting(a, &ok).await.unwrap().rate_bp,
        1700
    );
}
