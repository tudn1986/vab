use time::macros::date;
use vab_app::assets::*;
use vab_app::stock::StockCancelInput;
use vab_testkit::*;

fn card(code: &str, cost: i64, months: u32) -> NewAssetInput {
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
        in_service: date!(2026 - 03 - 15),
        start_rule: String::new(),
        depreciated_before: None,
        method: String::new(),
        total_units: 0,
        note: String::new(),
    }
}

fn upgrade(added: i64, months: u32, source: &str) -> AssetUpgradeInput {
    AssetUpgradeInput {
        added_cost: added,
        months,
        source_account: source.into(),
        object_code: String::new(),
        date: None,
        note: "Thay động cơ".into(),
    }
}

fn cancel(reason: &str) -> StockCancelInput {
    StockCancelInput {
        reason: reason.into(),
        date: None,
    }
}

fn n(m: &std::collections::HashMap<String, i64>, code: &str) -> i64 {
    m.get(code).copied().unwrap_or(0)
}

async fn machine(months_run: &[&str]) -> (TestEnv, i64) {
    let env = env_with(false).await;
    env.db
        .save_and_post(
            &env.admin,
            &voucher(
                "PKT",
                date!(2026 - 03 - 10),
                vec![line("211", "112", 120_000_000)],
            ),
            None,
        )
        .await
        .expect("purchase");
    let c = env
        .db
        .assets()
        .add_asset(&env.admin, &card("M1", 120_000_000, 60))
        .await
        .expect("card");
    for m in months_run {
        env.db
            .assets()
            .assets_run_post(&env.admin, m)
            .await
            .expect(m);
    }
    (env, c.id)
}

#[tokio::test]
async fn an_upgrade_adds_to_the_cost_and_re_plans_the_months_not_yet_booked() {
    let (env, id) = machine(&["2026-04", "2026-05", "2026-06"]).await;
    let a = &env.admin;
    let v = env
        .db
        .assets()
        .upgrade_asset(a, id, &upgrade(54_000_000, 56, "112"))
        .await
        .expect("upgrade");
    assert_eq!(v.cost, 174_000_000);
    assert_eq!((v.months, v.monthly, v.upgrades), (56, 3_000_000, 1));
    assert_eq!((v.accumulated, v.remaining), (6_000_000, 168_000_000));
    assert_eq!(v.life_months, 59);
    let m = env.nets().await;
    assert_eq!(n(&m, "211"), 174_000_000);
    assert_eq!(n(&m, "112"), -174_000_000);
    let p = env
        .db
        .assets()
        .assets_run_preview(a, "2026-07")
        .await
        .unwrap();
    assert_eq!(p.total, 3_000_000);
    env.db.assets().assets_run_post(a, "2026-07").await.unwrap();
    let m = env.nets().await;
    assert_eq!(n(&m, "6424"), 9_000_000);
    assert_eq!(n(&m, "2141"), -9_000_000);
    let d = env.db.assets().get_asset(a, id).await.unwrap();
    assert_eq!(d.upgrades.len(), 1);
    let u = &d.upgrades[0];
    assert_eq!(
        (u.effective_month.as_str(), u.date.as_str()),
        ("2026-07", "2026-06-30")
    );
    assert_eq!(
        (u.added_cost, u.base, u.months, u.monthly),
        (54_000_000, 168_000_000, 56, 3_000_000)
    );
    assert!(u.voucher_no.is_some());
    assert_eq!(d.schedule.len(), 59);
    assert_eq!(d.schedule[0].amount, 2_000_000);
    assert_eq!(d.schedule[2].amount, 2_000_000);
    assert_eq!(d.schedule[3].amount, 3_000_000);
    assert!(d.schedule[3].posted);
    assert!(!d.schedule[4].posted);
    assert_eq!(d.schedule[58].month, "2031-02");
    let last = d.schedule.last().unwrap();
    assert_eq!((last.accumulated, last.remaining), (174_000_000, 0));
    assert_eq!(d.schedule[2].remaining, 120_000_000 - 6_000_000);
    env.verify_clean().await;
}

