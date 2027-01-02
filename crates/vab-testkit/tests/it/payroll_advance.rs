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

fn run_in(month: &str) -> PayrollRunInput {
    PayrollRunInput {
        month: month.into(),
        note: String::new(),
    }
}

fn line_in(salary: i64, advance: i64) -> PayrollLineInput {
    PayrollLineInput {
        salary,
        taxable_other: 0,
        exempt_other: 0,
        advance,
        include: true,
    }
}

async fn lend(env: &TestEnv, code: &str, amount: i64, d: time::Date) {
    let objects = env
        .db
        .catalog_ops()
        .list_objects(&env.admin)
        .await
        .expect("objects");
    let o = objects
        .iter()
        .find(|o| o.code == code)
        .expect("employee object")
        .id;
    let mut l = line("141", "3388", amount);
    l.debit_object = Some(o);
    env.db
        .save_and_post(&env.admin, &voucher("PKT", d, vec![l]), None)
        .await
        .expect("advance voucher");
}

fn cancel(reason: &str, d: time::Date) -> StockCancelInput {
    StockCancelInput {
        reason: reason.into(),
        date: Some(d),
    }
}

#[tokio::test]
async fn an_advance_is_taken_from_the_pay_posted_to_141_and_limited_by_the_balance() {
    let env = env_with(false).await;
    let a = &env.admin;
    let nv1 = env
        .db
        .payroll()
        .add_employee(a, &emp("NV01", 30_000_000))
        .await
        .unwrap();
    lend(&env, "NV01", 5_000_000, date!(2026 - 11 - 03)).await;
    assert_eq!(env.nets().await["141"], 5_000_000);

    let run = env
        .db
        .payroll()
        .create_payroll_run(a, &run_in("2026-11"))
        .await
        .unwrap();
    let l = &run.lines[0];
    assert_eq!(
        (l.advance, l.advance_balance, l.net),
        (0, 5_000_000, 26_215_000)
    );

    let v = env
        .db
        .payroll()
        .put_payroll_line(a, run.id, nv1.id, &line_in(30_000_000, 3_000_000))
        .await
        .unwrap();
    let l = &v.lines[0];
    assert_eq!(
        (l.advance, l.pit, l.emp_bhxh, l.net),
        (3_000_000, 635_000, 2_400_000, 23_215_000)
    );
    assert_eq!(v.totals.advance, 3_000_000);
    assert!(l.warnings.is_empty(), "{:?}", l.warnings);

    let v = env
        .db
        .payroll()
        .put_payroll_line(a, run.id, nv1.id, &line_in(30_000_000, 6_000_000))
        .await
        .unwrap();
    assert!(
        v.lines[0]
            .warnings
            .contains(&"advance_over_balance".to_owned())
    );
    let err = env
        .db
        .payroll()
        .post_payroll_run(a, run.id)
        .await
        .expect_err("over the balance");
    assert_eq!(err.code, "payroll_blocked");
    assert!(err.message_vi.contains("141"), "{}", err.message_vi);
    assert_eq!(env.nets().await.get("334").copied().unwrap_or(0), 0);

    assert!(
        env.db
            .payroll()
            .put_payroll_line(a, run.id, nv1.id, &line_in(30_000_000, -1))
            .await
            .is_err()
    );

    env.db
        .payroll()
        .put_payroll_line(a, run.id, nv1.id, &line_in(30_000_000, 3_000_000))
        .await
        .unwrap();
    let posted = env
        .db
        .payroll()
        .post_payroll_run(a, run.id)
        .await
        .expect("post");
    assert_eq!(posted.status, "posted");
    let n = env.nets().await;
    assert_eq!(n["141"], 2_000_000);
    assert_eq!(n["334"], -23_215_000);
    assert_eq!(
        (posted.lines[0].advance, posted.lines[0].advance_balance),
        (3_000_000, 0)
    );

    env.db
        .payroll()
        .cancel_payroll_run(a, run.id, &cancel("Lập nhầm", date!(2026 - 11 - 30)))
        .await
        .expect("cancel");
    let n = env.nets().await;
    assert_eq!(n["141"], 5_000_000);
    assert_eq!(n.get("334").copied().unwrap_or(0), 0);

    let run2 = env
        .db
        .payroll()
        .create_payroll_run(a, &run_in("2026-11"))
        .await
        .unwrap();
    assert_eq!(run2.lines[0].advance, 0);
    env.db
        .payroll()
        .put_payroll_line(a, run2.id, nv1.id, &line_in(30_000_000, 5_000_000))
        .await
        .unwrap();
    let posted = env.db.payroll().post_payroll_run(a, run2.id).await.unwrap();
    assert_eq!(posted.lines[0].net, 21_215_000);
    let paid = env
        .db
        .payroll()
        .pay_payroll_run(
            a,
            run2.id,
            &PayrollPayInput {
                date: date!(2026 - 12 - 05),
                account: "112".into(),
                employees: vec![],
            },
        )
        .await
        .expect("pay");
    assert_eq!(paid.payments[0].total, 21_215_000);
    let n = env.nets().await;
    assert_eq!(n.get("141").copied().unwrap_or(0), 0);
    assert_eq!(n.get("334").copied().unwrap_or(0), 0);
    env.verify_clean().await;
}

#[tokio::test]
async fn the_advance_survives_recalculation_and_applying_attendance() {
    let env = env_with(false).await;
    let a = &env.admin;
    let nv1 = env
        .db
        .payroll()
        .add_employee(a, &emp("NV01", 20_800_000))
        .await
        .unwrap();
    lend(&env, "NV01", 2_000_000, date!(2026 - 11 - 02)).await;
    env.db
        .payroll()
        .put_attendance(
            a,
            &AttendanceInput {
                month: "2026-11".into(),
                employee_id: nv1.id,
                std_days: "26".into(),
                worked_days: "24".into(),
                paid_leave_days: String::new(),
                ot_weekday_hours: String::new(),
                ot_rest_hours: String::new(),
                ot_holiday_hours: String::new(),
                night_hours: String::new(),
                extra_taxable: 0,
                extra_exempt: 0,
                note: String::new(),
            },
        )
        .await
        .unwrap();
    let run = env
        .db
        .payroll()
        .create_payroll_run(a, &run_in("2026-11"))
        .await
        .unwrap();
    assert_eq!(run.lines[0].salary, 19_200_000);
    env.db
        .payroll()
        .put_payroll_line(a, run.id, nv1.id, &line_in(19_200_000, 1_500_000))
        .await
        .unwrap();
    let v = env
        .db
        .payroll()
        .recalc_payroll_run(a, run.id)
        .await
        .unwrap();
    assert_eq!(v.lines[0].advance, 1_500_000);
    let v = env.db.payroll().apply_attendance(a, run.id).await.unwrap();
    assert_eq!(v.lines[0].advance, 1_500_000);
    assert_eq!(v.lines[0].salary, 19_200_000);
    assert_eq!(v.totals.advance, 1_500_000);
}
