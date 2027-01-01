use std::collections::BTreeMap;
use time::macros::date;
use vab_app::catalog_ext::ExtInput;
use vab_app::input::VoucherLineInput;
use vab_catalog::Catalog;
use vab_reports::statements::{StatementResult, run_statement};
use vab_testkit::*;

const FROM: time::Date = date!(2026 - 01 - 01);
const TO: time::Date = date!(2026 - 12 - 31);

fn val(r: &StatementResult, code: &str) -> i64 {
    r.rows
        .iter()
        .find(|x| x.code == code)
        .unwrap_or_else(|| panic!("{code}"))
        .values[0]
}

async fn post(env: &TestEnv, d: time::Date, dr: &str, cr: &str, amt: i64) {
    env.db
        .save_and_post(
            &env.admin,
            &voucher("PKT", d, vec![line(dr, cr, amt)]),
            None,
        )
        .await
        .unwrap_or_else(|e| panic!("{dr}/{cr}: {e:?}"));
}

async fn mark(env: &TestEnv, account: &str, class: &str) {
    let data = BTreeMap::from([("term_class".to_owned(), class.to_owned())]);
    env.db
        .catalog_ext()
        .put_account_ext(&env.admin, account, &ExtInput { data })
        .await
        .expect("account ext");
}

#[tokio::test]
async fn accounts_marked_long_term_or_cash_equivalent_move_on_b01() {
    let env = env().await;
    let d = date!(2026 - 03 - 10);
    post(&env, d, "112", "4118", 30_000_000).await;
    post(&env, d, "242", "112", 12_000_000).await;
    post(&env, d, "1281", "112", 5_000_000).await;
    post(&env, d, "6422", "335", 2_000_000).await;
    let cat = Catalog::tt99().unwrap();
    let before = run_statement(&env.db, &cat, "B01", FROM, TO).await.unwrap();
    assert_eq!((val(&before, "161"), val(&before, "271")), (12_000_000, 0));
    assert_eq!((val(&before, "112"), val(&before, "123")), (0, 5_000_000));
    assert_eq!((val(&before, "316"), val(&before, "334")), (2_000_000, 0));
    mark(&env, "242", "long").await;
    mark(&env, "1281", "cash_eq").await;
    mark(&env, "335", "long").await;
    let after = run_statement(&env.db, &cat, "B01", FROM, TO).await.unwrap();
    assert_eq!((val(&after, "161"), val(&after, "271")), (0, 12_000_000));
    assert_eq!(
        (val(&after, "112"), val(&after, "123"), val(&after, "110")),
        (5_000_000, 0, 18_000_000)
    );
    assert_eq!((val(&after, "316"), val(&after, "334")), (0, 2_000_000));
    assert_eq!(val(&after, "280"), val(&after, "440"));
    let e = env
        .db
        .catalog_ext()
        .put_account_ext(
            &env.admin,
            "9999",
            &ExtInput {
                data: BTreeMap::new(),
            },
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "not_found");
}

#[tokio::test]
async fn b02_shows_borrowing_cost_and_b03_puts_fx_revaluation_on_61() {
    let env = env().await;
    post(&env, date!(2026 - 02 - 01), "112", "4118", 30_000_000).await;
    post(&env, date!(2026 - 02 - 28), "6358", "112", 2_000_000).await;
    post(&env, date!(2026 - 03 - 31), "6351", "335", 1_000_000).await;
    for (d, r) in [
        (date!(2026 - 03 - 05), "24000"),
        (date!(2026 - 06 - 10), "25000"),
        (TO, "25500"),
    ] {
        env.db
            .catalog_ops()
            .set_exchange_rate(&env.admin, "USD", d, r)
            .await
            .unwrap();
    }
    let usd = |dr: &str, cr: &str, cents: i64| VoucherLineInput {
        debit_code: Some(dr.into()),
        credit_code: Some(cr.into()),
        original: Some(cents),
        ..Default::default()
    };
    let cust = env.object("KH-US", "customer").await;
    let supp = env.object("NCC-US", "supplier").await;
    let mut sale = usd("131", "511", 10_000);
    sale.debit_object = Some(cust);
    let mut pay = usd("112", "131", 10_000);
    pay.credit_object = Some(cust);
    let mut buy = usd("156", "331", 5_000);
    buy.credit_object = Some(supp);
    for (d, l) in [
        (date!(2026 - 03 - 05), sale),
        (date!(2026 - 06 - 10), pay),
        (date!(2026 - 06 - 10), buy),
    ] {
        let mut v = voucher("PKT", d, vec![l]);
        v.currency = Some("USD".into());
        env.db
            .save_and_post(&env.admin, &v, None)
            .await
            .expect("usd");
    }
    env.db
        .closing_ops()
        .fx_revaluation_post(&env.admin, TO)
        .await
        .expect("reval");
    let cat = Catalog::tt99().unwrap();
    let b02 = run_statement(&env.db, &cat, "B02", FROM, TO).await.unwrap();
    assert_eq!((val(&b02, "23"), val(&b02, "24")), (3_025_000, 1_000_000));
    let b03 = run_statement(&env.db, &cat, "B03", FROM, TO).await.unwrap();
    assert_eq!((val(&b03, "61"), val(&b03, "45")), (50_000, 0));
    assert_eq!(val(&b03, "70"), 30_000_000 - 2_000_000 + 2_550_000);
    assert_eq!(
        val(&b03, "60") + val(&b03, "50") + val(&b03, "61"),
        val(&b03, "70")
    );
    let g = run_statement(&env.db, &cat, "B03G", FROM, TO)
        .await
        .unwrap();
    assert_eq!(
        (val(&g, "04"), val(&g, "05"), val(&g, "27")),
        (-25_000, -100_000, 100_000)
    );
    assert_eq!((val(&g, "61"), val(&g, "45")), (50_000, 0));
    assert_eq!(val(&g, "70"), val(&b03, "70"));
}

#[tokio::test]
async fn b03_indirect_leaves_out_non_cash_investing_and_financing() {
    let env = env().await;
    let d = date!(2026 - 04 - 01);
    post(&env, d, "112", "4118", 100_000_000).await;
    post(&env, d, "211", "4118", 50_000_000).await;
    post(&env, d, "212", "3412", 20_000_000).await;
    post(&env, d, "112", "3411", 10_000_000).await;
    post(&env, date!(2026 - 05 - 01), "3411", "4118", 4_000_000).await;
    post(&env, d, "211", "112", 30_000_000).await;
    let cat = Catalog::tt99().unwrap();
    let g = run_statement(&env.db, &cat, "B03G", FROM, TO)
        .await
        .unwrap();
    assert_eq!(
        (val(&g, "21"), val(&g, "31"), val(&g, "33"), val(&g, "34")),
        (-30_000_000, 100_000_000, 10_000_000, 0)
    );
    assert_eq!((val(&g, "45"), val(&g, "50")), (0, 80_000_000));
    let b03 = run_statement(&env.db, &cat, "B03", FROM, TO).await.unwrap();
    assert_eq!(
        (val(&b03, "21"), val(&b03, "31"), val(&b03, "33")),
        (val(&g, "21"), val(&g, "31"), val(&g, "33"))
    );
}
