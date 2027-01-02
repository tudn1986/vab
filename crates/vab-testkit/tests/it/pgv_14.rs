use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use rust_xlsxwriter::Workbook;
use serde_json::{Value, json};
use std::io::{Cursor, Read, Write};
use std::time::{Duration, Instant};
use time::macros::date;
use tower::ServiceExt;
use vab_reports::import;
use vab_testkit::*;

enum C {
    S(&'static str),
    N(f64),
}
use C::{N, S};

const KINDS: [&str; 12] = [
    "rates",
    "objects",
    "opening",
    "stock-items",
    "stock-opening",
    "assets",
    "employees",
    "vouchers",
    "bank-statement?account=1121",
    "dependents",
    "attendance",
    "leaves",
];

fn xlsx(rows: &[Vec<C>]) -> Vec<u8> {
    let mut wb = Workbook::new();
    let ws = wb.add_worksheet();
    for c in 0..15 {
        ws.write_string(0, c, format!("Cột {c}")).unwrap();
    }
    for (r, row) in rows.iter().enumerate() {
        for (c, cell) in row.iter().enumerate() {
            let (r, c) = (r as u32 + 1, c as u16);
            match cell {
                S("") => {}
                S(s) => {
                    ws.write_string(r, c, *s).unwrap();
                }
                N(n) => {
                    ws.write_number(r, c, *n).unwrap();
                }
            }
        }
    }
    wb.save_to_buffer().unwrap()
}

fn repack(bytes: &[u8], part: &str, with: impl Fn(&str) -> String) -> Vec<u8> {
    let mut z = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let opt = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for i in 0..z.len() {
        let mut f = z.by_index(i).unwrap();
        let name = f.name().unwrap().to_string();
        let mut text = String::new();
        f.read_to_string(&mut text).unwrap();
        out.start_file(name.as_str(), opt).unwrap();
        let text = if name == part { with(&text) } else { text };
        out.write_all(text.as_bytes()).unwrap();
    }
    out.finish().unwrap().into_inner()
}

const SHEET: &str = "xl/worksheets/sheet1.xml";

fn with_cell(at: &str) -> Vec<u8> {
    let row = at.trim_start_matches(|c: char| c.is_ascii_alphabetic());
    repack(&xlsx(&[vec![S("x")]]), SHEET, |t| {
        t.replace(
            "</sheetData>",
            &format!("<row r=\"{row}\"><c r=\"{at}\" t=\"inlineStr\"><is><t>y</t></is></c></row></sheetData>"),
        )
    })
}

async fn send(app: &Router, path: &str, tok: &str, body: Vec<u8>) -> (StatusCode, Value) {
    let req = Request::builder()
        .method("POST")
        .uri(format!("/api/v1/import/{path}"))
        .header("authorization", format!("Bearer test~{tok}"))
        .header("content-type", "application/octet-stream")
        .body(Body::from(body))
        .unwrap();
    let r = app.clone().oneshot(req).await.unwrap();
    let s = r.status();
    let b = r.into_body().collect().await.unwrap().to_bytes();
    (s, serde_json::from_slice(&b).unwrap_or(Value::Null))
}

async fn setup() -> (TestEnv, Router) {
    let env = env().await;
    let state = vab_api::AppState::new(&env.dir);
    state.insert("test", env.db.clone()).await;
    (env, vab_api::router(state))
}

async fn count(env: &TestEnv, sql: &'static str) -> i64 {
    let mut c = env.db.write_conn().await.unwrap();
    sqlx::query_scalar(sql).fetch_one(&mut *c).await.unwrap()
}

fn code(v: &Value) -> &str {
    v["code"].as_str().unwrap_or_default()
}

fn errors(v: &Value) -> Vec<String> {
    v["details"]["errors"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|x| x.as_str().unwrap_or_default().to_owned())
                .collect()
        })
        .unwrap_or_default()
}

