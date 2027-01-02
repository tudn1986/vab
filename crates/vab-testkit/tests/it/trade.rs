use time::macros::date;
use vab_app::stock::*;
use vab_app::trade::*;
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

fn goods(item: &str, qty: &str, amount: i64, vat: &str) -> TradeLine {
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
        item: Some(item.into()),
        warehouse: Some("K1".into()),
        qty: Some(qty.into()),
        amount,
        vat_code: Some(vat.into()),
        account: None,
        vat_amount: None,
        non_deductible: None,
        mode: None,
        stock_account: None,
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
        .expect("wh");
    env.db
        .stock()
        .add_stock_item(
            &env.admin,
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
        .expect("item");
    env.object("KH1", "customer").await;
    env.object("NCC1", "supplier").await;
    env
}

async fn count(env: &TestEnv, sql: &'static str) -> i64 {
    let mut c = env.db.write_conn().await.expect("conn");
    sqlx::query_scalar(sql)
        .fetch_one(&mut *c)
        .await
        .expect("count")
}

#[tokio::test]
async fn purchase_sale_costing_and_the_books_agree() {
    let env = setup().await;
    let a = &env.admin;

    let buy = TradeInput {
        invoice: Some(inv("C26TAA", "0000101", date!(2026 - 01 - 05))),
        ..TradeInput::new(
            date!(2026 - 01 - 05),
            "NCC1".into(),
            vec![goods("H1", "10", 1_000_000, "10")],
        )
    };
    let p = env
        .db
        .trade()
        .post_purchase(a, &buy, Some("p-1"))
        .await
        .expect("purchase");
    assert_eq!(
        (p.net_amount, p.vat_amount, p.gross_amount),
        (1_000_000, 100_000, 1_100_000)
    );
    assert!(p.active);
    assert_eq!(p.stock_moves.len(), 1);
    let again = env
        .db
        .trade()
        .post_purchase(a, &buy, Some("p-1"))
        .await
        .expect("retry");
    assert_eq!(again.voucher_id, p.voucher_id);
    assert_eq!(count(&env, "SELECT COUNT(*) FROM stock_move").await, 1);

    let sell = TradeInput {
        invoice: Some(inv("C26TBB", "0000001", date!(2026 - 01 - 10))),
        ..TradeInput::new(
            date!(2026 - 01 - 10),
            "KH1".into(),
            vec![goods("H1", "4", 800_000, "10")],
        )
    };
    let s = env
        .db
        .trade()
        .post_sale(a, &sell, None)
        .await
        .expect("sale");
    assert_eq!(
        (s.net_amount, s.vat_amount, s.gross_amount),
        (800_000, 80_000, 880_000)
    );

    let mut big = sell.clone();
    big.lines = vec![goods("H1", "7", 100_000, "10")];
    big.invoice = Some(inv("C26TBB", "0000002", date!(2026 - 01 - 11)));
    let err = env
        .db
        .trade()
        .post_sale(a, &big, None)
        .await
        .expect_err("stock");
    assert_eq!(err.code, "insufficient_stock");

    let run = env
        .db
        .stock()
        .stock_costing_post(a, date!(2026 - 01 - 31))
        .await
        .expect("cost");
    assert_eq!(run.total_cost, 400_000);

    let nets = env.nets().await;
    for (code, expect) in [
        ("156", 600_000),
        ("1331", 100_000),
        ("331", -1_100_000),
        ("131", 880_000),
        ("511", -800_000),
        ("33311", -80_000),
        ("632", 400_000),
    ] {
        assert_eq!(nets.get(code).copied(), Some(expect), "account {code}");
    }

    let b = env
        .db
        .partner_balances(a, "131", date!(2026 - 01 - 01), date!(2026 - 01 - 31))
        .await
        .expect("131");
    assert_eq!(
        (b.rows[0].object_code.as_str(), b.rows[0].closing_debit),
        ("KH1", 880_000)
    );
    let b = env
        .db
        .partner_balances(a, "331", date!(2026 - 01 - 01), date!(2026 - 01 - 31))
        .await
        .expect("331");
    assert_eq!(
        (b.rows[0].object_code.as_str(), b.rows[0].closing_credit),
        ("NCC1", 1_100_000)
    );

    assert_eq!(
        count(
            &env,
            "SELECT COUNT(*) FROM invoice_line WHERE role = 'goods' AND direction = 'input'"
        )
        .await,
        1
    );
    assert_eq!(
        count(&env, "SELECT COALESCE(SUM(amount), 0) FROM invoice_line WHERE role = 'vat' AND direction IS NOT 'x'").await,
        180_000
    );

    let input = vab_reports::vat::invoice_list(
        &env.db,
        "input",
        date!(2026 - 01 - 01),
        date!(2026 - 01 - 31),
    )
    .await
    .expect("input");
    assert_eq!(
        (input.rows.len(), input.total_base, input.total_vat),
        (1, 1_000_000, 100_000)
    );
    let output = vab_reports::vat::invoice_list(
        &env.db,
        "output",
        date!(2026 - 01 - 01),
        date!(2026 - 01 - 31),
    )
    .await
    .expect("output");
    assert_eq!(
        (output.rows.len(), output.total_base, output.total_vat),
        (1, 800_000, 80_000)
    );
    assert_eq!(output.rows[0].number, "0000001");

    let rec = env
        .db
        .stock()
        .stock_reconciliation(a, date!(2026 - 01 - 31))
        .await
        .expect("recon");
    assert_eq!((rec[0].ledger, rec[0].sub_ledger), (600_000, 600_000));

    let list = env
        .db
        .trade()
        .list_trades(
            a,
            Some("sale"),
            date!(2026 - 01 - 01),
            date!(2026 - 01 - 31),
        )
        .await
        .expect("list");
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].invoice_no, "1 C26TBB 0000001");

    let cancel = StockCancelInput {
        reason: "hủy".into(),
        date: None,
    };
    let err = env
        .db
        .trade()
        .cancel_trade(
            a,
            vab_domain::VoucherId::from_uuid(s.voucher_id.parse().expect("uuid")),
            &cancel,
        )
        .await
        .expect_err("costed");
    assert_eq!(err.code, "issue_costed");
    let runs = env.db.stock().stock_costing_runs(a).await.expect("runs");
    let rid = vab_domain::VoucherId::from_uuid(runs[0].voucher_id.parse().expect("uuid"));
    env.db
        .stock()
        .stock_cancel_costing(
            a,
            rid,
            &StockCancelInput {
                reason: "tính lại".into(),
                date: None,
            },
        )
        .await
        .expect("undo costing");
    env.db
        .trade()
        .cancel_trade(
            a,
            vab_domain::VoucherId::from_uuid(s.voucher_id.parse().expect("uuid")),
            &cancel,
        )
        .await
        .expect("cancel sale");
    let nets = env.nets().await;
    assert_eq!(nets.get("131").copied().unwrap_or(0), 0);
    assert_eq!(nets.get("511").copied().unwrap_or(0), 0);
    assert_eq!(
        count(&env, "SELECT COUNT(*) FROM stock_move WHERE kind = 'issue'").await,
        0
    );
    assert!(
        !env.db
            .trade()
            .get_trade(
                a,
                vab_domain::VoucherId::from_uuid(s.voucher_id.parse().expect("uuid"))
            )
            .await
            .expect("get")
            .active
    );
    env.verify_clean().await;
}