#[tokio::test]
async fn the_new_schedule_runs_to_the_end_and_adds_up_to_the_new_cost() {
    let env = env_with(false).await;
    let a = &env.admin;
    env.db
        .save_and_post(
            a,
            &voucher(
                "PKT",
                date!(2026 - 03 - 10),
                vec![line("211", "112", 6_000_000)],
            ),
            None,
        )
        .await
        .unwrap();
    let c = env
        .db
        .assets()
        .add_asset(a, &card("M2", 6_000_000, 6))
        .await
        .unwrap();
    for m in ["2026-04", "2026-05"] {
        env.db.assets().assets_run_post(a, m).await.unwrap();
    }
    env.db
        .assets()
        .upgrade_asset(a, c.id, &upgrade(2_000_000, 3, "2413"))
        .await
        .unwrap();
    for (m, want) in [
        ("2026-06", 2_000_000),
        ("2026-07", 2_000_000),
        ("2026-08", 2_000_000),
    ] {
        let r = env.db.assets().assets_run_post(a, m).await.unwrap();
        assert_eq!(r.total, want, "{m}");
    }
    let r = env.db.assets().assets_run_post(a, "2026-09").await.unwrap();
    assert_eq!((r.total, r.lines.len()), (0, 0));
    let m = env.nets().await;
    assert_eq!(n(&m, "211"), 8_000_000);
    assert_eq!(n(&m, "2141"), -8_000_000);
    assert_eq!(n(&m, "2413"), -2_000_000);
    let v = env.db.assets().get_asset(a, c.id).await.unwrap();
    assert_eq!(v.asset.accumulated, 8_000_000);
    assert_eq!(v.asset.remaining, 0);
    env.verify_clean().await;
}

#[tokio::test]
async fn a_later_date_leaves_the_months_in_between_to_the_old_schedule() {
    let env = env_with(false).await;
    let a = &env.admin;
    env.db
        .save_and_post(
            a,
            &voucher(
                "PKT",
                date!(2026 - 03 - 10),
                vec![line("211", "112", 6_000_000)],
            ),
            None,
        )
        .await
        .unwrap();
    let c = env
        .db
        .assets()
        .add_asset(a, &card("M3", 6_000_000, 6))
        .await
        .unwrap();
    for m in ["2026-04", "2026-05"] {
        env.db.assets().assets_run_post(a, m).await.unwrap();
    }
    let mut input = upgrade(3_000_000, 5, "112");
    input.date = Some(date!(2026 - 07 - 20));
    let v = env
        .db
        .assets()
        .upgrade_asset(a, c.id, &input)
        .await
        .unwrap();
    assert_eq!((v.cost, v.monthly, v.months), (9_000_000, 1_000_000, 5));
    let d = env.db.assets().get_asset(a, c.id).await.unwrap();
    assert_eq!(d.upgrades[0].effective_month, "2026-08");
    assert_eq!(d.upgrades[0].base, 5_000_000);
    assert_eq!(d.upgrades[0].date, "2026-07-20");
    let e = env
        .db
        .assets()
        .assets_run_post(a, "2026-08")
        .await
        .unwrap_err();
    assert_eq!(e.code, "run_gap");
    for m in ["2026-06", "2026-07"] {
        assert_eq!(
            env.db.assets().assets_run_post(a, m).await.unwrap().total,
            1_000_000
        );
    }
    for m in ["2026-08", "2026-09", "2026-10", "2026-11", "2026-12"] {
        assert_eq!(
            env.db.assets().assets_run_post(a, m).await.unwrap().total,
            1_000_000,
            "{m}"
        );
    }
    assert_eq!(
        env.db
            .assets()
            .assets_run_post(a, "2027-01")
            .await
            .unwrap()
            .total,
        0
    );
    let v = env.db.assets().get_asset(a, c.id).await.unwrap();
    assert_eq!(v.schedule.len(), 9);
    assert_eq!(v.asset.accumulated, 9_000_000);
    assert_eq!(v.asset.remaining, 0);
    env.verify_clean().await;
}

