use time::macros::date;
use vab_app::assets::*;
use vab_testkit::*;

fn card(code: &str) -> NewAssetInput {
    NewAssetInput {
        code: code.into(),
        name: format!("Máy {code}"),
        kind: "fixed".into(),
        cost_account: String::new(),
        credit_account: String::new(),
        expense_account: "6424".into(),
        cost: 120_000_000,
        salvage: 0,
        life_months: 120,
        in_service: date!(2026 - 03 - 15),
        start_rule: String::new(),
        depreciated_before: None,
        method: String::new(),
        total_units: 0,
        note: String::new(),
    }
}

async fn buy(env: &TestEnv, amount: i64) {
    env.db
        .save_and_post(
            &env.admin,
            &voucher(
                "PKT",
                date!(2026 - 03 - 10),
                vec![line("211", "112", amount)],
            ),
            None,
        )
        .await
        .expect("voucher");
}

#[tokio::test]
async fn an_unrun_card_can_be_changed_in_every_field_and_keeps_its_id() {
    let env = env_with(false).await;
    let a = &env.admin;
    buy(&env, 120_000_000).await;
    let first = env.db.assets().add_asset(a, &card("M1")).await.unwrap();
    assert_eq!(
        (first.monthly, first.first_month.as_str()),
        (1_000_000, "2026-04")
    );

    let changed = NewAssetInput {
        code: "M1B".into(),
        name: "Máy ép mới".into(),
        cost: 60_000_000,
        life_months: 60,
        start_rule: "same_month".into(),
        ..card("M1")
    };
    let v = env
        .db
        .assets()
        .update_asset(a, first.id, &changed)
        .await
        .unwrap();
    assert_eq!(v.id, first.id, "giữ số thẻ");
    assert_eq!(
        (
            v.code.as_str(),
            v.name.as_str(),
            v.cost,
            v.months,
            v.monthly,
            v.first_month.as_str(),
            v.start_rule.as_str()
        ),
        (
            "M1B",
            "Máy ép mới",
            60_000_000,
            60,
            1_000_000,
            "2026-03",
            "same_month"
        )
    );
    let list = env.db.assets().list_assets(a, None, false).await.unwrap();
    assert_eq!(list.len(), 1);
    let detail = env.db.assets().get_asset(a, first.id).await.unwrap();
    assert_eq!(detail.schedule.first().unwrap().month, "2026-03");
    assert!(detail.transfers.is_empty());

    let bad = NewAssetInput {
        expense_account: String::new(),
        ..changed.clone()
    };
    assert!(
        env.db
            .assets()
            .update_asset(a, first.id, &bad)
            .await
            .is_err()
    );
    assert_eq!(
        env.db
            .assets()
            .get_asset(a, first.id)
            .await
            .unwrap()
            .asset
            .cost,
        60_000_000
    );

    env.db.assets().add_asset(a, &card("M2")).await.unwrap();
    let dup = NewAssetInput {
        code: "M2".into(),
        ..changed
    };
    assert_eq!(
        env.db
            .assets()
            .update_asset(a, first.id, &dup)
            .await
            .unwrap_err()
            .code,
        "code_exists"
    );
    assert_eq!(
        env.db
            .assets()
            .get_asset(a, first.id)
            .await
            .unwrap()
            .asset
            .code,
        "M1B"
    );
}