#[tokio::test]
async fn sec_006_one_cell_at_the_far_corner_is_refused_by_every_import() {
    let (env, app) = setup().await;
    let f = with_cell("XFD1048576");
    assert!(f.len() < 10_000, "tệp chỉ vài KB: {}", f.len());
    for kind in KINDS {
        let (s, v) = send(&app, kind, &env.admin_token, f.clone()).await;
        assert_eq!(
            (s, code(&v)),
            (StatusCode::BAD_REQUEST, "import_too_large"),
            "{kind}: {v}"
        );
        let m = v["message_vi"].as_str().unwrap();
        assert!(m.contains("100.000 dòng và 200 cột"), "{m}");
        assert!(
            m.contains("XFD1048576"),
            "nêu ô thừa để người dùng xóa: {m}"
        );
    }
}

#[tokio::test]
async fn sec_006_the_limits_are_exact() {
    let (env, app) = setup().await;
    for (at, refused) in [
        ("GR2", false),
        ("GS2", true),
        ("A100001", false),
        ("A100002", true),
    ] {
        let (_, v) = send(&app, "vouchers", &env.admin_token, with_cell(at)).await;
        assert_eq!(code(&v) == "import_too_large", refused, "{at}: {v}");
    }
}

#[tokio::test]
async fn sec_006_blank_cells_far_away_do_not_count() {
    let (env, app) = setup().await;
    let f = repack(
        &xlsx(&[vec![S("USD"), S("05/03/2026"), N(25000.0)]]),
        SHEET,
        |t| {
            t.replace(
                "</sheetData>",
                "<row r=\"1048576\"><c r=\"A1048576\" s=\"0\"/><c r=\"XFD1048576\" t=\"str\"><v></v></c></row></sheetData>",
            )
        },
    );
    let (s, v) = send(&app, "rates", &env.admin_token, f).await;
    assert_eq!((s, &v["imported"]), (StatusCode::OK, &json!(1)), "{v}");
}

fn declare(bytes: &[u8], part: &str, size: u32) -> Vec<u8> {
    let mut b = bytes.to_vec();
    let find = |b: &[u8], sig: &[u8], name_at: usize| {
        (0..b.len() - 46)
            .find(|&i| b[i..].starts_with(sig) && b[i + name_at..].starts_with(part.as_bytes()))
            .unwrap()
    };
    let i = find(&b, b"PK\x01\x02", 46);
    b[i + 24..i + 28].copy_from_slice(&size.to_le_bytes());
    let i = find(&b, b"PK\x03\x04", 30);
    b[i + 22..i + 26].copy_from_slice(&size.to_le_bytes());
    b
}

#[tokio::test]
async fn sec_006_unpacked_size_is_capped_before_and_while_reading() {
    let (env, app) = setup().await;
    let ok = xlsx(&[vec![S("USD"), S("05/03/2026"), N(25000.0)]]);
    let big = declare(&ok, SHEET, 250 * 1024 * 1024);
    for kind in KINDS {
        let (s, v) = send(&app, kind, &env.admin_token, big.clone()).await;
        assert_eq!(
            (s, code(&v)),
            (StatusCode::BAD_REQUEST, "import_too_large"),
            "{kind}: {v}"
        );
    }
    let wide = repack(&ok, SHEET, |t| {
        t.replace(
            "</sheetData>",
            &format!("{}</sheetData>", " ".repeat(3_000_000)),
        )
    });
    let (s, v) = send(&app, "rates", &env.admin_token, declare(&wide, SHEET, 1024)).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    assert_eq!(count(&env, "SELECT COUNT(*) FROM exchange_rate").await, 0);
}

