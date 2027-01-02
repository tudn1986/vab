use super::common::Api;
use axum::http::StatusCode;
use serde_json::json;
use time::Date;
use time::macros::date;
use vab_api::{AppState, router};
use vab_app::payroll::*;
use vab_testkit::*;

const M: i64 = 1_000_000;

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

fn leave(employee_id: i64, kind: &str, from: Date, to: Date) -> LeaveInput {
    LeaveInput {
        employee_id,
        kind: kind.into(),
        from_date: from,
        to_date: to,
        note: String::new(),
    }
}

fn line<'a>(v: &'a PayrollRunView, code: &str) -> &'a PayrollLineView {
    v.lines.iter().find(|l| l.code == code).unwrap()
}

#[tokio::test]
async fn fourteen_working_days_of_leave_in_a_month_remove_the_insurance_of_that_month_only() {
    let env = env_with(false).await;
    let a = &env.admin;
    let nv01 = env
        .db
        .payroll()
        .add_employee(a, &emp("NV01", 20 * M))
        .await
        .unwrap();
    let nv02 = env
        .db
        .payroll()
        .add_employee(a, &emp("NV02", 10 * M))
        .await
        .unwrap();
    let nv03 = env
        .db
        .payroll()
        .add_employee(a, &emp("NV03", 12 * M))
        .await
        .unwrap();
    let v = env
        .db
        .payroll()
        .add_leave(
            a,
            &leave(
                nv01.id,
                "maternity",
                date!(2026 - 10 - 12),
                date!(2026 - 12 - 05),
            ),
        )
        .await
        .unwrap();
    let days: Vec<(String, u32, bool)> = v
        .months
        .iter()
        .map(|m| (m.month.clone(), m.working_days, m.suspended))
        .collect();
    assert_eq!(
        days,
        vec![
            ("2026-10".to_owned(), 18, true),
            ("2026-11".to_owned(), 25, true),
            ("2026-12".to_owned(), 5, false),
        ]
    );
    assert_eq!(v.kind_label, "Nghỉ thai sản");
    env.db
        .payroll()
        .add_leave(
            a,
            &leave(
                nv02.id,
                "unpaid",
                date!(2026 - 11 - 16),
                date!(2026 - 11 - 28),
            ),
        )
        .await
        .unwrap();
    for (k, f, t) in [
        ("sick", date!(2026 - 11 - 02), date!(2026 - 11 - 07)),
        ("unpaid", date!(2026 - 11 - 16), date!(2026 - 11 - 21)),
        ("unpaid", date!(2026 - 11 - 23), date!(2026 - 11 - 24)),
    ] {
        env.db
            .payroll()
            .add_leave(a, &leave(nv03.id, k, f, t))
            .await
            .unwrap();
    }

    let oct = env
        .db
        .payroll()
        .create_payroll_run(a, &run_in("2026-10"))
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

    let l = line(&oct, "NV01");
    assert!(!l.insured && !l.unemployment);
    assert_eq!(
        (
            l.base_social,
            l.emp_bhxh,
            l.emp_bhyt,
            l.emp_bhtn,
            l.er_bhxh,
            l.er_kpcd
        ),
        (0, 0, 0, 0, 0, 0)
    );
    assert_eq!((l.pit, l.net), (225_000, 19_775_000));
    assert_eq!(l.insurance_salary, 20 * M, "mức lương đóng được giữ nguyên");
    assert!(l.warnings.contains(&"suspended_maternity".to_owned()));
    let l = line(&oct, "NV02");
    assert!(l.insured && l.warnings.iter().all(|w| !w.starts_with("suspended_")));
    assert_eq!(l.emp_bhxh, 800_000);

    assert!(!line(&nov, "NV01").insured);
    let l = line(&nov, "NV02");
    assert!(l.insured && l.emp_bhxh == 800_000);
    let l = line(&nov, "NV03");
    assert!(!l.insured && l.emp_bhxh == 0);
    assert!(l.warnings.contains(&"suspended_unpaid".to_owned()));

    let l = line(&dec, "NV01");
    assert!(l.insured && l.unemployment);
    assert_eq!(
        (l.emp_bhxh, l.emp_bhyt, l.emp_bhtn),
        (1_600_000, 300_000, 200_000)
    );
    assert_eq!((l.pit, l.net), (120_000, 17_780_000));

    let v = env
        .db
        .payroll()
        .insurance_changes(a, "2026-11")
        .await
        .unwrap();
    assert_eq!(v.rows.len(), 1);
    let r = &v.rows[0];
    assert_eq!((r.code.as_str(), r.kind.as_str()), ("NV03", "decrease"));
    assert_eq!(
        r.reason,
        "Nghỉ không lương từ 14 ngày làm việc trở lên trong tháng"
    );
    assert_eq!(
        (v.summary.fund_before, v.summary.fund_after),
        (22 * M, 10 * M)
    );
    let v = env
        .db
        .payroll()
        .insurance_changes(a, "2026-12")
        .await
        .unwrap();
    let got: Vec<(String, String, String)> = v
        .rows
        .iter()
        .map(|r| (r.code.clone(), r.kind.clone(), r.reason.clone()))
        .collect();
    assert_eq!(
        got,
        vec![
            (
                "NV01".to_owned(),
                "increase".to_owned(),
                "Đi làm lại sau nghỉ thai sản".to_owned()
            ),
            (
                "NV03".to_owned(),
                "increase".to_owned(),
                "Đi làm lại sau nghỉ không lương".to_owned()
            ),
        ]
    );
    env.verify_clean().await;
}