#[tokio::test]
async fn an_upgrade_of_a_fully_depreciated_asset_does_not_run_the_idle_months() {
    let env = env_with(false).await;
    let a = &env.admin;
    env.db
        .save_and_post(
            a,
            &voucher(
                "PKT",
                date!(2026 - 03 - 10),
                vec![line("211", "112", 3_000_000)],
            ),
            None,
        )
        .await
        .unwrap();
    let c = env
        .db
        .assets()
        .add_asset(a, &card("M4", 3_000_000, 3))
        .await
        .unwrap();
    for m in ["2026-04", "2026-05", "2026-06"] {
        env.db.assets().assets_run_post(a, m).await.unwrap();
    }
    let mut input = upgrade(6_000_000, 3, "112");
    input.date = Some(date!(2026 - 09 - 10));
    let v = env
        .db
        .assets()
        .upgrade_asset(a, c.id, &input)
        .await
        .unwrap();
    assert_eq!((v.monthly, v.cost), (2_000_000, 9_000_000));
    let d = env.db.assets().get_asset(a, c.id).await.unwrap();
    assert_eq!(d.upgrades[0].effective_month, "2026-10");
    assert_eq!(d.upgrades[0].base, 6_000_000);
    assert_eq!(d.schedule.len(), 6);
    assert_eq!(d.schedule[3].month, "2026-10");
    assert_eq!(
        env.db
            .assets()
            .assets_run_post(a, "2026-07")
            .await
            .unwrap()
            .total,
        0
    );
    assert_eq!(
        env.db
            .assets()
            .assets_run_post(a, "2026-10")
            .await
            .unwrap()
            .total,
        2_000_000
    );
    env.verify_clean().await;
}

#[tokio::test]
async fn the_ledger_agrees_with_the_cards_before_and_after_the_upgrade_date() {
    let (env, id) = machine(&["2026-04", "2026-05", "2026-06"]).await;
    let a = &env.admin;
    env.db
        .assets()
        .upgrade_asset(a, id, &upgrade(54_000_000, 56, "112"))
        .await
        .unwrap();
    for (as_of, cost, accumulated) in [
        (date!(2026 - 05 - 31), 120_000_000, 4_000_000),
        (date!(2026 - 06 - 30), 174_000_000, 6_000_000),
    ] {
        let rows = env
            .db
            .assets()
            .assets_reconciliation(a, as_of)
            .await
            .unwrap();
        let c = rows.iter().find(|r| r.role == "cost").unwrap();
        assert_eq!(
            (c.account.as_str(), c.cards, c.ledger, c.difference),
            ("211", cost, cost, 0)
        );
        let h = rows.iter().find(|r| r.role == "accumulated").unwrap();
        assert_eq!(
            (h.cards, h.ledger, h.difference),
            (accumulated, accumulated, 0)
        );
    }
}

#[tokio::test]
async fn an_upgrade_can_be_undone_until_a_month_of_the_new_schedule_is_booked() {
    let (env, id) = machine(&["2026-04", "2026-05", "2026-06"]).await;
    let a = &env.admin;
    let e = env
        .db
        .assets()
        .cancel_asset_upgrade(a, id, &cancel("x"))
        .await
        .unwrap_err();
    assert_eq!(e.code, "no_upgrade");
    env.db
        .assets()
        .upgrade_asset(a, id, &upgrade(54_000_000, 56, "112"))
        .await
        .unwrap();
    env.db.assets().assets_run_post(a, "2026-07").await.unwrap();
    let e = env
        .db
        .assets()
        .cancel_asset_upgrade(a, id, &cancel("nhầm"))
        .await
        .unwrap_err();
    assert_eq!(e.code, "upgrade_in_use");
    assert!(
        env.db
            .assets()
            .cancel_asset_upgrade(a, id, &cancel(" "))
            .await
            .is_err()
    );
    env.db
        .assets()
        .assets_run_cancel(a, "2026-07", &cancel("chạy lại"))
        .await
        .unwrap();
    let v = env
        .db
        .assets()
        .cancel_asset_upgrade(a, id, &cancel("nhập nhầm chi phí"))
        .await
        .unwrap();
    assert_eq!(
        (v.cost, v.life_months, v.months, v.upgrades),
        (120_000_000, 60, 60, 0)
    );
    assert_eq!(v.monthly, 2_000_000);
    let m = env.nets().await;
    assert_eq!(n(&m, "211"), 120_000_000);
    assert_eq!(n(&m, "112"), -120_000_000);
    let d = env.db.assets().get_asset(a, id).await.unwrap();
    assert!(d.upgrades.is_empty());
    assert_eq!(d.schedule.len(), 60);
    assert_eq!(
        env.db
            .assets()
            .assets_run_post(a, "2026-07")
            .await
            .unwrap()
            .total,
        2_000_000
    );
    env.verify_clean().await;
}

