use time::macros::date;
use vab_app::payroll::*;
use vab_testkit::*;

fn emp(code: &str, salary: i64) -> EmployeeInput {
    EmployeeInput {
        code: code.into(),
        name: format!("Nhân viên {code}"),
        tax_code: String::new(),
        id_number: String::new(),
        bhxh_no: String::new(),
        group: "admin".into(),
        pit_mode: String::new(),
        insured: true,
        unemployment: true,
        union_member: false,
        base_salary: salary,
        insurance_salary: salary,
        start_date: date!(2026 - 01 - 05),
        end_date: None,
        note: String::new(),
    }
}

fn run_in(month: &str) -> PayrollRunInput {
    PayrollRunInput {
        month: month.into(),
        note: String::new(),
    }
}

#[tokio::test]
async fn the_year_is_settled_against_the_tax_withheld_each_month() {
    let env = env_with(false).await;
    let a = &env.admin;
    let nv1 = env
        .db
        .payroll()
        .add_employee(a, &emp("NV01", 30_000_000))
        .await
        .unwrap();
    let mut flat = emp("NV03", 5_000_000);
    flat.insured = false;
    flat.unemployment = false;
    flat.insurance_salary = 0;
    flat.pit_mode = "flat".into();
    env.db.payroll().add_employee(a, &flat).await.unwrap();

    let none = env
        .db
        .payroll()
        .payroll_pit_settlement(a, 2026)
        .await
        .unwrap();
    assert!(none.rows.is_empty() && none.flat.is_empty());
    assert!(
        env.db
            .payroll()
            .payroll_pit_settlement(a, 1999)
            .await
            .is_err()
    );

    let oct = env
        .db
        .payroll()
        .create_payroll_run(a, &run_in("2026-10"))
        .await
        .unwrap();
    env.db.payroll().post_payroll_run(a, oct.id).await.unwrap();
    let nov = env
        .db
        .payroll()
        .create_payroll_run(a, &run_in("2026-11"))
        .await
        .unwrap();
    env.db
        .payroll()
        .put_payroll_line(
            a,
            nov.id,
            nv1.id,
            &PayrollLineInput {
                salary: 10_000_000,
                taxable_other: 0,
                exempt_other: 0,
                advance: 0,
                include: true,
            },
        )
        .await
        .unwrap();
    env.db.payroll().post_payroll_run(a, nov.id).await.unwrap();

    let v = env
        .db
        .payroll()
        .payroll_pit_settlement(a, 2026)
        .await
        .expect("settle");
    assert!(!v.params_changed);
    assert_eq!(v.rows.len(), 1);
    let r = &v.rows[0];
    assert_eq!((r.code.as_str(), r.months), ("NV01", 2));
    assert_eq!(
        (r.income, r.insurance, r.deduction),
        (40_000_000, 6_300_000, 31_000_000)
    );
    assert_eq!(
        (r.taxable, r.tax_due, r.withheld, r.balance),
        (2_700_000, 135_000, 635_000, -500_000)
    );
    assert_eq!(
        (v.totals.payable, v.totals.overpaid, v.totals.people),
        (0, 500_000, 1)
    );

    assert_eq!(v.flat.len(), 1);
    let f = &v.flat[0];
    assert_eq!(
        (f.pit_mode.as_str(), f.months, f.income, f.withheld),
        ("flat", 2, 10_000_000, 1_000_000)
    );
}

#[tokio::test]
async fn the_insurance_report_lists_the_insured_of_the_month() {
    let env = env_with(false).await;
    let a = &env.admin;
    env.db
        .payroll()
        .add_employee(a, &emp("NV01", 30_000_000))
        .await
        .unwrap();
    let mut other = emp("NV03", 5_000_000);
    other.insured = false;
    other.unemployment = false;
    other.insurance_salary = 0;
    other.pit_mode = "flat".into();
    env.db.payroll().add_employee(a, &other).await.unwrap();

    let empty = env
        .db
        .payroll()
        .payroll_insurance_report(a, "2026-11")
        .await
        .unwrap();
    assert!(empty.rows.is_empty() && empty.run_status.is_empty());

    env.db
        .payroll()
        .create_payroll_run(a, &run_in("2026-11"))
        .await
        .unwrap();
    let r = env
        .db
        .payroll()
        .payroll_insurance_report(a, "2026-11")
        .await
        .unwrap();
    assert_eq!((r.run_status.as_str(), r.rows.len()), ("draft", 1));
    let n = &r.rows[0];
    assert_eq!(
        (n.emp_bhxh, n.emp_bhyt, n.emp_bhtn),
        (2_400_000, 450_000, 300_000)
    );
    assert_eq!(
        (n.er_bhxh, n.er_tnld, n.er_bhyt, n.er_bhtn),
        (5_100_000, 150_000, 900_000, 300_000)
    );
    assert_eq!(
        (n.total, r.totals.total, r.totals.people),
        (9_600_000, 9_600_000, 1)
    );
    assert!(
        env.db
            .payroll()
            .payroll_insurance_report(a, "2026-13")
            .await
            .is_err()
    );
}
