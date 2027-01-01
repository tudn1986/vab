mod cong_thuc;

use super::common::Api;
use axum::http::StatusCode;
use std::collections::BTreeMap;
use time::macros::date;
use vab_app::cit::CitReturnInputs;
use vab_app::review::ReviewSignInput;
use vab_catalog::Catalog;
use vab_catalog::mau_chuan::{Dong, Phan, TO_KHAI, ma_bam, mau};
use vab_reports::ledger_sets::expense_book;
use vab_reports::management::previous_range;
use vab_reports::notes::{self, shift_back};
use vab_reports::review::{GTGT01, TAX_PL031A, catalog, text};
use vab_reports::statements::run_statement;
use vab_store_sqlite::create_data;
use vab_testkit::*;

#[tokio::test]
async fn api_001_a_far_date_is_a_400_on_the_four_reports() {
    let api = Api::setup("pgv11-far").await;
    for path in [
        "/api/v1/reports/dashboard?as_of=9999-12-31&months=12",
        "/api/v1/reports/notes-b09a?from=0001-01-01&to=9999-12-31",
        "/api/v1/reports/management/compare?from=0001-01-01&to=9999-12-31",
        "/api/v1/payroll/pit-return?from=0001-01-01&to=9999-12-31&year=9999&month=9999-12",
    ] {
        let (s, v) = api.json("GET", path, None).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{path}: {v}");
        assert_eq!(v["code"], "invalid_input", "{path}: {v}");
    }
}

#[tokio::test]
async fn api_001_huge_opening_costs_are_refused_not_a_crash() {
    let api = Api::setup("pgv11-wip").await;
    let line = serde_json::json!({ "kind": "cost_object", "code": "x", "name": "x", "account": "154",
        "material": i64::MAX, "labor": i64::MAX, "machine": 1, "overhead": 1 });
    let body = serde_json::json!({ "lines": [line] });
    let (s, v) = api.call("PUT", "/api/v1/opening/wip", Some(body)).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
}

#[tokio::test]
async fn api_001_management_reports_name_the_accepted_years() {
    let api = Api::setup("pgv11-years").await;
    for path in [
        "/api/v1/reports/dashboard?as_of=2101-01-01&months=1",
        "/api/v1/reports/management/pnl?from=1899-12-01&to=1899-12-31",
        "/api/v1/reports/management/two-way?from=2026-01-01&to=2101-01-01",
        "/api/v1/reports/management/cross?from=2026-01-01&to=2101-01-01",
        "/api/v1/reports/management/compare?from=2026-01-01&to=2101-01-01&mode=year",
    ] {
        let (s, v) = api.json("GET", path, None).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{path}: {v}");
        assert!(
            v.to_string().contains("01/01/1900 đến 31/12/2100"),
            "{path}: {v}"
        );
    }
    for path in [
        "/api/v1/reports/dashboard?as_of=2100-12-31&months=24",
        "/api/v1/reports/dashboard?as_of=1900-01-01&months=24",
        "/api/v1/reports/management/pnl?from=2100-12-01&to=2100-12-31",
        "/api/v1/reports/management/compare?from=1900-01-01&to=2100-12-31",
    ] {
        let (s, v) = api.json("GET", path, None).await;
        assert_eq!(s, StatusCode::OK, "{path}: {v}");
    }
}

async fn leap_year_books() -> TestEnv {
    let dir = temp_dir("pgv11-leap");
    let mut input = create_input("test", false);
    input.books_start_date = date!(2028 - 01 - 01);
    let db = create_data(&dir, &input).await.unwrap();
    let login = db.login("admin", "matkhau-123").await.unwrap();
    let admin = db.authenticate(&login.token).await.unwrap().actor;
    for (d, n) in [
        (date!(2028 - 02 - 28), 300_000),
        (date!(2028 - 02 - 29), 5_000_000),
    ] {
        db.save_and_post(
            &admin,
            &voucher("PKT", d, vec![line("111", "511", n)]),
            None,
        )
        .await
        .unwrap();
    }
    TestEnv {
        dir,
        db,
        admin,
        admin_token: login.token,
    }
}

#[tokio::test]
async fn rep_019_february_is_compared_with_the_whole_leap_february() {
    let env = leap_year_books().await;
    let cat = Catalog::tt99().unwrap();
    let (from, to) = (date!(2029 - 02 - 01), date!(2029 - 02 - 28));
    let b02 = run_statement(&env.db, &cat, "B02", from, to).await.unwrap();
    let row = b02.rows.iter().find(|r| r.code == "01").unwrap();
    assert_eq!(row.values, [0, 5_300_000], "{:?}", b02.columns);
    let b09 = notes::build(&env.db, from, to).await.unwrap();
    assert_eq!(b09.cell("N14", "Doanh thu thuần", 1), Some(5_300_000));
}

