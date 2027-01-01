use super::*;
use vab_app::payroll::QttPerson;

const M: i64 = 1_000_000;

fn brackets() -> Vec<Bracket> {
    vec![
        Bracket {
            up_to: Some(10 * M),
            rate_bp: 500,
        },
        Bracket {
            up_to: Some(30 * M),
            rate_bp: 1000,
        },
        Bracket {
            up_to: Some(60 * M),
            rate_bp: 2000,
        },
        Bracket {
            up_to: Some(100 * M),
            rate_bp: 3000,
        },
        Bracket {
            up_to: None,
            rate_bp: 3500,
        },
    ]
}

#[allow(clippy::too_many_arguments)]
fn sum(
    id: i64,
    mode: &str,
    months: u32,
    income: i64,
    insurance: i64,
    deduction: i64,
    withheld: i64,
) -> QttSum {
    QttSum {
        employee_id: id,
        code: format!("NV{id:02}"),
        name: format!("Nhân viên {id}"),
        tax_code: format!("08000000{id:04}"),
        id_number: String::new(),
        pit_mode: mode.to_owned(),
        months,
        income,
        exempt: 0,
        insurance,
        deduction,
        withheld,
    }
}

fn dep(id: i64, name: &str, from: &str, to: Option<&str>) -> QttDependent {
    QttDependent {
        employee_id: id,
        name: name.to_owned(),
        relation: "con".to_owned(),
        tax_code: String::new(),
        birth_date: "2015-05-01".to_owned(),
        id_type: "cccd".to_owned(),
        id_number: "001215000001".to_owned(),
        from_month: from.to_owned(),
        to_month: to.map(str::to_owned),
    }
}

fn inputs(year: i32) -> QttInputs {
    let y = year;
    let sums = vec![
        sum(1, "progressive", 12, 600 * M, 63 * M, 260_400_000, 20 * M),
        sum(2, "progressive", 12, 120 * M, 12_600_000, 186 * M, 0),
        sum(
            3,
            "progressive",
            12,
            240 * M,
            25_200_000,
            186 * M,
            1_500_000,
        ),
        sum(4, "progressive", 12, 216 * M, 22_680_000, 186 * M, 300_000),
        sum(5, "progressive", 12, 216 * M, 22_680_000, 186 * M, 330_000),
        sum(6, "progressive", 12, 216 * M, 22_680_000, 186 * M, 330_000),
        sum(7, "flat", 3, 30 * M, 0, 0, 3 * M),
        sum(8, "nonresident", 6, 120 * M, 0, 0, 24 * M),
        sum(9, "flat", 1, 10 * M, 0, 0, M),
        sum(
            9,
            "progressive",
            11,
            220 * M,
            23_100_000,
            170_500_000,
            500_000,
        ),
    ];
    QttInputs {
        year,
        params_from: format!("{y}-01-01"),
        params_changed: false,
        brackets: brackets(),
        posted_months: (1..=12).map(|m| format!("{y}-{m:02}")).collect(),
        draft_months: Vec::new(),
        authorized: vec![1, 2, 3, 4, 5, 9],
        personal_monthly: 15_500_000,
        people: Vec::new(),
        sums,
        dependents: vec![
            dep(1, "Con A1", &format!("{}-06", y - 1), None),
            dep(1, "Mẹ A", &format!("{y}-04"), Some(&format!("{y}-09"))),
            dep(
                1,
                "Đã hết hạn",
                &format!("{}-01", y - 3),
                Some(&format!("{}-12", y - 1)),
            ),
            dep(3, "Con C", &format!("{y}-07"), None),
            dep(7, "Con G", &format!("{y}-01"), None),
        ],
    }
}

fn amounts(f: &QttForm, codes: &[&str]) -> Vec<i64> {
    codes.iter().map(|c| f.amount(c).expect(c)).collect()
}

#[test]
fn version_and_deadline_follow_the_tax_year() {
    assert_eq!(version_of(2025), Version::Tt80);
    assert_eq!(version_of(2026), Version::Tt89);
    assert_eq!(format_date(deadline_of(2026)), "2027-03-31");
    assert!(check_year(1999).is_err());
    assert!(check_year(2101).is_err());
}

