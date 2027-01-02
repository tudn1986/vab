use time::macros::date;
use vab_app::payroll::*;
use vab_app::stock::StockCancelInput;
use vab_domain::payroll::Params;
use vab_testkit::*;

fn emp(code: &str, group: &str, salary: i64) -> EmployeeInput {
    EmployeeInput {
        code: code.into(),
        name: format!("Nhân viên {code}"),
        tax_code: String::new(),
        id_number: String::new(),
        bhxh_no: String::new(),
        group: group.into(),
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

fn cancel(reason: &str, _d: time::Date) -> StockCancelInput {
    StockCancelInput {
        reason: reason.into(),
        date: None,
    }
}

fn run_in(month: &str) -> PayrollRunInput {
    PayrollRunInput {
        month: month.into(),
        note: String::new(),
    }
}

async fn team(env: &TestEnv) -> (i64, i64, i64) {
    let a = &env.admin;
    let e1 = env
        .db
        .payroll()
        .add_employee(a, &emp("NV01", "admin", 30_000_000))
        .await
        .expect("nv01");
    let mut two = emp("NV02", "production", 20_000_000);
    two.union_member = true;
    let e2 = env.db.payroll().add_employee(a, &two).await.expect("nv02");
    env.db
        .payroll()
        .add_dependent(
            a,
            e2.id,
            &DependentInput {
                name: "Con của NV02".into(),
                relation: "con".into(),
                tax_code: String::new(),
                birth_date: String::new(),
                id_type: String::new(),
                id_number: String::new(),
                from_month: "2026-01".into(),
                to_month: None,
            },
        )
        .await
        .expect("dependent");
    let mut three = emp("NV03", "direct", 5_000_000);
    three.insured = false;
    three.unemployment = false;
    three.insurance_salary = 0;
    three.pit_mode = "flat".into();
    let e3 = env
        .db
        .payroll()
        .add_employee(a, &three)
        .await
        .expect("nv03");
    (e1.id, e2.id, e3.id)
}

#[tokio::test]
async fn new_employee_gets_object_role() {
    let env = env_with(false).await;
    let a = &env.admin;
    let created = env
        .db
        .payroll()
        .add_employee(a, &emp("NV09", "admin", 10_000_000))
        .await
        .expect("add employee");
    assert_eq!(created.code, "NV09");

    let objects = env
        .db
        .catalog_ops()
        .list_objects(a)
        .await
        .expect("list objects");
    let obj = objects
        .iter()
        .find(|o| o.code == created.code)
        .expect("đối tượng kế toán của nhân viên vừa tạo phải tồn tại");
    assert_eq!(obj.kind, vab_domain::ObjectKind::Employee);
    assert!(
        obj.has_role(vab_domain::ObjectRole::Employee),
        "nhân viên mới phải có vai trò 'employee' trong object_role (ADR 0019 / Lô 85)"
    );

    let imported = env
        .db
        .payroll()
        .employees_import(a, &[emp("NV10", "production", 9_000_000)])
        .await
        .expect("import employees");
    assert_eq!(imported, 1);
    let objects = env
        .db
        .catalog_ops()
        .list_objects(a)
        .await
        .expect("list objects");
    let obj10 = objects
        .iter()
        .find(|o| o.code == "NV10")
        .expect("đối tượng NV10 phải tồn tại");
    assert!(
        obj10.has_role(vab_domain::ObjectRole::Employee),
        "nhân viên nhập hàng loạt cũng phải có vai trò 'employee' (ADR 0019 / Lô 85)"
    );
}

#[tokio::test]
async fn a_month_of_payroll_posts_pays_and_cancels() {
    let env = env_with(false).await;
    let a = &env.admin;
    let (e1, e2, e3) = team(&env).await;

    let run = env
        .db
        .payroll()
        .create_payroll_run(a, &run_in("2026-11"))
        .await
        .expect("sheet");
    assert_eq!((run.status.as_str(), run.lines.len()), ("draft", 3));
    assert_eq!(run.param_from, "2026-07-01");

    let by: std::collections::HashMap<_, _> =
        run.lines.iter().map(|l| (l.code.as_str(), l)).collect();
    let n1 = by["NV01"];
    assert_eq!(
        (n1.emp_bhxh, n1.emp_bhyt, n1.emp_bhtn, n1.pit, n1.net),
        (2_400_000, 450_000, 300_000, 635_000, 26_215_000)
    );
    let n2 = by["NV02"];
    assert_eq!((n2.dependents, n2.pit, n2.union_due), (1, 0, 200_000));
    assert_eq!(n2.net, 17_700_000);
    let n3 = by["NV03"];
    assert_eq!((n3.pit, n3.net, n3.emp_bhxh), (500_000, 4_500_000, 0));

    let t = &run.totals;
    assert_eq!(
        (t.gross, t.pit, t.net, t.union_due),
        (55_000_000, 1_135_000, 48_415_000, 200_000)
    );
    assert_eq!(
        (t.emp_bhxh, t.emp_bhyt, t.emp_bhtn),
        (4_000_000, 750_000, 500_000)
    );
    assert_eq!(
        (t.er_bhxh, t.er_tnld, t.er_bhyt, t.er_bhtn, t.er_kpcd),
        (8_500_000, 250_000, 1_500_000, 500_000, 1_000_000)
    );
    assert_eq!(t.cost, 66_750_000);
    assert!(env.nets().await.get("334").copied().unwrap_or(0) == 0);

    let dup = env
        .db
        .payroll()
        .create_payroll_run(a, &run_in("2026-11"))
        .await
        .expect_err("duplicate");
    assert_eq!(dup.code, "payroll_exists");

    let posted = env
        .db
        .payroll()
        .post_payroll_run(a, run.id)
        .await
        .expect("post");
    assert_eq!(posted.status, "posted");
    assert!(posted.voucher_no.is_some());
    let n = env.nets().await;
    let g = |k: &str| n.get(k).copied().unwrap_or(0);
    assert_eq!(g("6421"), 37_050_000);
    assert_eq!(g("6271"), 24_700_000);
    assert_eq!(g("622"), 5_000_000);
    assert_eq!(g("334"), -48_415_000);
    assert_eq!(g("3383"), -12_750_000);
    assert_eq!(g("3384"), -2_250_000);
    assert_eq!(g("3386"), -1_000_000);
    assert_eq!(g("3382"), -1_200_000);
    assert_eq!(g("3335"), -1_135_000);
    env.verify_clean().await;

    let vno = posted.voucher_no.clone().unwrap();
    let rows = env
        .db
        .list_vouchers(a, &vab_app::ports::VoucherFilter::default())
        .await
        .unwrap();
    let row = rows.iter().find(|r| r.voucher_no == vno).expect("voucher");
    let id = vab_domain::VoucherId::from_uuid(row.id.parse().expect("uuid"));
    let err = env
        .db
        .voucher_action(
            a,
            id,
            vab_domain::workflow::WorkflowAction::Cancel,
            "thử",
            None,
        )
        .await
        .expect_err("owned");
    assert_eq!(err.code, "owned_by_module");

    let again = env
        .db
        .payroll()
        .post_payroll_run(a, run.id)
        .await
        .expect_err("again");
    assert_eq!(again.code, "payroll_not_draft");
    let edit = env
        .db
        .payroll()
        .put_payroll_line(
            a,
            run.id,
            e1,
            &PayrollLineInput {
                salary: 1,
                taxable_other: 0,
                exempt_other: 0,
                advance: 0,
                include: true,
            },
        )
        .await
        .expect_err("edit");
    assert_eq!(edit.code, "payroll_not_draft");

    let first = env
        .db
        .payroll()
        .pay_payroll_run(
            a,
            run.id,
            &PayrollPayInput {
                date: date!(2026 - 12 - 05),
                account: "112".into(),
                employees: vec![e1, e3],
            },
        )
        .await
        .expect("pay");
    assert_eq!(first.totals.paid, 26_215_000 + 4_500_000);
    assert_eq!(env.nets().await.get("112").copied(), Some(-30_715_000));
    let rest = env
        .db
        .payroll()
        .pay_payroll_run(
            a,
            run.id,
            &PayrollPayInput {
                date: date!(2026 - 12 - 06),
                account: "112".into(),
                employees: vec![],
            },
        )
        .await
        .expect("rest");
    assert_eq!(rest.totals.paid, 48_415_000);
    assert_eq!(env.nets().await.get("334").copied().unwrap_or(0), 0);
    let nothing = env
        .db
        .payroll()
        .pay_payroll_run(
            a,
            run.id,
            &PayrollPayInput {
                date: date!(2026 - 12 - 07),
                account: "112".into(),
                employees: vec![],
            },
        )
        .await
        .expect_err("nothing left");
    assert_eq!(nothing.code, "nothing_to_do");
    let not_cash = env
        .db
        .payroll()
        .pay_payroll_run(
            a,
            run.id,
            &PayrollPayInput {
                date: date!(2026 - 12 - 07),
                account: "131".into(),
                employees: vec![],
            },
        )
        .await
        .expect_err("not cash");
    assert_eq!(not_cash.code, "invalid_input");

    let blocked = env
        .db
        .payroll()
        .cancel_payroll_run(a, run.id, &cancel("sai", date!(2026 - 12 - 08)))
        .await
        .expect_err("paid");
    assert_eq!(blocked.code, "payroll_paid");
    for p in &rest.payments {
        env.db
            .payroll()
            .cancel_payroll_payment(a, p.id, &cancel("hủy chi", date!(2026 - 12 - 08)))
            .await
            .expect("cancel payment");
    }
    assert_eq!(env.nets().await.get("112").copied().unwrap_or(0), 0);
    let gone = env
        .db
        .payroll()
        .cancel_payroll_run(a, run.id, &cancel("lập sai", date!(2026 - 12 - 08)))
        .await
        .expect("cancel");
    assert_eq!(gone.status, "cancelled");
    let n = env.nets().await;
    assert!(
        [
            "334", "6421", "6271", "622", "3383", "3384", "3386", "3382", "3335"
        ]
        .iter()
        .all(|k| n.get(*k).copied().unwrap_or(0) == 0)
    );
    env.verify_clean().await;
    assert!(
        env.db
            .payroll()
            .create_payroll_run(a, &run_in("2026-11"))
            .await
            .is_ok()
    );
    let _ = e2;
}

#[tokio::test]
async fn a_draft_follows_the_records_and_can_be_edited() {
    let env = env_with(false).await;
    let a = &env.admin;
    let (e1, e2, _e3) = team(&env).await;
    let run = env
        .db
        .payroll()
        .create_payroll_run(a, &run_in("2026-11"))
        .await
        .unwrap();

    let r = env
        .db
        .payroll()
        .put_payroll_line(
            a,
            run.id,
            e1,
            &PayrollLineInput {
                salary: 30_000_000,
                taxable_other: 5_000_000,
                exempt_other: 730_000,
                advance: 0,
                include: true,
            },
        )
        .await
        .unwrap();
    let l1 = r.lines.iter().find(|l| l.code == "NV01").unwrap();
    assert_eq!(
        (l1.pit_income, l1.taxable, l1.pit),
        (31_850_000, 16_350_000, 1_135_000)
    );
    assert_eq!(l1.gross, 35_730_000);
    assert_eq!(l1.net, 35_730_000 - 3_150_000 - 1_135_000);

    let e3 = r
        .lines
        .iter()
        .find(|l| l.code == "NV03")
        .unwrap()
        .employee_id;
    let r = env
        .db
        .payroll()
        .put_payroll_line(
            a,
            run.id,
            e3,
            &PayrollLineInput {
                salary: 0,
                taxable_other: 0,
                exempt_other: 0,
                advance: 0,
                include: false,
            },
        )
        .await
        .unwrap();
    assert_eq!(r.lines.len(), 2);

    let mut two = emp("NV02", "production", 20_000_000);
    two.union_member = true;
    two.insurance_salary = 10_000_000;
    env.db.payroll().update_employee(a, e2, &two).await.unwrap();
    let r = env
        .db
        .payroll()
        .recalc_payroll_run(a, run.id)
        .await
        .unwrap();
    let l2 = r.lines.iter().find(|l| l.code == "NV02").unwrap();
    assert_eq!(
        (l2.emp_bhxh, l2.emp_bhyt, l2.emp_bhtn, l2.union_due),
        (800_000, 150_000, 100_000, 100_000)
    );

    let err = env
        .db
        .payroll()
        .delete_employee(a, e1)
        .await
        .expect_err("in use");
    assert_eq!(err.code, "employee_in_use");
    env.db
        .payroll()
        .delete_payroll_run(a, run.id)
        .await
        .unwrap();
    assert!(
        env.db
            .payroll()
            .list_payroll_runs(a)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn blocked_sheets_and_missing_parameters_are_refused() {
    let env = env_with(false).await;
    let a = &env.admin;
    team(&env).await;
    let err = env
        .db
        .payroll()
        .create_payroll_run(a, &run_in("2024-05"))
        .await
        .expect_err("no parameters");
    assert_eq!(err.code, "payroll_param_missing");

    let mut poor = emp("NV09", "admin", 100_000);
    poor.insurance_salary = 4_730_000;
    let p = env.db.payroll().add_employee(a, &poor).await.unwrap();
    let run = env
        .db
        .payroll()
        .create_payroll_run(a, &run_in("2026-11"))
        .await
        .unwrap();
    let l = run.lines.iter().find(|l| l.employee_id == p.id).unwrap();
    assert!(l.net < 0 && l.warnings.contains(&"net_negative".to_owned()));
    let err = env
        .db
        .payroll()
        .post_payroll_run(a, run.id)
        .await
        .expect_err("negative");
    assert_eq!(err.code, "payroll_blocked");
    assert!(err.message_vi.contains("NV09"));
    env.db
        .payroll()
        .put_payroll_line(
            a,
            run.id,
            p.id,
            &PayrollLineInput {
                salary: 0,
                taxable_other: 0,
                exempt_other: 0,
                advance: 0,
                include: false,
            },
        )
        .await
        .unwrap();
    assert!(env.db.payroll().post_payroll_run(a, run.id).await.is_ok());
}

#[tokio::test]
async fn dependents_count_by_month_and_new_parameters_apply_from_their_date() {
    let env = env_with(false).await;
    let a = &env.admin;
    let e = env
        .db
        .payroll()
        .add_employee(a, &emp("NV01", "admin", 30_000_000))
        .await
        .unwrap();
    env.db
        .payroll()
        .add_dependent(
            a,
            e.id,
            &DependentInput {
                name: "Vợ".into(),
                relation: "vợ".into(),
                tax_code: String::new(),
                birth_date: String::new(),
                id_type: String::new(),
                id_number: String::new(),
                from_month: "2026-12".into(),
                to_month: Some("2027-02".into()),
            },
        )
        .await
        .unwrap();
    let nov = env
        .db
        .payroll()
        .create_payroll_run(a, &run_in("2026-11"))
        .await
        .unwrap();
    let dec = env
        .db
        .payroll()
        .create_payroll_run(a, &run_in("2026-12"))
        .await
        .unwrap();
    let mar = env
        .db
        .payroll()
        .create_payroll_run(a, &run_in("2027-03"))
        .await
        .unwrap();
    assert_eq!(nov.lines[0].dependents, 0);
    assert_eq!(dec.lines[0].dependents, 1);
    assert_eq!(dec.lines[0].deduction, 21_700_000);
    assert_eq!(mar.lines[0].dependents, 0);

    let sets = env.db.payroll().list_payroll_params(a).await.unwrap();
    let mut p: Params = sets.last().unwrap().params.clone();
    p.personal_deduction = 20_000_000;
    p.source = "Thử nghiệm".into();
    let bad_day = env
        .db
        .payroll()
        .add_payroll_param(
            a,
            &ParamSetInput {
                effective_from: date!(2027 - 04 - 15),
                params: p.clone(),
            },
        )
        .await
        .expect_err("not the first of the month");
    assert_eq!(bad_day.code, "invalid_input");
    let after = env
        .db
        .payroll()
        .add_payroll_param(
            a,
            &ParamSetInput {
                effective_from: date!(2027 - 04 - 01),
                params: p,
            },
        )
        .await
        .unwrap();
    assert_eq!(after.last().unwrap().origin, "entered");
    let apr = env
        .db
        .payroll()
        .create_payroll_run(a, &run_in("2027-04"))
        .await
        .unwrap();
    assert_eq!(apr.param_from, "2027-04-01");
    assert_eq!(apr.lines[0].deduction, 20_000_000);
    let mar = env
        .db
        .payroll()
        .recalc_payroll_run(a, mar.id)
        .await
        .unwrap();
    assert_eq!(mar.lines[0].deduction, 15_500_000);
}

#[tokio::test]
async fn the_year_register_adds_up_the_posted_sheets_and_payroll_needs_its_own_right() {
    let env = env_with(false).await;
    let a = &env.admin;
    team(&env).await;
    for m in ["2026-10", "2026-11"] {
        let r = env
            .db
            .payroll()
            .create_payroll_run(a, &run_in(m))
            .await
            .unwrap();
        env.db.payroll().post_payroll_run(a, r.id).await.unwrap();
    }
    let draft = env
        .db
        .payroll()
        .create_payroll_run(a, &run_in("2026-12"))
        .await
        .unwrap();
    let rows = env.db.payroll().payroll_pit_year(a, 2026).await.unwrap();
    assert_eq!(rows.len(), 3);
    let nv1 = rows.iter().find(|r| r.code == "NV01").unwrap();
    assert_eq!((nv1.months, nv1.gross, nv1.pit), (2, 60_000_000, 1_270_000));
    assert_eq!(
        (nv1.pit_income, nv1.deduction, nv1.taxable),
        (53_700_000, 31_000_000, 22_700_000)
    );
    assert!(
        env.db
            .payroll()
            .payroll_pit_year(a, 2027)
            .await
            .unwrap()
            .is_empty()
    );
    let _ = draft;

    let viewer = env.user("xem", &["XEM"], false).await;
    let err = env
        .db
        .payroll()
        .list_employees(&viewer, None)
        .await
        .expect_err("no right");
    assert_eq!(err.code, "forbidden");
    let ktth = env.user("ktth", &["KTTH"], true).await;
    assert!(env.db.payroll().list_employees(&ktth, None).await.is_ok());
}
