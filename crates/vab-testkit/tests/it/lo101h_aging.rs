use std::collections::BTreeMap;
use time::macros::date;
use vab_app::catalog_ext::{ExtInput, OpeningInvoiceLine, OpeningInvoicesInput};
use vab_app::input::OpeningLineInput;
use vab_testkit::*;

fn op(
    account: vab_domain::AccountId,
    side: &str,
    amount: i64,
    object_id: Option<vab_domain::ObjectId>,
) -> OpeningLineInput {
    OpeningLineInput {
        account,
        side: side.into(),
        amount,
        object_id,
        currency: None,
        original: None,
        rate: None,
    }
}

#[tokio::test]
async fn ageing_by_due_date_uses_the_opening_invoices_and_the_partner_terms() {
    let env = env().await;
    let a = &env.admin;
    let kh = env.object("KH01", "customer").await;
    let (a131, a4118) = (env.account("131").await, env.account("4118").await);
    env.db
        .closing_ops()
        .set_opening(
            a,
            &[
                op(a131, "debit", 7_000_000, Some(kh)),
                op(a4118, "credit", 7_000_000, None),
            ],
        )
        .await
        .expect("opening");
    let inv = |no: &str, d: &str, due: &str, amount: i64| OpeningInvoiceLine {
        currency: None,
        original: None,
        rate: None,
        object_code: "KH01".into(),
        invoice_no: no.into(),
        invoice_date: d.into(),
        due_date: due.into(),
        amount,
        note: String::new(),
    };
    env.db
        .catalog_ext()
        .save_opening_invoices(
            a,
            &OpeningInvoicesInput {
                account: "131".into(),
                lines: vec![
                    inv("0000101", "2025-11-10", "2025-12-10", 5_000_000),
                    inv("0000102", "2025-12-20", "", 1_500_000),
                ],
            },
        )
        .await
        .expect("invoices");
    let mut data = BTreeMap::new();
    data.insert("due_days".to_owned(), "30".to_owned());
    env.db
        .catalog_ext()
        .put_object_ext(a, "KH01", &ExtInput { data })
        .await
        .expect("ext");
    let mut sale = line("131", "511", 2_000_000);
    sale.debit_object = Some(kh);
    env.db
        .save_and_post(a, &voucher("PKT", date!(2026 - 02 - 10), vec![sale]), None)
        .await
        .expect("sale");
    let mut pay = line("112", "131", 4_000_000);
    pay.credit_object = Some(kh);
    env.db
        .save_and_post(a, &voucher("PKT", date!(2026 - 02 - 15), vec![pay]), None)
        .await
        .expect("pay");

    let ag = env
        .db
        .partner_aging_by(
            a,
            "131",
            date!(2026 - 03 - 01),
            Some(&[30, 60, 90]),
            None,
            Some("due"),
        )
        .await
        .expect("due");
    assert_eq!(ag.basis, "due");
    assert_eq!(
        ag.labels,
        [
            "Chưa đến hạn",
            "Quá hạn 1-30",
            "Quá hạn 31-60",
            "Quá hạn 61-90",
            "Quá hạn >90"
        ]
    );
    assert_eq!(
        ag.rows[0].buckets,
        [2_000_000, 500_000, 1_500_000, 1_000_000, 0]
    );
    assert_eq!((ag.total.open, ag.total.unapplied), (5_000_000, 0));

    let ag = env
        .db
        .partner_aging_by(
            a,
            "131",
            date!(2026 - 03 - 01),
            Some(&[30, 60, 90]),
            None,
            None,
        )
        .await
        .expect("doc");
    assert_eq!(ag.basis, "doc");
    assert_eq!(
        ag.rows[0].buckets,
        [2_000_000, 500_000, 1_500_000, 1_000_000]
    );

    assert!(
        env.db
            .partner_aging_by(a, "131", date!(2026 - 03 - 01), None, None, Some("hạn"))
            .await
            .is_err()
    );
    env.verify_clean().await;
}