#[test]
fn the_new_form_adds_up_the_three_appendices() {
    let f = build(&inputs(2026), &Manual::new()).unwrap();
    assert_eq!(
        (f.version, f.form, f.law),
        ("tt89", "05/QTT-TNCN", "Thông tư 89/2026/TT-BTC")
    );
    assert_eq!(
        amounts(&f, &["15", "16", "17", "18", "19", "20", "21"]),
        [9, 7, 8, 7, 1, 0, 3]
    );
    assert_eq!(
        amounts(&f, &["22", "23", "24"]),
        [1_988 * M, 1_868 * M, 120 * M]
    );
    assert_eq!(amounts(&f, &["25", "26", "27", "28", "29"]), [0; 5]);
    assert_eq!(
        amounts(&f, &["30", "31", "32"]),
        [1_868 * M, 1_748 * M, 120 * M]
    );
    assert_eq!(
        amounts(&f, &["33", "34", "35", "36"]),
        [50_960_000, 26_960_000, 24 * M, 0]
    );
    assert_eq!(
        amounts(&f, &["37", "38", "39", "40", "41"]),
        [6, 23_630_000, 0, 25_652_000, 36_000]
    );
    assert_eq!(amounts(&f, &["42", "43", "44", "45"]), [0, 0, 1_986_000, 0]);
    let a = &f.appendix1;
    assert_eq!(a.rows.len(), 7);
    let by = |code: &str| a.rows.iter().find(|r| r.code == code).unwrap();
    let (r1, r3, r4, r5, r6, r9) = (
        by("NV01"),
        by("NV03"),
        by("NV04"),
        by("NV05"),
        by("NV06"),
        by("NV09"),
    );
    assert_eq!(
        (r1.taxable, r1.tax_due, r1.payable, r1.overpaid),
        (276_600_000, 21_660_000, 1_660_000, 0)
    );
    assert_eq!(
        (r3.taxable, r3.tax_due, r3.payable, r3.overpaid),
        (28_800_000, 1_440_000, 0, 60_000)
    );
    assert_eq!(
        (r4.tax_due, r4.payable, r4.small_exempt),
        (366_000, 66_000, false)
    );
    assert_eq!(
        (r5.tax_due, r5.payable, r5.small_exempt),
        (366_000, 36_000, true)
    );
    assert!(!r6.authorized && r6.eligible);
    assert_eq!(
        (
            r6.taxable,
            r6.withheld,
            r6.tax_due,
            r6.payable,
            r6.small_exempt
        ),
        (7_320_000, 330_000, 0, 0, false)
    );
    assert_eq!(
        (r9.income, r9.withheld, r9.taxable, r9.tax_due, r9.payable),
        (230 * M, 1_500_000, 36_400_000, 1_820_000, 320_000)
    );
    assert_eq!(a.totals["income"], 1_838 * M);
    assert_eq!(a.totals["dependents"], 3);
    assert_eq!(a.totals["tax_due"], 25_652_000);
    let b = &f.appendix2;
    assert_eq!(b.rows.len(), 2);
    assert_eq!(
        (
            b.rows[0].code.as_str(),
            b.rows[0].nonresident,
            b.rows[0].income
        ),
        ("NV07", false, 30 * M)
    );
    assert_eq!(
        (
            b.rows[1].code.as_str(),
            b.rows[1].nonresident,
            b.rows[1].withheld
        ),
        ("NV08", true, 24 * M)
    );
    let c = &f.appendix3;
    assert_eq!(c.rows.len(), 3);
    assert_eq!(
        (
            c.rows[0].name.as_str(),
            c.rows[0].from_month.as_str(),
            c.rows[0].to_month.as_str()
        ),
        ("Con A1", "01/2026", "12/2026")
    );
    assert_eq!(
        (
            c.rows[1].name.as_str(),
            c.rows[1].from_month.as_str(),
            c.rows[1].to_month.as_str()
        ),
        ("Mẹ A", "04/2026", "09/2026")
    );
    assert_eq!(
        (c.rows[2].name.as_str(), c.rows[2].from_month.as_str()),
        ("Con C", "07/2026")
    );
    let code_of = |k: &str| a.columns.iter().find(|c| c.key == k).unwrap().code.clone();
    assert_eq!(
        (
            code_of("income"),
            code_of("taxable"),
            code_of("tax_due"),
            code_of("small_exempt")
        ),
        ("12".into(), "20".into(), "22".into(), "25".into())
    );
}

