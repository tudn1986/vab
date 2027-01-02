use time::macros::date;
use vab_app::ext101h::*;
use vab_app::ledger_read::LedgerRead;
use vab_app::stock::*;
use vab_testkit::*;

fn merge(into: &str, d: time::Date, reason: &str) -> MergeInput {
    MergeInput {
        into: into.into(),
        date: d,
        reason: reason.into(),
        transit: None,
        preview: false,
    }
}

async fn close_of(env: &TestEnv, obj: &str, to: time::Date) -> i64 {
    let snap = env.db.ledger_snapshot().await.unwrap();
    snap.partner_balances(date!(2026 - 01 - 01), to)
        .await
        .unwrap()
        .into_iter()
        .filter(|b| b.object_code == obj && b.account == "131")
        .map(|b| b.close)
        .sum()
}

#[tokio::test]
async fn merging_a_customer_moves_its_balance_and_stops_the_old_code() {
    let env = env().await;
    let a = &env.admin;
    let kh1 = env.object("KH1", "customer").await;
    let kh2 = env.object("KH2", "customer").await;
    let kh3 = env.object("KH3", "customer").await;
    let mut s1 = line("131", "511", 1_000_000);
    s1.debit_object = Some(kh1);
    let mut p1 = line("111", "131", 300_000);
    p1.credit_object = Some(kh1);
    let mut s2 = line("131", "511", 200_000);
    s2.debit_object = Some(kh2);
    let mut s3 = line("131", "511", 50_000);
    s3.debit_object = Some(kh3);
    for (d, l) in [
        (date!(2026 - 03 - 01), s1),
        (date!(2026 - 03 - 05), p1),
        (date!(2026 - 03 - 06), s2),
        (date!(2026 - 03 - 10), s3),
    ] {
        env.db
            .save_and_post(a, &voucher("PKT", d, vec![l]), None)
            .await
            .expect("post");
    }
    let before = env.nets().await;
    let s = env.db.ext101h();
    assert!(
        s.merge_object(a, "KH1", &merge("KH2", date!(2026 - 03 - 31), " "))
            .await
            .is_err(),
        "phải có lý do"
    );
    assert!(
        s.merge_object(a, "KH1", &merge("KH1", date!(2026 - 03 - 31), "x"))
            .await
            .is_err(),
        "không gộp vào chính nó"
    );
    let e = s
        .merge_object(a, "KH3", &merge("KH2", date!(2026 - 03 - 01), "Trùng mã"))
        .await
        .unwrap_err();
    assert_eq!(e.code, "merge_has_later_entries");

    let m = s
        .merge_object(a, "KH1", &merge("KH2", date!(2026 - 03 - 31), "Trùng mã"))
        .await
        .expect("merge");
    assert_eq!(m.vouchers.len(), 1);
    assert_eq!(m.moved, 1);
    assert_eq!(close_of(&env, "KH1", date!(2026 - 03 - 31)).await, 0);
    assert_eq!(close_of(&env, "KH2", date!(2026 - 03 - 31)).await, 900_000);
    let after = env.nets().await;
    for k in ["131", "1388", "511", "111"] {
        assert_eq!(
            before.get(k).copied().unwrap_or(0),
            after.get(k).copied().unwrap_or(0),
            "TK {k}"
        );
    }
    let mut again = line("131", "511", 10_000);
    again.debit_object = Some(kh1);
    assert!(
        env.db
            .save_and_post(a, &voucher("PKT", date!(2026 - 03 - 31), vec![again]), None)
            .await
            .is_err()
    );
    assert!(
        s.merge_object(a, "KH1", &merge("KH2", date!(2026 - 03 - 31), "x"))
            .await
            .is_err()
    );
    let log = s.list_merges(a).await.unwrap();
    assert_eq!(log.len(), 1);
    assert_eq!(log[0].from_code, "KH1");
    assert_eq!(log[0].into_code, "KH2");
    env.verify_clean().await;
}

