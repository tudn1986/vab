use time::macros::date;
use vab_app::stock::*;
use vab_app::trade::*;
use vab_domain::VoucherId;
use vab_testkit::*;

fn inv(number: &str, d: time::Date) -> TradeInvoice {
    TradeInvoice {
        form_no: "1".into(),
        series: "C26TAA".into(),
        number: number.into(),
        date: d,
        kind: String::new(),
    }
}

fn goods(item: &str, qty: &str, amount: i64) -> TradeLine {
    TradeLine {
        item: Some(item.into()),
        warehouse: Some("K1".into()),
        qty: Some(qty.into()),
        amount,
        vat_code: Some("10".into()),
        ..Default::default()
    }
}

fn doc(
    partner: &str,
    d: time::Date,
    invoice: Option<TradeInvoice>,
    lines: Vec<TradeLine>,
) -> TradeInput {
    TradeInput {
        invoice,
        ..TradeInput::new(d, partner.into(), lines)
    }
}

async fn setup(env: &TestEnv) {
    let a = &env.admin;
    env.db
        .stock()
        .add_warehouse(
            a,
            &NewWarehouseInput {
                code: "K1".into(),
                name: "Kho chính".into(),
            },
        )
        .await
        .unwrap();
    for code in ["H1", "H2"] {
        env.db
            .stock()
            .add_stock_item(
                a,
                &NewStockItemInput {
                    code: code.into(),
                    name: format!("Hàng {code}"),
                    unit: "cái".into(),
                    method: "moving_average".into(),
                    inventory_account: "156".into(),
                    cogs_account: "632".into(),
                },
            )
            .await
            .unwrap();
    }
}

fn net(n: &std::collections::HashMap<String, i64>, a: &str) -> i64 {
    n.get(a).copied().unwrap_or(0)
}

async fn closing(env: &TestEnv, item: &str) -> (f64, i64) {
    let rows = env
        .db
        .stock()
        .stock_summary(
            &env.admin,
            date!(2026 - 01 - 01),
            date!(2026 - 12 - 31),
            Some(item),
            Some("K1"),
        )
        .await
        .unwrap();
    rows.iter()
        .filter(|r| r.item == item)
        .fold((0.0, 0), |(q, v), r| {
            (
                q + r.closing_qty.parse::<f64>().unwrap(),
                v + r.closing_amount,
            )
        })
}

#[tokio::test]
async fn a_line_discount_lowers_revenue_cost_and_the_vat_base() {
    let env = env().await;
    let a = &env.admin;
    setup(&env).await;
    env.object("NCC1", "supplier").await;
    env.object("KH1", "customer").await;
    let mut l = goods("H1", "10", 2_000_000);
    l.discount = Some(200_000);
    env.db
        .trade()
        .post_purchase(
            a,
            &doc(
                "NCC1",
                date!(2026 - 03 - 02),
                Some(inv("0000001", date!(2026 - 03 - 02))),
                vec![l],
            ),
            None,
        )
        .await
        .expect("purchase");
    let s = TradeLine {
        description: "Lắp đặt".into(),
        amount: 1_000_000,
        discount: Some(100_000),
        vat_code: Some("10".into()),
        ..Default::default()
    };
    let v = env
        .db
        .trade()
        .post_sale(
            a,
            &doc(
                "KH1",
                date!(2026 - 03 - 05),
                Some(inv("0000009", date!(2026 - 03 - 05))),
                vec![s.clone()],
            ),
            None,
        )
        .await
        .expect("sale");
    assert_eq!((v.net_amount, v.vat_amount), (900_000, 90_000));
    let n = env.nets().await;
    assert_eq!(net(&n, "156"), 1_800_000);
    assert_eq!(net(&n, "1331"), 180_000);
    assert_eq!(net(&n, "331"), -1_980_000);
    assert_eq!(net(&n, "511"), -900_000);
    assert_eq!(net(&n, "33311"), -90_000);
    assert_eq!(net(&n, "131"), 990_000);
    assert_eq!(closing(&env, "H1").await, (10.0, 1_800_000));
    let out = vab_reports::vat::invoice_list(
        &env.db,
        "output",
        date!(2026 - 03 - 01),
        date!(2026 - 03 - 31),
    )
    .await
    .unwrap();
    assert_eq!(
        (out.total_base, out.total_vat, out.difference),
        (900_000, 90_000, 0)
    );
    let mut bad = s;
    bad.discount = Some(1_000_000);
    let e = env
        .db
        .trade()
        .post_sale(
            a,
            &doc(
                "KH1",
                date!(2026 - 03 - 06),
                Some(inv("0000010", date!(2026 - 03 - 06))),
                vec![bad],
            ),
            None,
        )
        .await
        .expect_err("discount too big");
    assert!(e.message_vi.contains("chiết khấu"), "{}", e.message_vi);
    env.verify_clean().await;
}