#[tokio::test]
async fn an_employee_who_is_not_insured_is_not_changed_by_leave() {
    let env = env_with(false).await;
    let a = &env.admin;
    let mut e = emp("NV06", 8 * M);
    e.insured = false;
    e.unemployment = false;
    e.insurance_salary = 0;
    let nv = env.db.payroll().add_employee(a, &e).await.unwrap();
    let v = env
        .db
        .payroll()
        .add_leave(
            a,
            &leave(nv.id, "sick", date!(2026 - 11 - 02), date!(2026 - 11 - 28)),
        )
        .await
        .unwrap();
    assert_eq!(v.months[0].working_days, 24);
    assert!(v.months[0].suspended);
    let run = env
        .db
        .payroll()
        .create_payroll_run(a, &run_in("2026-11"))
        .await
        .unwrap();
    let l = line(&run, "NV06");
    assert!(l.warnings.iter().all(|w| !w.starts_with("suspended_")));
    assert_eq!(l.net, 8 * M);
    let v = env
        .db
        .payroll()
        .list_leaves(a, Some(nv.id), None)
        .await
        .unwrap();
    assert!(v[0].warnings.is_empty());
    assert_eq!(v[0].months[0].applied, Some(false));
}

#[tokio::test]
async fn a_draft_is_out_of_date_until_recalculated_and_a_posted_sheet_is_not_changed() {
    let env = env_with(false).await;
    let a = &env.admin;
    let nv01 = env
        .db
        .payroll()
        .add_employee(a, &emp("NV01", 20 * M))
        .await
        .unwrap();
    let nv02 = env
        .db
        .payroll()
        .add_employee(a, &emp("NV02", 10 * M))
        .await
        .unwrap();
    let oct = env
        .db
        .payroll()
        .create_payroll_run(a, &run_in("2026-10"))
        .await
        .unwrap();
    let nov = env
        .db
        .payroll()
        .create_payroll_run(a, &run_in("2026-11"))
        .await
        .unwrap();
    env.db.payroll().post_payroll_run(a, oct.id).await.unwrap();
    let v = env
        .db
        .payroll()
        .add_leave(
            a,
            &leave(
                nv01.id,
                "sick",
                date!(2026 - 10 - 05),
                date!(2026 - 10 - 31),
            ),
        )
        .await
        .unwrap();
    assert_eq!(v.months[0].working_days, 24);
    assert_eq!(v.months[0].run_status.as_deref(), Some("posted"));
    assert_eq!(v.months[0].applied, Some(false));
    assert_eq!(v.warnings, vec!["posted_run_differs"]);
    let posted = env.db.payroll().get_payroll_run(a, oct.id).await.unwrap();
    assert!(line(&posted, "NV01").insured);

    let v = env
        .db
        .payroll()
        .add_leave(
            a,
            &leave(
                nv02.id,
                "unpaid",
                date!(2026 - 11 - 02),
                date!(2026 - 11 - 28),
            ),
        )
        .await
        .unwrap();
    assert_eq!(v.warnings, vec!["run_out_of_date"]);
    assert!(
        line(
            &env.db.payroll().get_payroll_run(a, nov.id).await.unwrap(),
            "NV02"
        )
        .insured,
        "bảng nháp chưa đổi"
    );
    let r = env
        .db
        .payroll()
        .recalc_payroll_run(a, nov.id)
        .await
        .unwrap();
    assert!(!line(&r, "NV02").insured);
    assert!(
        line(&r, "NV02")
            .warnings
            .contains(&"suspended_unpaid".to_owned())
    );
    let v = env
        .db
        .payroll()
        .list_leaves(a, Some(nv02.id), None)
        .await
        .unwrap();
    assert!(v[0].warnings.is_empty());
    assert_eq!(v[0].months[0].applied, Some(true));

    env.db.payroll().delete_leave(a, v[0].id).await.unwrap();
    let r = env
        .db
        .payroll()
        .recalc_payroll_run(a, nov.id)
        .await
        .unwrap();
    assert!(line(&r, "NV02").insured);
    assert_eq!(line(&r, "NV02").emp_bhxh, 800_000);
    assert!(
        env.db
            .payroll()
            .list_leaves(a, Some(nv02.id), None)
            .await
            .unwrap()
            .is_empty()
    );
    env.verify_clean().await;
}

