use crate::common::Api;
use axum::http::StatusCode;
use std::collections::BTreeMap;
use time::macros::date;
use vab_app::input::NewAccountInput;
use vab_catalog::Catalog;
use vab_reports::books::{BookOptions, trial_balance};
use vab_reports::statements::run_statement;
use vab_reports::tax_xml as tx;
use vab_testkit::*;

#[tokio::test]
async fn the_appendix_1a_splits_the_sales_deductions_and_ties_to_b02() {
    let env = env_with(false).await;
    let a = &env.admin;
    let p521 = env.account("521").await;
    env.db
        .catalog_ops()
        .add_account(
            a,
            &NewAccountInput {
                code: "5211".into(),
                name: "Chiết khấu thương mại".into(),
                parent: p521,
                policy_note: String::new(),
                move_balance: None,
            },
        )
        .await
        .expect("5211");
    let kh = env.object("KH01", "customer").await;
    let d = date!(2026 - 03 - 10);
    let mut sale = line("131", "511", 10_000_000);
    sale.debit_object = Some(kh);
    let mut disc = line("5211", "131", 400_000);
    disc.credit_object = Some(kh);
    for v in [
        voucher("PKT", d, vec![sale]),
        voucher("PKT", d, vec![disc]),
        voucher("PKT", d, vec![line("632", "156", 6_000_000)]),
        voucher("PKT", d, vec![line("6422", "111", 1_000_000)]),
        voucher("PKT", d, vec![line("111", "711", 300_000)]),
    ] {
        env.db.save_and_post(a, &v, None).await.expect("post");
    }
    let (from, to) = (date!(2026 - 01 - 01), date!(2026 - 12 - 31));
    let cat = Catalog::tt99().unwrap();
    let b02 = run_statement(&env.db, &cat, "B02", from, to).await.unwrap();
    let tb = trial_balance(
        &env.db,
        from,
        to,
        None,
        BookOptions {
            include_voided: false,
        },
    )
    .await
    .unwrap();
    let pl = tx::pl031a(2026, &b02, &tb, &BTreeMap::new());
    let got: Vec<(&str, i64)> = pl
        .rows
        .iter()
        .map(|r| (r.code.as_str(), r.amount))
        .collect();
    assert_eq!(
        got,
        vec![
            ("01", 10_000_000),
            ("02", 0),
            ("03", 400_000),
            ("04", 400_000),
            ("05", 0),
            ("06", 0),
            ("07", 0),
            ("08", 0),
            ("09", 7_000_000),
            ("10", 6_000_000),
            ("11", 0),
            ("12", 1_000_000),
            ("13", 0),
            ("14", 0),
            ("15", 2_600_000),
            ("16", 300_000),
            ("17", 0),
            ("18", 300_000),
            ("19", 2_900_000),
        ]
    );
    assert!(pl.warnings.is_empty(), "{:?}", pl.warnings);
    let pl = tx::pl031a(2026, &b02, &tb, &BTreeMap::from([("07".to_owned(), 5)]));
    assert_eq!(pl.amount("07"), 5);
    assert!(
        pl.warnings.iter().any(|w| w.contains("khác [03]")),
        "{:?}",
        pl.warnings
    );
    let f = vab_reports::gtgt01::build(
        &env.db,
        date!(2026 - 03 - 01),
        date!(2026 - 03 - 31),
        &BTreeMap::new(),
    )
    .await
    .unwrap();
    let payer = tx::Taxpayer {
        tax_code: "0101234567".into(),
        name: "Công ty A & B".into(),
        address: "Hà Nội".into(),
        signer: "Nguyễn Văn A".into(),
        date: date!(2026 - 04 - 15),
    };
    let x = tx::gtgt01_xml(&payer, tx::Times(0), &f).unwrap();
    for s in [
        "<maTKhai>842</maTKhai>",
        "<kieuKy>M</kieuKy><kyKKhai>03/2026</kyKKhai><kyKKhaiTuNgay>01/03/2026</kyKKhaiTuNgay><kyKKhaiDenNgay>31/03/2026</kyKKhaiDenNgay>",
        "<loaiTKhai>C</loaiTKhai><soLan>0</soLan>",
        "<tenNNT>Công ty A &amp; B</tenNNT>",
        "<ngayLapTKhai>2026-04-15</ngayLapTKhai>",
        "<ct40>",
        "<ct22>",
    ] {
        assert!(x.contains(s), "{s}\n{x}");
    }
    let f2 = vab_reports::gtgt01::build(
        &env.db,
        date!(2026 - 03 - 05),
        date!(2026 - 03 - 20),
        &BTreeMap::new(),
    )
    .await
    .unwrap();
    assert!(tx::gtgt01_xml(&payer, tx::Times(0), &f2).is_err());
    let x = tx::gtgt01_xml(&payer, tx::Times(2), &f).unwrap();
    assert!(x.contains("<loaiTKhai>B</loaiTKhai><soLan>2</soLan>"));
}

#[tokio::test]
async fn the_api_returns_the_return_xml_and_the_appendix() {
    let mut api = Api::setup("taxxml").await;
    api.login("admin", "matkhau-123").await;
    let (s, _) = api
        .json(
            "GET",
            "/api/v1/reports/tax-xml/gtgt01?from=2026-01-01&to=2026-01-31",
            None,
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let (s, v) = api
        .json(
            "GET",
            "/api/v1/reports/tax-xml/gtgt01?from=2026-01-03&to=2026-01-31",
            None,
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    let (s, _) = api
        .json("GET", "/api/v1/reports/tax-xml/tndn03?year=2026", None)
        .await;
    assert_eq!(s, StatusCode::OK);
    let (s, _) = api
        .json("GET", "/api/v1/reports/tax-xml/khac?year=2026", None)
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let v = api
        .ok(
            "GET",
            "/api/v1/cit/return-03tndn/appendix-1a?year=2026",
            None,
        )
        .await;
    assert_eq!(v["rows"].as_array().unwrap().len(), 19);
    let review = v["review"].as_str().unwrap();
    assert!(!review.is_empty() && !review.contains("DRAFT"));
}