#[tokio::test]
async fn an_import_books_duties_import_vat_and_allocated_costs_into_stock_in_one_voucher() {
    let env = env().await;
    let a = &env.admin;
    setup(&env).await;
    env.object("NCC-US", "supplier").await;
    env.db
        .catalog_ops()
        .set_exchange_rate(a, "USD", date!(2026 - 04 - 01), "25000")
        .await
        .unwrap();
    let line = |item: &str, qty: &str, cents: i64, vnd: i64, duty: i64| TradeLine {
        item: Some(item.into()),
        warehouse: Some("K1".into()),
        qty: Some(qty.into()),
        amount: vnd,
        original: Some(cents),
        import_duty: Some(duty),
        import_vat_code: Some("10".into()),
        ..Default::default()
    };
    let mut d = doc(
        "NCC-US",
        date!(2026 - 04 - 10),
        None,
        vec![
            line("H1", "60", 60_000, 15_000_000, 1_500_000),
            line("H2", "40", 40_000, 10_000_000, 1_000_000),
        ],
    );
    d.currency = Some("USD".into());
    d.customs = Some(TradeInvoice {
        form_no: String::new(),
        series: String::new(),
        number: "TK001".into(),
        date: date!(2026 - 04 - 10),
        kind: String::new(),
    });
    d.costs = vec![TradeCost {
        description: "Vận chuyển".into(),
        amount: 500_000,
        ..Default::default()
    }];
    let v = env
        .db
        .trade()
        .post_purchase(a, &d, None)
        .await
        .expect("import");
    assert_eq!(v.currency, "USD");
    let n = env.nets().await;
    assert_eq!(net(&n, "156"), 28_000_000);
    assert_eq!(net(&n, "3333"), -2_500_000);
    assert_eq!(net(&n, "33312"), -2_750_000);
    assert_eq!(net(&n, "1331"), 2_750_000);
    assert_eq!(net(&n, "331"), -25_500_000);
    assert_eq!(closing(&env, "H1").await, (60.0, 16_800_000));
    assert_eq!(closing(&env, "H2").await, (40.0, 11_200_000));
    let inp = vab_reports::vat::invoice_list(
        &env.db,
        "input",
        date!(2026 - 04 - 01),
        date!(2026 - 04 - 30),
    )
    .await
    .unwrap();
    assert_eq!(inp.rows.len(), 1, "{:?}", inp.rows);
    assert_eq!(inp.rows[0].number, "TK001");
    assert_eq!(
        (inp.total_base, inp.total_vat, inp.difference),
        (27_500_000, 2_750_000, 0)
    );
    env.object("NCC-VC", "supplier").await;
    let mut other = d.clone();
    other.customs.as_mut().unwrap().number = "TK002".into();
    other.costs[0].partner = Some("NCC-VC".into());
    let e = env
        .db
        .trade()
        .post_purchase(a, &other, None)
        .await
        .expect_err("other partner");
    assert!(
        e.message_vi.contains("chứng từ mua hàng riêng"),
        "{}",
        e.message_vi
    );
    for d in [date!(2026 - 04 - 10), date!(2026 - 04 - 30)] {
        let rec = env.db.stock().stock_reconciliation(a, d).await.unwrap();
        assert!(rec.iter().all(|x| x.difference == 0), "{d}: {rec:?}");
    }
    env.verify_clean().await;
}

#[tokio::test]
async fn a_cost_with_its_own_invoice_goes_to_stock_by_quantity_and_its_vat_to_1331() {
    let env = env().await;
    let a = &env.admin;
    setup(&env).await;
    env.object("NCC1", "supplier").await;
    env.object("NCC-VC", "supplier").await;
    let mut d = doc(
        "NCC1",
        date!(2026 - 05 - 04),
        Some(inv("0000021", date!(2026 - 05 - 04))),
        vec![goods("H1", "30", 3_000_000), goods("H2", "10", 5_000_000)],
    );
    d.costs = vec![TradeCost {
        description: "Bốc xếp".into(),
        amount: 400_000,
        partner: Some("NCC-VC".into()),
        allocate: Some("qty".into()),
        invoice: Some(inv("0000777", date!(2026 - 05 - 04))),
        vat_code: Some("10".into()),
        ..Default::default()
    }];
    env.db
        .trade()
        .post_purchase(a, &d, None)
        .await
        .expect("purchase");
    assert_eq!(closing(&env, "H1").await, (30.0, 3_300_000));
    assert_eq!(closing(&env, "H2").await, (10.0, 5_100_000));
    let n = env.nets().await;
    assert_eq!(net(&n, "1331"), 840_000);
    assert_eq!(net(&n, "331"), -(8_800_000 + 440_000));
    let inp = vab_reports::vat::invoice_list(
        &env.db,
        "input",
        date!(2026 - 05 - 01),
        date!(2026 - 05 - 31),
    )
    .await
    .unwrap();
    assert_eq!(inp.rows.len(), 2, "{:?}", inp.rows);
    assert_eq!(
        (inp.total_base, inp.total_vat, inp.difference),
        (8_400_000, 840_000, 0)
    );
    env.verify_clean().await;
}