#[tokio::test]
async fn an_invoice_with_two_rates_and_cash_settlement() {
    let env = setup().await;
    let a = &env.admin;
    let buy = TradeInput {
        invoice: Some(inv("C26TAA", "0000555", date!(2026 - 02 - 03))),
        settlement: "cash".into(),
        memo: "Dịch vụ tháng 2".into(),
        ..TradeInput::new(
            date!(2026 - 02 - 03),
            "NCC1".into(),
            vec![
                service("6427", 1_000_000, "10"),
                service("6427", 500_000, "8"),
            ],
        )
    };
    let v = env
        .db
        .trade()
        .post_purchase(a, &buy, None)
        .await
        .expect("purchase");
    assert_eq!((v.vat_amount, v.gross_amount), (140_000, 1_640_000));
    let nets = env.nets().await;
    assert_eq!(nets.get("6427").copied(), Some(1_500_000));
    assert_eq!(nets.get("1331").copied(), Some(140_000));
    assert_eq!(nets.get("111").copied(), Some(-1_640_000));
    assert!(!nets.contains_key("331"));
    assert_eq!(
        count(
            &env,
            "SELECT COUNT(DISTINCT vat_code) FROM invoice_line WHERE role = 'goods'"
        )
        .await,
        2
    );
    assert_eq!(
        count(&env, "SELECT COUNT(*) FROM invoice_line WHERE role = 'vat'").await,
        2
    );
    let mut free = buy.clone();
    free.invoice = Some(inv("C26TAA", "0000556", date!(2026 - 02 - 04)));
    free.lines = vec![service("6427", 200_000, "KCT")];
    let f = env
        .db
        .trade()
        .post_purchase(a, &free, None)
        .await
        .expect("exempt");
    assert_eq!((f.vat_amount, f.gross_amount), (0, 200_000));
    env.verify_clean().await;
}

