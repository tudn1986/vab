use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use calamine::{Data, Reader, Xlsx, open_workbook_from_rs};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use std::io::Cursor;
use time::Date;
use time::macros::date;
use tower::ServiceExt;
use vab_api::{AppState, router};
use vab_catalog::Catalog;
use vab_reports::statements::{StatementResult, run_interim_short, run_interim_statement};
use vab_testkit::*;

const M: i64 = 1_000_000;

async fn on(env: &TestEnv, d: Date, debit: &str, credit: &str, amount: i64) {
    env.db
        .save_and_post(
            &env.admin,
            &voucher("PKT", d, vec![line(debit, credit, amount)]),
            None,
        )
        .await
        .expect("voucher");
}

async fn year() -> TestEnv {
    let env = env_with(false).await;
    on(&env, date!(2026 - 01 - 15), "112", "41111", 100 * M).await;
    on(&env, date!(2026 - 02 - 10), "112", "511", 30 * M).await;
    on(&env, date!(2026 - 02 - 20), "156", "112", 12 * M).await;
    on(&env, date!(2026 - 02 - 21), "632", "156", 12 * M).await;
    on(&env, date!(2026 - 04 - 12), "112", "511", 20 * M).await;
    on(&env, date!(2026 - 05 - 05), "112", "515", 2 * M).await;
    on(&env, date!(2026 - 05 - 18), "6421", "112", 5 * M).await;
    on(&env, date!(2026 - 05 - 20), "112", "711", M).await;
    on(&env, date!(2026 - 05 - 30), "156", "112", 8 * M).await;
    on(&env, date!(2026 - 05 - 31), "632", "156", 8 * M).await;
    on(&env, date!(2026 - 08 - 05), "112", "511", 40 * M).await;
    env
}

fn v(r: &StatementResult, code: &str) -> Vec<i64> {
    r.rows
        .iter()
        .find(|x| x.code == code)
        .unwrap_or_else(|| panic!("không có chỉ tiêu {code}"))
        .values
        .clone()
}

fn codes(r: &StatementResult) -> Vec<&str> {
    r.rows.iter().map(|x| x.code.as_str()).collect()
}

