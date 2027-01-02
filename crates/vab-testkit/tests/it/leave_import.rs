use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use rust_xlsxwriter::{ExcelDateTime, Format, Workbook};
use serde_json::Value;
use time::macros::date;
use tower::ServiceExt;
use vab_app::payroll::EmployeeInput;
use vab_reports::import::{Kind, parse_leaves, template};
use vab_testkit::*;

enum C<'a> {
    S(&'a str),
    D(u16, u8, u8),
}

fn file(rows: &[Vec<C>]) -> Vec<u8> {
    let mut wb = Workbook::new();
    let ws = wb.add_worksheet();
    let datef = Format::new().set_num_format("dd/mm/yyyy");
    for (i, h) in Kind::Leaves.headers().iter().enumerate() {
        ws.write_string(0, i as u16, *h).unwrap();
    }
    for (r, row) in rows.iter().enumerate() {
        for (c, cell) in row.iter().enumerate() {
            let (r, c) = (r as u32 + 1, c as u16);
            match cell {
                C::S(s) => ws.write_string(r, c, *s).map(|_| ()).unwrap(),
                C::D(y, m, d) => ws
                    .write_datetime_with_format(
                        r,
                        c,
                        ExcelDateTime::from_ymd(*y, *m, *d).unwrap(),
                        &datef,
                    )
                    .map(|_| ())
                    .unwrap(),
            }
        }
    }
    wb.save_to_buffer().unwrap()
}

fn row<'a>(code: &'a str, kind: &'a str, from: C<'a>, to: C<'a>, note: &'a str) -> Vec<C<'a>> {
    vec![C::S(code), C::S(kind), from, to, C::S(note)]
}

fn errors_of(bytes: &[u8]) -> String {
    match parse_leaves(bytes) {
        Ok(_) => panic!("tệp phải bị từ chối"),
        Err(e) => format!("{} {:?}", e.message_vi, e.details),
    }
}

#[test]
fn the_template_has_the_five_columns() {
    assert_eq!(Kind::parse("leaves"), Some(Kind::Leaves));
    assert_eq!(Kind::Leaves.headers().len(), 5);
    let bytes = template(Kind::Leaves).unwrap();
    assert!(parse_leaves(&bytes).is_err(), "mẫu chưa có dòng dữ liệu");
}

#[test]
fn kinds_may_be_words_or_codes_and_dates_real_or_text() {
    let rows = parse_leaves(&file(&[
        row(
            "NV1",
            "Thai sản",
            C::D(2026, 10, 12),
            C::D(2026, 12, 5),
            "Sinh con",
        ),
        row("NV2", "ỐM ĐAU", C::S("01/03/2026"), C::S("10/03/2026"), ""),
        row(
            "NV3",
            "Nghỉ không lương",
            C::S("2026-04-01"),
            C::S("2026-04-30"),
            "Việc riêng",
        ),
        row("NV4", " maternity ", C::D(2026, 1, 5), C::D(2026, 1, 5), ""),
        row("NV5", "sick", C::D(2026, 2, 2), C::D(2026, 2, 3), ""),
        row("NV6", "khong luong", C::D(2026, 2, 2), C::D(2026, 2, 3), ""),
    ]))
    .unwrap();
    let kinds: Vec<&str> = rows.iter().map(|r| r.leave.kind.as_str()).collect();
    assert_eq!(
        kinds,
        ["maternity", "sick", "unpaid", "maternity", "sick", "unpaid"]
    );
    assert_eq!(rows[0].row, 2);
    assert_eq!(rows[5].row, 7);
    assert_eq!(rows[0].leave.from_date, date!(2026 - 10 - 12));
    assert_eq!(rows[0].leave.to_date, date!(2026 - 12 - 05));
    assert_eq!(rows[1].leave.from_date, date!(2026 - 03 - 01));
    assert_eq!(rows[2].leave.to_date, date!(2026 - 04 - 30));
    assert_eq!(rows[0].leave.note, "Sinh con");
    assert_eq!(rows[0].employee_code, "NV1");
    assert_eq!(rows[0].leave.employee_id, 0);
}