#[tokio::test]
async fn sec_006_small_parts_that_blow_up_in_memory_are_refused() {
    let (env, app) = setup().await;
    let ok = xlsx(&[vec![S("USD"), S("05/03/2026"), N(25000.0)]]);
    let fonts = repack(&ok, "xl/styles.xml", |t| {
        let at = t.find("<name val=\"").unwrap() + 11;
        format!("{}{}{}", &t[..at], "A".repeat(20_000), &t[at..])
    });
    let xfs = repack(&ok, "xl/styles.xml", |t| {
        t.replace(
            "</cellXfs>",
            &format!("{}</cellXfs>", "<xf numFmtId=\"0\"/>".repeat(600_000)),
        )
    });
    for (what, f) in [("tên phông", fonts), ("số kiểu ô", xfs)] {
        let (s, v) = send(&app, "rates", &env.admin_token, f).await;
        assert_eq!(
            (s, code(&v)),
            (StatusCode::BAD_REQUEST, "import_too_large"),
            "{what}: {v}"
        );
    }
}

#[test]
fn sec_006_text_repeated_from_the_shared_table_is_counted_each_time() {
    let long: &'static str = Box::leak("a".repeat(32_000).into_boxed_str());
    let base = xlsx(&[vec![S(long)]]);
    let f = repack(&base, SHEET, |t| {
        let v = t
            .split("<row r=\"2\"")
            .nth(1)
            .and_then(|r| r.split("<v>").nth(1))
            .and_then(|r| r.split("</v>").next())
            .unwrap()
            .to_owned();
        let row: String = (0..3_300)
            .map(|i| format!("<row r=\"{}\"><c t=\"s\"><v>{v}</v></c></row>", i + 3))
            .collect();
        t.replace("</sheetData>", &format!("{row}</sheetData>"))
    });
    assert!(f.len() < 60_000, "{}", f.len());
    let e = import::parse_vouchers(&f).unwrap_err();
    assert_eq!(e.code, "import_too_large", "{e:?}");
}

#[tokio::test]
async fn sec_006_a_user_without_the_right_is_refused_before_the_file_is_read() {
    let (env, app) = setup().await;
    env.user("xem", &["XEM"], false).await;
    let l = env.db.login("xem", "matkhau-456").await.unwrap();
    for f in [b"rac".to_vec(), with_cell("XFD1048576")] {
        let (s, v) = send(&app, "vouchers", &l.token, f).await;
        assert_eq!((s, code(&v)), (StatusCode::FORBIDDEN, "forbidden"), "{v}");
    }
}

fn many_rates(n: u32) -> Vec<u8> {
    let mut wb = Workbook::new();
    let ws = wb.add_worksheet();
    for (c, h) in ["Tiền tệ", "Ngày", "Tỷ giá"].iter().enumerate() {
        ws.write_string(0, c as u16, *h).unwrap();
    }
    for i in 0..n {
        ws.write_string(i + 1, 0, if i % 2 == 0 { "USD" } else { "EUR" })
            .unwrap();
        ws.write_number(i + 1, 1, f64::from(10_000 + i / 2))
            .unwrap();
        ws.write_number(i + 1, 2, 25_000.0 + f64::from(i % 100))
            .unwrap();
    }
    wb.save_to_buffer().unwrap()
}

#[tokio::test]
async fn sec_006_others_keep_working_while_a_big_file_is_read() {
    let (env, app) = setup().await;
    let f = many_rates(100_000);
    let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (d, a, t) = (done.clone(), app.clone(), env.admin_token.clone());
    let big = tokio::spawn(async move {
        let r = tokio::join!(
            send(&a, "vouchers", &t, f.clone()),
            send(&a, "vouchers", &t, f.clone()),
            send(&a, "vouchers", &t, f)
        );
        d.store(true, std::sync::atomic::Ordering::SeqCst);
        r
    });
    let (mut worst, mut saved) = (Duration::ZERO, 0);
    while !done.load(std::sync::atomic::Ordering::SeqCst) {
        let t0 = Instant::now();
        tokio::time::sleep(Duration::from_millis(5)).await;
        let v = voucher(
            "PKT",
            date!(2026 - 03 - 05),
            vec![line("112", "4118", 1000)],
        );
        env.db.save_and_post(&env.admin, &v, None).await.unwrap();
        saved += 1;
        worst = worst.max(t0.elapsed());
    }
    let (a, b, c) = big.await.unwrap();
    for (s, v) in [a, b, c] {
        assert_eq!((s, code(&v)), (StatusCode::BAD_REQUEST, "import_invalid"));
    }
    assert!(saved >= 3, "lập được {saved} chứng từ trong lúc đọc");
    assert!(
        worst < Duration::from_millis(1500),
        "một chứng từ phải chờ {worst:?}"
    );
}

