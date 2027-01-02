use std::collections::BTreeMap;
use time::macros::date;
use vab_app::catalog_ext::ExtInput;
use vab_catalog::Catalog;
use vab_reports::statements::run_statement;
use vab_testkit::*;

#[tokio::test]
async fn b01_splits_long_term_partners_and_reports_opposite_balances() {
    let env = env().await;
    let a = &env.admin;
    let (kh1, kh2, ncc) = (
        env.object("KH01", "customer").await,
        env.object("KH02", "customer").await,
        env.object("NCC01", "supplier").await,
    );
    for code in ["KH02", "NCC01"] {
        let data = BTreeMap::from([("term_class".to_owned(), "long".to_owned())]);
        env.db
            .catalog_ext()
            .put_object_ext(a, code, &ExtInput { data })
            .await
            .expect("ext");
    }
    let d = date!(2026 - 03 - 10);
    let mut s1 = line("131", "511", 5_000_000);
    s1.debit_object = Some(kh1);
    let mut s2 = line("131", "511", 3_000_000);
    s2.debit_object = Some(kh2);
    let mut adv = line("112", "131", 400_000);
    adv.credit_object = Some(kh1);
    let mut buy = line("156", "331", 2_000_000);
    buy.credit_object = Some(ncc);
    for v in [
        voucher("PKT", d, vec![s1, s2]),
        voucher("PKT", d, vec![line("112", "4118", 10_000_000)]),
        voucher("PKT", d, vec![adv]),
        voucher("PKT", d, vec![buy]),
        voucher("PKT", d, vec![line("6422", "111", 1_000_000)]),
    ] {
        env.db.save_and_post(a, &v, None).await.expect("post");
    }
    let cat = Catalog::tt99().unwrap();
    let b01 = run_statement(
        &env.db,
        &cat,
        "B01",
        date!(2026 - 01 - 01),
        date!(2026 - 03 - 31),
    )
    .await
    .unwrap();
    let v = |code: &str| b01.rows.iter().find(|r| r.code == code).unwrap().values[0];
    assert_eq!(
        (v("131"), v("211"), v("311"), v("331")),
        (4_600_000, 3_000_000, 0, 2_000_000)
    );
    let opp: Vec<&str> = b01
        .checks
        .iter()
        .filter(|c| c.name.starts_with("Số dư ngược chiều"))
        .map(|c| c.name.as_str())
        .collect();
    assert_eq!(opp.len(), 1, "{opp:?}");
    assert!(opp[0].contains("TK 111 dư Có 1.000.000"), "{}", opp[0]);
    assert!(
        b01.checks
            .iter()
            .any(|c| c.name.starts_with("Số dư ngược chiều") && !c.ok)
    );
}
