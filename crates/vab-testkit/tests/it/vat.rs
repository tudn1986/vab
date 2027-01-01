use time::macros::date;
use vab_app::stock::StockCancelInput;
use vab_app::trade::*;
use vab_app::vat::VatOffsetInput;
use vab_testkit::*;

fn inv(series: &str, number: &str, d: time::Date) -> TradeInvoice {
    TradeInvoice {
        form_no: "1".into(),
        series: series.into(),
        number: number.into(),
        date: d,
        kind: String::new(),
    }
}

fn service(account: &str, amount: i64, vat: &str) -> TradeLine {
    TradeLine {
        seller: None,
        filled: Vec::new(),
        cogs_account: None,
        vat_account: None,
        lot_no: String::new(),
        expiry: None,
        antidumping_duty: None,
        antidumping_account: None,
        unreasonable: None,
        discount: None,
        original: None,
        import_duty: None,
        excise_duty: None,
        env_duty: None,
        import_vat_code: None,
        import_vat_amount: None,
        unit: None,
        unit_price: None,
        dims: Default::default(),
        description: "Dịch vụ".into(),
        item: None,
        warehouse: None,
        qty: None,
        amount,
        vat_code: Some(vat.into()),
        account: Some(account.into()),
        vat_amount: None,
        non_deductible: None,
        mode: None,
        stock_account: None,
    }
}

async fn trade(
    env: &TestEnv,
    sale: bool,
    d: time::Date,
    number: &str,
    amount: i64,
    vat: &str,
) -> TradeView {
    let input = TradeInput {
        invoice: Some(inv(if sale { "C26TBB" } else { "C26TAA" }, number, d)),
        ..TradeInput::new(
            d,
            if sale { "KH1" } else { "NCC1" }.into(),
            vec![service(if sale { "511" } else { "6427" }, amount, vat)],
        )
    };
    if sale {
        env.db
            .trade()
            .post_sale(&env.admin, &input, None)
            .await
            .expect("sale")
    } else {
        env.db
            .trade()
            .post_purchase(&env.admin, &input, None)
            .await
            .expect("purchase")
    }
}

fn period(from: time::Date, to: time::Date) -> VatOffsetInput {
    VatOffsetInput { from, to }
}

fn cancel(reason: &str) -> StockCancelInput {
    StockCancelInput {
        reason: reason.into(),
        date: None,
    }
}

async fn setup() -> TestEnv {
    let env = env_with(false).await;
    env.object("KH1", "customer").await;
    env.object("NCC1", "supplier").await;
    env
}

