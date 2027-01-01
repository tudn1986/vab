use time::macros::date;
use vab_app::stock::*;
use vab_app::trade::*;
use vab_catalog::Catalog;
use vab_reports::statements::run_statement;
use vab_testkit::*;

fn inv(series: &str, number: &str, d: time::Date) -> TradeInvoice {
    TradeInvoice {
        form_no: "1".into(),
        series: series.into(),
        number: number.into(),
        date: d,
        kind: String::new(),
    }
}

fn goods(item: &str, qty: &str, amount: i64) -> TradeLine {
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
        item: Some(item.into()),
        warehouse: Some("K1".into()),
        qty: Some(qty.into()),
        amount,
        vat_code: Some("10".into()),
        account: None,
        vat_amount: None,
        non_deductible: None,
        mode: None,
        stock_account: None,
    }
}

fn ret(amount: i64, item: Option<&str>, qty: Option<&str>, cost: Option<i64>) -> AdjustLine {
    AdjustLine {
        vat_amount: None,
        original: None,
        lots: Vec::new(),
        stock_account: None,
        cogs_account: None,
        vat_account: None,
        lot_no: String::new(),
        expiry: None,
        description: String::new(),
        amount,
        vat_code: Some("10".into()),
        account: None,
        item: item.map(Into::into),
        warehouse: item.map(|_| "K1".into()),
        qty: qty.map(Into::into),
        cost,
    }
}

fn return_doc(kind: &str, d: time::Date, number: &str, lines: Vec<AdjustLine>) -> AdjustInput {
    AdjustInput {
        original_invoice: Some(inv("C26TBB", "0000001", date!(2026 - 01 - 10))),
        invoice: Some(inv("C26TBB", number, d)),
        ..AdjustInput::new(d, kind.into(), "KH1".into(), lines)
    }
}

async fn setup() -> TestEnv {
    let env = env_with(false).await;
    let a = &env.admin;
    env.object("KH1", "customer").await;
    env.db
        .stock()
        .add_warehouse(
            a,
            &NewWarehouseInput {
                code: "K1".into(),
                name: "Kho chính".into(),
            },
        )
        .await
        .expect("warehouse");
    env.db
        .stock()
        .add_stock_item(
            a,
            &NewStockItemInput {
                code: "H1".into(),
                name: "Hàng H1".into(),
                unit: "cái".into(),
                method: "moving_average".into(),
                inventory_account: "156".into(),
                cogs_account: "632".into(),
            },
        )
        .await
        .expect("item");
    env.db
        .stock()
        .stock_receipt(
            a,
            &StockReceiptInput {
                item: "H1".into(),
                warehouse: "K1".into(),
                date: date!(2026 - 01 - 05),
                qty: "10".into(),
                amount: 1_000_000,
                counter_account: "111".into(),
                object_code: None,
                memo: String::new(),
                inventory_account: None,
            },
            None,
        )
        .await
        .expect("receipt");
    env.db
        .trade()
        .post_sale(
            a,
            &TradeInput {
                invoice: Some(inv("C26TBB", "0000001", date!(2026 - 01 - 10))),
                ..TradeInput::new(
                    date!(2026 - 01 - 10),
                    "KH1".into(),
                    vec![goods("H1", "4", 800_000)],
                )
            },
            None,
        )
        .await
        .expect("sale");
    env
}

#[tokio::test]
async fn r4_01_output_invoice_list_shows_a_sale_return_as_a_negative_row_and_ties_to_the_ledger() {
    let env = setup().await;
    env.db
        .trade_adjust()
        .post_trade_adjust(
            &env.admin,
            &return_doc(
                "sale_return",
                date!(2026 - 01 - 15),
                "0000002",
                vec![ret(200_000, None, None, None)],
            ),
            None,
        )
        .await
        .expect("return");
    let l = vab_reports::vat::invoice_list(
        &env.db,
        "output",
        date!(2026 - 01 - 01),
        date!(2026 - 01 - 31),
    )
    .await
    .expect("list");
    assert_eq!(l.rows.len(), 2);
    let neg = l.rows.iter().find(|r| r.base < 0).expect("return row");
    assert_eq!(
        (neg.base, neg.vat, neg.number.as_str()),
        (-200_000, -20_000, "0000002")
    );
    assert_eq!((l.total_base, l.total_vat), (600_000, 60_000));
    assert_eq!((l.ledger_vat, l.difference), (60_000, 0));
}