#[tokio::test]
async fn cancelling_a_run_before_the_start_of_the_new_schedule_keeps_the_totals() {
    let (env, id) = machine(&["2026-04", "2026-05", "2026-06"]).await;
    let a = &env.admin;
    env.db
        .assets()
        .upgrade_asset(a, id, &upgrade(54_000_000, 56, "112"))
        .await
        .unwrap();
    env.db
        .assets()
        .assets_run_cancel(a, "2026-06", &cancel("chạy lại"))
        .await
        .unwrap();
    assert_eq!(
        env.db
            .assets()
            .assets_run_post(a, "2026-06")
            .await
            .unwrap()
            .total,
        2_000_000
    );
    assert_eq!(
        env.db
            .assets()
            .assets_run_post(a, "2026-07")
            .await
            .unwrap()
            .total,
        3_000_000
    );
    let v = env.db.assets().get_asset(a, id).await.unwrap();
    assert_eq!(v.asset.accumulated, 9_000_000);
}

#[tokio::test]
async fn disposal_after_an_upgrade_writes_off_the_new_remaining_value() {
    let (env, id) = machine(&["2026-04", "2026-05", "2026-06"]).await;
    let a = &env.admin;
    env.db
        .assets()
        .upgrade_asset(a, id, &upgrade(54_000_000, 56, "112"))
        .await
        .unwrap();
    env.db.assets().assets_run_post(a, "2026-07").await.unwrap();
    let v = env
        .db
        .assets()
        .dispose_asset(
            a,
            id,
            &AssetDisposeInput {
                date: date!(2026 - 07 - 20),
                reason: "Hỏng không sửa được".into(),
                loss_account: String::new(),
                sale: None,
                expense: None,
            },
        )
        .await
        .unwrap();
    assert!(!v.active);
    let m = env.nets().await;
    assert_eq!((n(&m, "211"), n(&m, "2141")), (0, 0));
    assert_eq!(n(&m, "811"), 165_000_000);
    let e = env
        .db
        .assets()
        .upgrade_asset(a, id, &upgrade(1_000_000, 10, "112"))
        .await
        .unwrap_err();
    assert_eq!(e.code, "asset_disposed");
    let e = env
        .db
        .assets()
        .cancel_asset_upgrade(a, id, &cancel("x"))
        .await
        .unwrap_err();
    assert_eq!(e.code, "asset_disposed");
    env.verify_clean().await;
}

#[tokio::test]
async fn a_card_without_runs_is_re_planned_and_then_cannot_be_rebuilt_or_deleted() {
    let env = env_with(false).await;
    let a = &env.admin;
    let c = env
        .db
        .assets()
        .add_asset(a, &card("M5", 12_000_000, 12))
        .await
        .unwrap();
    let v = env
        .db
        .assets()
        .upgrade_asset(a, c.id, &upgrade(6_000_000, 18, ""))
        .await
        .unwrap();
    assert_eq!(
        (v.cost, v.monthly, v.months, v.first_month.as_str()),
        (18_000_000, 1_000_000, 18, "2026-04")
    );
    assert_eq!(v.life_months, 18);
    let d = env.db.assets().get_asset(a, c.id).await.unwrap();
    assert!(d.upgrades[0].voucher_no.is_none());
    assert_eq!(d.schedule.len(), 18);
    let e = env.db.assets().delete_asset(a, c.id).await.unwrap_err();
    assert_eq!(e.code, "asset_upgraded");
    let e = env
        .db
        .assets()
        .update_asset(a, c.id, &card("M5", 18_000_000, 18))
        .await
        .unwrap_err();
    assert_eq!(e.code, "asset_upgraded");
    env.db
        .assets()
        .cancel_asset_upgrade(a, c.id, &cancel("làm lại"))
        .await
        .unwrap();
    env.db.assets().delete_asset(a, c.id).await.unwrap();
}

