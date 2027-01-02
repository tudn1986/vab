use crate::stock_docs::{line, setup, slip, why};
use time::macros::date;
use vab_app::stock_doc::*;

fn row(item: &str, counted: &str) -> StockCountLineInput {
    StockCountLineInput {
        item: item.into(),
        inventory_account: None,
        counted_qty: counted.into(),
        poor_qty: String::new(),
        lost_qty: String::new(),
        gain_amount: None,
        note: String::new(),
    }
}

fn count(d: time::Date, lines: Vec<StockCountLineInput>) -> StockCountInput {
    StockCountInput {
        doc_no: None,
        date: d,
        warehouse: "K1".into(),
        purpose: "Kiểm kê cuối tháng".into(),
        conclusion: String::new(),
        members: vec![
            CountMember {
                name: "Lan".into(),
                title: "Kế toán trưởng".into(),
                role: "Trưởng ban".into(),
            },
            CountMember::default(),
        ],
        lines,
        version: None,
    }
}

fn settle(side: &str, account: &str, amount: i64) -> CountResolutionLine {
    CountResolutionLine {
        side: side.into(),
        account: account.into(),
        amount,
        object_code: None,
        memo: String::new(),
    }
}

#[tokio::test]
async fn a_count_is_processed_after_the_day_it_was_taken_and_its_differences_are_settled() {
    let env = setup().await;
    let a = &env.admin;
    let s = env.db.stock_doc();
    let mut r = slip(
        "receipt",
        "NK_KHAC",
        date!(2026 - 01 - 05),
        vec![
            line("H1", "10", Some(1_000_000)),
            line("H2", "10", Some(2_000_000)),
        ],
    );
    r.account = Some("111".into());
    s.stock_doc_create(a, &r, None).await.expect("receipt");
    s.stock_doc_create(
        a,
        &slip(
            "issue",
            "XK_BAN",
            date!(2026 - 02 - 03),
            vec![line("H1", "3", None)],
        ),
        None,
    )
    .await
    .expect("issue");

    let sheet = s
        .stock_count_sheet(a, date!(2026 - 01 - 31), "K1")
        .await
        .unwrap();
    assert_eq!(
        sheet
            .iter()
            .map(|l| (l.item.as_str(), l.book_qty.as_str(), l.book_amount))
            .collect::<Vec<_>>(),
        [("H1", "10", 1_000_000), ("H2", "10", 2_000_000)]
    );

    let v = s
        .stock_count_create(
            a,
            &count(date!(2026 - 01 - 31), vec![row("H1", "8"), row("H2", "11")]),
        )
        .await
        .expect("draft");
    assert_eq!(
        (v.doc_no.as_str(), v.status.as_str(), v.members.len()),
        ("KK2026-00001", "draft", 1)
    );
    assert_eq!(
        v.lines
            .iter()
            .map(|l| (l.diff_qty.as_str(), l.diff_amount))
            .collect::<Vec<_>>(),
        [("-2", -200_000), ("1", 200_000)]
    );
    let p = s.stock_count_process(a, v.id).await.expect("process");
    assert_eq!(
        (p.status.as_str(), p.gain_value, p.loss_uncosted),
        ("processed", 200_000, 1)
    );
    assert_eq!(env.nets().await["3381"], -200_000);
    assert_eq!(
        s.stock_count_update(a, v.id, &count(date!(2026 - 01 - 31), vec![row("H1", "9")]))
            .await
            .unwrap_err()
            .code,
        "count_not_draft"
    );

    let q = |lines| CountResolutionInput {
        date: date!(2026 - 02 - 05),
        decision: "QĐ 05/2026".into(),
        lines,
    };
    assert_eq!(
        s.stock_count_resolve(a, v.id, &q(vec![settle("loss", "632", 1)]))
            .await
            .unwrap_err()
            .code,
        "issue_uncosted"
    );
    env.db
        .stock()
        .stock_costing_post(a, date!(2026 - 02 - 28))
        .await
        .expect("costing");
    assert_eq!(env.nets().await["1381"], 200_000);
    assert_eq!(
        s.stock_count_resolve(a, v.id, &q(vec![settle("loss", "632", 200_001)]))
            .await
            .unwrap_err()
            .code,
        "over_resolved"
    );
    let done = s
        .stock_count_resolve(
            a,
            v.id,
            &q(vec![
                settle("loss", "632", 200_000),
                settle("gain", "711", 200_000),
            ]),
        )
        .await
        .expect("resolve");
    assert_eq!((done.loss_resolved, done.gain_resolved), (200_000, 200_000));
    let n = env.nets().await;
    assert_eq!(
        (
            n.get("1381").copied().unwrap_or(0),
            n.get("3381").copied().unwrap_or(0),
            n["711"]
        ),
        (0, 0, -200_000)
    );

    assert_eq!(
        s.stock_count_reopen(a, v.id, &why("đếm sai"))
            .await
            .unwrap_err()
            .code,
        "count_resolved"
    );
    s.stock_count_unresolve(a, v.id, done.resolutions[0].id, &why("đếm sai"))
        .await
        .expect("unresolve");
    assert_eq!(
        s.stock_count_reopen(a, v.id, &why("đếm sai"))
            .await
            .unwrap_err()
            .code,
        "issue_costed"
    );
    s.stock_costing_redo(
        a,
        &CostingRedoInput {
            from: date!(2026 - 01 - 31),
            to: None,
            reason: "sửa kiểm kê".into(),
            preview: false,
        },
    )
    .await
    .expect("undo costing");
    let o = s
        .stock_count_reopen(a, v.id, &why("đếm sai"))
        .await
        .expect("reopen");
    assert_eq!((o.status.as_str(), o.gain_value), ("draft", 0));
    assert_eq!(env.nets().await.get("3381").copied().unwrap_or(0), 0);
    s.stock_count_cancel(a, v.id, &why(""))
        .await
        .expect("cancel");
    env.verify_clean().await;
}