#[test]
fn every_bad_row_is_named_by_its_excel_row() {
    let long = "x".repeat(201);
    let e = errors_of(&file(&[
        row("", "sick", C::D(2026, 3, 1), C::D(2026, 3, 5), ""),
        row("NV1", "nghỉ phép", C::D(2026, 3, 1), C::D(2026, 3, 5), ""),
        row("NV1", "sick", C::S("không phải ngày"), C::D(2026, 3, 5), ""),
        row("NV1", "sick", C::D(2026, 3, 9), C::D(2026, 3, 5), ""),
        row("NV1", "sick", C::D(2026, 1, 1), C::D(2029, 12, 31), ""),
        row("NV1", "sick", C::D(2026, 3, 1), C::D(2026, 3, 5), &long),
    ]));
    for n in 2..=7 {
        assert!(e.contains(&format!("Dòng {n}:")), "thiếu lỗi dòng {n}: {e}");
    }
    assert!(e.contains("thiếu mã nhân viên"), "{e}");
    assert!(e.contains("loại nghỉ"), "{e}");
    assert!(e.contains("dd/MM/yyyy"), "{e}");
    assert!(e.contains("không được trước ngày bắt đầu"), "{e}");
    assert!(e.contains("1100 ngày"), "{e}");
    assert!(e.contains("200 ký tự"), "{e}");
}

#[test]
fn overlaps_inside_the_file_are_refused_but_neighbours_and_other_people_are_fine() {
    let e = errors_of(&file(&[
        row("NV1", "sick", C::D(2026, 3, 1), C::D(2026, 3, 10), ""),
        row("NV1", "unpaid", C::D(2026, 3, 10), C::D(2026, 3, 15), ""),
        row("NV2", "sick", C::D(2026, 3, 1), C::D(2026, 3, 10), ""),
    ]));
    assert!(e.contains("Dòng 3:") && e.contains("dòng 2 của tệp"), "{e}");
    assert!(!e.contains("Dòng 4:"), "{e}");
    assert_eq!(
        parse_leaves(&file(&[
            row("NV1", "sick", C::D(2026, 3, 1), C::D(2026, 3, 10), ""),
            row("NV1", "unpaid", C::D(2026, 3, 11), C::D(2026, 3, 15), ""),
        ]))
        .unwrap()
        .len(),
        2
    );
}

#[test]
fn a_blank_row_keeps_the_excel_numbering() {
    let e = errors_of(&file(&[
        row("NV1", "sick", C::D(2026, 3, 1), C::D(2026, 3, 5), ""),
        vec![],
        row("NV1", "lạ", C::D(2026, 4, 1), C::D(2026, 4, 5), ""),
    ]));
    assert!(e.contains("Dòng 4:") && !e.contains("Dòng 3:"), "{e}");
}

fn emp(code: &str, start: time::Date) -> EmployeeInput {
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
        base_salary: 10_000_000,
        insurance_salary: 10_000_000,
        start_date: start,
        end_date: None,
        note: String::new(),
    }
}

async fn call(
    app: &Router,
    method: &str,
    path: &str,
    tok: &str,
    body: Vec<u8>,
) -> (StatusCode, Vec<u8>, Value) {
    let req = Request::builder()
        .method(method)
        .uri(path)
        .header("authorization", format!("Bearer test~{tok}"))
        .header("content-type", "application/octet-stream")
        .body(Body::from(body))
        .unwrap();
    let r = app.clone().oneshot(req).await.unwrap();
    let s = r.status();
    let b = r.into_body().collect().await.unwrap().to_bytes().to_vec();
    let v = serde_json::from_slice(&b).unwrap_or(Value::Null);
    (s, b, v)
}

async fn setup() -> (TestEnv, Router) {
    let env = env_with(false).await;
    let state = vab_api::AppState::new(&env.dir);
    state.insert("test", env.db.clone()).await;
    let app = vab_api::router(state);
    env.db
        .payroll()
        .add_employee(&env.admin, &emp("NV1", date!(2026 - 01 - 05)))
        .await
        .unwrap();
    env.db
        .payroll()
        .add_employee(&env.admin, &emp("NV2", date!(2026 - 06 - 01)))
        .await
        .unwrap();
    (env, app)
}

