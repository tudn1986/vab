use time::macros::date;
use vab_app::bank::*;
use vab_testkit::*;

fn line(d: time::Date, desc: &str, reference: &str, amount: i64) -> BankLineInput {
    BankLineInput {
        date: d,
        description: desc.into(),
        reference: reference.into(),
        amount,
    }
}

async fn post(env: &TestEnv, d: time::Date, debit: &str, credit: &str, amount: i64) {
    env.db
        .save_and_post(
            &env.admin,
            &voucher("PKT", d, vec![line_of(debit, credit, amount)]),
            None,
        )
        .await
        .expect("voucher");
}

fn line_of(debit: &str, credit: &str, amount: i64) -> vab_app::input::VoucherLineInput {
    vab_testkit::line(debit, credit, amount)
}

#[tokio::test]
async fn statement_lines_match_the_ledger_by_amount_and_date() {
    let env = env().await;
    let a = &env.admin;
    post(&env, date!(2026 - 03 - 05), "112", "111", 1_000_000).await;
    post(&env, date!(2026 - 03 - 10), "621", "112", 300_000).await;
    post(&env, date!(2026 - 03 - 20), "6428", "112", 50_000).await;
    let input = BankImportInput {
        account: "112".into(),
        currency: String::new(),
        lines: vec![
            line(date!(2026 - 03 - 06), "Nộp tiền", "FT01", 1_000_000),
            line(date!(2026 - 03 - 10), "Chi", "FT02", -300_000),
            line(date!(2026 - 03 - 31), "Phí", "FT03", -20_000),
        ],
    };
    let r = env.db.bank().bank_import(a, &input).await.unwrap();
    assert_eq!((r.imported, r.skipped), (3, 0));
    let again = env.db.bank().bank_import(a, &input).await.unwrap();
    assert_eq!((again.imported, again.skipped), (0, 3));

    let n = env
        .db
        .bank()
        .bank_auto_match(
            a,
            &BankAutoInput {
                account: "112".into(),
                currency: String::new(),
                from: date!(2026 - 03 - 01),
                to: date!(2026 - 03 - 31),
                days: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(n, 2);
    let v = env
        .db
        .bank()
        .bank_view(a, "112", "", date!(2026 - 03 - 01), date!(2026 - 03 - 31))
        .await
        .unwrap();
    assert_eq!(v.statement.len(), 3);
    assert_eq!(v.book.len(), 3);
    assert_eq!(v.stmt_unmatched, -20_000);
    assert_eq!(v.book_unmatched, -50_000);
    assert_eq!(v.book_balance, 650_000);
    assert!(v.statement[0].entry_no.is_some() && v.statement[0].voucher_no.is_some());

    let fee = v.statement.iter().find(|s| s.amount == -20_000).unwrap().id;
    let b = v.book.iter().find(|b| b.amount == -50_000).unwrap();
    let e = env
        .db
        .bank()
        .bank_match(
            a,
            &BankMatchInput {
                stmt_id: fee,
                entry_no: b.entry_no,
                line_no: b.line_no,
            },
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "bank_amount_mismatch");
    let first = v.statement[0].id;
    assert!(env.db.bank().bank_delete(a, first).await.is_err());
    env.db.bank().bank_unmatch(a, first).await.unwrap();
    assert!(env.db.bank().bank_delete(a, first).await.is_ok());
    env.db.bank().bank_delete(a, fee).await.unwrap();
    assert!(env.db.bank().bank_unmatch(a, fee).await.is_err());
}

#[tokio::test]
async fn auto_match_does_not_use_one_ledger_line_twice_and_respects_the_day_window() {
    let env = env().await;
    let a = &env.admin;
    post(&env, date!(2026 - 03 - 05), "112", "111", 500_000).await;
    env.db
        .bank()
        .bank_import(
            a,
            &BankImportInput {
                account: "112".into(),
                currency: String::new(),
                lines: vec![
                    line(date!(2026 - 03 - 05), "A", "R1", 500_000),
                    line(date!(2026 - 03 - 15), "B", "R2", 500_000),
                ],
            },
        )
        .await
        .unwrap();
    let n = env
        .db
        .bank()
        .bank_auto_match(
            a,
            &BankAutoInput {
                account: "112".into(),
                currency: String::new(),
                from: date!(2026 - 03 - 01),
                to: date!(2026 - 03 - 31),
                days: Some(3),
            },
        )
        .await
        .unwrap();
    assert_eq!(n, 1);
    let v = env
        .db
        .bank()
        .bank_view(a, "112", "", date!(2026 - 03 - 01), date!(2026 - 03 - 31))
        .await
        .unwrap();
    assert_eq!(v.stmt_unmatched, 500_000);
    assert_eq!(v.book_unmatched, 0);
    assert!(
        env.db
            .bank()
            .bank_import(
                a,
                &BankImportInput {
                    account: "9999".into(),
                    currency: String::new(),
                    lines: vec![line(date!(2026 - 03 - 01), "x", "", 1)]
                }
            )
            .await
            .is_err()
    );
    env.verify_clean().await;
}
