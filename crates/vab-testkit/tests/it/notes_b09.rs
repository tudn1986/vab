use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use std::io::Read;
use time::macros::date;
use tower::ServiceExt;
use vab_api::{AppState, router};
use vab_app::input::OpeningLineInput;
use vab_reports::export::{self, Header};
use vab_reports::notes::{self, Acc, NotesForm, ObjBal, Snap, build_form, shift_back};
use vab_testkit::*;

const M: i64 = 1_000_000;
const K: i64 = 1_000;

async fn post_with(
    env: &TestEnv,
    d: time::Date,
    debit: &str,
    credit: &str,
    amount: i64,
    debit_object: Option<vab_domain::ObjectId>,
    credit_object: Option<vab_domain::ObjectId>,
) {
    let mut l = line(debit, credit, amount);
    l.debit_object = debit_object;
    l.credit_object = credit_object;
    env.db
        .save_and_post(&env.admin, &voucher("PKT", d, vec![l]), None)
        .await
        .expect("voucher");
}

async fn post(env: &TestEnv, d: time::Date, debit: &str, credit: &str, amount: i64) {
    post_with(env, d, debit, credit, amount, None, None).await;
}

async fn books() -> TestEnv {
    let env = env().await;
    let op = |account, side: &str, amount, object_id| OpeningLineInput {
        account,
        side: side.into(),
        amount,
        object_id,
        currency: None,
        original: None,
        rate: None,
    };
    let (kh1, kh2, ncc1, ncc2) = (
        env.object("KH1", "customer").await,
        env.object("KH2", "customer").await,
        env.object("NCC1", "supplier").await,
        env.object("NCC2", "supplier").await,
    );
    let nv1 = env.object("NV1", "employee").await;
    let mut lines = Vec::new();
    for (code, side, amount, obj) in [
        ("111", "debit", 5 * M, None),
        ("112", "debit", 20 * M, None),
        ("131", "debit", 4 * M, Some(kh1)),
        ("152", "debit", 8 * M, None),
        ("211", "debit", 30 * M, None),
        ("2141", "credit", 6 * M, None),
        ("331", "credit", 3 * M, Some(ncc1)),
        ("3411", "credit", 10 * M, None),
        ("41111", "credit", 40 * M, None),
        ("4211", "credit", 8 * M, None),
    ] {
        lines.push(op(env.account(code).await, side, amount, obj));
    }
    env.db
        .closing_ops()
        .set_opening(&env.admin, &lines)
        .await
        .unwrap();

    post(&env, date!(2026 - 02 - 01), "112", "511", 50 * M).await;
    post_with(
        &env,
        date!(2026 - 02 - 02),
        "131",
        "511",
        12 * M,
        Some(kh2),
        None,
    )
    .await;
    post_with(
        &env,
        date!(2026 - 02 - 05),
        "112",
        "131",
        6 * M,
        None,
        Some(kh1),
    )
    .await;
    post_with(
        &env,
        date!(2026 - 02 - 08),
        "152",
        "331",
        5 * M,
        None,
        Some(ncc1),
    )
    .await;
    post_with(
        &env,
        date!(2026 - 02 - 10),
        "331",
        "112",
        1_500 * K,
        Some(ncc2),
        None,
    )
    .await;
    post(&env, date!(2026 - 03 - 01), "632", "152", 4 * M).await;
    post(&env, date!(2026 - 03 - 05), "6421", "112", 2 * M).await;
    post(&env, date!(2026 - 03 - 05), "6411", "111", 500 * K).await;
    post(&env, date!(2026 - 03 - 10), "211", "112", 10 * M).await;
    post(&env, date!(2026 - 03 - 31), "6421", "2141", M).await;
    post(&env, date!(2026 - 04 - 01), "3411", "112", 2 * M).await;
    post(&env, date!(2026 - 04 - 02), "112", "3411", 5 * M).await;
    post(&env, date!(2026 - 04 - 10), "112", "515", 300 * K).await;
    post(&env, date!(2026 - 04 - 10), "6358", "112", 400 * K).await;
    post(&env, date!(2026 - 04 - 15), "811", "111", 100 * K).await;
    post(&env, date!(2026 - 04 - 15), "111", "711", 250 * K).await;
    post(&env, date!(2026 - 04 - 20), "82111", "3334", 600 * K).await;
    post(&env, date!(2026 - 04 - 20), "3334", "112", 200 * K).await;
    post_with(
        &env,
        date!(2026 - 04 - 25),
        "6421",
        "334",
        2 * M,
        None,
        Some(nv1),
    )
    .await;
    post(&env, date!(2026 - 04 - 26), "6421", "3383", 400 * K).await;
    post(&env, date!(2026 - 05 - 01), "112", "41111", 10 * M).await;
    post(&env, date!(2026 - 05 - 10), "521", "112", 2 * M).await;
    env
}