#[tokio::test]
async fn gs01_a_voucher_in_the_next_year_opens_that_year_while_the_current_one_is_still_open() {
    let env = env_with(false).await;
    let a = &env.admin;
    assert_eq!(env.db.closing_ops().list_years(a).await.unwrap().len(), 1);
    env.db
        .save_and_post(
            a,
            &voucher(
                "PC",
                date!(2027 - 01 - 05),
                vec![line("6428", "111", 1_000)],
            ),
            None,
        )
        .await
        .expect("2027 voucher");
    let years = env.db.closing_ops().list_years(a).await.unwrap();
    assert_eq!(years.len(), 2);
    let e = env
        .db
        .save_and_post(
            a,
            &voucher(
                "PC",
                date!(2029 - 01 - 05),
                vec![line("6428", "111", 1_000)],
            ),
            None,
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "period_closed");
    env.verify_clean().await;
}

#[tokio::test]
async fn gs04_a_sale_return_with_an_item_puts_the_goods_back_into_stock_at_cost() {
    let env = setup().await;
    let a = &env.admin;
    let v = env
        .db
        .trade_adjust()
        .post_trade_adjust(
            a,
            &return_doc(
                "sale_return",
                date!(2026 - 01 - 15),
                "0000002",
                vec![ret(200_000, Some("H1"), Some("1"), None)],
            ),
            None,
        )
        .await
        .expect("return");
    let nets = env.nets().await;
    assert_eq!(nets.get("156").copied(), Some(1_100_000));
    assert_eq!(nets.get("632").copied(), Some(-100_000));
    let recon = env
        .db
        .stock()
        .stock_reconciliation(a, date!(2026 - 01 - 31))
        .await
        .expect("recon");
    assert_eq!(
        (recon[0].ledger, recon[0].sub_ledger),
        (1_100_000, 1_100_000)
    );

    let run = env
        .db
        .stock()
        .stock_costing_post(a, date!(2026 - 01 - 31))
        .await
        .expect("costing");
    assert_eq!(run.total_cost, 400_000);
    let nets = env.nets().await;
    assert_eq!(nets.get("156").copied(), Some(700_000));
    assert_eq!(nets.get("632").copied(), Some(300_000));
    let recon = env
        .db
        .stock()
        .stock_reconciliation(a, date!(2026 - 01 - 31))
        .await
        .expect("recon");
    assert_eq!(recon[0].difference, 0);

    let v2 = env
        .db
        .trade_adjust()
        .post_trade_adjust(
            a,
            &return_doc(
                "sale_return",
                date!(2026 - 01 - 20),
                "0000003",
                vec![ret(200_000, Some("H1"), Some("1"), Some(90_000))],
            ),
            None,
        )
        .await
        .expect("return 2");
    assert_eq!(env.nets().await.get("156").copied(), Some(790_000));
    env.db
        .trade_adjust()
        .cancel_trade_adjust(
            a,
            vab_domain::VoucherId::from_uuid(v2.voucher_id.parse().unwrap()),
            &StockCancelInput {
                reason: "Nhập nhầm".into(),
                date: Some(date!(2026 - 01 - 20)),
            },
        )
        .await
        .expect("cancel");
    assert_eq!(env.nets().await.get("156").copied(), Some(700_000));
    let recon = env
        .db
        .stock()
        .stock_reconciliation(a, date!(2026 - 01 - 31))
        .await
        .expect("recon");
    assert_eq!(recon[0].difference, 0);
    assert!(v.active);

    let e = env
        .db
        .trade_adjust()
        .post_trade_adjust(
            a,
            &return_doc(
                "sale_discount",
                date!(2026 - 01 - 21),
                "0000004",
                vec![ret(50_000, Some("H1"), Some("1"), None)],
            ),
            None,
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "invalid_input");
    env.verify_clean().await;
}

#[tokio::test]
async fn bc03_direct_cash_flow_classifies_prepaid_expenses_other_receivables_and_customer_refunds()
{
    let env = env_with(false).await;
    pk(&env, "111", "41111", 50_000_000).await;
    pk(&env, "242", "111", 12_000_000).await;
    pk(&env, "1388", "111", 500_000).await;
    pk(&env, "521", "111", 300_000).await;
    let cat = Catalog::tt99().unwrap();
    let b03 = run_statement(
        &env.db,
        &cat,
        "B03",
        date!(2026 - 01 - 01),
        date!(2026 - 12 - 31),
    )
    .await
    .unwrap();
    let v = |code: &str| b03.rows.iter().find(|r| r.code == code).unwrap().values[0];
    assert_eq!(v("01"), -300_000);
    assert_eq!(v("02"), -12_000_000);
    assert_eq!(v("07"), -500_000);
    assert_eq!(v("45"), 0);
    assert!(
        b03.checks.iter().all(|c| c.ok),
        "mọi dòng tiền đã phân loại"
    );
}

