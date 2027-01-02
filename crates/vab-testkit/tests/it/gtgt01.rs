use std::io::Read;
use time::macros::date;
use vab_app::input::OpeningLineInput;
use vab_app::trade::*;
use vab_app::vat::VatOffsetInput;
use vab_reports::export::{self, Header};
use vab_reports::gtgt01::{Gtgt01Form, Manual, build};
use vab_testkit::*;

fn inv(number: &str, d: time::Date, sale: bool) -> TradeInvoice {
    TradeInvoice {
        form_no: "1".into(),
        series: if sale { "C26TBB" } else { "C26TAA" }.into(),
        number: number.into(),
        date: d,
        kind: String::new(),
    }
}

async fn trade(env: &TestEnv, sale: bool, d: time::Date, number: &str, amount: i64, vat: &str) {
    let input = TradeInput {
        invoice: Some(inv(number, d, sale)),
        ..TradeInput::new(
            d,
            if sale { "KH1" } else { "NCC1" }.into(),
            vec![TradeLine {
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
                account: Some(if sale { "511" } else { "6427" }.into()),
                vat_amount: None,
                non_deductible: None,
                mode: None,
                stock_account: None,
            }],
        )
    };
    if sale {
        env.db
            .trade()
            .post_sale(&env.admin, &input, None)
            .await
            .expect("sale");
    } else {
        env.db
            .trade()
            .post_purchase(&env.admin, &input, None)
            .await
            .expect("purchase");
    }
}

async fn setup() -> TestEnv {
    let env = env_with(false).await;
    env.object("KH1", "customer").await;
    env.object("NCC1", "supplier").await;
    env
}

async fn form(
    env: &TestEnv,
    from: time::Date,
    to: time::Date,
    manual: &[(&str, i64)],
) -> Gtgt01Form {
    let m: Manual = manual.iter().map(|(k, v)| ((*k).to_owned(), *v)).collect();
    build(&env.db, from, to, &m).await.expect("form")
}

fn amounts(f: &Gtgt01Form, codes: &[&str]) -> Vec<i64> {
    codes
        .iter()
        .map(|c| f.amount(c).unwrap_or_else(|| panic!("no [{c}]")))
        .collect()
}

fn has_warning(f: &Gtgt01Form, part: &str) -> bool {
    f.warnings.iter().any(|w| w.contains(part))
}

async fn july(env: &TestEnv) {
    let d = date!(2026 - 07 - 10);
    trade(env, false, d, "1", 1_000_000, "10").await;
    trade(env, false, d, "2", 500_000, "8").await;
    trade(env, false, d, "3", 200_000, "KCT").await;
    trade(env, false, d, "4", 90_000, "KKKNT").await;
    trade(env, true, d, "1", 400_000, "10").await;
    trade(env, true, d, "2", 300_000, "5").await;
    trade(env, true, d, "3", 250_000, "0").await;
    trade(env, true, d, "4", 120_000, "KCT").await;
    trade(env, true, d, "5", 80_000, "8").await;
    trade(env, true, d, "6", 60_000, "KKKNT").await;
}

