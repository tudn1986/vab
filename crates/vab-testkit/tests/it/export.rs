use std::io::Read;
use time::macros::date;
use vab_catalog::Catalog;
use vab_reports::books::{self, BookOptions};
use vab_reports::export::{self, Header};
use vab_reports::statements::run_statement;
use vab_testkit::*;

fn header() -> Header {
    Header {
        company: "Công ty TNHH Thử Nghiệm".into(),
        address: "1 Phố Thử".into(),
        tax_code: "0101234567".into(),
        form: "Mẫu số S03a-DN".into(),
        title: "SỔ NHẬT KÝ CHUNG".into(),
        period: "Quý 1".into(),
    }
}

pub(crate) fn part(xlsx: &[u8], name: &str) -> String {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(xlsx)).expect("an xlsx is a zip");
    let mut f = z.by_name(name).unwrap_or_else(|_| panic!("{name} missing"));
    let mut s = String::new();
    f.read_to_string(&mut s).unwrap();
    s
}

fn numbers(sheet: &str, col: &str) -> Vec<(u32, f64)> {
    let mut out = Vec::new();
    let key = format!("<c r=\"{col}");
    for chunk in sheet.split(&key).skip(1) {
        let Some((row, rest)) = chunk.split_once('"') else {
            continue;
        };
        let Ok(row) = row.parse::<u32>() else {
            continue;
        };
        let cell = rest.split("</c>").next().unwrap_or("");
        if cell.contains("t=\"s\"") || cell.contains("t=\"str\"") {
            continue;
        }
        if let Some(v) = cell
            .split("<v>")
            .nth(1)
            .and_then(|x| x.split("</v>").next())
            .and_then(|x| x.parse().ok())
        {
            out.push((row, v));
        }
    }
    out
}

async fn seeded() -> TestEnv {
    let env = env().await;
    let cust = env.object("KH01", "customer").await;
    let mut sale = line("131", "511", 3_000_000);
    sale.debit_object = Some(cust);
    env.db
        .save_and_post(
            &env.admin,
            &voucher("PKT", date!(2026 - 03 - 02), vec![sale]),
            None,
        )
        .await
        .unwrap();
    env.db
        .save_and_post(
            &env.admin,
            &voucher(
                "PC",
                date!(2026 - 03 - 05),
                vec![line("6428", "111", 4_200_000)],
            ),
            None,
        )
        .await
        .unwrap();
    env
}

#[tokio::test]
async fn journal_export_adds_up_to_the_book_totals() {
    let env = seeded().await;
    let j = books::general_journal(
        &env.db,
        date!(2026 - 03 - 01),
        date!(2026 - 03 - 31),
        BookOptions::default(),
    )
    .await
    .unwrap();
    let bytes = export::journal_xlsx(&header(), &j).unwrap();
    let sheet = part(&bytes, "xl/worksheets/sheet1.xml");
    let debits = numbers(&sheet, "G");
    let (total_row, total) = *debits.last().unwrap();
    let body: f64 = debits
        .iter()
        .filter(|(r, _)| *r != total_row)
        .map(|x| x.1)
        .sum();
    assert_eq!(body, total, "the debit column adds up to its total cell");
    assert_eq!(total as i64, j.total_debit);
    let credits = numbers(&sheet, "H");
    assert_eq!(credits.last().unwrap().1 as i64, j.total_credit);
    assert!(debits.iter().any(|x| x.1 == 3_000_000.0));
    assert!(part(&bytes, "xl/sharedStrings.xml").contains("Công ty TNHH Thử Nghiệm"));
    assert!(part(&bytes, "xl/styles.xml").contains("#,##0;(#,##0)"));
}

#[tokio::test]
async fn trial_balance_and_statement_exports_open_and_match() {
    let env = seeded().await;
    let tb = books::trial_balance(
        &env.db,
        date!(2026 - 03 - 01),
        date!(2026 - 03 - 31),
        None,
        BookOptions::default(),
    )
    .await
    .unwrap();
    let bytes = export::trial_balance_xlsx(&header(), &tb).unwrap();
    let sheet = part(&bytes, "xl/worksheets/sheet1.xml");
    let closing_debit = numbers(&sheet, "G");
    assert_eq!(
        closing_debit.last().unwrap().1 as i64,
        tb.totals.close_debit
    );
    let closing_credit = numbers(&sheet, "H");
    assert_eq!(
        closing_credit.last().unwrap().1 as i64,
        tb.totals.close_credit
    );

    let cat = Catalog::tt99().unwrap();
    let b02 = run_statement(
        &env.db,
        &cat,
        "B02",
        date!(2026 - 01 - 01),
        date!(2026 - 12 - 31),
    )
    .await
    .unwrap();
    let bytes = export::statement_xlsx(&header(), &b02).unwrap();
    let sheet = part(&bytes, "xl/worksheets/sheet1.xml");
    let col_c = numbers(&sheet, "C");
    assert!(
        col_c.iter().any(|x| x.1 == -1_200_000.0),
        "profit after tax of -1,200,000 is a negative number: {col_c:?}"
    );
    let strings = part(&bytes, "xl/sharedStrings.xml");
    assert!(
        strings.contains("Quy tắc TT 99, đối chiếu ngày") && !strings.contains("DRAFT"),
        "the line on how the rules were checked travels with the file"
    );
}

