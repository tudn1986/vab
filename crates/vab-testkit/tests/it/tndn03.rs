use std::collections::HashMap;
use std::io::Read;
use time::macros::date;
use vab_app::cit::*;
use vab_reports::export::{self, Header};
use vab_reports::tndn03::{Manual, Tndn03Form, build, parse_manual};
use vab_store_sqlite::create_data;
use vab_testkit::*;

const M: i64 = 1_000_000;

fn adj(direction: &str, category: &str, amount: i64, reason: &str) -> CitAdjustmentView {
    CitAdjustmentView {
        id: 0,
        date: "2026-03-15".into(),
        direction: direction.into(),
        amount,
        reason: reason.into(),
        category: category.into(),
    }
}

fn base() -> CitReturnInputs {
    CitReturnInputs {
        year: 2026,
        profit: 600 * M,
        rate_bp: 2000,
        adjustments: vec![
            adj("add", "B4", 20 * M, "Tiền phạt"),
            adj("add", "B7", 10 * M, "Khác"),
            adj("sub", "B12a", 40 * M, "Nghiên cứu phát triển"),
            adj("sub", "C2", 30 * M, "Cổ tức được miễn thuế"),
        ],
        losses: vec![CitLossYear {
            year: 2025,
            amount: 200 * M,
            used_before: 0,
            used_now: 0,
        }],
        year_run: None,
        provisional_recorded: 112 * M,
    }
}

fn amounts(f: &Tndn03Form, codes: &[&str]) -> Vec<i64> {
    codes
        .iter()
        .map(|c| f.amount(c).unwrap_or_else(|| panic!("thiếu chỉ tiêu {c}")))
        .collect()
}

fn manual(pairs: &[(&str, i64)]) -> Manual {
    pairs.iter().map(|(k, v)| ((*k).to_owned(), *v)).collect()
}

fn has_warning(f: &Tndn03Form, part: &str) -> bool {
    f.warnings.iter().any(|w| w.contains(part))
}

#[test]
fn the_return_follows_the_formulas() {
    let f = build(&base(), &Manual::new());
    assert_eq!(
        amounts(
            &f,
            &[
                "A1", "B1", "B4", "B7", "B8", "B12", "B12a", "B13", "B14", "B15"
            ]
        ),
        vec![
            600 * M,
            30 * M,
            20 * M,
            10 * M,
            40 * M,
            40 * M,
            40 * M,
            590 * M,
            590 * M,
            0
        ]
    );
    assert_eq!(
        amounts(
            &f,
            &[
                "C1", "C2", "C3a", "C3", "C4", "C6", "C7", "C7a", "C9", "C10", "C17"
            ]
        ),
        vec![
            590 * M,
            30 * M,
            200 * M,
            200 * M,
            360 * M,
            360 * M,
            360 * M,
            2000,
            72 * M,
            0,
            72 * M
        ]
    );
    assert_eq!(
        amounts(&f, &["E1", "E", "G2", "G", "H1", "I1", "I2", "I"]),
        vec![
            72 * M,
            72 * M,
            112 * M,
            112 * M,
            -40 * M,
            -40 * M,
            0,
            -40 * M
        ]
    );
    assert!(has_warning(&f, "G2 đang lấy theo thuế TNDN tạm tính"));
    assert!(!has_warning(&f, "Thông tư 80/2021"));
    assert_eq!(f.losses.len(), 1);
    let l = &f.losses[0];
    assert_eq!(
        (
            l.year,
            l.amount,
            l.used_before,
            l.used_now,
            l.remaining,
            l.last_year
        ),
        (2025, 200 * M, 0, 200 * M, 0, 2030)
    );
    let c7a = f
        .rows
        .iter()
        .filter_map(|r| r.cell.as_ref())
        .find(|c| c.code == "C7a")
        .unwrap();
    assert_eq!((c7a.unit, c7a.editable), ("bp", false));
}