#[tokio::test]
async fn merging_a_supplier_with_a_credit_balance_moves_it_to_the_kept_code() {
    let env = env().await;
    let a = &env.admin;
    let n1 = env.object("NCC1", "supplier").await;
    env.object("NCC2", "supplier").await;
    let mut buy = line("156", "331", 500_000);
    buy.credit_object = Some(n1);
    env.db
        .save_and_post(a, &voucher("PKT", date!(2026 - 02 - 01), vec![buy]), None)
        .await
        .expect("post");
    let m = env
        .db
        .ext101h()
        .merge_object(a, "NCC1", &merge("NCC2", date!(2026 - 02 - 28), "Đổi mã"))
        .await
        .expect("merge");
    assert_eq!(m.moved, 1);
    let snap = env.db.ledger_snapshot().await.unwrap();
    let rows = snap
        .partner_balances(date!(2026 - 01 - 01), date!(2026 - 02 - 28))
        .await
        .unwrap();
    let close = |o: &str| -> i64 {
        rows.iter()
            .filter(|b| b.object_code == o && b.account == "331")
            .map(|b| b.close)
            .sum()
    };
    assert_eq!(close("NCC1"), 0);
    assert_eq!(close("NCC2"), -500_000);
    env.object("NCC3", "supplier").await;
    let m = env
        .db
        .ext101h()
        .merge_object(
            a,
            "NCC3",
            &merge("NCC2", date!(2026 - 02 - 28), "Không dùng"),
        )
        .await
        .expect("merge empty");
    assert!(m.vouchers.is_empty());
    env.verify_clean().await;
}

async fn item(env: &TestEnv, code: &str, unit: &str, method: &str) {
    env.db
        .stock()
        .add_stock_item(
            &env.admin,
            &NewStockItemInput {
                code: code.into(),
                name: format!("Hàng {code}"),
                unit: unit.into(),
                method: method.into(),
                inventory_account: "156".into(),
                cogs_account: "632".into(),
            },
        )
        .await
        .expect("item");
}

async fn receive(env: &TestEnv, code: &str, d: time::Date, qty: &str, amount: i64) {
    env.db
        .stock()
        .stock_receipt(
            &env.admin,
            &StockReceiptInput {
                item: code.into(),
                warehouse: "K1".into(),
                date: d,
                qty: qty.into(),
                amount,
                counter_account: "111".into(),
                object_code: None,
                memo: String::new(),
                inventory_account: None,
            },
            None,
        )
        .await
        .expect("receipt");
}

#[tokio::test]
async fn merging_an_item_moves_its_stock_and_value_to_the_kept_item() {
    let env = env().await;
    let a = &env.admin;
    env.db
        .stock()
        .add_warehouse(
            a,
            &NewWarehouseInput {
                code: "K1".into(),
                name: "Kho chính".into(),
            },
        )
        .await
        .unwrap();
    item(&env, "H1", "cái", "moving_average").await;
    item(&env, "H2", "Cái", "moving_average").await;
    item(&env, "H3", "kg", "moving_average").await;
    receive(&env, "H1", date!(2026 - 01 - 05), "10", 1_000_000).await;
    receive(&env, "H2", date!(2026 - 01 - 06), "5", 600_000).await;
    let s = env.db.ext101h();
    assert!(
        s.merge_item(a, "H1", &merge("H3", date!(2026 - 01 - 31), "x"))
            .await
            .is_err(),
        "khác đơn vị tính"
    );
    let e = s
        .merge_item(a, "H1", &merge("H2", date!(2026 - 01 - 04), "x"))
        .await
        .unwrap_err();
    assert_eq!(e.code, "merge_has_later_entries");
    let m = s
        .merge_item(
            a,
            "H1",
            &merge("H2", date!(2026 - 01 - 31), "Trùng mặt hàng"),
        )
        .await
        .expect("merge");
    assert_eq!(m.moved, 1);
    env.db
        .stock()
        .stock_costing_post(a, date!(2026 - 01 - 31))
        .await
        .expect("costing");
    let rows = env
        .db
        .stock()
        .stock_summary(a, date!(2026 - 01 - 01), date!(2026 - 01 - 31), None, None)
        .await
        .unwrap();
    let h2 = rows.iter().find(|r| r.item == "H2").unwrap();
    assert_eq!(h2.closing_qty, "15");
    assert_eq!(h2.closing_amount, 1_600_000);
    let h1: i64 = rows
        .iter()
        .filter(|r| r.item == "H1")
        .map(|r| r.closing_amount)
        .sum();
    assert_eq!(h1, 0);
    assert!(
        env.db
            .stock()
            .list_stock_items(a)
            .await
            .unwrap()
            .iter()
            .any(|i| i.code == "H1" && !i.active)
    );
    env.verify_clean().await;
}

