use time::macros::date;
use vab_app::stock::*;
use vab_testkit::*;

fn line(item: &str, qty: &str, amount: Option<i64>) -> StockSlipLineInput {
    StockSlipLineInput {
        item: item.into(),
        qty: qty.into(),
        amount,
        memo: String::new(),
        inventory_account: None,
        lots: vec![],
        debit_account: None,
    }
}

async fn setup() -> TestEnv {
    let env = env_with(false).await;
    let a = &env.admin;
    for code in ["K1", "K2"] {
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
            .expect("item");
    }
    env
}

fn receipt_slip() -> StockReceiptSlipInput {
    StockReceiptSlipInput {
        warehouse: "K1".into(),
        date: date!(2026 - 01 - 05),
        counter_account: "111".into(),
        object_code: None,
        memo: String::new(),
        lines: vec![
            line("H1", "10", Some(1_000_000)),
            line("H2", "2.5", Some(250_000)),
        ],
    }
}

#[tokio::test]
async fn a_receipt_slip_is_one_voucher_and_a_retry_writes_nothing_more() {
    let env = setup().await;
    let a = &env.admin;
    let v = env
        .db
        .stock()
        .stock_receipt_slip(a, &receipt_slip(), Some("slip-1"))
        .await
        .expect("slip");
    assert_eq!(v.moves.len(), 2);
    assert!(v.voucher_id.is_some());
    assert!(v.moves.iter().all(|m| m.voucher_id == v.voucher_id));
    assert_eq!(env.nets().await.get("156").copied(), Some(1_250_000));

    let again = env
        .db
        .stock()
        .stock_receipt_slip(a, &receipt_slip(), Some("slip-1"))
        .await
        .expect("retry");
    assert_eq!(
        again.moves.iter().map(|m| m.id).collect::<Vec<_>>(),
        v.moves.iter().map(|m| m.id).collect::<Vec<_>>()
    );
    assert_eq!(env.nets().await.get("156").copied(), Some(1_250_000));
    let rec = env
        .db
        .stock()
        .stock_reconciliation(a, date!(2026 - 01 - 31))
        .await
        .expect("recon");
    assert_eq!((rec[0].ledger, rec[0].difference), (1_250_000, 0));

    env.db
        .stock()
        .stock_cancel_receipt(
            a,
            v.moves[1].id,
            &StockCancelInput {
                reason: "nhập nhầm".into(),
                date: None,
            },
        )
        .await
        .expect("cancel");
    assert_eq!(env.nets().await.get("156").copied().unwrap_or(0), 0);
    for item in ["H1", "H2"] {
        let card = env
            .db
            .stock()
            .stock_card(a, item, Some("K1"))
            .await
            .expect("card");
        assert!(card.is_empty(), "{item} còn dòng thẻ kho");
    }
}

#[tokio::test]
async fn a_slip_with_a_bad_line_writes_nothing() {
    let env = setup().await;
    let a = &env.admin;
    let mut bad = receipt_slip();
    bad.lines[1].amount = None;
    let e = env
        .db
        .stock()
        .stock_receipt_slip(a, &bad, None)
        .await
        .expect_err("no amount");
    assert_eq!(e.code, "invalid_input");
    assert_eq!(env.nets().await.get("156").copied().unwrap_or(0), 0);

    let empty = StockIssueSlipInput {
        warehouse: "K1".into(),
        date: date!(2026 - 01 - 10),
        memo: String::new(),
        lines: vec![],
        debit_account: None,
        dims: Default::default(),
    };
    assert!(
        env.db
            .stock()
            .stock_issue_slip(a, &empty, None)
            .await
            .is_err()
    );

    env.db
        .stock()
        .stock_receipt_slip(a, &receipt_slip(), None)
        .await
        .expect("slip");
    let issue = StockIssueSlipInput {
        warehouse: "K1".into(),
        date: date!(2026 - 01 - 10),
        memo: "Xuất dùng".into(),
        lines: vec![line("H1", "4", None), line("H2", "3", None)],
        debit_account: None,
        dims: Default::default(),
    };
    let e = env
        .db
        .stock()
        .stock_issue_slip(a, &issue, None)
        .await
        .expect_err("short");
    assert_eq!(e.code, "insufficient_stock");
    let card = env
        .db
        .stock()
        .stock_card(a, "H1", Some("K1"))
        .await
        .expect("card");
    assert_eq!(card.len(), 1);

    let ok = StockIssueSlipInput {
        lines: vec![line("H1", "4", None), line("H2", "2", None)],
        ..issue
    };
    let v = env
        .db
        .stock()
        .stock_issue_slip(a, &ok, None)
        .await
        .expect("issue");
    assert_eq!(
        v.moves
            .iter()
            .map(|m| (m.item.as_str(), m.qty.as_str(), m.memo.as_str()))
            .collect::<Vec<_>>(),
        [("H1", "4", "Xuất dùng"), ("H2", "2", "Xuất dùng")]
    );
}

#[tokio::test]
async fn a_transfer_slip_moves_every_line_or_none() {
    let env = setup().await;
    let a = &env.admin;
    env.db
        .stock()
        .stock_receipt_slip(a, &receipt_slip(), None)
        .await
        .expect("slip");
    let mut t = StockTransferSlipInput {
        from_warehouse: "K1".into(),
        to_warehouse: "K1".into(),
        date: date!(2026 - 01 - 12),
        memo: String::new(),
        lines: vec![line("H1", "3", None), line("H2", "1", None)],
    };
    assert!(
        env.db
            .stock()
            .stock_transfer_slip(a, &t, None)
            .await
            .is_err()
    );
    t.to_warehouse = "K2".into();
    let v = env
        .db
        .stock()
        .stock_transfer_slip(a, &t, None)
        .await
        .expect("transfer");
    assert_eq!(v.transfers.len(), 2);
    let card = env
        .db
        .stock()
        .stock_card(a, "H2", Some("K2"))
        .await
        .expect("card");
    assert_eq!(card.last().map(|l| l.running_qty.as_str()), Some("1"));

    t.lines = vec![line("H1", "1", None), line("H2", "99", None)];
    assert!(
        env.db
            .stock()
            .stock_transfer_slip(a, &t, None)
            .await
            .is_err()
    );
    let card = env
        .db
        .stock()
        .stock_card(a, "H1", Some("K2"))
        .await
        .expect("card");
    assert_eq!(card.len(), 1);
}