#[tokio::test]
async fn bad_documents_are_refused() {
    let env = setup().await;
    let a = &env.admin;
    let ok = TradeInput {
        invoice: Some(inv("C26TBB", "0000009", date!(2026 - 02 - 03))),
        ..TradeInput::new(
            date!(2026 - 02 - 03),
            "KH1".into(),
            vec![service("511", 100_000, "10")],
        )
    };
    let mut x = ok.clone();
    x.partner = "NCC1".into();
    assert!(env.db.trade().post_sale(a, &x, None).await.is_err());
    let mut x = ok.clone();
    x.lines[0].vat_code = None;
    assert!(env.db.trade().post_sale(a, &x, None).await.is_err());
    let mut x = ok.clone();
    x.invoice = None;
    assert!(env.db.trade().post_sale(a, &x, None).await.is_err());
    let mut x = ok.clone();
    x.lines[0].vat_code = Some("77".into());
    assert!(env.db.trade().post_sale(a, &x, None).await.is_err());
    let mut x = ok.clone();
    x.lines.clear();
    assert!(env.db.trade().post_sale(a, &x, None).await.is_err());
    let mut x = ok.clone();
    x.lines[0].amount = 0;
    assert!(env.db.trade().post_sale(a, &x, None).await.is_err());
    let mut x = ok.clone();
    x.settlement = "barter".into();
    assert!(env.db.trade().post_sale(a, &x, None).await.is_err());
    let mut x = ok.clone();
    x.lines[0].item = Some("H1".into());
    assert!(env.db.trade().post_sale(a, &x, None).await.is_err());
    assert_eq!(count(&env, "SELECT COUNT(*) FROM trade_doc").await, 0);
    assert_eq!(count(&env, "SELECT COUNT(*) FROM voucher").await, 0);
    env.db.trade().post_sale(a, &ok, None).await.expect("ok");
    env.verify_clean().await;
}

#[tokio::test]
async fn offsetting_a_receivable_against_a_payable() {
    let env = setup().await;
    let a = &env.admin;
    env.object("KH2", "customer").await;
    env.object("NCC2", "supplier").await;
    let sale = TradeInput::new(
        date!(2026 - 03 - 01),
        "KH2".into(),
        vec![TradeLine {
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
            vat_code: None,
            ..service("511", 600_000, "10")
        }],
    );
    env.db
        .trade()
        .post_sale(a, &sale, None)
        .await
        .expect("sale");
    let buy = TradeInput {
        voucher_no: None,
        currency: None,
        exchange_rate: None,
        rate_reason: String::new(),
        customs: None,
        costs: vec![],
        deliverer: String::new(),
        buyer: None,
        attachments: String::new(),
        reference: String::new(),
        partner: "NCC2".into(),
        lines: vec![TradeLine {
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
            vat_code: None,
            ..service("6427", 1_000_000, "10")
        }],
        ..sale.clone()
    };
    env.db
        .trade()
        .post_purchase(a, &buy, None)
        .await
        .expect("purchase");
    let off = |amount| OffsetInput {
        payable_account: None,
        receivable_account: None,
        currency: None,
        exchange_rate: None,
        original: None,
        date: date!(2026 - 03 - 31),
        customer: "KH2".into(),
        supplier: "NCC2".into(),
        amount,
        memo: String::new(),
        three_party_reason: String::new(),
    };
    let err = env
        .db
        .trade()
        .partner_offset(a, &off(700_000), None)
        .await
        .expect_err("too much");
    assert_eq!(err.code, "offset_exceeds_balance");
    env.db
        .trade()
        .partner_offset(a, &off(600_000), None)
        .await
        .expect("offset");
    let nets = env.nets().await;
    assert_eq!(nets.get("131").copied(), Some(0));
    assert_eq!(nets.get("331").copied(), Some(-400_000));
    assert!(
        env.db
            .trade()
            .partner_offset(a, &off(1), None)
            .await
            .is_err()
    );
    env.verify_clean().await;
}

