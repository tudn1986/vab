use time::macros::date;
use vab_app::stock::StockCancelInput;
use vab_app::trade::*;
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

fn service(account: &str, amount: i64, vat: &str) -> TradeLine {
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
        description: "Dịch vụ".into(),
        item: None,
        warehouse: None,
        qty: None,
        amount,
        vat_code: Some(vat.into()),
        account: Some(account.into()),
        vat_amount: None,
        non_deductible: None,
        mode: None,
        stock_account: None,
    }
}

async fn balance(env: &TestEnv, account: &str, object: Option<&str>) -> i64 {
    let mut c = env.db.write_conn().await.expect("conn");
    let sql = if object.is_some() {
        "SELECT COALESCE(SUM(CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END), 0) FROM ledger_line l \
         JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
         JOIN accounting_object o ON o.id = l.object_id \
         WHERE a.code = ?1 AND o.code = ?2 AND e.voided = 0"
    } else {
        "SELECT COALESCE(SUM(CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END), 0) FROM ledger_line l \
         JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
         WHERE a.code = ?1 AND e.voided = 0"
    };
    if let Some(obj) = object {
        sqlx::query_scalar(sql)
            .bind(account)
            .bind(obj)
            .fetch_one(&mut *c)
            .await
            .expect("balance")
    } else {
        sqlx::query_scalar(sql)
            .bind(account)
            .fetch_one(&mut *c)
            .await
            .expect("balance")
    }
}

async fn setup() -> TestEnv {
    let env = env_with(false).await;
    env.object("KH1", "customer").await;
    env.object("NCC1", "supplier").await;
    env.db
        .trade()
        .post_sale(
            &env.admin,
            &TradeInput {
                invoice: Some(inv("C26TBB", "0000001", date!(2026 - 01 - 10))),
                ..TradeInput::new(
                    date!(2026 - 01 - 10),
                    "KH1".into(),
                    vec![service("511", 1_000_000, "10")],
                )
            },
            None,
        )
        .await
        .expect("sale");
    env.db
        .trade()
        .post_purchase(
            &env.admin,
            &TradeInput {
                invoice: Some(inv("C26TAA", "0000101", date!(2026 - 01 - 05))),
                ..TradeInput::new(
                    date!(2026 - 01 - 05),
                    "NCC1".into(),
                    vec![service("6428", 2_000_000, "10")],
                )
            },
            None,
        )
        .await
        .expect("purchase");
    env
}

#[tokio::test]
async fn sale_return_reverses_revenue_vat_and_receivable() {
    let env = setup().await;
    let a = &env.admin;
    let input = AdjustInput {
        original_invoice: Some(inv("C26TBB", "0000001", date!(2026 - 01 - 10))),
        ..AdjustInput::new(
            date!(2026 - 01 - 15),
            "sale_return".into(),
            "KH1".into(),
            vec![AdjustLine {
                vat_amount: None,
                original: None,
                lots: Vec::new(),
                stock_account: None,
                cogs_account: None,
                vat_account: None,
                lot_no: String::new(),
                expiry: None,
                description: String::new(),
                amount: 200_000,
                vat_code: Some("10".into()),
                account: None,
                item: None,
                warehouse: None,
                qty: None,
                cost: None,
            }],
        )
    };
    let v = env
        .db
        .trade_adjust()
        .post_trade_adjust(a, &input, None)
        .await
        .expect("return");
    assert_eq!(
        (v.net_amount, v.vat_amount, v.gross_amount),
        (200_000, 20_000, 220_000)
    );
    assert!(v.active);
    assert_eq!(balance(&env, "521", None).await, 200_000);
    assert_eq!(balance(&env, "33311", None).await, -(100_000 - 20_000));
    assert_eq!(balance(&env, "131", Some("KH1")).await, 1_100_000 - 220_000);

    let s = vab_reports::vat::summary(&env.db, date!(2026 - 01 - 01), date!(2026 - 01 - 31))
        .await
        .expect("summary");
    assert_eq!(s.output_base, 1_000_000 - 200_000);
    assert_eq!(s.output_vat, 100_000 - 20_000);
    assert_eq!(s.output_returns_discounts_base, 200_000);
    assert_eq!(s.output_returns_discounts_vat, 20_000);

    let vid = vab_domain::VoucherId::from_uuid(v.voucher_id.parse().expect("uuid"));
    env.db
        .trade_adjust()
        .cancel_trade_adjust(
            a,
            vid,
            &StockCancelInput {
                reason: "Sai số tiền".into(),
                date: None,
            },
        )
        .await
        .expect("cancel");
    assert_eq!(balance(&env, "521", None).await, 0);
    let after = env
        .db
        .trade_adjust()
        .get_trade_adjust(a, vid)
        .await
        .expect("get");
    assert!(!after.active);
}

#[tokio::test]
async fn purchase_discount_requires_an_explicit_account_and_reduces_input_vat() {
    let env = setup().await;
    env.account_rules("block").await;
    let a = &env.admin;
    let missing = AdjustInput {
        original_invoice: Some(inv("C26TAA", "0000101", date!(2026 - 01 - 05))),
        ..AdjustInput::new(
            date!(2026 - 01 - 20),
            "purchase_discount".into(),
            "NCC1".into(),
            vec![AdjustLine {
                vat_amount: None,
                original: None,
                lots: Vec::new(),
                stock_account: None,
                cogs_account: None,
                vat_account: None,
                lot_no: String::new(),
                expiry: None,
                description: String::new(),
                amount: 100_000,
                vat_code: Some("10".into()),
                account: None,
                item: None,
                warehouse: None,
                qty: None,
                cost: None,
            }],
        )
    };
    let err = env
        .db
        .trade_adjust()
        .post_trade_adjust(a, &missing, None)
        .await
        .expect_err("needs account");
    assert_eq!(err.code, "account_missing");

    let mut input = missing;
    input.lines[0].account = Some("6428".into());
    let v = env
        .db
        .trade_adjust()
        .post_trade_adjust(a, &input, None)
        .await
        .expect("discount");
    assert_eq!(
        (v.net_amount, v.vat_amount, v.gross_amount),
        (100_000, 10_000, 110_000)
    );
    assert_eq!(balance(&env, "6428", None).await, 2_000_000 - 100_000);
    assert_eq!(balance(&env, "1331", None).await, 200_000 - 10_000);
    assert_eq!(
        balance(&env, "331", Some("NCC1")).await,
        -(2_200_000 - 110_000)
    );

    let s = vab_reports::vat::summary(&env.db, date!(2026 - 01 - 01), date!(2026 - 01 - 31))
        .await
        .expect("summary");
    assert_eq!(s.input_base, 2_000_000 - 100_000);
    assert_eq!(s.input_vat, 200_000 - 10_000);
    assert_eq!(s.input_returns_discounts_base, 100_000);
    assert_eq!(s.input_returns_discounts_vat, 10_000);
}