#[tokio::test]
async fn july_2026_uses_the_new_form_and_maps_every_rate() {
    let env = setup().await;
    july(&env).await;
    let f = form(&env, date!(2026 - 07 - 01), date!(2026 - 07 - 31), &[]).await;
    assert_eq!(f.form, "TT89");
    assert_eq!(f.period_kind, "month");
    assert_eq!(f.period_label, "Tháng 07/2026");
    assert_eq!(
        amounts(&f, &["21", "22", "23", "24", "25"]),
        [0, 0, 1_700_000, 140_000, 140_000]
    );
    assert_eq!(amounts(&f, &["23a", "24a"]), [0, 0]);
    assert_eq!(
        amounts(&f, &["26", "29", "30", "31"]),
        [120_000, 250_000, 300_000, 15_000]
    );
    assert_eq!(
        amounts(&f, &["32", "33", "32a", "32b"]),
        [480_000, 46_400, 60_000, 0]
    );
    assert_eq!(amounts(&f, &["27", "28"]), [1_090_000, 61_400]);
    assert_eq!(amounts(&f, &["34a", "34", "35"]), [0, 1_210_000, 61_400]);
    assert_eq!(f.amount("36"), Some(-78_600));
    assert_eq!(
        amounts(&f, &["37", "38", "39a", "40a", "40b", "40"]),
        [0; 6]
    );
    assert_eq!(amounts(&f, &["41", "42", "43"]), [78_600, 0, 78_600]);
    assert_eq!(f.amount("39"), None, "mẫu mới dùng [39a]");
    let memo = f.rows.iter().find(|r| r.kind == "memo").expect("memo 8%");
    assert_eq!(
        (
            memo.value.as_ref().unwrap().amount,
            memo.tax.as_ref().unwrap().amount
        ),
        (80_000, 6_400)
    );
    assert!(has_warning(&f, "90.000") && !has_warning(&f, "200.000"));
    let editable = |code: &str| {
        f.rows
            .iter()
            .flat_map(|r| [r.value.as_ref(), r.tax.as_ref()])
            .flatten()
            .find(|c| c.code == code)
            .map(|c| c.editable)
    };
    assert_eq!(editable("22"), Some(true));
    assert_eq!(editable("32b"), Some(true));
    assert_eq!(editable("27"), Some(false));
}

#[tokio::test]
async fn manual_entries_flow_through_the_formulas() {
    let env = setup().await;
    july(&env).await;
    let (from, to) = (date!(2026 - 07 - 01), date!(2026 - 07 - 31));
    let f = form(
        &env,
        from,
        to,
        &[
            ("32b", 30_000),
            ("34a", 10_000),
            ("37", 5_000),
            ("38", 1_000),
            ("39a", 2_000),
            ("42", 50_000),
            ("23a", 300_000),
            ("24a", 30_000),
        ],
    )
    .await;
    assert_eq!(amounts(&f, &["27", "34"]), [1_060_000, 1_190_000]);
    assert_eq!(amounts(&f, &["23a", "24a"]), [300_000, 30_000]);
    assert_eq!(
        amounts(&f, &["40a", "41", "42", "43"]),
        [0, 76_600, 50_000, 26_600]
    );
    assert!(f.warnings.iter().all(|w| !w.contains("[42]")));
    let g = form(&env, from, to, &[("25", 100_000), ("42", 50_000)]).await;
    assert_eq!(g.amount("36"), Some(-38_600));
    assert_eq!(amounts(&g, &["41", "42", "43"]), [38_600, 38_600, 0]);
    assert!(has_warning(&g, "[42]"));
    let cell = g
        .rows
        .iter()
        .flat_map(|r| r.tax.as_ref())
        .find(|c| c.code == "25")
        .unwrap();
    assert!(cell.overridden && cell.source == "nhập tay");
    let h = form(&env, from, to, &[("25", 999_999)]).await;
    assert!(has_warning(&h, "[25]"));
    let k = form(&env, from, to, &[("39", 1_000)]).await;
    assert!(has_warning(&k, "[39]"));
    assert_eq!(k.amount("41"), Some(78_600));
}

#[tokio::test]
async fn old_form_before_july_2026_has_no_new_codes() {
    let env = setup().await;
    trade(&env, false, date!(2026 - 03 - 05), "1", 1_000_000, "10").await;
    trade(&env, true, date!(2026 - 03 - 20), "1", 1_500_000, "10").await;
    let f = form(
        &env,
        date!(2026 - 03 - 01),
        date!(2026 - 03 - 31),
        &[("39", 4_000)],
    )
    .await;
    assert_eq!(f.form, "TT80");
    assert_eq!(f.amount("32b"), None);
    assert_eq!(f.amount("34a"), None);
    assert_eq!(f.amount("39a"), None);
    assert_eq!(
        amounts(&f, &["24", "35", "36", "39"]),
        [100_000, 150_000, 50_000, 4_000]
    );
    assert_eq!(
        amounts(&f, &["40a", "40", "41", "43"]),
        [46_000, 46_000, 0, 0]
    );
    assert_eq!(amounts(&f, &["27", "34"]), [1_500_000, 1_500_000]);
}

