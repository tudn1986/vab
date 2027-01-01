use super::common::Api;
use axum::http::StatusCode;
use serde_json::json;
use time::macros::date;
use vab_app::dimensions::{DimensionValue, NewDimensionInput, UpdateDimensionInput};
use vab_domain::workflow::WorkflowAction;
use vab_domain::{DimKind, Dims};
use vab_reports::books::{BookOptions, general_journal};
use vab_reports::dimension::{UNASSIGNED, by_dimension};
use vab_testkit::*;

async fn add(env: &TestEnv, kind: DimKind, code: &str, name: &str) -> DimensionValue {
    env.db
        .dimensions()
        .add_dimension(
            &env.admin,
            &NewDimensionInput {
                kind,
                code: code.into(),
                name: name.into(),
                note: String::new(),
            },
        )
        .await
        .unwrap()
}

fn dim_line(
    debit: &str,
    credit: &str,
    amount: i64,
    dims: Dims,
) -> vab_app::input::VoucherLineInput {
    vab_app::input::VoucherLineInput {
        dims,
        ..line(debit, credit, amount)
    }
}

#[tokio::test]
async fn catalog_codes_are_unique_per_kind_and_cleaned() {
    let env = env().await;
    let a = &env.admin;
    let kt = add(&env, DimKind::Department, "KT", "  Phòng   kế toán ").await;
    assert_eq!(kt.name, "Phòng kế toán");
    assert!(kt.active);
    let dup = env
        .db
        .dimensions()
        .add_dimension(
            a,
            &NewDimensionInput {
                kind: DimKind::Department,
                code: "kt".into(),
                name: "Trùng".into(),
                note: String::new(),
            },
        )
        .await
        .unwrap_err();
    assert_eq!(dup.code, "dimension_exists");
    add(&env, DimKind::Project, "KT", "Công trình KT").await;
    for bad in ["", "a b", &"x".repeat(21)] {
        let e = env
            .db
            .dimensions()
            .add_dimension(
                a,
                &NewDimensionInput {
                    kind: DimKind::Contract,
                    code: bad.into(),
                    name: "x".into(),
                    note: String::new(),
                },
            )
            .await
            .unwrap_err();
        assert_eq!(e.code, "invalid_input", "{bad:?}");
    }
    let depts = env
        .db
        .dimensions()
        .list_dimensions(a, Some(DimKind::Department))
        .await
        .unwrap();
    assert_eq!(depts.len(), 1);
    assert_eq!(
        env.db
            .dimensions()
            .list_dimensions(a, None)
            .await
            .unwrap()
            .len(),
        2
    );
    let up = env
        .db
        .dimensions()
        .update_dimension(
            a,
            kt.id,
            &UpdateDimensionInput {
                name: "Kế toán - Tài chính".into(),
                note: "tầng 2".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(
        (up.code.as_str(), up.name.as_str()),
        ("KT", "Kế toán - Tài chính")
    );
    env.db
        .dimensions()
        .set_dimension_active(a, kt.id, false)
        .await
        .unwrap();
    assert!(
        !env.db
            .dimensions()
            .list_dimensions(a, Some(DimKind::Department))
            .await
            .unwrap()[0]
            .active
    );
}

#[tokio::test]
async fn a_viewer_may_read_the_catalog_but_not_change_it() {
    let env = env().await;
    add(&env, DimKind::Department, "KT", "Kế toán").await;
    let viewer = env.user("xem", &["XEM"], false).await;
    assert_eq!(
        env.db
            .dimensions()
            .list_dimensions(&viewer, None)
            .await
            .unwrap()
            .len(),
        1
    );
    let e = env
        .db
        .dimensions()
        .add_dimension(
            &viewer,
            &NewDimensionInput {
                kind: DimKind::Department,
                code: "NS".into(),
                name: "Nhân sự".into(),
                note: String::new(),
            },
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, "forbidden");
}

#[tokio::test]
async fn a_voucher_line_keeps_its_keys_and_bad_keys_are_refused() {
    let env = env().await;
    let kt = add(&env, DimKind::Department, "KT", "Kế toán").await;
    let ct = add(&env, DimKind::Project, "CT1", "Công trình 1").await;
    let old = add(&env, DimKind::Department, "CU", "Bộ phận cũ").await;
    env.db
        .dimensions()
        .set_dimension_active(&env.admin, old.id, false)
        .await
        .unwrap();
    let d = date!(2026 - 03 - 10);

    let keys = Dims {
        department: Some(kt.id),
        project: Some(ct.id),
        ..Dims::default()
    };
    let v = env
        .db
        .save_and_post(
            &env.admin,
            &voucher("PC", d, vec![dim_line("6428", "111", 500_000, keys)]),
            None,
        )
        .await
        .unwrap();
    let got = env.db.get_voucher(&env.admin, v.voucher.id).await.unwrap();
    assert_eq!(got.voucher.lines[0].dims, keys);

    let wrong_kind = Dims {
        department: Some(ct.id),
        ..Dims::default()
    };
    let inactive = Dims {
        department: Some(old.id),
        ..Dims::default()
    };
    let unknown = Dims {
        contract: Some(vab_domain::DimId::new()),
        ..Dims::default()
    };
    for bad in [wrong_kind, inactive, unknown] {
        let e = env
            .db
            .save_and_post(
                &env.admin,
                &voucher("PC", d, vec![dim_line("6428", "111", 1_000, bad)]),
                None,
            )
            .await
            .unwrap_err();
        assert_eq!(e.code, "invalid_dimension", "{bad:?}");
    }
}

#[tokio::test]
async fn the_report_by_dimension_ties_to_the_ledger_and_drops_a_voided_voucher() {
    let env = env().await;
    let kt = add(&env, DimKind::Department, "KT", "Kế toán").await;
    let kd = add(&env, DimKind::Department, "KD", "Kinh doanh").await;
    let d = |x: Dims| x;
    let in_kt = d(Dims {
        department: Some(kt.id),
        ..Dims::default()
    });
    let in_kd = d(Dims {
        department: Some(kd.id),
        ..Dims::default()
    });
    let (m1, m2) = (date!(2026 - 03 - 10), date!(2026 - 03 - 11));
    let post = |dt, lines| {
        let env = &env;
        async move {
            env.db
                .save_and_post(&env.admin, &voucher("PC", dt, lines), None)
                .await
                .unwrap()
        }
    };
    post(m1, vec![dim_line("6428", "111", 300_000, in_kt)]).await;
    post(
        m1,
        vec![
            dim_line("6428", "111", 200_000, in_kd),
            line("6428", "111", 50_000),
        ],
    )
    .await;
    let gone = post(m2, vec![dim_line("6428", "111", 999_000, in_kd)]).await;
    env.db
        .voucher_action(
            &env.admin,
            gone.voucher.id,
            WorkflowAction::Unpost,
            "nhầm",
            None,
        )
        .await
        .unwrap();

    let (from, to) = (date!(2026 - 03 - 01), date!(2026 - 03 - 31));
    let snap = env.db.ledger_snapshot().await.unwrap();
    let rep = by_dimension(&snap, DimKind::Department, "", from, to)
        .await
        .unwrap();
    let names: Vec<_> = rep.groups.iter().map(|g| g.name.as_str()).collect();
    assert_eq!(names, ["Kinh doanh", "Kế toán", UNASSIGNED]);
    let by = |n: &str| rep.groups.iter().find(|g| g.name == n).unwrap();
    assert_eq!(
        (by("Kế toán").debit, by("Kế toán").credit),
        (300_000, 300_000)
    );
    assert_eq!(
        (by("Kinh doanh").debit, by("Kinh doanh").credit),
        (200_000, 200_000)
    );
    assert_eq!(by(UNASSIGNED).debit, 50_000);
    let kt_rows: Vec<_> = by("Kế toán")
        .rows
        .iter()
        .map(|r| (r.account_code.as_str(), r.debit, r.credit))
        .collect();
    assert_eq!(kt_rows, [("111", 0, 300_000), ("6428", 300_000, 0)]);

    let tb = general_journal(&snap, from, to, BookOptions::default())
        .await
        .unwrap();
    assert_eq!(rep.total_debit, tb.total_debit);
    assert_eq!(rep.total_credit, tb.total_credit);

    let only = by_dimension(&snap, DimKind::Department, "642", from, to)
        .await
        .unwrap();
    assert_eq!(only.total_debit, 550_000);
    assert_eq!(only.total_credit, 0);
    let none = by_dimension(&snap, DimKind::Contract, "", from, to)
        .await
        .unwrap();
    assert_eq!(none.groups.len(), 1);
    assert_eq!(none.groups[0].name, UNASSIGNED);
}

#[tokio::test]
async fn the_api_serves_the_catalog_the_report_and_the_excel_file() {
    let api = Api::setup("dimensions").await;
    let dept = api
        .ok(
            "POST",
            "/api/v1/dimensions",
            Some(json!({ "kind": "department", "code": "KT", "name": "Kế toán" })),
        )
        .await;
    let id = dept["id"].as_str().unwrap().to_owned();
    let (s, v) = api
        .json(
            "POST",
            "/api/v1/dimensions",
            Some(json!({ "kind": "department", "code": "kt", "name": "Trùng" })),
        )
        .await;
    assert_eq!(s, StatusCode::CONFLICT, "{v}");
    assert_eq!(v["code"], "dimension_exists");
    let list = api
        .ok("GET", "/api/v1/dimensions?kind=department", None)
        .await;
    assert_eq!(list.as_array().unwrap().len(), 1);
    let (s, v) = api.json("GET", "/api/v1/dimensions?kind=bogus", None).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    api.ok(
        "PUT",
        &format!("/api/v1/dimensions/{id}"),
        Some(json!({ "name": "Kế toán – Tài chính", "note": "" })),
    )
    .await;

    let (s, v) = api
        .json(
            "POST",
            "/api/v1/vouchers",
            Some(json!({
                "voucher_type": "PC", "voucher_date": "2026-03-10", "posting_date": "2026-03-10", "memo": "Chi",
                "lines": [{ "debit_code": "6428", "credit_code": "111", "amount": 123000, "dims": { "department": id } }]
            })),
        )
        .await;
    assert!(s.is_success(), "{s} {v}");
    let vid = v["voucher"]["id"].as_str().unwrap();
    assert_eq!(v["voucher"]["lines"][0]["dims"]["department"], id);
    api.ok(
        "POST",
        &format!("/api/v1/vouchers/{vid}/actions/self_post"),
        None,
    )
    .await;
    let rep = api
        .ok(
            "GET",
            "/api/v1/reports/by-dimension?kind=department&from=2026-03-01&to=2026-03-31",
            None,
        )
        .await;
    assert_eq!(rep["groups"][0]["code"], "KT");
    assert_eq!(rep["total_debit"], 123_000);
    let (s, body, _) = api
        .bytes(
            "GET",
            "/api/v1/reports/export/by-dimension?kind=department&from=2026-03-01&to=2026-03-31",
            None,
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(&body[..2], b"PK");
    let (s, _) = api
        .json(
            "GET",
            "/api/v1/reports/by-dimension?from=2026-03-01&to=2026-03-31",
            None,
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
}