#[tokio::test]
async fn summary_offset_and_carry_forward_over_two_periods() {
    let env = setup().await;
    let a = &env.admin;
    trade(&env, false, date!(2026 - 01 - 05), "101", 1_000_000, "10").await;
    trade(&env, true, date!(2026 - 01 - 20), "1", 800_000, "10").await;
    let jan = vab_reports::vat::summary(&env.db, date!(2026 - 01 - 01), date!(2026 - 01 - 31))
        .await
        .unwrap();
    assert_eq!(jan.rows.len(), 1);
    let r = &jan.rows[0];
    assert_eq!(
        (
            r.vat_code.as_str(),
            r.output_base,
            r.output_vat,
            r.input_base,
            r.input_vat
        ),
        ("10", 800_000, 80_000, 1_000_000, 100_000)
    );
    assert_eq!(
        (
            jan.carried_in,
            jan.deductible,
            jan.payable,
            jan.carry_forward
        ),
        (0, 100_000, 0, 20_000)
    );
    assert_eq!(
        (
            jan.ledger_payable,
            jan.ledger_deductible,
            jan.offset_in_period
        ),
        (80_000, 100_000, 0)
    );

    let o = env
        .db
        .vat_ops()
        .vat_offset_post(a, &period(date!(2026 - 01 - 01), date!(2026 - 01 - 31)))
        .await
        .unwrap();
    assert_eq!(
        (o.amount, o.payable_after, o.carry_forward_after),
        (80_000, 0, 20_000)
    );
    let n = env.nets().await;
    assert_eq!(
        (n.get("33311").copied(), n.get("1331").copied()),
        (Some(0), Some(20_000))
    );
    for (dir, vat) in [("input", 100_000), ("output", 80_000)] {
        let l = vab_reports::vat::invoice_list(
            &env.db,
            dir,
            date!(2026 - 01 - 01),
            date!(2026 - 01 - 31),
        )
        .await
        .unwrap();
        assert_eq!(
            (l.total_vat, l.ledger_vat, l.difference),
            (vat, vat, 0),
            "{dir}"
        );
    }
    let e = env
        .db
        .vat_ops()
        .vat_offset_post(a, &period(date!(2026 - 01 - 01), date!(2026 - 01 - 31)))
        .await
        .expect_err("order");
    assert_eq!(e.code, "vat_offset_order");

    trade(&env, true, date!(2026 - 02 - 10), "2", 1_000_000, "10").await;
    let feb = vab_reports::vat::summary(&env.db, date!(2026 - 02 - 01), date!(2026 - 02 - 28))
        .await
        .unwrap();
    assert_eq!(
        (
            feb.carried_in,
            feb.input_vat,
            feb.deductible,
            feb.output_vat,
            feb.payable,
            feb.carry_forward
        ),
        (20_000, 0, 20_000, 100_000, 80_000, 0)
    );
    let o2 = env
        .db
        .vat_ops()
        .vat_offset_post(a, &period(date!(2026 - 02 - 01), date!(2026 - 02 - 28)))
        .await
        .unwrap();
    assert_eq!(
        (o2.amount, o2.payable_after, o2.carry_forward_after),
        (20_000, 80_000, 0)
    );
    let n = env.nets().await;
    assert_eq!(
        (n.get("33311").copied(), n.get("1331").copied()),
        (Some(-80_000), Some(0))
    );
    let jan_again =
        vab_reports::vat::summary(&env.db, date!(2026 - 01 - 01), date!(2026 - 01 - 31))
            .await
            .unwrap();
    assert_eq!(jan_again.offset_in_period, 80_000);

    let list = env.db.vat_ops().vat_offsets(a).await.unwrap();
    assert_eq!(
        list.iter().map(|x| x.amount).collect::<Vec<_>>(),
        [20_000, 80_000]
    );
    let e = env
        .db
        .vat_ops()
        .vat_offset_cancel(a, list[1].id, &cancel("x"))
        .await
        .expect_err("latest");
    assert_eq!(e.code, "not_latest_offset");
    env.db
        .vat_ops()
        .vat_offset_cancel(a, list[0].id, &cancel("tính lại"))
        .await
        .unwrap();
    env.db
        .vat_ops()
        .vat_offset_cancel(a, list[1].id, &cancel("tính lại"))
        .await
        .unwrap();
    let n = env.nets().await;
    assert_eq!(
        (n.get("33311").copied(), n.get("1331").copied()),
        (Some(-180_000), Some(100_000))
    );
    env.verify_clean().await;
}

#[tokio::test]
async fn nothing_to_offset_books_nothing_and_a_cancelled_sale_leaves_the_summary() {
    let env = setup().await;
    let a = &env.admin;
    let o = env
        .db
        .vat_ops()
        .vat_offset_post(a, &period(date!(2026 - 01 - 01), date!(2026 - 01 - 31)))
        .await
        .unwrap();
    assert_eq!((o.id, o.amount, o.voucher_no), (0, 0, None));
    assert!(env.db.vat_ops().vat_offsets(a).await.unwrap().is_empty());

    let sale = trade(&env, true, date!(2026 - 01 - 20), "1", 800_000, "10").await;
    assert_eq!(
        vab_reports::vat::summary(&env.db, date!(2026 - 01 - 01), date!(2026 - 01 - 31))
            .await
            .unwrap()
            .payable,
        80_000
    );
    let id = sale.voucher_id.parse().unwrap();
    let rev = StockCancelInput {
        reason: "lập nhầm".into(),
        date: None,
    };
    env.db.trade().cancel_trade(a, id, &rev).await.unwrap();
    let s = vab_reports::vat::summary(&env.db, date!(2026 - 01 - 01), date!(2026 - 01 - 31))
        .await
        .unwrap();
    assert_eq!((s.output_vat, s.payable), (0, 0));
    trade(&env, true, date!(2026 - 01 - 25), "2", 500_000, "10").await;
    let o = env
        .db
        .vat_ops()
        .vat_offset_post(a, &period(date!(2026 - 01 - 01), date!(2026 - 01 - 31)))
        .await
        .unwrap();
    assert_eq!(o.amount, 0);
    assert_eq!(o.payable_after, 50_000);
    let viewer = env.user("viewer", &["XEM"], false).await;
    assert!(
        env.db
            .vat_ops()
            .vat_offset_post(
                &viewer,
                &period(date!(2026 - 02 - 01), date!(2026 - 02 - 28))
            )
            .await
            .is_err()
    );
}
