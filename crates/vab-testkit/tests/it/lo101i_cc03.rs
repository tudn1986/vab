use time::macros::date;
use vab_app::assets::*;
use vab_app::stock::StockCancelInput;
use vab_testkit::*;

fn tool(code: &str, cost: i64, months: u32) -> NewAssetInput {
    NewAssetInput {
        code: code.into(),
        name: format!("Công cụ {code}"),
        kind: "prepaid".into(),
        cost_account: String::new(),
        credit_account: String::new(),
        expense_account: "6423".into(),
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

fn adjust(cost: i64, allocated: i64, months: u32, account: &str) -> AssetRevalueInput {
    AssetRevalueInput {
        new_cost: cost,
        new_accumulated: Some(allocated),
        months,
        reserve_account: account.into(),
        date: None,
        note: "Biên bản kiểm tra CCDC hỏng một phần".into(),
    }
}

fn n(m: &std::collections::HashMap<String, i64>, code: &str) -> i64 {
    m.get(code).copied().unwrap_or(0)
}

#[tokio::test]
async fn a_tool_card_adjusts_what_is_left_to_allocate_and_the_months_left() {
    let env = env_with(false).await;
    env.account_rules("block").await;
    let a = &env.admin;
    let svc = env.db.assets();
    let t = svc
        .add_asset(a, &tool("CC1", 12_000_000, 12))
        .await
        .unwrap();
    assert_eq!(t.monthly, 1_000_000);
    for m in ["2026-04", "2026-05", "2026-06"] {
        svc.assets_run_post(a, m).await.unwrap();
    }
    assert!(
        svc.revalue_asset(a, t.id, &adjust(10_000_000, 6_000_000, 4, "6423"))
            .await
            .is_err()
    );
    assert!(
        svc.revalue_asset(a, t.id, &adjust(12_000_000, 6_000_000, 4, ""))
            .await
            .is_err()
    );
    let r = svc
        .revalue_asset(a, t.id, &adjust(12_000_000, 6_000_000, 4, "6423"))
        .await
        .expect("điều chỉnh CCDC");
    assert_eq!(r.cost, 12_000_000);
    assert_eq!((r.accumulated, r.remaining), (6_000_000, 6_000_000));
    assert_eq!((r.months, r.monthly), (4, 1_500_000));
    let m = env.nets().await;
    assert_eq!(n(&m, "6423"), 6_000_000);
    assert_eq!(n(&m, &t.credit_account), -6_000_000);
    svc.assets_run_post(a, "2026-07").await.unwrap();
    assert_eq!(n(&env.nets().await, "6423"), 7_500_000);
    svc.assets_run_cancel(
        a,
        "2026-07",
        &StockCancelInput {
            reason: "Kiểm thử".into(),
            date: None,
        },
    )
    .await
    .unwrap();
    let back = svc
        .cancel_asset_revalue(
            a,
            t.id,
            &StockCancelInput {
                reason: "Kiểm thử".into(),
                date: None,
            },
        )
        .await
        .expect("hủy điều chỉnh");
    assert_eq!(
        (back.accumulated, back.remaining, back.monthly),
        (3_000_000, 9_000_000, 1_000_000)
    );
    assert_eq!(n(&env.nets().await, "6423"), 3_000_000);
}
