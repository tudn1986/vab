use time::Date;
use time::macros::date;
use vab_app::stock::*;
use vab_app::trade::*;
use vab_reports::dnsn_books::dnsn_book;
use vab_reports::ledger_sets::LedgerSetBook;
use vab_reports::statements::run_statement;
use vab_store_sqlite::create_data;
use vab_testkit::*;

async fn env_regime(package: &str) -> TestEnv {
    let dir = temp_dir("regime");
    let mut input = create_input("test", false);
    input.rule_package = package.into();
    let db = create_data(&dir, &input).await.expect("create data");
    let login = db.login("admin", "matkhau-123").await.expect("login");
    let admin = db.authenticate(&login.token).await.expect("auth").actor;
    TestEnv {
        dir,
        db,
        admin,
        admin_token: login.token,
    }
}

async fn post(env: &TestEnv, d: Date, dr: &str, cr: &str, amount: i64) {
    env.db
        .save_and_post(
            &env.admin,
            &voucher("PKT", d, vec![line(dr, cr, amount)]),
            None,
        )
        .await
        .unwrap_or_else(|e| panic!("{d} {dr}/{cr}: {e:?}"));
}

fn val(r: &vab_reports::statements::StatementResult, code: &str) -> i64 {
    r.rows
        .iter()
        .find(|x| x.code == code)
        .unwrap_or_else(|| panic!("mã {code}"))
        .values[0]
}

async fn month_of_business(env: &TestEnv) {
    let d = date!(2026 - 01 - 15);
    post(env, date!(2026 - 01 - 02), "1121", "4111", 100_000_000).await;
    post(env, d, "1111", "5111", 30_000_000).await;
    post(env, d, "5111", "1111", 1_000_000).await;
    post(env, d, "632", "1121", 12_000_000).await;
    post(env, d, "6421", "1111", 2_000_000).await;
    post(env, d, "6422", "1121", 5_000_000).await;
    post(env, d, "1121", "515", 500_000).await;
    post(env, d, "6358", "1121", 300_000).await;
    env.db
        .closing_ops()
        .closing_post(&env.admin, date!(2026 - 01 - 01), date!(2026 - 01 - 31))
        .await
        .expect("kết chuyển");
}

#[tokio::test]
async fn tt133_data_uses_the_small_business_chart_and_forms() {
    let env = env_regime("VN-TT133-2016").await;
    let cat = env.db.rule_catalog().await.expect("gói quy tắc");
    assert_eq!(cat.regime, "TT133");
    let accounts = env
        .db
        .catalog_ops()
        .list_accounts(&env.admin)
        .await
        .unwrap();
    let has = |c: &str| accounts.iter().any(|a| a.code.as_str() == c);
    assert!(has("6421") && has("6422") && has("3385") && has("5111"));
    assert!(!has("641") && !has("521") && !has("621"));

    month_of_business(&env).await;
    let nets = env.nets().await;
    assert_eq!(nets.get("911").copied().unwrap_or(0), 0);
    assert_eq!(nets["4212"], -10_200_000);

    let (from, to) = (date!(2026 - 01 - 01), date!(2026 - 01 - 31));
    let b02 = run_statement(&env.db, &cat, "B02", from, to)
        .await
        .expect("B02-DNN");
    assert_eq!(
        (
            val(&b02, "01"),
            val(&b02, "02"),
            val(&b02, "10"),
            val(&b02, "11")
        ),
        (30_000_000, 1_000_000, 29_000_000, 12_000_000)
    );
    assert_eq!(
        (val(&b02, "21"), val(&b02, "22"), val(&b02, "24")),
        (500_000, 300_000, 7_000_000)
    );
    assert_eq!(
        (val(&b02, "30"), val(&b02, "50"), val(&b02, "60")),
        (10_200_000, 10_200_000, 10_200_000)
    );

    let b01 = run_statement(&env.db, &cat, "B01", from, to)
        .await
        .expect("B01a-DNN");
    assert_eq!(val(&b01, "200"), val(&b01, "500"));
    assert_eq!(val(&b01, "200"), 110_200_000);
    assert!(b01.checks.iter().all(|c| c.ok), "{:?}", b01.checks);

    let b03 = run_statement(&env.db, &cat, "B03", from, to)
        .await
        .expect("B03-DNN");
    assert!(!b03.rows.is_empty());
    assert_eq!(
        cat.statement("B01").and_then(|d| d.form.clone()).as_deref(),
        Some("B01a-DNN")
    );
    env.verify_clean().await;
}