#[tokio::test]
async fn sec_006_a_full_size_file_still_goes_in() {
    let (env, app) = setup().await;
    let f = many_rates(100_000);
    assert!(f.len() > 2 * 1024 * 1024 / 2, "cỡ tệp {}", f.len());
    let (s, v) = send(&app, "rates", &env.admin_token, f).await;
    assert_eq!(
        (s, &v["imported"]),
        (StatusCode::OK, &json!(100_000)),
        "{v}"
    );
    assert_eq!(
        count(&env, "SELECT COUNT(*) FROM exchange_rate").await,
        100_000
    );
}

#[tokio::test]
async fn sec_006_a_real_file_over_two_megabytes_is_accepted() {
    let (env, app) = setup().await;
    let ok = xlsx(&[vec![S("USD"), S("05/03/2026"), N(25000.0)]]);
    let mut z = zip::ZipWriter::new_append(Cursor::new(ok)).unwrap();
    let opt =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    z.start_file("xl/media/image1.png", opt).unwrap();
    z.write_all(&vec![7u8; 3 * 1024 * 1024]).unwrap();
    let f = z.finish().unwrap().into_inner();
    let (s, v) = send(&app, "rates", &env.admin_token, f).await;
    assert_eq!((s, &v["imported"]), (StatusCode::OK, &json!(1)), "{v}");
}

#[tokio::test]
async fn sec_006_an_old_xls_or_locked_file_says_what_to_do() {
    let (env, app) = setup().await;
    let mut f = b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1".to_vec();
    f.resize(4096, 0);
    let (s, v) = send(&app, "rates", &env.admin_token, f).await;
    assert_eq!(
        (s, code(&v)),
        (StatusCode::BAD_REQUEST, "import_invalid"),
        "{v}"
    );
    assert!(v["message_vi"].as_str().unwrap().contains("lưu"), "{v}");
}

const MONEY: [(&str, Option<i64>); 34] = [
    ("1.500.000,00", Some(1_500_000)),
    ("1,500,000.00", Some(1_500_000)),
    ("1.500.000,0", Some(1_500_000)),
    ("1.500.000", Some(1_500_000)),
    ("1,500,000", Some(1_500_000)),
    ("1 500 000", Some(1_500_000)),
    ("1\u{a0}500\u{a0}000,00", Some(1_500_000)),
    ("1.500", Some(1_500)),
    ("1,500", Some(1_500)),
    ("1500", Some(1_500)),
    (" 1500 ", Some(1_500)),
    ("1500,00", Some(1_500)),
    ("1500000.00", Some(1_500_000)),
    ("100,50", None),
    ("100.50", None),
    ("1.50", None),
    ("1500000,5", None),
    ("1.500.000,50", None),
    ("1.500.000.00", None),
    ("1.500.00", None),
    ("15.00.000", None),
    ("1.500,000.00", None),
    ("1500.000", None),
    ("0.500", None),
    ("1.500.000,000", None),
    ("1 5", None),
    ("1..500", None),
    (".500", None),
    ("500.", None),
    ("1.5e6", None),
    ("một triệu", None),
    ("1500đ", None),
    ("99999999999999999999", None),
    ("--5", None),
];

fn voucher_row(amount: C) -> Vec<C> {
    vec![
        S("PKT"),
        S("NK1"),
        S("15/01/2026"),
        S("thử"),
        S("112"),
        S("4118"),
        amount,
    ]
}

