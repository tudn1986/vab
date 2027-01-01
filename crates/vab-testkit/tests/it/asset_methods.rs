use time::macros::date;
use vab_app::assets::*;
use vab_app::stock::StockCancelInput;
use vab_testkit::*;

fn card(code: &str, cost: i64, months: u32, method: &str, units: i64) -> NewAssetInput {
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
        method: method.into(),
        total_units: units,
        note: String::new(),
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

async fn bought(cost: i64) -> TestEnv {
    let env = env_with(false).await;
    env.db
        .save_and_post(
            &env.admin,
            &voucher("PKT", date!(2026 - 03 - 10), vec![line("211", "112", cost)]),
            None,
        )
        .await
        .expect("purchase");
    env
}

#[tokio::test]
async fn declining_balance_runs_the_schedule_of_the_domain_and_adds_up() {
    let env = bought(120_000_000).await;
    let a = &env.admin;
    let v = env
        .db
        .assets()
        .add_asset(a, &card("D1", 120_000_000, 60, "declining", 0))
        .await
        .expect("card");
    assert_eq!(v.method, "declining");
    assert_eq!(v.monthly, 4_000_000);
    let p = env
        .db
        .assets()
        .assets_run_preview(a, "2026-04")
        .await
        .unwrap();
    assert_eq!(p.total, 4_000_000);
    env.db.assets().assets_run_post(a, "2026-04").await.unwrap();
    let d = env.db.assets().get_asset(a, v.id).await.unwrap();
    assert_eq!(d.schedule.len(), 60);
    assert_eq!(
        d.schedule.iter().map(|l| l.amount).sum::<i64>(),
        120_000_000
    );
    assert_eq!(d.schedule[12].amount, 2_400_000);
    assert_eq!(d.schedule[36].amount, 1_080_000);
    let m = env.nets().await;
    assert_eq!(n(&m, "2141"), -4_000_000);
    env.verify_clean().await;
}

#[tokio::test]
async fn the_method_is_checked_when_the_card_is_made() {
    let env = bought(120_000_000).await;
    let a = &env.admin;
    let svc = env.db.assets();
    assert!(
        svc.add_asset(a, &card("X", 1_000_000, 12, "magic", 0))
            .await
            .is_err()
    );
    assert!(
        svc.add_asset(a, &card("X", 1_000_000, 12, "units", 0))
            .await
            .is_err()
    );
    assert!(
        svc.add_asset(a, &card("X", 1_000_000, 12, "straight", 5))
            .await
            .is_err()
    );
    let mut p = card("P", 1_000_000, 12, "declining", 0);
    p.kind = "prepaid".into();
    p.expense_account = "6423".into();
    assert!(svc.add_asset(a, &p).await.is_err());
    let v = svc
        .add_asset(a, &card("S", 12_000_000, 12, "", 0))
        .await
        .unwrap();
    assert_eq!((v.method.as_str(), v.monthly), ("straight", 1_000_000));
}

#[tokio::test]
async fn units_of_production_depreciates_by_the_output_entered() {
    let env = bought(120_000_000).await;
    let a = &env.admin;
    let svc = env.db.assets();
    let v = svc
        .add_asset(a, &card("U1", 120_000_000, 60, "units", 100_000))
        .await
        .expect("card");
    assert_eq!(
        (v.method.as_str(), v.total_units, v.monthly),
        ("units", 100_000, 0)
    );
    assert_eq!(svc.assets_run_preview(a, "2026-04").await.unwrap().total, 0);
    let out = svc
        .set_asset_output(
            a,
            v.id,
            &AssetOutputInput {
                month: "2026-04".into(),
                units: 1_000,
                note: "ca 1".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(
        (out[0].units, out[0].amount, out[0].posted),
        (1_000, 1_200_000, false)
    );
    assert!(
        svc.set_asset_output(
            a,
            v.id,
            &AssetOutputInput {
                month: "2026-03".into(),
                units: 5,
                note: String::new()
            }
        )
        .await
        .is_err()
    );
    let p = svc.assets_run_preview(a, "2026-04").await.unwrap();
    assert_eq!(p.total, 1_200_000);
    svc.assets_run_post(a, "2026-04").await.unwrap();
    let e = svc
        .set_asset_output(
            a,
            v.id,
            &AssetOutputInput {
                month: "2026-04".into(),
                units: 2_000,
                note: String::new(),
            },
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "month_posted");
    svc.set_asset_output(
        a,
        v.id,
        &AssetOutputInput {
            month: "2026-06".into(),
            units: 99_000,
            note: String::new(),
        },
    )
    .await
    .unwrap();
    let p = svc.assets_run_preview(a, "2026-06").await.unwrap();
    assert_eq!(p.total, 118_800_000);
    svc.set_asset_output(
        a,
        v.id,
        &AssetOutputInput {
            month: "2026-06".into(),
            units: 150_000,
            note: String::new(),
        },
    )
    .await
    .unwrap();
    let p = svc.assets_run_preview(a, "2026-06").await.unwrap();
    assert_eq!(p.total, 118_800_000);
    svc.assets_run_post(a, "2026-06").await.unwrap();
    let d = svc.get_asset(a, v.id).await.unwrap();
    assert_eq!(d.asset.remaining, 0);
    assert_eq!(d.schedule.len(), 2);
    assert!(d.schedule.iter().all(|l| l.posted));
    assert!(
        svc.upgrade_asset(
            a,
            v.id,
            &AssetUpgradeInput {
                added_cost: 1,
                months: 1,
                source_account: String::new(),
                object_code: String::new(),
                date: None,
                note: String::new()
            }
        )
        .await
        .is_err()
    );
    let s = svc
        .add_asset(a, &card("S", 12_000_000, 12, "", 0))
        .await
        .unwrap();
    assert!(
        svc.set_asset_output(
            a,
            s.id,
            &AssetOutputInput {
                month: "2026-04".into(),
                units: 1,
                note: String::new()
            }
        )
        .await
        .is_err()
    );
    env.verify_clean().await;
}

#[tokio::test]
async fn a_card_with_output_cannot_be_rebuilt_or_changed() {
    let env = bought(120_000_000).await;
    let a = &env.admin;
    let svc = env.db.assets();
    let v = svc
        .add_asset(a, &card("U1", 120_000_000, 60, "units", 100_000))
        .await
        .unwrap();
    svc.set_asset_output(
        a,
        v.id,
        &AssetOutputInput {
            month: "2026-04".into(),
            units: 10,
            note: String::new(),
        },
    )
    .await
    .unwrap();
    svc.assets_run_post(a, "2026-04").await.unwrap();
    let e = svc
        .update_asset(a, v.id, &card("U1", 120_000_000, 60, "units", 90_000))
        .await
        .unwrap_err();
    assert_eq!(e.code, "asset_in_use");
    let e = svc
        .update_asset(a, v.id, &card("U1", 120_000_000, 60, "straight", 0))
        .await
        .unwrap_err();
    assert_eq!(e.code, "asset_in_use");
}

#[tokio::test]
async fn revaluation_changes_cost_and_accumulated_and_re_plans_the_rest() {
    let env = bought(120_000_000).await;
    let a = &env.admin;
    let svc = env.db.assets();
    let v = svc
        .add_asset(a, &card("R1", 120_000_000, 60, "", 0))
        .await
        .unwrap();
    for m in ["2026-04", "2026-05", "2026-06"] {
        svc.assets_run_post(a, m).await.unwrap();
    }
    let r = svc
        .revalue_asset(
            a,
            v.id,
            &AssetRevalueInput {
                new_cost: 150_000_000,
                new_accumulated: None,
                months: 57,
                reserve_account: String::new(),
                date: None,
                note: "Đánh giá lại theo giá thị trường".into(),
            },
        )
        .await
        .expect("revalue");
    assert_eq!(r.cost, 150_000_000);
    assert_eq!((r.accumulated, r.remaining), (7_500_000, 142_500_000));
    assert_eq!((r.months, r.monthly), (57, 2_500_000));
    let m = env.nets().await;
    assert_eq!(n(&m, "211"), 150_000_000);
    assert_eq!(n(&m, "2141"), -7_500_000);
    assert_eq!(n(&m, "412"), -28_500_000);
    let d = svc.get_asset(a, v.id).await.unwrap();
    assert_eq!(d.revalues.len(), 1);
    assert_eq!(
        (
            d.revalues[0].old_cost,
            d.revalues[0].new_cost,
            d.revalues[0].effective_month.as_str()
        ),
        (120_000_000, 150_000_000, "2026-07")
    );
    for row in svc
        .assets_reconciliation(a, date!(2026 - 06 - 30))
        .await
        .unwrap()
    {
        assert_eq!(row.difference, 0, "{}", row.account);
    }
    assert_eq!(
        svc.assets_run_preview(a, "2026-07").await.unwrap().total,
        2_500_000
    );
    svc.assets_run_post(a, "2026-07").await.unwrap();
    let e = svc
        .cancel_asset_revalue(a, v.id, &cancel("nhầm"))
        .await
        .unwrap_err();
    assert_eq!(e.code, "revalue_in_use");
    svc.assets_run_cancel(a, "2026-07", &cancel("x"))
        .await
        .unwrap();
    let back = svc
        .cancel_asset_revalue(a, v.id, &cancel("nhầm"))
        .await
        .unwrap();
    assert_eq!(
        (back.cost, back.accumulated, back.months),
        (120_000_000, 6_000_000, 60)
    );
    assert_eq!(
        svc.assets_run_preview(a, "2026-07").await.unwrap().total,
        2_000_000
    );
    env.verify_clean().await;
}

#[tokio::test]
async fn revaluation_is_checked() {
    let env = bought(120_000_000).await;
    env.account_rules("block").await;
    let a = &env.admin;
    let svc = env.db.assets();
    let v = svc
        .add_asset(a, &card("R1", 120_000_000, 60, "", 0))
        .await
        .unwrap();
    svc.assets_run_post(a, "2026-04").await.unwrap();
    let input = |cost: i64, acc: Option<i64>, months: u32| AssetRevalueInput {
        new_cost: cost,
        new_accumulated: acc,
        months,
        reserve_account: String::new(),
        date: None,
        note: String::new(),
    };
    assert!(
        svc.revalue_asset(a, v.id, &input(0, None, 10))
            .await
            .is_err()
    );
    assert!(
        svc.revalue_asset(a, v.id, &input(100, None, 0))
            .await
            .is_err()
    );
    assert!(
        svc.revalue_asset(a, v.id, &input(120_000_000, Some(2_000_000), 59))
            .await
            .is_err()
    );
    assert!(
        svc.revalue_asset(a, v.id, &input(130_000_000, Some(1_000_000), 59))
            .await
            .is_err()
    );
    assert!(
        svc.revalue_asset(a, v.id, &input(130_000_000, Some(130_000_000), 59))
            .await
            .is_err()
    );
    let mut bad = input(130_000_000, None, 59);
    bad.reserve_account = "6424".into();
    assert!(svc.revalue_asset(a, v.id, &bad).await.is_err());
    let mut late = input(130_000_000, None, 59);
    late.date = Some(date!(2026 - 08 - 31));
    let e = svc.revalue_asset(a, v.id, &late).await.unwrap_err();
    assert_eq!(e.code, "run_first");
    svc.revalue_asset(a, v.id, &input(130_000_000, None, 59))
        .await
        .unwrap();
    assert!(svc.delete_asset(a, v.id).await.is_err());
}

#[tokio::test]
async fn a_count_marks_every_card_and_closes_when_none_is_pending() {
    let env = bought(120_000_000).await;
    let a = &env.admin;
    let svc = env.db.assets();
    let f = svc
        .add_asset(a, &card("F1", 120_000_000, 60, "", 0))
        .await
        .unwrap();
    let mut t = card("T1", 6_000_000, 12, "", 0);
    t.kind = "prepaid".into();
    t.expense_account = "6423".into();
    let p = svc.add_asset(a, &t).await.unwrap();
    for m in ["2026-04", "2026-05"] {
        svc.assets_run_post(a, m).await.unwrap();
    }
    let started = svc
        .start_asset_count(
            a,
            &AssetCountInput {
                date: date!(2026 - 05 - 31),
                scope: String::new(),
                note: "Kiểm kê giữa năm".into(),
            },
        )
        .await
        .unwrap();
    let id = started.summary.id;
    assert_eq!(started.summary.count_no, "KKTS-2026-001");
    assert_eq!((started.summary.lines, started.summary.pending), (2, 2));
    let rem = |code: &str| {
        started
            .lines
            .iter()
            .find(|l| l.code == code)
            .unwrap()
            .remaining
    };
    assert_eq!((rem("F1"), rem("T1")), (116_000_000, 5_000_000));
    let e = svc.close_asset_count(a, id).await.unwrap_err();
    assert_eq!(e.code, "count_pending");
    let line = |asset_id: i64, result: &str| AssetCountLineInput {
        asset_id,
        result: result.into(),
        note: String::new(),
    };
    assert!(
        svc.set_asset_count_line(a, id, &line(f.id, "lost"))
            .await
            .is_err()
    );
    svc.set_asset_count_line(a, id, &line(f.id, "found"))
        .await
        .unwrap();
    let v = svc
        .set_asset_count_line(a, id, &line(p.id, "missing"))
        .await
        .unwrap();
    assert_eq!(
        (v.summary.found, v.summary.missing, v.summary.pending),
        (1, 1, 0)
    );
    assert_eq!(v.missing_value, 5_000_000);
    let v = svc
        .add_asset_count_extra(
            a,
            id,
            &AssetCountExtraInput {
                name: "Máy in cũ".into(),
                location: "Kho 2".into(),
                note: String::new(),
            },
        )
        .await
        .unwrap();
    assert_eq!(v.extras.len(), 1);
    let v = svc.close_asset_count(a, id).await.unwrap();
    assert_eq!(v.summary.status, "closed");
    assert_eq!(
        svc.set_asset_count_line(a, id, &line(f.id, "damaged"))
            .await
            .unwrap_err()
            .code,
        "count_closed"
    );
    assert!(svc.delete_asset_count(a, id).await.is_err());
    svc.reopen_asset_count(a, id).await.unwrap();
    let v = svc
        .set_asset_count_line(a, id, &line(f.id, "damaged"))
        .await
        .unwrap();
    assert_eq!(v.summary.damaged, 1);
    let v = svc
        .remove_asset_count_extra(a, id, v.extras[0].id)
        .await
        .unwrap();
    assert!(v.extras.is_empty());
    assert_eq!(svc.list_asset_counts(a).await.unwrap().len(), 1);
    let second = svc
        .start_asset_count(
            a,
            &AssetCountInput {
                date: date!(2026 - 12 - 31),
                scope: "prepaid".into(),
                note: String::new(),
            },
        )
        .await
        .unwrap();
    assert_eq!(second.summary.count_no, "KKTS-2026-002");
    assert_eq!(second.lines.len(), 1);
    svc.delete_asset_count(a, second.summary.id).await.unwrap();
    assert!(
        svc.start_asset_count(
            a,
            &AssetCountInput {
                date: date!(2026 - 01 - 31),
                scope: String::new(),
                note: String::new()
            }
        )
        .await
        .is_err()
    );
}
