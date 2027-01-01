use time::macros::date;
use vab_app::orders::*;
use vab_app::stock::*;
use vab_app::trade::*;
use vab_testkit::*;

async fn setup() -> TestEnv {
    let env = env_with(false).await;
    env.db
        .stock()
        .add_warehouse(
            &env.admin,
            &NewWarehouseInput {
                code: "K1".into(),
                name: "Kho".into(),
            },
        )
        .await
        .unwrap();
    for (code, name) in [("H1", "Hàng 1"), ("H2", "Hàng 2")] {
        env.db
            .stock()
            .add_stock_item(
                &env.admin,
                &NewStockItemInput {
                    code: code.into(),
                    name: name.into(),
                    unit: "cái".into(),
                    method: "moving_average".into(),
                    inventory_account: "156".into(),
                    cogs_account: "632".into(),
                },
            )
            .await
            .unwrap();
    }
    env.object("KH1", "customer").await;
    env.object("KH2", "customer").await;
    env.object("NCC1", "supplier").await;
    env
}

fn line(item: Option<&str>, qty: &str, price: i64, vat: Option<&str>) -> OrderLineInput {
    OrderLineInput {
        description: if item.is_none() {
            "Dịch vụ lắp đặt".into()
        } else {
            String::new()
        },
        item: item.map(Into::into),
        qty: qty.into(),
        unit_price: price,
        vat_code: vat.map(Into::into),
    }
}

fn input(kind: &str, partner: &str, lines: Vec<OrderLineInput>) -> OrderInput {
    OrderInput {
        kind: kind.into(),
        date: date!(2026 - 03 - 01),
        due_date: Some(date!(2026 - 03 - 20)),
        partner: partner.into(),
        lines,
        memo: String::new(),
        terms: "Thanh toán 30 ngày".into(),
    }
}

async fn stock_in(env: &TestEnv) {
    let buy = TradeInput::new(
        date!(2026 - 02 - 10),
        "NCC1".into(),
        vec![TradeLine {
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
            qty: Some("100".into()),
            amount: 1_000_000,
            vat_code: None,
            account: None,
            vat_amount: None,
            non_deductible: None,
            mode: None,
            stock_account: None,
        }],
    );
    env.db
        .trade()
        .post_purchase(&env.admin, &buy, None)
        .await
        .unwrap();
}

async fn sale(env: &TestEnv, partner: &str, qty: &str, amount: i64) -> TradeView {
    let t = TradeInput::new(
        date!(2026 - 03 - 05),
        partner.into(),
        vec![TradeLine {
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
        }],
    );
    env.db
        .trade()
        .post_sale(&env.admin, &t, None)
        .await
        .unwrap()
}

#[tokio::test]
async fn an_order_computes_its_amounts_and_never_touches_the_books() {
    let env = setup().await;
    stock_in(&env).await;
    let (dr0, cr0) = env.totals().await;
    let moves0: i64 = {
        let mut c = env.db.write_conn().await.unwrap();
        sqlx::query_scalar("SELECT COUNT(*) FROM stock_move")
            .fetch_one(&mut *c)
            .await
            .unwrap()
    };
    let o = env
        .db
        .orders()
        .add_order(
            &env.admin,
            &input(
                "sales_order",
                "KH1",
                vec![
                    line(Some("H1"), "3", 1_234_567, Some("10")),
                    line(None, "1", 500_000, None),
                ],
            ),
        )
        .await
        .unwrap();
    assert_eq!(o.order_no, "DB2026-0001");
    assert_eq!(o.status, "draft");
    assert_eq!(
        (o.net_amount, o.vat_amount, o.gross_amount),
        (4_203_701, 370_370, 4_574_071)
    );
    assert_eq!(o.lines[0].amount, 3_703_701);
    assert_eq!(o.lines[0].unit, "cái");
    assert_eq!(o.lines[0].description, "Hàng 1");
    assert_eq!(o.fulfilment, "none");
    assert_eq!(env.totals().await, (dr0, cr0));
    let moves1: i64 = {
        let mut c = env.db.write_conn().await.unwrap();
        sqlx::query_scalar("SELECT COUNT(*) FROM stock_move")
            .fetch_one(&mut *c)
            .await
            .unwrap()
    };
    assert_eq!(moves0, moves1);
    let q = env
        .db
        .orders()
        .add_order(
            &env.admin,
            &input("quote", "KH1", vec![line(None, "2", 100, None)]),
        )
        .await
        .unwrap();
    let p = env
        .db
        .orders()
        .add_order(
            &env.admin,
            &input(
                "purchase_order",
                "NCC1",
                vec![line(Some("H2"), "5", 10, None)],
            ),
        )
        .await
        .unwrap();
    assert_eq!(
        (q.order_no.as_str(), p.order_no.as_str()),
        ("BG2026-0001", "DM2026-0001")
    );
    env.verify_clean().await;
}