#[tokio::test]
async fn a_count_stops_when_the_book_quantity_changed_or_a_new_item_has_no_value() {
    let env = setup().await;
    let a = &env.admin;
    let s = env.db.stock_doc();
    let mut r = slip(
        "receipt",
        "NK_KHAC",
        date!(2026 - 01 - 05),
        vec![line("H1", "10", Some(1_000_000))],
    );
    r.account = Some("111".into());
    s.stock_doc_create(a, &r, None).await.expect("receipt");
    let v = s
        .stock_count_create(
            a,
            &count(date!(2026 - 01 - 31), vec![row("H1", "10"), row("H2", "1")]),
        )
        .await
        .expect("draft");
    s.stock_doc_create(a, &r, None).await.expect("late receipt");
    assert_eq!(
        s.stock_count_process(a, v.id).await.unwrap_err().code,
        "count_book_changed"
    );
    let v = s
        .stock_count_update(
            a,
            v.id,
            &count(date!(2026 - 01 - 31), vec![row("H1", "20"), row("H2", "1")]),
        )
        .await
        .expect("refresh");
    let e = s.stock_count_process(a, v.id).await.unwrap_err();
    assert!(e.message_vi.contains("H2"), "{}", e.message_vi);
    let mut h2 = row("H2", "1");
    h2.gain_amount = Some(150_000);
    s.stock_count_update(
        a,
        v.id,
        &count(date!(2026 - 01 - 31), vec![row("H1", "20"), h2]),
    )
    .await
    .expect("value");
    let p = s.stock_count_process(a, v.id).await.expect("process");
    assert_eq!(p.gain_value, 150_000);
    let mut bad = row("H1", "5");
    bad.poor_qty = "6".into();
    assert!(
        s.stock_count_create(a, &count(date!(2026 - 01 - 31), vec![bad]))
            .await
            .is_err()
    );
}
