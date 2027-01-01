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
use vab_reports::statements::{StatementResult, run_interim_statement, run_statement};
use vab_store_sqlite::create_data;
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
    on(&env, date!(2026 - 02 - 20), "632", "112", 12 * M).await;
    on(&env, date!(2026 - 04 - 12), "112", "511", 20 * M).await;
    on(&env, date!(2026 - 05 - 18), "6421", "112", 5 * M).await;
    on(&env, date!(2026 - 05 - 30), "632", "112", 8 * M).await;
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

#[tokio::test]
async fn b02_shows_the_quarter_and_the_year_to_date_for_this_year_and_the_last() {
    let env = year().await;
    let cat = Catalog::tt99().unwrap();
    let q2 = run_interim_statement(
        &env.db,
        &cat,
        "B02",
        date!(2026 - 04 - 01),
        date!(2026 - 06 - 30),
    )
    .await
    .unwrap();
    assert!(q2.interim);
    assert!(q2.name.contains("giữa niên độ"), "{}", q2.name);
    assert_eq!(q2.columns.len(), 4);
    assert!(q2.columns[0].starts_with("Quý này năm nay"));
    assert!(q2.columns[1].starts_with("Quý này năm trước"));
    assert!(q2.columns[2].starts_with("Lũy kế năm nay"));
    assert!(q2.columns[3].starts_with("Lũy kế năm trước"));
    assert_eq!(v(&q2, "01"), vec![20 * M, 0, 50 * M, 0]);
    assert_eq!(v(&q2, "11"), vec![8 * M, 0, 20 * M, 0]);
    assert_eq!(v(&q2, "20"), vec![12 * M, 0, 30 * M, 0]);
    assert_eq!(v(&q2, "26"), vec![5 * M, 0, 5 * M, 0]);
    assert_eq!(v(&q2, "30"), vec![7 * M, 0, 25 * M, 0]);
    assert_eq!(v(&q2, "60"), vec![7 * M, 0, 25 * M, 0]);
    assert_eq!(q2.from, "2026-04-01");

    let q3 = run_interim_statement(
        &env.db,
        &cat,
        "B02",
        date!(2026 - 07 - 01),
        date!(2026 - 09 - 30),
    )
    .await
    .unwrap();
    assert_eq!(v(&q3, "01"), vec![40 * M, 0, 90 * M, 0]);
    assert_eq!(v(&q3, "30"), vec![40 * M, 0, 65 * M, 0]);

    let year = run_statement(
        &env.db,
        &cat,
        "B02",
        date!(2026 - 01 - 01),
        date!(2026 - 12 - 31),
    )
    .await
    .unwrap();
    assert!(!year.interim);
    assert_eq!(year.columns.len(), 2);
    assert_eq!(v(&year, "01"), vec![90 * M, 0]);
}

#[tokio::test]
async fn b01_compares_the_end_of_the_quarter_with_the_start_of_the_year() {
    let env = year().await;
    let cat = Catalog::tt99().unwrap();
    let q2 = run_interim_statement(
        &env.db,
        &cat,
        "B01",
        date!(2026 - 04 - 01),
        date!(2026 - 06 - 30),
    )
    .await
    .unwrap();
    assert_eq!(q2.columns.len(), 2);
    assert!(q2.columns[0].starts_with("Cuối kỳ"));
    assert!(
        q2.columns[1].starts_with("Đầu năm 2025-12-31"),
        "{}",
        q2.columns[1]
    );
    assert_eq!(v(&q2, "111"), vec![125 * M, 0]);
    assert_eq!(v(&q2, "280"), vec![125 * M, 0]);
    assert_eq!(v(&q2, "440"), vec![125 * M, 0]);
    assert!(q2.checks.iter().all(|c| c.ok));
    let plain = run_statement(
        &env.db,
        &cat,
        "B01",
        date!(2026 - 04 - 01),
        date!(2026 - 06 - 30),
    )
    .await
    .unwrap();
    assert_eq!(v(&plain, "111"), vec![125 * M, 0]);
}