#[test]
fn manual_entries_override_and_flow_through() {
    let f = build(
        &base(),
        &manual(&[
            ("C8", 100 * M),
            ("C8a", 1000),
            ("C11", 2 * M),
            ("C16", 10 * M),
        ]),
    );
    assert_eq!(
        amounts(&f, &["C6", "C7", "C8", "C8a", "C9", "C10", "C17", "E1"]),
        vec![
            360 * M,
            260 * M,
            100 * M,
            1000,
            62 * M,
            2 * M,
            50 * M,
            50 * M
        ]
    );
    let c8 = f
        .rows
        .iter()
        .filter_map(|r| r.cell.as_ref())
        .find(|c| c.code == "C8")
        .unwrap();
    assert!(c8.overridden && c8.editable);
    assert_eq!(c8.source, "nhập tay");
    let g = build(&base(), &manual(&[("G2", 100 * M)]));
    assert_eq!(
        amounts(&g, &["G2", "H1", "I1"]),
        vec![100 * M, -28 * M, -28 * M]
    );
    assert!(!has_warning(&g, "G2 đang lấy"));
}

#[test]
fn real_estate_activity_is_split_from_the_business() {
    let f = build(&base(), &manual(&[("B15", 50 * M)]));
    assert_eq!(
        amounts(
            &f,
            &[
                "B14", "B15", "C1", "C4", "C17", "D1", "D3", "D5", "D6", "D8", "E2", "E3", "E"
            ]
        ),
        vec![
            540 * M,
            50 * M,
            540 * M,
            310 * M,
            62 * M,
            50 * M,
            50 * M,
            50 * M,
            10 * M,
            10 * M,
            10 * M,
            10 * M,
            72 * M
        ]
    );
    assert_eq!(
        amounts(&f, &["H1", "H2", "I1", "I2", "I"]),
        vec![-50 * M, 10 * M, -50 * M, 10 * M, -40 * M]
    );
}

#[test]
fn losses_and_limits_are_reported_not_hidden() {
    let mut inp = base();
    inp.profit = -100 * M;
    inp.adjustments.clear();
    inp.losses.clear();
    inp.provisional_recorded = 0;
    let f = build(&inp, &Manual::new());
    assert_eq!(
        amounts(&f, &["B13", "C4", "C9", "C17", "E", "I"]),
        vec![-100 * M, -100 * M, 0, 0, 0, 0]
    );
    assert!(has_warning(&f, "Thu nhập tính thuế C4 âm"));
    assert!(f.losses.is_empty());

    let mut inp = base();
    inp.losses = vec![
        CitLossYear {
            year: 2020,
            amount: 500 * M,
            used_before: 0,
            used_now: 0,
        },
        CitLossYear {
            year: 2025,
            amount: 50 * M,
            used_before: 0,
            used_now: 0,
        },
    ];
    let f = build(&inp, &Manual::new());
    assert_eq!(f.amount("C3a"), Some(50 * M));
    let rows: Vec<(i32, i64, i64)> = f
        .losses
        .iter()
        .map(|l| (l.year, l.used_now, l.remaining))
        .collect();
    assert_eq!(rows, vec![(2020, 0, 500 * M), (2025, 50 * M, 0)]);

    let f = build(&base(), &manual(&[("C16", 90 * M)]));
    assert_eq!(f.amount("C17"), Some(0));
    assert!(has_warning(&f, "vượt thuế C9"));

    let f = build(&base(), &manual(&[("C5", 400 * M)]));
    assert_eq!(
        amounts(&f, &["C5", "C6", "C9", "C17"]),
        vec![360 * M, 0, 0, 0]
    );
    assert!(has_warning(
        &f,
        "C5 (400.000.000) vượt thu nhập tính thuế C4 (360.000.000)"
    ));
    let f = build(&base(), &manual(&[("C8", 10 * M)]));
    assert_eq!(amounts(&f, &["C7", "C9"]), vec![350 * M, 70 * M]);
    assert!(has_warning(&f, "chưa nhập thuế suất C8a"));
}

#[test]
fn years_before_2026_warn_about_the_old_form() {
    let mut inp = base();
    inp.year = 2025;
    let f = build(&inp, &Manual::new());
    assert!(has_warning(&f, "Thông tư 80/2021"));
    assert_eq!(
        (f.from.as_str(), f.to.as_str()),
        ("2025-01-01", "2025-12-31")
    );
}

