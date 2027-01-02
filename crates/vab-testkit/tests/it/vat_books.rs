use time::macros::date;
use vab_app::input::VoucherInput;
use vab_domain::tax::{InvoiceInfo, LineTax, TaxDirection, TaxRole};
use vab_domain::workflow::WorkflowAction;
use vab_domain::*;
use vab_reports::export;
use vab_reports::vat::{invoice_list, s61_book};
use vab_testkit::*;

fn sale(
    number: &str,
    base: i64,
    vat: i64,
    rate: &str,
    cust: ObjectId,
    d: time::Date,
) -> VoucherInput {
    let inv = InvoiceInfo {
        direction: TaxDirection::Output,
        kind: "gtgt".into(),
        form_no: "1".into(),
        series: "C26TAA".into(),
        number: number.into(),
        date: d,
        authority_code: None,
        party_tax_code: "0309876543".into(),
        party_name: "Khách 01".into(),
        party_address: String::new(),
    };
    let mut goods = line("131", "511", base);
    goods.debit_object = Some(cust);
    goods.tax = Some(LineTax {
        role: TaxRole::Goods,
        group: "g".into(),
        vat_code: Some(rate.into()),
        manual: false,
        invoice: Some(inv),
    });
    let mut tax = line("131", "33311", vat);
    tax.debit_object = Some(cust);
    tax.tax = Some(LineTax {
        role: TaxRole::Vat,
        group: "g".into(),
        vat_code: None,
        manual: false,
        invoice: None,
    });
    voucher("PKT", d, vec![goods, tax])
}

fn purchase(number: &str, base: i64, supplier: ObjectId, d: time::Date) -> VoucherInput {
    let mut v = {
        let mut goods = line("156", "331", base);
        goods.credit_object = Some(supplier);
        goods.tax = Some(LineTax {
            role: TaxRole::Goods,
            group: "g".into(),
            vat_code: Some("10".into()),
            manual: false,
            invoice: Some(InvoiceInfo {
                direction: TaxDirection::Input,
                kind: "gtgt".into(),
                form_no: "1".into(),
                series: "C26TBB".into(),
                number: number.into(),
                date: d,
                authority_code: None,
                party_tax_code: "0101234567".into(),
                party_name: "NCC 01".into(),
                party_address: String::new(),
            }),
        });
        let mut tax = line("1331", "331", base / 10);
        tax.credit_object = Some(supplier);
        tax.tax = Some(LineTax {
            role: TaxRole::Vat,
            group: "g".into(),
            vat_code: None,
            manual: false,
            invoice: None,
        });
        voucher("PKT", d, vec![goods, tax])
    };
    v.memo = format!("Mua hàng {number}");
    v
}