#[test]
fn rep_002_money_typed_as_text_is_read_right_or_refused() {
    for (t, want) in MONEY {
        let r = import::parse_vouchers(&xlsx(&[voucher_row(S(t))]));
        match (want, r) {
            (Some(n), Ok(rows)) => assert_eq!(rows[0].amount, n, "{t:?}"),
            (None, Err(e)) => {
                assert_eq!(e.code, "import_bad_number", "{t:?}: {e:?}");
                assert!(
                    e.message_vi.contains(&format!(
                        "Dòng 2, cột Số tiền: không đọc được “{}”",
                        t.trim()
                    )),
                    "{t:?}: {}",
                    e.message_vi
                );
            }
            (w, r) => panic!("{t:?}: cần {w:?}, đọc ra {r:?}"),
        }
    }
    let e = import::parse_vouchers(&xlsx(&[voucher_row(S("100,50"))])).unwrap_err();
    assert!(
        e.message_vi.contains("Tiền đồng không có phần lẻ"),
        "{}",
        e.message_vi
    );
}

#[test]
fn rep_002_negative_and_empty_money_are_told_apart_from_bad_text() {
    for (cell, says) in [
        (S("(1.000)"), "nguyên dương"),
        (S("-1.000"), "nguyên dương"),
        (N(-1000.0), "nguyên dương"),
        (S(""), "nguyên dương"),
    ] {
        let e = import::parse_vouchers(&xlsx(&[voucher_row(cell)])).unwrap_err();
        assert_eq!(e.code, "import_invalid", "{e:?}");
        assert!(e.message_vi.contains(says), "{}", e.message_vi);
    }
}

#[test]
fn rep_002_number_cells_are_read_as_before() {
    let one = |v: f64| import::parse_vouchers(&xlsx(&[voucher_row(N(v))]));
    assert_eq!(one(1_500_000.0).unwrap()[0].amount, 1_500_000);
    assert_eq!(one(1.0).unwrap()[0].amount, 1);
    assert_eq!(one(100.5).unwrap_err().code, "import_bad_number");
}

#[test]
fn rep_002_bank_statements_follow_the_currency() {
    let one = |t: &'static str, minor| {
        import::parse_bank_statement(
            &xlsx(&[vec![S("05/01/2026"), S("nộp"), S(""), S(t)]]),
            minor,
        )
        .map(|l| l[0].amount)
        .map_err(|e| e.code)
    };
    assert_eq!(one("1,500,000.00", 0), Ok(1_500_000));
    assert_eq!(one("1500000,5", 0), Err("import_bad_number"));
    for (t, want) in [
        ("1.250,50", Ok(125_050)),
        ("1,250.5", Ok(125_050)),
        ("1250.50", Ok(125_050)),
        ("1.250", Ok(125_000)),
        ("12.50.30", Err("import_bad_number")),
        ("1.250,505", Err("import_bad_number")),
    ] {
        assert_eq!(one(t, 2), want, "{t}");
    }
    assert_eq!(one("1.250", 3), Err("import_bad_number"));
    assert_eq!(one("1.250,125", 3), Ok(1_250_125));
}