#[tokio::test]
async fn bc03_reversed_and_refunded_cash_reduces_its_own_line() {
    let env = env_with(false).await;
    let a = &env.admin;
    pk(&env, "111", "41111", 50_000_000).await;
    pk(&env, "6351", "111", 10_000_000).await;
    let wrong = env
        .db
        .save_and_post(
            a,
            &voucher(
                "PKT",
                date!(2026 - 05 - 12),
                vec![line("6351", "111", 4_000_000)],
            ),
            None,
        )
        .await
        .expect("interest");
    env.db
        .voucher_action(
            a,
            wrong.voucher.id,
            vab_domain::workflow::WorkflowAction::Unpost,
            "ghi nhầm",
            None,
        )
        .await
        .expect("unpost");
    pk(&env, "111", "511", 2_000_000).await;
    pk(&env, "511", "111", 500_000).await;
    pk(&env, "111", "6428", 200_000).await;
    let cat = Catalog::tt99().unwrap();
    let b03 = run_statement(
        &env.db,
        &cat,
        "B03",
        date!(2026 - 01 - 01),
        date!(2026 - 12 - 31),
    )
    .await
    .unwrap();
    let v = |code: &str| b03.rows.iter().find(|r| r.code == code).unwrap().values[0];
    assert_eq!(v("01"), 1_500_000);
    assert_eq!(v("02"), 200_000);
    assert_eq!(v("04"), -10_000_000);
    assert_eq!(v("45"), 0);
    assert!(
        b03.checks.iter().all(|c| c.ok),
        "mọi dòng tiền đã phân loại"
    );
}

async fn pk(env: &TestEnv, debit: &str, credit: &str, amount: i64) {
    env.db
        .save_and_post(
            &env.admin,
            &voucher(
                "PKT",
                date!(2026 - 05 - 10),
                vec![line(debit, credit, amount)],
            ),
            None,
        )
        .await
        .expect("voucher");
}

#[tokio::test]
async fn the_foreign_currency_option_can_be_turned_on_and_only_turned_off_while_unused() {
    let env = env_with(false).await;
    let a = &env.admin;
    let s = env.db.catalog_ext();
    let c0 = s.get_company(a).await.unwrap();
    assert!(!c0.foreign_enabled);
    let input = |on: bool| vab_app::catalog_ext::CompanyInput {
        name: c0.name.clone(),
        tax_code: c0.tax_code.clone(),
        address: c0.address.clone(),
        extra: c0.extra.clone(),
        foreign_enabled: Some(on),
        expected_version: None,
    };
    env.db
        .catalog_ops()
        .set_exchange_rate(a, "USD", date!(2026 - 03 - 01), "25000")
        .await
        .unwrap();
    let mut usd = voucher(
        "BC",
        date!(2026 - 03 - 05),
        vec![vab_app::input::VoucherLineInput {
            debit_code: Some("112".into()),
            credit_code: Some("711".into()),
            original: Some(10_000),
            ..Default::default()
        }],
    );
    usd.currency = Some("USD".into());
    assert!(env.db.save_and_post(a, &usd, None).await.is_err());
    assert!(
        s.update_company(a, &input(true))
            .await
            .unwrap()
            .foreign_enabled
    );
    env.db
        .save_and_post(a, &usd, None)
        .await
        .expect("usd voucher");
    assert_eq!(env.nets().await["112"], 2_500_000);
    let e = s.update_company(a, &input(false)).await.unwrap_err();
    assert_eq!(e.code, "foreign_in_use");
    assert!(s.get_company(a).await.unwrap().foreign_enabled);
    env.verify_clean().await;
}

#[tokio::test]
async fn a_voucher_that_was_posted_and_unposted_cannot_be_deleted_and_says_why() {
    let env = env_with(false).await;
    let a = &env.admin;
    let v = env
        .db
        .save_and_post(
            a,
            &voucher(
                "PKT",
                date!(2026 - 05 - 10),
                vec![line("6428", "111", 1_000)],
            ),
            None,
        )
        .await
        .expect("voucher");
    env.db
        .voucher_action(
            a,
            v.voucher.id,
            vab_domain::workflow::WorkflowAction::Unpost,
            "kiểm thử",
            None,
        )
        .await
        .expect("unpost");
    let e = env.db.delete_voucher(a, v.voucher.id).await.unwrap_err();
    assert_eq!(e.code, "voucher_has_history");
    let d = env
        .db
        .save_voucher(
            a,
            None,
            &voucher(
                "PKT",
                date!(2026 - 05 - 11),
                vec![line("6428", "111", 2_000)],
            ),
            None,
        )
        .await
        .expect("draft");
    env.db
        .delete_voucher(a, d.voucher.id)
        .await
        .expect("delete draft");
    env.verify_clean().await;
}
