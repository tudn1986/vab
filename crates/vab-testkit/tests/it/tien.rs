use time::Date;
use time::macros::date;
use vab_app::advance::LineInvoice;
use vab_app::bank::*;
use vab_app::cash_forecast::*;
use vab_app::loans::*;
use vab_domain::workflow::WorkflowAction;
use vab_testkit::*;

const FROM: Date = date!(2026 - 03 - 01);
const TO: Date = date!(2026 - 03 - 31);
const M: i64 = 1_000_000;

fn stmt(d: Date, desc: &str, amount: i64) -> BankLineInput {
    BankLineInput {
        date: d,
        description: desc.into(),
        reference: String::new(),
        amount,
    }
}

async fn import(env: &TestEnv, currency: &str, lines: Vec<BankLineInput>) -> BankRecView {
    env.db
        .bank()
        .bank_import(
            &env.admin,
            &BankImportInput {
                account: "112".into(),
                currency: currency.into(),
                lines,
            },
        )
        .await
        .expect("import");
    view(env, currency).await
}

async fn view(env: &TestEnv, currency: &str) -> BankRecView {
    env.db
        .bank()
        .bank_view(&env.admin, "112", currency, FROM, TO)
        .await
        .expect("view")
}

fn stmt_id(v: &BankRecView, amount: i64) -> i64 {
    v.statement.iter().find(|s| s.amount == amount).unwrap().id
}

#[tokio::test]
async fn several_statement_lines_match_several_book_lines_when_the_totals_are_equal() {
    let env = env().await;
    let a = &env.admin;
    let bank = env.db.bank();
    env.db
        .save_and_post(
            a,
            &voucher("BC", date!(2026 - 03 - 05), vec![line("112", "711", 5 * M)]),
            None,
        )
        .await
        .unwrap();
    let bn = env
        .db
        .save_and_post(
            a,
            &voucher(
                "BN",
                date!(2026 - 03 - 10),
                vec![line("6427", "112", 400_000), line("6428", "112", 500_000)],
            ),
            None,
        )
        .await
        .unwrap();
    let v = import(
        &env,
        "",
        vec![
            stmt(date!(2026 - 03 - 05), "TT dot 1", 3 * M),
            stmt(date!(2026 - 03 - 06), "TT dot 2", 2 * M),
            stmt(date!(2026 - 03 - 10), "UNC tien dien, nuoc", -900_000),
        ],
    )
    .await;
    let auto = BankAutoInput {
        account: "112".into(),
        currency: String::new(),
        from: FROM,
        to: TO,
        days: None,
    };
    assert_eq!(bank.bank_auto_match(a, &auto).await.unwrap(), 1);
    let receipt = v.book.iter().find(|b| b.amount == 5 * M).unwrap();
    let book = vec![BankBookRef {
        entry_no: receipt.entry_no,
        line_no: receipt.line_no,
    }];
    let (s3, s2) = (stmt_id(&v, 3 * M), stmt_id(&v, 2 * M));
    let e = bank
        .bank_match_group(
            a,
            &BankGroupInput {
                stmt_ids: vec![s3],
                book: book.clone(),
            },
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "bank_amount_mismatch");
    bank.bank_match_group(
        a,
        &BankGroupInput {
            stmt_ids: vec![s3, s2],
            book,
        },
    )
    .await
    .unwrap();
    let v = view(&env, "").await;
    assert_eq!((v.stmt_unmatched, v.book_unmatched), (0, 0));
    assert!(v.statement.iter().all(|s| s.voucher_no.is_some()));
    bank.bank_unmatch(a, s2).await.unwrap();
    assert_eq!(view(&env, "").await.stmt_unmatched, 5 * M);
    env.db
        .voucher_action(
            a,
            bn.voucher.id,
            WorkflowAction::Cancel,
            "sai nhà cung cấp",
            None,
        )
        .await
        .unwrap();
    assert_eq!(view(&env, "").await.stmt_unmatched, 5 * M - 900_000);
    env.verify_clean().await;
}