#[test]
fn manual_parameters_are_validated() {
    let q = |pairs: &[(&str, &str)]| -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect()
    };
    let ok = parse_manual(&q(&[
        ("mC8", "100"),
        ("mC8a", " 1000 "),
        ("mG2", ""),
        ("year", "2026"),
    ]))
    .unwrap();
    assert_eq!(ok, manual(&[("C8", 100), ("C8a", 1000)]));
    assert!(parse_manual(&q(&[("mC8", "abc")])).is_err());
    assert!(parse_manual(&q(&[("mC8", "-5")])).is_err());
    assert!(parse_manual(&q(&[("mC8a", "10001")])).is_err());
    assert!(parse_manual(&q(&[("mZZ", "1")])).unwrap().is_empty());
}

async fn cit_env() -> TestEnv {
    let dir = temp_dir("tndn03");
    let mut input = create_input("tndn03", false);
    input.books_start_date = date!(2025 - 01 - 01);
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

async fn post(env: &TestEnv, d: time::Date, debit: &str, credit: &str, amount: i64) {
    env.db
        .save_and_post(
            &env.admin,
            &voucher("PKT", d, vec![line(debit, credit, amount)]),
            None,
        )
        .await
        .expect("voucher");
}

fn run(year: i32, period: &str) -> CitRunInput {
    CitRunInput {
        year,
        period: period.into(),
    }
}

fn input(
    date: time::Date,
    direction: &str,
    category: &str,
    amount: i64,
    reason: &str,
) -> CitAdjustmentInput {
    CitAdjustmentInput {
        date,
        direction: direction.into(),
        amount,
        reason: reason.into(),
        category: category.into(),
    }
}

#[tokio::test]
async fn the_ledger_feeds_the_return_before_and_after_the_year_is_filed() {
    let env = cit_env().await;
    let a = &env.admin;
    post(&env, date!(2025 - 06 - 10), "111", "511", 100 * M).await;
    post(&env, date!(2025 - 08 - 10), "6421", "111", 300 * M).await;
    env.db.cit().cit_post(a, &run(2025, "Y")).await.unwrap();
    env.db
        .closing_ops()
        .closing_post(a, date!(2025 - 01 - 01), date!(2025 - 12 - 31))
        .await
        .unwrap();
    for p in env.db.catalog_ops().list_periods(a).await.unwrap() {
        env.db.catalog_ops().lock_period(a, p.id).await.unwrap();
    }
    let first = env.db.closing_ops().list_years(a).await.unwrap()[0].id;
    env.db.closing_ops().close_year(a, first).await.unwrap();
    post(&env, date!(2026 - 02 - 10), "111", "511", 1_000 * M).await;
    post(&env, date!(2026 - 03 - 01), "6421", "111", 400 * M).await;
    post(&env, date!(2026 - 03 - 02), "6271", "111", 50 * M).await;
    let d = date!(2026 - 03 - 15);
    let default_add = env
        .db
        .cit()
        .add_cit_adjustment(a, &input(d, "add", "", 20 * M, "Tiền phạt"))
        .await
        .unwrap();
    let default_sub = env
        .db
        .cit()
        .add_cit_adjustment(a, &input(d, "sub", "", 30 * M, "Cổ tức"))
        .await
        .unwrap();
    assert_eq!(
        (default_add.category.as_str(), default_sub.category.as_str()),
        ("B4", "C2")
    );
    env.db
        .cit()
        .add_cit_adjustment(a, &input(d, "add", "B7", 10 * M, "Khác"))
        .await
        .unwrap();
    env.db
        .cit()
        .add_cit_adjustment(a, &input(d, "sub", "B12a", 40 * M, "R&D"))
        .await
        .unwrap();
    for (dir, cat) in [("add", "B9"), ("sub", "B4"), ("add", "ZZ")] {
        let e = env
            .db
            .cit()
            .add_cit_adjustment(a, &input(d, dir, cat, 1, "x"))
            .await
            .expect_err("category");
        assert_eq!(e.code, "invalid_input", "{dir}/{cat}");
    }
    let q1 = env.db.cit().cit_post(a, &run(2026, "Q1")).await.unwrap();
    assert_eq!((q1.taxable_income, q1.due), (560 * M, 112 * M));

    let inp = env.db.cit().cit_return_inputs(a, 2026).await.unwrap();
    assert!(inp.year_run.is_none());
    assert_eq!(
        (inp.profit, inp.provisional_recorded, inp.rate_bp),
        (600 * M, 112 * M, 2000)
    );
    let before = build(&inp, &Manual::new());
    assert_eq!(
        amounts(&before, &["A1", "B13", "C2", "C3a", "C4", "C17", "G2", "I"]),
        vec![
            600 * M,
            590 * M,
            30 * M,
            200 * M,
            360 * M,
            72 * M,
            112 * M,
            -40 * M
        ]
    );

    let y = env.db.cit().cit_post(a, &run(2026, "Y")).await.unwrap();
    assert_eq!(
        (y.loss_used, y.taxable_income, y.tax_ytd, y.due),
        (200 * M, 360 * M, 72 * M, -40 * M)
    );
    let inp = env.db.cit().cit_return_inputs(a, 2026).await.unwrap();
    assert!(inp.year_run.is_some());
    let after = build(&inp, &Manual::new());
    assert_eq!(
        amounts(&after, &["A1", "B13", "C2", "C3a", "C4", "C17", "G2", "I"]),
        vec![
            600 * M,
            590 * M,
            30 * M,
            200 * M,
            360 * M,
            72 * M,
            112 * M,
            -40 * M
        ]
    );
    let l = &after.losses[0];
    assert_eq!(
        (l.year, l.used_before, l.used_now, l.remaining),
        (2025, 0, 200 * M, 0)
    );
    assert!(!has_warning(&after, "thay đổi sau khi ghi sổ thuế"));

    post(&env, date!(2026 - 11 - 05), "6421", "111", 10 * M).await;
    let inp = env.db.cit().cit_return_inputs(a, 2026).await.unwrap();
    let late = build(&inp, &Manual::new());
    assert_eq!(late.amount("A1"), Some(590 * M));
    assert!(has_warning(
        &late,
        "lợi nhuận kế toán 600.000.000 nhưng sổ hiện tại là 590.000.000"
    ));
}

#[tokio::test]
async fn an_empty_year_gives_a_zero_return() {
    let env = cit_env().await;
    let inp = env
        .db
        .cit()
        .cit_return_inputs(&env.admin, 2026)
        .await
        .unwrap();
    assert_eq!(
        (inp.profit, inp.losses.len(), inp.year_run.is_none()),
        (0, 0, true)
    );
    let f = build(&inp, &Manual::new());
    assert_eq!(f.amount("I"), Some(0));
}

fn part(xlsx: &[u8], name: &str) -> String {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(xlsx)).expect("an xlsx is a zip");
    let mut f = z.by_name(name).unwrap_or_else(|_| panic!("{name} missing"));
    let mut s = String::new();
    f.read_to_string(&mut s).unwrap();
    s
}