#[tokio::test]
async fn invoice_lists_and_s61_agree_with_the_ledger() {
    let env = env().await;
    let cust = env.object("KH01", "customer").await;
    let supp = env.object("NCC01", "supplier").await;
    let post = |v: VoucherInput| {
        let (db, a) = (env.db.clone(), env.admin.clone());
        async move { db.save_and_post(&a, &v, None).await.unwrap() }
    };
    post(purchase("P1", 1_000_000, supp, date!(2026 - 03 - 03))).await;
    let p2 = post(purchase("P2", 3_000_000, supp, date!(2026 - 03 - 10))).await;
    post(sale(
        "S1",
        2_000_000,
        160_000,
        "8",
        cust,
        date!(2026 - 03 - 12),
    ))
    .await;
    post(sale(
        "S2",
        5_000_000,
        400_000,
        "8",
        cust,
        date!(2026 - 03 - 20),
    ))
    .await;
    post(voucher(
        "BN",
        date!(2026 - 03 - 25),
        vec![line("33311", "112", 100_000)],
    ))
    .await;
    env.db
        .voucher_action(
            &env.admin,
            p2.voucher.id,
            WorkflowAction::Cancel,
            "hóa đơn sai",
            None,
        )
        .await
        .unwrap();
    env.db
        .save_voucher(
            &env.admin,
            None,
            &purchase("P9", 9_000_000, supp, date!(2026 - 03 - 29)),
            None,
        )
        .await
        .unwrap();

    let (from, to) = (date!(2026 - 03 - 01), date!(2026 - 03 - 31));
    let input = invoice_list(&env.db, "input", from, to).await.unwrap();
    assert_eq!(input.rows.len(), 1);
    assert_eq!((input.total_base, input.total_vat), (1_000_000, 100_000));
    assert_eq!(
        input.ledger_vat, 100_000,
        "133 net movement = reversal of P2 netted out"
    );
    assert_eq!(input.difference, 0);

    let output = invoice_list(&env.db, "output", from, to).await.unwrap();
    assert_eq!(output.rows.len(), 2);
    assert_eq!((output.total_base, output.total_vat), (7_000_000, 560_000));
    assert_eq!(
        output.ledger_vat,
        560_000 - 100_000,
        "3331 net = payable minus what was paid"
    );
    assert_eq!(
        output.difference, 100_000,
        "the difference is exactly the payment: shown, not hidden"
    );
    assert_eq!(output.rows[0].vat_code, "8");

    let s61 = s61_book(&env.db, from, to).await.unwrap();
    assert_eq!(
        (s61.opening, s61.total_payable, s61.total_paid, s61.closing),
        (0, 560_000, 100_000, 460_000)
    );
    assert_eq!(s61.rows.len(), 3);
    assert!(!s61.review_status.is_empty() && !s61.review_status.contains("DRAFT"));
    let april = s61_book(&env.db, date!(2026 - 04 - 01), date!(2026 - 04 - 30))
        .await
        .unwrap();
    assert_eq!(april.opening, 460_000);

    assert!(invoice_list(&env.db, "sideways", from, to).await.is_err());
    let h = export::Header {
        company: "C".into(),
        address: "A".into(),
        tax_code: "0101234567".into(),
        form: "f".into(),
        title: "t".into(),
        period: "p".into(),
    };
    let x1 = export::invoice_list_xlsx(&h, &output).unwrap();
    let x2 = export::s61_xlsx(&h, &s61).unwrap();
    assert_eq!(&x1[..2], b"PK");
    assert_eq!(&x2[..2], b"PK");
    env.verify_clean().await;
}

#[tokio::test]
async fn a_wrong_vat_amount_is_rejected_and_an_expired_rate_is_a_warning() {
    let env = env().await;
    let cust = env.object("KH01", "customer").await;
    let e = env
        .db
        .save_voucher(
            &env.admin,
            None,
            &sale("S1", 2_000_000, 159_999, "8", cust, date!(2026 - 03 - 12)),
            None,
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "tax_invalid");
    let mut late = sale("S1", 1_000_000, 80_000, "8", cust, date!(2026 - 03 - 12));
    if let Some(t) = late.lines[0].tax.as_mut().and_then(|t| t.invoice.as_mut()) {
        t.date = date!(2027 - 01 - 05);
    }
    let saved = env
        .db
        .save_voucher(&env.admin, None, &late, None)
        .await
        .unwrap();
    assert!(
        saved.warnings.iter().any(|w| w.code == "vat_rate_expired"),
        "{:?}",
        saved.warnings
    );
    let rates = env.db.vat_rates_on(date!(2027 - 01 - 05)).await.unwrap();
    assert!(!rates.iter().any(|r| r.code == "8"));
    assert!(rates.iter().any(|r| r.code == "10"));
}

#[tokio::test]
async fn a_manual_vat_line_is_accepted_with_a_warning_and_a_wrong_one_is_not() {
    let env = env().await;
    let cust = env.object("KH01", "customer").await;
    assert_eq!(
        env.db
            .save_voucher(
                &env.admin,
                None,
                &sale("S1", 2_000_000, 159_999, "8", cust, date!(2026 - 03 - 12)),
                None
            )
            .await
            .unwrap_err()
            .code,
        "tax_invalid"
    );
    let mut v = sale("S1", 2_000_000, 159_999, "8", cust, date!(2026 - 03 - 12));
    if let Some(t) = v.lines[1].tax.as_mut() {
        t.manual = true;
    }
    let saved = env
        .db
        .save_voucher(&env.admin, None, &v, None)
        .await
        .unwrap();
    assert!(
        saved
            .warnings
            .iter()
            .any(|w| w.code == "vat_manual_adjusted"),
        "{:?}",
        saved.warnings
    );
}

#[tokio::test]
async fn s61_says_it_does_not_apply_to_the_deduction_method() {
    let env = env().await;
    let s = s61_book(&env.db, date!(2026 - 01 - 01), date!(2026 - 12 - 31))
        .await
        .unwrap();
    assert_eq!(s.vat_method, "deduction");
    assert!(
        s.applicability_note
            .is_some_and(|n| n.contains("TRỰC TIẾP") && n.contains("KHẤU TRỪ"))
    );
}
