use time::macros::date;
use vab_app::input::OpeningLineInput;
use vab_domain::workflow::WorkflowAction;
use vab_reports::books::*;
use vab_testkit::*;

fn opening(
    account: vab_domain::AccountId,
    side: &str,
    amount: i64,
    object: Option<vab_domain::ObjectId>,
) -> OpeningLineInput {
    OpeningLineInput {
        account,
        side: side.into(),
        amount,
        object_id: object,
        currency: None,
        original: None,
        rate: None,
    }
}

async fn books_fixture(env: &TestEnv) -> (vab_domain::ObjectId, vab_domain::ObjectId) {
    let a = env.object("KH-A", "customer").await;
    let b = env.object("KH-B", "customer").await;
    let (a111, a131, a4118) = (
        env.account("111").await,
        env.account("131").await,
        env.account("4118").await,
    );
    env.db
        .closing_ops()
        .set_opening(
            &env.admin,
            &[
                opening(a111, "debit", 5_000_000, None),
                opening(a131, "debit", 2_000_000, Some(a)),
                opening(a4118, "credit", 7_000_000, None),
            ],
        )
        .await
        .expect("opening");
    let mut collect = line("111", "131", 1_000_000);
    collect.credit_object = Some(a);
    env.db
        .save_and_post(
            &env.admin,
            &voucher("PT", date!(2026 - 03 - 02), vec![collect]),
            None,
        )
        .await
        .expect("PT");
    let mut sale = line("131", "511", 3_000_000);
    sale.debit_object = Some(a);
    env.db
        .save_and_post(
            &env.admin,
            &voucher("PKT", date!(2026 - 03 - 05), vec![sale]),
            None,
        )
        .await
        .expect("sale");
    env.db
        .save_and_post(
            &env.admin,
            &voucher(
                "PC",
                date!(2026 - 03 - 09),
                vec![line("6428", "111", 500_000)],
            ),
            None,
        )
        .await
        .expect("PC");
    (a, b)
}

#[tokio::test]
async fn trial_balance_columns_balance_and_opening_is_not_turnover() {
    let env = env().await;
    books_fixture(&env).await;
    let tb = trial_balance(
        &env.db,
        date!(2026 - 03 - 01),
        date!(2026 - 03 - 31),
        None,
        BookOptions::default(),
    )
    .await
    .unwrap();
    assert!(tb.balanced, "totals: {:?}", tb.totals);
    let t = &tb.totals;
    assert_eq!((t.open_debit, t.open_credit), (7_000_000, 7_000_000));
    assert_eq!((t.period_debit, t.period_credit), (4_500_000, 4_500_000));
    assert_eq!(t.close_debit, t.close_credit);
    assert_eq!(t.close_debit, 10_000_000);
    let row = |code: &str| {
        tb.rows
            .iter()
            .find(|r| r.code == code)
            .unwrap_or_else(|| panic!("row {code}"))
            .amounts
            .clone()
    };
    let r131 = row("131");
    assert_eq!(
        (
            r131.open_debit,
            r131.period_debit,
            r131.period_credit,
            r131.close_debit
        ),
        (2_000_000, 3_000_000, 1_000_000, 4_000_000)
    );
    assert_eq!(row("111").close_debit, 5_500_000);
    assert_eq!(row("4118").close_credit, 7_000_000);
    assert_eq!(row("642").period_debit, 500_000);
    assert_eq!(row("6428").period_debit, 500_000);
    let l1 = trial_balance(
        &env.db,
        date!(2026 - 03 - 01),
        date!(2026 - 03 - 31),
        Some(1),
        BookOptions::default(),
    )
    .await
    .unwrap();
    assert!(l1.rows.iter().all(|r| r.level == 1));
    assert_eq!(l1.totals, tb.totals);
    env.verify_clean().await;
}

#[tokio::test]
async fn a_month_later_the_closing_becomes_the_opening() {
    let env = env().await;
    books_fixture(&env).await;
    let april = trial_balance(
        &env.db,
        date!(2026 - 04 - 01),
        date!(2026 - 04 - 30),
        None,
        BookOptions::default(),
    )
    .await
    .unwrap();
    assert!(april.balanced);
    let r111 = april.rows.iter().find(|r| r.code == "111").unwrap();
    assert_eq!(
        (
            r111.amounts.open_debit,
            r111.amounts.period_debit,
            r111.amounts.close_debit
        ),
        (5_500_000, 0, 5_500_000)
    );
}