#[tokio::test]
async fn rep_019_only_the_end_of_the_period_moves_to_the_29th() {
    assert_eq!(shift_back(date!(2029 - 02 - 28)), date!(2028 - 02 - 29));
    assert_eq!(shift_back(date!(2028 - 02 - 29)), date!(2027 - 02 - 28));
    assert_eq!(shift_back(date!(2028 - 02 - 28)), date!(2027 - 02 - 28));
    assert_eq!(shift_back(date!(2029 - 02 - 27)), date!(2028 - 02 - 27));
    assert_eq!(
        previous_range("year", date!(2029 - 02 - 01), date!(2029 - 02 - 28)).unwrap(),
        (date!(2028 - 02 - 01), date!(2028 - 02 - 29))
    );
    assert_eq!(
        previous_range("year", date!(2029 - 02 - 28), date!(2029 - 03 - 31)).unwrap(),
        (date!(2028 - 02 - 28), date!(2028 - 03 - 31))
    );
    let env = leap_year_books().await;
    let b09 = notes::build(&env.db, date!(2029 - 02 - 28), date!(2029 - 02 - 28))
        .await
        .unwrap();
    assert_eq!(b09.cell("N14", "Doanh thu thuần", 1), Some(5_300_000));
}

#[tokio::test]
async fn rep_011_costs_moved_to_154_are_counted_once() {
    let env = env().await;
    for (d, c, n) in [
        ("621", "111", 100_000),
        ("6271", "111", 7_000),
        ("6272", "111", 2_000),
        ("6231", "111", 5_000),
        ("6421", "111", 1_000),
        ("154", "621", 100_000),
        ("154", "6271", 7_000),
        ("154", "6272", 2_000),
        ("154", "6231", 5_000),
        ("154", "111", 30_000),
        ("155", "154", 80_000),
    ] {
        env.db
            .save_and_post(
                &env.admin,
                &voucher("PKT", date!(2026 - 01 - 10), vec![line(d, c, n)]),
                None,
            )
            .await
            .unwrap();
    }
    for (accounts, total, of_154) in [
        (vec![], 145_000, 35_000),
        (vec!["621", "622", "623", "627", "154"], 144_000, 30_000),
        (vec!["154"], 144_000, 144_000),
        (vec!["6271", "154"], 144_000, 137_000),
    ] {
        let list: Vec<String> = accounts.iter().map(|s| (*s).to_owned()).collect();
        let b = expense_book(&env.db, &list, date!(2026 - 01 - 01), date!(2026 - 01 - 31))
            .await
            .unwrap();
        let amount = |label: &str| {
            b.summary
                .iter()
                .find(|x| x.label.starts_with(label))
                .map(|x| x.amount)
        };
        assert_eq!(amount("Cộng chi phí"), Some(total), "{accounts:?}");
        assert_eq!(
            amount("Chi phí phát sinh TK 154"),
            Some(of_154),
            "{accounts:?}"
        );
    }
}

fn sign(version: &str) -> ReviewSignInput {
    ReviewSignInput {
        version: version.into(),
        note: "đã đối chiếu".into(),
    }
}

#[test]
fn gov_001_no_status_line_says_draft_or_approved() {
    let mut all = vec![text(TAX_PL031A).to_owned(), text("mã lạ").to_owned()];
    for code in vab_catalog::PACKAGE_CODES {
        let pack = vab_catalog::Catalog::by_code(code).expect("gói quy tắc");
        all.extend(catalog(&pack).into_iter().map(|d| d.text));
    }
    for t in &all {
        let low = t.to_lowercase();
        for bad in ["draft", "đã duyệt", "phải duyệt", "ký duyệt"] {
            assert!(!low.contains(bad), "còn chữ \"{bad}\": {t}");
        }
    }
}

#[test]
fn gov_001_the_package_line_states_date_and_matched_codes() {
    let c = vab_catalog::Catalog::tt99().expect("gói TT 99");
    let t = &c.review_status;
    assert!(
        t.starts_with("Quy tắc TT 99, đối chiếu ngày ") && t.contains("126/126 mã"),
        "{t}"
    );
    assert!(t.contains("Chưa đối chiếu với văn bản gốc"), "{t}");
}