#[tokio::test]
async fn b03_is_cumulative_from_the_start_of_the_year() {
    let env = year().await;
    let cat = Catalog::tt99().unwrap();
    for code in ["B03", "B03G"] {
        let q2 = run_interim_statement(
            &env.db,
            &cat,
            code,
            date!(2026 - 04 - 01),
            date!(2026 - 06 - 30),
        )
        .await
        .unwrap();
        assert_eq!(q2.columns.len(), 2, "{code}");
        assert!(q2.columns[0].starts_with("Lũy kế năm nay"), "{code}");
        assert!(q2.columns[1].starts_with("Lũy kế năm trước"), "{code}");
        assert_eq!(q2.from, "2026-01-01", "{code}");
        assert_eq!(v(&q2, "70"), vec![125 * M, 0], "{code}");
        assert_eq!(v(&q2, "60"), vec![0, 0], "{code}");
    }
    let direct = run_interim_statement(
        &env.db,
        &cat,
        "B03",
        date!(2026 - 04 - 01),
        date!(2026 - 06 - 30),
    )
    .await
    .unwrap();
    assert_eq!(v(&direct, "01"), vec![50 * M, 0]);
}

#[tokio::test]
async fn the_quarter_must_lie_inside_the_fiscal_year_of_its_end() {
    let env = year().await;
    let cat = Catalog::tt99().unwrap();
    let e = run_interim_statement(
        &env.db,
        &cat,
        "B02",
        date!(2025 - 12 - 01),
        date!(2026 - 03 - 31),
    )
    .await
    .unwrap_err();
    assert_eq!(e.code, "invalid_input");
    assert!(e.message_vi.contains("2026-01-01"), "{}", e.message_vi);
    assert!(
        run_interim_statement(
            &env.db,
            &cat,
            "B02",
            date!(2026 - 07 - 01),
            date!(2026 - 06 - 30)
        )
        .await
        .is_err()
    );
    assert!(
        run_interim_statement(
            &env.db,
            &cat,
            "B99",
            date!(2026 - 01 - 01),
            date!(2026 - 03 - 31)
        )
        .await
        .is_err()
    );
    let all = run_interim_statement(
        &env.db,
        &cat,
        "B02",
        date!(2026 - 01 - 01),
        date!(2026 - 12 - 31),
    )
    .await
    .unwrap();
    assert_eq!(v(&all, "01"), vec![90 * M, 0, 90 * M, 0]);
}

async fn two_years() -> TestEnv {
    let dir = temp_dir("interim2");
    let mut input = create_input("test", false);
    input.books_start_date = date!(2025 - 01 - 01);
    let db = create_data(&dir, &input).await.expect("create data");
    let login = db.login("admin", "matkhau-123").await.expect("login");
    let admin = db.authenticate(&login.token).await.expect("auth").actor;
    let env = TestEnv {
        dir,
        db,
        admin,
        admin_token: login.token,
    };
    on(&env, date!(2025 - 01 - 10), "112", "41111", 100 * M).await;
    on(&env, date!(2025 - 02 - 12), "112", "511", 10 * M).await;
    on(&env, date!(2025 - 05 - 14), "112", "511", 15 * M).await;
    on(&env, date!(2025 - 05 - 20), "632", "112", 6 * M).await;
    let a = &env.admin;
    env.db
        .closing_ops()
        .closing_post(a, date!(2025 - 01 - 01), date!(2025 - 12 - 31))
        .await
        .unwrap();
    for p in env.db.catalog_ops().list_periods(a).await.unwrap() {
        env.db.catalog_ops().lock_period(a, p.id).await.unwrap();
    }
    let first = env.db.closing_ops().list_years(a).await.unwrap()[0].id;
    env.db.closing_ops().close_year(a, first).await.unwrap();
    on(&env, date!(2026 - 03 - 05), "112", "511", 12 * M).await;
    on(&env, date!(2026 - 05 - 14), "112", "511", 25 * M).await;
    on(&env, date!(2026 - 05 - 20), "632", "112", 9 * M).await;
    env
}

