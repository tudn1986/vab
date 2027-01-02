use time::macros::date;
use vab_app::cash_control::CashControl;
use vab_testkit::*;

async fn try_post(
    env: &TestEnv,
    d: time::Date,
    debit: &str,
    credit: &str,
    amount: i64,
) -> Result<(), vab_app::AppError> {
    env.db
        .save_and_post(
            &env.admin,
            &voucher("PKT", d, vec![line(debit, credit, amount)]),
            None,
        )
        .await
        .map(|_| ())
}

#[tokio::test]
async fn off_by_default_and_blocks_negative_cash_when_on() {
    let env = env().await;
    let a = &env.admin;
    assert!(
        !env.db
            .cashctl()
            .cash_control(a)
            .await
            .unwrap()
            .block_negative_cash
    );
    try_post(&env, date!(2026 - 01 - 05), "6421", "111", 100)
        .await
        .unwrap();

    env.db
        .cashctl()
        .set_cash_control(
            a,
            &CashControl {
                block_negative_cash: true,
            },
        )
        .await
        .unwrap();
    try_post(&env, date!(2026 - 01 - 06), "111", "511", 1_000)
        .await
        .unwrap();
    let e = try_post(&env, date!(2026 - 01 - 07), "6421", "111", 2_000)
        .await
        .unwrap_err();
    assert_eq!(e.code, "cash_negative");
    try_post(&env, date!(2026 - 01 - 07), "6421", "111", 900)
        .await
        .unwrap();
    let e = try_post(&env, date!(2026 - 01 - 06), "6421", "111", 950)
        .await
        .unwrap_err();
    assert_eq!(e.code, "cash_negative");
    try_post(&env, date!(2026 - 01 - 08), "6421", "112", 5_000)
        .await
        .unwrap();
    env.verify_clean().await;

    env.db
        .cashctl()
        .set_cash_control(
            a,
            &CashControl {
                block_negative_cash: false,
            },
        )
        .await
        .unwrap();
    try_post(&env, date!(2026 - 01 - 09), "6421", "111", 2_000)
        .await
        .unwrap();
}