#[tokio::test]
async fn a_typed_vat_follows_the_invoice_and_a_big_gap_needs_a_reason() {
    let env = setup().await;
    let a = &env.admin;
    let d = date!(2026 - 03 - 05);
    let doc = |n: &str, amount: i64, vat_amount: Option<i64>, reason: Option<&str>| TradeInput {
        invoice: Some(inv("C26TCC", n, d)),
        vat_reason: reason.map(str::to_owned),
        ..TradeInput::new(
            d,
            "NCC1".into(),
            vec![TradeLine {
                discount: None,
                original: None,
                import_duty: None,
                excise_duty: None,
                env_duty: None,
                import_vat_code: None,
                import_vat_amount: None,
                vat_amount,
                ..service("6427", amount, "10")
            }],
        )
    };
    let v = env
        .db
        .trade()
        .post_purchase(a, &doc("1", 1_005, Some(100), None), None)
        .await
        .expect("small gap");
    assert_eq!(v.vat_amount, 100);
    let err = env
        .db
        .trade()
        .post_purchase(a, &doc("2", 1_000_000, Some(100_050), None), None)
        .await
        .expect_err("reason needed");
    assert!(err.message_vi.contains("lý do"), "{}", err.message_vi);
    let v = env
        .db
        .trade()
        .post_purchase(
            a,
            &doc("3", 1_000_000, Some(100_050), Some("Theo hóa đơn")),
            None,
        )
        .await
        .expect("with reason");
    assert_eq!((v.vat_amount, v.gross_amount), (100_050, 1_100_050));
    let v = env
        .db
        .trade()
        .post_purchase(a, &doc("4", 1_000_000, None, None), None)
        .await
        .expect("auto");
    assert_eq!(v.vat_amount, 100_000);
    assert!(
        env.db
            .trade()
            .post_purchase(a, &doc("5", 1_000_000, Some(-1), None), None)
            .await
            .is_err()
    );
    let mut x = doc("6", 1_000_000, Some(5), None);
    x.invoice = None;
    x.lines[0].vat_code = None;
    assert!(env.db.trade().post_purchase(a, &x, None).await.is_err());
    env.verify_clean().await;
}

#[tokio::test]
async fn non_deductible_vat_goes_into_the_cost_and_a_cash_account_is_checked() {
    let env = setup().await;
    env.account_rules("block").await;
    let a = &env.admin;
    let d = date!(2026 - 03 - 06);
    let doc = |n: &str, nd: Option<bool>, settlement: &str, acct: Option<&str>| TradeInput {
        invoice: Some(inv("C26TDD", n, d)),
        settlement: settlement.into(),
        settlement_account: acct.map(str::to_owned),
        ..TradeInput::new(
            d,
            "NCC1".into(),
            vec![TradeLine {
                discount: None,
                original: None,
                import_duty: None,
                excise_duty: None,
                env_duty: None,
                import_vat_code: None,
                import_vat_amount: None,
                non_deductible: nd,
                ..service("6427", 1_000_000, "10")
            }],
        )
    };
    let v = env
        .db
        .trade()
        .post_purchase(a, &doc("1", None, "credit", None), None)
        .await
        .expect("deductible");
    assert_eq!(
        (v.net_amount, v.vat_amount, v.gross_amount),
        (1_000_000, 100_000, 1_100_000)
    );
    let v = env
        .db
        .trade()
        .post_purchase(a, &doc("2", Some(true), "credit", None), None)
        .await
        .expect("non deductible");
    assert_eq!(
        (v.net_amount, v.vat_amount, v.gross_amount),
        (1_100_000, 0, 1_100_000)
    );
    assert!(
        env.db
            .trade()
            .post_purchase(a, &doc("3", None, "cash", Some("156")), None)
            .await
            .is_err()
    );
    assert!(
        env.db
            .trade()
            .post_purchase(a, &doc("4", None, "credit", Some("111")), None)
            .await
            .is_err()
    );
    let sale = TradeInput {
        voucher_no: None,
        currency: None,
        exchange_rate: None,
        rate_reason: String::new(),
        customs: None,
        costs: vec![],
        deliverer: String::new(),
        buyer: None,
        attachments: String::new(),
        reference: String::new(),
        partner: "KH1".into(),
        lines: vec![TradeLine {
            discount: None,
            original: None,
            import_duty: None,
            excise_duty: None,
            env_duty: None,
            import_vat_code: None,
            import_vat_amount: None,
            non_deductible: Some(true),
            ..service("511", 1_000_000, "10")
        }],
        ..doc("5", None, "credit", None)
    };
    assert!(env.db.trade().post_sale(a, &sale, None).await.is_err());
    env.verify_clean().await;
}