#[tokio::test]
async fn invalid_orders_are_rejected() {
    let env = setup().await;
    let a = &env.admin;
    let ok = || vec![line(None, "1", 100, None)];
    assert!(
        env.db
            .orders()
            .add_order(a, &input("sales_order", "NCC1", ok()))
            .await
            .is_err()
    );
    assert!(
        env.db
            .orders()
            .add_order(a, &input("purchase_order", "KH1", ok()))
            .await
            .is_err()
    );
    assert!(
        env.db
            .orders()
            .add_order(a, &input("invoice", "KH1", ok()))
            .await
            .is_err()
    );
    assert!(
        env.db
            .orders()
            .add_order(a, &input("quote", "KH1", vec![]))
            .await
            .is_err()
    );
    assert!(
        env.db
            .orders()
            .add_order(a, &input("quote", "KH1", vec![line(None, "0", 100, None)]))
            .await
            .is_err()
    );
    assert!(
        env.db
            .orders()
            .add_order(
                a,
                &input("quote", "KH1", vec![line(None, "1,5", 100, None)])
            )
            .await
            .is_err()
    );
    assert!(
        env.db
            .orders()
            .add_order(a, &input("quote", "KH1", vec![line(None, "1", -1, None)]))
            .await
            .is_err()
    );
    assert!(
        env.db
            .orders()
            .add_order(
                a,
                &input("quote", "KH1", vec![line(Some("ZZ"), "1", 1, None)])
            )
            .await
            .is_err()
    );
    assert!(
        env.db
            .orders()
            .add_order(
                a,
                &input("quote", "KH1", vec![line(None, "1", 100, Some("77"))])
            )
            .await
            .is_err()
    );
    let mut nodesc = line(None, "1", 100, None);
    nodesc.description = String::new();
    assert!(
        env.db
            .orders()
            .add_order(a, &input("quote", "KH1", vec![nodesc]))
            .await
            .is_err()
    );
    let mut early = input("quote", "KH1", ok());
    early.due_date = Some(date!(2026 - 02 - 01));
    assert!(env.db.orders().add_order(a, &early).await.is_err());
}

