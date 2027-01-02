use time::Date;
use time::macros::date;
use vab_app::orders::*;
use vab_app::stock::*;
use vab_app::trade::*;
use vab_testkit::*;

fn tline(qty: &str, amount: i64) -> TradeLine {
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
        description: String::new(),
        item: Some("H1".into()),
        warehouse: Some("K1".into()),
        qty: Some(qty.into()),
        amount,
        vat_code: None,
        account: None,
        vat_amount: None,
        non_deductible: None,
        mode: None,
        stock_account: None,
    }
}

fn trade(d: Date, partner: &str, qty: &str, amount: i64) -> TradeInput {
    TradeInput::new(d, partner.into(), vec![tline(qty, amount)])
}

fn order(d: Date, qty: &str) -> OrderInput {
    OrderInput {
        kind: "sales_order".into(),
        date: d,
        due_date: None,
        partner: "KH1".into(),
        lines: vec![OrderLineInput {
            description: String::new(),
            item: Some("H1".into()),
            qty: qty.into(),
            unit_price: 100_000,
            vat_code: None,
        }],
        memo: String::new(),
        terms: String::new(),
    }
}

#[tokio::test]
async fn order_profit_is_revenue_of_linked_sales_less_their_costed_issues() {
    let env = env_with(false).await;
    let a = &env.admin;
    env.db
        .stock()
        .add_warehouse(
            a,
            &NewWarehouseInput {
                code: "K1".into(),
                name: "Kho".into(),
            },
        )
        .await
        .unwrap();
    env.db
        .stock()
        .add_stock_item(
            a,
            &NewStockItemInput {
                code: "H1".into(),
                name: "Hàng 1".into(),
                unit: "cái".into(),
                method: "moving_average".into(),
                inventory_account: "156".into(),
                cogs_account: "632".into(),
            },
        )
        .await
        .unwrap();
    env.object("KH1", "customer").await;
    env.object("NCC1", "supplier").await;
    env.db
        .trade()
        .post_purchase(
            a,
            &trade(date!(2026 - 02 - 10), "NCC1", "100", 1_000_000),
            None,
        )
        .await
        .unwrap();
    let o1 = env
        .db
        .orders()
        .add_order(a, &order(date!(2026 - 03 - 01), "10"))
        .await
        .unwrap();
    let o2 = env
        .db
        .orders()
        .add_order(a, &order(date!(2026 - 03 - 15), "5"))
        .await
        .unwrap();
    env.db.orders().confirm_order(a, o1.id).await.unwrap();
    let s1 = env
        .db
        .trade()
        .post_sale(a, &trade(date!(2026 - 03 - 05), "KH1", "4", 400_000), None)
        .await
        .unwrap();
    env.db
        .orders()
        .link_order_document(
            a,
            o1.id,
            &OrderLinkInput {
                voucher_id: s1.voucher_id.clone(),
            },
        )
        .await
        .unwrap();
    let rows = env.db.ext101h().order_profit(a, None, None).await.unwrap();
    assert_eq!(rows.len(), 2);
    let r1 = &rows[0];
    assert_eq!(
        (r1.order_id, r1.revenue, r1.documents, r1.order_net),
        (o1.id, 400_000, 1, 1_000_000)
    );
    assert!(
        (r1.cogs, r1.uncosted) == (0, 1) || (r1.cogs, r1.uncosted) == (40_000, 0),
        "{r1:?}"
    );
    env.db
        .stock()
        .stock_costing_post(a, date!(2026 - 03 - 31))
        .await
        .unwrap();
    let rows = env.db.ext101h().order_profit(a, None, None).await.unwrap();
    let r1 = &rows[0];
    assert_eq!((r1.cogs, r1.uncosted, r1.profit), (40_000, 0, 360_000));
    assert_eq!(
        (r1.partner.as_str(), r1.status.as_str()),
        ("KH1", "confirmed")
    );
    for r in &rows {
        let lines = env
            .db
            .trade_line_report(
                Some("sale"),
                date!(2026 - 01 - 01),
                date!(2026 - 12 - 31),
                None,
                None,
                true,
                Some(&r.order_no),
            )
            .await
            .unwrap();
        assert_eq!(lines.iter().map(|l| l.amount).sum::<i64>(), r.revenue);
    }
    let r2 = &rows[1];
    assert_eq!(
        (r2.order_id, r2.revenue, r2.cogs, r2.documents),
        (o2.id, 0, 0, 0)
    );
    let late = env
        .db
        .ext101h()
        .order_profit(a, Some(date!(2026 - 03 - 02)), Some(date!(2026 - 03 - 31)))
        .await
        .unwrap();
    assert_eq!(
        late.iter().map(|r| r.order_id).collect::<Vec<_>>(),
        vec![o2.id]
    );
    env.db
        .orders()
        .cancel_order(
            a,
            o2.id,
            &OrderCancelInput {
                reason: "Khách đổi ý".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(
        env.db
            .ext101h()
            .order_profit(a, None, None)
            .await
            .unwrap()
            .len(),
        1
    );
    env.verify_clean().await;
}