async fn form(env: &TestEnv, from: time::Date, to: time::Date) -> NotesForm {
    notes::build(&env.db, from, to).await.expect("notes")
}

fn c(f: &NotesForm, table: &str, row: &str) -> Vec<Option<i64>> {
    let t = f
        .tables
        .iter()
        .find(|t| t.id == table)
        .unwrap_or_else(|| panic!("thiếu bảng {table}"));
    t.rows
        .iter()
        .find(|r| r.label == row || r.account == row)
        .unwrap_or_else(|| panic!("bảng {table} thiếu dòng {row}"))
        .cells
        .clone()
}

fn some(v: &[i64]) -> Vec<Option<i64>> {
    v.iter().copied().map(Some).collect()
}

#[tokio::test]
async fn the_year_tables_follow_the_ledger() {
    let env = books().await;
    let f = form(&env, date!(2026 - 01 - 01), date!(2026 - 12 - 31)).await;

    assert_eq!(c(&f, "N01", "111"), some(&[4_650 * K, 5 * M]));
    assert_eq!(c(&f, "N01", "112"), some(&[73_200 * K, 20 * M]));
    assert_eq!(c(&f, "N01", "Cộng"), some(&[77_850 * K, 25 * M]));

    assert_eq!(c(&f, "N05", "152"), some(&[9 * M, 8 * M]));
    assert_eq!(
        c(&f, "N05", "Cộng giá trị hàng tồn kho"),
        some(&[9 * M, 8 * M])
    );

    assert_eq!(c(&f, "N03", "KH2 — Đối tượng KH2"), some(&[12 * M, 0]));
    assert_eq!(c(&f, "N03", "KH1 — Đối tượng KH1"), some(&[0, 4 * M]));
    assert_eq!(
        c(&f, "N03", "Cộng phải thu của khách hàng"),
        some(&[12 * M, 4 * M])
    );
    assert_eq!(
        c(&f, "N03", "Người mua trả tiền trước (số dư Có của 131)"),
        some(&[2 * M, 0])
    );

    assert_eq!(c(&f, "N10", "NCC1 — Đối tượng NCC1"), some(&[8 * M, 3 * M]));
    assert_eq!(
        c(&f, "N10", "Cộng phải trả người bán"),
        some(&[8 * M, 3 * M])
    );
    assert_eq!(
        c(&f, "N10", "Trả trước cho người bán (số dư Nợ của 331)"),
        some(&[1_500 * K, 0])
    );

    assert_eq!(c(&f, "N06", "211"), some(&[30 * M, 10 * M, 0, 40 * M]));
    assert_eq!(c(&f, "N06", "2141"), some(&[6 * M, M, 0, 7 * M]));
    assert_eq!(
        c(&f, "N06", "Giá trị còn lại"),
        vec![Some(24 * M), None, None, Some(33 * M)]
    );

    assert_eq!(c(&f, "N09", "3411"), some(&[10 * M, 5 * M, 2 * M, 13 * M]));
    assert_eq!(c(&f, "N09", "Cộng"), some(&[10 * M, 5 * M, 2 * M, 13 * M]));

    assert_eq!(c(&f, "N11", "3334"), some(&[0, 600 * K, 200 * K, 400 * K]));
    assert_eq!(c(&f, "N11", "Cộng"), some(&[0, 600 * K, 200 * K, 400 * K]));

    assert_eq!(c(&f, "N12", "334"), some(&[2 * M, 0]));
    assert_eq!(c(&f, "N12", "3383"), some(&[400 * K, 0]));
    assert_eq!(c(&f, "N12", "Cộng"), some(&[2_400 * K, 0]));

    assert_eq!(c(&f, "N13", "4111"), some(&[40 * M, 10 * M, 0, 50 * M]));
    assert_eq!(
        c(&f, "N13", "421"),
        some(&[8 * M, 49_550 * K, 0, 57_550 * K])
    );
    assert_eq!(
        c(&f, "N13", "Cộng vốn chủ sở hữu"),
        some(&[48 * M, 59_550 * K, 0, 107_550 * K])
    );
    assert_eq!(
        c(&f, "N13", "5-9"),
        vec![None, Some(49_550 * K), None, None]
    );

    assert_eq!(c(&f, "N14", "511"), some(&[62 * M, 0]));
    assert_eq!(c(&f, "N14", "521"), some(&[-2 * M, 0]));
    assert_eq!(c(&f, "N14", "Doanh thu thuần"), some(&[60 * M, 0]));
    assert_eq!(c(&f, "N15", "632"), some(&[4 * M, 0]));
    assert_eq!(c(&f, "N16", "515"), some(&[300 * K, 0]));
    assert_eq!(c(&f, "N17", "6358"), some(&[400 * K, 0]));
    assert_eq!(c(&f, "N18", "6421"), some(&[5_400 * K, 0]));
    assert_eq!(
        c(&f, "N18", "Cộng chi phí quản lý doanh nghiệp"),
        some(&[5_400 * K, 0])
    );
    assert_eq!(c(&f, "N18", "Cộng chi phí bán hàng"), some(&[500 * K, 0]));
    assert_eq!(c(&f, "N19", "711"), some(&[250 * K, 0]));
    assert_eq!(c(&f, "N19", "811"), some(&[100 * K, 0]));
    assert_eq!(c(&f, "N19", "82111"), some(&[600 * K, 0]));
    assert!(f.warnings.is_empty(), "{:?}", f.warnings);
}

