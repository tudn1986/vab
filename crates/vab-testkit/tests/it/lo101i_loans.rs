use std::collections::BTreeMap;
use time::macros::date;
use vab_app::catalog_ext::ExtInput;
use vab_app::loans::*;
use vab_catalog::Catalog;
use vab_reports::statements::run_statement;
use vab_testkit::*;

fn inp(code: &str, lender: &str, amount: i64, start: &str, maturity: &str) -> LoanInput {
    LoanInput {
        code: code.into(),
        name: format!("Khế ước {code}"),
        lender_code: lender.into(),
        account: String::new(),
        amount,
        rate: String::new(),
        start_date: start.into(),
        maturity_date: maturity.into(),
        purpose: String::new(),
        note: String::new(),
        installments: vec![],
        ..LoanInput::default()
    }
}

fn inst(d: &str, a: i64) -> LoanInstallment {
    LoanInstallment {
        principal_fc: None,
        due_date: d.into(),
        principal: a,
    }
}

const M: i64 = 1_000_000;

#[tokio::test]
async fn loan_contracts_split_short_and_long_term_borrowings_on_b01() {
    let env = env().await;
    let a = &env.admin;
    let l = env.db.loans();
    let (nh1, nh2) = (
        env.object("NH01", "supplier").await,
        env.object("NH02", "supplier").await,
    );
    let mut d1 = line("112", "3411", 1_200 * M);
    d1.credit_object = Some(nh1);
    let mut d2 = line("112", "3411", 500 * M);
    d2.credit_object = Some(nh2);
    env.db
        .save_and_post(
            a,
            &voucher("PKT", date!(2026 - 03 - 10), vec![d1, d2]),
            None,
        )
        .await
        .expect("draw");

    let mut ku01 = inp("KU01", "nh01", 1_200 * M, "2026-03-10", "2028-12-31");
    ku01.rate = "8.5".into();
    ku01.installments = vec![
        inst("2028-12-31", 400 * M),
        inst("2027-06-30", 400 * M),
        inst("2027-12-31", 400 * M),
    ];
    let bads = [
        LoanInput {
            account: "331".into(),
            ..ku01.clone()
        },
        LoanInput {
            amount: 0,
            installments: vec![],
            ..ku01.clone()
        },
        LoanInput {
            maturity_date: "2026-03-01".into(),
            installments: vec![],
            ..ku01.clone()
        },
        LoanInput {
            installments: vec![inst("2027-06-30", 400 * M)],
            ..ku01.clone()
        },
        LoanInput {
            installments: vec![inst("2029-06-30", 1_200 * M)],
            ..ku01.clone()
        },
        LoanInput {
            rate: "8,5".into(),
            ..ku01.clone()
        },
        LoanInput {
            lender_code: String::new(),
            ..ku01.clone()
        },
        LoanInput {
            lender_code: "NH99".into(),
            ..ku01.clone()
        },
        LoanInput {
            code: "KU 01".into(),
            ..ku01.clone()
        },
    ];
    for (i, b) in bads.iter().enumerate() {
        assert!(l.create_loan(a, b).await.is_err(), "bad input {i} accepted");
    }
    let k1 = l.create_loan(a, &ku01).await.expect("KU01");
    assert_eq!(
        (k1.lender_code.as_str(), k1.account.as_str()),
        ("NH01", "3411")
    );
    assert_eq!(k1.installments[0].due_date, "2027-06-30");
    let k2 = l
        .create_loan(a, &inp("KU02", "NH02", 500 * M, "2026-03-10", "2026-09-10"))
        .await
        .expect("KU02");
    let e = l.create_loan(a, &ku01).await.unwrap_err();
    assert_eq!(e.code, "loan_exists");

    let v = l.list_loans(a, date!(2026 - 12 - 31)).await.unwrap();
    let row = |v: &LoanTermView, c: &str| {
        let x = v.contracts.iter().find(|x| x.code == c).unwrap();
        (x.balance, x.short_term, x.long_term)
    };
    assert_eq!(row(&v, "KU01"), (1_200 * M, 800 * M, 400 * M));
    assert_eq!(row(&v, "KU02"), (500 * M, 500 * M, 0));
    assert_eq!((v.short_total, v.long_total), (1_300 * M, 400 * M));
    assert_eq!(v.contracts[0].monthly_interest, 8_500_000);
    assert!(
        v.pairs
            .iter()
            .all(|p| p.uncovered == 0 && p.ledger == p.contracts)
    );
    let v = l.list_loans(a, date!(2026 - 06 - 30)).await.unwrap();
    assert_eq!(row(&v, "KU01"), (1_200 * M, 400 * M, 800 * M));

    let cat = Catalog::tt99().unwrap();
    let b01 = |to| {
        let (env, cat) = (&env, &cat);
        async move {
            let r = run_statement(&env.db, cat, "B01", date!(2026 - 01 - 01), to)
                .await
                .unwrap();
            let v = |c: &str| r.rows.iter().find(|x| x.code == c).unwrap().values[0];
            (v("321"), v("339"))
        }
    };
    assert_eq!(b01(date!(2026 - 12 - 31)).await, (1_300 * M, 400 * M));
    let data = BTreeMap::from([("term_class".to_owned(), "long".to_owned())]);
    env.db
        .catalog_ext()
        .put_object_ext(a, "NH02", &ExtInput { data })
        .await
        .expect("ext");
    assert_eq!(b01(date!(2026 - 12 - 31)).await, (1_300 * M, 400 * M));

    let mut pay = line("3411", "112", 300 * M);
    pay.debit_object = Some(nh1);
    let mut d3 = line("112", "3411", 300 * M);
    d3.credit_object = Some(nh1);
    env.db
        .save_and_post(
            a,
            &voucher("PKT", date!(2026 - 11 - 30), vec![pay, d3]),
            None,
        )
        .await
        .expect("pay");
    let k3 = l
        .create_loan(a, &inp("KU03", "NH01", 300 * M, "2026-11-30", "2029-06-01"))
        .await
        .expect("KU03");
    let v = l.list_loans(a, date!(2026 - 12 - 31)).await.unwrap();
    assert_eq!(row(&v, "KU03"), (300 * M, 0, 300 * M));
    assert_eq!(row(&v, "KU01"), (900 * M, 500 * M, 400 * M));
    assert_eq!(
        v.contracts
            .iter()
            .find(|x| x.code == "KU01")
            .unwrap()
            .shared_with,
        2
    );
    assert_eq!(b01(date!(2026 - 12 - 31)).await, (1_000 * M, 700 * M));

    let closed = l
        .set_loan_status(
            a,
            k2.id,
            &LoanStatusInput {
                status: "closed".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!((closed.status.as_str(), closed.balance), ("closed", 0));
    assert!(
        l.set_loan_status(a, k2.id, &LoanStatusInput { status: "x".into() })
            .await
            .is_err()
    );
    assert_eq!(b01(date!(2026 - 12 - 31)).await, (1_000 * M, 700 * M));

    let ren = l
        .update_loan(
            a,
            k1.id,
            &LoanInput {
                name: "Vay đầu tư dây chuyền".into(),
                code: String::new(),
                ..ku01.clone()
            },
        )
        .await
        .unwrap();
    assert_eq!(
        (ren.name.as_str(), ren.code.as_str()),
        ("Vay đầu tư dây chuyền", "KU01")
    );
    l.delete_loan(a, k3.id).await.unwrap();
    assert!(l.loan(a, k3.id, date!(2026 - 12 - 31)).await.is_err());
    assert_eq!(
        l.list_loans(a, date!(2026 - 12 - 31))
            .await
            .unwrap()
            .contracts
            .len(),
        2
    );
    let v = l.list_loans(a, date!(2026 - 12 - 31)).await.unwrap();
    assert_eq!(row(&v, "KU01"), (1_200 * M, 800 * M, 400 * M));
    env.verify_clean().await;
}
