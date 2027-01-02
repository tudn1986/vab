use crate::stock_docs::{line, setup, slip, why};
use time::Date;
use time::macros::date;
use vab_app::custody::*;
use vab_app::stock::*;
use vab_app::stock_doc::*;
use vab_app::trade::*;
use vab_testkit::*;

fn goods(qty: &str, amount: i64, lot: &str, expiry: Option<&str>) -> TradeLine {
    TradeLine {
        item: Some("H1".into()),
        warehouse: Some("K1".into()),
        qty: Some(qty.into()),
        amount,
        lot_no: lot.into(),
        expiry: expiry.map(str::to_owned),
        ..Default::default()
    }
}

fn doc(partner: &str, d: Date, lines: Vec<TradeLine>) -> TradeInput {
    TradeInput::new(d, partner.into(), lines)
}

async fn lots(env: &TestEnv) -> Vec<(String, String, String)> {
    env.db
        .stock_doc()
        .stock_lot_balance(&env.admin, date!(2026 - 12 - 31), None)
        .await
        .unwrap()
        .into_iter()
        .map(|x| (x.warehouse, x.lot_no, x.qty))
        .collect()
}

fn l(wh: &str, lot: &str, qty: &str) -> (String, String, String) {
    (wh.into(), lot.into(), qty.into())
}

#[tokio::test]
async fn lots_follow_purchases_sales_and_returns() {
    let env = setup().await;
    let a = &env.admin;
    env.object("NCC1", "supplier").await;
    env.object("KH1", "customer").await;
    let t = env.db.trade();
    let e = t
        .post_purchase(
            a,
            &doc(
                "NCC1",
                date!(2026 - 01 - 05),
                vec![goods("5", 500_000, "", Some("2026-06-01"))],
            ),
            None,
        )
        .await
        .unwrap_err();
    assert!(e.message_vi.contains("số lô"), "{}", e.message_vi);
    let buy = doc(
        "NCC1",
        date!(2026 - 01 - 05),
        vec![
            goods("5", 500_000, "L1", Some("2026-06-01")),
            goods("5", 600_000, "L2", Some("2026-09-01")),
        ],
    );
    let p = t.post_purchase(a, &buy, None).await.expect("purchase");
    assert_eq!(lots(&env).await, [l("K1", "L1", "5"), l("K1", "L2", "5")]);

    let e = t
        .post_sale(
            a,
            &doc(
                "KH1",
                date!(2026 - 01 - 10),
                vec![goods("6", 900_000, "L1", None)],
            ),
            None,
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "insufficient_lot");
    let s = t
        .post_sale(
            a,
            &doc(
                "KH1",
                date!(2026 - 01 - 10),
                vec![
                    goods("5", 750_000, "L1", None),
                    goods("1", 150_000, "L2", None),
                ],
            ),
            None,
        )
        .await
        .expect("sale");
    assert_eq!(lots(&env).await, [l("K1", "L2", "4")]);
    let v = env
        .db
        .stock_doc()
        .stock_doc_get(a, &format!("v{}", s.voucher_id))
        .await
        .expect("slip");
    assert_eq!(v.detail[0].lot_no, "L1");

    let mut more = slip(
        "receipt",
        "NK_KHAC",
        date!(2026 - 01 - 06),
        vec![line("H1", "50", Some(5_000_000))],
    );
    more.account = Some("111".into());
    env.db
        .stock_doc()
        .stock_doc_create(a, &more, None)
        .await
        .expect("more");
    let e = t
        .unpost_trade(
            a,
            p.voucher_id.parse().unwrap(),
            &StockCancelInput {
                reason: "sai lô".into(),
                date: None,
            },
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "lot_in_use");

    let back = |kind: &str, partner: &str, account: Option<&str>, lot: &str, qty: &str| {
        AdjustInput::new(
            date!(2026 - 01 - 15),
            kind.into(),
            partner.into(),
            vec![AdjustLine {
                vat_amount: None,
                original: None,
                lots: Vec::new(),
                stock_account: None,
                cogs_account: None,
                vat_account: None,
                description: String::new(),
                amount: 150_000,
                vat_code: None,
                account: account.map(str::to_owned),
                item: Some("H1".into()),
                warehouse: Some("K1".into()),
                qty: Some(qty.into()),
                cost: None,
                lot_no: lot.into(),
                expiry: None,
            }],
        )
    };
    env.db
        .trade_adjust()
        .post_trade_adjust(a, &back("sale_return", "KH1", None, "L1", "1"), None)
        .await
        .expect("return");
    let e = env
        .db
        .trade_adjust()
        .post_trade_adjust(
            a,
            &back("purchase_return", "NCC1", Some("156"), "L2", "5"),
            None,
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "insufficient_lot");
    env.db
        .trade_adjust()
        .post_trade_adjust(
            a,
            &back("purchase_return", "NCC1", Some("156"), "L2", "2"),
            None,
        )
        .await
        .expect("give back");
    assert_eq!(lots(&env).await, [l("K1", "L1", "1"), l("K1", "L2", "2")]);

    env.verify_clean().await;
}