async fn quarter_one(env: &TestEnv) {
    trade(env, false, date!(2026 - 01 - 05), "101", 1_000_000, "10").await;
    trade(env, true, date!(2026 - 01 - 20), "1", 800_000, "10").await;
    trade(env, true, date!(2026 - 02 - 12), "2", 500_000, "10").await;
    trade(env, false, date!(2026 - 03 - 03), "102", 400_000, "10").await;
    trade(env, true, date!(2026 - 03 - 25), "3", 100_000, "10").await;
}

#[tokio::test]
async fn carry_forward_is_chained_month_by_month() {
    let env = setup().await;
    quarter_one(&env).await;
    let m = |mo: u8| {
        let first =
            time::Date::from_calendar_date(2026, time::Month::try_from(mo).unwrap(), 1).unwrap();
        (first, vab_domain::amortization::Month::of(first).last_day())
    };
    let (a, b) = m(1);
    let jan = form(&env, a, b, &[]).await;
    assert_eq!(
        amounts(&jan, &["22", "36", "40a", "41", "43"]),
        [0, -20_000, 0, 20_000, 20_000]
    );
    let (a, b) = m(2);
    let feb = form(&env, a, b, &[]).await;
    assert_eq!(
        amounts(&feb, &["22", "36", "40a", "40", "41", "43"]),
        [20_000, 50_000, 30_000, 30_000, 0, 0]
    );
    let c22 = feb
        .rows
        .iter()
        .flat_map(|r| r.tax.as_ref())
        .find(|c| c.code == "22")
        .unwrap();
    assert_eq!(c22.source, "kỳ trước");
    assert!(has_warning(&feb, "133"));
    let over = form(&env, a, b, &[("22", 7_000)]).await;
    assert_eq!(amounts(&over, &["22", "40a"]), [7_000, 43_000]);
    assert!(!has_warning(&over, "133"));
    let big = form(&env, a, b, &[("40b", 40_000)]).await;
    assert_eq!(amounts(&big, &["40b", "40"]), [30_000, 0]);
    assert!(has_warning(&big, "[40b]"));
    let small = form(&env, a, b, &[("40b", 10_000)]).await;
    assert_eq!(amounts(&small, &["40b", "40"]), [10_000, 20_000]);
    let (a, b) = m(3);
    let mar = form(&env, a, b, &[]).await;
    assert_eq!(
        amounts(&mar, &["22", "36", "41", "43"]),
        [0, -30_000, 30_000, 30_000]
    );
    let (a, b) = m(4);
    let apr = form(&env, a, b, &[]).await;
    assert_eq!(
        amounts(&apr, &["21", "22", "36", "41", "43"]),
        [1, 30_000, 0, 30_000, 30_000]
    );
    env.db
        .vat_ops()
        .vat_offset_post(
            &env.admin,
            &VatOffsetInput {
                from: date!(2026 - 01 - 01),
                to: date!(2026 - 01 - 31),
            },
        )
        .await
        .expect("offset");
    let (a, b) = m(2);
    let feb2 = form(&env, a, b, &[]).await;
    assert_eq!(feb2.amount("22"), Some(20_000));
    assert!(!has_warning(&feb2, "133"));
}

