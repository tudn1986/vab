use super::*;

fn d(y: i32, m: u8, day: u8) -> Date {
    Date::from_calendar_date(y, Month::try_from(m).unwrap(), day).unwrap()
}

#[allow(clippy::too_many_arguments)]
fn person(
    code: &str,
    mode: &str,
    months: u32,
    income: i64,
    exempt: i64,
    taxable: i64,
    withheld: i64,
) -> PitReturnPerson {
    PitReturnPerson {
        code: code.to_owned(),
        name: format!("Người {code}"),
        tax_code: "8000000001".to_owned(),
        pit_mode: mode.to_owned(),
        months,
        income,
        exempt,
        insurance: 0,
        deduction: 0,
        taxable,
        withheld,
    }
}

fn inputs(people: Vec<PitReturnPerson>) -> PitReturnInputs {
    PitReturnInputs {
        from: String::new(),
        to: String::new(),
        runs: vec![
            ("2026-07".into(), "posted".into()),
            ("2026-08".into(), "posted".into()),
            ("2026-09".into(), "posted".into()),
        ],
        people,
    }
}

#[test]
fn period_rules() {
    assert_eq!(
        period_of(d(2026, 7, 1), d(2026, 9, 30)).unwrap(),
        (Version::Tt89, PeriodKind::Quarter)
    );
    assert_eq!(
        period_of(d(2026, 4, 1), d(2026, 6, 30)).unwrap(),
        (Version::Tt80, PeriodKind::Quarter)
    );
    assert_eq!(
        period_of(d(2026, 5, 1), d(2026, 5, 31)).unwrap(),
        (Version::Tt80, PeriodKind::Month)
    );
    assert!(period_of(d(2026, 8, 1), d(2026, 8, 31)).is_err());
    assert!(period_of(d(2026, 2, 1), d(2026, 4, 30)).is_err());
    assert!(period_of(d(2026, 7, 5), d(2026, 9, 30)).is_err());
    assert!(period_of(d(2026, 1, 1), d(2026, 2, 28)).is_err());
    assert_eq!(
        deadline_of(d(2026, 12, 31), PeriodKind::Quarter),
        d(2027, 1, 31)
    );
    assert_eq!(
        deadline_of(d(2026, 9, 30), PeriodKind::Quarter),
        d(2026, 10, 31)
    );
    assert_eq!(
        deadline_of(d(2026, 5, 31), PeriodKind::Month),
        d(2026, 6, 20)
    );
}

#[test]
fn tt89_indicators_by_hand() {
    let inp = inputs(vec![
        person(
            "A",
            "progressive",
            3,
            30_000_000,
            1_500_000,
            12_000_000,
            1_200_000,
        ),
        person("B", "progressive", 3, 9_000_000, 0, 0, 0),
        person("C", "flat", 1, 3_000_000, 0, 3_000_000, 300_000),
        person("D", "nonresident", 2, 10_000_000, 0, 10_000_000, 2_000_000),
    ]);
    let f = build(&inp, d(2026, 7, 1), d(2026, 9, 30), &Manual::new()).unwrap();
    assert_eq!(f.version, "tt89");
    assert_eq!(f.period_label, "Quý 3/2026");
    assert_eq!(f.deadline, "2026-10-31");
    assert_eq!(f.amount("15"), Some(4));
    assert_eq!(f.amount("16"), Some(2));
    assert_eq!(f.amount("17"), Some(3));
    assert_eq!(f.amount("18"), Some(2));
    assert_eq!(f.amount("19"), Some(1));
    assert_eq!(f.amount("21"), Some(43_500_000));
    assert_eq!(f.amount("22"), Some(10_000_000));
    assert_eq!(f.amount("20"), Some(53_500_000));
    assert_eq!(f.amount("23"), Some(0));
    assert_eq!(f.amount("28"), Some(1_500_000));
    assert_eq!(f.amount("24"), Some(1_500_000));
    assert_eq!(f.amount("30"), Some(34_500_000));
    assert_eq!(f.amount("31"), Some(10_000_000));
    assert_eq!(f.amount("29"), Some(44_500_000));
    assert_eq!(f.amount("33"), Some(15_000_000));
    assert_eq!(f.amount("34"), Some(10_000_000));
    assert_eq!(f.amount("32"), Some(25_000_000));
    assert_eq!(f.amount("35"), Some(3_500_000));
    assert_eq!(f.amount("36"), Some(0));
    assert_eq!(f.people.len(), 4);
    assert!(!f.people.iter().find(|p| p.code == "B").unwrap().in_scope);
}