#[tokio::test]
async fn journal_ledger_and_detail_agree_with_the_trial_balance() {
    let env = env().await;
    let (a, _) = books_fixture(&env).await;
    let (from, to) = (date!(2026 - 03 - 01), date!(2026 - 03 - 31));
    let j = general_journal(&env.db, from, to, BookOptions::default())
        .await
        .unwrap();
    assert_eq!(
        j.total_debit, j.total_credit,
        "S03a: total debit = total credit"
    );
    assert_eq!(j.total_debit, 4_500_000);
    assert!(
        j.rows
            .windows(2)
            .all(|w| (w[0].posting_date.as_str(), w[0].entry_no)
                <= (w[1].posting_date.as_str(), w[1].entry_no))
    );

    let tb = trial_balance(&env.db, from, to, None, BookOptions::default())
        .await
        .unwrap();
    for code in ["111", "131", "511", "642"] {
        let gl = general_ledger(&env.db, code, from, to, BookOptions::default())
            .await
            .unwrap();
        let row = tb.rows.iter().find(|r| r.code == code).unwrap();
        assert_eq!(
            (gl.open_debit, gl.open_credit),
            (row.amounts.open_debit, row.amounts.open_credit),
            "{code} opening"
        );
        assert_eq!(
            (gl.period_debit, gl.period_credit),
            (row.amounts.period_debit, row.amounts.period_credit),
            "{code} turnover"
        );
        assert_eq!(
            (gl.close_debit, gl.close_credit),
            (row.amounts.close_debit, row.amounts.close_credit),
            "{code} closing"
        );
    }
    let gl111 = general_ledger(&env.db, "111", from, to, BookOptions::default())
        .await
        .unwrap();
    assert!(
        gl111
            .rows
            .iter()
            .any(|r| r.contra_code.as_deref() == Some("131")),
        "ledger lines carry the contra account"
    );

    let detail = detail_ledger(&env.db, "131", None, from, to, BookOptions::default())
        .await
        .unwrap();
    assert_eq!(detail.len(), 1);
    assert_eq!(detail[0].object_code, "KH-A");
    assert!(
        detail[0].rows.iter().all(|r| r.contra_code.is_some()),
        "detail lines carry the contra account (S31-DN)"
    );
    assert_eq!(
        (detail[0].opening, detail[0].closing),
        (2_000_000, 4_000_000)
    );
    let total: i64 = detail.iter().map(|d| d.closing).sum();
    assert_eq!(
        total,
        tb.rows
            .iter()
            .find(|r| r.code == "131")
            .unwrap()
            .amounts
            .close_debit,
        "S38 total = account balance"
    );
    let _ = a;
}

#[tokio::test]
async fn voided_pairs_are_hidden_by_default() {
    let env = env().await;
    let v = env
        .db
        .save_and_post(
            &env.admin,
            &voucher(
                "PC",
                date!(2026 - 03 - 09),
                vec![line("6428", "111", 700_000)],
            ),
            None,
        )
        .await
        .unwrap();
    env.db
        .voucher_action(
            &env.admin,
            v.voucher.id,
            WorkflowAction::Unpost,
            "nhập nhầm",
            None,
        )
        .await
        .unwrap();
    let (from, to) = (date!(2026 - 03 - 01), date!(2026 - 03 - 31));
    let hidden = general_journal(&env.db, from, to, BookOptions::default())
        .await
        .unwrap();
    assert!(hidden.rows.is_empty());
    let shown = general_journal(
        &env.db,
        from,
        to,
        BookOptions {
            include_voided: true,
        },
    )
    .await
    .unwrap();
    assert_eq!(shown.rows.len(), 4);
    assert_eq!(shown.total_debit, shown.total_credit);
    let tb = trial_balance(&env.db, from, to, None, BookOptions::default())
        .await
        .unwrap();
    assert!(tb.rows.is_empty() && tb.balanced);
}

#[tokio::test]
async fn both_nature_accounts_show_each_customers_side() {
    let env = env().await;
    let a = env.object("KH-A", "customer").await;
    let b = env.object("KH-B", "customer").await;
    let mut debtor = line("131", "511", 800_000);
    debtor.debit_object = Some(a);
    let mut prepaid = line("111", "131", 300_000);
    prepaid.credit_object = Some(b);
    env.db
        .save_and_post(
            &env.admin,
            &voucher("PKT", date!(2026 - 03 - 02), vec![debtor]),
            None,
        )
        .await
        .unwrap();
    env.db
        .save_and_post(
            &env.admin,
            &voucher("PT", date!(2026 - 03 - 03), vec![prepaid]),
            None,
        )
        .await
        .unwrap();
    let tb = trial_balance(
        &env.db,
        date!(2026 - 03 - 01),
        date!(2026 - 03 - 31),
        None,
        BookOptions::default(),
    )
    .await
    .unwrap();
    let r = &tb.rows.iter().find(|r| r.code == "131").unwrap().amounts;
    assert_eq!(
        (r.close_debit, r.close_credit),
        (800_000, 300_000),
        "KH-A owes, KH-B paid in advance: not netted"
    );
    assert!(tb.balanced);
}
