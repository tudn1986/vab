use time::macros::date;
use vab_app::ledger_read::{LedgerRead, NetCutoff, TaxRead};
use vab_testkit::*;

async fn post(env: &TestEnv, amount: i64) {
    env.db
        .save_and_post(
            &env.admin,
            &voucher(
                "PKT",
                date!(2026 - 03 - 10),
                vec![line("111", "511", amount)],
            ),
            None,
        )
        .await
        .expect("voucher");
}

#[tokio::test]
async fn a_snapshot_keeps_one_state_of_the_books_while_another_user_posts() {
    let env = env().await;
    post(&env, 1_000).await;
    let (from, to) = (date!(2026 - 01 - 01), date!(2026 - 12 - 31));

    let snap = env.db.ledger_snapshot().await.unwrap();
    let before = snap.prefix_net("111", NetCutoff::UpTo(to)).await.unwrap();
    assert_eq!(before, 1_000);

    post(&env, 500).await;

    assert_eq!(
        snap.prefix_net("111", NetCutoff::UpTo(to)).await.unwrap(),
        1_000
    );
    let moved: i64 = snap
        .account_movements(from, to, false)
        .await
        .unwrap()
        .iter()
        .map(|m| m.debit)
        .sum();
    assert_eq!(moved, 1_000);

    let fresh = env.db.ledger_snapshot().await.unwrap();
    assert_eq!(
        fresh.prefix_net("111", NetCutoff::UpTo(to)).await.unwrap(),
        1_500
    );
    assert_eq!(
        env.db.prefix_net("111", NetCutoff::UpTo(to)).await.unwrap(),
        1_500
    );
}