#[tokio::test]
async fn tt133_sales_post_to_the_detail_accounts() {
    let env = env_regime("VN-TT133-2016").await;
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
        .expect("kho");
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
        .expect("hàng");
    env.object("KH1", "customer").await;
    env.object("NCC1", "supplier").await;
    let line = |qty: &str, amount: i64| TradeLine {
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
        vat_code: Some("10".into()),
        account: None,
        vat_amount: None,
        non_deductible: None,
        mode: None,
        stock_account: None,
    };
    let doc = |partner: &str, number: &str, settlement: &str, l: TradeLine| TradeInput {
        invoice: Some(TradeInvoice {
            form_no: "1".into(),
            series: "C26TAA".into(),
            number: number.into(),
            date: date!(2026 - 01 - 10),
            kind: String::new(),
        }),
        settlement: settlement.into(),
        ..TradeInput::new(date!(2026 - 01 - 10), partner.into(), vec![l])
    };
    env.db
        .trade()
        .post_purchase(
            a,
            &doc("NCC1", "0000101", "credit", line("10", 1_000_000)),
            None,
        )
        .await
        .expect("mua");
    let s = env
        .db
        .trade()
        .post_sale(a, &doc("KH1", "0000001", "cash", line("4", 800_000)), None)
        .await
        .expect("bán thu tiền mặt");
    assert_eq!(s.gross_amount, 880_000);
    let nets = env.nets().await;
    assert_eq!(nets.get("5111").copied(), Some(-800_000));
    assert_eq!(nets.get("1111").copied(), Some(880_000));
    assert_eq!(nets.get("156").copied(), Some(1_000_000));
    env.verify_clean().await;
}

#[tokio::test]
async fn tt58_data_makes_the_micro_business_statements() {
    let env = env_regime("VN-TT58-2026").await;
    let cat = env.db.rule_catalog().await.expect("gói quy tắc");
    assert_eq!(cat.regime, "TT58");
    month_of_business(&env).await;
    let (from, to) = (date!(2026 - 01 - 01), date!(2026 - 01 - 31));
    let b02 = run_statement(&env.db, &cat, "B02", from, to)
        .await
        .expect("B02-DNSN");
    assert_eq!((val(&b02, "01"), val(&b02, "02")), (29_500_000, 19_300_000));
    assert_eq!(
        (val(&b02, "03"), val(&b02, "10"), val(&b02, "20")),
        (10_200_000, 0, 10_200_000)
    );
    let b01 = run_statement(&env.db, &cat, "B01", from, to)
        .await
        .expect("B01-DNSN");
    assert_eq!(val(&b01, "200"), val(&b01, "500"));
    assert_eq!(val(&b01, "420"), 10_200_000);
    assert!(
        cat.statement("B03").is_none(),
        "TT 58 không lập báo cáo lưu chuyển tiền tệ"
    );
    assert!(run_statement(&env.db, &cat, "B03", from, to).await.is_err());

    let sum = |b: &LedgerSetBook, prefix: &str, suffix: &str| {
        b.summary
            .iter()
            .find(|x| x.label.starts_with(prefix) && x.label.ends_with(suffix))
            .unwrap_or_else(|| panic!("{prefix} … {suffix}: {:?}", b.summary))
            .amount
    };
    let s2b = dnsn_book(&env.db, "S2b-DNSN", from, to)
        .await
        .expect("S2b-DNSN");
    assert_eq!(sum(&s2b, "Cộng doanh thu", ""), 29_500_000);
    assert_eq!(sum(&s2b, "Cộng chi phí", ""), 19_300_000);
    let s2d = dnsn_book(&env.db, "s2d-dnsn", from, to)
        .await
        .expect("S2d-DNSN");
    assert_eq!(s2d.form, "S2d-DNSN");
    assert_eq!(sum(&s2d, "TK 111", "Số dư cuối kỳ"), 27_000_000);
    assert_eq!(sum(&s2d, "TK 112", "Số dư cuối kỳ"), 83_200_000);
    assert!(dnsn_book(&env.db, "S9-DNSN", from, to).await.is_err());
    env.verify_clean().await;
}

#[tokio::test]
async fn unknown_package_is_refused_and_tt99_stays_the_default() {
    let dir = temp_dir("regime-bad");
    let mut input = create_input("test", false);
    input.rule_package = "VN-TT00-1900".into();
    assert!(create_data(&dir, &input).await.is_err());
    let env = env_with(false).await;
    assert_eq!(env.db.rule_catalog().await.unwrap().regime, "TT99");
}

#[tokio::test]
async fn tt133_cit_appendix_reads_the_dnn_codes() {
    let env = env_regime("VN-TT133-2016").await;
    month_of_business(&env).await;
    let cat = env.db.rule_catalog().await.unwrap();
    let (from, to) = (date!(2026 - 01 - 01), date!(2026 - 12 - 31));
    let b02 = run_statement(&env.db, &cat, "B02", from, to).await.unwrap();
    let tb = vab_reports::books::trial_balance(
        &env.db,
        from,
        to,
        None,
        vab_reports::books::BookOptions {
            include_voided: false,
        },
    )
    .await
    .unwrap();
    let pl = vab_reports::tax_xml::pl031a(2026, &b02, &tb, &std::collections::BTreeMap::new());
    for (code, amount) in [
        ("01", 30_000_000),
        ("03", 1_000_000),
        ("08", 500_000),
        ("10", 12_000_000),
        ("11", 2_000_000),
        ("12", 5_000_000),
        ("13", 300_000),
        ("19", 10_200_000),
    ] {
        assert_eq!(pl.amount(code), amount, "[{code}]");
    }
    assert!(
        !pl.warnings.iter().any(|w| w.contains("khác B02")),
        "{:?}",
        pl.warnings
    );
}
