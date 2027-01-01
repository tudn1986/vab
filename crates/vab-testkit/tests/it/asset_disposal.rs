use time::macros::date;
use vab_app::assets::*;
use vab_app::stock::StockCancelInput;
use vab_app::trade::TradeInvoice;
use vab_reports::vat::invoice_list;
use vab_testkit::*;

fn machine(code: &str, cost: i64, months: u32) -> NewAssetInput {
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

fn invoice(series: &str, number: &str) -> TradeInvoice {
    TradeInvoice {
        form_no: "1".into(),
        series: series.into(),
        number: number.into(),
        date: date!(2026 - 06 - 20),
        kind: String::new(),
    }
}

fn deal(partner: &str, amount: i64) -> AssetDisposeDeal {
    AssetDisposeDeal {
        partner: partner.into(),
        invoice: None,
        amount,
        vat_code: None,
        settlement: String::new(),
        account: None,
        description: String::new(),
    }
}

fn dispose(sale: Option<AssetDisposeDeal>, expense: Option<AssetDisposeDeal>) -> AssetDisposeInput {
    AssetDisposeInput {
        date: date!(2026 - 06 - 20),
        reason: "Bán máy cũ".into(),
        loss_account: String::new(),
        sale,
        expense,
    }
}

fn cancel(reason: &str) -> StockCancelInput {
    StockCancelInput {
        reason: reason.into(),
        date: None,
    }
}

async fn setup() -> (TestEnv, i64) {
    let env = env_with(false).await;
    env.object("KH1", "customer").await;
    env.object("NCC1", "supplier").await;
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
    let card = env
        .db
        .assets()
        .add_asset(&env.admin, &machine("M1", 120_000_000, 120))
        .await
        .expect("card");
    for m in ["2026-04", "2026-05", "2026-06"] {
        env.db
            .assets()
            .assets_run_post(&env.admin, m)
            .await
            .expect(m);
    }
    (env, card.id)
}

fn n(m: &std::collections::HashMap<String, i64>, code: &str) -> i64 {
    m.get(code).copied().unwrap_or(0)
}

#[tokio::test]
async fn a_sale_with_vat_and_a_cost_with_vat_are_booked_with_the_write_off() {
    let (env, id) = setup().await;
    let a = &env.admin;
    let sale = AssetDisposeDeal {
        invoice: Some(invoice("C26TAA", "101")),
        vat_code: Some("10".into()),
        ..deal("KH1", 100_000_000)
    };
    let cost = AssetDisposeDeal {
        invoice: Some(invoice("C26TBB", "55")),
        vat_code: Some("10".into()),
        ..deal("NCC1", 2_000_000)
    };
    let v = env
        .db
        .assets()
        .dispose_asset(a, id, &dispose(Some(sale), Some(cost)))
        .await
        .expect("dispose");
    assert!(!v.active);
    let m = env.nets().await;
    assert_eq!((n(&m, "211"), n(&m, "2141")), (0, 0));
    assert_eq!(n(&m, "811"), 119_000_000);
    assert_eq!(n(&m, "711"), -100_000_000);
    assert_eq!(n(&m, "33311"), -10_000_000);
    assert_eq!(n(&m, "131"), 110_000_000);
    assert_eq!(n(&m, "1331"), 200_000);
    assert_eq!(n(&m, "331"), -2_200_000);

    let d = env.db.assets().get_asset(a, id).await.unwrap();
    let dp = d.disposal.expect("disposal");
    assert_eq!(dp.date, "2026-06-20");
    assert_eq!(dp.remaining_value, 117_000_000);
    assert!(dp.write_off_voucher_no.is_some());
    let s = dp.sale.expect("sale");
    assert_eq!(
        (s.net_amount, s.vat_amount, s.partner.as_str()),
        (100_000_000, 10_000_000, "KH1")
    );
    assert!(s.invoice_no.ends_with("C26TAA 101"), "{}", s.invoice_no);
    let c = dp.expense.expect("expense");
    assert_eq!((c.net_amount, c.vat_amount), (2_000_000, 200_000));
    assert_eq!(dp.result, -19_000_000);

    let out = invoice_list(
        &env.db,
        "output",
        date!(2026 - 06 - 01),
        date!(2026 - 06 - 30),
    )
    .await
    .unwrap();
    assert_eq!(out.rows.len(), 1);
    assert_eq!(
        (
            out.rows[0].number.as_str(),
            out.rows[0].base,
            out.rows[0].vat
        ),
        ("101", 100_000_000, 10_000_000)
    );
    assert_eq!(out.difference, 0);
    let inp = invoice_list(
        &env.db,
        "input",
        date!(2026 - 06 - 01),
        date!(2026 - 06 - 30),
    )
    .await
    .unwrap();
    assert_eq!(
        (inp.total_base, inp.total_vat, inp.difference),
        (2_000_000, 200_000, 0)
    );
    env.verify_clean().await;

    let back = env
        .db
        .assets()
        .undispose_asset(a, id, &cancel("nhầm"))
        .await
        .unwrap();
    assert!(back.active);
    let m = env.nets().await;
    for code in ["711", "811", "33311", "131", "1331", "331"] {
        assert_eq!(n(&m, code), 0, "{code}");
    }
    assert_eq!((n(&m, "211"), n(&m, "2141")), (120_000_000, -3_000_000));
    let out = invoice_list(
        &env.db,
        "output",
        date!(2026 - 06 - 01),
        date!(2026 - 06 - 30),
    )
    .await
    .unwrap();
    assert!(out.rows.is_empty());
    assert!(
        env.db
            .assets()
            .get_asset(a, id)
            .await
            .unwrap()
            .disposal
            .is_none()
    );
    env.verify_clean().await;

    let cash = AssetDisposeDeal {
        settlement: "cash".into(),
        ..deal("KH1", 90_000_000)
    };
    env.db
        .assets()
        .dispose_asset(a, id, &dispose(Some(cash), None))
        .await
        .expect("again");
    let m = env.nets().await;
    assert_eq!(n(&m, "111"), 90_000_000);
    assert_eq!(n(&m, "711"), -90_000_000);
    assert_eq!(n(&m, "811"), 117_000_000);
    assert_eq!(n(&m, "33311"), 0);
    let dp = env
        .db
        .assets()
        .get_asset(a, id)
        .await
        .unwrap()
        .disposal
        .unwrap();
    assert_eq!(dp.result, -27_000_000);
    env.verify_clean().await;
}

#[tokio::test]
async fn a_wrong_sale_leaves_nothing_booked() {
    let (env, id) = setup().await;
    let a = &env.admin;
    let before = env.nets().await;
    let bad_inputs = [
        AssetDisposeDeal {
            vat_code: Some("10".into()),
            ..deal("KH1", 1_000_000)
        },
        deal("KH1", 0),
        deal(" ", 1_000_000),
        deal("NCC1", 1_000_000),
        deal("ZZZ", 1_000_000),
    ];
    for (i, b) in bad_inputs.into_iter().enumerate() {
        let r = env
            .db
            .assets()
            .dispose_asset(a, id, &dispose(Some(b), None))
            .await;
        assert!(r.is_err(), "case {i}");
        assert_eq!(env.nets().await, before, "case {i} wrote something");
    }
    let good_sale = deal("KH1", 1_000_000);
    let r = env
        .db
        .assets()
        .dispose_asset(a, id, &dispose(Some(good_sale), Some(deal("KH1", 500_000))))
        .await;
    assert!(r.is_err());
    assert_eq!(env.nets().await, before);
    assert!(
        env.db
            .assets()
            .get_asset(a, id)
            .await
            .unwrap()
            .disposal
            .is_none()
    );
    assert!(env.db.assets().get_asset(a, id).await.unwrap().asset.active);
    env.verify_clean().await;
}

#[tokio::test]
async fn scrap_of_a_prepaid_expense_can_be_sold_for_cash() {
    let env = env_with(false).await;
    let a = &env.admin;
    env.object("KH1", "customer").await;
    env.db
        .save_and_post(
            a,
            &voucher(
                "PKT",
                date!(2026 - 02 - 05),
                vec![line("242", "112", 6_000_000)],
            ),
            None,
        )
        .await
        .unwrap();
    let mut card = machine("CC1", 6_000_000, 6);
    card.kind = "prepaid".into();
    card.expense_account = "6423".into();
    card.in_service = date!(2026 - 02 - 10);
    let card = env.db.assets().add_asset(a, &card).await.unwrap();
    for m in ["2026-03", "2026-04", "2026-05"] {
        env.db.assets().assets_run_post(a, m).await.unwrap();
    }
    let mut inp = dispose(
        Some(AssetDisposeDeal {
            settlement: "cash".into(),
            ..deal("KH1", 500_000)
        }),
        None,
    );
    inp.date = date!(2026 - 05 - 20);
    env.db
        .assets()
        .dispose_asset(a, card.id, &inp)
        .await
        .unwrap();
    let m = env.nets().await;
    assert_eq!(n(&m, "242"), 0);
    assert_eq!(n(&m, "6423"), 6_000_000);
    assert_eq!(n(&m, "711"), -500_000);
    assert_eq!(n(&m, "111"), 500_000);
    let dp = env
        .db
        .assets()
        .get_asset(a, card.id)
        .await
        .unwrap()
        .disposal
        .unwrap();
    assert_eq!((dp.remaining_value, dp.result), (3_000_000, -2_500_000));
    env.verify_clean().await;
}

#[tokio::test]
async fn a_disposal_with_a_sale_needs_the_trade_permission_and_one_without_does_not() {
    use vab_domain::permission::{Action, Function};
    let (env, id) = setup().await;
    let crud = Action::USE | Action::CREATE | Action::EDIT | Action::DELETE | Action::PRINT;
    let mut grants = vec![
        (Function::Assets, crud | Action::POST | Action::UNPOST),
        (
            Function::GeneralJournal,
            crud | Action::POST | Action::UNPOST,
        ),
        (Function::Reports, Action::USE),
    ];
    env.db
        .users()
        .set_role_grants(&env.admin, "KTTH", &grants)
        .await
        .expect("grants");
    let ts = env.user("ts", &["KTTH"], true).await;

    let before = env.totals().await;
    let sale = AssetDisposeDeal {
        invoice: Some(invoice("C26TAA", "101")),
        vat_code: Some("10".into()),
        ..deal("KH1", 100_000_000)
    };
    let e = env
        .db
        .assets()
        .dispose_asset(&ts, id, &dispose(Some(sale.clone()), None))
        .await
        .expect_err("no trade permission");
    assert_eq!(e.code, "forbidden");
    assert_eq!(env.totals().await, before);
    assert!(
        env.db
            .assets()
            .get_asset(&ts, id)
            .await
            .expect("card")
            .asset
            .active
    );

    grants.push((Function::Trade, crud | Action::POST));
    env.db
        .users()
        .set_role_grants(&env.admin, "KTTH", &grants)
        .await
        .expect("grants 2");
    let ts = env.user("ts2", &["KTTH"], true).await;
    let v = env
        .db
        .assets()
        .dispose_asset(&ts, id, &dispose(Some(sale), None))
        .await
        .expect("dispose with the permission");
    assert!(!v.active);

    let e = env
        .db
        .assets()
        .undispose_asset(&ts, id, &cancel("nhầm"))
        .await
        .expect_err("no trade unpost");
    assert_eq!(e.code, "forbidden");
    assert!(
        !env.db
            .assets()
            .get_asset(&env.admin, id)
            .await
            .expect("card")
            .asset
            .active
    );
}

#[tokio::test]
async fn a_disposal_without_documents_needs_only_the_assets_permission() {
    use vab_domain::permission::{Action, Function};
    let (env, id) = setup().await;
    let crud = Action::USE | Action::CREATE | Action::EDIT | Action::DELETE | Action::PRINT;
    env.db
        .users()
        .set_role_grants(
            &env.admin,
            "KTTH",
            &[
                (Function::Assets, crud | Action::POST | Action::UNPOST),
                (
                    Function::GeneralJournal,
                    crud | Action::POST | Action::UNPOST,
                ),
                (Function::Reports, Action::USE),
            ],
        )
        .await
        .expect("grants");
    let ts = env.user("ts", &["KTTH"], true).await;
    let v = env
        .db
        .assets()
        .dispose_asset(&ts, id, &dispose(None, None))
        .await
        .expect("dispose");
    assert!(!v.active);
    let back = env
        .db
        .assets()
        .undispose_asset(&ts, id, &cancel("nhầm"))
        .await
        .expect("undispose without documents");
    assert!(back.active);
}