#[tokio::test]
async fn the_life_cycle_of_a_draft_is_enforced() {
    let env = setup().await;
    let a = &env.admin;
    let o = env
        .db
        .orders()
        .add_order(
            a,
            &input("sales_order", "KH1", vec![line(None, "1", 100, None)]),
        )
        .await
        .unwrap();
    let mut upd = input("sales_order", "KH2", vec![line(None, "2", 100, None)]);
    let o2 = env.db.orders().update_order(a, o.id, &upd).await.unwrap();
    assert_eq!((o2.partner.as_str(), o2.net_amount), ("KH2", 200));
    upd.kind = "quote".into();
    assert!(env.db.orders().update_order(a, o.id, &upd).await.is_err());
    env.db.orders().confirm_order(a, o.id).await.unwrap();
    assert_eq!(
        env.db
            .orders()
            .update_order(
                a,
                o.id,
                &input("sales_order", "KH1", vec![line(None, "1", 1, None)])
            )
            .await
            .unwrap_err()
            .code,
        "order_not_draft"
    );
    assert_eq!(
        env.db
            .orders()
            .delete_order(a, o.id)
            .await
            .unwrap_err()
            .code,
        "order_not_draft"
    );
    assert_eq!(
        env.db
            .orders()
            .confirm_order(a, o.id)
            .await
            .unwrap_err()
            .code,
        "order_not_draft"
    );
    assert!(
        env.db
            .orders()
            .cancel_order(
                a,
                o.id,
                &OrderCancelInput {
                    reason: "  ".into()
                }
            )
            .await
            .is_err()
    );
    let c = env
        .db
        .orders()
        .cancel_order(
            a,
            o.id,
            &OrderCancelInput {
                reason: "Khách hủy".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(
        (c.status.as_str(), c.cancel_reason.as_str()),
        ("cancelled", "Khách hủy")
    );
    assert_eq!(
        env.db.orders().close_order(a, o.id).await.unwrap_err().code,
        "order_not_open"
    );
    let d = env
        .db
        .orders()
        .add_order(a, &input("quote", "KH1", vec![line(None, "1", 100, None)]))
        .await
        .unwrap();
    env.db.orders().delete_order(a, d.id).await.unwrap();
    assert!(env.db.orders().get_order(a, d.id).await.is_err());
    let all = env
        .db
        .orders()
        .list_orders(a, None, None, None, None)
        .await
        .unwrap();
    assert_eq!(all.len(), 1);
    assert!(
        env.db
            .orders()
            .list_orders(a, None, Some("draft"), None, None)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn a_quote_becomes_one_sales_order() {
    let env = setup().await;
    let a = &env.admin;
    let q = env
        .db
        .orders()
        .add_order(
            a,
            &input("quote", "KH1", vec![line(Some("H1"), "4", 250, Some("10"))]),
        )
        .await
        .unwrap();
    assert_eq!(
        env.db
            .orders()
            .convert_quote(a, q.id)
            .await
            .unwrap_err()
            .code,
        "order_not_open"
    );
    env.db.orders().confirm_order(a, q.id).await.unwrap();
    let so = env.db.orders().convert_quote(a, q.id).await.unwrap();
    assert_eq!(
        (so.kind.as_str(), so.status.as_str()),
        ("sales_order", "draft")
    );
    assert_eq!(so.source_no.as_deref(), Some("BG2026-0001"));
    assert_eq!((so.net_amount, so.vat_amount), (1_000, 100));
    assert_eq!(so.lines[0].item.as_deref(), Some("H1"));
    let q2 = env.db.orders().get_order(a, q.id).await.unwrap();
    assert_eq!(
        (q2.status.as_str(), q2.converted_to.as_deref()),
        ("closed", Some(so.order_no.as_str()))
    );
    assert!(env.db.orders().convert_quote(a, q.id).await.is_err());
    assert!(env.db.orders().convert_quote(a, so.id).await.is_err());
}

#[tokio::test]
async fn fulfilment_follows_the_linked_documents_and_ignores_cancelled_ones() {
    let env = setup().await;
    let a = &env.admin;
    stock_in(&env).await;
    let o = env
        .db
        .orders()
        .add_order(
            a,
            &input(
                "sales_order",
                "KH1",
                vec![line(Some("H1"), "10", 100_000, None)],
            ),
        )
        .await
        .unwrap();
    let s1 = sale(&env, "KH1", "4", 400_000).await;
    let link = |v: &TradeView| OrderLinkInput {
        voucher_id: v.voucher_id.clone(),
    };
    assert_eq!(
        env.db
            .orders()
            .link_order_document(a, o.id, &link(&s1))
            .await
            .unwrap_err()
            .code,
        "order_not_open"
    );
    env.db.orders().confirm_order(a, o.id).await.unwrap();
    let v = env
        .db
        .orders()
        .link_order_document(a, o.id, &link(&s1))
        .await
        .unwrap();
    assert_eq!(v.fulfilment, "partial");
    assert_eq!(v.lines[0].fulfilled_qty.as_deref(), Some("4"));
    assert_eq!(v.lines[0].remaining_qty.as_deref(), Some("6"));
    assert_eq!(v.fulfilled_net, 400_000);
    assert_eq!(
        env.db
            .orders()
            .link_order_document(a, o.id, &link(&s1))
            .await
            .unwrap_err()
            .code,
        "order_doc_linked"
    );
    let other = sale(&env, "KH2", "1", 100_000).await;
    assert!(
        env.db
            .orders()
            .link_order_document(a, o.id, &link(&other))
            .await
            .is_err()
    );
    let buy = TradeInput::new(
        date!(2026 - 03 - 06),
        "NCC1".into(),
        vec![TradeLine {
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
            qty: Some("1".into()),
            amount: 10,
            vat_code: None,
            account: None,
            vat_amount: None,
            non_deductible: None,
            mode: None,
            stock_account: None,
        }],
    );
    let pb = env.db.trade().post_purchase(a, &buy, None).await.unwrap();
    assert!(
        env.db
            .orders()
            .link_order_document(a, o.id, &link(&pb))
            .await
            .is_err()
    );
    let s2 = sale(&env, "KH1", "6", 600_000).await;
    let v = env
        .db
        .orders()
        .link_order_document(a, o.id, &link(&s2))
        .await
        .unwrap();
    assert_eq!(
        (v.fulfilment.as_str(), v.fulfilled_net),
        ("complete", 1_000_000)
    );
    assert_eq!(v.lines[0].remaining_qty.as_deref(), Some("0"));
    env.db
        .trade()
        .cancel_trade(
            a,
            s2.voucher_id.parse().unwrap(),
            &StockCancelInput {
                reason: "Trả hàng".into(),
                date: None,
            },
        )
        .await
        .unwrap();
    let v = env.db.orders().get_order(a, o.id).await.unwrap();
    assert_eq!(v.fulfilment, "partial");
    assert_eq!(v.lines[0].fulfilled_qty.as_deref(), Some("4"));
    assert!(v.documents.iter().any(|d| !d.active));
    assert_eq!(
        env.db
            .orders()
            .cancel_order(a, o.id, &OrderCancelInput { reason: "x".into() })
            .await
            .unwrap_err()
            .code,
        "order_has_documents"
    );
    env.db
        .orders()
        .unlink_order_document(a, o.id, &s1.voucher_id)
        .await
        .unwrap();
    assert!(
        env.db
            .orders()
            .unlink_order_document(a, o.id, &s1.voucher_id)
            .await
            .is_err()
    );
    env.db
        .orders()
        .cancel_order(
            a,
            o.id,
            &OrderCancelInput {
                reason: "Hết nhu cầu".into(),
            },
        )
        .await
        .unwrap();
    env.verify_clean().await;
}

#[tokio::test]
async fn over_delivery_and_service_only_orders_are_measured_sensibly() {
    let env = setup().await;
    let a = &env.admin;
    stock_in(&env).await;
    let o = env
        .db
        .orders()
        .add_order(
            a,
            &input("sales_order", "KH1", vec![line(Some("H1"), "2", 100, None)]),
        )
        .await
        .unwrap();
    env.db.orders().confirm_order(a, o.id).await.unwrap();
    let s = sale(&env, "KH1", "3", 300).await;
    let v = env
        .db
        .orders()
        .link_order_document(
            a,
            o.id,
            &OrderLinkInput {
                voucher_id: s.voucher_id,
            },
        )
        .await
        .unwrap();
    assert_eq!(v.fulfilment, "complete");
    assert_eq!(
        (
            v.lines[0].fulfilled_qty.as_deref(),
            v.lines[0].remaining_qty.as_deref()
        ),
        (Some("3"), Some("0"))
    );
    let o2 = env
        .db
        .orders()
        .add_order(
            a,
            &input("sales_order", "KH1", vec![line(None, "1", 1_000, None)]),
        )
        .await
        .unwrap();
    env.db.orders().confirm_order(a, o2.id).await.unwrap();
    let svc = TradeInput::new(
        date!(2026 - 03 - 07),
        "KH1".into(),
        vec![TradeLine {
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
            description: "Lắp đặt".into(),
            item: None,
            warehouse: None,
            qty: None,
            amount: 600,
            vat_code: None,
            account: Some("511".into()),
            vat_amount: None,
            non_deductible: None,
            mode: None,
            stock_account: None,
        }],
    );
    let t = env.db.trade().post_sale(a, &svc, None).await.unwrap();
    let v = env
        .db
        .orders()
        .link_order_document(
            a,
            o2.id,
            &OrderLinkInput {
                voucher_id: t.voucher_id,
            },
        )
        .await
        .unwrap();
    assert_eq!((v.fulfilment.as_str(), v.fulfilled_net), ("partial", 600));
    env.db.orders().close_order(a, o2.id).await.unwrap();
    let t2 = env.db.trade().post_sale(a, &svc, None).await.unwrap();
    assert_eq!(
        env.db
            .orders()
            .link_order_document(
                a,
                o2.id,
                &OrderLinkInput {
                    voucher_id: t2.voucher_id
                }
            )
            .await
            .unwrap_err()
            .code,
        "order_not_open"
    );
}

#[tokio::test]
async fn an_open_order_past_its_date_is_flagged_overdue() {
    let env = setup().await;
    let a = &env.admin;
    let o = env
        .db
        .orders()
        .add_order(
            a,
            &input("sales_order", "KH1", vec![line(None, "1", 100, None)]),
        )
        .await
        .unwrap();
    assert!(!o.overdue, "nháp chưa tính quá hạn");
    let c = env.db.orders().confirm_order(a, o.id).await.unwrap();
    assert!(c.overdue);
    let q = env
        .db
        .orders()
        .add_order(a, &input("quote", "KH1", vec![line(None, "1", 100, None)]))
        .await
        .unwrap();
    let q = env.db.orders().confirm_order(a, q.id).await.unwrap();
    assert_eq!(q.fulfilment, "n/a");
    assert!(!q.overdue);
}

#[tokio::test]
async fn permissions_follow_the_trade_module() {
    let env = setup().await;
    let a = &env.admin;
    let viewer = env.user("xem", &["XEM"], false).await;
    let ktt = env.user("ktt", &["KTT"], true).await;
    let o = env
        .db
        .orders()
        .add_order(
            &ktt,
            &input("quote", "KH1", vec![line(None, "1", 100, None)]),
        )
        .await
        .unwrap();
    assert_eq!(
        env.db
            .orders()
            .list_orders(&viewer, None, None, None, None)
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(env.db.orders().get_order(&viewer, o.id).await.is_ok());
    assert!(
        env.db
            .orders()
            .add_order(
                &viewer,
                &input("quote", "KH1", vec![line(None, "1", 100, None)])
            )
            .await
            .is_err()
    );
    assert!(env.db.orders().confirm_order(&viewer, o.id).await.is_err());
    assert!(env.db.orders().delete_order(&viewer, o.id).await.is_err());
    env.db.orders().confirm_order(&ktt, o.id).await.unwrap();
    env.db.orders().close_order(&ktt, o.id).await.unwrap();
    let _ = a;
}
