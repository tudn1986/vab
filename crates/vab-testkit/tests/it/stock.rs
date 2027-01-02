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

fn receipt(code: &str, d: time::Date, qty: &str, amount: i64) -> StockReceiptInput {
    StockReceiptInput {
        item: code.into(),
        warehouse: "K1".into(),
        date: d,
        qty: qty.into(),
        amount,
        counter_account: "111".into(),
        object_code: None,
        memo: String::new(),
        inventory_account: None,
    }
}

fn issue(code: &str, d: time::Date, qty: &str) -> StockIssueInput {
    StockIssueInput {
        item: code.into(),
        warehouse: "K1".into(),
        date: d,
        qty: qty.into(),
        memo: String::new(),
        lots: vec![],
        inventory_account: None,
        debit_account: None,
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
                name: "Kho chính".into(),
            },
        )
        .await
        .expect("warehouse");
    env
}

#[tokio::test]
async fn moving_average_receipt_issue_costing_and_reconciliation() {
    let env = setup().await;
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
            &receipt("H1", date!(2026 - 01 - 05), "10", 1_000_000),
            None,
        )
        .await
        .expect("receipt 1");
    env.db
        .stock()
        .stock_receipt(
            a,
            &receipt("H1", date!(2026 - 01 - 10), "10", 1_200_000),
            None,
        )
        .await
        .expect("receipt 2");
    env.db
        .stock()
        .stock_issue(a, &issue("H1", date!(2026 - 01 - 15), "5"))
        .await
        .expect("issue");

    let err = env
        .db
        .stock()
        .stock_issue(a, &issue("H1", date!(2026 - 01 - 16), "16"))
        .await
        .expect_err("insufficient");
    assert_eq!(err.code, "insufficient_stock");

    let pre = env
        .db
        .stock()
        .stock_reconciliation(a, date!(2026 - 01 - 31))
        .await
        .expect("recon");
    assert_eq!(pre.len(), 1);
    assert_eq!(
        (pre[0].ledger, pre[0].sub_ledger, pre[0].uncosted_issues),
        (2_200_000, 2_200_000, 1)
    );

    let preview = env
        .db
        .stock()
        .stock_costing_preview(a, date!(2026 - 01 - 31))
        .await
        .expect("preview");
    assert_eq!((preview.issues_costed, preview.total_cost), (1, 550_000));
    assert!(preview.voucher_id.is_none());
    assert_eq!(env.nets().await.get("632").copied().unwrap_or(0), 0);

    let run = env
        .db
        .stock()
        .stock_costing_post(a, date!(2026 - 01 - 31))
        .await
        .expect("post");
    assert_eq!((run.issues_costed, run.total_cost), (1, 550_000));
    assert!(run.voucher_id.is_some());

    let nets = env.nets().await;
    assert_eq!(nets.get("632").copied(), Some(550_000));
    assert_eq!(nets.get("156").copied(), Some(1_650_000));

    let again = env
        .db
        .stock()
        .stock_costing_post(a, date!(2026 - 01 - 31))
        .await
        .expect("again");
    assert_eq!(again.issues_costed, 0);
    assert_eq!(env.nets().await.get("632").copied(), Some(550_000));

    let rec = env
        .db
        .stock()
        .stock_reconciliation(a, date!(2026 - 01 - 31))
        .await
        .expect("recon");
    assert_eq!(
        (
            rec[0].ledger,
            rec[0].sub_ledger,
            rec[0].difference,
            rec[0].uncosted_issues
        ),
        (1_650_000, 1_650_000, 0, 0)
    );

    let card = env
        .db
        .stock()
        .stock_card(a, "H1", Some("K1"))
        .await
        .expect("card");
    let running: Vec<&str> = card.iter().map(|l| l.running_qty.as_str()).collect();
    assert_eq!(running, ["10", "20", "15"]);
    assert_eq!(card[2].movement.amount, Some(550_000));
    assert!(card[0].voucher_no.as_deref().is_some_and(|n| !n.is_empty()));
    assert_eq!(card[0].contra_account, "111");
    assert!(card[2].voucher_no.as_deref().is_some_and(|n| !n.is_empty()));
    assert_eq!(card[2].contra_account, "632");

    env.verify_clean().await;
}

