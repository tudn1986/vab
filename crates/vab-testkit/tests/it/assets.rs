use time::macros::date;
use vab_app::assets::*;
use vab_app::stock::StockCancelInput;
use vab_testkit::*;

fn fixed(code: &str, cost: i64, months: u32, in_service: time::Date) -> NewAssetInput {
    NewAssetInput {
        code: code.into(),
        name: format!("Máy {code}"),
        kind: "fixed".into(),
        cost_account: String::new(),
        credit_account: String::new(),
        expense_account: "6424".into(),
        cost,
        salvage: 0,
        life_months: months,
        in_service,
        start_rule: String::new(),
        depreciated_before: None,
        method: String::new(),
        total_units: 0,
        note: String::new(),
    }
}

fn prepaid(code: &str, cost: i64, months: u32, in_service: time::Date) -> NewAssetInput {
    NewAssetInput {
        kind: "prepaid".into(),
        expense_account: "6423".into(),
        ..fixed(code, cost, months, in_service)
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

fn cancel(reason: &str) -> StockCancelInput {
    StockCancelInput {
        reason: reason.into(),
        date: None,
    }
}

#[tokio::test]
async fn depreciation_runs_month_by_month_in_order_and_adds_up() {
    let env = env_with(false).await;
    let a = &env.admin;
    post(&env, date!(2026 - 03 - 10), "211", "112", 120_000_000).await;
    let card = env
        .db
        .assets()
        .add_asset(a, &fixed("M1", 120_000_000, 120, date!(2026 - 03 - 15)))
        .await
        .expect("card");
    assert_eq!(card.first_month, "2026-04");
    assert_eq!(
        (card.credit_account.as_str(), card.monthly),
        ("2141", 1_000_000)
    );

    assert_eq!(
        env.db
            .assets()
            .assets_run_preview(a, "2026-03")
            .await
            .unwrap()
            .total,
        0
    );
    let pre = env
        .db
        .assets()
        .assets_run_preview(a, "2026-04")
        .await
        .unwrap();
    assert_eq!((pre.total, pre.lines.len()), (1_000_000, 1));
    assert_eq!(env.nets().await.get("6424").copied().unwrap_or(0), 0);

    let apr = env
        .db
        .assets()
        .assets_run_post(a, "2026-04")
        .await
        .expect("april");
    assert_eq!(
        (apr.total, apr.vouchers.len(), apr.date.as_str()),
        (1_000_000, 1, "2026-04-30")
    );
    assert_eq!(env.nets().await.get("6424").copied(), Some(1_000_000));
    assert_eq!(env.nets().await.get("2141").copied(), Some(-1_000_000));
    assert_eq!(
        env.db
            .assets()
            .assets_run_post(a, "2026-04")
            .await
            .unwrap()
            .total,
        0
    );
    assert_eq!(env.nets().await.get("6424").copied(), Some(1_000_000));

    let gap = env
        .db
        .assets()
        .assets_run_post(a, "2026-06")
        .await
        .expect_err("gap");
    assert_eq!(gap.code, "run_gap");
    env.db.assets().assets_run_post(a, "2026-05").await.unwrap();
    env.db.assets().assets_run_post(a, "2026-06").await.unwrap();
    assert_eq!(env.nets().await.get("2141").copied(), Some(-3_000_000));

    let d = env.db.assets().get_asset(a, card.id).await.unwrap();
    assert_eq!(
        (d.asset.accumulated, d.asset.remaining, d.asset.runs),
        (3_000_000, 117_000_000, 3)
    );
    assert_eq!(d.schedule.len(), 120);
    assert!(d.schedule[..3].iter().all(|l| l.posted) && !d.schedule[3].posted);
    assert_eq!(
        d.schedule.iter().map(|l| l.amount).sum::<i64>(),
        120_000_000
    );

    let rec = env
        .db
        .assets()
        .assets_reconciliation(a, date!(2026 - 06 - 30))
        .await
        .unwrap();
    let by: std::collections::HashMap<_, _> = rec.iter().map(|r| (r.account.as_str(), r)).collect();
    assert_eq!(
        (by["211"].ledger, by["211"].cards, by["211"].difference),
        (120_000_000, 120_000_000, 0)
    );
    assert_eq!(
        (by["2141"].ledger, by["2141"].cards, by["2141"].difference),
        (3_000_000, 3_000_000, 0)
    );
    env.verify_clean().await;
}

#[tokio::test]
async fn only_the_latest_month_can_be_cancelled() {
    let env = env_with(false).await;
    let a = &env.admin;
    post(&env, date!(2026 - 03 - 10), "211", "112", 120_000_000).await;
    env.db
        .assets()
        .add_asset(a, &fixed("M1", 120_000_000, 120, date!(2026 - 03 - 15)))
        .await
        .unwrap();
    for m in ["2026-04", "2026-05", "2026-06"] {
        env.db.assets().assets_run_post(a, m).await.unwrap();
    }
    let e = env
        .db
        .assets()
        .assets_run_cancel(a, "2026-05", &cancel("sai"))
        .await
        .expect_err("not latest");
    assert_eq!(e.code, "not_latest_run");
    let e = env
        .db
        .assets()
        .assets_run_cancel(a, "2026-06", &cancel(""))
        .await
        .expect_err("reason");
    assert_eq!(e.code, "reason_required");
    env.db
        .assets()
        .assets_run_cancel(a, "2026-06", &cancel("chạy nhầm"))
        .await
        .unwrap();
    assert_eq!(env.nets().await.get("2141").copied(), Some(-2_000_000));
    assert_eq!(env.nets().await.get("6424").copied(), Some(2_000_000));
    let runs = env.db.assets().assets_runs(a).await.unwrap();
    assert_eq!(
        runs.iter().map(|r| r.month.as_str()).collect::<Vec<_>>(),
        ["2026-05", "2026-04"]
    );
    assert_eq!(
        env.db
            .assets()
            .assets_run_post(a, "2026-06")
            .await
            .unwrap()
            .total,
        1_000_000
    );
    env.verify_clean().await;
}

#[tokio::test]
async fn disposal_books_the_accumulated_and_the_remaining_value() {
    let env = env_with(false).await;
    let a = &env.admin;
    post(&env, date!(2026 - 03 - 10), "211", "112", 120_000_000).await;
    let card = env
        .db
        .assets()
        .add_asset(a, &fixed("M1", 120_000_000, 120, date!(2026 - 03 - 15)))
        .await
        .unwrap();
    let dispose = |d| AssetDisposeInput {
        date: d,
        reason: "Thanh lý máy cũ".into(),
        loss_account: String::new(),
        sale: None,
        expense: None,
    };
    for m in ["2026-04", "2026-05"] {
        env.db.assets().assets_run_post(a, m).await.unwrap();
    }
    let e = env
        .db
        .assets()
        .dispose_asset(a, card.id, &dispose(date!(2026 - 06 - 20)))
        .await
        .expect_err("first");
    assert_eq!(e.code, "run_first");
    env.db.assets().assets_run_post(a, "2026-06").await.unwrap();
    env.db.assets().assets_run_post(a, "2026-07").await.unwrap();
    let e = env
        .db
        .assets()
        .dispose_asset(a, card.id, &dispose(date!(2026 - 06 - 20)))
        .await
        .expect_err("date");
    assert_eq!(e.code, "disposal_date");
    env.db
        .assets()
        .assets_run_cancel(a, "2026-07", &cancel("chưa đến"))
        .await
        .unwrap();

    let v = env
        .db
        .assets()
        .dispose_asset(a, card.id, &dispose(date!(2026 - 06 - 20)))
        .await
        .expect("dispose");
    assert!(!v.active);
    let n = env.nets().await;
    assert_eq!(n.get("211").copied(), Some(0));
    assert_eq!(n.get("2141").copied(), Some(0));
    assert_eq!(n.get("811").copied(), Some(117_000_000));
    assert_eq!(n.get("6424").copied(), Some(3_000_000));
    assert_eq!(
        env.db
            .assets()
            .assets_run_post(a, "2026-07")
            .await
            .unwrap()
            .total,
        0
    );
    let e = env
        .db
        .assets()
        .assets_run_cancel(a, "2026-06", &cancel("x"))
        .await
        .expect_err("uses run");
    assert_eq!(e.code, "disposal_uses_run");
    let e = env
        .db
        .assets()
        .dispose_asset(a, card.id, &dispose(date!(2026 - 06 - 21)))
        .await
        .expect_err("twice");
    assert_eq!(e.code, "already_disposed");

    let back = env
        .db
        .assets()
        .undispose_asset(a, card.id, &cancel("nhầm"))
        .await
        .unwrap();
    assert!(back.active);
    let n = env.nets().await;
    assert_eq!(
        (
            n.get("211").copied(),
            n.get("2141").copied(),
            n.get("811").copied()
        ),
        (Some(120_000_000), Some(-3_000_000), Some(0))
    );
    env.verify_clean().await;
}

#[tokio::test]
async fn a_prepaid_expense_is_allocated_to_the_last_dong() {
    let env = env_with(false).await;
    let a = &env.admin;
    post(&env, date!(2026 - 02 - 01), "242", "111", 10_000_000).await;
    let card = env
        .db
        .assets()
        .add_asset(a, &prepaid("CC1", 10_000_000, 3, date!(2026 - 02 - 10)))
        .await
        .unwrap();
    assert_eq!(
        (card.cost_account.as_str(), card.credit_account.as_str()),
        ("242", "242")
    );
    let mut got = Vec::new();
    for m in ["2026-03", "2026-04", "2026-05"] {
        got.push(env.db.assets().assets_run_post(a, m).await.unwrap().total);
    }
    assert_eq!(got, [3_333_333, 3_333_333, 3_333_334]);
    let n = env.nets().await;
    assert_eq!(
        (n.get("242").copied(), n.get("6423").copied()),
        (Some(0), Some(10_000_000))
    );
    assert_eq!(
        env.db
            .assets()
            .assets_run_post(a, "2026-06")
            .await
            .unwrap()
            .total,
        0
    );
    let rec = env
        .db
        .assets()
        .assets_reconciliation(a, date!(2026 - 05 - 31))
        .await
        .unwrap();
    assert_eq!(
        (
            rec[0].account.as_str(),
            rec[0].role.as_str(),
            rec[0].ledger,
            rec[0].difference
        ),
        ("242", "remaining", 0, 0)
    );
    env.verify_clean().await;
}

#[tokio::test]
async fn writing_off_a_prepaid_expense_expenses_what_is_left() {
    let env = env_with(false).await;
    let a = &env.admin;
    post(&env, date!(2026 - 02 - 01), "242", "111", 6_000_000).await;
    let card = env
        .db
        .assets()
        .add_asset(a, &prepaid("CC2", 6_000_000, 6, date!(2026 - 02 - 10)))
        .await
        .unwrap();
    for m in ["2026-03", "2026-04", "2026-05"] {
        env.db.assets().assets_run_post(a, m).await.unwrap();
    }
    env.db
        .assets()
        .dispose_asset(
            a,
            card.id,
            &AssetDisposeInput {
                date: date!(2026 - 05 - 15),
                reason: "Làm mất".into(),
                loss_account: String::new(),
                sale: None,
                expense: None,
            },
        )
        .await
        .unwrap();
    let n = env.nets().await;
    assert_eq!(
        (n.get("242").copied(), n.get("6423").copied()),
        (Some(0), Some(6_000_000))
    );
    env.verify_clean().await;
}

#[tokio::test]
async fn an_asset_older_than_the_books_carries_what_was_already_depreciated() {
    let env = env_with(false).await;
    let a = &env.admin;
    post(&env, date!(2026 - 01 - 01), "211", "112", 120_000_000).await;
    post(&env, date!(2026 - 01 - 01), "112", "2141", 18_000_000).await;
    let card = env
        .db
        .assets()
        .add_asset(a, &fixed("OLD", 120_000_000, 120, date!(2024 - 06 - 10)))
        .await
        .unwrap();
    assert_eq!(
        (
            card.depreciated_before,
            card.first_month.as_str(),
            card.months,
            card.monthly
        ),
        (18_000_000, "2026-01", 102, 1_000_000)
    );
    let rec = env
        .db
        .assets()
        .assets_reconciliation(a, date!(2026 - 01 - 01))
        .await
        .unwrap();
    assert!(rec.iter().all(|r| r.difference == 0), "{rec:?}");
    env.db.assets().assets_run_post(a, "2026-01").await.unwrap();
    assert_eq!(
        env.db
            .assets()
            .get_asset(a, card.id)
            .await
            .unwrap()
            .asset
            .accumulated,
        19_000_000
    );

    let own = NewAssetInput {
        depreciated_before: Some(20_000_000),
        method: String::new(),
        total_units: 0,
        ..fixed("OLD2", 120_000_000, 120, date!(2024 - 06 - 10))
    };
    let c2 = env.db.assets().add_asset(a, &own).await.unwrap();
    let d = env.db.assets().get_asset(a, c2.id).await.unwrap();
    assert_eq!(
        (d.schedule[0].amount, d.schedule[101].amount),
        (980_392, 980_408)
    );
    assert_eq!(
        d.schedule.iter().map(|l| l.amount).sum::<i64>(),
        100_000_000
    );
    assert_eq!(d.schedule[101].accumulated, 120_000_000);
}

#[tokio::test]
async fn cards_are_checked_and_guarded_by_permission() {
    let env = env_with(false).await;
    let a = &env.admin;
    let ok = fixed("M1", 1_000_000, 10, date!(2026 - 03 - 15));
    env.db.assets().add_asset(a, &ok).await.unwrap();
    let e = env
        .db
        .assets()
        .add_asset(a, &ok)
        .await
        .expect_err("duplicate");
    assert_eq!(e.code, "code_exists");
    for (what, input) in [
        (
            "unknown expense account",
            NewAssetInput {
                expense_account: "9999".into(),
                ..fixed("X1", 1, 10, date!(2026 - 03 - 15))
            },
        ),
        (
            "a parent account",
            NewAssetInput {
                expense_account: "642".into(),
                ..fixed("X2", 1_000, 10, date!(2026 - 03 - 15))
            },
        ),
        (
            "an asset account as expense",
            NewAssetInput {
                expense_account: "112".into(),
                ..fixed("X3", 1_000, 10, date!(2026 - 03 - 15))
            },
        ),
        ("zero cost", fixed("X4", 0, 10, date!(2026 - 03 - 15))),
        ("no months", fixed("X5", 1_000, 0, date!(2026 - 03 - 15))),
        (
            "unknown kind",
            NewAssetInput {
                kind: "x".into(),
                ..fixed("X6", 1_000, 10, date!(2026 - 03 - 15))
            },
        ),
        (
            "no accumulated account for 215",
            NewAssetInput {
                cost_account: "153".into(),
                ..fixed("X7", 1_000, 10, date!(2026 - 03 - 15))
            },
        ),
    ] {
        assert!(
            env.db.assets().add_asset(a, &input).await.is_err(),
            "{what} must be refused"
        );
    }
    env.db
        .assets()
        .add_asset(a, &fixed("M2", 1_000_000, 10, date!(2026 - 03 - 15)))
        .await
        .unwrap();
    post(&env, date!(2026 - 03 - 10), "211", "112", 1_000_000).await;
    env.db.assets().assets_run_post(a, "2026-04").await.unwrap();
    let list = env.db.assets().list_assets(a, None, true).await.unwrap();
    let m1 = list.iter().find(|x| x.code == "M1").unwrap().id;
    assert_eq!(
        env.db
            .assets()
            .delete_asset(a, m1)
            .await
            .expect_err("in use")
            .code,
        "asset_in_use"
    );
    let viewer = env.user("viewer", &["XEM"], false).await;
    assert!(
        env.db
            .assets()
            .list_assets(&viewer, None, false)
            .await
            .is_ok()
    );
    assert!(
        env.db
            .assets()
            .add_asset(&viewer, &fixed("M9", 1_000, 10, date!(2026 - 03 - 15)))
            .await
            .is_err()
    );
    assert!(
        env.db
            .assets()
            .assets_run_post(&viewer, "2026-05")
            .await
            .is_err()
    );
}