#[tokio::test]
async fn quarters_chain_by_quarter_and_custom_ranges_use_the_ledger() {
    let env = setup().await;
    quarter_one(&env).await;
    let q1 = form(&env, date!(2026 - 01 - 01), date!(2026 - 03 - 31), &[]).await;
    assert_eq!(q1.period_kind, "quarter");
    assert_eq!(q1.period_label, "Quý 1/2026");
    assert_eq!(
        amounts(&q1, &["22", "23", "24", "35", "36", "40a", "41"]),
        [0, 1_400_000, 140_000, 140_000, 0, 0, 0]
    );
    let q2 = form(&env, date!(2026 - 04 - 01), date!(2026 - 06 - 30), &[]).await;
    assert_eq!(amounts(&q2, &["21", "22", "41"]), [1, 0, 0]);
    let c = form(&env, date!(2026 - 01 - 15), date!(2026 - 02 - 10), &[]).await;
    assert_eq!(c.period_kind, "custom");
    assert!(has_warning(&c, "Kỳ tùy chọn"));
    let c22 = c
        .rows
        .iter()
        .flat_map(|r| r.tax.as_ref())
        .find(|x| x.code == "22")
        .unwrap();
    assert_eq!((c22.amount, c22.source), (100_000, "sổ cái"));
    let x = form(&env, date!(2026 - 06 - 01), date!(2026 - 07 - 31), &[]).await;
    assert_eq!(x.form, "TT80");
    assert!(has_warning(&x, "01/07/2026"));
}

#[tokio::test]
async fn opening_balance_of_133_starts_the_chain() {
    let env = setup().await;
    let (a1331, a4118) = (env.account("1331").await, env.account("4118").await);
    let op = |account, side: &str| OpeningLineInput {
        account,
        side: side.into(),
        amount: 30_000,
        object_id: None,
        currency: None,
        original: None,
        rate: None,
    };
    env.db
        .closing_ops()
        .set_opening(&env.admin, &[op(a1331, "debit"), op(a4118, "credit")])
        .await
        .expect("opening");
    trade(&env, true, date!(2026 - 01 - 15), "1", 100_000, "10").await;
    let jan = form(&env, date!(2026 - 01 - 01), date!(2026 - 01 - 31), &[]).await;
    assert_eq!(
        amounts(&jan, &["22", "36", "40a", "41", "43"]),
        [30_000, 10_000, 0, 20_000, 20_000]
    );
    assert!(!has_warning(&jan, "133"));
    let feb = form(&env, date!(2026 - 02 - 01), date!(2026 - 02 - 28), &[]).await;
    assert_eq!(amounts(&feb, &["21", "22"]), [1, 20_000]);
}

#[tokio::test]
async fn empty_period_and_bad_input_are_handled() {
    let env = setup().await;
    let empty = form(&env, date!(2026 - 07 - 01), date!(2026 - 07 - 31), &[]).await;
    assert_eq!(empty.amount("21"), Some(1));
    assert_eq!(empty.amount("43"), Some(0));
    let mut q = std::collections::HashMap::new();
    q.insert("m37".to_owned(), "-5".to_owned());
    assert!(vab_reports::gtgt01::parse_manual(&q).is_err());
}

fn part(xlsx: &[u8], name: &str) -> String {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(xlsx)).expect("an xlsx is a zip");
    let mut f = z.by_name(name).unwrap_or_else(|_| panic!("{name} missing"));
    let mut s = String::new();
    f.read_to_string(&mut s).unwrap();
    s
}

#[tokio::test]
async fn excel_export_holds_numbers_by_code() {
    let env = setup().await;
    july(&env).await;
    let f = form(&env, date!(2026 - 07 - 01), date!(2026 - 07 - 31), &[]).await;
    let h = Header {
        company: "Công ty TNHH Thử Nghiệm".into(),
        address: "1 Phố Thử".into(),
        tax_code: "0101234567".into(),
        form: f.form_name.into(),
        title: "TỜ KHAI THUẾ GIÁ TRỊ GIA TĂNG".into(),
        period: "Từ ngày 2026-07-01 đến ngày 2026-07-31".into(),
    };
    let x = export::gtgt01_xlsx(&h, &f).expect("xlsx");
    let sheet = part(&x, "xl/worksheets/sheet1.xml");
    let strings = part(&x, "xl/sharedStrings.xml");
    for code in ["[22]", "[27]", "[32b]", "[34a]", "[39a]", "[40a]", "[43]"] {
        assert!(strings.contains(code), "thiếu mã {code}");
    }
    for v in ["1700000", "140000", "61400", "-78600", "78600", "1210000"] {
        assert!(sheet.contains(&format!("<v>{v}</v>")), "thiếu số {v}");
    }
}