#[tokio::test]
async fn gov_001_an_old_signature_survives_the_new_status_line() {
    let env = env().await;
    let (db, a) = (&env.db, &env.admin);
    let new = catalog(&vab_catalog::Catalog::tt99().expect("gói TT 99"));
    let mut old = new.clone();
    old.iter_mut().find(|d| d.code == GTGT01).unwrap().text =
        vab_reports::gtgt01::REVIEW.to_owned();
    let list = db.review().list_review_items(a, &old).await.unwrap();
    let v = &list.iter().find(|i| i.code == GTGT01).unwrap().version;
    db.review()
        .sign_review_item(a, GTGT01, &sign(v))
        .await
        .unwrap();

    let line = db
        .review()
        .review_text(a, GTGT01, text(GTGT01))
        .await
        .unwrap();
    assert!(line.starts_with("Đã được admin rà soát và ký"), "{line}");
    assert!(
        line.contains("Mẫu 01/GTGT") && !line.contains("DRAFT"),
        "{line}"
    );
    let list = db.review().list_review_items(a, &new).await.unwrap();
    let g = list.iter().find(|i| i.code == GTGT01).unwrap();
    assert_eq!(g.status, "signed");

    let mut edited = new.clone();
    edited
        .iter_mut()
        .find(|d| d.code == GTGT01)
        .unwrap()
        .text
        .push_str(" Thêm một giả định mới.");
    let list = db.review().list_review_items(a, &edited).await.unwrap();
    let g = list.iter().find(|i| i.code == GTGT01).unwrap();
    assert_eq!(g.status, "changed");
}

#[tokio::test]
async fn gov_001_every_statement_is_shown_and_exported_at_any_level() {
    let api = Api::setup("pgv11-gov001").await;
    let range = "from=2026-01-01&to=2026-03-31";
    for s in ["B01", "B02", "B03"] {
        let v = api
            .ok(
                "GET",
                &format!("/api/v1/reports/statements/{s}?{range}"),
                None,
            )
            .await;
        let line = v["review_status"].as_str().unwrap();
        assert!(line.starts_with("Quy tắc TT 99, đối chiếu ngày "), "{line}");
        let (st, _) = api
            .json("GET", &format!("/api/v1/reports/export/{s}?{range}"), None)
            .await;
        assert_eq!(st, StatusCode::OK, "{s}");
    }
    let (st, _) = api
        .json(
            "GET",
            &format!("/api/v1/reports/export/gtgt01?{range}"),
            None,
        )
        .await;
    assert_eq!(st, StatusCode::OK);
}

fn check_return(form: &str, tep: &str, rows: &[Dong]) {
    let m = mau(TO_KHAI, form).expect("bảng mẫu chuẩn");
    let known = |ma: &str, phan: Phan| {
        m.ngoai_le
            .iter()
            .chain(&m.lech_da_biet)
            .any(|g| g.phan == phan && g.ma.iter().any(|x| x == ma))
    };
    let new: Vec<String> = m
        .so_voi(rows)
        .iter()
        .filter(|l| !known(&l.ma, l.phan))
        .map(ToString::to_string)
        .collect();
    assert!(new.is_empty(), "{form}:\n{}", new.join("\n"));
    let now = ma_bam(rows);
    if m.ma_bam.is_empty() {
        eprintln!("{tep}.json: \"ma_bam\": \"{now}\",");
    } else {
        assert_eq!(m.ma_bam, now, "{tep}.json: nội dung tờ khai đã đổi");
    }
}

#[tokio::test]
async fn gov_001_the_vat_return_matches_the_standard_form() {
    let env = env().await;
    let f = vab_reports::gtgt01::build(
        &env.db,
        date!(2026 - 07 - 01),
        date!(2026 - 07 - 31),
        &BTreeMap::new(),
    )
    .await
    .unwrap();
    let mut rows = Vec::new();
    for r in &f.rows {
        for c in [&r.value, &r.tax].into_iter().flatten() {
            if c.code.is_empty() {
                continue;
            }
            let own = format!("[{}]", c.code);
            let cong = r
                .formula
                .split(';')
                .find_map(|p| p.trim().strip_prefix(own.as_str()))
                .map_or("", |p| p.trim().trim_start_matches('='));
            rows.push(Dong::moi(&c.code, &r.label, cong));
        }
    }
    check_return("01/GTGT", "tt89-01-gtgt", &rows);
}

#[test]
fn gov_001_the_cit_return_matches_the_standard_form() {
    let inp = CitReturnInputs {
        year: 2026,
        profit: 0,
        rate_bp: 2000,
        adjustments: Vec::new(),
        losses: Vec::new(),
        year_run: None,
        provisional_recorded: 0,
    };
    let f = vab_reports::tndn03::build(&inp, &BTreeMap::new());
    let rows: Vec<Dong> = f
        .rows
        .iter()
        .filter_map(|r| r.cell.as_ref().map(|c| (r, c)))
        .map(|(r, c)| {
            let cong = r.formula.split_once('=').map_or("", |(_, p)| p);
            Dong::moi(&c.code, &r.label, cong)
        })
        .collect();
    check_return("03/TNDN", "tt89-03-tndn", &rows);
}
