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

fn d(kind: &str, amount: i64, note: &str) -> DeductionInput {
    DeductionInput {
        kind: kind.into(),
        amount,
        note: note.into(),
    }
}

fn items(v: Vec<DeductionInput>) -> PayrollDeductionsInput {
    PayrollDeductionsInput { items: v }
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

#[tokio::test]
async fn the_other_deductions_lower_the_net_pay_post_to_their_accounts_and_are_reversed_with_the_sheet()
 {
    let env = env_with(false).await;
    let a = &env.admin;
    let nv1 = env
        .db
        .payroll()
        .add_employee(a, &emp("NV01", 30_000_000))
        .await
        .unwrap();
    let run = env
        .db
        .payroll()
        .create_payroll_run(a, &run_in("2026-11"))
        .await
        .unwrap();
    assert_eq!(run.lines[0].net, 26_215_000);
    assert_eq!(run.lines[0].other_deduction, 0);
    assert!(run.lines[0].deductions.is_empty());

    let v = env
        .db
        .payroll()
        .set_payroll_deductions(
            a,
            run.id,
            nv1.id,
            &items(vec![
                d("compensation", 2_000_000, "Làm hỏng máy cắt"),
                d("overpaid", 500_000, ""),
                d("fine", 300_000, "Đi muộn tháng 10"),
                d("other", 200_000, "  Phí đồng phục  "),
            ]),
        )
        .await
        .unwrap();
    let l = &v.lines[0];
    assert_eq!(
        (
            l.other_deduction,
            l.net,
            l.pit,
            l.emp_bhxh,
            l.deductions.len()
        ),
        (3_000_000, 23_215_000, 635_000, 2_400_000, 4)
    );
    assert_eq!(l.deductions[3].note, "Phí đồng phục");
    assert_eq!(v.totals.other_deduction, 3_000_000);
    assert_eq!(v.totals.net, 23_215_000);

    let v = env
        .db
        .payroll()
        .put_payroll_line(a, run.id, nv1.id, &line_in(30_000_000, 0))
        .await
        .unwrap();
    assert_eq!(
        (v.lines[0].other_deduction, v.lines[0].net),
        (3_000_000, 23_215_000)
    );
    let v = env
        .db
        .payroll()
        .recalc_payroll_run(a, run.id)
        .await
        .unwrap();
    assert_eq!(
        (v.lines[0].other_deduction, v.lines[0].deductions.len()),
        (3_000_000, 4)
    );

    for (bad, what) in [
        (items(vec![d("gift", 1, "")]), "loại lạ"),
        (items(vec![d("fine", 0, "")]), "số không"),
        (items(vec![d("fine", -5, "")]), "số âm"),
        (
            items((0..11).map(|_| d("other", 1, "")).collect()),
            "11 khoản",
        ),
        (items(vec![d("other", 1, &"x".repeat(201))]), "ghi chú dài"),
    ] {
        let e = env
            .db
            .payroll()
            .set_payroll_deductions(a, run.id, nv1.id, &bad)
            .await
            .expect_err(what);
        assert_eq!(e.code, "invalid_input", "{what}");
    }
    let e = env
        .db
        .payroll()
        .set_payroll_deductions(a, run.id, 9999, &items(vec![d("fine", 1, "")]))
        .await
        .expect_err("not in the run");
    assert_eq!(e.code, "not_found");
    let v = env.db.payroll().get_payroll_run(a, run.id).await.unwrap();
    assert_eq!(v.lines[0].other_deduction, 3_000_000);

    let v = env
        .db
        .payroll()
        .set_payroll_deductions(a, run.id, nv1.id, &items(vec![d("other", 26_215_001, "")]))
        .await
        .unwrap();
    assert!(v.lines[0].warnings.contains(&"net_negative".to_owned()));
    let e = env
        .db
        .payroll()
        .post_payroll_run(a, run.id)
        .await
        .expect_err("negative net");
    assert_eq!(e.code, "payroll_blocked");
    assert_eq!(env.nets().await.get("334").copied().unwrap_or(0), 0);

    env.db
        .payroll()
        .set_payroll_deductions(
            a,
            run.id,
            nv1.id,
            &items(vec![
                d("compensation", 2_000_000, "Làm hỏng máy cắt"),
                d("overpaid", 500_000, ""),
                d("fine", 300_000, "Đi muộn tháng 10"),
                d("other", 200_000, "Phí đồng phục"),
            ]),
        )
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
    assert_eq!(n["334"], -23_215_000);
    assert_eq!(n["1388"], -2_500_000);
    assert_eq!(n["711"], -300_000);
    assert_eq!(n["3388"], -200_000);
    assert_eq!(
        (
            posted.lines[0].other_deduction,
            posted.lines[0].deductions.len()
        ),
        (3_000_000, 4)
    );
    let e = env
        .db
        .payroll()
        .set_payroll_deductions(a, run.id, nv1.id, &items(vec![]))
        .await
        .expect_err("posted");
    assert_eq!(e.code, "payroll_not_draft");

    env.db
        .payroll()
        .cancel_payroll_run(
            a,
            run.id,
            &StockCancelInput {
                reason: "Lập nhầm".into(),
                date: Some(date!(2026 - 11 - 30)),
            },
        )
        .await
        .expect("cancel");
    let n = env.nets().await;
    for acct in ["334", "1388", "711", "3388"] {
        assert_eq!(n.get(acct).copied().unwrap_or(0), 0, "{acct}");
    }

    let run2 = env
        .db
        .payroll()
        .create_payroll_run(a, &run_in("2026-11"))
        .await
        .unwrap();
    assert_eq!(run2.lines[0].other_deduction, 0);
    env.db
        .payroll()
        .set_payroll_deductions(
            a,
            run2.id,
            nv1.id,
            &items(vec![d("compensation", 1_000_000, "")]),
        )
        .await
        .unwrap();
    env.db.payroll().post_payroll_run(a, run2.id).await.unwrap();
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
    assert_eq!(paid.payments[0].total, 25_215_000);
    let n = env.nets().await;
    assert_eq!(n.get("334").copied().unwrap_or(0), 0);
    assert_eq!(n["1388"], -1_000_000);
    env.verify_clean().await;
}

#[tokio::test]
async fn a_draft_with_deductions_can_be_deleted_and_taking_an_employee_out_drops_the_deductions() {
    let env = env_with(false).await;
    let a = &env.admin;
    let nv1 = env
        .db
        .payroll()
        .add_employee(a, &emp("NV01", 20_000_000))
        .await
        .unwrap();
    let nv2 = env
        .db
        .payroll()
        .add_employee(a, &emp("NV02", 10_000_000))
        .await
        .unwrap();
    let run = env
        .db
        .payroll()
        .create_payroll_run(a, &run_in("2026-11"))
        .await
        .unwrap();
    for e in [nv1.id, nv2.id] {
        env.db
            .payroll()
            .set_payroll_deductions(a, run.id, e, &items(vec![d("fine", 100_000, "")]))
            .await
            .unwrap();
    }
    let v = env.db.payroll().get_payroll_run(a, run.id).await.unwrap();
    assert_eq!(v.totals.other_deduction, 200_000);
    let mut out = line_in(10_000_000, 0);
    out.include = false;
    env.db
        .payroll()
        .put_payroll_line(a, run.id, nv2.id, &out)
        .await
        .unwrap();
    let v = env
        .db
        .payroll()
        .put_payroll_line(a, run.id, nv2.id, &line_in(10_000_000, 0))
        .await
        .unwrap();
    let back = v.lines.iter().find(|l| l.code == "NV02").unwrap();
    assert_eq!((back.other_deduction, back.deductions.len()), (0, 0));
    let first = v.lines.iter().find(|l| l.code == "NV01").unwrap();
    assert_eq!(first.other_deduction, 100_000);
    env.db
        .payroll()
        .delete_payroll_run(a, run.id)
        .await
        .expect("delete");
    assert!(env.db.payroll().get_payroll_run(a, run.id).await.is_err());
    env.verify_clean().await;
}