#[tokio::test]
async fn the_columns_of_last_year_hold_the_same_quarter_and_the_same_year_to_date() {
    let env = two_years().await;
    let cat = Catalog::tt99().unwrap();
    let q2 = run_interim_statement(
        &env.db,
        &cat,
        "B02",
        date!(2026 - 04 - 01),
        date!(2026 - 06 - 30),
    )
    .await
    .unwrap();
    assert_eq!(v(&q2, "01"), vec![25 * M, 15 * M, 37 * M, 25 * M]);
    assert_eq!(v(&q2, "11"), vec![9 * M, 6 * M, 9 * M, 6 * M]);
    assert_eq!(v(&q2, "20"), vec![16 * M, 9 * M, 28 * M, 19 * M]);
    assert!(
        q2.columns[1].contains("2025-04-01..2025-06-30"),
        "{}",
        q2.columns[1]
    );
    assert!(
        q2.columns[3].contains("2025-01-01..2025-06-30"),
        "{}",
        q2.columns[3]
    );

    let b01 = run_interim_statement(
        &env.db,
        &cat,
        "B01",
        date!(2026 - 04 - 01),
        date!(2026 - 06 - 30),
    )
    .await
    .unwrap();
    assert_eq!(v(&b01, "111"), vec![147 * M, 119 * M]);
    assert!(b01.checks.iter().all(|c| c.ok));
    let b03 = run_interim_statement(
        &env.db,
        &cat,
        "B03",
        date!(2026 - 04 - 01),
        date!(2026 - 06 - 30),
    )
    .await
    .unwrap();
    assert_eq!(v(&b03, "01"), vec![37 * M, 25 * M]);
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
async fn the_api_serves_and_exports_the_interim_statements() {
    let dir = temp_dir("interim");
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

    let (s, b, _) = api
        .raw("/api/v1/reports/statements/B02?from=2026-04-01&to=2026-06-30&interim=1")
        .await;
    assert_eq!(s, StatusCode::OK);
    let j: Value = serde_json::from_slice(&b).unwrap();
    assert_eq!(j["interim"], true);
    assert_eq!(j["columns"].as_array().unwrap().len(), 4);
    let (_, b, _) = api
        .raw("/api/v1/reports/statements/B02?from=2026-04-01&to=2026-06-30")
        .await;
    let j: Value = serde_json::from_slice(&b).unwrap();
    assert_eq!(j["interim"], false);
    assert_eq!(j["columns"].as_array().unwrap().len(), 2);
    let (s, _, _) = api
        .raw("/api/v1/reports/statements/B02?from=2025-10-01&to=2026-03-31&interim=1")
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    let (s, bytes, disp) = api
        .raw("/api/v1/reports/export/B02?from=2026-04-01&to=2026-06-30&interim=1")
        .await;
    assert_eq!(s, StatusCode::OK);
    assert!(disp.contains("B02-giua-nien-do-"), "{disp}");
    let mut wb: Xlsx<_> = open_workbook_from_rs(Cursor::new(bytes)).unwrap();
    let name = wb.sheet_names()[0].clone();
    let range = wb.worksheet_range(&name).unwrap();
    let rows: Vec<Vec<Data>> = range.rows().map(<[Data]>::to_vec).collect();
    let text = |r: usize, c: usize| match rows[r].get(c) {
        Some(Data::String(s)) => s.clone(),
        _ => String::new(),
    };
    assert!(text(4, 0).starts_with("B02a-DN"), "dòng 5: {}", text(4, 0));
    assert!(text(3, 0).contains("GIỮA NIÊN ĐỘ"), "{}", text(3, 0));
    let header = rows
        .iter()
        .find(|r| matches!(r.first(), Some(Data::String(s)) if s == "Mã số"))
        .unwrap();
    assert_eq!(header.len(), 6, "mã số, chỉ tiêu và bốn cột số");
    let (s, bytes, disp) = api
        .raw("/api/v1/reports/export/B01?from=2026-04-01&to=2026-06-30")
        .await;
    assert_eq!(s, StatusCode::OK);
    assert!(disp.contains("B01-2026-06-30"), "{disp}");
    assert!(!bytes.is_empty());
}