#[tokio::test]
async fn a_later_period_opens_from_the_earlier_entries() {
    let env = books().await;
    let f = form(&env, date!(2026 - 04 - 01), date!(2026 - 12 - 31)).await;

    assert_eq!(c(&f, "N01", "Cộng")[1], Some(67 * M));
    assert_eq!(c(&f, "N06", "211"), some(&[40 * M, 0, 0, 40 * M]));
    assert_eq!(c(&f, "N06", "2141"), some(&[7 * M, 0, 0, 7 * M]));
    assert_eq!(c(&f, "N09", "3411"), some(&[10 * M, 5 * M, 2 * M, 13 * M]));
    assert_eq!(c(&f, "N14", "Doanh thu thuần"), some(&[-2 * M, 0]));
    assert_eq!(
        c(&f, "N13", "421"),
        some(&[62_500 * K, -4_950 * K, 0, 57_550 * K])
    );
}

#[tokio::test]
async fn a_year_closing_does_not_change_the_notes() {
    let env = books().await;
    let before = form(&env, date!(2026 - 01 - 01), date!(2026 - 12 - 31)).await;
    let a = env.admin.clone();
    env.db
        .closing_ops()
        .closing_post(&a, date!(2026 - 01 - 01), date!(2026 - 12 - 31))
        .await
        .expect("closing");
    let after = form(&env, date!(2026 - 01 - 01), date!(2026 - 12 - 31)).await;
    assert_eq!(c(&after, "N14", "511"), c(&before, "N14", "511"));
    assert_eq!(c(&after, "N18", "6421"), c(&before, "N18", "6421"));
    assert_eq!(c(&after, "N13", "421"), c(&before, "N13", "421"));
    assert_eq!(
        c(&after, "N13", "Cộng vốn chủ sở hữu"),
        c(&before, "N13", "Cộng vốn chủ sở hữu")
    );
}

#[test]
fn an_unlinked_balance_gets_its_own_row() {
    let mut cur = Snap::default();
    cur.accts.insert("131".into(), acc(4 * M, M, 0));
    let objs = vec![ObjBal {
        account: "131".into(),
        code: "KH1".into(),
        name: "Khách một".into(),
        open: M,
        close: 2 * M,
    }];
    let f = build_form(
        date!(2026 - 01 - 01),
        date!(2026 - 12 - 31),
        &cur,
        &Snap::default(),
        &objs,
    );
    assert_eq!(f.cell("N03", "KH1 — Khách một", 0), Some(2 * M));
    assert_eq!(f.cell("N03", "Không gắn đối tượng", 0), Some(3 * M));
    assert_eq!(f.cell("N03", "Không gắn đối tượng", 1), Some(3 * M));
    assert_eq!(
        f.cell("N03", "Cộng phải thu của khách hàng", 0),
        Some(5 * M)
    );
    assert_eq!(
        f.cell("N03", "Cộng phải thu của khách hàng", 1),
        Some(4 * M)
    );
}