#[tokio::test]
async fn bad_leave_is_refused_and_the_register_can_be_filtered() {
    let env = env_with(false).await;
    let a = &env.admin;
    let nv01 = env
        .db
        .payroll()
        .add_employee(a, &emp("NV01", 20 * M))
        .await
        .unwrap();
    let mut late = emp("NV02", 10 * M);
    late.start_date = date!(2026 - 06 - 01);
    let nv02 = env.db.payroll().add_employee(a, &late).await.unwrap();
    let ok = leave(
        nv01.id,
        "sick",
        date!(2026 - 10 - 05),
        date!(2026 - 10 - 09),
    );
    assert!(
        env.db
            .payroll()
            .add_leave(
                a,
                &leave(
                    nv01.id,
                    "holiday",
                    date!(2026 - 10 - 05),
                    date!(2026 - 10 - 09)
                )
            )
            .await
            .is_err()
    );
    assert!(
        env.db
            .payroll()
            .add_leave(
                a,
                &leave(
                    nv01.id,
                    "sick",
                    date!(2026 - 10 - 09),
                    date!(2026 - 10 - 05)
                )
            )
            .await
            .is_err()
    );
    assert!(
        env.db
            .payroll()
            .add_leave(
                a,
                &leave(
                    nv01.id,
                    "sick",
                    date!(2026 - 01 - 01),
                    date!(2030 - 01 - 01)
                )
            )
            .await
            .is_err(),
        "tối đa 1100 ngày"
    );
    let mut long_note = ok.clone();
    long_note.note = "x".repeat(201);
    assert!(env.db.payroll().add_leave(a, &long_note).await.is_err());
    let e = env
        .db
        .payroll()
        .add_leave(
            a,
            &leave(
                nv02.id,
                "sick",
                date!(2026 - 05 - 01),
                date!(2026 - 05 - 10),
            ),
        )
        .await
        .unwrap_err();
    assert!(
        e.message_vi.contains("vào làm từ 2026-06-01"),
        "{}",
        e.message_vi
    );
    assert!(
        env.db
            .payroll()
            .add_leave(
                a,
                &leave(9999, "sick", date!(2026 - 10 - 05), date!(2026 - 10 - 09))
            )
            .await
            .is_err()
    );

    let first = env.db.payroll().add_leave(a, &ok).await.unwrap();
    let e = env
        .db
        .payroll()
        .add_leave(
            a,
            &leave(
                nv01.id,
                "unpaid",
                date!(2026 - 10 - 09),
                date!(2026 - 10 - 12),
            ),
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "leave_overlap");
    env.db
        .payroll()
        .add_leave(
            a,
            &leave(
                nv01.id,
                "unpaid",
                date!(2026 - 10 - 10),
                date!(2026 - 10 - 12),
            ),
        )
        .await
        .unwrap();
    env.db
        .payroll()
        .add_leave(
            a,
            &leave(
                nv02.id,
                "sick",
                date!(2026 - 10 - 05),
                date!(2026 - 10 - 09),
            ),
        )
        .await
        .unwrap();
    assert!(!first.months[0].suspended);
    assert_eq!(first.months[0].working_days, 5);

    assert_eq!(
        env.db
            .payroll()
            .list_leaves(a, None, None)
            .await
            .unwrap()
            .len(),
        3
    );
    assert_eq!(
        env.db
            .payroll()
            .list_leaves(a, Some(nv02.id), None)
            .await
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        env.db
            .payroll()
            .list_leaves(a, None, Some("2026-10"))
            .await
            .unwrap()
            .len(),
        3
    );
    assert!(
        env.db
            .payroll()
            .list_leaves(a, None, Some("2026-09"))
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        env.db
            .payroll()
            .list_leaves(a, None, Some("2026-13"))
            .await
            .is_err()
    );
    let all = env
        .db
        .payroll()
        .list_leaves(a, Some(nv01.id), None)
        .await
        .unwrap();
    assert_eq!(all[0].from_date, "2026-10-10");

    env.db.payroll().delete_leave(a, first.id).await.unwrap();
    assert!(env.db.payroll().delete_leave(a, first.id).await.is_err());
    let viewer = env.user("kt-xem", &["XEM"], false).await;
    assert!(env.db.payroll().add_leave(&viewer, &ok).await.is_err());
    assert!(
        env.db
            .payroll()
            .delete_leave(&viewer, all[0].id)
            .await
            .is_err()
    );
    env.verify_clean().await;
}

