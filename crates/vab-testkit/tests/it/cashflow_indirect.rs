use time::macros::date;
use vab_app::input::OpeningLineInput;
use vab_catalog::Catalog;
use vab_reports::statements::{StatementResult, run_statement};
use vab_testkit::*;

const FROM: time::Date = date!(2026 - 01 - 01);
const TO: time::Date = date!(2026 - 12 - 31);

async fn post(env: &TestEnv, d: time::Date, debit: &str, credit: &str, amount: i64) {
    env.db
        .save_and_post(
            &env.admin,
            &voucher("PKT", d, vec![line(debit, credit, amount)]),
            None,
        )
        .await
        .expect("voucher");
}

async fn post_with(
    env: &TestEnv,
    d: time::Date,
    debit: &str,
    credit: &str,
    amount: i64,
    debit_object: Option<vab_domain::ObjectId>,
    credit_object: Option<vab_domain::ObjectId>,
) {
    let mut l = line(debit, credit, amount);
    l.debit_object = debit_object;
    l.credit_object = credit_object;
    env.db
        .save_and_post(&env.admin, &voucher("PKT", d, vec![l]), None)
        .await
        .expect("voucher");
}

fn val(r: &StatementResult, code: &str) -> i64 {
    r.rows
        .iter()
        .find(|x| x.code == code)
        .unwrap_or_else(|| panic!("không có chỉ tiêu {code}"))
        .values[0]
}

#[tokio::test]
async fn indirect_cash_flow_adds_up_to_the_cash_movement() {
    let env = env().await;
    let cat = Catalog::tt99().unwrap();
    let (a111, a4118) = (env.account("111").await, env.account("4118").await);
    let op = |account, side: &str| OpeningLineInput {
        account,
        side: side.into(),
        amount: 5_000_000,
        object_id: None,
        currency: None,
        original: None,
        rate: None,
    };
    env.db
        .closing_ops()
        .set_opening(&env.admin, &[op(a111, "debit"), op(a4118, "credit")])
        .await
        .unwrap();
    let (kh, ncc, nv) = (
        env.object("KH1", "customer").await,
        env.object("NCC1", "supplier").await,
        env.object("NV1", "employee").await,
    );

    post(&env, date!(2026 - 02 - 01), "111", "511", 3_000_000).await;
    post(&env, date!(2026 - 02 - 05), "152", "111", 1_000_000).await;
    post(&env, date!(2026 - 02 - 08), "6421", "111", 200_000).await;
    post_with(
        &env,
        date!(2026 - 02 - 20),
        "131",
        "511",
        2_000_000,
        Some(kh),
        None,
    )
    .await;
    post(&env, date!(2026 - 03 - 01), "112", "3411", 10_000_000).await;
    post(&env, date!(2026 - 03 - 10), "211", "112", 4_000_000).await;
    post(&env, date!(2026 - 03 - 31), "6424", "2141", 100_000).await;
    post_with(
        &env,
        date!(2026 - 04 - 05),
        "6421",
        "334",
        500_000,
        None,
        Some(nv),
    )
    .await;
    post_with(
        &env,
        date!(2026 - 04 - 06),
        "334",
        "111",
        300_000,
        Some(nv),
        None,
    )
    .await;
    post(&env, date!(2026 - 04 - 10), "82111", "3334", 80_000).await;
    post(&env, date!(2026 - 04 - 12), "3334", "111", 50_000).await;
    post(&env, date!(2026 - 05 - 01), "4212", "332", 100_000).await;
    post(&env, date!(2026 - 05 - 02), "332", "111", 60_000).await;
    post(&env, date!(2026 - 05 - 10), "112", "4118", 2_000_000).await;
    post(&env, date!(2026 - 06 - 01), "3411", "112", 1_000_000).await;
    post(&env, date!(2026 - 06 - 10), "6351", "112", 50_000).await;
    post(&env, date!(2026 - 06 - 20), "112", "515", 30_000).await;
    post(&env, date!(2026 - 07 - 01), "121", "112", 400_000).await;
    post_with(
        &env,
        date!(2026 - 07 - 10),
        "156",
        "331",
        600_000,
        None,
        Some(ncc),
    )
    .await;
    post_with(
        &env,
        date!(2026 - 07 - 15),
        "331",
        "112",
        200_000,
        Some(ncc),
        None,
    )
    .await;
    post(&env, date!(2026 - 07 - 20), "242", "111", 300_000).await;
    env.db
        .save_and_post(
            &env.admin,
            &voucher(
                "PKT",
                date!(2026 - 08 - 01),
                vec![line("2141", "211", 600_000), line("811", "211", 400_000)],
            ),
            None,
        )
        .await
        .expect("thanh lý");
    post(&env, date!(2026 - 08 - 02), "111", "711", 450_000).await;

    let r = run_statement(&env.db, &cat, "B03G", FROM, TO)
        .await
        .unwrap();
    assert_eq!(val(&r, "01"), 4_230_000);
    assert_eq!(val(&r, "02"), 100_000);
    assert_eq!(val(&r, "05"), -30_000);
    assert_eq!(val(&r, "06"), 50_000);
    assert_eq!(val(&r, "08"), 4_350_000);
    assert_eq!(val(&r, "09"), -2_000_000);
    assert_eq!(val(&r, "10"), -1_600_000);
    assert_eq!(val(&r, "11"), 600_000);
    assert_eq!(val(&r, "12"), -300_000);
    assert_eq!(val(&r, "13"), -400_000);
    assert_eq!(val(&r, "14"), -50_000);
    assert_eq!(val(&r, "15"), -50_000);
    assert_eq!(val(&r, "20"), 550_000);
    assert_eq!(val(&r, "21"), -4_000_000);
    assert_eq!(val(&r, "22"), 400_000);
    assert_eq!(val(&r, "27"), 30_000);
    assert_eq!(val(&r, "30"), -3_570_000);
    assert_eq!(val(&r, "31"), 2_000_000);
    assert_eq!(val(&r, "33"), 10_000_000);
    assert_eq!(val(&r, "34"), -1_000_000);
    assert_eq!(val(&r, "36"), -60_000);
    assert_eq!(val(&r, "40"), 10_940_000);
    assert_eq!(val(&r, "45"), 0);
    assert_eq!(val(&r, "50"), 7_920_000);
    assert_eq!(val(&r, "60"), 5_000_000);
    assert_eq!(val(&r, "70"), 12_920_000);
    assert!(r.checks.iter().all(|c| c.ok), "{:?}", r.checks);
    for code in ["03", "04", "17", "23", "45"] {
        assert!(
            r.rows.iter().find(|x| x.code == code).unwrap().hidden,
            "{code}"
        );
    }
    assert_eq!(val(&r, "06") + val(&r, "14"), 0);

    let direct = run_statement(&env.db, &cat, "B03", FROM, TO).await.unwrap();
    assert_eq!(val(&direct, "70"), val(&r, "70"));
    env.verify_clean().await;
}