#[tokio::test]
async fn a_retried_receipt_does_not_book_twice() {
    let env = setup().await;
    let a = &env.admin;
    env.db
        .stock()
        .add_stock_item(a, &item("H1", "moving_average"))
        .await
        .expect("item");
    let r = receipt("H1", date!(2026 - 02 - 02), "4", 400_000);
    let first = env
        .db
        .stock()
        .stock_receipt(a, &r, Some("req-1"))
        .await
        .expect("first");
    let second = env
        .db
        .stock()
        .stock_receipt(a, &r, Some("req-1"))
        .await
        .expect("retry");
    assert_eq!(first.id, second.id);
    assert_eq!(env.nets().await.get("156").copied(), Some(400_000));
    assert_eq!(
        env.db
            .stock()
            .stock_card(a, "H1", None)
            .await
            .expect("card")
            .len(),
        1
    );
    env.verify_clean().await;
}

#[tokio::test]
async fn period_average_needs_month_end_and_costs_per_month() {
    let env = setup().await;
    let a = &env.admin;
    env.db
        .stock()
        .add_stock_item(a, &item("P1", "period_average"))
        .await
        .expect("item");
    env.db
        .stock()
        .stock_receipt(
            a,
            &receipt("P1", date!(2026 - 01 - 03), "10", 1_000_000),
            None,
        )
        .await
        .expect("r1");
    env.db
        .stock()
        .stock_issue(a, &issue("P1", date!(2026 - 01 - 04), "4"))
        .await
        .expect("i1");
    env.db
        .stock()
        .stock_receipt(
            a,
            &receipt("P1", date!(2026 - 01 - 20), "10", 1_500_000),
            None,
        )
        .await
        .expect("r2");

    let err = env
        .db
        .stock()
        .stock_costing_preview(a, date!(2026 - 01 - 15))
        .await
        .expect_err("not month end");
    assert_eq!(err.code, "costing_not_month_end");

    let run = env
        .db
        .stock()
        .stock_costing_post(a, date!(2026 - 01 - 31))
        .await
        .expect("post");
    assert_eq!(run.total_cost, 500_000);
    env.verify_clean().await;
}

#[tokio::test]
async fn bad_inputs_are_refused() {
    let env = setup().await;
    let a = &env.admin;
    for code in ["411", "9999"] {
        let mut bad_acc = item("H9", "fifo");
        bad_acc.inventory_account = code.into();
        assert!(
            env.db.stock().add_stock_item(a, &bad_acc).await.is_err(),
            "{code}"
        );
    }
    assert!(
        env.db
            .stock()
            .add_stock_item(a, &item("H8", "lifo"))
            .await
            .is_err()
    );
    env.db
        .stock()
        .add_stock_item(a, &item("H1", "fifo"))
        .await
        .expect("item");
    assert!(
        env.db
            .stock()
            .add_stock_item(a, &item("H1", "fifo"))
            .await
            .is_err()
    );
    for q in ["0", "-1", "1.00001", "abc"] {
        assert!(
            env.db
                .stock()
                .stock_receipt(a, &receipt("H1", date!(2026 - 01 - 05), q, 1000), None)
                .await
                .is_err(),
            "qty {q}"
        );
    }
    env.verify_clean().await;
}

fn cancel(reason: &str, _d: time::Date) -> StockCancelInput {
    StockCancelInput {
        reason: reason.into(),
        date: None,
    }
}