#[test]
fn rep_002_every_money_column_of_every_file_uses_the_same_reader() {
    let bad = |r: Result<(), vab_app::AppError>, column: &str| {
        let e = r.expect_err(column);
        assert_eq!(e.code, "import_bad_number", "{column}: {e:?}");
        assert!(
            e.message_vi
                .contains(&format!("cột {column}: không đọc được “7,55”")),
            "{column}: {}",
            e.message_vi
        );
    };
    let opening = |amount| xlsx(&[vec![S("111"), S("Nợ"), S(amount)]]);
    assert_eq!(
        import::parse_opening(&opening("1.500.000,00")).unwrap()[0].amount,
        1_500_000
    );
    bad(import::parse_opening(&opening("7,55")).map(drop), "Số tiền");
    let stock = |v| xlsx(&[vec![S("H1"), S("K1"), S("01/01/2026"), N(1.0), S(v)]]);
    bad(
        import::parse_stock_opening(&stock("7,55")).map(drop),
        "Giá trị",
    );
    let asset = |i: usize| {
        let mut r = vec![
            S("TS1"),
            S("Máy"),
            S("fixed"),
            S("211"),
            S(""),
            S("6274"),
            S("120.000.000,00"),
            S(""),
            N(60.0),
            S("01/01/2026"),
            S(""),
            S(""),
        ];
        if i > 0 {
            r[i] = S("7,55");
        }
        xlsx(&[r])
    };
    assert_eq!(
        import::parse_assets(&asset(0)).unwrap()[0].cost,
        120_000_000
    );
    for (i, column) in [
        (6, "Nguyên giá"),
        (7, "Giá trị thanh lý"),
        (8, "Số tháng"),
        (11, "Đã khấu hao trước kỳ sổ"),
    ] {
        bad(import::parse_assets(&asset(i)).map(drop), column);
    }
    let emp = |i: usize| {
        let mut r = vec![
            S("NV1"),
            S("An"),
            S(""),
            S("admin"),
            S("progressive"),
            S("x"),
            S("x"),
            S(""),
            S("10.000.000,00"),
            S(""),
            S("01/01/2026"),
        ];
        if i > 0 {
            r[i] = S("7,55");
        }
        xlsx(&[r])
    };
    assert_eq!(
        import::parse_employees(&emp(0)).unwrap()[0].base_salary,
        10_000_000
    );
    bad(
        import::parse_employees(&emp(8)).map(drop),
        "Lương thường kỳ",
    );
    bad(
        import::parse_employees(&emp(9)).map(drop),
        "Lương đóng bảo hiểm",
    );
    let att = |i: usize, t: &'static str| {
        let mut r = vec![S("03/2026"), S("NV1"), N(26.0), N(26.0)];
        r.extend((4..11).map(|_| S("")));
        r[i] = S(t);
        xlsx(&[r])
    };
    bad(
        import::parse_attendance(&att(9, "7,55")).map(drop),
        "Thu nhập khác chịu thuế",
    );
    bad(
        import::parse_attendance(&att(10, "7,55")).map(drop),
        "Thu nhập khác miễn thuế",
    );
}

#[tokio::test]
async fn rep_002_a_file_with_one_bad_amount_writes_nothing_and_lists_the_rows() {
    let (env, app) = setup().await;
    let mut second = voucher_row(S("1.500.000,50"));
    second[1] = S("NK2");
    let f = xlsx(&[voucher_row(S("1.500.000,00")), second]);
    let (s, v) = send(&app, "vouchers", &env.admin_token, f).await;
    assert_eq!(
        (s, code(&v)),
        (StatusCode::BAD_REQUEST, "import_bad_number"),
        "{v}"
    );
    let e = errors(&v);
    assert!(
        e.len() == 1 && e[0].starts_with("Dòng 3, cột Số tiền"),
        "{e:?}"
    );
    assert_eq!(count(&env, "SELECT COUNT(*) FROM voucher").await, 0);
}

fn stock_row(qty: C) -> Vec<u8> {
    xlsx(&[vec![
        S("H1"),
        S("K1"),
        S("01/01/2026"),
        qty,
        S("10.000.000"),
    ]])
}

#[test]
fn rep_014_quantities_use_one_convention_or_are_refused() {
    let one = |t: &'static str| {
        import::parse_stock_opening(&stock_row(S(t)))
            .map(|r| r[0].qty.parse::<f64>().unwrap())
            .map_err(|e| e.code)
    };
    for (t, want) in [
        ("1.000", 1000.0),
        ("1.250", 1250.0),
        ("12.345.678", 12_345_678.0),
        ("1.250,5", 1250.5),
        ("1,250.5", 1250.5),
        ("1,250,000", 1_250_000.0),
        ("10,5", 10.5),
        ("10.5", 10.5),
        ("0,125", 0.125),
        ("0.125", 0.125),
        ("1000", 1000.0),
        ("1500.250", 1500.25),
        ("2,1234", 2.1234),
    ] {
        assert_eq!(one(t), Ok(want), "{t}");
    }
    for t in ["1,250", "1.2.3", "10,5,5", "1,23456", "abc", "1.000.00"] {
        assert_eq!(one(t), Err("import_bad_number"), "{t}");
    }
    let e = import::parse_stock_opening(&stock_row(S("1,250"))).unwrap_err();
    assert!(
        e.message_vi.contains("1250") && e.message_vi.contains("1,25"),
        "nêu cả hai cách hiểu: {}",
        e.message_vi
    );
    assert_eq!(one("0"), Err("import_invalid"));
    assert_eq!(
        import::parse_stock_opening(&stock_row(N(1.25))).unwrap()[0].qty,
        "1.25"
    );
}

