use time::Date;
use time::macros::date;
use vab_app::advance::ReasonInput;
use vab_app::comparative::*;
use vab_app::input::{OpeningLineInput, OpeningSaveInput, VoucherLineInput};
use vab_reports::restate::restatement_note;
use vab_reports::statements::{StatementResult, run_interim_statement, run_statement};
use vab_testkit::*;

const M: i64 = 1_000_000;

fn val(r: &StatementResult, code: &str, column: usize) -> i64 {
    r.rows
        .iter()
        .find(|x| x.code == code)
        .unwrap_or_else(|| panic!("{code}"))
        .values[column]
}

async fn statement(env: &TestEnv, code: &str, year: i32) -> StatementResult {
    let cat = env.db.rule_catalog().await.unwrap();
    let from = Date::from_calendar_date(year, time::Month::January, 1).unwrap();
    let to = Date::from_calendar_date(year, time::Month::December, 31).unwrap();
    run_statement(&env.db, &cat, code, from, to).await.unwrap()
}

fn figures(statement: &str, list: &[(&str, i64)]) -> ComparativeInput {
    ComparativeInput {
        statement: statement.into(),
        from: date!(2025 - 01 - 01),
        to: date!(2025 - 12 - 31),
        note: "Theo BCTC 2025 đã nộp".into(),
        figures: list
            .iter()
            .map(|(c, n)| ComparativeFigure {
                code: (*c).into(),
                amount: *n,
            })
            .collect(),
    }
}

const B02_2025: &[(&str, i64)] = &[
    ("01", 100 * M),
    ("02", 5 * M),
    ("11", 60 * M),
    ("22", M),
    ("23", 2 * M),
    ("24", M),
    ("25", 3 * M),
    ("26", 4 * M),
    ("32", M / 2),
    ("51", 5 * M),
];

async fn pkt(env: &TestEnv, d: Date, l: VoucherLineInput) {
    env.db
        .save_and_post(&env.admin, &voucher("PKT", d, vec![l]), None)
        .await
        .unwrap();
}

async fn close(env: &TestEnv) {
    let a = &env.admin;
    env.db
        .closing_ops()
        .closing_post(a, date!(2026 - 01 - 01), date!(2026 - 12 - 31))
        .await
        .unwrap();
    let periods = env.db.catalog_ops().list_periods(a).await.unwrap();
    let first = periods
        .iter()
        .find(|p| p.start == date!(2026 - 01 - 01))
        .unwrap()
        .fiscal_year_id;
    for p in periods.iter().filter(|p| p.fiscal_year_id == first) {
        env.db.catalog_ops().lock_period(a, p.id).await.unwrap();
    }
    env.db.closing_ops().close_year(a, first).await.unwrap();
}

#[tokio::test]
async fn the_first_year_shows_the_figures_typed_from_last_years_statements() {
    let env = env_with(false).await;
    let a = &env.admin;
    pkt(&env, date!(2026 - 05 - 05), line("112", "511", 7 * M)).await;
    let api = env.db.comparative();
    let r = statement(&env, "B02", 2026).await;
    assert_eq!(val(&r, "60", 1), 0);
    let f = api
        .save_comparative(a, &figures("B02", B02_2025))
        .await
        .unwrap();
    let shown = |c: &str| f.rows.iter().find(|x| x.code == c).unwrap().amount;
    assert_eq!(
        (shown("20"), shown("30"), shown("60")),
        (35 * M, 27 * M, 21_500_000)
    );
    let r = statement(&env, "B02", 2026).await;
    assert_eq!((val(&r, "01", 0), val(&r, "60", 0)), (7 * M, 7 * M));
    assert_eq!(
        (val(&r, "01", 1), val(&r, "10", 1), val(&r, "60", 1)),
        (100 * M, 95 * M, 21_500_000)
    );
    assert!(r.columns[1].ends_with("(nhập tay)"), "{}", r.columns[1]);
    assert!(!r.columns[0].contains('('));

    api.save_comparative(
        a,
        &figures("B03", &[("01", 50 * M), ("02", -30 * M), ("70", 25 * M)]),
    )
    .await
    .unwrap();
    let r = statement(&env, "B03", 2026).await;
    let col: Vec<i64> = ["20", "45", "50", "60", "70"]
        .iter()
        .map(|c| val(&r, c, 1))
        .collect();
    assert_eq!(col, [20 * M, 0, 20 * M, 5 * M, 25 * M]);
    assert_eq!(val(&r, "50", 0), 7 * M);

    let cat = env.db.rule_catalog().await.unwrap();
    let q = run_interim_statement(
        &env.db,
        &cat,
        "B02",
        date!(2026 - 04 - 01),
        date!(2026 - 06 - 30),
    )
    .await
    .unwrap();
    assert_eq!(
        (val(&q, "01", 0), val(&q, "01", 1), val(&q, "01", 3)),
        (7 * M, 0, 0)
    );

    for bad in [&[("60", M)][..], &[("99", M)], &[("01", M), ("01", M)]] {
        assert!(api.save_comparative(a, &figures("B02", bad)).await.is_err());
    }
    let mut late = figures("B02", &[("01", M)]);
    (late.from, late.to) = (date!(2026 - 01 - 01), date!(2026 - 12 - 31));
    assert!(
        api.save_comparative(a, &late)
            .await
            .unwrap_err()
            .message_vi
            .contains("sổ cái")
    );
    assert_eq!(api.list_comparatives(a).await.unwrap().len(), 2);
    let f = api.save_comparative(a, &figures("B02", &[])).await.unwrap();
    assert!(!f.saved);
    assert_eq!(val(&statement(&env, "B02", 2026).await, "60", 1), 0);
    env.verify_clean().await;
}