fn shared_strings(xml: &str) -> Vec<String> {
    xml.split("<si>")
        .skip(1)
        .map(|si| {
            let after_open = si.split_once("<t").map_or("", |x| x.1);
            let body = after_open.split_once('>').map_or("", |x| x.1);
            body.split("</t>").next().unwrap_or("").to_owned()
        })
        .collect()
}

fn texts(sheet: &str, col: &str, strings: &[String]) -> Vec<(u32, String)> {
    let key = format!("<c r=\"{col}");
    sheet
        .split(&key)
        .skip(1)
        .filter_map(|chunk| {
            let (row, rest) = chunk.split_once('"')?;
            let cell = rest.split("</c>").next()?;
            if !cell.contains("t=\"s\"") {
                return None;
            }
            let idx: usize = cell
                .split("<v>")
                .nth(1)?
                .split("</v>")
                .next()?
                .parse()
                .ok()?;
            Some((row.parse().ok()?, strings.get(idx)?.clone()))
        })
        .collect()
}

#[tokio::test]
async fn ac11_empty_indicators_are_left_out_and_codes_are_never_renumbered() {
    let env = seeded().await;
    let cat = Catalog::tt99().unwrap();
    let (from, to) = (date!(2026 - 01 - 01), date!(2026 - 12 - 31));
    let b01 = run_statement(&env.db, &cat, "B01", from, to).await.unwrap();

    let package: Vec<&str> = cat
        .statement("B01")
        .unwrap()
        .indicators
        .iter()
        .map(|i| i.code.as_str())
        .collect();
    let result: Vec<&str> = b01.rows.iter().map(|r| r.code.as_str()).collect();
    assert_eq!(result, package, "no indicator dropped, none renumbered");

    let empty: Vec<&str> = b01
        .rows
        .iter()
        .filter(|r| r.hidden)
        .map(|r| r.code.as_str())
        .collect();
    assert!(
        !empty.is_empty(),
        "the test data leaves some indicators empty"
    );
    for r in b01.rows.iter().filter(|r| r.hidden) {
        assert!(
            r.level >= 2 && r.values.iter().all(|v| *v == 0),
            "{}",
            r.code
        );
    }

    let bytes = export::statement_xlsx(&header(), &b01).unwrap();
    let sheet = part(&bytes, "xl/worksheets/sheet1.xml");
    let strings = shared_strings(&part(&bytes, "xl/sharedStrings.xml"));
    let col_a = texts(&sheet, "A", &strings);
    let header_row = col_a
        .iter()
        .find(|(_, t)| t == "Mã số")
        .map(|(r, _)| *r)
        .expect("the column header row");
    let printed: Vec<&str> = col_a
        .iter()
        .filter(|(r, _)| *r > header_row)
        .map(|(_, t)| t.as_str())
        .collect();
    let expected: Vec<&str> = b01
        .rows
        .iter()
        .filter(|r| !r.hidden)
        .map(|r| r.code.as_str())
        .collect();
    assert_eq!(printed, expected);
    assert!(
        printed.len() < package.len(),
        "something was left out, yet the codes are the package's own"
    );

    assert!(part(&bytes, "xl/styles.xml").contains("#,##0;(#,##0)"));
    assert!(numbers(&sheet, "C").iter().any(|x| x.1 < 0.0));
}

#[tokio::test]
async fn export_through_the_api_needs_the_print_right() {
    use axum::body::Body;
    use axum::http::Request;
    use http_body_util::BodyExt;
    use tower::ServiceExt;
    let env = seeded().await;
    let state = vab_api::AppState::new(&env.dir);
    state.insert("test", env.db.clone()).await;
    let app = vab_api::router(state);
    let get = |tok: String, path: &'static str| {
        let app = app.clone();
        async move {
            let r = app
                .oneshot(
                    Request::builder()
                        .uri(path)
                        .header("authorization", format!("Bearer test~{tok}"))
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            (
                r.status(),
                r.headers()
                    .get("content-type")
                    .map(|v| v.to_str().unwrap().to_owned()),
                r.into_body().collect().await.unwrap().to_bytes(),
            )
        }
    };
    let (s, ct, body) = get(
        env.admin_token.clone(),
        "/api/v1/reports/export/journal?from=2026-03-01&to=2026-03-31",
    )
    .await;
    assert_eq!(s, 200);
    assert!(ct.unwrap().contains("spreadsheetml"));
    assert_eq!(&body[..2], b"PK", "an xlsx file is a zip");
    let (s, _, body) = get(
        env.admin_token.clone(),
        "/api/v1/reports/export/nope?from=2026-03-01&to=2026-03-31",
    )
    .await;
    assert_eq!(s, 403, "{}", String::from_utf8_lossy(&body));
    let thuquy = env.user("tq", &["TQ"], false).await;
    let _ = thuquy;
    let l = env.db.login("tq", "matkhau-456").await.unwrap();
    let (s, _, _) = get(
        l.token,
        "/api/v1/reports/export/journal?from=2026-03-01&to=2026-03-31",
    )
    .await;
    assert_eq!(s, 403);
}
