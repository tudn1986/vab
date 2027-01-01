use super::common::Api;
use time::macros::date;
use vab_app::catalog_ext::{OpeningInvoiceLine, OpeningInvoicesInput};
use vab_app::input::OpeningLineInput;
use vab_app::partners::{DebtOffsetInput, DebtOffsetPair};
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

fn pairs(list: &[(&str, &str, i64)]) -> DebtOffsetInput {
    DebtOffsetInput {
        account: "131".into(),
        object_code: "KH01".into(),
        date: "2026-03-01".into(),
        pairs: list
            .iter()
            .map(|(r, s, a)| DebtOffsetPair {
                original: None,
                raise_ref: (*r).into(),
                settle_ref: (*s).into(),
                amount: *a,
            })
            .collect(),
        auto: false,
    }
}

#[tokio::test]
async fn offsets_are_stored_removed_and_drive_the_ageing() {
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
    let inv = |no: &str, d: &str, amount: i64| OpeningInvoiceLine {
        currency: None,
        original: None,
        rate: None,
        object_code: "KH01".into(),
        invoice_no: no.into(),
        invoice_date: d.into(),
        due_date: String::new(),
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
                    inv("0000101", "2025-11-10", 5_000_000),
                    inv("0000102", "2025-12-20", 1_500_000),
                ],
            },
        )
        .await
        .expect("invoices");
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

    let at = date!(2026 - 03 - 01);
    let docs = env.db.debt_docs(a, "131", "KH01", at).await.expect("docs");
    assert_eq!(docs.owed_side, "debit");
    let amounts: Vec<(String, i64, i64)> = docs
        .raises
        .iter()
        .map(|d| (d.invoice_no.clone(), d.amount, d.open))
        .collect();
    assert_eq!(
        amounts,
        [
            ("0000101".to_owned(), 5_000_000, 5_000_000),
            ("0000102".to_owned(), 1_500_000, 1_500_000),
            (String::new(), 500_000, 500_000),
            (String::new(), 2_000_000, 2_000_000),
        ]
    );
    assert_eq!(docs.settles.len(), 1);
    let r = |i: usize| docs.raises[i].doc_ref.clone();
    let (i101, i102, rest, sale_ref) = (r(0), r(1), r(2), r(3));
    assert!(i101.starts_with("i:") && rest.starts_with("e:") && sale_ref.ends_with(":D"));
    let pay_ref = docs.settles[0].doc_ref.clone();
    assert!(pay_ref.ends_with(":C"));
    let (i101, i102, rest, sale_ref, pay_ref) = (
        i101.as_str(),
        i102.as_str(),
        rest.as_str(),
        sale_ref.as_str(),
        pay_ref.as_str(),
    );

    let saved = env
        .db
        .save_offsets(
            a,
            &pairs(&[
                (sale_ref, pay_ref, 2_000_000),
                (i102, pay_ref, 1_500_000),
                (rest, pay_ref, 500_000),
            ]),
        )
        .await
        .expect("offset");
    assert_eq!(saved.len(), 3);
    assert!(saved.iter().all(|o| o.valid));
    assert_eq!(saved[1].raise_no, "HĐ 0000102");
    let docs = env.db.debt_docs(a, "131", "KH01", at).await.expect("docs");
    let open: Vec<i64> = docs.raises.iter().map(|d| d.open).collect();
    assert_eq!(open, [5_000_000, 0, 0, 0]);
    assert_eq!(
        (docs.settles[0].offset, docs.settles[0].open),
        (4_000_000, 0)
    );

    let ag = env
        .db
        .partner_aging_by(a, "131", at, Some(&[30, 60, 90]), None, None)
        .await
        .expect("aging");
    assert_eq!(ag.rows[0].buckets, [0, 0, 0, 5_000_000]);
    assert_eq!((ag.total.open, ag.total.unapplied), (5_000_000, 0));

    for bad in [
        pairs(&[(i101, pay_ref, 1)]),
        pairs(&[(pay_ref, i101, 1)]),
        pairs(&[(i101, "e:00:C", 1)]),
        pairs(&[(i101, pay_ref, 0)]),
        DebtOffsetInput {
            date: "2026-02-30".into(),
            ..pairs(&[(i101, pay_ref, 1)])
        },
        DebtOffsetInput {
            account: "511".into(),
            ..pairs(&[(i101, pay_ref, 1)])
        },
    ] {
        assert!(env.db.save_offsets(a, &bad).await.is_err(), "{bad:?}");
    }
    assert_eq!(
        env.db.debt_offsets(a, "131", "KH01").await.unwrap().len(),
        3
    );

    env.db.delete_offset(a, saved[0].id).await.expect("delete");
    assert_eq!(
        env.db.delete_offset(a, saved[0].id).await.unwrap_err().code,
        "not_found"
    );
    let ag = env
        .db
        .partner_aging_by(a, "131", at, Some(&[30, 60, 90]), None, None)
        .await
        .expect("aging");
    assert_eq!(ag.rows[0].buckets, [2_000_000, 0, 0, 3_000_000]);

    let auto = DebtOffsetInput {
        auto: true,
        ..pairs(&[])
    };
    let rows = env.db.save_offsets(a, &auto).await.expect("auto");
    assert_eq!(rows.len(), 1);
    assert_eq!(
        (
            rows[0].raise_ref.as_str(),
            rows[0].settle_ref.as_str(),
            rows[0].amount
        ),
        (i101, pay_ref, 2_000_000)
    );
    assert!(
        env.db.save_offsets(a, &auto).await.is_err(),
        "không còn gì để đối trừ"
    );
    let ag = env
        .db
        .partner_aging_by(a, "131", at, Some(&[30, 60, 90]), None, None)
        .await
        .expect("aging");
    assert_eq!(ag.rows[0].buckets, [2_000_000, 0, 0, 3_000_000]);

    env.db
        .catalog_ext()
        .save_opening_invoices(
            a,
            &OpeningInvoicesInput {
                account: "131".into(),
                lines: vec![inv("0000101", "2025-11-10", 5_000_000)],
            },
        )
        .await
        .expect("invoices again");
    let list = env.db.debt_offsets(a, "131", "KH01").await.unwrap();
    assert_eq!(list.iter().filter(|o| !o.valid).count(), 2);
    env.verify_clean().await;
}

#[tokio::test]
async fn the_api_serves_document_offsets() {
    let api = Api::setup("lo101h_offset").await;
    let list = api
        .ok("GET", "/api/v1/partners/offsets?account=131", None)
        .await;
    assert_eq!(list.as_array().map(Vec::len), Some(0));
}
