use time::macros::date;
use vab_testkit::*;

#[tokio::test]
async fn balances_and_ageing_of_a_customer_and_a_supplier() {
    let env = env_with(false).await;
    let a = &env.admin;
    let kh = env.object("KH1", "customer").await;
    let ncc = env.object("NCC1", "supplier").await;

    let sale = |d, amt| {
        let mut l = line("131", "511", amt);
        l.debit_object = Some(kh);
        voucher("PKT", d, vec![l])
    };
    env.db
        .save_and_post(a, &sale(date!(2026 - 01 - 05), 1_000_000), None)
        .await
        .expect("s1");
    env.db
        .save_and_post(a, &sale(date!(2026 - 02 - 05), 500_000), None)
        .await
        .expect("s2");
    let mut pay = line("112", "131", 1_200_000);
    pay.credit_object = Some(kh);
    env.db
        .save_and_post(a, &voucher("PKT", date!(2026 - 02 - 20), vec![pay]), None)
        .await
        .expect("pay");
    let mut buy = line("156", "331", 800_000);
    buy.credit_object = Some(ncc);
    env.db
        .save_and_post(a, &voucher("PKT", date!(2026 - 01 - 10), vec![buy]), None)
        .await
        .expect("buy");
    let mut paid = line("331", "112", 300_000);
    paid.debit_object = Some(ncc);
    env.db
        .save_and_post(a, &voucher("PKT", date!(2026 - 01 - 15), vec![paid]), None)
        .await
        .expect("paid");

    let b = env
        .db
        .partner_balances(a, "131", date!(2026 - 02 - 01), date!(2026 - 02 - 28))
        .await
        .expect("balances");
    assert_eq!(b.rows.len(), 1);
    let r = &b.rows[0];
    assert_eq!(r.object_code, "KH1");
    assert_eq!(
        (r.opening_debit, r.debit, r.credit, r.closing_debit),
        (1_000_000, 500_000, 1_200_000, 300_000)
    );
    assert_eq!(b.total.closing_debit, 300_000);

    let b = env
        .db
        .partner_balances(a, "331", date!(2026 - 01 - 01), date!(2026 - 01 - 31))
        .await
        .expect("balances");
    assert_eq!(
        (b.rows[0].credit, b.rows[0].debit, b.rows[0].closing_credit),
        (800_000, 300_000, 500_000)
    );

    let ag = env
        .db
        .partner_aging(a, "131", date!(2026 - 03 - 01), None, None)
        .await
        .expect("aging");
    assert_eq!(ag.owed_side, "debit");
    assert_eq!(ag.rows.len(), 1);
    assert_eq!(ag.rows[0].buckets, [300_000, 0, 0, 0, 0, 0]);
    assert_eq!((ag.total.open, ag.total.unapplied), (300_000, 0));
    let ag = env
        .db
        .partner_aging(a, "331", date!(2026 - 03 - 01), Some(&[30, 60]), None)
        .await
        .expect("aging");
    assert_eq!(ag.owed_side, "credit");
    assert_eq!(ag.labels, ["0-30", "31-60", ">60"]);
    assert_eq!(ag.rows[0].buckets, [0, 500_000, 0]);
    assert!(
        env.db
            .partner_aging(a, "331", date!(2026 - 03 - 01), Some(&[60, 30]), None)
            .await
            .is_err()
    );
    env.verify_clean().await;
}