#[tokio::test]
async fn account_turnover_of_last_year_fills_the_notes_and_the_income_statement() {
    let env = env_with(false).await;
    let a = &env.admin;
    let api = env.db.comparative();
    api.save_comparative(
        a,
        &figures(
            "TK",
            &[
                ("511", 90 * M),
                ("632", 50 * M),
                ("6427", 4 * M),
                ("6417", M),
            ],
        ),
    )
    .await
    .unwrap();
    let r = statement(&env, "B02", 2026).await;
    assert_eq!(
        (val(&r, "01", 1), val(&r, "26", 1), val(&r, "60", 1)),
        (90 * M, 4 * M, 35 * M)
    );
    let n = vab_reports::notes::build(&env.db, date!(2026 - 01 - 01), date!(2026 - 12 - 31))
        .await
        .unwrap();
    assert_eq!(n.cell("N18", "6427", 1), Some(4 * M));
    assert_eq!(n.cell("N18", "6427", 0), Some(0));
    api.save_comparative(a, &figures("B02", B02_2025))
        .await
        .unwrap();
    assert_eq!(
        val(&statement(&env, "B02", 2026).await, "60", 1),
        21_500_000
    );
}

fn retro(lines: Vec<VoucherLineInput>) -> RetroInput {
    RetroInput {
        code: "HT01".into(),
        posting_date: date!(2027 - 01 - 01),
        error_date: date!(2026 - 12 - 31),
        description: "Bỏ sót khấu hao năm 2026".into(),
        lines,
    }
}