#[test]
fn the_old_form_has_its_own_codes_and_the_same_arithmetic() {
    let f = build(&inputs(2025), &Manual::new()).unwrap();
    assert_eq!((f.version, f.law), ("tt80", "Thông tư 80/2021/TT-BTC"));
    assert_eq!(
        amounts(&f, &["16", "17", "18", "19", "20", "22"]),
        [9, 7, 8, 7, 1, 3]
    );
    assert_eq!(
        amounts(&f, &["23", "24", "25", "28", "29", "30"]),
        [1_988 * M, 1_868 * M, 120 * M, 1_868 * M, 1_748 * M, 120 * M]
    );
    assert_eq!(
        amounts(&f, &["31", "32", "33"]),
        [50_960_000, 26_960_000, 24 * M]
    );
    assert_eq!(
        amounts(&f, &["35", "36", "38", "39", "40", "41"]),
        [6, 23_630_000, 25_652_000, 36_000, 1_986_000, 0]
    );
    let code_of = |k: &str| {
        f.appendix1
            .columns
            .iter()
            .find(|c| c.key == k)
            .unwrap()
            .code
            .clone()
    };
    assert_eq!(
        (
            code_of("income"),
            code_of("taxable"),
            code_of("tax_due"),
            code_of("small_exempt")
        ),
        ("12".into(), "21".into(), "24".into(), "27".into())
    );
    assert!(
        f.appendix2
            .columns
            .iter()
            .any(|c| c.key == "withheld" && c.code == "15")
    );
    assert_eq!(f.deadline, "2026-03-31");
}

#[test]
fn manual_cells_feed_the_formulas_of_the_new_form() {
    let manual: Manual = [("20", 2), ("27", M), ("28", 500_000), ("42", 100_000)]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v))
        .collect();
    let f = build(&inputs(2026), &manual).unwrap();
    assert_eq!(
        amounts(&f, &["20", "26", "27", "28", "29", "42"]),
        [2, 1_500_000, M, 500_000, 0, 100_000]
    );
    assert_eq!(amounts(&f, &["44", "45"]), [1_886_000, 0]);
    let cell = f
        .rows
        .iter()
        .find_map(|r| r.cell.as_ref().filter(|c| c.code == "27"))
        .unwrap();
    assert!(cell.editable && cell.overridden && cell.source == "nhập tay");
    let calc = f
        .rows
        .iter()
        .find_map(|r| r.cell.as_ref().filter(|c| c.code == "15"))
        .unwrap();
    assert!(!calc.editable);
    let mut inp = inputs(2025);
    inp.sums
        .iter_mut()
        .find(|s| s.employee_id == 1)
        .unwrap()
        .withheld = 25 * M;
    let f = build(&inp, &Manual::new()).unwrap();
    assert_eq!(amounts(&f, &["40", "41"]), [0, 3_014_000]);
}

#[test]
fn manual_parameters_are_read_per_version() {
    let q = |pairs: &[(&str, &str)]| -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect()
    };
    let m = parse_manual(
        &q(&[("m20", "3"), ("m43", " 700 "), ("m21", "9"), ("m99", "1")]),
        2026,
    )
    .unwrap();
    assert_eq!(m.get("20"), Some(&3));
    assert_eq!(m.get("43"), Some(&700));
    assert!(!m.contains_key("21") && !m.contains_key("99"));
    let m = parse_manual(&q(&[("m21", "9"), ("m27", "")]), 2025).unwrap();
    assert_eq!(m.get("21"), Some(&9));
    assert!(!m.contains_key("27"));
    assert!(parse_manual(&q(&[("m20", "-1")]), 2026).is_err());
    assert!(parse_manual(&q(&[("m20", "abc")]), 2026).is_err());
    assert!(parse_manual(&q(&[]), 1990).is_err());
}