#[tokio::test]
async fn a_voucher_is_made_from_statement_lines_and_rules_make_them_in_bulk() {
    let env = env().await;
    let a = &env.admin;
    let bank = env.db.bank();
    let kh = env.object("KH01", "customer").await;
    bank.create_bank_rule(
        a,
        &BankRuleInput {
            direction: "out".into(),
            keyword: "phí; sms".into(),
            contra_account: "6428".into(),
            memo: "Phí tin nhắn ngân hàng".into(),
            active: true,
            ..BankRuleInput::default()
        },
    )
    .await
    .unwrap();
    let v = import(
        &env,
        "",
        vec![
            stmt(date!(2026 - 03 - 04), "PHI SMS THANG 2", -11_000),
            stmt(date!(2026 - 03 - 05), "KH01 thanh toan", 20 * M),
            stmt(date!(2026 - 03 - 06), "Phi quan ly tai khoan", -22_000),
        ],
    )
    .await;
    let sms = v.statement.iter().find(|s| s.amount == -11_000).unwrap();
    assert_eq!(sms.suggestion.as_ref().unwrap().contra_account, "6428");
    let fee = stmt_id(&v, -22_000);
    let r = bank
        .bank_voucher_batch(
            a,
            &BankBatchInput {
                stmt_ids: vec![sms.id, fee],
            },
        )
        .await
        .unwrap();
    assert_eq!((r.created.len(), r.skipped.len()), (1, 1));
    assert_eq!(r.created[0].voucher_type, "BN");
    assert_eq!(r.skipped[0].stmt_id, fee);

    let id = stmt_id(&v, 20 * M);
    let mut input = BankVoucherInput {
        stmt_ids: vec![id],
        object: Some(kh),
        lines: vec![
            BankVoucherLine {
                account: "131".into(),
                amount: 18 * M,
                ..BankVoucherLine::default()
            },
            BankVoucherLine {
                account: "131".into(),
                amount: M,
                memo: "Ứng trước".into(),
                ..BankVoucherLine::default()
            },
        ],
        ..BankVoucherInput::default()
    };
    let e = bank.bank_voucher(a, &input).await.unwrap_err();
    assert_eq!(e.code, "bank_amount_mismatch");
    input.lines[1].amount = 2 * M;
    let done = bank.bank_voucher(a, &input).await.unwrap();
    assert_eq!(done.voucher_type, "BC");

    bank.bank_voucher(
        a,
        &BankVoucherInput {
            stmt_ids: vec![fee],
            lines: vec![BankVoucherLine {
                account: "6428".into(),
                amount: 20_000,
                vat_code: Some("10".into()),
                invoice: Some(LineInvoice {
                    series: "C26TNH".into(),
                    number: "15".into(),
                    date: "2026-03-06".into(),
                    party_name: "Ngân hàng A".into(),
                    party_tax_code: "0303030303".into(),
                    ..LineInvoice::default()
                }),
                ..BankVoucherLine::default()
            }],
            ..BankVoucherInput::default()
        },
    )
    .await
    .unwrap();
    let n = env.nets().await;
    assert_eq!(
        (n["112"], n["131"], n["6428"], n["1331"]),
        (20 * M - 33_000, -20 * M, 31_000, 2_000)
    );
    let v = view(&env, "").await;
    assert_eq!((v.stmt_unmatched, v.book_unmatched), (0, 0));
    env.verify_clean().await;
}

#[tokio::test]
async fn a_foreign_statement_is_matched_on_the_original_amounts() {
    let env = env().await;
    let a = &env.admin;
    let bank = env.db.bank();
    env.db
        .catalog_ops()
        .set_exchange_rate(a, "USD", FROM, "25000")
        .await
        .expect("rate");
    let kh = env.object("KH01", "customer").await;
    let v = import(
        &env,
        "USD",
        vec![
            stmt(date!(2026 - 03 - 05), "TT in", 100_050),
            stmt(date!(2026 - 03 - 05), "Fee", -200),
        ],
    )
    .await;
    assert_eq!((v.minor_units, v.stmt_unmatched), (2, 99_850));
    for (id, account, amount, object) in [
        (stmt_id(&v, 100_050), "131", 100_050, Some(kh)),
        (stmt_id(&v, -200), "6428", 200, None),
    ] {
        bank.bank_voucher(
            a,
            &BankVoucherInput {
                stmt_ids: vec![id],
                object,
                lines: vec![BankVoucherLine {
                    account: account.into(),
                    amount,
                    ..BankVoucherLine::default()
                }],
                ..BankVoucherInput::default()
            },
        )
        .await
        .unwrap();
    }
    let v = view(&env, "USD").await;
    assert_eq!(
        (v.book_balance, v.stmt_unmatched, v.book_unmatched),
        (99_850, 0, 0)
    );
    assert_eq!(env.nets().await["112"], 24_962_500);
    assert!(view(&env, "").await.statement.is_empty());
    env.verify_clean().await;
}