#[tokio::test]
async fn a_run_card_only_changes_name_note_and_expense_account_and_the_transfer_is_recorded() {
    let env = env_with(false).await;
    let a = &env.admin;
    buy(&env, 120_000_000).await;
    let c = env.db.assets().add_asset(a, &card("M1")).await.unwrap();
    env.db.assets().assets_run_post(a, "2026-04").await.unwrap();
    env.db.assets().assets_run_post(a, "2026-05").await.unwrap();
    assert_eq!(env.nets().await["6424"], 2_000_000);

    let ok = NewAssetInput {
        name: "Máy ép (phân xưởng 2)".into(),
        note: "chuyển phân xưởng 2".into(),
        ..card("M1")
    };
    let v = env.db.assets().update_asset(a, c.id, &ok).await.unwrap();
    assert_eq!(
        (v.name.as_str(), v.note.as_str()),
        ("Máy ép (phân xưởng 2)", "chuyển phân xưởng 2")
    );
    let e = env
        .db
        .assets()
        .update_asset(
            a,
            c.id,
            &NewAssetInput {
                cost: 100_000_000,
                life_months: 100,
                ..ok.clone()
            },
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "asset_in_use");
    assert!(
        e.message_vi.contains("nguyên giá") && e.message_vi.contains("số tháng"),
        "{}",
        e.message_vi
    );
    let e = env
        .db
        .assets()
        .update_asset(
            a,
            c.id,
            &NewAssetInput {
                code: "KHAC".into(),
                ..ok.clone()
            },
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "asset_in_use");

    let moved = NewAssetInput {
        expense_account: "6414".into(),
        ..ok
    };
    let v = env.db.assets().update_asset(a, c.id, &moved).await.unwrap();
    assert_eq!(v.expense_account, "6414");
    let detail = env.db.assets().get_asset(a, c.id).await.unwrap();
    assert_eq!(detail.transfers.len(), 1);
    let t = &detail.transfers[0];
    assert_eq!(
        (
            t.effective_month.as_str(),
            t.from_account.as_str(),
            t.to_account.as_str()
        ),
        ("2026-06", "6424", "6414")
    );
    assert_eq!(t.by, "admin");
    env.db.assets().assets_run_post(a, "2026-06").await.unwrap();
    let nets = env.nets().await;
    assert_eq!(
        nets["6424"], 2_000_000,
        "hai tháng đã chạy giữ nguyên tài khoản cũ"
    );
    assert_eq!(nets["6414"], 1_000_000, "tháng 6 vào tài khoản mới");
    assert_eq!(nets["2141"], -3_000_000);

    env.db
        .assets()
        .assets_run_cancel(
            a,
            "2026-06",
            &vab_app::stock::StockCancelInput {
                reason: "thử".into(),
                date: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(env.nets().await.get("6414").copied().unwrap_or(0), 0);

    env.db
        .assets()
        .update_asset(
            a,
            c.id,
            &NewAssetInput {
                expense_account: "6424".into(),
                ..moved.clone()
            },
        )
        .await
        .unwrap();
    env.db
        .assets()
        .update_asset(
            a,
            c.id,
            &NewAssetInput {
                expense_account: "6424".into(),
                ..moved
            },
        )
        .await
        .unwrap();
    assert_eq!(
        env.db
            .assets()
            .get_asset(a, c.id)
            .await
            .unwrap()
            .transfers
            .len(),
        2
    );
}

#[tokio::test]
async fn a_disposed_card_cannot_be_edited_and_an_unknown_card_is_refused() {
    let env = env_with(false).await;
    let a = &env.admin;
    buy(&env, 120_000_000).await;
    let c = env.db.assets().add_asset(a, &card("M1")).await.unwrap();
    env.db.assets().assets_run_post(a, "2026-04").await.unwrap();
    env.db
        .assets()
        .dispose_asset(
            a,
            c.id,
            &AssetDisposeInput {
                date: date!(2026 - 04 - 30),
                reason: "hỏng".into(),
                loss_account: String::new(),
                sale: None,
                expense: None,
            },
        )
        .await
        .unwrap();
    let e = env
        .db
        .assets()
        .update_asset(a, c.id, &card("M1"))
        .await
        .unwrap_err();
    assert_eq!(e.code, "asset_disposed");
    assert!(
        env.db
            .assets()
            .update_asset(a, 9_999, &card("M1"))
            .await
            .is_err()
    );
}

#[tokio::test]
async fn a_card_can_be_depreciated_from_the_day_it_is_put_into_use() {
    let env = env_with(false).await;
    let a = &env.admin;
    let by_day = NewAssetInput {
        life_months: 60,
        start_rule: "by_day".into(),
        ..card("M1")
    };
    let made = env.db.assets().add_asset(a, &by_day).await.unwrap();
    assert_eq!(
        (
            made.start_rule.as_str(),
            made.first_month.as_str(),
            made.months
        ),
        ("by_day", "2026-03", 61)
    );
    let mar = env.db.assets().assets_run_post(a, "2026-03").await.unwrap();
    assert_eq!(mar.total, 1_096_774);
    let apr = env.db.assets().assets_run_post(a, "2026-04").await.unwrap();
    assert_eq!(apr.total, 2_000_000);
    let monthly = env.db.assets().add_asset(a, &card("M2")).await.unwrap();
    let v = env
        .db
        .assets()
        .update_asset(
            a,
            monthly.id,
            &NewAssetInput {
                start_rule: "by_day".into(),
                ..card("M2")
            },
        )
        .await
        .unwrap();
    assert_eq!((v.id, v.start_rule.as_str()), (monthly.id, "by_day"));
    env.verify_clean().await;
}
