use crate::stock_docs::{line, setup, slip, why};
use time::macros::date;
use vab_app::stock_doc::*;
use vab_app::trade::*;
use vab_testkit::*;

fn redo(from: time::Date, to: Option<&str>, preview: bool) -> CostingRedoInput {
    CostingRedoInput {
        from,
        to: to.map(str::to_owned),
        reason: "nhập bổ sung phiếu cũ".into(),
        preview,
    }
}

async fn receive(env: &TestEnv, d: time::Date, item: &str, qty: &str, amount: i64) {
    let mut r = slip("receipt", "NK_KHAC", d, vec![line(item, qty, Some(amount))]);
    r.account = Some("111".into());
    env.db
        .stock_doc()
        .stock_doc_create(&env.admin, &r, None)
        .await
        .expect("receipt");
}

async fn issue(env: &TestEnv, d: time::Date, item: &str, qty: &str) -> StockDocView {
    env.db
        .stock_doc()
        .stock_doc_create(
            &env.admin,
            &slip("issue", "XK_BAN", d, vec![line(item, qty, None)]),
            None,
        )
        .await
        .expect("issue")
}

#[tokio::test]
async fn a_late_receipt_is_answered_by_recosting_from_its_date_all_or_nothing() {
    let env = setup().await;
    let a = &env.admin;
    let s = env.db.stock_doc();
    receive(&env, date!(2026 - 01 - 02), "H1", "10", 1_000_000).await;
    let x1 = issue(&env, date!(2026 - 01 - 03), "H1", "2").await;
    let x2 = issue(&env, date!(2026 - 01 - 20), "H1", "4").await;
    env.db
        .stock()
        .stock_costing_post(a, date!(2026 - 01 - 31))
        .await
        .expect("costing");
    assert_eq!(env.nets().await["632"], 600_000);

    let id = x2.head.id.unwrap();
    let e = s.stock_doc_unpost(a, id, &why("sai")).await.unwrap_err();
    assert_eq!(e.code, "issue_costed");

    receive(&env, date!(2026 - 01 - 10), "H1", "8", 1_600_000).await;
    issue(&env, date!(2026 - 01 - 25), "H1", "1").await;
    let e = env
        .db
        .stock()
        .stock_costing_post(a, date!(2026 - 01 - 31))
        .await
        .unwrap_err();
    assert_eq!(e.code, "costing_changed");
    assert!(e.message_vi.contains("Tính lại giá"), "{}", e.message_vi);

    let before = env.nets().await;
    let p = s
        .stock_costing_redo(a, &redo(date!(2026 - 01 - 10), Some("2026-01-31"), true))
        .await
        .expect("preview");
    assert_eq!(env.nets().await, before, "xem trước không ghi gì");
    assert_eq!((p.vouchers_cancelled, p.moves_reset), (1, 1));
    assert_eq!(
        (p.changes[0].old_cost, p.changes[0].new_cost),
        (400_000, Some(600_000))
    );
    assert_eq!(p.changes[0].doc_no, x2.head.doc_no);

    let r = s
        .stock_costing_redo(a, &redo(date!(2026 - 01 - 10), Some("2026-01-31"), false))
        .await
        .expect("redo");
    assert_eq!((r.old_total, r.new_total), (p.old_total, p.new_total));
    assert_eq!(env.nets().await["632"], 200_000 + 600_000 + 150_000);
    let k = x1.head.key;
    assert_eq!(
        s.stock_doc_get(a, &k).await.unwrap().head.amount,
        Some(200_000)
    );

    let u = s
        .stock_costing_redo(a, &redo(date!(2026 - 01 - 01), None, false))
        .await
        .expect("undo");
    assert_eq!(
        (u.vouchers_cancelled, u.moves_reset, u.new_total),
        (3, 3, 0)
    );
    assert_eq!(env.nets().await.get("632").copied().unwrap_or(0), 0);
    s.stock_doc_unpost(a, id, &why("sai"))
        .await
        .expect("unpost");
    let e = s
        .stock_costing_redo(
            a,
            &CostingRedoInput {
                reason: " ".into(),
                ..redo(date!(2026 - 01 - 01), None, false)
            },
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "reason_required");
    env.verify_clean().await;
}

