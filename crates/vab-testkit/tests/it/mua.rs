use time::macros::date;
use vab_app::purchase::*;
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

fn goods(item: &str, qty: &str, cents: i64, vnd: i64) -> TradeLine {
    TradeLine {
        item: Some(item.into()),
        warehouse: Some("K1".into()),
        qty: Some(qty.into()),
        amount: vnd,
        original: Some(cents),
        ..Default::default()
    }
}

fn usd(partner: &str, d: time::Date, rate: &str, lines: Vec<TradeLine>) -> TradeInput {
    TradeInput {
        currency: Some("USD".into()),
        exchange_rate: Some(rate.into()),
        rate_reason: "Tỷ giá ngày giao dịch".into(),
        ..TradeInput::new(d, partner.into(), lines)
    }
}

fn why() -> StockCancelInput {
    StockCancelInput {
        reason: "Lập sai".into(),
        date: None,
    }
}

async fn setup(env: &TestEnv) {
    let a = &env.admin;
    let s = env.db.stock();
    s.add_warehouse(
        a,
        &NewWarehouseInput {
            code: "K1".into(),
            name: "Kho chính".into(),
        },
    )
    .await
    .unwrap();
    for code in ["H1", "H2"] {
        s.add_stock_item(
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
    for p in ["NCC-US", "HANG-TAU", "BAO-HIEM"] {
        env.object(p, "supplier").await;
    }
    for (code, rate) in [("USD", "25000"), ("EUR", "27000")] {
        env.db
            .catalog_ops()
            .set_exchange_rate(a, code, date!(2026 - 04 - 01), rate)
            .await
            .unwrap();
    }
}

fn net(n: &std::collections::HashMap<String, i64>, a: &str) -> i64 {
    n.get(a).copied().unwrap_or(0)
}

async fn closing(env: &TestEnv, item: &str) -> i64 {
    env.db
        .stock()
        .stock_summary(
            &env.admin,
            date!(2026 - 01 - 01),
            date!(2026 - 12 - 31),
            Some(item),
            Some("K1"),
        )
        .await
        .unwrap()
        .iter()
        .find(|r| r.account == "156")
        .map_or(0, |r| r.closing_amount)
}

async fn recon_ok(env: &TestEnv) {
    let rows = env
        .db
        .stock()
        .stock_reconciliation(&env.admin, date!(2026 - 12 - 31))
        .await
        .unwrap();
    assert!(rows.iter().all(|r| r.difference == 0), "{rows:?}");
}

async fn costs(env: &TestEnv) -> Vec<PurchaseCostView> {
    env.db
        .purchase()
        .list_purchase_costs(&env.admin, date!(2026 - 01 - 01), date!(2026 - 12 - 31))
        .await
        .unwrap()
        .into_iter()
        .filter(|c| c.active)
        .collect()
}

fn import() -> TradeInput {
    let line = |item: &str, qty: &str, cents: i64, vnd: i64, duty: i64| TradeLine {
        import_duty: Some(duty),
        import_vat_code: Some("10".into()),
        ..goods(item, qty, cents, vnd)
    };
    let mut d = usd(
        "NCC-US",
        date!(2026 - 04 - 10),
        "25000",
        vec![
            line("H1", "60", 60_000, 15_000_000, 1_842_000),
            line("H2", "40", 40_000, 10_000_000, 1_228_000),
        ],
    );
    d.customs = Some(inv("TK001", date!(2026 - 04 - 10)));
    d.pre_costs = vec![
        PreCustomsCost {
            description: "Cước tàu".into(),
            partner: "HANG-TAU".into(),
            currency: Some("EUR".into()),
            original: Some(20_000),
            ..Default::default()
        },
        PreCustomsCost {
            description: "Bảo hiểm lô hàng".into(),
            partner: "BAO-HIEM".into(),
            amount: 300_000,
            allocate: Some("qty".into()),
            ..Default::default()
        },
    ];
    d
}

#[tokio::test]
async fn freight_in_another_currency_from_another_vendor_enters_the_customs_value_and_the_stock() {
    let env = env().await;
    let a = &env.admin;
    setup(&env).await;
    let v = env
        .db
        .trade()
        .post_purchase(a, &import(), Some("nk-1"))
        .await
        .expect("import");
    let id: VoucherId = v.voucher_id.parse().unwrap();
    env.db
        .trade()
        .post_purchase(a, &import(), Some("nk-1"))
        .await
        .expect("again");
    let fees = costs(&env).await;
    assert_eq!(fees.len(), 2, "{fees:?}");
    let sea = fees.iter().find(|f| f.partner == "HANG-TAU").unwrap();
    assert_eq!(
        (sea.currency.as_str(), sea.original, sea.amount),
        ("EUR", Some(20_000), 5_400_000)
    );
    assert_eq!(sea.origin_no, v.voucher_no);
    let n = env.nets().await;
    assert_eq!(net(&n, "156"), 33_770_000);
    assert_eq!(net(&n, "331"), -30_700_000);
    assert_eq!(net(&n, "3333"), -3_070_000);
    assert_eq!(net(&n, "33312"), -3_377_000);
    assert_eq!(net(&n, "1331"), 3_377_000);
    assert_eq!(closing(&env, "H1").await, 20_262_000);
    assert_eq!(closing(&env, "H2").await, 13_508_000);
    let book = vab_reports::vat::invoice_list(
        &env.db,
        "input",
        date!(2026 - 04 - 01),
        date!(2026 - 04 - 30),
    )
    .await
    .unwrap();
    assert_eq!(
        (book.total_base, book.total_vat, book.difference),
        (33_770_000, 3_377_000, 0)
    );
    recon_ok(&env).await;
    let e = env
        .db
        .purchase()
        .cancel_purchase_cost(a, sea.voucher_id.parse().unwrap(), &why())
        .await
        .expect_err("linked");
    assert_eq!(e.code, "linked_to_purchase");
    assert!(e.message_vi.contains(&v.voucher_no), "{}", e.message_vi);
    let mut edit = env.db.trade().trade_input(a, id).await.unwrap();
    assert_eq!(
        serde_json::to_value(&edit.pre_costs).unwrap(),
        serde_json::to_value(&import().pre_costs).unwrap()
    );
    edit.pre_costs.truncate(1);
    edit.pre_costs[0].original = Some(10_000);
    env.db
        .trade()
        .update_trade(a, id, &edit)
        .await
        .expect("edit");
    let fees = costs(&env).await;
    assert_eq!(fees.len(), 1);
    assert_eq!(fees[0].amount, 2_700_000);
    let n = env.nets().await;
    assert_eq!(net(&n, "156"), 25_000_000 + 2_700_000 + 3_070_000);
    assert_eq!(net(&n, "331"), -27_700_000);
    assert_eq!(net(&n, "1331"), 3_077_000);
    recon_ok(&env).await;
    env.db
        .trade()
        .cancel_trade(a, id, &why())
        .await
        .expect("cancel");
    assert!(costs(&env).await.is_empty());
    let n = env.nets().await;
    for acct in ["156", "331", "3333", "33312", "1331"] {
        assert_eq!(net(&n, acct), 0, "{acct}");
    }
    recon_ok(&env).await;
    env.verify_clean().await;
}

#[tokio::test]
async fn a_pre_customs_fee_needs_a_vendor_an_amount_and_a_stock_line() {
    let env = env().await;
    let a = &env.admin;
    setup(&env).await;
    let t = env.db.trade();
    let mut d = import();
    d.pre_costs[0].partner = String::new();
    let e = t.post_purchase(a, &d, None).await.expect_err("no vendor");
    assert!(e.message_vi.contains("nhà cung cấp"), "{}", e.message_vi);
    let mut d = import();
    d.pre_costs[0].original = None;
    let e = t.post_purchase(a, &d, None).await.expect_err("no amount");
    assert!(
        e.message_vi.contains("Phí trước thông quan 1"),
        "{}",
        e.message_vi
    );
    let mut d = import();
    d.lines = vec![TradeLine {
        item: None,
        warehouse: None,
        qty: None,
        account: Some("642".into()),
        ..goods("", "", 60_000, 15_000_000)
    }];
    let e = t
        .post_purchase(a, &d, None)
        .await
        .expect_err("no stock line");
    assert!(e.message_vi.contains("dòng nhập kho"), "{}", e.message_vi);
    assert!(costs(&env).await.is_empty());
    assert_eq!(net(&env.nets().await, "331"), 0);
    env.verify_clean().await;
}

#[tokio::test]
async fn a_later_purchase_cost_can_be_in_foreign_currency() {
    let env = env().await;
    let a = &env.admin;
    setup(&env).await;
    let mut d = import();
    d.pre_costs.clear();
    let v = env
        .db
        .trade()
        .post_purchase(a, &d, None)
        .await
        .expect("import");
    let mut c = PurchaseCostInput {
        date: date!(2026 - 04 - 20),
        partner: "HANG-TAU".into(),
        description: "Phụ phí cước".into(),
        amount: 0,
        invoice: None,
        vat_code: None,
        vat_amount: None,
        non_deductible: None,
        vat_reason: None,
        settlement: "credit".into(),
        settlement_account: None,
        allocate: "value".into(),
        targets: vec![PurchaseCostTarget {
            voucher_id: v.voucher_id.clone(),
            amount: None,
        }],
        memo: String::new(),
        currency: Some("USD".into()),
        exchange_rate: Some("25200".into()),
        rate_reason: "Tỷ giá ngày nhận nợ".into(),
        original: Some(10_000),
    };
    let p = env
        .db
        .purchase()
        .preview_purchase_cost(a, &c)
        .await
        .expect("preview");
    assert_eq!((p.amount, p.currency.as_str()), (2_520_000, "USD"));
    let r = env
        .db
        .purchase()
        .post_purchase_cost(a, &c, None)
        .await
        .expect("cost");
    assert_eq!(
        (r.amount, r.original, r.origin_no.as_str()),
        (2_520_000, Some(10_000), "")
    );
    assert_eq!(
        closing(&env, "H1").await,
        15_000_000 + 1_842_000 + 1_512_000
    );
    recon_ok(&env).await;
    c.invoice = Some(inv("0000088", date!(2026 - 04 - 20)));
    c.vat_code = Some("10".into());
    let e = env
        .db
        .purchase()
        .post_purchase_cost(a, &c, None)
        .await
        .expect_err("vat");
    assert!(e.message_vi.contains("ngoại tệ"), "{}", e.message_vi);
    env.db
        .purchase()
        .cancel_purchase_cost(a, r.voucher_id.parse().unwrap(), &why())
        .await
        .expect("cancel");
    assert_eq!(closing(&env, "H1").await, 16_842_000);
    env.verify_clean().await;
}

fn receive(d: time::Date, number: &str, src: &[&TradeView], code: &str) -> InvoiceReceiptInput {
    InvoiceReceiptInput {
        date: d,
        partner: "NCC-US".into(),
        invoice: inv(number, d),
        sources: src.iter().map(|v| v.voucher_id.clone()).collect(),
        lines: src
            .iter()
            .map(|v| InvoiceReceiptLineInput {
                voucher_id: v.voucher_id.clone(),
                line_no: 1,
                vat_code: code.into(),
                vat_amount: None,
                non_deductible: None,
            })
            .collect(),
        vat_reason: None,
        settlement: "credit".into(),
        settlement_account: None,
        memo: String::new(),
        exchange_rate: None,
    }
}

#[tokio::test]
async fn a_late_invoice_is_received_for_foreign_currency_purchases() {
    let env = env().await;
    let a = &env.admin;
    setup(&env).await;
    let buy = async |d: TradeInput| {
        env.db
            .trade()
            .post_purchase(&env.admin, &d, None)
            .await
            .expect("purchase")
    };
    let p1 = buy(usd(
        "NCC-US",
        date!(2026 - 04 - 05),
        "25000",
        vec![goods("H1", "10", 100_000, 25_000_000)],
    ))
    .await;
    let p2 = buy(usd(
        "NCC-US",
        date!(2026 - 04 - 08),
        "25200",
        vec![goods("H1", "5", 50_000, 12_600_000)],
    ))
    .await;
    let cands = env
        .db
        .purchase()
        .invoice_receipt_candidates(
            a,
            Some("NCC-US"),
            date!(2026 - 04 - 01),
            date!(2026 - 04 - 30),
        )
        .await
        .unwrap();
    assert_eq!(cands.len(), 2);
    assert_eq!(
        (cands[0].currency.as_str(), cands[0].exchange_rate.as_str()),
        ("USD", "25000")
    );
    assert_eq!(cands[0].lines[0].original, Some(100_000));
    let pu = env.db.purchase();
    let r = pu
        .post_invoice_receipt(
            a,
            &receive(date!(2026 - 04 - 15), "0000201", &[&p1], "10"),
            None,
        )
        .await
        .expect("one source");
    assert_eq!(
        (r.net_amount, r.vat_amount, r.vat_original),
        (25_000_000, 2_500_000, Some(10_000))
    );
    assert_eq!(
        (r.currency.as_str(), r.exchange_rate.as_str()),
        ("USD", "25000")
    );
    let rid: VoucherId = r.voucher_id.parse().unwrap();
    pu.cancel_invoice_receipt(a, rid, &why())
        .await
        .expect("cancel");
    let mut both = receive(date!(2026 - 04 - 20), "0000202", &[&p1, &p2], "10");
    let e = pu
        .post_invoice_receipt(a, &both, None)
        .await
        .expect_err("rate");
    assert!(e.message_vi.contains("tỷ giá"), "{}", e.message_vi);
    both.exchange_rate = Some("25100".into());
    let r = pu
        .post_invoice_receipt(a, &both, None)
        .await
        .expect("two sources");
    assert_eq!(
        (r.net_amount, r.vat_amount, r.vat_original),
        (37_650_000, 3_765_000, Some(15_000))
    );
    let n = env.nets().await;
    assert_eq!(
        net(&n, "156"),
        37_600_000,
        "giá nhập kho giữ theo tỷ giá ngày nhận hàng"
    );
    assert_eq!(net(&n, "1331"), 3_765_000);
    assert_eq!(net(&n, "331"), -41_365_000);
    let book = vab_reports::vat::invoice_list(
        &env.db,
        "input",
        date!(2026 - 04 - 01),
        date!(2026 - 04 - 30),
    )
    .await
    .unwrap();
    assert_eq!(book.rows.len(), 1);
    assert_eq!(
        (book.rows[0].base, book.rows[0].vat, book.difference),
        (37_650_000, 3_765_000, 0)
    );
    let mut vnd = usd(
        "NCC-US",
        date!(2026 - 04 - 22),
        "",
        vec![TradeLine {
            original: None,
            ..goods("H2", "1", 0, 1_000_000)
        }],
    );
    vnd.currency = None;
    vnd.exchange_rate = None;
    vnd.rate_reason = String::new();
    let p3 = buy(vnd).await;
    let p4 = buy(usd(
        "NCC-US",
        date!(2026 - 04 - 22),
        "25000",
        vec![goods("H2", "1", 1_000, 250_000)],
    ))
    .await;
    let e = pu
        .post_invoice_receipt(
            a,
            &receive(date!(2026 - 04 - 25), "0000203", &[&p3, &p4], "10"),
            None,
        )
        .await
        .expect_err("mixed");
    assert!(e.message_vi.contains("cùng loại tiền"), "{}", e.message_vi);
    recon_ok(&env).await;
    env.verify_clean().await;
}