#[tokio::test]
async fn a_posted_purchase_can_be_edited_in_place_and_cancelled_on_its_receipt_date() {
    let env = env().await;
    let a = &env.admin;
    setup(&env).await;
    env.object("NCC1", "supplier").await;
    let first = doc(
        "NCC1",
        date!(2026 - 06 - 03),
        Some(inv("0000031", date!(2026 - 06 - 03))),
        vec![goods("H1", "10", 1_000_000)],
    );
    let v = env
        .db
        .trade()
        .post_purchase(a, &first, None)
        .await
        .expect("purchase");
    let id: VoucherId = v.voucher_id.parse().unwrap();
    let loaded = env.db.trade().trade_input(a, id).await.expect("input");
    assert_eq!(loaded.lines[0].amount, 1_000_000);
    let mut second = first.clone();
    second.lines[0].qty = Some("12".into());
    second.lines[0].amount = 1_200_000;
    second.lines[0].discount = Some(100_000);
    let v2 = env
        .db
        .trade()
        .update_trade(a, id, &second)
        .await
        .expect("edit");
    assert_eq!(v2.voucher_no, v.voucher_no);
    assert_eq!(v2.voucher_id, v.voucher_id);
    assert!(v2.active);
    assert_eq!((v2.net_amount, v2.vat_amount), (1_100_000, 110_000));
    let n = env.nets().await;
    assert_eq!(net(&n, "156"), 1_100_000);
    assert_eq!(net(&n, "331"), -1_210_000);
    assert_eq!(closing(&env, "H1").await, (12.0, 1_100_000));
    assert_eq!(
        env.db.trade().trade_input(a, id).await.unwrap().lines[0].discount,
        Some(100_000)
    );
    let inp = vab_reports::vat::invoice_list(
        &env.db,
        "input",
        date!(2026 - 06 - 01),
        date!(2026 - 06 - 30),
    )
    .await
    .unwrap();
    assert_eq!(
        (inp.total_base, inp.total_vat, inp.difference),
        (1_100_000, 110_000, 0)
    );
    let e = env
        .db
        .trade()
        .cancel_trade(
            a,
            id,
            &StockCancelInput {
                reason: "nhập nhầm".into(),
                date: Some(date!(2026 - 06 - 20)),
            },
        )
        .await
        .expect_err("other date");
    assert_eq!(e.code, "cancel_date_fixed");
    env.db
        .trade()
        .cancel_trade(
            a,
            id,
            &StockCancelInput {
                reason: "nhập nhầm".into(),
                date: None,
            },
        )
        .await
        .expect("cancel");
    assert_eq!(net(&env.nets().await, "156"), 0);
    let e = env
        .db
        .trade()
        .update_trade(a, id, &second)
        .await
        .expect_err("cancelled");
    assert_eq!(e.code, "already_reversed");
    for d in [date!(2026 - 06 - 03), date!(2026 - 06 - 30)] {
        let rec = env.db.stock().stock_reconciliation(a, d).await.unwrap();
        assert!(rec.iter().all(|x| x.difference == 0), "{d}: {rec:?}");
    }
    env.verify_clean().await;
}

#[tokio::test]
async fn editing_a_purchase_with_a_stale_version_is_refused() {
    let env = env().await;
    let a = &env.admin;
    setup(&env).await;
    env.object("NCC1", "supplier").await;
    let first = doc(
        "NCC1",
        date!(2026 - 06 - 03),
        Some(inv("0000041", date!(2026 - 06 - 03))),
        vec![goods("H1", "10", 1_000_000)],
    );
    let v = env
        .db
        .trade()
        .post_purchase(a, &first, None)
        .await
        .expect("purchase");
    let id: VoucherId = v.voucher_id.parse().unwrap();
    let mut second = first.clone();
    second.lines[0].amount = 1_200_000;
    let e = env
        .db
        .trade()
        .update_trade_checked(a, id, &second, Some(0))
        .await
        .expect_err("stale");
    assert!(format!("{e:?}").contains("version_conflict"), "{e:?}");
    let v2 = env
        .db
        .trade()
        .update_trade(a, id, &second)
        .await
        .expect("edit");
    assert_eq!(v2.net_amount, 1_200_000);
    let mut third = first.clone();
    third.lines[0].amount = 1_300_000;
    let e = env
        .db
        .trade()
        .update_trade_checked(a, id, &third, Some(1))
        .await
        .expect_err("stale after edit");
    assert!(format!("{e:?}").contains("version_conflict"), "{e:?}");
    let again = env.db.trade().get_trade(a, id).await.unwrap();
    assert_eq!(again.net_amount, 1_200_000, "bản cất sau không được ghi đè");
    env.verify_clean().await;
}