#[tokio::test]
async fn cancelling_a_receipt_reverses_the_ledger_and_keeps_the_rules() {
    let env = setup().await;
    let a = &env.admin;
    env.db
        .stock()
        .add_stock_item(a, &item("H1", "moving_average"))
        .await
        .expect("item");
    let r1 = env
        .db
        .stock()
        .stock_receipt(
            a,
            &receipt("H1", date!(2026 - 02 - 02), "10", 1_000_000),
            None,
        )
        .await
        .expect("r1");
    let r2 = env
        .db
        .stock()
        .stock_receipt(
            a,
            &receipt("H1", date!(2026 - 02 - 03), "10", 1_200_000),
            None,
        )
        .await
        .expect("r2");

    let vid = vab_domain::VoucherId::from_uuid(
        r1.voucher_id
            .as_deref()
            .expect("voucher")
            .parse()
            .expect("uuid"),
    );
    let err = env
        .db
        .voucher_action(
            a,
            vid,
            vab_domain::workflow::WorkflowAction::Unpost,
            "nhầm",
            None,
        )
        .await
        .expect_err("owned by stock");
    assert_eq!(err.code, "owned_by_module");

    assert!(
        env.db
            .stock()
            .stock_cancel_receipt(a, r1.id, &cancel("  ", date!(2026 - 02 - 20)))
            .await
            .is_err()
    );

    let iss = env
        .db
        .stock()
        .stock_issue(a, &issue("H1", date!(2026 - 02 - 10), "15"))
        .await
        .expect("issue");
    let err = env
        .db
        .stock()
        .stock_cancel_receipt(a, r1.id, &cancel("nhập nhầm", date!(2026 - 02 - 20)))
        .await
        .expect_err("negative");
    assert_eq!(err.code, "would_go_negative");

    env.db
        .stock()
        .stock_costing_post(a, date!(2026 - 02 - 28))
        .await
        .expect("cost");
    assert_eq!(env.nets().await.get("632").copied(), Some(1_650_000));
    let err = env
        .db
        .stock()
        .stock_cancel_receipt(a, r2.id, &cancel("nhập nhầm", date!(2026 - 03 - 01)))
        .await
        .expect_err("in use");
    assert_eq!(err.code, "receipt_in_use");
    let err = env
        .db
        .stock()
        .stock_cancel_issue(a, iss.id)
        .await
        .expect_err("costed");
    assert_eq!(err.code, "issue_costed");

    let runs = env.db.stock().stock_costing_runs(a).await.expect("runs");
    assert_eq!(runs.len(), 1);
    assert_eq!((runs[0].issues, runs[0].total_cost), (1, 1_650_000));
    let run_id = vab_domain::VoucherId::from_uuid(runs[0].voucher_id.parse().expect("uuid"));
    env.db
        .stock()
        .stock_cancel_costing(a, run_id, &cancel("tính lại", date!(2026 - 02 - 28)))
        .await
        .expect("cancel costing");
    assert_eq!(env.nets().await.get("632").copied().unwrap_or(0), 0);
    assert!(
        env.db
            .stock()
            .stock_costing_runs(a)
            .await
            .expect("runs")
            .is_empty()
    );
    env.db
        .stock()
        .stock_cancel_issue(a, iss.id)
        .await
        .expect("cancel issue");
    env.db
        .stock()
        .stock_cancel_receipt(a, r2.id, &cancel("nhập nhầm", date!(2026 - 02 - 03)))
        .await
        .expect("cancel receipt 2");
    assert_eq!(env.nets().await.get("156").copied(), Some(1_000_000));
    let rec = env
        .db
        .stock()
        .stock_reconciliation(a, date!(2026 - 03 - 31))
        .await
        .expect("recon");
    assert_eq!((rec[0].ledger, rec[0].sub_ledger), (1_000_000, 1_000_000));
    let card = env
        .db
        .stock()
        .stock_card(a, "H1", None)
        .await
        .expect("card");
    assert_eq!(card.len(), 1);
    env.verify_clean().await;
}

#[tokio::test]
async fn only_the_latest_costing_run_can_be_cancelled_and_the_summary_adds_up() {
    let env = setup().await;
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
            &receipt("H1", date!(2026 - 01 - 03), "10", 1_000_000),
            None,
        )
        .await
        .expect("r");
    env.db
        .stock()
        .stock_issue(a, &issue("H1", date!(2026 - 01 - 10), "4"))
        .await
        .expect("i1");
    let jan = env
        .db
        .stock()
        .stock_costing_post(a, date!(2026 - 01 - 31))
        .await
        .expect("jan");
    env.db
        .stock()
        .stock_issue(a, &issue("H1", date!(2026 - 02 - 10), "2"))
        .await
        .expect("i2");
    env.db
        .stock()
        .stock_costing_post(a, date!(2026 - 02 - 28))
        .await
        .expect("feb");

    let jan_id =
        vab_domain::VoucherId::from_uuid(jan.voucher_id.expect("voucher").parse().expect("uuid"));
    let err = env
        .db
        .stock()
        .stock_cancel_costing(a, jan_id, &cancel("x", date!(2026 - 03 - 01)))
        .await
        .expect_err("not latest");
    assert_eq!(err.code, "not_latest_costing");

    let rows = env
        .db
        .stock()
        .stock_summary(a, date!(2026 - 02 - 01), date!(2026 - 02 - 28), None, None)
        .await
        .expect("summary");
    assert_eq!(rows.len(), 1);
    let r = &rows[0];
    assert_eq!((r.opening_qty.as_str(), r.opening_amount), ("6", 600_000));
    assert_eq!((r.in_qty.as_str(), r.in_amount), ("0", 0));
    assert_eq!((r.out_qty.as_str(), r.out_amount), ("2", 200_000));
    assert_eq!((r.closing_qty.as_str(), r.closing_amount), ("4", 400_000));
    assert!(!r.provisional);
    let rows = env
        .db
        .stock()
        .stock_summary(
            a,
            date!(2026 - 01 - 01),
            date!(2026 - 01 - 31),
            Some("H1"),
            Some("K1"),
        )
        .await
        .expect("summary");
    let r = &rows[0];
    assert_eq!(
        (r.in_amount, r.out_amount, r.closing_amount),
        (1_000_000, 400_000, 600_000)
    );
    env.verify_clean().await;
}