async fn api_setup() -> Api {
    let dir = temp_dir("leave");
    let mut api = Api {
        app: router(AppState::new(&dir)),
        token: String::new(),
    };
    api.ok(
        "POST",
        "/api/v1/setup/data-files",
        Some(json!({
            "code": "acme", "company_name": "Công ty ACME", "tax_code": "0101234567", "address": "Hà Nội",
            "books_start_date": "2026-01-01", "admin_username": "admin", "admin_password": "matkhau-123"
        })),
    )
    .await;
    let v = api
        .ok(
            "POST",
            "/api/v1/auth/login",
            Some(json!({ "data": "acme", "username": "admin", "password": "matkhau-123" })),
        )
        .await;
    api.token = v["token"].as_str().unwrap().to_owned();
    api
}

#[tokio::test]
async fn the_register_is_served_by_the_api_and_a_run_shows_the_suspension() {
    let api = api_setup().await;
    let id = api
        .ok(
            "POST",
            "/api/v1/payroll/employees",
            Some(json!({
                "code": "NV01", "name": "Nhân viên NV01", "tax_code": "", "id_number": "", "bhxh_no": "",
                "group": "admin", "pit_mode": "", "insured": true, "unemployment": true, "union_member": false,
                "base_salary": 20_000_000, "insurance_salary": 20_000_000, "start_date": "2026-01-05", "note": ""
            })),
        )
        .await["id"]
        .as_i64()
        .unwrap();
    let v = api
        .ok(
            "POST",
            "/api/v1/payroll/leaves",
            Some(json!({
                "employee_id": id, "kind": "maternity", "from_date": "2026-11-02", "to_date": "2026-11-28",
                "note": "Sinh con"
            })),
        )
        .await;
    assert_eq!(v["kind_label"], "Nghỉ thai sản");
    assert_eq!(v["months"][0]["working_days"], 24);
    assert_eq!(v["months"][0]["suspended"], true);
    let lid = v["id"].as_i64().unwrap();

    let (s, e) = api
        .call(
            "POST",
            "/api/v1/payroll/leaves",
            Some(json!({ "employee_id": id, "kind": "x", "from_date": "2026-12-01", "to_date": "2026-12-02" })),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{e}");
    let (s, e) = api
        .call(
            "POST",
            "/api/v1/payroll/leaves",
            Some(json!({ "employee_id": id, "kind": "sick", "from_date": "2026-11-10", "to_date": "2026-11-12" })),
        )
        .await;
    assert_eq!(s, StatusCode::CONFLICT, "{e}");
    assert_eq!(e["code"], "leave_overlap");

    let list = api
        .ok(
            "GET",
            &format!("/api/v1/payroll/leaves?employee_id={id}&month=2026-11"),
            None,
        )
        .await;
    assert_eq!(list.as_array().unwrap().len(), 1);
    let list = api
        .ok("GET", "/api/v1/payroll/leaves?month=2026-12", None)
        .await;
    assert!(list.as_array().unwrap().is_empty());

    let run = api
        .ok(
            "POST",
            "/api/v1/payroll/runs",
            Some(json!({ "month": "2026-11", "note": "" })),
        )
        .await;
    let l = &run["lines"][0];
    assert_eq!(l["insured"], false);
    assert_eq!(l["warnings"][0], "suspended_maternity");

    api.ok("DELETE", &format!("/api/v1/payroll/leaves/{lid}"), None)
        .await;
    let (s, _) = api
        .call("DELETE", &format!("/api/v1/payroll/leaves/{lid}"), None)
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}
