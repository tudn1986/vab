use std::collections::BTreeMap;
use time::Date;
use time::macros::date;
use vab_app::catalog_ext::ExtInput;
use vab_app::ext101h::VoucherDueInput;
use vab_app::stock::*;
use vab_app::trade::*;
use vab_domain::VoucherId;
use vab_testkit::*;

fn tline(qty: &str, amount: i64) -> TradeLine {
    TradeLine {
        seller: None,
        filled: Vec::new(),
        cogs_account: None,
        vat_account: None,
        lot_no: String::new(),
        expiry: None,
        antidumping_duty: None,
        antidumping_account: None,
        unreasonable: None,
        discount: None,
        original: None,
        import_duty: None,
        excise_duty: None,
        env_duty: None,
        import_vat_code: None,
        import_vat_amount: None,
        unit: None,
        unit_price: None,
        dims: Default::default(),
        description: String::new(),
        item: Some("H1".into()),
        warehouse: Some("K1".into()),
        qty: Some(qty.into()),
        amount,
        vat_code: None,
        account: None,
        vat_amount: None,
        non_deductible: None,
        mode: None,
        stock_account: None,
    }
}

fn trade(d: Date, partner: &str, qty: &str, amount: i64) -> TradeInput {
    TradeInput::new(d, partner.into(), vec![tline(qty, amount)])
}

#[tokio::test]
async fn a_document_due_date_replaces_the_partner_terms_in_ageing() {
    let env = env_with(false).await;
    let a = &env.admin;
    env.db
        .stock()
        .add_warehouse(
            a,
            &NewWarehouseInput {
                code: "K1".into(),
                name: "Kho".into(),
            },
        )
        .await
        .unwrap();
    env.db
        .stock()
        .add_stock_item(
            a,
            &NewStockItemInput {
                code: "H1".into(),
                name: "Hàng 1".into(),
                unit: "cái".into(),
                method: "moving_average".into(),
                inventory_account: "156".into(),
                cogs_account: "632".into(),
            },
        )
        .await
        .unwrap();
    env.object("KH1", "customer").await;
    env.object("NCC1", "supplier").await;
    env.db
        .trade()
        .post_purchase(
            a,
            &trade(date!(2026 - 02 - 10), "NCC1", "100", 1_000_000),
            None,
        )
        .await
        .unwrap();
    let mut data = BTreeMap::new();
    data.insert("due_days".to_owned(), "30".to_owned());
    env.db
        .catalog_ext()
        .put_object_ext(a, "KH1", &ExtInput { data })
        .await
        .unwrap();
    env.db
        .trade()
        .post_sale(a, &trade(date!(2026 - 03 - 01), "KH1", "4", 400_000), None)
        .await
        .unwrap();
    let s2 = env
        .db
        .trade()
        .post_sale(a, &trade(date!(2026 - 03 - 05), "KH1", "2", 200_000), None)
        .await
        .unwrap();
    let id: VoucherId = s2.voucher_id.parse().unwrap();
    let ex = env.db.ext101h();
    let v = ex.voucher_due(a, id).await.unwrap();
    assert_eq!(
        (v.doc_date.as_str(), v.due_date.as_str(), v.term_days),
        ("2026-03-05", "", 30)
    );

    let age = || async {
        env.db
            .partner_aging_by(
                a,
                "131",
                date!(2026 - 04 - 15),
                Some(&[30, 60, 90]),
                None,
                Some("due"),
            )
            .await
            .unwrap()
            .rows[0]
            .buckets
            .clone()
    };
    assert_eq!(age().await, [0, 600_000, 0, 0, 0]);

    let v = ex
        .save_voucher_due(
            a,
            id,
            &VoucherDueInput {
                due_date: "2026-04-30".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(v.due_date, "2026-04-30");
    assert_eq!(age().await, [200_000, 400_000, 0, 0, 0]);

    for bad in ["2026-03-04", "30/04/2026", "2040-01-01"] {
        let e = ex
            .save_voucher_due(
                a,
                id,
                &VoucherDueInput {
                    due_date: bad.into(),
                },
            )
            .await
            .unwrap_err();
        assert_eq!(e.code, "invalid_input", "{bad}");
    }
    assert_eq!(ex.voucher_due(a, id).await.unwrap().due_date, "2026-04-30");

    let v = ex
        .save_voucher_due(
            a,
            id,
            &VoucherDueInput {
                due_date: String::new(),
            },
        )
        .await
        .unwrap();
    assert_eq!(v.due_date, "");
    assert_eq!(age().await, [0, 600_000, 0, 0, 0]);

    let other: VoucherId = "00000000-0000-7000-8000-000000000001".parse().unwrap();
    assert!(ex.voucher_due(a, other).await.is_err());
    env.verify_clean().await;
}