fn contract(
    code: &str,
    side: &str,
    who: &str,
    amount: i64,
    rate: &str,
    maturity: &str,
) -> LoanInput {
    LoanInput {
        code: code.into(),
        name: format!("Khế ước {code}"),
        lender_code: who.into(),
        amount,
        rate: rate.into(),
        start_date: "2026-03-01".into(),
        maturity_date: maturity.into(),
        side: side.into(),
        ..LoanInput::default()
    }
}

fn cash(kind: &str, d: &str, principal: i64, accrued: i64, interest: i64) -> LoanVoucherInput {
    LoanVoucherInput {
        kind: kind.into(),
        date: d.into(),
        cash_account: "112".into(),
        principal,
        accrued,
        interest,
        ..LoanVoucherInput::default()
    }
}

fn interest(ids: &[i64], from: Date, to: Date) -> LoanInterestInput {
    LoanInterestInput {
        from,
        to,
        contracts: ids
            .iter()
            .map(|id| LoanInterestPick {
                amount_fc: None,
                rate: String::new(),
                contract_id: *id,
                amount: None,
                note: String::new(),
                dims: Default::default(),
            })
            .collect(),
    }
}

#[tokio::test]
async fn loan_interest_is_accrued_by_day_paid_and_cancelled_in_order() {
    let env = env().await;
    let a = &env.admin;
    let l = env.db.loans();
    env.object("NH01", "supplier").await;
    let mut k = contract("KU01", "", "NH01", 100 * M, "9", "2026-12-31");
    k.rates = vec![LoanRate {
        from_date: "2026-03-21".into(),
        rate: "10".into(),
    }];
    let id = l.create_loan(a, &k).await.unwrap().id;
    l.create_loan_voucher(a, id, &cash("draw", "2026-03-01", 100 * M, 0, 0))
        .await
        .unwrap();
    let e = l
        .create_loan_voucher(a, id, &cash("draw", "2026-03-02", M, 0, 0))
        .await
        .unwrap_err();
    assert_eq!(e.code, "loan_over_limit");
    let pay = l
        .create_loan_voucher(a, id, &cash("settle", "2026-03-11", 40 * M, 0, 0))
        .await
        .unwrap();
    assert_eq!(pay.voucher_type, "BN");
    let p = l.loan_interest_preview(a, FROM, TO).await.unwrap();
    assert_eq!(p[0].computed, 575_342);
    assert_eq!(p[0].segments.len(), 3);
    let run = l
        .post_loan_interest(a, &interest(&[id], FROM, TO))
        .await
        .unwrap();
    assert_eq!(
        (run[0].amount, run[0].from.as_str()),
        (575_342, "2026-03-01")
    );
    assert!(
        l.post_loan_interest(a, &interest(&[id], FROM, TO))
            .await
            .is_err()
    );
    let n = env.nets().await;
    assert_eq!(
        (n["6351"], n["335"], n["3411"]),
        (575_342, -575_342, -60 * M)
    );
    let vid = run[0].voucher_id.parse().unwrap();
    assert!(env.db.cancel_check(a, vid).await.unwrap().blocked.is_some());

    let e = l
        .create_loan_voucher(a, id, &cash("settle", "2026-04-05", 0, 600_000, 0))
        .await
        .unwrap_err();
    assert_eq!(e.code, "loan_over_accrued");
    let paid = l
        .create_loan_voucher(a, id, &cash("settle", "2026-04-05", 0, 575_342, 1_000))
        .await
        .unwrap();
    let n = env.nets().await;
    assert_eq!(
        (n["6351"], n["335"], n["112"]),
        (576_342, 0, 60 * M - 576_342)
    );
    let why = LoanCancelInput {
        reason: "tính lại".into(),
    };
    let e = l
        .cancel_loan_interest(a, run[0].id, &why)
        .await
        .unwrap_err();
    assert_eq!(e.code, "loan_interest_paid");
    assert_eq!(l.delete_loan(a, id).await.unwrap_err().code, "loan_in_use");
    l.cancel_loan_voucher(a, paid.id, &why).await.unwrap();
    l.cancel_loan_interest(a, run[0].id, &why).await.unwrap();
    let h = l.loan_history(a, id).await.unwrap();
    assert_eq!((h.interest.len(), h.vouchers.len()), (0, 2));
    assert_eq!(l.loan(a, id, TO).await.unwrap().accrued, 0);
    env.verify_clean().await;
}