#[tokio::test]
async fn the_added_cost_can_be_owed_to_a_supplier() {
    let (env, id) = machine(&["2026-04", "2026-05", "2026-06"]).await;
    let a = &env.admin;
    env.object("NCC1", "supplier").await;
    assert!(
        env.db
            .assets()
            .upgrade_asset(a, id, &upgrade(6_000_000, 12, "331"))
            .await
            .is_err()
    );
    let mut input = upgrade(6_000_000, 12, "331");
    input.object_code = "NCC1".into();
    let v = env.db.assets().upgrade_asset(a, id, &input).await.unwrap();
    assert_eq!(v.cost, 126_000_000);
    let m = env.nets().await;
    assert_eq!(n(&m, "211"), 126_000_000);
    assert_eq!(n(&m, "331"), -6_000_000);
    input.object_code = "KHONGCO".into();
    assert!(env.db.assets().upgrade_asset(a, id, &input).await.is_err());
    assert_eq!(
        env.db
            .assets()
            .get_asset(a, id)
            .await
            .unwrap()
            .upgrades
            .len(),
        1
    );
    env.db
        .assets()
        .cancel_asset_upgrade(a, id, &cancel("đổi nhà cung cấp"))
        .await
        .unwrap();
    assert_eq!(n(&env.nets().await, "331"), 0);
    env.verify_clean().await;
}

#[tokio::test]
async fn bad_upgrades_are_refused() {
    let (env, id) = machine(&["2026-04"]).await;
    env.account_rules("block").await;
    let a = &env.admin;
    for (i, input) in [
        upgrade(0, 12, "112"),
        upgrade(-5, 12, "112"),
        upgrade(1_000_000, 0, "112"),
        upgrade(1_000_000, 1201, "112"),
        upgrade(1_000_000, 12, "211"),
        upgrade(1_000_000, 12, "999"),
        upgrade(1_000_000, 12, "6424"),
    ]
    .iter()
    .enumerate()
    {
        assert!(
            env.db.assets().upgrade_asset(a, id, input).await.is_err(),
            "case {i}"
        );
    }
    let mut early = upgrade(1_000_000, 12, "112");
    early.date = Some(date!(2026 - 03 - 01));
    assert!(env.db.assets().upgrade_asset(a, id, &early).await.is_err());
    let mut far = upgrade(1_000_000, 12, "112");
    far.date = Some(date!(2200 - 01 - 01));
    assert!(env.db.assets().upgrade_asset(a, id, &far).await.is_err());
    let mut tool = card("CC1", 1_200_000, 12);
    tool.kind = "prepaid".into();
    tool.expense_account = "6424".into();
    let t = env.db.assets().add_asset(a, &tool).await.unwrap();
    assert!(
        env.db
            .assets()
            .upgrade_asset(a, t.id, &upgrade(100_000, 6, "112"))
            .await
            .is_err()
    );
    let v = env.db.assets().get_asset(a, id).await.unwrap();
    assert_eq!((v.asset.cost, v.upgrades.len()), (120_000_000, 0));
    let viewer = env.user("kt-xem", &["XEM"], false).await;
    assert!(
        env.db
            .assets()
            .upgrade_asset(&viewer, id, &upgrade(1_000_000, 12, "112"))
            .await
            .is_err()
    );
    env.verify_clean().await;
}

#[tokio::test]
async fn two_upgrades_in_a_row_replace_each_other_from_the_same_month() {
    let (env, id) = machine(&["2026-04", "2026-05", "2026-06"]).await;
    let a = &env.admin;
    env.db
        .assets()
        .upgrade_asset(a, id, &upgrade(54_000_000, 56, "112"))
        .await
        .unwrap();
    let v = env
        .db
        .assets()
        .upgrade_asset(a, id, &upgrade(18_000_000, 62, "112"))
        .await
        .unwrap();
    assert_eq!(
        (v.cost, v.upgrades, v.monthly, v.months),
        (192_000_000, 2, 3_000_000, 62)
    );
    let d = env.db.assets().get_asset(a, id).await.unwrap();
    assert_eq!(d.upgrades[1].base, 186_000_000);
    assert_eq!(d.schedule.len(), 3 + 62);
    let last = d.schedule.last().unwrap();
    assert_eq!((last.accumulated, last.remaining), (192_000_000, 0));
    let v = env
        .db
        .assets()
        .cancel_asset_upgrade(a, id, &cancel("b"))
        .await
        .unwrap();
    assert_eq!((v.cost, v.upgrades, v.monthly), (174_000_000, 1, 3_000_000));
    let v = env
        .db
        .assets()
        .cancel_asset_upgrade(a, id, &cancel("a"))
        .await
        .unwrap();
    assert_eq!((v.cost, v.upgrades, v.monthly), (120_000_000, 0, 2_000_000));
    let m = env.nets().await;
    assert_eq!(n(&m, "211"), 120_000_000);
    env.verify_clean().await;
}
