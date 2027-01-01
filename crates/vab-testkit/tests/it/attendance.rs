use time::macros::date;
use vab_app::payroll::*;
use vab_app::stock::StockCancelInput;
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

fn att(month: &str, employee_id: i64) -> AttendanceInput {
    AttendanceInput {
        month: month.into(),
        employee_id,
        std_days: "26".into(),
        worked_days: "24".into(),
        paid_leave_days: String::new(),
        ot_weekday_hours: "10".into(),
        ot_rest_hours: String::new(),
        ot_holiday_hours: "8".into(),
        night_hours: "10".into(),
        extra_taxable: 500_000,
        extra_exempt: 730_000,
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
async fn attendance_drives_salary_and_the_taxable_split() {
    let env = env_with(false).await;
    let a = &env.admin;
    let nv1 = env
        .db
        .payroll()
        .add_employee(a, &emp("NV01", 20_800_000))
        .await
        .unwrap();
    let nv2 = env
        .db
        .payroll()
        .add_employee(a, &emp("NV02", 10_000_000))
        .await
        .unwrap();

    let v = env
        .db
        .payroll()
        .put_attendance(a, &att("2026-11", nv1.id))
        .await
        .expect("put");
    let pay = v.pay.as_ref().expect("admin sees the pay");
    assert_eq!((pay.salary, pay.hourly), (19_200_000, 100_000));
    assert_eq!((pay.ot_taxable, pay.ot_exempt), (1_800_000, 2_400_000));
    assert!(v.warnings.is_empty());
    assert_eq!(
        env.db
            .payroll()
            .list_attendance(a, "2026-11")
            .await
            .unwrap()
            .len(),
        1
    );

    let mut bad = att("2026-11", nv1.id);
    bad.worked_days = "-1".into();
    assert_eq!(
        env.db
            .payroll()
            .put_attendance(a, &bad)
            .await
            .expect_err("neg")
            .code,
        "invalid_input"
    );
    let mut bad = att("2026-11", nv1.id);
    bad.std_days = "0".into();
    assert!(env.db.payroll().put_attendance(a, &bad).await.is_err());
    let early = att("2025-12", nv1.id);
    assert_eq!(
        env.db
            .payroll()
            .put_attendance(a, &early)
            .await
            .expect_err("not employed")
            .code,
        "invalid_input"
    );

    let run = env
        .db
        .payroll()
        .create_payroll_run(a, &run_in("2026-11"))
        .await
        .expect("sheet");
    let by: std::collections::HashMap<_, _> =
        run.lines.iter().map(|l| (l.code.as_str(), l)).collect();
    let l1 = by["NV01"];
    assert_eq!(
        (l1.salary, l1.taxable_other, l1.exempt_other),
        (19_200_000, 2_300_000, 3_130_000)
    );
    assert_eq!(
        (l1.pit_income, l1.taxable, l1.pit),
        (19_316_000, 3_816_000, 190_800)
    );
    let l2 = by["NV02"];
    assert_eq!(
        (l2.salary, l2.taxable_other, l2.exempt_other),
        (10_000_000, 0, 0)
    );

    let mut full = att("2026-11", nv1.id);
    full.worked_days = "26".into();
    full.ot_weekday_hours = String::new();
    full.ot_holiday_hours = String::new();
    full.night_hours = String::new();
    full.extra_taxable = 0;
    full.extra_exempt = 0;
    env.db.payroll().put_attendance(a, &full).await.unwrap();
    env.db
        .payroll()
        .put_payroll_line(
            a,
            run.id,
            nv2.id,
            &PayrollLineInput {
                salary: 11_000_000,
                taxable_other: 0,
                exempt_other: 0,
                advance: 0,
                include: true,
            },
        )
        .await
        .unwrap();
    let applied = env
        .db
        .payroll()
        .apply_attendance(a, run.id)
        .await
        .expect("apply");
    let by: std::collections::HashMap<_, _> =
        applied.lines.iter().map(|l| (l.code.as_str(), l)).collect();
    assert_eq!(
        (
            by["NV01"].salary,
            by["NV01"].taxable_other,
            by["NV01"].exempt_other
        ),
        (20_800_000, 0, 0)
    );
    assert_eq!(by["NV02"].salary, 11_000_000);

    env.db
        .payroll()
        .post_payroll_run(a, run.id)
        .await
        .expect("post");
    assert_eq!(
        env.db
            .payroll()
            .put_attendance(a, &full)
            .await
            .expect_err("posted")
            .code,
        "payroll_posted"
    );
    assert_eq!(
        env.db
            .payroll()
            .delete_attendance(a, "2026-11", nv1.id)
            .await
            .expect_err("posted")
            .code,
        "payroll_posted"
    );
    env.db
        .payroll()
        .cancel_payroll_run(
            a,
            run.id,
            &StockCancelInput {
                reason: "sửa công".into(),
                date: Some(date!(2026 - 11 - 30)),
            },
        )
        .await
        .expect("cancel");
    env.db
        .payroll()
        .delete_attendance(a, "2026-11", nv1.id)
        .await
        .expect("delete");
    assert!(
        env.db
            .payroll()
            .list_attendance(a, "2026-11")
            .await
            .unwrap()
            .is_empty()
    );
    env.verify_clean().await;
}