#[tokio::test]
async fn a_lending_contract_books_1283_and_splits_by_term() {
    let env = env().await;
    let a = &env.admin;
    let l = env.db.loans();
    env.object("DT01", "other").await;
    let id = l
        .create_loan(
            a,
            &contract("CV01", "lend", "DT01", 50 * M, "7.3", "2028-06-30"),
        )
        .await
        .unwrap()
        .id;
    l.create_loan_voucher(a, id, &cash("draw", "2026-03-01", 50 * M, 0, 0))
        .await
        .unwrap();
    l.post_loan_interest(a, &interest(&[id], FROM, TO))
        .await
        .unwrap();
    let got = l
        .create_loan_voucher(a, id, &cash("settle", "2026-04-02", 10 * M, 310_000, 0))
        .await
        .unwrap();
    assert_eq!(got.voucher_type, "BC");
    let n = env.nets().await;
    assert_eq!((n["1283"], n["1388"], n["515"]), (40 * M, 0, -310_000));
    let v = l.list_loans(a, date!(2026 - 12 - 31)).await.unwrap();
    assert_eq!(
        (v.short_total, v.lend_short_total, v.lend_long_total),
        (0, 0, 40 * M)
    );
    let cat = vab_catalog::Catalog::tt99().unwrap();
    let r = vab_reports::statements::run_statement(
        &env.db,
        &cat,
        "B01",
        date!(2026 - 01 - 01),
        date!(2026 - 12 - 31),
    )
    .await
    .unwrap();
    let row = |c: &str| r.rows.iter().find(|x| x.code == c).unwrap().values[0];
    assert_eq!((row("123"), row("265")), (0, 40 * M));
    env.verify_clean().await;
}

#[tokio::test]
async fn the_cash_forecast_adds_debts_loans_and_planned_items() {
    let env = env().await;
    let a = &env.admin;
    let (kh, ncc) = (
        env.object("KH01", "customer").await,
        env.object("NCC01", "supplier").await,
    );
    env.object("NH01", "supplier").await;
    let mut sale = line("131", "511", 30 * M);
    sale.debit_object = Some(kh);
    let mut buy = line("156", "331", 12 * M);
    buy.credit_object = Some(ncc);
    env.db
        .save_and_post(
            a,
            &voucher("PKT", date!(2026 - 03 - 10), vec![sale, buy]),
            None,
        )
        .await
        .unwrap();
    env.db
        .save_and_post(
            a,
            &voucher(
                "PKT",
                date!(2026 - 03 - 10),
                vec![line("112", "711", 5 * M)],
            ),
            None,
        )
        .await
        .unwrap();
    let l = env.db.loans();
    let id = l
        .create_loan(a, &contract("KU01", "", "NH01", 73 * M, "10", "2026-04-20"))
        .await
        .unwrap()
        .id;
    l.create_loan_voucher(a, id, &cash("draw", "2026-03-01", 73 * M, 0, 0))
        .await
        .unwrap();
    l.post_loan_interest(a, &interest(&[id], FROM, TO))
        .await
        .unwrap();
    let f = env.db.cash_forecasts();
    f.create_cash_plan(
        a,
        &CashPlanInput {
            date: "2026-04-05".into(),
            direction: "out".into(),
            amount: 8 * M,
            memo: "Lương".into(),
            repeat: "month".into(),
            ..CashPlanInput::default()
        },
    )
    .await
    .unwrap();
    let v = f.cash_forecast(a, TO, "month", 2, false).await.unwrap();
    assert_eq!(
        (v.opening, v.overdue_in, v.overdue_out),
        (78 * M, 30 * M, 12 * M)
    );
    assert_eq!(v.buckets[0].outflow, 81 * M + M);
    assert_eq!(v.buckets[0].closing, -4 * M);
    assert_eq!((v.buckets[1].outflow, v.lowest), (8 * M, -12 * M));
    let v = f.cash_forecast(a, TO, "month", 2, true).await.unwrap();
    assert_eq!((v.buckets[0].inflow, v.lowest), (30 * M, 6 * M));
    assert!(f.cash_forecast(a, TO, "day", 2, false).await.is_err());
}