#[tokio::test]
async fn an_item_marked_lot_tracked_needs_a_lot_everywhere() {
    let env = setup().await;
    let a = &env.admin;
    env.object("NCC1", "supplier").await;
    {
        let mut c = env.db.write_conn().await.expect("conn");
        sqlx::query("INSERT INTO catalog_ext (kind, key, data, updated_at, updated_by) VALUES ('item', 'H1', '{\"lot_tracked\":\"1\"}', '', '')")
            .execute(&mut *c)
            .await
            .expect("ext");
    }
    let e = env
        .db
        .trade()
        .post_purchase(
            a,
            &doc(
                "NCC1",
                date!(2026 - 01 - 05),
                vec![goods("5", 500_000, "", None)],
            ),
            None,
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "lot_required");
    let mut r = slip(
        "receipt",
        "NK_KHAC",
        date!(2026 - 01 - 05),
        vec![line("H1", "5", Some(500_000))],
    );
    r.account = Some("111".into());
    let s = env.db.stock_doc();
    assert_eq!(
        s.stock_doc_create(a, &r, None).await.unwrap_err().code,
        "lot_required"
    );
    r.post = false;
    s.stock_doc_create(a, &r, None).await.expect("draft");
}

fn receive(d: Date, rows: &[(i64, &str, &str)]) -> StockTransitReceiveInput {
    StockTransitReceiveInput {
        date: d,
        lines: rows
            .iter()
            .map(|(n, q, m)| StockTransitReceiveLine {
                line: *n,
                qty: (*q).into(),
                lost: (*m).into(),
            })
            .collect(),
        back: false,
        person: "Chị Tư".into(),
        memo: String::new(),
        lost_account: None,
        object_code: None,
    }
}

