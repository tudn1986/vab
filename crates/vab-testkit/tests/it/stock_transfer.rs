use time::macros::date;
use vab_app::stock::*;
use vab_testkit::*;

fn item(code: &str, method: &str) -> NewStockItemInput {
    NewStockItemInput {
        code: code.into(),
        name: format!("Hàng {code}"),
        unit: "cái".into(),
        method: method.into(),
        inventory_account: "156".into(),
        cogs_account: "632".into(),
    }
}

fn receipt(wh: &str, code: &str, d: time::Date, qty: &str, amount: i64) -> StockReceiptInput {
    StockReceiptInput {
        item: code.into(),
        warehouse: wh.into(),
        date: d,
        qty: qty.into(),
        amount,
        counter_account: "111".into(),
        object_code: None,
        memo: String::new(),
        inventory_account: None,
    }
}

fn issue(wh: &str, code: &str, d: time::Date, qty: &str) -> StockIssueInput {
    StockIssueInput {
        item: code.into(),
        warehouse: wh.into(),
        date: d,
        qty: qty.into(),
        memo: String::new(),
        lots: vec![],
        inventory_account: None,
        debit_account: None,
    }
}

fn transfer(code: &str, from: &str, to: &str, d: time::Date, qty: &str) -> StockTransferInput {
    StockTransferInput {
        item: code.into(),
        from_warehouse: from.into(),
        to_warehouse: to.into(),
        date: d,
        qty: qty.into(),
        memo: String::new(),
        inventory_account: None,
    }
}

async fn setup_two_warehouses() -> TestEnv {
    let env = env_with(false).await;
    for code in ["K1", "K2"] {
        env.db
            .stock()
            .add_warehouse(
                &env.admin,
                &NewWarehouseInput {
                    code: code.into(),
                    name: format!("Kho {code}"),
                },
            )
            .await
            .expect("warehouse");
    }
    env
}

#[tokio::test]
async fn transfer_moves_quantity_at_once_and_value_once_costed() {
    let env = setup_two_warehouses().await;
    let a = &env.admin;
    env.db
        .stock()
        .add_stock_item(a, &item("H1", "moving_average"))
        .await
        .expect("item");

    env.db
        .stock()
        .stock_receipt(
            a,
            &receipt("K1", "H1", date!(2026 - 03 - 01), "10", 1_000_000),
            None,
        )
        .await
        .expect("receipt");

    let err = env
        .db
        .stock()
        .stock_transfer(a, &transfer("H1", "K1", "K2", date!(2026 - 03 - 05), "11"))
        .await
        .expect_err("insufficient");
    assert_eq!(err.code, "insufficient_stock");

    let t = env
        .db
        .stock()
        .stock_transfer(a, &transfer("H1", "K1", "K2", date!(2026 - 03 - 05), "4"))
        .await
        .expect("transfer");
    assert!(t.amount.is_none());

    let k1_card = env
        .db
        .stock()
        .stock_card(a, "H1", Some("K1"))
        .await
        .expect("card");
    assert_eq!(k1_card.last().unwrap().running_qty, "6");
    let k2_card = env
        .db
        .stock()
        .stock_card(a, "H1", Some("K2"))
        .await
        .expect("card");
    assert_eq!(k2_card.last().unwrap().running_qty, "4");
    assert_eq!(k2_card.last().unwrap().movement.amount, None);

    let err = env
        .db
        .stock()
        .stock_transfer(a, &transfer("H1", "K1", "K1", date!(2026 - 03 - 05), "1"))
        .await
        .expect_err("same warehouse");
    assert_eq!(err.code, "invalid_input");

    let pre = env
        .db
        .stock()
        .stock_reconciliation(a, date!(2026 - 03 - 31))
        .await
        .expect("recon");
    assert_eq!(
        (pre[0].ledger, pre[0].sub_ledger, pre[0].uncosted_issues),
        (1_000_000, 1_000_000, 1)
    );

    let run = env
        .db
        .stock()
        .stock_costing_post(a, date!(2026 - 03 - 31))
        .await
        .expect("post");
    assert_eq!((run.issues_costed, run.total_cost), (1, 400_000));
    assert_eq!((run.transfers_costed, run.transfer_value), (1, 400_000));
    assert!(
        run.voucher_id.is_none(),
        "net-zero transfer books no voucher"
    );
    assert_eq!(env.nets().await.get("156").copied().unwrap_or(0), 1_000_000);

    let k1_card = env
        .db
        .stock()
        .stock_card(a, "H1", Some("K1"))
        .await
        .expect("card");
    assert_eq!(k1_card.last().unwrap().movement.amount, Some(400_000));
    let k2_card = env
        .db
        .stock()
        .stock_card(a, "H1", Some("K2"))
        .await
        .expect("card");
    assert_eq!(k2_card.last().unwrap().movement.amount, Some(400_000));

    let rec = env
        .db
        .stock()
        .stock_reconciliation(a, date!(2026 - 03 - 31))
        .await
        .expect("recon");
    assert_eq!(
        (rec[0].ledger, rec[0].sub_ledger, rec[0].difference),
        (1_000_000, 1_000_000, 0)
    );

    env.verify_clean().await;
}