#[test]
fn the_fifty_thousand_exemption_stops_at_the_limit() {
    let mut inp = inputs(2026);
    inp.sums
        .iter_mut()
        .find(|s| s.employee_id == 5)
        .unwrap()
        .withheld = 316_000;
    let f = build(&inp, &Manual::new()).unwrap();
    let e = f.appendix1.rows.iter().find(|r| r.code == "NV05").unwrap();
    assert_eq!((e.payable, e.small_exempt), (50_000, true));
    assert_eq!(f.amount("41"), Some(50_000));
    inp.sums
        .iter_mut()
        .find(|s| s.employee_id == 5)
        .unwrap()
        .withheld = 315_999;
    let f = build(&inp, &Manual::new()).unwrap();
    let e = f.appendix1.rows.iter().find(|r| r.code == "NV05").unwrap();
    assert_eq!((e.payable, e.small_exempt), (50_001, false));
    assert_eq!(f.amount("41"), Some(0));
}

#[test]
fn warnings_name_what_is_missing() {
    let mut inp = inputs(2026);
    let w = build(&inp, &Manual::new()).unwrap().warnings;
    assert!(w.iter().any(|x| x.contains("Chưa hỗ trợ")));
    assert!(!w.iter().any(|x| x.contains("chưa có bảng lương")));
    inp.posted_months
        .retain(|m| m != "2026-03" && m != "2026-11");
    inp.draft_months = vec!["2026-11".to_owned()];
    inp.params_changed = true;
    inp.sums
        .iter_mut()
        .find(|s| s.employee_id == 5)
        .unwrap()
        .tax_code = String::new();
    inp.sums
        .iter_mut()
        .find(|s| s.employee_id == 7)
        .unwrap()
        .tax_code = String::new();
    inp.authorized.push(8);
    inp.dependents[0].birth_date = String::new();
    let w = build(&inp, &Manual::new()).unwrap().warnings.join("\n");
    assert!(w.contains("03/2026, 11/2026"), "{w}");
    assert!(w.contains("nháp") && w.contains("11/2026"), "{w}");
    assert!(w.contains("nhiều hơn một bộ tham số"), "{w}");
    assert!(
        w.contains("ủy quyền nhưng chưa có mã số thuế") && w.contains("NV05"),
        "{w}"
    );
    assert!(
        w.contains("chưa có mã số thuế hoặc số định danh") && w.contains("NV07"),
        "{w}"
    );
    assert!(
        w.contains("không có tháng nào tính thuế theo biểu lũy tiến") && w.contains("NV08"),
        "{w}"
    );
    assert!(w.contains("1 người phụ thuộc thiếu"), "{w}");
    let empty = QttInputs {
        posted_months: Vec::new(),
        sums: Vec::new(),
        dependents: Vec::new(),
        authorized: Vec::new(),
        draft_months: Vec::new(),
        ..inputs(2026)
    };
    let f = build(&empty, &Manual::new()).unwrap();
    assert!(
        f.warnings
            .iter()
            .any(|x| x.contains("chưa có bảng lương nào"))
    );
    assert_eq!(amounts(&f, &["15", "16", "44", "45"]), [0; 4]);
    assert!(f.appendix1.rows.is_empty() && f.appendix3.rows.is_empty());
}

fn edit(sheet: &str, row_key: &str, code: &str, op: EditOp, value: &str) -> Edit {
    Edit {
        sheet: sheet.to_owned(),
        row_key: row_key.to_owned(),
        code: code.to_owned(),
        op,
        value: value.to_owned(),
    }
}

#[test]
fn every_code_can_be_edited_and_the_formulas_follow_the_used_numbers() {
    let inp = inputs(2026);
    let plain = build_with(&inp, &[]).unwrap();
    assert!(
        plain
            .rows
            .iter()
            .filter_map(|r| r.cell.as_ref())
            .all(|c| c.editable && !c.overridden && plain.base[&c.code] == c.amount)
    );
    let f = build_with(&inp, &[Edit::cell("18", 5), Edit::cell("40", 30 * M)]).unwrap();
    assert_eq!(amounts(&f, &["17", "18", "19"]), [6, 5, 1]);
    assert_eq!(
        (f.base["17"], f.base["18"], f.base["40"]),
        (8, 7, 25_652_000)
    );
    assert_eq!(amounts(&f, &["44", "45"]), [6_334_000, 0]);
    assert!(
        f.warnings.iter().any(|w| w.contains("[18], [40]")),
        "{:?}",
        f.warnings
    );
    assert!(
        !f.warnings
            .iter()
            .any(|w| w.contains("khác kết quả công thức"))
    );
    let f = build_with(&inp, &[Edit::cell("18", 5), Edit::cell("17", 9)]).unwrap();
    assert_eq!(f.amount("17"), Some(9));
    assert!(
        f.warnings
            .iter()
            .any(|w| w.contains("[17] đang là 9, theo công thức là 6")),
        "{:?}",
        f.warnings
    );
    let f = build_with(&inputs(2025), &[Edit::cell("24", 0)]).unwrap();
    assert_eq!(amounts(&f, &["23", "24"]), [120 * M, 0]);
    let f = build_with(&inp, &[Edit::cell("99", 1)]).unwrap();
    assert!(f.warnings.iter().any(|w| w.contains("chỉ tiêu [99]")));
    let broken = Edit {
        value: "x".into(),
        ..Edit::cell("15", 0)
    };
    assert!(build_with(&inp, &[broken]).is_err());
}