#[tokio::test]
async fn a_two_step_transfer_waits_for_the_receiving_warehouse() {
    let env = setup().await;
    let a = &env.admin;
    env.db
        .stock()
        .add_warehouse(
            a,
            &NewWarehouseInput {
                code: "DC".into(),
                name: "Hàng đang chuyển".into(),
            },
        )
        .await
        .expect("wh");
    let s = env.db.stock_doc();
    let mut r = slip(
        "receipt",
        "NK_KHAC",
        date!(2026 - 01 - 02),
        vec![
            line("H1", "10", Some(1_000_000)),
            line("H2", "4", Some(800_000)),
        ],
    );
    r.account = Some("111".into());
    r.lines[0].lot_no = "L1".into();
    s.stock_doc_create(a, &r, None).await.expect("in");

    let mut out = slip(
        "transfer",
        "CK_DI",
        date!(2026 - 01 - 05),
        vec![line("H1", "10", None), line("H2", "4", None)],
    );
    out.lines[0].lot_no = "L1".into();
    out.to_warehouse = Some("DC".into());
    assert!(
        s.stock_doc_create(a, &out, None).await.is_err(),
        "thiếu kho nhận cuối"
    );
    out.final_warehouse = Some("K2".into());
    let sent = s.stock_doc_create(a, &out, None).await.expect("send");
    assert_eq!(sent.head.final_warehouse, "K2");
    let id = sent.head.id.unwrap();
    let hand = slip(
        "transfer",
        "CK_DEN",
        date!(2026 - 01 - 05),
        vec![line("H1", "1", None)],
    );
    assert!(s.stock_doc_create(a, &hand, None).await.is_err());

    let open = s
        .stock_transits(a, date!(2026 - 01 - 08), false)
        .await
        .unwrap();
    assert_eq!(
        (
            open.len(),
            open[0].days,
            open[0].lines[0].remaining.as_str()
        ),
        (1, 3, "10")
    );

    assert!(
        s.stock_transit_receive(
            a,
            id,
            &receive(date!(2026 - 01 - 04), &[(1, "1", "")]),
            None
        )
        .await
        .is_err()
    );
    let e = s
        .stock_transit_receive(
            a,
            id,
            &receive(date!(2026 - 01 - 06), &[(1, "11", "")]),
            None,
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "transit_over");
    let v = s
        .stock_transit_receive(
            a,
            id,
            &receive(date!(2026 - 01 - 06), &[(1, "6", "")]),
            Some("k1"),
        )
        .await
        .expect("part");
    assert_eq!(
        (
            v.lines[0].received.as_str(),
            v.lines[0].remaining.as_str(),
            v.done
        ),
        ("6", "4", false)
    );
    let v = s
        .stock_transit_receive(
            a,
            id,
            &receive(date!(2026 - 01 - 06), &[(1, "6", "")]),
            Some("k1"),
        )
        .await
        .expect("again");
    assert_eq!((v.receipts.len(), v.lines[0].remaining.as_str()), (1, "4"));
    let v = s
        .stock_transit_receive(
            a,
            id,
            &receive(date!(2026 - 01 - 07), &[(1, "3", "1")]),
            Some("k2"),
        )
        .await
        .expect("rest");
    assert_eq!(
        (v.lines[0].lost.as_str(), v.lines[0].remaining.as_str()),
        ("1", "0")
    );
    let mut back = receive(date!(2026 - 01 - 07), &[(2, "4", "")]);
    back.back = true;
    let v = s
        .stock_transit_receive(a, id, &back, None)
        .await
        .expect("back");
    assert!(v.done);
    assert_eq!(v.lines[1].returned, "4");
    assert!(
        s.stock_transits(a, date!(2026 - 01 - 08), false)
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        s.stock_transits(a, date!(2026 - 01 - 08), true)
            .await
            .unwrap()
            .len(),
        1
    );
    assert_eq!(lots(&env).await, [l("K2", "L1", "9")]);

    assert_eq!(
        s.stock_doc_unpost(a, id, &why("x")).await.unwrap_err().code,
        "transit_received"
    );
    assert_eq!(
        s.stock_doc_cancel(a, id, &why("x")).await.unwrap_err().code,
        "transit_received"
    );
    let first = v.receipts[0].id;
    assert_eq!(
        s.stock_doc_unpost(a, first, &why("x"))
            .await
            .unwrap_err()
            .code,
        "transit_receipt"
    );

    env.db
        .stock()
        .stock_costing_post(a, date!(2026 - 01 - 31))
        .await
        .expect("costing");
    let nets = env.nets().await;
    assert_eq!(nets.get("1381").copied(), Some(100_000));
    assert_eq!(nets.get("156").copied(), Some(1_700_000));
    env.verify_clean().await;

    let mut out2 = slip(
        "transfer",
        "CK_DI",
        date!(2026 - 02 - 05),
        vec![line("H2", "2", None)],
    );
    out2.to_warehouse = Some("DC".into());
    out2.final_warehouse = Some("K2".into());
    let id2 = s
        .stock_doc_create(a, &out2, None)
        .await
        .expect("send 2")
        .head
        .id
        .unwrap();
    let v = s
        .stock_transit_receive(
            a,
            id2,
            &receive(date!(2026 - 02 - 06), &[(1, "2", "")]),
            None,
        )
        .await
        .expect("got");
    s.stock_doc_cancel(a, v.receipts[0].id, &why("nhận nhầm"))
        .await
        .expect("cancel");
    let open = s
        .stock_transits(a, date!(2026 - 02 - 08), false)
        .await
        .unwrap();
    assert_eq!((open.len(), open[0].lines[0].remaining.as_str()), (1, "2"));
}

