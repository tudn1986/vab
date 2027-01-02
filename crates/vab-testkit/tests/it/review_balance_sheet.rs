use time::macros::date;
use vab_app::input::{OpeningLineInput, VoucherLineInput};
use vab_catalog::Catalog;
use vab_reports::statements::run_statement;
use vab_testkit::*;

const FROM: time::Date = date!(2026 - 01 - 01);
const TO: time::Date = date!(2026 - 12 - 31);

async fn capital(env: &TestEnv, amount: i64) {
    let (a111, a4118) = (env.account("111").await, env.account("4118").await);
    let line = |account, side: &str| OpeningLineInput {
        account,
        side: side.into(),
        amount,
        object_id: None,
        currency: None,
        original: None,
        rate: None,
    };
    env.db
        .closing_ops()
        .set_opening(&env.admin, &[line(a111, "debit"), line(a4118, "credit")])
        .await
        .unwrap();
}

async fn b01_check(env: &TestEnv) -> (i64, i64, bool) {
    let cat = Catalog::tt99().unwrap();
    let b01 = run_statement(&env.db, &cat, "B01", FROM, TO).await.unwrap();
    let v = |code: &str| b01.rows.iter().find(|r| r.code == code).unwrap().values[0];
    (v("280"), v("440"), b01.checks.iter().all(|c| c.ok))
}

#[tokio::test]
async fn b01_balances_when_a_customer_pays_in_advance() {
    let env = env().await;
    capital(&env, 5_000_000).await;
    let kh = env.object("KH-B", "customer").await;
    let mut adv = line("111", "131", 2_000_000);
    adv.credit_object = Some(kh);
    env.db
        .save_and_post(
            &env.admin,
            &voucher("PT", date!(2026 - 02 - 03), vec![adv]),
            None,
        )
        .await
        .unwrap();
    let (assets, capital, ok) = b01_check(&env).await;
    assert_eq!(assets, 7_000_000);
    assert_eq!(
        (capital, ok),
        (7_000_000, true),
        "customer advance must appear under liabilities (người mua trả tiền trước)"
    );
}

#[tokio::test]
async fn b01_balances_when_a_supplier_is_prepaid() {
    let env = env().await;
    capital(&env, 5_000_000).await;
    let ncc = env.object("NCC-X", "supplier").await;
    let mut pre = line("331", "111", 1_000_000);
    pre.debit_object = Some(ncc);
    env.db
        .save_and_post(
            &env.admin,
            &voucher("PC", date!(2026 - 02 - 04), vec![pre]),
            None,
        )
        .await
        .unwrap();
    let (assets, capital, ok) = b01_check(&env).await;
    assert_eq!(capital, 5_000_000);
    assert_eq!(
        (assets, ok),
        (5_000_000, true),
        "supplier prepayment must appear under assets (trả trước cho người bán)"
    );
}

#[tokio::test]
async fn b01_balances_when_tax_is_overpaid() {
    let env = env().await;
    capital(&env, 5_000_000).await;
    env.db
        .save_and_post(
            &env.admin,
            &voucher(
                "PC",
                date!(2026 - 02 - 05),
                vec![line("33311", "111", 300_000)],
            ),
            None,
        )
        .await
        .unwrap();
    let (assets, capital, ok) = b01_check(&env).await;
    assert_eq!(capital, 5_000_000);
    assert_eq!(
        (assets, ok),
        (5_000_000, true),
        "a debit balance of 333 is an asset (thuế và các khoản phải thu Nhà nước)"
    );
}

#[tokio::test]
async fn b01_balances_after_a_manual_partial_closing() {
    let env = env().await;
    capital(&env, 5_000_000).await;
    env.db
        .save_and_post(
            &env.admin,
            &voucher(
                "PC",
                date!(2026 - 03 - 02),
                vec![line("6428", "111", 400_000)],
            ),
            None,
        )
        .await
        .unwrap();
    env.db
        .save_and_post(
            &env.admin,
            &voucher(
                "PKT",
                date!(2026 - 03 - 31),
                vec![line("911", "6428", 400_000)],
            ),
            None,
        )
        .await
        .unwrap();
    let (assets, capital, ok) = b01_check(&env).await;
    assert_eq!((assets, capital, ok), (4_600_000, 4_600_000, true));
}

#[tokio::test]
async fn revaluation_leaves_foreign_advances_alone() {
    let env = env().await;
    for (d, r) in [
        (date!(2026 - 03 - 05), "24000"),
        (date!(2026 - 12 - 31), "25500"),
    ] {
        env.db
            .catalog_ops()
            .set_exchange_rate(&env.admin, "USD", d, r)
            .await
            .unwrap();
    }
    capital(&env, 50_000_000).await;
    let ncc = env.object("NCC-US", "supplier").await;
    let usd = |debit: &str, credit: &str| VoucherLineInput {
        debit_code: Some(debit.into()),
        credit_code: Some(credit.into()),
        original: Some(10_000),
        ..Default::default()
    };
    let mut fund = voucher("BC", date!(2026 - 03 - 05), vec![usd("112", "711")]);
    fund.currency = Some("USD".into());
    env.db.save_and_post(&env.admin, &fund, None).await.unwrap();
    let mut pre = usd("331", "112");
    pre.debit_object = Some(ncc);
    let mut pay = voucher("BN", date!(2026 - 03 - 05), vec![pre]);
    pay.currency = Some("USD".into());
    env.db.save_and_post(&env.admin, &pay, None).await.unwrap();

    let p = env
        .db
        .closing_ops()
        .fx_revaluation_preview(&env.admin, date!(2026 - 12 - 31))
        .await
        .unwrap();
    assert!(
        !p.lines.iter().any(|l| l.account_code.starts_with("331")),
        "a prepayment to a supplier is non-monetary and keeps its historical rate: {:?}",
        p.lines
    );
}