#[tokio::test]
async fn accrued_interest_is_a_payable_not_a_payment_and_closing_entries_do_not_move_cash_flow() {
    let env = env().await;
    let cat = Catalog::tt99().unwrap();
    post(&env, date!(2026 - 02 - 01), "111", "511", 1_000_000).await;
    post(&env, date!(2026 - 03 - 31), "6351", "335", 80_000).await;
    let r = run_statement(&env.db, &cat, "B03G", FROM, TO)
        .await
        .unwrap();
    assert_eq!(val(&r, "01"), 920_000);
    assert_eq!(val(&r, "06"), 80_000);
    assert_eq!(val(&r, "14"), 0);
    assert_eq!(val(&r, "11"), 0);
    assert_eq!(val(&r, "20"), 1_000_000);
    assert_eq!((val(&r, "45"), val(&r, "50")), (0, 1_000_000));

    post(&env, date!(2026 - 04 - 10), "335", "111", 80_000).await;
    let r = run_statement(&env.db, &cat, "B03G", FROM, TO)
        .await
        .unwrap();
    assert_eq!((val(&r, "11"), val(&r, "14")), (0, -80_000));
    assert_eq!(val(&r, "20"), 920_000);
    assert_eq!(val(&r, "45"), 0);

    env.db
        .closing_ops()
        .closing_post(&env.admin, FROM, TO)
        .await
        .expect("closing");
    let after = run_statement(&env.db, &cat, "B03G", FROM, TO)
        .await
        .unwrap();
    for code in ["01", "11", "14", "20", "45", "50", "70"] {
        assert_eq!(val(&after, code), val(&r, code), "{code}");
    }
    env.verify_clean().await;
}

#[tokio::test]
async fn one_voucher_with_two_pairs_is_fully_classified() {
    let env = env().await;
    let cat = Catalog::tt99().unwrap();
    post(&env, date!(2026 - 02 - 01), "111", "511", 1_000_000).await;
    let a = line("152", "111", 100_000);
    let b = line("6421", "111", 50_000);
    env.db
        .save_and_post(
            &env.admin,
            &voucher("PKT", date!(2026 - 02 - 05), vec![a, b]),
            None,
        )
        .await
        .expect("voucher");
    let r = run_statement(&env.db, &cat, "B03G", FROM, TO)
        .await
        .unwrap();
    assert_eq!(val(&r, "45"), 0, "{:?}", r.rows);
    assert_eq!(val(&r, "20"), 850_000);
    assert!(r.checks.iter().all(|c| c.ok));
}