#[test]
fn rep_014_other_decimal_columns_never_guess() {
    let rate = |t: &'static str| {
        import::parse_rates(&xlsx(&[vec![S("USD"), S("05/03/2026"), S(t)]]))
            .map(|r| r[0].rate.clone())
            .map_err(|e| e.code)
    };
    assert_eq!(rate("25.400"), Err("import_bad_number"));
    assert_eq!(rate("25,400"), Err("import_bad_number"));
    for (t, want) in [
        ("25.400,50", "25400.50"),
        ("24050,5", "24050.5"),
        ("165.12", "165.12"),
        ("25400", "25400"),
        ("1.025.400", "1025400"),
    ] {
        assert_eq!(rate(t).as_deref(), Ok(want), "{t}");
    }
    let hours = |t: &'static str| {
        let mut r = vec![S("03/2026"), S("NV1"), N(26.0), S(t)];
        r.extend((4..11).map(|_| S("")));
        import::parse_attendance(&xlsx(&[r]))
            .map(|r| r[0].attendance.worked_days.clone())
            .map_err(|e| e.code)
    };
    assert_eq!(hours("24,5").as_deref(), Ok("24.5"));
    assert_eq!(hours("8.000"), Err("import_bad_number"));
    let fc = |original: &'static str, rate: &'static str| {
        import::parse_opening(&xlsx(&[vec![
            S("1122"),
            S("Nợ"),
            S("25.400.000"),
            S(""),
            S("USD"),
            S(original),
            S(rate),
        ]]))
        .map(|r| (r[0].original.clone().unwrap(), r[0].rate.clone().unwrap()))
        .map_err(|e| e.code)
    };
    assert_eq!(
        fc("1.250,50", "25400"),
        Ok(("1250.50".to_owned(), "25400".to_owned()))
    );
    assert_eq!(fc("1.250", "25400").unwrap().0, "1250");
    assert_eq!(fc("1,250", "25400"), Err("import_bad_number"));
    assert_eq!(fc("1000", "25.400"), Err("import_bad_number"));
}