fn acc(open: i64, pd: i64, pc: i64) -> Acc {
    Acc {
        open,
        pd,
        pc,
        pd_nc: pd,
        pc_nc: pc,
    }
}

#[test]
fn the_prior_year_column_comes_from_the_second_snapshot() {
    let mut cur = Snap::default();
    let mut prior = Snap::default();
    cur.names.insert("5111".into(), "Doanh thu hàng hóa".into());
    cur.accts.insert("5111".into(), acc(0, 0, 90 * M));
    cur.accts.insert("5112".into(), acc(0, 0, 10 * M));
    prior
        .names
        .insert("5112".into(), "Doanh thu thành phẩm".into());
    prior.accts.insert("5112".into(), acc(0, 0, 70 * M));
    prior.accts.insert("5111".into(), acc(0, 5 * M, 40 * M));
    prior.accts.insert("521".into(), acc(0, 3 * M, 0));
    let objs: Vec<ObjBal> = Vec::new();
    let f = build_form(
        date!(2026 - 01 - 01),
        date!(2026 - 12 - 31),
        &cur,
        &prior,
        &objs,
    );
    assert_eq!(f.cell("N14", "5111", 0), Some(90 * M));
    assert_eq!(f.cell("N14", "5111", 1), Some(35 * M));
    assert_eq!(f.cell("N14", "5112", 0), Some(10 * M));
    assert_eq!(f.cell("N14", "5112", 1), Some(70 * M));
    assert_eq!(
        f.cell("N14", "Cộng doanh thu bán hàng và cung cấp dịch vụ", 1),
        Some(105 * M)
    );
    assert_eq!(f.cell("N14", "Doanh thu thuần", 0), Some(100 * M));
    assert_eq!(f.cell("N14", "Doanh thu thuần", 1), Some(102 * M));
    let t = f.tables.iter().find(|t| t.id == "N14").unwrap();
    assert!(t.rows.iter().any(|r| r.label == "Doanh thu thành phẩm"));
}

#[test]
fn a_leap_day_moves_back_to_the_28th() {
    assert_eq!(shift_back(date!(2024 - 02 - 29)), date!(2023 - 02 - 28));
    assert_eq!(shift_back(date!(2026 - 12 - 31)), date!(2025 - 12 - 31));
    assert_eq!(shift_back(date!(2026 - 01 - 01)), date!(2025 - 01 - 01));
}

#[tokio::test]
async fn a_reversed_range_is_refused_and_an_empty_ledger_warns() {
    let env = env().await;
    assert!(
        notes::build(&env.db, date!(2026 - 12 - 31), date!(2026 - 01 - 01))
            .await
            .is_err()
    );
    let f = form(&env, date!(2026 - 01 - 01), date!(2026 - 12 - 31)).await;
    assert!(f.warnings.iter().any(|w| w.contains("chưa có số liệu")));
    assert_eq!(c(&f, "N01", "Cộng"), some(&[0, 0]));
}

fn part(xlsx: &[u8], name: &str) -> String {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(xlsx)).expect("an xlsx is a zip");
    let mut f = z.by_name(name).unwrap_or_else(|_| panic!("{name} missing"));
    let mut s = String::new();
    f.read_to_string(&mut s).unwrap();
    s
}