fn keep(kind: &str, d: Date, qty: &str, value: i64) -> CustodyInput {
    CustodyInput {
        kind: kind.into(),
        purpose: "keep".into(),
        doc_no: None,
        date: d,
        partner: "KH1".into(),
        person: "Anh Năm".into(),
        contract: "HĐ 01/2026".into(),
        place: "Kho B".into(),
        memo: "Gửi nhờ".into(),
        lines: vec![CustodyLine {
            name: "Thùng sơn trắng".into(),
            unit: "thùng".into(),
            qty: qty.into(),
            value,
            ..Default::default()
        }],
        version: None,
    }
}

#[tokio::test]
async fn goods_held_for_others_are_followed_without_touching_the_ledger() {
    let env = setup().await;
    let a = &env.admin;
    env.object("KH1", "customer").await;
    let before = env.totals().await;
    let k = env.db.custody();
    let first = k
        .custody_create(
            a,
            &keep("in", date!(2026 - 01 - 05), "10", 1_000_000),
            Some("g1"),
        )
        .await
        .expect("in");
    assert_eq!(first.doc_no, "GN2026-00001");
    let again = k
        .custody_create(
            a,
            &keep("in", date!(2026 - 01 - 05), "10", 1_000_000),
            Some("g1"),
        )
        .await
        .expect("retry");
    assert_eq!(again.id, first.id);
    k.custody_create(a, &keep("in", date!(2026 - 01 - 20), "10", 1_400_000), None)
        .await
        .expect("in 2");
    let e = k
        .custody_create(a, &keep("out", date!(2026 - 01 - 10), "12", 0), None)
        .await
        .unwrap_err();
    assert_eq!(e.code, "custody_short");
    let out = k
        .custody_create(a, &keep("out", date!(2026 - 02 - 03), "5", 0), None)
        .await
        .expect("out");
    assert_eq!(
        (out.value, out.lines[0].disposal.as_str()),
        (600_000, "returned")
    );

    let b = k
        .custody_balance(a, date!(2026 - 02 - 01), date!(2026 - 02 - 28))
        .await
        .unwrap();
    assert_eq!(b.len(), 1);
    assert_eq!(
        (
            b[0].opening_qty.as_str(),
            b[0].opening_value,
            b[0].out_qty.as_str(),
            b[0].closing_qty.as_str(),
            b[0].closing_value
        ),
        ("20", 2_400_000, "5", "15", 1_800_000)
    );
    let s = k
        .custody_entries(a, date!(2026 - 01 - 01), date!(2026 - 02 - 28))
        .await
        .unwrap();
    assert_eq!(
        s.iter().map(|x| x.left_qty.as_str()).collect::<Vec<_>>(),
        ["10", "20", "15"]
    );

    let mut big = keep("out", date!(2026 - 02 - 04), "12", 0);
    big.lines[0].disposal = "used".into();
    k.custody_create(a, &big, None).await.expect("out 2");
    assert_eq!(
        k.custody_cancel(a, first.id, &why("nhầm"))
            .await
            .unwrap_err()
            .code,
        "custody_short"
    );
    let mut fix = keep("out", date!(2026 - 02 - 03), "4", 0);
    fix.version = Some(out.version);
    let fixed = k.custody_update(a, out.id, &fix).await.expect("fix");
    assert_eq!(
        (fixed.doc_no.as_str(), fixed.lines[0].qty.as_str()),
        (out.doc_no.as_str(), "4")
    );
    assert_eq!(
        k.custody_update(a, out.id, &fix).await.unwrap_err().code,
        "version_conflict"
    );
    assert!(k.custody_cancel(a, out.id, &why("")).await.is_err());
    assert_eq!(
        k.custody_cancel(a, out.id, &why("trả nhầm"))
            .await
            .unwrap()
            .status,
        "cancelled"
    );
    assert_eq!(env.totals().await, before);
}
