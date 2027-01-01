use time::macros::date;
use vab_app::input::OpeningLineInput;
use vab_catalog::Catalog;
use vab_reports::statements::run_statement;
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

#[tokio::test]
async fn direct_cash_flow_classifies_by_contra_account() {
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

    post(&env, date!(2026 - 02 - 01), "111", "511", 3_000_000).await;
    post(&env, date!(2026 - 02 - 05), "152", "111", 1_000_000).await;
    post(&env, date!(2026 - 02 - 08), "6421", "111", 200_000).await;
    post(&env, date!(2026 - 02 - 10), "3521", "111", 400_000).await;
    post(&env, date!(2026 - 03 - 01), "112", "111", 3_000_000).await;
    post(&env, date!(2026 - 03 - 10), "211", "112", 2_000_000).await;
    post(&env, date!(2026 - 03 - 20), "112", "3411", 5_000_000).await;

    let b03 = run_statement(&env.db, &cat, "B03", FROM, TO).await.unwrap();
    let v = |code: &str| b03.rows.iter().find(|r| r.code == code).unwrap().values[0];
    assert_eq!(v("01"), 3_000_000);
    assert_eq!(v("02"), -1_200_000);
    assert_eq!(v("21"), -2_000_000);
    assert_eq!(v("33"), 5_000_000);
    assert_eq!(v("30"), -2_000_000);
    assert_eq!(v("40"), 5_000_000);
    assert_eq!(v("20"), 1_800_000);
    assert_eq!(v("45"), -400_000);
    assert!(b03.checks.iter().any(|c| !c.ok));
    assert_eq!(v("50"), 4_400_000);
    assert_eq!(v("70"), 9_400_000);
    assert_eq!(v("60"), 5_000_000);

    post(&env, date!(2026 - 04 - 01), "811", "111", 100_000).await;
    let b03 = run_statement(&env.db, &cat, "B03", FROM, TO).await.unwrap();
    let v = |code: &str| b03.rows.iter().find(|r| r.code == code).unwrap().values[0];
    assert_eq!(v("07"), -100_000);
    assert_eq!(v("45"), -400_000);
    assert_eq!(v("70"), 9_300_000);
}
