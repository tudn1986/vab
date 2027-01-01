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

fn goods(item: &str, qty: &str, amount: i64, vat: Option<&str>) -> TradeLine {
    TradeLine {
        item: Some(item.into()),
        warehouse: Some("K1".into()),
        qty: Some(qty.into()),
        amount,
        vat_code: vat.map(str::to_owned),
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

fn cancel() -> StockCancelInput {
    StockCancelInput {
        reason: "Lập sai".into(),
        date: None,
    }
}

async fn setup(env: &TestEnv) {
    let a = &env.admin;
    for (code, name) in [("K1", "Kho chính"), ("KDD", "Hàng đi đường")] {
        env.db
            .stock()
            .add_warehouse(
                a,
                &NewWarehouseInput {
                    code: code.into(),
                    name: name.into(),
                },
            )
            .await
            .unwrap();
    }
    for code in ["H1", "H2", "THEP"] {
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
    for p in ["NCC1", "NCC2", "NX"] {
        env.object(p, "supplier").await;
    }
    env.object("KH1", "customer").await;
}

fn net(n: &std::collections::HashMap<String, i64>, a: &str) -> i64 {
    n.get(a).copied().unwrap_or(0)
}

async fn recon_ok(env: &TestEnv, as_of: time::Date) {
    let rows = env
        .db
        .stock()
        .stock_reconciliation(&env.admin, as_of)
        .await
        .unwrap();
    for r in rows {
        assert_eq!(
            r.difference, 0,
            "TK {} lệch: sổ cái {}, sổ kho {}",
            r.account, r.ledger, r.sub_ledger
        );
    }
}

async fn closing(env: &TestEnv, item: &str, wh: &str, to: time::Date) -> (String, i64) {
    let rows = env
        .db
        .stock()
        .stock_summary(&env.admin, date!(2026 - 01 - 01), to, Some(item), Some(wh))
        .await
        .unwrap();
    let r = rows.iter().find(|r| r.account == "156").expect("156 row");
    (r.closing_qty.clone(), r.closing_amount)
}

async fn buy(env: &TestEnv, i: TradeInput) -> TradeView {
    env.db
        .trade()
        .post_purchase(&env.admin, &i, None)
        .await
        .expect("purchase")
}

fn rline(v: &TradeView, line_no: i64, code: &str) -> InvoiceReceiptLineInput {
    InvoiceReceiptLineInput {
        voucher_id: v.voucher_id.clone(),
        line_no,
        vat_code: code.into(),
        vat_amount: None,
        non_deductible: None,
    }
}

fn receipt(
    d: time::Date,
    number: &str,
    sources: &[&TradeView],
    lines: Vec<InvoiceReceiptLineInput>,
) -> InvoiceReceiptInput {
    InvoiceReceiptInput {
        exchange_rate: None,
        date: d,
        partner: "NCC1".into(),
        invoice: inv(number, d),
        sources: sources.iter().map(|v| v.voucher_id.clone()).collect(),
        lines,
        vat_reason: None,
        settlement: "credit".into(),
        settlement_account: None,
        memo: String::new(),
    }
}

async fn input_list(
    env: &TestEnv,
    from: time::Date,
    to: time::Date,
) -> vab_reports::vat::InvoiceList {
    vab_reports::vat::invoice_list(&env.db, "input", from, to)
        .await
        .unwrap()
}

#[tokio::test]
async fn mua01_one_invoice_for_two_deliveries_goes_to_the_input_list_of_its_own_month() {
    let env = env().await;
    let a = &env.admin;
    setup(&env).await;
    let p1 = buy(
        &env,
        doc(
            "NCC1",
            date!(2026 - 03 - 05),
            None,
            vec![goods("H1", "10", 10_000_000, None)],
        ),
    )
    .await;
    let p2 = buy(
        &env,
        doc(
            "NCC1",
            date!(2026 - 03 - 08),
            None,
            vec![goods("H1", "5", 5_000_000, None)],
        ),
    )
    .await;
    let p3 = buy(
        &env,
        doc(
            "NCC1",
            date!(2026 - 03 - 09),
            None,
            vec![goods("H2", "1", 1_000_000, None)],
        ),
    )
    .await;
    let n0 = env.nets().await;
    assert_eq!(net(&n0, "156"), 16_000_000);
    assert_eq!(net(&n0, "331"), -16_000_000);
    env.db
        .einv_upsert_many(&[EinvUpsert {
            direction: "purchase".into(),
            source: "xml".into(),
            portal: "standard".into(),
            seller_tax_code: "0309876543".into(),
            form_no: "1".into(),
            series: "C26TAA".into(),
            number: "0000123".into(),
            issue_date: "2026-04-12".into(),
            party_name: "Đối tượng NCC1".into(),
            party_tax_code: "0309876543".into(),
            net: Some(15_000_000),
            vat: Some(1_500_000),
            gross: Some(16_500_000),
            ..Default::default()
        }])
        .await
        .unwrap();
    let cands = env
        .db
        .purchase()
        .invoice_receipt_candidates(
            a,
            Some("NCC1"),
            date!(2026 - 03 - 01),
            date!(2026 - 03 - 31),
        )
        .await
        .unwrap();
    assert_eq!(cands.len(), 3);
    assert_eq!(cands[0].lines[0].amount, 10_000_000);
    let d = date!(2026 - 04 - 12);
    let r = env
        .db
        .purchase()
        .post_invoice_receipt(
            a,
            &receipt(
                d,
                "0000123",
                &[&p1, &p2],
                vec![rline(&p1, 1, "10"), rline(&p2, 1, "10")],
            ),
            None,
        )
        .await
        .expect("receipt");
    assert_eq!(
        (r.net_amount, r.vat_amount, r.gross_amount),
        (15_000_000, 1_500_000, 16_500_000)
    );
    assert_eq!(r.source_nos.len(), 2);
    let n1 = env.nets().await;
    assert_eq!(
        net(&n1, "156"),
        16_000_000,
        "tiền hàng không ghi sổ cái lần hai"
    );
    assert_eq!(net(&n1, "1331"), 1_500_000);
    assert_eq!(net(&n1, "331"), -17_500_000);
    let apr = input_list(&env, date!(2026 - 04 - 01), date!(2026 - 04 - 30)).await;
    let rows: Vec<_> = apr.rows.iter().filter(|x| x.number == "0000123").collect();
    assert_eq!(rows.len(), 1, "{:?}", apr.rows);
    assert_eq!((rows[0].base, rows[0].vat), (15_000_000, 1_500_000));
    assert_eq!(rows[0].invoice_date, "2026-04-12");
    assert_eq!(apr.difference, 0);
    let mar = input_list(&env, date!(2026 - 03 - 01), date!(2026 - 03 - 31)).await;
    assert!(mar.rows.is_empty());
    let s = vab_reports::vat::summary(&env.db, date!(2026 - 04 - 01), date!(2026 - 04 - 30))
        .await
        .unwrap();
    assert_eq!((s.input_base, s.input_vat), (15_000_000, 1_500_000));
    let t1 = env
        .db
        .trade()
        .get_trade(a, p1.voucher_id.parse::<VoucherId>().unwrap())
        .await
        .unwrap();
    assert!(
        t1.invoice_late && t1.invoice_no.contains("0000123"),
        "{t1:?}"
    );
    assert_eq!(t1.invoice_receipt_no, r.voucher_no);
    let inbox = env
        .db
        .einv_list(
            "purchase",
            date!(2026 - 04 - 01),
            date!(2026 - 04 - 30),
            None,
        )
        .await
        .unwrap();
    assert_eq!(inbox[0].voucher_no, r.voucher_no);
    let p1id = p1.voucher_id.parse::<VoucherId>().unwrap();
    let e = env
        .db
        .trade()
        .cancel_trade(a, p1id, &cancel())
        .await
        .expect_err("blocked");
    assert_eq!(e.code, "invoice_received");
    assert!(e.message_vi.contains(&r.voucher_no), "{}", e.message_vi);
    let e = env
        .db
        .trade()
        .update_trade(
            a,
            p1id,
            &doc(
                "NCC1",
                date!(2026 - 03 - 05),
                None,
                vec![goods("H1", "10", 9_000_000, None)],
            ),
        )
        .await
        .expect_err("edit blocked");
    assert_eq!(e.code, "invoice_received");
    let mut dup = receipt(d, "123", &[&p3], vec![rline(&p3, 1, "10")]);
    dup.invoice.number = "0000123".into();
    let e = env
        .db
        .purchase()
        .post_invoice_receipt(a, &dup, None)
        .await
        .expect_err("dup");
    assert_eq!(e.code, "invoice_duplicate");
    let e = env
        .db
        .purchase()
        .post_invoice_receipt(
            a,
            &receipt(d, "0000777", &[&p1], vec![rline(&p1, 1, "10")]),
            None,
        )
        .await
        .expect_err("received");
    assert_eq!(e.code, "invoice_received");
    let e = env
        .db
        .purchase()
        .post_invoice_receipt(
            a,
            &receipt(
                date!(2026 - 03 - 08),
                "0000555",
                &[&p3],
                vec![rline(&p3, 1, "10")],
            ),
            None,
        )
        .await
        .expect_err("too early");
    assert_eq!(e.code, "invalid_input");
    assert!(
        e.message_vi.contains("trước ngày chứng từ gốc"),
        "{}",
        e.message_vi
    );
    let e = env
        .db
        .purchase()
        .post_invoice_receipt(a, &receipt(d, "0000556", &[&p3], vec![]), None)
        .await
        .expect_err("line missing");
    assert_eq!(e.code, "invalid_input");
    let rid = r.voucher_id.parse::<VoucherId>().unwrap();
    env.db
        .purchase()
        .cancel_invoice_receipt(a, rid, &cancel())
        .await
        .expect("cancel receipt");
    let apr = input_list(&env, date!(2026 - 04 - 01), date!(2026 - 04 - 30)).await;
    assert!(apr.rows.iter().all(|x| x.number != "0000123"));
    assert_eq!(apr.difference, 0);
    assert_eq!(net(&env.nets().await, "1331"), 0);
    let cands = env
        .db
        .purchase()
        .invoice_receipt_candidates(
            a,
            Some("NCC1"),
            date!(2026 - 03 - 01),
            date!(2026 - 03 - 31),
        )
        .await
        .unwrap();
    assert_eq!(cands.len(), 3);
    assert!(
        !env.db
            .purchase()
            .get_invoice_receipt(a, rid)
            .await
            .unwrap()
            .active
    );
    let t1 = env.db.trade().get_trade(a, p1id).await.unwrap();
    assert!(!t1.invoice_late && t1.invoice_no.is_empty());
    env.db
        .purchase()
        .post_invoice_receipt(
            a,
            &receipt(
                d,
                "0000123",
                &[&p1, &p2],
                vec![rline(&p1, 1, "10"), rline(&p2, 1, "10")],
            ),
            None,
        )
        .await
        .expect("again");
    recon_ok(&env, date!(2026 - 12 - 31)).await;
    env.verify_clean().await;
}

#[tokio::test]
async fn mua01_non_deductible_vat_on_a_stock_line_raises_the_stock_value() {
    let env = env().await;
    let a = &env.admin;
    setup(&env).await;
    let p = buy(
        &env,
        doc(
            "NCC1",
            date!(2026 - 03 - 05),
            None,
            vec![goods("H1", "10", 10_000_000, None)],
        ),
    )
    .await;
    let mut l = rline(&p, 1, "10");
    l.non_deductible = Some(true);
    let r = env
        .db
        .purchase()
        .post_invoice_receipt(
            a,
            &receipt(date!(2026 - 03 - 20), "0000900", &[&p], vec![l]),
            None,
        )
        .await
        .expect("receipt");
    assert_eq!(r.vat_amount, 1_000_000);
    let n = env.nets().await;
    assert_eq!(net(&n, "156"), 11_000_000);
    assert_eq!(net(&n, "1331"), 0);
    assert_eq!(
        closing(&env, "H1", "K1", date!(2026 - 03 - 31)).await,
        ("10".into(), 11_000_000)
    );
    assert!(
        input_list(&env, date!(2026 - 03 - 01), date!(2026 - 03 - 31))
            .await
            .rows
            .is_empty()
    );
    recon_ok(&env, date!(2026 - 03 - 31)).await;
    env.db
        .purchase()
        .cancel_invoice_receipt(a, r.voucher_id.parse::<VoucherId>().unwrap(), &cancel())
        .await
        .expect("cancel");
    assert_eq!(
        closing(&env, "H1", "K1", date!(2026 - 03 - 31)).await,
        ("10".into(), 10_000_000)
    );
    recon_ok(&env, date!(2026 - 03 - 31)).await;
    env.verify_clean().await;
}

#[tokio::test]
async fn mua02_goods_in_transit_arrive_in_two_lots_and_both_ledgers_agree() {
    let env = env().await;
    let a = &env.admin;
    setup(&env).await;
    let mut l = goods("THEP", "200", 200_000_001, Some("10"));
    l.mode = Some("transit".into());
    l.warehouse = Some("KDD".into());
    let p = buy(
        &env,
        doc(
            "NCC2",
            date!(2026 - 03 - 28),
            Some(inv("0000400", date!(2026 - 03 - 28))),
            vec![l],
        ),
    )
    .await;
    let n = env.nets().await;
    assert_eq!(
        (net(&n, "151"), net(&n, "156"), net(&n, "1331")),
        (200_000_001, 0, 20_000_000)
    );
    let open = env
        .db
        .purchase()
        .transit_open(a, date!(2026 - 03 - 31), None)
        .await
        .unwrap();
    assert_eq!(open.len(), 1);
    assert_eq!(
        (open[0].remaining_qty.as_str(), open[0].remaining_value),
        ("200", 200_000_001)
    );
    assert_eq!(open[0].voucher_no, p.voucher_no);
    let mv = open[0].move_id;
    let arrive = |d: time::Date, qty: &str| TransitArrivalInput {
        date: d,
        memo: String::new(),
        lines: vec![TransitArrivalLineInput {
            receipt_move_id: mv,
            qty: qty.into(),
            warehouse: "K1".into(),
            inventory_account: None,
        }],
    };
    let a1 = env
        .db
        .purchase()
        .post_transit_arrival(a, &arrive(date!(2026 - 04 - 03), "150"), None)
        .await
        .expect("arrival 1");
    assert_eq!(a1.amount, 150_000_001);
    let n = env.nets().await;
    assert_eq!((net(&n, "151"), net(&n, "156")), (50_000_000, 150_000_001));
    let e = env
        .db
        .purchase()
        .post_transit_arrival(a, &arrive(date!(2026 - 04 - 05), "60"), None)
        .await
        .expect_err("too many");
    assert_eq!(e.code, "insufficient_stock");
    let a2 = env
        .db
        .purchase()
        .post_transit_arrival(a, &arrive(date!(2026 - 04 - 06), "50"), None)
        .await
        .expect("arrival 2");
    assert_eq!(a2.amount, 50_000_000);
    let n = env.nets().await;
    assert_eq!((net(&n, "151"), net(&n, "156")), (0, 200_000_001));
    assert_eq!(
        closing(&env, "THEP", "K1", date!(2026 - 04 - 30)).await,
        ("200".into(), 200_000_001)
    );
    let kdd = env
        .db
        .stock()
        .stock_summary(
            a,
            date!(2026 - 01 - 01),
            date!(2026 - 04 - 30),
            Some("THEP"),
            Some("KDD"),
        )
        .await
        .unwrap();
    assert!(
        kdd.iter()
            .all(|r| r.closing_amount == 0 && r.closing_qty == "0"),
        "{kdd:?}"
    );
    recon_ok(&env, date!(2026 - 04 - 03)).await;
    recon_ok(&env, date!(2026 - 04 - 30)).await;
    assert!(
        env.db
            .purchase()
            .transit_open(a, date!(2026 - 04 - 30), None)
            .await
            .unwrap()
            .is_empty()
    );
    let rep = env
        .db
        .purchase()
        .report_transit(a, date!(2026 - 03 - 31), Some("NCC2"))
        .await
        .unwrap();
    assert_eq!(rep.len(), 1);
    let pid = p.voucher_id.parse::<VoucherId>().unwrap();
    let e = env
        .db
        .trade()
        .cancel_trade(a, pid, &cancel())
        .await
        .expect_err("arrived");
    assert_eq!(e.code, "has_dependents");
    let a1id = a1.voucher_id.parse::<VoucherId>().unwrap();
    let e = env
        .db
        .purchase()
        .cancel_transit_arrival(a, a1id, &cancel())
        .await
        .expect_err("not latest");
    assert_eq!(e.code, "not_latest_arrival");
    env.db
        .purchase()
        .cancel_transit_arrival(a, a2.voucher_id.parse::<VoucherId>().unwrap(), &cancel())
        .await
        .expect("cancel arrival 2");
    let open = env
        .db
        .purchase()
        .transit_open(a, date!(2026 - 04 - 30), None)
        .await
        .unwrap();
    assert_eq!(
        (open[0].remaining_qty.as_str(), open[0].remaining_value),
        ("50", 50_000_000)
    );
    let n = env.nets().await;
    assert_eq!((net(&n, "151"), net(&n, "156")), (50_000_000, 150_000_001));
    recon_ok(&env, date!(2026 - 04 - 30)).await;
    env.db
        .trade()
        .post_sale(
            a,
            &doc(
                "KH1",
                date!(2026 - 04 - 20),
                None,
                vec![TradeLine {
                    account: Some("511".into()),
                    ..goods("THEP", "15", 30_000_000, None)
                }],
            ),
            None,
        )
        .await
        .expect("sale");
    let run = env
        .db
        .stock()
        .stock_costing_post(a, date!(2026 - 04 - 30))
        .await
        .expect("costing");
    assert_eq!(run.total_cost, 15_000_000);
    recon_ok(&env, date!(2026 - 04 - 30)).await;
    env.db
        .stock()
        .add_stock_item(
            a,
            &NewStockItemInput {
                code: "DD".into(),
                name: "Hàng đích danh".into(),
                unit: "cái".into(),
                method: "specific".into(),
                inventory_account: "156".into(),
                cogs_account: "632".into(),
            },
        )
        .await
        .unwrap();
    let mut l = goods("DD", "1", 1_000, None);
    l.mode = Some("transit".into());
    let e = env
        .db
        .trade()
        .post_purchase(a, &doc("NCC2", date!(2026 - 04 - 01), None, vec![l]), None)
        .await
        .expect_err("specific");
    assert_eq!(e.code, "transit_unsupported");
    env.verify_clean().await;
}

fn cost_input(allocate: &str, targets: Vec<PurchaseCostTarget>) -> PurchaseCostInput {
    PurchaseCostInput {
        currency: None,
        exchange_rate: None,
        rate_reason: String::new(),
        original: None,
        date: date!(2026 - 03 - 15),
        partner: "NX".into(),
        description: "Cước vận chuyển".into(),
        amount: 6_000_000,
        invoice: Some(inv("0000999", date!(2026 - 03 - 15))),
        vat_code: Some("10".into()),
        vat_amount: None,
        non_deductible: None,
        vat_reason: None,
        settlement: "credit".into(),
        settlement_account: None,
        allocate: allocate.into(),
        targets,
        memo: String::new(),
    }
}

fn target(v: &TradeView, amount: Option<i64>) -> PurchaseCostTarget {
    PurchaseCostTarget {
        voucher_id: v.voucher_id.clone(),
        amount,
    }
}

#[tokio::test]
async fn mua03_a_later_freight_invoice_is_shared_over_two_purchases() {
    let env = env().await;
    let a = &env.admin;
    setup(&env).await;
    let pa = buy(
        &env,
        doc(
            "NCC1",
            date!(2026 - 03 - 10),
            Some(inv("0000201", date!(2026 - 03 - 10))),
            vec![
                goods("H1", "10", 10_000_000, Some("10")),
                goods("H2", "20", 4_000_000, Some("10")),
            ],
        ),
    )
    .await;
    let pb = buy(
        &env,
        doc(
            "NCC2",
            date!(2026 - 03 - 10),
            Some(inv("0000301", date!(2026 - 03 - 10))),
            vec![goods("H1", "30", 6_000_000, Some("10"))],
        ),
    )
    .await;
    let n0 = env.nets().await;
    let pv = env
        .db
        .purchase()
        .preview_purchase_cost(
            a,
            &cost_input("value", vec![target(&pa, None), target(&pb, None)]),
        )
        .await
        .expect("preview");
    let amounts: Vec<i64> = pv.allocations.iter().map(|x| x.amount).collect();
    assert_eq!(amounts, vec![3_000_000, 1_200_000, 1_800_000]);
    assert_eq!(pv.allocated, 6_000_000);
    let pq = env
        .db
        .purchase()
        .preview_purchase_cost(
            a,
            &cost_input("qty", vec![target(&pa, None), target(&pb, None)]),
        )
        .await
        .expect("preview qty");
    let amounts: Vec<i64> = pq.allocations.iter().map(|x| x.amount).collect();
    assert_eq!(amounts, vec![1_000_000, 2_000_000, 3_000_000]);
    let pm = env
        .db
        .purchase()
        .preview_purchase_cost(
            a,
            &cost_input(
                "manual",
                vec![target(&pa, Some(2_000_000)), target(&pb, Some(4_000_000))],
            ),
        )
        .await
        .expect("manual");
    let amounts: Vec<i64> = pm.allocations.iter().map(|x| x.amount).collect();
    assert_eq!(amounts, vec![1_428_571, 571_429, 4_000_000]);
    let e = env
        .db
        .purchase()
        .preview_purchase_cost(
            a,
            &cost_input(
                "manual",
                vec![target(&pa, Some(2_000_000)), target(&pb, Some(3_000_000))],
            ),
        )
        .await
        .expect_err("sum");
    assert_eq!(e.code, "invalid_input");
    let c = env
        .db
        .purchase()
        .post_purchase_cost(
            a,
            &cost_input("value", vec![target(&pa, None), target(&pb, None)]),
            None,
        )
        .await
        .expect("cost");
    assert_eq!((c.allocated, c.vat_amount), (6_000_000, 600_000));
    let n1 = env.nets().await;
    assert_eq!(net(&n1, "156") - net(&n0, "156"), 6_000_000);
    assert_eq!(net(&n1, "1331") - net(&n0, "1331"), 600_000);
    assert_eq!(net(&n1, "331") - net(&n0, "331"), -6_600_000);
    let list = input_list(&env, date!(2026 - 03 - 01), date!(2026 - 03 - 31)).await;
    let row = list
        .rows
        .iter()
        .find(|x| x.number == "0000999")
        .expect("freight invoice");
    assert_eq!((row.base, row.vat), (6_000_000, 600_000));
    assert_eq!(list.difference, 0);
    recon_ok(&env, date!(2026 - 03 - 31)).await;
    let ta = env
        .db
        .trade()
        .get_trade(a, pa.voucher_id.parse::<VoucherId>().unwrap())
        .await
        .unwrap();
    assert_eq!(
        ta.allocated_costs.iter().map(|x| x.amount).sum::<i64>(),
        4_200_000
    );
    env.db
        .trade()
        .post_sale(
            a,
            &doc(
                "KH1",
                date!(2026 - 03 - 20),
                None,
                vec![TradeLine {
                    account: Some("511".into()),
                    ..goods("H1", "5", 5_000_000, None)
                }],
            ),
            None,
        )
        .await
        .expect("sale");
    let run = env
        .db
        .stock()
        .stock_costing_preview(a, date!(2026 - 03 - 31))
        .await
        .unwrap();
    assert_eq!(run.total_cost, 2_600_000);
    let rec = env
        .db
        .purchase()
        .report_purchase_cost_recon(a, date!(2026 - 03 - 01), date!(2026 - 03 - 31))
        .await
        .unwrap();
    let cr = rec.iter().find(|x| x.kind == "cost").unwrap();
    assert_eq!(
        (cr.amount, cr.allocated, cr.difference),
        (6_000_000, 6_000_000, 0)
    );
    assert_eq!(
        rec.iter()
            .filter(|x| x.kind == "purchase")
            .map(|x| x.allocated)
            .sum::<i64>(),
        6_000_000
    );
    let e = env
        .db
        .trade()
        .cancel_trade(a, pa.voucher_id.parse::<VoucherId>().unwrap(), &cancel())
        .await
        .expect_err("target");
    assert_eq!(e.code, "has_dependents");
    assert!(e.message_vi.contains(&c.voucher_no), "{}", e.message_vi);
    env.db
        .purchase()
        .cancel_purchase_cost(a, c.voucher_id.parse::<VoucherId>().unwrap(), &cancel())
        .await
        .expect("cancel cost");
    let n2 = env.nets().await;
    assert_eq!(net(&n2, "156") - net(&n0, "156"), 0);
    assert_eq!(net(&n2, "1331") - net(&n0, "1331"), 0);
    let run = env
        .db
        .stock()
        .stock_costing_preview(a, date!(2026 - 03 - 31))
        .await
        .unwrap();
    assert_eq!(run.total_cost, 2_000_000);
    assert!(
        input_list(&env, date!(2026 - 03 - 01), date!(2026 - 03 - 31))
            .await
            .rows
            .iter()
            .all(|x| x.number != "0000999")
    );
    recon_ok(&env, date!(2026 - 03 - 31)).await;
    let svc = buy(
        &env,
        doc(
            "NCC1",
            date!(2026 - 03 - 11),
            None,
            vec![TradeLine {
                description: "Dịch vụ".into(),
                amount: 100_000,
                account: Some("6428".into()),
                ..Default::default()
            }],
        ),
    )
    .await;
    let e = env
        .db
        .purchase()
        .preview_purchase_cost(a, &cost_input("value", vec![target(&svc, None)]))
        .await
        .expect_err("no stock");
    assert_eq!(e.code, "invalid_input");
    env.verify_clean().await;
}

#[tokio::test]
async fn mua03_cost_after_the_goods_left_is_refused() {
    let env = env().await;
    let a = &env.admin;
    setup(&env).await;
    let p = buy(
        &env,
        doc(
            "NCC1",
            date!(2026 - 03 - 01),
            None,
            vec![goods("H1", "2", 2_000_000, None)],
        ),
    )
    .await;
    env.db
        .trade()
        .post_sale(
            a,
            &doc(
                "KH1",
                date!(2026 - 03 - 02),
                None,
                vec![TradeLine {
                    account: Some("511".into()),
                    ..goods("H1", "2", 3_000_000, None)
                }],
            ),
            None,
        )
        .await
        .expect("sale");
    let mut i = cost_input("value", vec![target(&p, None)]);
    i.invoice = None;
    i.vat_code = None;
    let e = env
        .db
        .purchase()
        .post_purchase_cost(a, &i, None)
        .await
        .expect_err("empty");
    assert_eq!(e.code, "stock_empty");
}

#[tokio::test]
async fn mua04_a_purchase_discount_on_an_item_lowers_the_stock_value() {
    let env = env().await;
    let a = &env.admin;
    setup(&env).await;
    buy(
        &env,
        doc(
            "NCC1",
            date!(2026 - 03 - 01),
            Some(inv("0000501", date!(2026 - 03 - 01))),
            vec![goods("H1", "10", 10_000_000, Some("10"))],
        ),
    )
    .await;
    let adj = |item: Option<&str>, account: Option<&str>| AdjustInput {
        original_invoice: Some(inv("0000501", date!(2026 - 03 - 01))),
        ..AdjustInput::new(
            date!(2026 - 03 - 15),
            "purchase_discount".into(),
            "NCC1".into(),
            vec![AdjustLine {
                vat_amount: None,
                original: None,
                lots: Vec::new(),
                stock_account: None,
                cogs_account: None,
                vat_account: None,
                lot_no: String::new(),
                expiry: None,
                description: "Giảm giá".into(),
                amount: 1_000_000,
                vat_code: Some("10".into()),
                account: account.map(str::to_owned),
                item: item.map(str::to_owned),
                warehouse: item.map(|_| "K1".to_owned()),
                qty: None,
                cost: None,
            }],
        )
    };
    let e = env
        .db
        .trade_adjust()
        .post_trade_adjust(a, &adj(None, Some("156")), None)
        .await
        .expect_err("no item");
    assert_eq!(e.code, "invalid_input");
    let v = env
        .db
        .trade_adjust()
        .post_trade_adjust(a, &adj(Some("H1"), None), None)
        .await
        .expect("discount");
    let n = env.nets().await;
    assert_eq!(
        (net(&n, "156"), net(&n, "1331"), net(&n, "331")),
        (9_000_000, 900_000, -9_900_000)
    );
    assert_eq!(
        closing(&env, "H1", "K1", date!(2026 - 03 - 31)).await,
        ("10".into(), 9_000_000)
    );
    recon_ok(&env, date!(2026 - 03 - 31)).await;
    env.db
        .trade()
        .post_sale(
            a,
            &doc(
                "KH1",
                date!(2026 - 03 - 20),
                None,
                vec![TradeLine {
                    account: Some("511".into()),
                    ..goods("H1", "5", 6_000_000, None)
                }],
            ),
            None,
        )
        .await
        .expect("sale");
    assert_eq!(
        env.db
            .stock()
            .stock_costing_preview(a, date!(2026 - 03 - 31))
            .await
            .unwrap()
            .total_cost,
        4_500_000
    );
    let det = env
        .db
        .purchase()
        .report_purchase_detail(
            a,
            date!(2026 - 03 - 01),
            date!(2026 - 03 - 31),
            None,
            None,
            None,
        )
        .await
        .unwrap();
    assert!(
        det.iter()
            .any(|x| x.kind == "purchase_discount" && x.reduction == 1_000_000 && x.item == "H1"),
        "{det:?}"
    );
    env.db
        .trade_adjust()
        .cancel_trade_adjust(a, v.voucher_id.parse::<VoucherId>().unwrap(), &cancel())
        .await
        .expect("cancel");
    assert_eq!(
        closing(&env, "H1", "K1", date!(2026 - 03 - 31)).await.1,
        5_000_000
    );
    recon_ok(&env, date!(2026 - 03 - 31)).await;
    env.verify_clean().await;
}

#[tokio::test]
async fn mua05_06_07_10_document_details_dimensions_reports_and_grouped_payables() {
    let env = env().await;
    let a = &env.admin;
    setup(&env).await;
    env.object("NV1", "employee").await;
    for (kind, code) in [
        (vab_domain::DimKind::CostObject, "PX1"),
        (vab_domain::DimKind::Statistic, "TK01"),
    ] {
        env.db
            .dimensions()
            .add_dimension(
                a,
                &vab_app::dimensions::NewDimensionInput {
                    kind,
                    code: code.into(),
                    name: code.into(),
                    note: String::new(),
                },
            )
            .await
            .expect("dimension");
    }
    let mut l = goods("H1", "4", 4_000_000, Some("10"));
    l.dims.cost_object = Some("PX1".into());
    l.dims.statistic = Some("TK01".into());
    let mut d = doc(
        "NCC1",
        date!(2026 - 03 - 03),
        Some(inv("0000601", date!(2026 - 03 - 03))),
        vec![l.clone()],
    );
    d.deliverer = "Nguyễn Văn Giao".into();
    d.buyer = Some("NV1".into());
    d.attachments = "02".into();
    d.reference = "PGH 15".into();
    let v = buy(&env, d.clone()).await;
    assert_eq!(
        (
            v.deliverer.as_str(),
            v.buyer.as_str(),
            v.attachments.as_str(),
            v.reference.as_str()
        ),
        ("Nguyễn Văn Giao", "NV1", "02", "PGH 15")
    );
    let back = env
        .db
        .trade()
        .trade_input(a, v.voucher_id.parse::<VoucherId>().unwrap())
        .await
        .unwrap();
    assert_eq!(
        (
            back.buyer.as_deref(),
            back.lines[0].dims.cost_object.as_deref()
        ),
        (Some("NV1"), Some("PX1"))
    );
    let mut bad = d.clone();
    bad.buyer = Some("NCC2".into());
    assert_eq!(
        env.db
            .trade()
            .post_purchase(a, &bad, None)
            .await
            .expect_err("buyer")
            .code,
        "invalid_input"
    );
    let mut bad = d.clone();
    bad.lines[0].dims.statistic = Some("KHONG".into());
    assert_eq!(
        env.db
            .trade()
            .post_purchase(a, &bad, None)
            .await
            .expect_err("dim")
            .code,
        "invalid_dimension"
    );
    buy(
        &env,
        doc(
            "NCC2",
            date!(2026 - 03 - 04),
            Some(inv("0000602", date!(2026 - 03 - 04))),
            vec![goods("H2", "1", 500_000, Some("10"))],
        ),
    )
    .await;
    let mine = env
        .db
        .purchase()
        .list_trades_by_buyer(
            a,
            Some("purchase"),
            date!(2026 - 03 - 01),
            date!(2026 - 03 - 31),
            "NV1",
        )
        .await
        .unwrap();
    assert_eq!(mine.len(), 1);
    let det = env
        .db
        .purchase()
        .report_purchase_detail(
            a,
            date!(2026 - 03 - 01),
            date!(2026 - 03 - 31),
            None,
            None,
            Some("NV1"),
        )
        .await
        .unwrap();
    assert_eq!(det.len(), 1);
    assert_eq!(
        (
            det[0].amount,
            det[0].vat_amount,
            det[0].invoice_date.as_str()
        ),
        (4_000_000, 400_000, "2026-03-03")
    );
    let by = env
        .db
        .purchase()
        .report_purchase_by_buyer(a, date!(2026 - 03 - 01), date!(2026 - 03 - 31), None)
        .await
        .unwrap();
    let nv = by
        .iter()
        .find(|x| x.buyer == "NV1" && x.item.is_empty())
        .unwrap();
    assert_eq!(nv.net, 4_000_000);
    let pay = env
        .db
        .purchase()
        .report_payable_invoices(a, date!(2026 - 03 - 31), Some("NCC1"))
        .await
        .unwrap();
    assert_eq!(pay.iter().map(|x| x.open).sum::<i64>(), 4_400_000);
    let progress = env
        .db
        .purchase()
        .report_order_progress(a, date!(2026 - 03 - 01), date!(2026 - 03 - 31), None)
        .await
        .unwrap();
    assert!(progress.is_empty());
    let g = env
        .db
        .partner_balances_by(
            a,
            "331",
            date!(2026 - 03 - 01),
            date!(2026 - 03 - 31),
            Some("buyer"),
        )
        .await
        .unwrap();
    let r = g
        .rows
        .iter()
        .find(|x| x.group_code == "NV1")
        .expect("group");
    assert_eq!(
        (r.object_code.as_str(), r.closing_credit),
        ("NCC1", 4_400_000)
    );
    assert_eq!(g.total.closing_credit, 4_400_000 + 550_000);
    let e = env
        .db
        .partner_balances_by(
            a,
            "331",
            date!(2026 - 03 - 01),
            date!(2026 - 03 - 31),
            Some("x"),
        )
        .await
        .expect_err("bad group");
    assert_eq!(e.code, "invalid_input");
    env.verify_clean().await;
}
