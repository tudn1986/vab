use time::macros::date;
use vab_app::input::NewAccountInput;
use vab_testkit::*;

#[tokio::test]
async fn a_sub_account_on_an_account_with_a_balance_takes_the_balance() {
    let env = env_with(false).await;
    let a = &env.admin;
    let parent = env.account("112").await;
    env.db
        .save_and_post(
            a,
            &voucher(
                "PKT",
                date!(2026 - 01 - 10),
                vec![line("112", "4118", 5_000_000)],
            ),
            None,
        )
        .await
        .expect("deposit");
    let input = |code: &str, mv: Option<time::Date>| NewAccountInput {
        code: code.into(),
        name: "Tiền gửi VCB".into(),
        parent,
        policy_note: String::new(),
        move_balance: mv,
    };
    let ops = env.db.catalog_ops();
    let e = ops
        .add_account(a, &input("1121", None))
        .await
        .expect_err("balance");
    assert_eq!(e.code, "account_has_balance");
    let e = ops
        .add_account(a, &input("1121", Some(date!(2026 - 01 - 05))))
        .await
        .expect_err("date");
    assert_eq!(e.code, "invalid_input");
    ops.add_account(a, &input("1121", Some(date!(2026 - 01 - 31))))
        .await
        .expect("child");
    let n = env.nets().await;
    assert_eq!(
        (n.get("1121").copied(), n.get("112").copied()),
        (Some(5_000_000), Some(0))
    );
    assert!(
        env.db
            .save_and_post(
                a,
                &voucher("PKT", date!(2026 - 02 - 01), vec![line("112", "4118", 1)]),
                None
            )
            .await
            .is_err()
    );
    env.db
        .save_and_post(
            a,
            &voucher("PKT", date!(2026 - 02 - 01), vec![line("1121", "4118", 1)]),
            None,
        )
        .await
        .expect("child posts");
    ops.add_account(a, &input("1122", None))
        .await
        .expect("second child");
    env.verify_clean().await;
}