#[tokio::test]
async fn a_material_error_of_last_year_restates_the_comparatives_and_leaves_this_years_result_alone()
 {
    let env = env_with(false).await;
    let a = &env.admin;
    pkt(&env, date!(2026 - 06 - 01), line("112", "511", 100 * M)).await;
    pkt(&env, date!(2026 - 06 - 01), line("632", "112", 60 * M)).await;
    pkt(&env, date!(2026 - 06 - 02), line("6427", "112", 3 * M)).await;
    let api = env.db.comparative();
    let input = retro(vec![
        line("6424", "2141", 5 * M),
        line("6417", "6427", 2 * M),
    ]);
    assert_eq!(
        api.create_retro_adjustment(a, &input)
            .await
            .unwrap_err()
            .code,
        "retro_period_open"
    );
    close(&env).await;
    let mut same_year = input.clone();
    same_year.posting_date = date!(2026 - 12 - 31);
    same_year.error_date = date!(2026 - 01 - 31);
    assert!(api.create_retro_adjustment(a, &same_year).await.is_err());
    for bad in [
        line("6424", "112", M),
        line("911", "2141", M),
        line("4212", "2141", M),
        line("6424", "6424", M),
        line("6424", "331", M),
    ] {
        assert_eq!(
            api.create_retro_adjustment(a, &retro(vec![bad]))
                .await
                .unwrap_err()
                .code,
            "invalid_input"
        );
    }
    let v = api.create_retro_adjustment(a, &input).await.unwrap();
    assert_eq!(v.retained_effect, -5 * M);
    assert_eq!(v.lines[0].posted_debit.as_deref(), Some("4211"));
    assert_eq!(
        v.lines[1].posted_debit, None,
        "phân loại lại trong kết quả không ghi sổ năm nay"
    );
    let n = env.nets().await;
    assert_eq!(
        (n["4211"], n["2141"], n.get("6424").copied().unwrap_or(0)),
        (-32 * M, -5 * M, 0)
    );

    let b01 = statement(&env, "B01", 2027).await;
    for c in [0, 1] {
        assert_eq!(
            (val(&b01, "280", c), val(&b01, "440", c)),
            (32 * M, 32 * M),
            "cột {c}"
        );
    }
    assert!(b01.columns[1].ends_with("(trình bày lại)"));
    let b02 = statement(&env, "B02", 2027).await;
    assert_eq!(
        (val(&b02, "25", 1), val(&b02, "26", 1), val(&b02, "60", 1)),
        (2 * M, 6 * M, 32 * M)
    );
    assert_eq!(val(&b02, "60", 0), 0);
    let b03 = statement(&env, "B03G", 2027).await;
    assert_eq!(
        (
            val(&b03, "01", 1),
            val(&b03, "02", 1),
            val(&b03, "45", 1),
            val(&b03, "50", 1)
        ),
        (32 * M, 5 * M, 0, 37 * M)
    );
    assert_eq!(
        (
            val(&b03, "02", 0),
            val(&b03, "36", 0),
            val(&b03, "45", 0),
            val(&b03, "50", 0)
        ),
        (0, 0, 0, 0)
    );
    let old = statement(&env, "B02", 2026).await;
    assert_eq!((val(&old, "26", 0), val(&old, "60", 0)), (3 * M, 37 * M));
    assert!(!old.columns[0].contains("trình bày lại"));
    assert_eq!(val(&statement(&env, "B01", 2026).await, "440", 0), 37 * M);

    let cat = env.db.rule_catalog().await.unwrap();
    let note = restatement_note(&env.db, &cat, date!(2027 - 01 - 01), date!(2027 - 12 - 31))
        .await
        .unwrap();
    assert_eq!(note.items.len(), 1);
    let b02n = note.statements.iter().find(|s| s.code == "B02").unwrap();
    let row = b02n.rows.iter().find(|r| r.code == "60").unwrap();
    assert_eq!(
        (row.reported, row.adjustment, row.restated),
        (37 * M, -5 * M, 32 * M)
    );
    assert!(b02n.rows.iter().all(|r| r.adjustment != 0));
    let n09 = vab_reports::notes::build(&env.db, date!(2027 - 01 - 01), date!(2027 - 12 - 31))
        .await
        .unwrap();
    assert_eq!(n09.cell("N18", "6424", 1), Some(5 * M));
    assert_eq!(n09.cell("N18", "6424", 0), Some(0));

    let vid = v.voucher_id.clone().unwrap().parse().unwrap();
    let e = env
        .db
        .voucher_action(
            a,
            vid,
            vab_domain::workflow::WorkflowAction::Cancel,
            "thử",
            None,
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "owned_by_module");
    api.cancel_retro_adjustment(
        a,
        v.id,
        &ReasonInput {
            reason: "Tính lại".into(),
        },
    )
    .await
    .unwrap();
    assert_eq!(val(&statement(&env, "B02", 2027).await, "60", 1), 37 * M);
    assert_eq!(env.nets().await["4211"], -37 * M);
    env.verify_clean().await;
}

#[tokio::test]
async fn an_error_from_before_the_books_restates_the_opening_column_and_the_typed_figures() {
    let env = env_with(false).await;
    let a = &env.admin;
    let ncc = env.object("NCC01", "supplier").await;
    let opening = |account, side: &str| OpeningLineInput {
        account,
        side: side.into(),
        amount: 50 * M,
        object_id: None,
        currency: None,
        original: None,
        rate: None,
    };
    let lines = [
        opening(env.account("112").await, "debit"),
        opening(env.account("41111").await, "credit"),
    ];
    env.db
        .closing_ops()
        .save_opening(a, &lines, &OpeningSaveInput::default())
        .await
        .unwrap();
    let api = env.db.comparative();
    api.save_comparative(a, &figures("B02", B02_2025))
        .await
        .unwrap();
    let input = RetroInput {
        posting_date: date!(2026 - 01 - 01),
        error_date: date!(2025 - 12 - 31),
        ..retro(vec![VoucherLineInput {
            credit_object: Some(ncc),
            ..line("6427", "331", 10 * M)
        }])
    };
    api.create_retro_adjustment(a, &input).await.unwrap();
    let b01 = statement(&env, "B01", 2026).await;
    for c in [0, 1] {
        assert_eq!(
            (
                val(&b01, "280", c),
                val(&b01, "300", c),
                val(&b01, "400", c)
            ),
            (50 * M, 10 * M, 40 * M),
            "cột {c}"
        );
    }
    let b02 = statement(&env, "B02", 2026).await;
    assert_eq!(
        (val(&b02, "26", 1), val(&b02, "60", 1)),
        (14 * M, 11_500_000)
    );
    assert!(
        b02.columns[1].ends_with("(nhập tay, trình bày lại)"),
        "{}",
        b02.columns[1]
    );
    let form = api
        .comparative_form(a, "B02", date!(2025 - 01 - 01), date!(2025 - 12 - 31))
        .await
        .unwrap();
    assert_eq!(
        form.rows.iter().find(|r| r.code == "26").unwrap().amount,
        4 * M,
        "số đã nhập giữ nguyên"
    );
    env.verify_clean().await;
}