#[tokio::test]
async fn the_api_imports_all_or_nothing_and_refuses_repeats() {
    let (env, app) = setup().await;
    let a = &env.admin;
    let tok = &env.admin_token;
    let ok = file(&[
        row(
            "NV1",
            "Thai sản",
            C::D(2026, 10, 12),
            C::D(2026, 12, 5),
            "Sinh con",
        ),
        row("NV1", "ốm đau", C::S("01/03/2026"), C::S("10/03/2026"), ""),
        row(
            "NV2",
            "không lương",
            C::D(2026, 8, 3),
            C::D(2026, 8, 8),
            "Việc riêng",
        ),
    ]);
    let (s, _, v) = call(&app, "POST", "/api/v1/import/leaves", tok, ok.clone()).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["imported"], 3);
    let all = env.db.payroll().list_leaves(a, None, None).await.unwrap();
    assert_eq!(all.len(), 3);
    let big = all.iter().find(|l| l.kind == "maternity").unwrap();
    assert_eq!((big.code.as_str(), big.note.as_str()), ("NV1", "Sinh con"));
    let oct = big.months.iter().find(|m| m.month == "2026-10").unwrap();
    assert_eq!((oct.working_days, oct.suspended), (18, true));
    let log = env.db.catalog_ops().list_audit(a, 200).await.unwrap();
    assert_eq!(log.iter().filter(|e| e.kind == "leave_added").count(), 3);

    let (s, _, v) = call(&app, "POST", "/api/v1/import/leaves", tok, ok).await;
    assert!(s.is_client_error(), "{s} {v}");
    assert!(v.to_string().contains("Dòng 2:"), "{v}");
    assert_eq!(
        env.db
            .payroll()
            .list_leaves(a, None, None)
            .await
            .unwrap()
            .len(),
        3
    );

    let bad = file(&[
        row("NV1", "sick", C::D(2026, 5, 4), C::D(2026, 5, 9), ""),
        row("NV9", "sick", C::D(2026, 5, 4), C::D(2026, 5, 9), ""),
    ]);
    let (s, _, v) = call(&app, "POST", "/api/v1/import/leaves", tok, bad).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    assert!(
        v.to_string().contains("Dòng 3:") && v.to_string().contains("NV9"),
        "{v}"
    );
    assert_eq!(
        env.db
            .payroll()
            .list_leaves(a, None, None)
            .await
            .unwrap()
            .len(),
        3
    );

    let early = file(&[row("NV2", "sick", C::D(2026, 5, 10), C::D(2026, 5, 12), "")]);
    let (s, _, v) = call(&app, "POST", "/api/v1/import/leaves", tok, early).await;
    assert!(s.is_client_error(), "{s} {v}");
    assert!(
        v.to_string().contains("Dòng 2:") && v.to_string().contains("vào làm từ"),
        "{v}"
    );
    let clash = file(&[
        row("NV1", "sick", C::D(2026, 6, 1), C::D(2026, 6, 3), ""),
        row("NV1", "unpaid", C::D(2026, 3, 8), C::D(2026, 3, 12), ""),
    ]);
    let (s, _, v) = call(&app, "POST", "/api/v1/import/leaves", tok, clash).await;
    assert!(s.is_client_error(), "{s} {v}");
    assert!(v.to_string().contains("Dòng 3:"), "{v}");
    assert_eq!(
        env.db
            .payroll()
            .list_leaves(a, None, None)
            .await
            .unwrap()
            .len(),
        3,
        "đợt 01/06 ở dòng 2 cũng không được ghi"
    );

    let (s, _, _) = call(
        &app,
        "POST",
        "/api/v1/import/leaves",
        tok,
        b"khong phai excel".to_vec(),
    )
    .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn the_template_downloads_and_rights_follow_the_payroll_function() {
    let (env, app) = setup().await;
    let (s, bytes, _) = call(
        &app,
        "GET",
        "/api/v1/import/template/leaves",
        &env.admin_token,
        vec![],
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert!(bytes.starts_with(b"PK"), "tệp mẫu là xlsx");
    env.user("xem", &["XEM"], false).await;
    let ok = file(&[row("NV1", "sick", C::D(2026, 3, 1), C::D(2026, 3, 5), "")]);
    for who in ["xem"] {
        let l = env.db.login(who, "matkhau-456").await.unwrap();
        let req = Request::builder()
            .method("POST")
            .uri("/api/v1/import/leaves")
            .header("authorization", format!("Bearer test~{}", l.token))
            .header("content-type", "application/octet-stream")
            .body(Body::from(ok.clone()))
            .unwrap();
        let r = app.clone().oneshot(req).await.unwrap();
        assert_eq!(r.status(), StatusCode::FORBIDDEN, "{who}");
    }
    assert!(
        env.db
            .payroll()
            .list_leaves(&env.admin, None, None)
            .await
            .unwrap()
            .is_empty()
    );
    let ketoan = env.user("ketoan", &["KTT"], false).await;
    assert_eq!(
        env.db
            .payroll()
            .leaves_import(&ketoan, &parse_leaves(&ok).unwrap())
            .await
            .unwrap(),
        1
    );
}