#[test]
fn the_appendices_take_edits_new_rows_and_removed_rows() {
    let inp = inputs(2026);
    let edits = [
        edit(SHEET1, "1", "charity", EditOp::Set, "12000000"),
        edit(SHEET1, "2", "", EditOp::Remove, ""),
        edit(SHEET1, "new-1", "", EditOp::Add, ""),
        edit(SHEET1, "new-1", "name", EditOp::Set, "Người thêm"),
        edit(SHEET1, "new-1", "tax_code", EditOp::Set, "0800000999"),
        edit(SHEET1, "new-1", "income", EditOp::Set, "100000000"),
        edit(SHEET1, "new-1", "withheld", EditOp::Set, "1000000"),
        edit(SHEET2, "7:flat", "withheld", EditOp::Set, "2500000"),
        edit(SHEET3, "3:Con C:2026-07", "", EditOp::Remove, ""),
        edit(SHEET2, "99:flat", "withheld", EditOp::Set, "1"),
    ];
    let f = build_with(&inp, &edits).unwrap();
    let a = &f.appendix1;
    let by = |key: &str| a.rows.iter().find(|r| r.key == key).unwrap();
    assert_eq!(
        (by("1").taxable, by("1").tax_due),
        (264_600_000, 20_460_000)
    );
    assert_eq!(a.original["1"]["charity"], "0");
    assert_eq!(a.original["1"]["tax_due"], "21660000");
    assert_eq!(a.removed.len(), 1);
    assert_eq!(a.removed[0].code, "NV02");
    assert_eq!((by("new-1").tax_due, by("new-1").payable), (5 * M, 4 * M));
    assert!(by("new-1").added && by("new-1").settles());
    assert_eq!(by("3").dependents, 0);
    assert_eq!(
        a.rows.iter().map(|r| r.stt).collect::<Vec<_>>(),
        (1..=7).collect::<Vec<_>>()
    );
    assert_eq!(
        amounts(&f, &["15", "22", "33", "37", "21"]),
        [9, 1_968 * M, 51_460_000, 6, 2]
    );
    assert_eq!(f.base["22"], 1_988 * M);
    assert_eq!(a.totals["income"], (1_838 - 120 + 100) * M);
    let w = f.warnings.join("\n");
    assert!(w.contains("05-1/BK-QTT-TNCN: 4 dòng"), "{w}");
    assert!(
        w.contains("không còn dòng") && w.contains("05-2 cột withheld"),
        "{w}"
    );
    let f = build_with(
        &inp,
        &[edit(SHEET1, "1", "tax_due", EditOp::Set, "21000000")],
    )
    .unwrap();
    assert_eq!(f.appendix1.rows[0].payable, M);
}

#[test]
fn dependents_that_do_not_match_the_payroll_are_reported() {
    let mut inp = inputs(2026);
    inp.people = vec![QttPerson {
        employee_id: 1,
        months: inp.posted_months.clone(),
        own_months: 12,
        own_deduction: 186 * M,
        dependent_months: 18,
        ..QttPerson::default()
    }];
    let has = |inp: &QttInputs| {
        build(inp, &Manual::new())
            .unwrap()
            .warnings
            .iter()
            .any(|w| w.contains("khác danh sách người phụ thuộc") && w.contains("NV01"))
    };
    assert!(!has(&inp));
    inp.dependents.remove(0);
    assert!(has(&inp));
}