fn issue_on(code: &str, d: time::Date, qty: &str, debit: Option<&str>) -> StockIssueInput {
    StockIssueInput {
        item: code.into(),
        warehouse: "K1".into(),
        date: d,
        qty: qty.into(),
        memo: String::new(),
        lots: vec![],
        inventory_account: None,
        debit_account: debit.map(Into::into),
    }
}

#[tokio::test]
async fn costing_books_cost_on_each_issue_date_and_uses_the_chosen_debit_account() {
    let env = env().await;
    let a = &env.admin;
    env.db
        .stock()
        .add_warehouse(
            a,
            &NewWarehouseInput {
                code: "K1".into(),
                name: "Kho chính".into(),
            },
        )
        .await
        .unwrap();
    item(&env, "H1", "cái", "moving_average").await;
    receive(&env, "H1", date!(2026 - 01 - 05), "10", 1_000_000).await;
    let st = env.db.stock();
    assert!(
        st.stock_issue(a, &issue_on("H1", date!(2026 - 01 - 10), "1", Some("156")))
            .await
            .is_err()
    );
    assert!(
        st.stock_issue(a, &issue_on("H1", date!(2026 - 01 - 10), "1", Some("642")))
            .await
            .is_err()
    );
    st.stock_issue(a, &issue_on("H1", date!(2026 - 01 - 10), "3", None))
        .await
        .expect("issue 1");
    st.stock_issue(a, &issue_on("H1", date!(2026 - 01 - 20), "2", Some("6422")))
        .await
        .expect("issue 2");
    let before = env.nets().await;
    st.stock_costing_post(a, date!(2026 - 01 - 31))
        .await
        .expect("costing");
    let runs = st.stock_costing_runs(a).await.unwrap();
    assert_eq!(runs.len(), 2, "mỗi ngày xuất một chứng từ giá vốn");
    assert_eq!(runs[0].date, "2026-01-10");
    assert_eq!(runs[0].total_cost, 300_000);
    assert_eq!(runs[1].date, "2026-01-20");
    assert_eq!(runs[1].total_cost, 200_000);
    let after = env.nets().await;
    let d = |k: &str| after.get(k).copied().unwrap_or(0) - before.get(k).copied().unwrap_or(0);
    assert_eq!(d("632"), 300_000);
    assert_eq!(d("6422"), 200_000);
    assert_eq!(d("156"), -500_000);
    let last = vab_domain::VoucherId::from_uuid(runs[1].voucher_id.parse().expect("uuid"));
    st.stock_cancel_costing(
        a,
        last,
        &StockCancelInput {
            reason: "Tính lại".into(),
            date: None,
        },
    )
    .await
    .expect("cancel");
    st.stock_costing_post(a, date!(2026 - 01 - 31))
        .await
        .expect("again");
    let runs = st.stock_costing_runs(a).await.unwrap();
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[1].date, "2026-01-20");
    env.verify_clean().await;
}

