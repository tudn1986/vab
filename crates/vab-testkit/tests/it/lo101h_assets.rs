use time::macros::date;
use vab_app::assets::*;
use vab_app::stock::StockCancelInput;
use vab_testkit::*;

fn card(code: &str, cost: i64) -> NewAssetInput {
    NewAssetInput {
        code: code.into(),
        name: format!("Máy {code}"),
        kind: "fixed".into(),
        cost_account: String::new(),
        credit_account: String::new(),
        expense_account: "6424".into(),
        cost,
        salvage: 0,
        life_months: 60,
        in_service: date!(2026 - 03 - 15),
        start_rule: String::new(),
        depreciated_before: None,
        method: String::new(),
        total_units: 0,
        note: String::new(),
    }
}

fn n(m: &std::collections::HashMap<String, i64>, code: &str) -> i64 {
    m.get(code).copied().unwrap_or(0)
}

#[tokio::test]
async fn a_card_books_its_cost_once_and_the_booking_can_be_reversed() {
    let env = env_with(false).await;
    let a = &env.admin;
    let c = env
        .db
        .assets()
        .add_asset(a, &card("M1", 120_000_000))
        .await
        .unwrap();
    let inc = AssetIncreaseInput {
        date: None,
        source_account: "112".into(),
        object_code: String::new(),
        memo: String::new(),
    };
    let d = env.db.assets().increase_asset(a, c.id, &inc).await.unwrap();
    let i = d.increase.expect("increase");
    assert_eq!(
        (i.amount, i.date.as_str(), i.source_account.as_str()),
        (120_000_000, "2026-03-15", "112")
    );
    assert!(i.voucher_no.is_some());
    let m = env.nets().await;
    assert_eq!(n(&m, "211"), 120_000_000);
    assert_eq!(n(&m, "112"), -120_000_000);

    let again = env
        .db
        .assets()
        .increase_asset(a, c.id, &inc)
        .await
        .unwrap_err();
    assert_eq!(again.code, "asset_increased");
    assert_eq!(
        env.db
            .assets()
            .delete_asset(a, c.id)
            .await
            .unwrap_err()
            .code,
        "asset_increased"
    );
    let mut changed = card("M1", 100_000_000);
    assert_eq!(
        env.db
            .assets()
            .update_asset(a, c.id, &changed)
            .await
            .unwrap_err()
            .code,
        "asset_increased"
    );
    changed.cost = 120_000_000;
    changed.name = "Máy M1 mới".into();
    env.db
        .assets()
        .update_asset(a, c.id, &changed)
        .await
        .unwrap();
    let c2 = env
        .db
        .assets()
        .add_asset(a, &card("M2", 10_000_000))
        .await
        .unwrap();
    let same = AssetIncreaseInput {
        source_account: "211".into(),
        ..inc.clone()
    };
    assert!(
        env.db
            .assets()
            .increase_asset(a, c2.id, &same)
            .await
            .is_err()
    );

    let cancel = StockCancelInput {
        reason: "Nhập nhầm".into(),
        date: None,
    };
    let d = env
        .db
        .assets()
        .cancel_asset_increase(a, c.id, &cancel)
        .await
        .unwrap();
    assert!(d.increase.is_none());
    let m = env.nets().await;
    assert_eq!(n(&m, "211"), 0);
    assert_eq!(n(&m, "112"), 0);
    env.db.assets().delete_asset(a, c.id).await.unwrap();
}

#[tokio::test]
async fn an_old_card_with_depreciation_before_the_books_is_not_booked_again() {
    let env = env_with(false).await;
    let a = &env.admin;
    let mut old = card("CU", 60_000_000);
    old.in_service = date!(2024 - 01 - 10);
    let c = env.db.assets().add_asset(a, &old).await.unwrap();
    let inc = AssetIncreaseInput {
        date: None,
        source_account: "411".into(),
        object_code: String::new(),
        memo: String::new(),
    };
    let e = env
        .db
        .assets()
        .increase_asset(a, c.id, &inc)
        .await
        .unwrap_err();
    assert_eq!(e.code, "asset_before_books");
}