#[tokio::test]
async fn rep_014_the_answer_says_how_a_grouped_quantity_was_read() {
    let (env, app) = setup().await;
    ready_stock(&env).await;
    let (s, v) = send(
        &app,
        "stock-opening",
        &env.admin_token,
        stock_row(S("1.000")),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let mut c = env.db.write_conn().await.unwrap();
    let qty: String = sqlx::query_scalar("SELECT qty FROM stock_move")
        .fetch_one(&mut *c)
        .await
        .unwrap();
    assert_eq!(qty, "1000");
    let w = v["warnings"].to_string();
    assert!(
        w.contains("Dòng 2") && w.contains("1.000") && w.contains("1000"),
        "{v}"
    );
}

async fn ready_stock(env: &TestEnv) {
    env.db
        .stock()
        .add_warehouse(
            &env.admin,
            &vab_app::stock::NewWarehouseInput {
                code: "K1".into(),
                name: "Kho".into(),
            },
        )
        .await
        .unwrap();
    env.db
        .stock()
        .stock_items_import(
            &env.admin,
            &[vab_app::stock::NewStockItemInput {
                code: "H1".into(),
                name: "Hàng".into(),
                unit: "cái".into(),
                method: "moving_average".into(),
                inventory_account: "156".into(),
                cogs_account: "632".into(),
            }],
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn data_006_rates_from_excel_are_all_or_nothing_with_one_log_line() {
    let (env, app) = setup().await;
    {
        let mut c = env.db.write_conn().await.unwrap();
        sqlx::query(
            "CREATE TRIGGER pgv14_stop BEFORE INSERT ON exchange_rate WHEN NEW.rate = '666' \
             BEGIN SELECT RAISE(ABORT, 'dừng giữa chừng'); END",
        )
        .execute(&mut *c)
        .await
        .unwrap();
    }
    let rows = |last: f64| {
        xlsx(&[
            vec![S("USD"), S("05/03/2026"), N(25000.0)],
            vec![S("USD"), S("06/03/2026"), N(25100.0)],
            vec![S("USD"), S("07/03/2026"), N(last)],
        ])
    };
    let (s, v) = send(&app, "rates", &env.admin_token, rows(666.0)).await;
    assert!(!s.is_success(), "{v}");
    assert_eq!(
        count(&env, "SELECT COUNT(*) FROM exchange_rate").await,
        0,
        "không để lại phần đã ghi"
    );
    let (s, v) = send(&app, "rates", &env.admin_token, rows(25200.0)).await;
    assert_eq!((s, &v["imported"]), (StatusCode::OK, &json!(3)), "{v}");
    assert_eq!(
        count(
            &env,
            "SELECT COUNT(*) FROM audit_event WHERE kind IN ('rates_imported', 'rate_set')"
        )
        .await,
        1
    );
}

#[tokio::test]
async fn data_006_unknown_currencies_are_named_by_row() {
    let (env, app) = setup().await;
    let f = xlsx(&[
        vec![S("USD"), S("05/03/2026"), N(25000.0)],
        vec![S("ZZZ"), S("05/03/2026"), N(1.0)],
    ]);
    let (s, v) = send(&app, "rates", &env.admin_token, f).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    assert!(
        errors(&v)[0].starts_with("Dòng 3") && errors(&v)[0].contains("ZZZ"),
        "{v}"
    );
    assert_eq!(count(&env, "SELECT COUNT(*) FROM exchange_rate").await, 0);
}

#[tokio::test]
async fn lock_date_every_row_of_an_import_is_checked_by_its_own_day() {
    let (env, app) = setup().await;
    env.db
        .catalog_ops()
        .lock_to_date(&env.admin, date!(2026 - 01 - 15), "thử")
        .await
        .unwrap();
    let on = |no: &'static str, d: &'static str| {
        let mut r = voucher_row(S("1.500.000"));
        r[1] = S(no);
        r[2] = S(d);
        r
    };
    let f = xlsx(&[on("A", "16/01/2026"), on("B", "15/01/2026")]);
    let (s, v) = send(&app, "vouchers", &env.admin_token, f).await;
    assert_eq!(
        (s, code(&v)),
        (StatusCode::UNPROCESSABLE_ENTITY, "period_closed"),
        "{v}"
    );
    assert!(v["message_vi"].as_str().unwrap().contains('B'), "{v}");
    assert_eq!(count(&env, "SELECT COUNT(*) FROM voucher").await, 0);
    let f = xlsx(&[on("A", "16/01/2026"), on("B", "31/01/2026")]);
    let (s, v) = send(&app, "vouchers", &env.admin_token, f).await;
    assert_eq!((s, &v["imported"]), (StatusCode::OK, &json!(2)), "{v}");
    ready_stock(&env).await;
    let opening = xlsx(&[
        vec![S("111"), S("Nợ"), N(1.0)],
        vec![S("4118"), S("Có"), N(1.0)],
    ]);
    for (kind, f) in [
        ("stock-opening", stock_row(N(10.0))),
        ("opening?replace=all&reason=x", opening),
    ] {
        let (s, v) = send(&app, kind, &env.admin_token, f).await;
        assert_eq!(
            (s, code(&v)),
            (StatusCode::UNPROCESSABLE_ENTITY, "period_closed"),
            "{kind}: {v}"
        );
    }
}