#[test]
fn excel_export_holds_numbers_by_code() {
    let f = build(&base(), &Manual::new());
    let h = Header {
        company: "Công ty TNHH Thử Nghiệm".into(),
        address: "1 Phố Thử".into(),
        tax_code: "0101234567".into(),
        form: f.form_name.into(),
        title: "TỜ KHAI QUYẾT TOÁN THUẾ THU NHẬP DOANH NGHIỆP".into(),
        period: "Từ ngày 2026-01-01 đến ngày 2026-12-31".into(),
    };
    let x = export::tndn03_xlsx(&h, &f).expect("xlsx");
    let sheet = part(&x, "xl/worksheets/sheet1.xml");
    let strings = part(&x, "xl/sharedStrings.xml");
    for code in ["[A1]", "[B13]", "[C3a]", "[C7a]", "[C17]", "[G2]", "[I1]"] {
        assert!(strings.contains(code), "thiếu mã {code}");
    }
    for v in [
        "600000000",
        "590000000",
        "360000000",
        "72000000",
        "-40000000",
        "<v>20</v>",
    ] {
        let needle = if v.starts_with('<') {
            v.to_owned()
        } else {
            format!("<v>{v}</v>")
        };
        assert!(sheet.contains(&needle), "thiếu số {v}");
    }
    assert!(strings.contains("Phụ lục 03-2/TNDN"));
}