async fn q2(env: &TestEnv, code: &str) -> StatementResult {
    run_interim_short(
        &env.db,
        &Catalog::tt99().unwrap(),
        code,
        date!(2026 - 04 - 01),
        date!(2026 - 06 - 30),
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn b01b_keeps_the_section_lines_of_the_form_and_shows_every_line() {
    let env = year().await;
    let r = q2(&env, "B01").await;
    assert!(r.interim && r.short);
    assert!(r.name.contains("(dạng tóm lược)"), "{}", r.name);
    assert_eq!(r.columns.len(), 2);
    assert!(r.columns[0].starts_with("Cuối kỳ"));
    assert!(r.columns[1].starts_with("Đầu năm 2025-12-31"));
    assert_eq!(
        codes(&r),
        [
            "100", "110", "120", "130", "140", "150", "160", "200", "210", "220", "230", "240",
            "250", "260", "270", "280", "300", "310", "330", "400", "440"
        ]
    );
    assert!(r.rows.iter().all(|x| !x.hidden));
    assert_eq!(v(&r, "110"), vec![128 * M, 0]);
    assert_eq!(v(&r, "100"), vec![128 * M, 0]);
    assert_eq!(v(&r, "200"), vec![0, 0]);
    assert_eq!(v(&r, "280"), vec![128 * M, 0]);
    assert_eq!(v(&r, "300"), vec![0, 0]);
    assert_eq!(v(&r, "400"), vec![128 * M, 0]);
    assert_eq!(v(&r, "440"), vec![128 * M, 0]);
    assert!(r.checks.iter().all(|c| c.ok), "{:?}", r.checks);
    let name = |c: &str| r.rows.iter().find(|x| x.code == c).unwrap().name.clone();
    assert_eq!(
        name("100"),
        "A - TÀI SẢN NGẮN HẠN (100 = 110 + 120 + 130 + 140 + 150 + 160)"
    );
    assert_eq!(name("300"), "C - NỢ PHẢI TRẢ (300 = 310 + 330)");
    assert!(name("280").starts_with("TỔNG CỘNG TÀI SẢN"));
    let full = run_interim_statement(
        &env.db,
        &Catalog::tt99().unwrap(),
        "B01",
        date!(2026 - 04 - 01),
        date!(2026 - 06 - 30),
    )
    .await
    .unwrap();
    assert!(!full.short && full.interim);
    for row in &r.rows {
        assert_eq!(row.values, v(&full, &row.code), "chỉ tiêu {}", row.code);
    }
    assert!(r.rows.len() < full.rows.len());
}

#[tokio::test]
async fn b02b_has_four_lines_and_merges_finance_income_with_other_income() {
    let env = year().await;
    let r = q2(&env, "B02").await;
    assert!(r.short);
    assert_eq!(codes(&r), ["01", "31", "50", "60"]);
    assert_eq!(r.columns.len(), 4);
    assert_eq!(v(&r, "01"), vec![20 * M, 0, 50 * M, 0]);
    assert_eq!(v(&r, "31"), vec![3 * M, 0, 3 * M, 0]);
    assert_eq!(v(&r, "50"), vec![10 * M, 0, 28 * M, 0]);
    assert_eq!(v(&r, "60"), vec![10 * M, 0, 28 * M, 0]);
    let name = |c: &str| r.rows.iter().find(|x| x.code == c).unwrap().name.clone();
    assert_eq!(
        name("31"),
        "2. Doanh thu hoạt động tài chính và thu nhập khác"
    );
    let full = run_interim_statement(
        &env.db,
        &Catalog::tt99().unwrap(),
        "B02",
        date!(2026 - 04 - 01),
        date!(2026 - 06 - 30),
    )
    .await
    .unwrap();
    assert_eq!(v(&r, "50"), v(&full, "50"));
    assert_eq!(v(&r, "60"), v(&full, "60"));
    assert_eq!(v(&full, "22"), vec![2 * M, 0, 2 * M, 0]);
    assert_eq!(v(&full, "31"), vec![M, 0, M, 0]);
}

#[tokio::test]
async fn b03b_has_eight_lines_with_a_zero_reclassification_line_for_both_methods() {
    let env = year().await;
    for code in ["B03", "B03G"] {
        let r = q2(&env, code).await;
        assert!(r.short, "{code}");
        assert_eq!(
            codes(&r),
            ["20", "30", "40", "50", "60", "61", "62", "70"],
            "{code}"
        );
        assert_eq!(r.columns.len(), 2, "{code}");
        assert_eq!(v(&r, "70"), vec![128 * M, 0], "{code}");
        assert_eq!(v(&r, "60"), vec![0, 0], "{code}");
        assert_eq!(v(&r, "61"), vec![0, 0], "{code}");
        assert_eq!(v(&r, "62"), vec![0, 0], "{code}");
        assert_eq!(v(&r, "50"), vec![128 * M, 0], "{code}");
        let (a, b, c) = (v(&r, "20"), v(&r, "30"), v(&r, "40"));
        assert_eq!(a[0] + b[0] + c[0], 128 * M, "{code}");
        assert!(r.checks.iter().all(|c| c.ok), "{code}: {:?}", r.checks);
        assert!(r.rows.iter().all(|x| !x.hidden), "{code}");
        let full = run_interim_statement(
            &env.db,
            &Catalog::tt99().unwrap(),
            code,
            date!(2026 - 04 - 01),
            date!(2026 - 06 - 30),
        )
        .await
        .unwrap();
        for row in r.rows.iter().filter(|x| x.code != "62") {
            assert_eq!(
                row.values,
                v(&full, &row.code),
                "{code} chỉ tiêu {}",
                row.code
            );
        }
    }
    let direct = q2(&env, "B03").await;
    assert_eq!(v(&direct, "20"), vec![26 * M, 0]);
    assert_eq!(v(&direct, "30"), vec![2 * M, 0]);
    assert_eq!(v(&direct, "40"), vec![100 * M, 0]);
}

#[tokio::test]
async fn the_short_form_keeps_the_period_rules_of_the_full_form() {
    let env = year().await;
    let e = run_interim_short(
        &env.db,
        &Catalog::tt99().unwrap(),
        "B02",
        date!(2025 - 10 - 01),
        date!(2026 - 03 - 31),
    )
    .await
    .unwrap_err();
    assert_eq!(e.code, "invalid_input");
    assert!(
        run_interim_short(
            &env.db,
            &Catalog::tt99().unwrap(),
            "B99",
            date!(2026 - 04 - 01),
            date!(2026 - 06 - 30)
        )
        .await
        .is_err()
    );
}

struct Api {
    app: Router,
    token: String,
}

impl Api {
    async fn raw(&self, path: &str) -> (StatusCode, Vec<u8>, String) {
        let req = Request::builder()
            .method("GET")
            .uri(path)
            .header("authorization", format!("Bearer {}", self.token))
            .body(Body::empty())
            .unwrap();
        let resp = self.app.clone().oneshot(req).await.unwrap();
        let status = resp.status();
        let disp = resp
            .headers()
            .get("content-disposition")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_owned();
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        (status, bytes.to_vec(), disp)
    }

    async fn post(&self, path: &str, body: Value, token: bool) -> Value {
        let mut b = Request::builder()
            .method("POST")
            .uri(path)
            .header("content-type", "application/json");
        if token {
            b = b.header("authorization", format!("Bearer {}", self.token));
        }
        let resp = self
            .app
            .clone()
            .oneshot(b.body(Body::from(body.to_string())).unwrap())
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK, "{path}");
        serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap()
    }
}

#[tokio::test]
async fn the_api_serves_and_exports_the_short_statements() {
    let dir = temp_dir("interim-short");
    let mut api = Api {
        app: router(AppState::new(&dir)),
        token: String::new(),
    };
    api.post(
        "/api/v1/setup/data-files",
        json!({
            "code": "acme", "company_name": "Công ty ACME", "tax_code": "0101234567", "address": "Hà Nội",
            "books_start_date": "2026-01-01", "admin_username": "admin", "admin_password": "matkhau-123"
        }),
        false,
    )
    .await;
    let v = api
        .post(
            "/api/v1/auth/login",
            json!({ "data": "acme", "username": "admin", "password": "matkhau-123" }),
            false,
        )
        .await;
    api.token = v["token"].as_str().unwrap().to_owned();

    let get = |p: &'static str| {
        let api = &api;
        async move {
            let (s, b, d) = api.raw(p).await;
            (
                s,
                serde_json::from_slice::<Value>(&b).unwrap_or(Value::Null),
                d,
            )
        }
    };
    let (s, j, _) =
        get("/api/v1/reports/statements/B02?from=2026-04-01&to=2026-06-30&interim=short").await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(
        (j["interim"].clone(), j["short"].clone()),
        (json!(true), json!(true))
    );
    assert_eq!(j["rows"].as_array().unwrap().len(), 4);
    assert!(j["name"].as_str().unwrap().contains("(dạng tóm lược)"));
    let (_, j, _) =
        get("/api/v1/reports/statements/B02?from=2026-04-01&to=2026-06-30&interim=1").await;
    assert_eq!(
        (j["interim"].clone(), j["short"].clone()),
        (json!(true), json!(false))
    );
    assert!(j["rows"].as_array().unwrap().len() > 4);
    let (_, j, _) = get("/api/v1/reports/statements/B02?from=2026-04-01&to=2026-06-30").await;
    assert_eq!(
        (j["interim"].clone(), j["short"].clone()),
        (json!(false), json!(false))
    );
    let (s, j, _) =
        get("/api/v1/reports/statements/B02?from=2026-04-01&to=2026-06-30&interim=abc").await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    assert_eq!(j["code"], "invalid_input");
    let (s, _, _) =
        get("/api/v1/reports/export/B02?from=2026-04-01&to=2026-06-30&interim=abc").await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    for (kind, form, lines) in [
        ("B01", "B01b-DN", 21),
        ("B02", "B02b-DN", 4),
        ("B03", "B03b-DN", 8),
        ("B03G", "B03b-DN", 8),
    ] {
        let path =
            format!("/api/v1/reports/export/{kind}?from=2026-04-01&to=2026-06-30&interim=short");
        let (s, bytes, disp) = api.raw(&path).await;
        assert_eq!(s, StatusCode::OK, "{kind}");
        assert_eq!(
            disp,
            format!("attachment; filename=\"{kind}-giua-nien-do-tom-luoc-2026-06-30.xlsx\""),
            "{kind}"
        );
        let mut wb: Xlsx<_> = open_workbook_from_rs(Cursor::new(bytes)).unwrap();
        let name = wb.sheet_names()[0].clone();
        let range = wb.worksheet_range(&name).unwrap();
        let rows: Vec<Vec<Data>> = range.rows().map(<[Data]>::to_vec).collect();
        let text = |r: usize, c: usize| match rows[r].get(c) {
            Some(Data::String(s)) => s.clone(),
            _ => String::new(),
        };
        assert!(
            text(4, 0).starts_with(form),
            "{kind}: dòng 5: {}",
            text(4, 0)
        );
        assert!(
            text(3, 0).contains("DẠNG TÓM LƯỢC"),
            "{kind}: {}",
            text(3, 0)
        );
        let h = rows
            .iter()
            .position(|r| matches!(r.first(), Some(Data::String(s)) if s == "Mã số"))
            .unwrap();
        let data: Vec<&Vec<Data>> = rows[h + 1..]
            .iter()
            .filter(|r| !matches!(r.first(), None | Some(Data::Empty)))
            .collect();
        assert_eq!(data.len(), lines, "{kind}");
    }
}