#[tokio::test]
async fn one_item_can_be_received_into_several_inventory_accounts() {
    let env = setup().await;
    env.account_rules("block").await;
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
            &receipt("H1", date!(2026 - 01 - 05), "10", 1_000_000),
            None,
        )
        .await
        .expect("receipt 156");
    let mut r2 = receipt("H1", date!(2026 - 01 - 06), "10", 2_000_000);
    r2.inventory_account = Some("152".into());
    env.db
        .stock()
        .stock_receipt(a, &r2, None)
        .await
        .expect("receipt 152");
    let mut bad = receipt("H1", date!(2026 - 01 - 07), "1", 100_000);
    bad.inventory_account = Some("642".into());
    assert_eq!(
        env.db
            .stock()
            .stock_receipt(a, &bad, None)
            .await
            .expect_err("642")
            .code,
        "invalid_input"
    );
    let err = env
        .db
        .stock()
        .stock_issue(a, &issue("H1", date!(2026 - 01 - 10), "5"))
        .await
        .expect_err("ambiguous");
    assert_eq!(err.code, "choose_inventory_account");
    let mut too_much = issue("H1", date!(2026 - 01 - 10), "11");
    too_much.inventory_account = Some("152".into());
    assert_eq!(
        env.db
            .stock()
            .stock_issue(a, &too_much)
            .await
            .expect_err("short")
            .code,
        "insufficient_stock"
    );
    let mut ok = issue("H1", date!(2026 - 01 - 10), "5");
    ok.inventory_account = Some("152".into());
    env.db.stock().stock_issue(a, &ok).await.expect("issue 152");
    let run = env
        .db
        .stock()
        .stock_costing_post(a, date!(2026 - 01 - 31))
        .await
        .expect("post");
    assert_eq!((run.issues_costed, run.total_cost), (1, 1_000_000));
    let nets = env.nets().await;
    assert_eq!(nets.get("632").copied(), Some(1_000_000));
    assert_eq!(nets.get("152").copied(), Some(1_000_000));
    assert_eq!(nets.get("156").copied(), Some(1_000_000));
    let rows = env
        .db
        .stock()
        .stock_summary(a, date!(2026 - 01 - 01), date!(2026 - 01 - 31), None, None)
        .await
        .expect("summary");
    let got: Vec<(String, String, i64)> = rows
        .iter()
        .map(|r| (r.account.clone(), r.closing_qty.clone(), r.closing_amount))
        .collect();
    assert_eq!(
        got,
        vec![
            ("152".to_string(), "5".to_string(), 1_000_000),
            ("156".to_string(), "10".to_string(), 1_000_000)
        ]
    );
    let rec = env
        .db
        .stock()
        .stock_reconciliation(a, date!(2026 - 01 - 31))
        .await
        .expect("recon");
    let diffs: Vec<(String, i64)> = rec
        .iter()
        .map(|r| (r.account.clone(), r.difference))
        .collect();
    assert_eq!(diffs, vec![("152".to_string(), 0), ("156".to_string(), 0)]);
    env.db
        .stock()
        .add_warehouse(
            a,
            &NewWarehouseInput {
                code: "K2".into(),
                name: "Kho phụ".into(),
            },
        )
        .await
        .expect("K2");
    env.db
        .stock()
        .stock_transfer(
            a,
            &StockTransferInput {
                item: "H1".into(),
                from_warehouse: "K1".into(),
                to_warehouse: "K2".into(),
                date: date!(2026 - 02 - 02),
                qty: "2".into(),
                memo: String::new(),
                inventory_account: Some("152".into()),
            },
        )
        .await
        .expect("transfer");
    let run = env
        .db
        .stock()
        .stock_costing_post(a, date!(2026 - 02 - 28))
        .await
        .expect("post 2");
    assert_eq!(run.transfers_costed, 1);
    let k2 = env
        .db
        .stock()
        .stock_summary(
            a,
            date!(2026 - 02 - 01),
            date!(2026 - 02 - 28),
            Some("H1"),
            Some("K2"),
        )
        .await
        .expect("K2 summary");
    assert_eq!(k2.len(), 1);
    assert_eq!(
        (k2[0].account.as_str(), k2[0].closing_qty.as_str()),
        ("152", "2")
    );
    env.verify_clean().await;
}