#[tokio::test]
async fn costing_can_be_run_for_chosen_items_and_transfers_without_a_voucher_are_reset_too() {
    let env = setup().await;
    let a = &env.admin;
    let s = env.db.stock_doc();
    receive(&env, date!(2026 - 01 - 02), "H1", "10", 1_000_000).await;
    receive(&env, date!(2026 - 01 - 02), "H2", "10", 2_000_000).await;
    issue(&env, date!(2026 - 01 - 05), "H1", "1").await;
    s.stock_doc_create(
        a,
        &slip(
            "transfer",
            "CK_KHO",
            date!(2026 - 01 - 06),
            vec![line("H2", "5", None)],
        ),
        None,
    )
    .await
    .expect("transfer");
    let r = s
        .stock_costing_post_items(a, date!(2026 - 01 - 31), &["H1".into()])
        .await
        .expect("H1 only");
    assert_eq!((r.issues_costed, r.total_cost), (1, 100_000));
    let left = s
        .stock_costing_lines(a, date!(2026 - 01 - 31), &[])
        .await
        .unwrap();
    assert_eq!(
        left.iter().map(|l| l.item.as_str()).collect::<Vec<_>>(),
        ["H2"]
    );
    env.db
        .stock()
        .stock_costing_post(a, date!(2026 - 01 - 31))
        .await
        .expect("H2 transfer");
    assert!(
        s.stock_costing_lines(a, date!(2026 - 01 - 31), &[])
            .await
            .unwrap()
            .is_empty()
    );
    let u = s
        .stock_costing_redo(a, &redo(date!(2026 - 01 - 06), None, false))
        .await
        .expect("undo");
    assert_eq!((u.vouchers_cancelled, u.moves_reset), (0, 1));
    assert_eq!(
        s.stock_costing_lines(a, date!(2026 - 01 - 31), &[])
            .await
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test]
async fn a_purchase_return_at_the_suppliers_price_does_not_stop_costing() {
    let env = setup().await;
    let a = &env.admin;
    env.object("NCC1", "supplier").await;
    receive(&env, date!(2026 - 01 - 02), "H1", "10", 1_000_000).await;
    receive(&env, date!(2026 - 01 - 03), "H1", "10", 1_200_000).await;
    env.db
        .trade_adjust()
        .post_trade_adjust(
            a,
            &AdjustInput::new(
                date!(2026 - 01 - 04),
                "purchase_return".into(),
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
                    description: String::new(),
                    amount: 600_000,
                    vat_code: Some("10".into()),
                    account: None,
                    item: Some("H1".into()),
                    warehouse: Some("K1".into()),
                    qty: Some("5".into()),
                    cost: None,
                }],
            ),
            None,
        )
        .await
        .expect("return");
    issue(&env, date!(2026 - 01 - 10), "H1", "3").await;
    let r = env
        .db
        .stock()
        .stock_costing_post(a, date!(2026 - 01 - 31))
        .await
        .expect("costing");
    assert_eq!(r.total_cost, 320_000);
    for x in env
        .db
        .stock()
        .stock_reconciliation(a, date!(2026 - 01 - 31))
        .await
        .unwrap()
    {
        assert_eq!(x.difference, 0);
    }
    let u = env
        .db
        .stock_doc()
        .stock_costing_redo(a, &redo(date!(2026 - 01 - 01), Some("2026-01-31"), false))
        .await
        .expect("redo");
    assert!(u.changes.is_empty());
    let list = env
        .db
        .stock_doc()
        .stock_docs(a, date!(2026 - 01 - 04), date!(2026 - 01 - 04), None)
        .await
        .unwrap();
    assert_eq!(
        (list[0].source.as_str(), list[0].amount),
        ("return", Some(600_000))
    );
}

#[tokio::test]
async fn the_provision_books_only_the_difference_and_reverses_when_prices_recover() {
    let env = setup().await;
    let a = &env.admin;
    let s = env.db.stock_doc();
    receive(&env, date!(2026 - 01 - 02), "H1", "10", 1_000_000).await;
    receive(&env, date!(2026 - 01 - 02), "H2", "10", 2_000_000).await;
    let run = |d: time::Date, h1: i64| ProvisionInput {
        as_of: d,
        account: None,
        expense: None,
        memo: String::new(),
        lines: vec![
            ProvisionLineInput {
                item: "H1".into(),
                nrv_unit: Some(h1),
                note: "báo giá".into(),
            },
            ProvisionLineInput {
                item: "H2".into(),
                nrv_unit: None,
                note: String::new(),
            },
        ],
    };
    let v = s
        .stock_provision_post(a, &run(date!(2026 - 01 - 31), 70_000))
        .await
        .expect("first");
    assert_eq!(
        (v.required, v.previous, v.difference),
        (300_000, 0, 300_000)
    );
    assert_eq!(env.nets().await["2294"], -300_000);
    let sheet = s
        .stock_provision_sheet(a, date!(2026 - 02 - 28), None)
        .await
        .unwrap();
    assert_eq!(
        (sheet.previous, sheet.lines[0].nrv_unit),
        (300_000, Some(70_000))
    );
    let v2 = s
        .stock_provision_post(a, &run(date!(2026 - 02 - 28), 90_000))
        .await
        .expect("second");
    assert_eq!(v2.difference, -200_000);
    assert_eq!(env.nets().await["632"], 100_000);
    assert_eq!(
        s.stock_provision_cancel(a, v.id.unwrap(), &why("x"))
            .await
            .unwrap_err()
            .code,
        "not_latest_provision"
    );
    s.stock_provision_cancel(a, v2.id.unwrap(), &why("nhầm"))
        .await
        .expect("cancel");
    assert_eq!(env.nets().await["632"], 300_000);
    env.verify_clean().await;
}

#[tokio::test]
async fn aging_reads_the_newest_receipts_first() {
    let env = setup().await;
    receive(&env, date!(2026 - 01 - 01), "H1", "10", 1_000_000).await;
    receive(&env, date!(2026 - 05 - 20), "H1", "4", 400_000).await;
    issue(&env, date!(2026 - 02 - 01), "H1", "5").await;
    let r = env
        .db
        .stock_doc()
        .stock_aging(&env.admin, date!(2026 - 06 - 01), None)
        .await
        .unwrap();
    assert_eq!(r[0].buckets, ["4", "0", "5", "0", "0"]);
    assert_eq!((r[0].idle_days, r[0].amount), (120, 900_000));
}