#[tokio::test]
async fn an_uncosted_transfer_can_be_cancelled_a_costed_one_cannot() {
    let env = setup_two_warehouses().await;
    let a = &env.admin;
    env.db
        .stock()
        .add_stock_item(a, &item("H2", "moving_average"))
        .await
        .expect("item");
    env.db
        .stock()
        .stock_receipt(
            a,
            &receipt("K1", "H2", date!(2026 - 04 - 01), "10", 500_000),
            None,
        )
        .await
        .expect("receipt");
    let t = env
        .db
        .stock()
        .stock_transfer(a, &transfer("H2", "K1", "K2", date!(2026 - 04 - 02), "3"))
        .await
        .expect("transfer");

    env.db
        .stock()
        .stock_cancel_transfer(a, t.out_move_id)
        .await
        .expect("cancel while uncosted");
    assert_eq!(
        env.db
            .stock()
            .stock_card(a, "H2", Some("K2"))
            .await
            .expect("card")
            .len(),
        0
    );
    let on_hand_back = env
        .db
        .stock()
        .stock_card(a, "H2", Some("K1"))
        .await
        .expect("card");
    assert_eq!(on_hand_back.last().unwrap().running_qty, "10");

    let t = env
        .db
        .stock()
        .stock_transfer(a, &transfer("H2", "K1", "K2", date!(2026 - 04 - 02), "3"))
        .await
        .expect("transfer again");
    env.db
        .stock()
        .stock_costing_post(a, date!(2026 - 04 - 30))
        .await
        .expect("post");
    let err = env
        .db
        .stock()
        .stock_cancel_transfer(a, t.out_move_id)
        .await
        .expect_err("already costed");
    assert_eq!(err.code, "issue_costed");

    env.verify_clean().await;
}

#[tokio::test]
async fn a_transfer_chain_costs_in_dependency_order_across_three_warehouses() {
    let env = env_with(false).await;
    let a = &env.admin;
    for code in ["K1", "K2", "K3"] {
        env.db
            .stock()
            .add_warehouse(
                a,
                &NewWarehouseInput {
                    code: code.into(),
                    name: format!("Kho {code}"),
                },
            )
            .await
            .expect("warehouse");
    }
    env.db
        .stock()
        .add_stock_item(a, &item("H3", "moving_average"))
        .await
        .expect("item");
    env.db
        .stock()
        .stock_receipt(
            a,
            &receipt("K1", "H3", date!(2026 - 05 - 01), "10", 500_000),
            None,
        )
        .await
        .expect("receipt");
    env.db
        .stock()
        .stock_transfer(a, &transfer("H3", "K1", "K2", date!(2026 - 05 - 02), "6"))
        .await
        .expect("t1");
    env.db
        .stock()
        .stock_transfer(a, &transfer("H3", "K2", "K3", date!(2026 - 05 - 03), "2"))
        .await
        .expect("t2");
    env.db
        .stock()
        .stock_issue(a, &issue("K3", "H3", date!(2026 - 05 - 04), "1"))
        .await
        .expect("issue");

    let run = env
        .db
        .stock()
        .stock_costing_post(a, date!(2026 - 05 - 31))
        .await
        .expect("post");
    assert_eq!(run.transfers_costed, 2);
    assert_eq!(run.transfer_value, 400_000);
    assert_eq!(run.total_cost, 450_000);
    assert_eq!(env.nets().await.get("632").copied(), Some(50_000));
    assert_eq!(env.nets().await.get("156").copied(), Some(450_000));

    let k1 = env
        .db
        .stock()
        .stock_card(a, "H3", Some("K1"))
        .await
        .expect("card");
    assert_eq!(k1.last().unwrap().movement.amount, Some(300_000));
    let k2_in = &env
        .db
        .stock()
        .stock_card(a, "H3", Some("K2"))
        .await
        .expect("card")[0];
    assert_eq!(k2_in.movement.amount, Some(300_000));
    let k3_in = &env
        .db
        .stock()
        .stock_card(a, "H3", Some("K3"))
        .await
        .expect("card")[0];
    assert_eq!(k3_in.movement.amount, Some(100_000));

    env.verify_clean().await;
}