async fn k1_k2(env: &TestEnv) {
    for (code, name) in [("K1", "Kho chính"), ("K2", "Kho phụ")] {
        env.db
            .stock()
            .add_warehouse(
                &env.admin,
                &NewWarehouseInput {
                    code: code.into(),
                    name: name.into(),
                },
            )
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn cancelling_a_receipt_reverses_it_on_the_receipt_date_so_stock_and_ledger_agree() {
    let env = env().await;
    let a = &env.admin;
    k1_k2(&env).await;
    item(&env, "H1", "cái", "moving_average").await;
    let st = env.db.stock();
    let r = st
        .stock_receipt(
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
    let e = st
        .stock_cancel_receipt(
            a,
            r.id,
            &StockCancelInput {
                reason: "nhập nhầm".into(),
                date: Some(date!(2026 - 01 - 20)),
            },
        )
        .await
        .expect_err("other date");
    assert_eq!(e.code, "cancel_date_fixed");
    st.stock_cancel_receipt(
        a,
        r.id,
        &StockCancelInput {
            reason: "nhập nhầm".into(),
            date: None,
        },
    )
    .await
    .expect("cancel");
    for d in [date!(2026 - 01 - 10), date!(2026 - 01 - 31)] {
        let rec = st.stock_reconciliation(a, d).await.expect("recon");
        assert!(rec.iter().all(|x| x.difference == 0), "{d}: {rec:?}");
    }
    assert_eq!(env.nets().await.get("156").copied().unwrap_or(0), 0);
}

#[tokio::test]
async fn sending_an_issue_or_transfer_slip_twice_with_one_key_writes_it_once() {
    let env = env().await;
    let a = &env.admin;
    k1_k2(&env).await;
    item(&env, "H1", "cái", "moving_average").await;
    receive(&env, "H1", date!(2026 - 01 - 05), "10", 1_000_000).await;
    let st = env.db.stock();
    let slip = StockIssueSlipInput {
        warehouse: "K1".into(),
        date: date!(2026 - 01 - 10),
        memo: String::new(),
        debit_account: None,
        dims: Default::default(),
        lines: vec![StockSlipLineInput {
            item: "H1".into(),
            qty: "2".into(),
            amount: None,
            memo: String::new(),
            lots: vec![],
            inventory_account: None,
            debit_account: None,
        }],
    };
    let one = st
        .stock_issue_slip(a, &slip, Some("x-1"))
        .await
        .expect("issue");
    let two = st
        .stock_issue_slip(a, &slip, Some("x-1"))
        .await
        .expect("retry");
    assert_eq!(one.moves[0].id, two.moves[0].id);
    let t = StockTransferSlipInput {
        from_warehouse: "K1".into(),
        to_warehouse: "K2".into(),
        date: date!(2026 - 01 - 11),
        memo: String::new(),
        lines: vec![StockSlipLineInput {
            item: "H1".into(),
            qty: "3".into(),
            amount: None,
            memo: String::new(),
            lots: vec![],
            inventory_account: None,
            debit_account: None,
        }],
    };
    let t1 = st
        .stock_transfer_slip(a, &t, Some("x-1"))
        .await
        .expect("transfer");
    let t2 = st
        .stock_transfer_slip(a, &t, Some("x-1"))
        .await
        .expect("retry");
    assert_eq!(t1.transfers[0].out_move_id, t2.transfers[0].out_move_id);
    assert_eq!(t2.transfers[0].to_warehouse, "K2");
    st.stock_issue_slip(a, &slip, None).await.expect("again");
    let card = st
        .stock_summary(
            a,
            date!(2026 - 01 - 01),
            date!(2026 - 01 - 31),
            Some("H1"),
            Some("K1"),
        )
        .await
        .expect("summary");
    let k1: f64 = card
        .iter()
        .filter(|r| r.item == "H1" && r.warehouse == "K1")
        .map(|r| r.closing_qty.parse::<f64>().unwrap())
        .sum();
    assert_eq!(k1, 3.0);
}