#[tokio::test]
async fn excel_export_holds_the_tables_with_numbers() {
    let env = books().await;
    let f = form(&env, date!(2026 - 01 - 01), date!(2026 - 12 - 31)).await;
    let h = Header {
        company: "Công ty TNHH Thử Nghiệm".into(),
        address: "1 Phố Thử".into(),
        tax_code: "0101234567".into(),
        form: "Mẫu số B 09-DN".into(),
        title: "THUYẾT MINH BÁO CÁO TÀI CHÍNH".into(),
        period: "Từ ngày 2026-01-01 đến ngày 2026-12-31".into(),
    };
    let x = export::notes_xlsx(&h, &f, None).expect("xlsx");
    let sheet = part(&x, "xl/worksheets/sheet1.xml");
    let strings = part(&x, "xl/sharedStrings.xml");
    for t in [
        "N01 — Tiền",
        "N06 — Tăng, giảm tài sản cố định hữu hình",
        "N13 — Biến động vốn chủ sở hữu",
        "N19 — ",
    ] {
        assert!(strings.contains(t), "thiếu bảng {t}");
    }
    for v in ["77850000", "107550000", "57550000", "-2000000"] {
        assert!(sheet.contains(&format!("<v>{v}</v>")), "thiếu số {v}");
    }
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
        let ctype = resp
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
            .to_owned();
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        (status, bytes.to_vec(), ctype)
    }

    async fn json(&self, method: &str, path: &str, body: Option<Value>) -> (StatusCode, Value) {
        let mut b = Request::builder()
            .method(method)
            .uri(path)
            .header("authorization", format!("Bearer {}", self.token));
        let req = match body {
            Some(v) => {
                b = b.header("content-type", "application/json");
                b.body(Body::from(v.to_string())).unwrap()
            }
            None => b.body(Body::empty()).unwrap(),
        };
        let resp = self.app.clone().oneshot(req).await.unwrap();
        let status = resp.status();
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }
}

#[tokio::test]
async fn the_api_serves_the_notes_and_the_excel_file() {
    let dir = temp_dir("notes-b09");
    let mut api = Api {
        app: router(AppState::new(&dir)),
        token: String::new(),
    };
    let (s, _) = api
        .json(
            "POST",
            "/api/v1/setup/data-files",
            Some(json!({
                "code": "acme", "company_name": "Công ty ACME", "tax_code": "0101234567", "address": "Hà Nội",
                "books_start_date": "2026-01-01", "admin_username": "admin", "admin_password": "matkhau-123"
            })),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let (s, v) = api
        .json(
            "POST",
            "/api/v1/auth/login",
            Some(json!({ "data": "acme", "username": "admin", "password": "matkhau-123" })),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    api.token = v["token"].as_str().unwrap().to_owned();
    for (d, debit, credit, amount) in [
        ("2026-02-01", "112", "511", 50 * M),
        ("2026-03-01", "632", "112", 20 * M),
    ] {
        let (s, v) = api
            .json(
                "POST",
                "/api/v1/vouchers/save-and-post",
                Some(json!({
                    "voucher_type": "PKT", "voucher_date": d, "posting_date": d, "memo": "Thử",
                    "lines": [{ "debit_code": debit, "credit_code": credit, "amount": amount, "memo": "Thử" }]
                })),
            )
            .await;
        assert_eq!(s, StatusCode::OK, "{v}");
    }

    let (s, v) = api
        .json(
            "GET",
            "/api/v1/reports/notes-b09?from=2026-01-01&to=2026-12-31",
            None,
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["from"], "2026-01-01");
    let review = v["review"].as_str().unwrap();
    assert!(!review.is_empty() && !review.contains("DRAFT"));
    let tables = v["tables"].as_array().unwrap();
    assert_eq!(tables.len(), 19, "số bảng thuyết minh");
    let n01 = tables.iter().find(|t| t["id"] == "N01").unwrap();
    let total = n01["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["kind"] == "total")
        .unwrap();
    assert_eq!(total["cells"], json!([30 * M, 0]));
    assert_eq!(n01["columns"][0]["key"], "end");

    let (s, _) = api.json("GET", "/api/v1/reports/notes-b09", None).await;
    assert!(s.is_client_error());
    let (s, _) = api
        .json(
            "GET",
            "/api/v1/reports/notes-b09?from=2026-12-31&to=2026-01-01",
            None,
        )
        .await;
    assert!(s.is_client_error());

    let (s, bytes, ctype) = api
        .raw("/api/v1/reports/export/b09?from=2026-01-01&to=2026-12-31")
        .await;
    assert_eq!(s, StatusCode::OK);
    assert!(ctype.contains("spreadsheetml"));
    assert_eq!(&bytes[..2], b"PK");
    let anon = Api {
        app: api.app.clone(),
        token: String::new(),
    };
    let (s, _) = anon
        .json(
            "GET",
            "/api/v1/reports/notes-b09?from=2026-01-01&to=2026-12-31",
            None,
        )
        .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
}