#[tokio::test]
async fn a_purchase_line_can_go_straight_to_cost_without_the_warehouse() {
    let env = setup().await;
    env.account_rules("block").await;
    let a = &env.admin;
    let d = date!(2026 - 03 - 07);
    let doc = |n: &str, line: TradeLine| TradeInput {
        invoice: Some(inv("C26TEE", n, d)),
        ..TradeInput::new(d, "NCC1".into(), vec![line])
    };
    let direct = TradeLine {
        discount: None,
        original: None,
        import_duty: None,
        excise_duty: None,
        env_duty: None,
        import_vat_code: None,
        import_vat_amount: None,
        item: Some("H1".into()),
        warehouse: None,
        qty: Some("10".into()),
        mode: Some("direct".into()),
        account: Some("6427".into()),
        ..service("6427", 500_000, "10")
    };
    let v = env
        .db
        .trade()
        .post_purchase(a, &doc("1", direct.clone()), None)
        .await
        .expect("direct");
    assert!(v.stock_moves.is_empty());
    assert_eq!((v.net_amount, v.vat_amount), (500_000, 50_000));
    let mut s = goods("H1", "10", 500_000, "10");
    s.account = Some("6427".into());
    assert!(
        env.db
            .trade()
            .post_purchase(a, &doc("2", s), None)
            .await
            .is_err()
    );
    let v = env
        .db
        .trade()
        .post_purchase(a, &doc("3", goods("H1", "10", 500_000, "10")), None)
        .await
        .expect("stock");
    assert_eq!(v.stock_moves.len(), 1);
    let mut x = direct.clone();
    x.mode = Some("bogus".into());
    assert!(
        env.db
            .trade()
            .post_purchase(a, &doc("4", x), None)
            .await
            .is_err()
    );
    let mut y = direct.clone();
    y.account = None;
    assert!(
        env.db
            .trade()
            .post_purchase(a, &doc("5", y), None)
            .await
            .is_err()
    );
    let mut z = direct.clone();
    z.account = Some("331".into());
    assert!(
        env.db
            .trade()
            .post_purchase(a, &doc("6", z), None)
            .await
            .is_err()
    );
    let sale = TradeInput {
        voucher_no: None,
        currency: None,
        exchange_rate: None,
        rate_reason: String::new(),
        customs: None,
        costs: vec![],
        deliverer: String::new(),
        buyer: None,
        attachments: String::new(),
        reference: String::new(),
        partner: "KH1".into(),
        lines: vec![TradeLine {
            discount: None,
            original: None,
            import_duty: None,
            excise_duty: None,
            env_duty: None,
            import_vat_code: None,
            import_vat_amount: None,
            mode: Some("direct".into()),
            ..service("511", 100_000, "10")
        }],
        ..doc("7", service("511", 1, "10"))
    };
    assert!(env.db.trade().post_sale(a, &sale, None).await.is_err());
    env.verify_clean().await;
}

#[tokio::test]
async fn a_purchase_line_into_the_warehouse_can_pick_the_inventory_account() {
    let env = setup().await;
    env.account_rules("block").await;
    let a = &env.admin;
    let d = date!(2026 - 03 - 08);
    let doc = |n: &str, line: TradeLine| TradeInput {
        invoice: Some(inv("C26TEF", n, d)),
        ..TradeInput::new(d, "NCC1".into(), vec![line])
    };
    let mut s = goods("H1", "10", 500_000, "10");
    s.account = Some("152".into());
    let v = env
        .db
        .trade()
        .post_purchase(a, &doc("1", s), None)
        .await
        .expect("into 152");
    assert_eq!(v.stock_moves.len(), 1);
    env.db
        .trade()
        .post_purchase(a, &doc("2", goods("H1", "10", 300_000, "10")), None)
        .await
        .expect("into 156");
    let nets = env.nets().await;
    assert_eq!(nets.get("152").copied(), Some(500_000));
    assert_eq!(nets.get("156").copied(), Some(300_000));
    let mut sale_line = TradeLine {
        discount: None,
        original: None,
        import_duty: None,
        excise_duty: None,
        env_duty: None,
        import_vat_code: None,
        import_vat_amount: None,
        item: Some("H1".into()),
        warehouse: Some("K1".into()),
        qty: Some("3".into()),
        ..service("511", 90_000, "10")
    };
    let sale = |n: &str, line: TradeLine| TradeInput {
        voucher_no: None,
        currency: None,
        exchange_rate: None,
        rate_reason: String::new(),
        customs: None,
        costs: vec![],
        deliverer: String::new(),
        buyer: None,
        attachments: String::new(),
        reference: String::new(),
        partner: "KH1".into(),
        lines: vec![line],
        ..doc(n, service("511", 1, "10"))
    };
    let err = env
        .db
        .trade()
        .post_sale(a, &sale("3", sale_line.clone()), None)
        .await
        .expect_err("ambiguous");
    assert_eq!(err.code, "choose_inventory_account");
    sale_line.stock_account = Some("152".into());
    env.db
        .trade()
        .post_sale(a, &sale("4", sale_line), None)
        .await
        .expect("sale from 152");
    env.verify_clean().await;
}