#[test]
fn exempt_split_by_hand_and_overflow() {
    let inp = inputs(vec![person(
        "A",
        "progressive",
        3,
        30_000_000,
        2_000_000,
        10_000_000,
        500_000,
    )]);
    let mut m = Manual::new();
    m.insert("26".into(), 1_200_000);
    m.insert("36".into(), 400_000);
    let f = build(&inp, d(2026, 7, 1), d(2026, 9, 30), &m).unwrap();
    assert_eq!(f.amount("26"), Some(1_200_000));
    assert_eq!(f.amount("28"), Some(800_000));
    assert_eq!(f.amount("24"), Some(2_000_000));
    assert_eq!(f.amount("36"), Some(400_000));
    assert!(f.rows.iter().any(|r| {
        r.cell
            .as_ref()
            .is_some_and(|c| c.code == "26" && c.overridden)
    }));
    m.insert("26".into(), 3_000_000);
    let f = build(&inp, d(2026, 7, 1), d(2026, 9, 30), &m).unwrap();
    assert_eq!(f.amount("28"), Some(0));
    assert_eq!(f.amount("24"), Some(3_000_000));
    assert!(f.warnings.iter().any(|w| w.contains("vượt")));
}

#[test]
fn tt80_indicators_exclude_exempt_income() {
    let inp = PitReturnInputs {
        from: String::new(),
        to: String::new(),
        runs: vec![("2026-05".into(), "posted".into())],
        people: vec![
            person(
                "A",
                "progressive",
                1,
                20_000_000,
                700_000,
                5_000_000,
                250_000,
            ),
            person("D", "nonresident", 1, 4_000_000, 0, 4_000_000, 800_000),
        ],
    };
    let f = build(&inp, d(2026, 5, 1), d(2026, 5, 31), &Manual::new()).unwrap();
    assert_eq!(f.version, "tt80");
    assert_eq!(f.period_label, "Tháng 05/2026");
    assert_eq!(f.deadline, "2026-06-20");
    assert_eq!(f.amount("16"), Some(2));
    assert_eq!(f.amount("17"), Some(1));
    assert_eq!(f.amount("18"), Some(2));
    assert_eq!(f.amount("21"), Some(24_000_000));
    assert_eq!(f.amount("26"), Some(24_000_000));
    assert_eq!(f.amount("29"), Some(1_050_000));
    assert_eq!(f.amount("30"), Some(250_000));
    assert_eq!(f.amount("31"), Some(800_000));
    assert_eq!(f.amount("32"), Some(0));
    let mut m = Manual::new();
    m.insert("24".into(), 1_000_000);
    let f = build(&inp, d(2026, 5, 1), d(2026, 5, 31), &m).unwrap();
    assert_eq!(f.amount("32"), Some(100_000));
    assert!(f.warnings.iter().any(|w| w.contains("phí bảo hiểm")));
}

#[test]
fn warnings_for_missing_and_draft_months() {
    let mut inp = inputs(vec![person("A", "progressive", 1, 10_000_000, 0, 0, 0)]);
    inp.runs = vec![
        ("2026-07".into(), "posted".into()),
        ("2026-08".into(), "draft".into()),
    ];
    let f = build(&inp, d(2026, 7, 1), d(2026, 9, 30), &Manual::new()).unwrap();
    assert!(
        f.warnings
            .iter()
            .any(|w| w.contains("2026-08") && w.contains("nháp"))
    );
    assert!(
        f.warnings
            .iter()
            .any(|w| w.contains("2026-09") && w.contains("chưa có"))
    );
    inp.runs.clear();
    inp.people.clear();
    let f = build(&inp, d(2026, 7, 1), d(2026, 9, 30), &Manual::new()).unwrap();
    assert_eq!(f.amount("15"), Some(0));
    assert!(
        f.warnings
            .iter()
            .any(|w| w.contains("không có bảng lương đã ghi sổ"))
    );
}

#[test]
fn person_changing_mode_counts_once_per_side() {
    let inp = inputs(vec![
        person("A", "flat", 1, 3_000_000, 0, 3_000_000, 300_000),
        person("A", "progressive", 2, 20_000_000, 0, 4_000_000, 200_000),
    ]);
    let f = build(&inp, d(2026, 7, 1), d(2026, 9, 30), &Manual::new()).unwrap();
    assert_eq!(f.amount("15"), Some(1));
    assert_eq!(f.amount("16"), Some(1));
    assert_eq!(f.amount("18"), Some(1));
    assert_eq!(f.amount("21"), Some(23_000_000));
    assert_eq!(f.amount("33"), Some(7_000_000));
    assert_eq!(f.amount("35"), Some(500_000));
}

#[test]
fn parse_manual_checks_codes_of_the_form() {
    let mut q = HashMap::new();
    q.insert("m36".to_owned(), "100".to_owned());
    q.insert("m24".to_owned(), "50".to_owned());
    let m = parse_manual(&q, d(2026, 7, 1), d(2026, 9, 30)).unwrap();
    assert_eq!(m.get("36"), Some(&100));
    assert!(!m.contains_key("24"));
    let m = parse_manual(&q, d(2026, 4, 1), d(2026, 6, 30)).unwrap();
    assert_eq!(m.get("24"), Some(&50));
    assert!(!m.contains_key("36"));
    q.insert("m36".to_owned(), "-1".to_owned());
    assert!(parse_manual(&q, d(2026, 7, 1), d(2026, 9, 30)).is_err());
}
