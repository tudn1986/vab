use time::macros::date;
use vab_app::stock::*;
use vab_app::trade::*;
use vab_testkit::*;

fn back(amount: i64, qty: &str) -> AdjustLine {
    AdjustLine {
        vat_amount: None,
        original: None,
        lots: Vec::new(),
        stock_account: None,
        cogs_account: None,
        vat_account: None,
        lot_no: String::new(),
        expiry: None,
        description: String::new(),
        amount,
        vat_code: Some("10".into()),
        account: None,
        item: Some("H1".into()),
        warehouse: Some("K1".into()),
        qty: Some(qty.into()),
        cost: None,
    }
}

fn doc(d: time::Date, lines: Vec<AdjustLine>) -> AdjustInput {
    AdjustInput::new(d, "purchase_return".into(), "NCC1".into(), lines)
}

#[tokio::test]
async fn a_purchase_return_with_an_item_takes_the_goods_out_of_stock() {
    let env = env_with(false).await;
    let a = &env.admin;
    env.object("NCC1", "supplier").await;
    let st = env.db.stock();
    st.add_warehouse(
        a,
        &NewWarehouseInput {
            code: "K1".into(),
            name: "Kho chính".into(),
        },
    )
    .await
    .expect("warehouse");
    st.add_stock_item(
        a,
        &NewStockItemInput {
            code: "H1".into(),
            name: "Hàng H1".into(),
            unit: "cái".into(),
            method: "moving_average".into(),
            inventory_account: "156".into(),
            cogs_account: "632".into(),
        },
    )
    .await
    .expect("item");
    st.stock_receipt(
        a,
        &StockReceiptInput {
            item: "H1".into(),
            warehouse: "K1".into(),
            date: date!(2026 - 01 - 05),
            qty: "10".into(),
            amount: 1_000_000,
            counter_account: "111".into(),
            object_code: None,
            memo: String::new(),
            inventory_account: None,
        },
        None,
    )
    .await
    .expect("receipt");
    let ta = env.db.trade_adjust();
    let e = ta
        .post_trade_adjust(
            a,
            &doc(date!(2026 - 01 - 15), vec![back(2_000_000, "20")]),
            None,
        )
        .await
        .expect_err("too many");
    assert_eq!(e.code, "insufficient_stock");
    let v = ta
        .post_trade_adjust(
            a,
            &doc(date!(2026 - 01 - 15), vec![back(300_000, "3")]),
            None,
        )
        .await
        .expect("return");
    let nets = env.nets().await;
    assert_eq!(nets.get("156").copied(), Some(700_000));
    assert_eq!(nets.get("1331").copied(), Some(-30_000));
    let recon = st
        .stock_reconciliation(a, date!(2026 - 01 - 31))
        .await
        .expect("recon");
    assert_eq!((recon[0].ledger, recon[0].sub_ledger), (700_000, 700_000));
    ta.cancel_trade_adjust(
        a,
        vab_domain::VoucherId::from_uuid(v.voucher_id.parse().unwrap()),
        &StockCancelInput {
            reason: "Nhập nhầm".into(),
            date: Some(date!(2026 - 01 - 15)),
        },
    )
    .await
    .expect("cancel");
    assert_eq!(env.nets().await.get("156").copied(), Some(1_000_000));
    let recon = st
        .stock_reconciliation(a, date!(2026 - 01 - 31))
        .await
        .expect("recon");
    assert_eq!(
        (recon[0].ledger, recon[0].sub_ledger),
        (1_000_000, 1_000_000)
    );
    env.verify_clean().await;
}
