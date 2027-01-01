use crate::common::Api;
use serde_json::{Value, json};
use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{AssertSqlSafe, ConnectOptions, SqliteConnection};
use std::collections::BTreeMap;
use std::time::Instant;
use vab_app::suggest::{NewLine, SuggestQuery};
use vab_app::trade::TradeInput;
use vab_domain::UserId;
use vab_domain::permission::Actor;
use vab_store_sqlite::Db;

const SUPPLIERS: i64 = 300;
const TOTAL: i64 = 60_000;

async fn open(p: &std::path::Path) -> SqliteConnection {
    SqliteConnectOptions::new()
        .filename(p)
        .foreign_keys(false)
        .connect()
        .await
        .unwrap()
}
async fn run(c: &mut SqliteConnection, sql: String) {
    sqlx::query(AssertSqlSafe(sql.clone()))
        .execute(c)
        .await
        .unwrap_or_else(|e| panic!("{e}: {sql}"));
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "nặng: 60.000 phiếu giả lập"]
async fn suggesting_is_fast_on_sixty_thousand_vouchers() {
    let (api, dir, _) = Api::setup_dirs("gy_nang").await;
    api.ok(
        "POST",
        "/api/v1/stock/warehouses",
        Some(json!({ "code": "K1", "name": "Kho chính" })),
    )
    .await;
    let i = json!({ "code": "CAP6", "name": "Cáp mạng loại 6", "unit": "mét", "method": "moving_average", "inventory_account": "156", "cogs_account": "632" });
    api.ok("POST", "/api/v1/stock/items", Some(i)).await;
    let o = json!({ "code": "GOC", "name": "Viễn thông Minh Họa", "kind": "supplier", "tax_code": "0100109106" });
    api.ok("POST", "/api/v1/objects", Some(o)).await;
    let doc = |kind: &str, number: &str, line: Value| {
        json!({ "date": "2026-01-10", "partner": "GOC", "settlement": "credit", "doc_type": kind, "invoice_mode": "with",
            "invoice": { "form_no": "1", "series": "C26TAA", "number": number, "date": "2026-01-10" }, "lines": [line] })
    };
    let a = json!({ "description": "Cước Internet tháng 1/2026", "amount": 2_000_000, "vat_code": "10", "account": "6427" });
    let b = json!({ "item": "CAP6", "warehouse": "K1", "description": "Cáp mạng loại 6", "qty": "10", "unit_price": "5000", "amount": 50_000, "vat_code": "10", "mode": "stock" });
    api.ok(
        "POST",
        "/api/v1/trade/purchases",
        Some(doc("service", "S1", a)),
    )
    .await;
    api.ok(
        "POST",
        "/api/v1/trade/purchases",
        Some(doc("domestic_stock", "S2", b)),
    )
    .await;

    let c = &mut open(&dir.join("acme.vab")).await;
    let t = Instant::now();
    let set = [
        ("id", "randomblob(16)"),
        ("code", "'NCC' || n.i"),
        ("name", "'Nhà cung cấp ' || n.i"),
        ("tax_code", "printf('01%08d', n.i)"),
    ];
    let list = cols(c, "accounting_object", "o.", &set).await;
    run(c, format!("INSERT INTO accounting_object WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < {SUPPLIERS}) \
        SELECT {list} FROM accounting_object o, n WHERE o.code = 'GOC'")).await;
    run(c, "CREATE TEMP TABLE seed AS SELECT voucher_id, row_number() OVER (ORDER BY rowid) - 1 AS k FROM trade_doc".into()).await;
    run(c, format!("CREATE TEMP TABLE mk AS WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < {TOTAL}) \
        SELECT n.i AS i, randomblob(16) AS id, s.voucher_id AS src, o.id AS ob, o.tax_code AS tax, date('2025-01-01', '+' || (n.i % 700) || ' days') AS d \
        FROM n JOIN seed s ON s.k = n.i % 2 JOIN accounting_object o ON o.code = 'NCC' || (CASE WHEN n.i % 6 < 1 THEN 1 ELSE 1 + n.i % {SUPPLIERS} END)")).await;
    let t_voucher = cols(
        c,
        "voucher",
        "x.",
        &[
            ("id", "mk.id"),
            ("voucher_no", "'GL' || mk.i"),
            ("voucher_date", "mk.d"),
            ("posting_date", "mk.d"),
            ("object_id", "mk.ob"),
            ("request_id", "NULL"),
        ],
    )
    .await;
    run(
        c,
        format!("INSERT INTO voucher SELECT {t_voucher} FROM mk JOIN voucher x ON x.id = mk.src"),
    )
    .await;
    let own: [(&str, Vec<(&str, &str)>); 5] = [
        (
            "trade_doc",
            vec![
                ("partner_id", "mk.ob"),
                ("doc_date", "mk.d"),
                ("invoice_no", "'H' || mk.i"),
            ],
        ),
        (
            "trade_line",
            vec![(
                "description",
                "CASE WHEN x.item_code = '' THEN 'Cước Internet số ' || (mk.i % 400) ELSE x.description END",
            )],
        ),
        (
            "invoice_line",
            vec![
                ("number", "'' || mk.i"),
                ("invoice_date", "mk.d"),
                ("party_tax_code", "mk.tax"),
            ],
        ),
        ("voucher_line", vec![("credit_object", "mk.ob")]),
        (
            "trade_input",
            vec![("input", "json_set(x.input, '$.date', mk.d)")],
        ),
    ];
    for (table, mut set) in own {
        set.push(("voucher_id", "mk.id"));
        let list = cols(c, table, "x.", &set).await;
        run(
            c,
            format!(
                "INSERT INTO {table} SELECT {list} FROM mk JOIN {table} x ON x.voucher_id = mk.src"
            ),
        )
        .await;
    }
    run(c, "ANALYZE".into()).await;
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM trade_doc")
        .fetch_one(&mut *c)
        .await
        .unwrap();
    println!("nạp {n} phiếu: {:?}", t.elapsed());

    let ask = |tax: &str, lines: usize| {
        let rows: Vec<Value> = (0..lines)
            .map(|k| {
                let name = if k % 2 == 0 { format!("Cước Internet số {}", k * 2) } else { "Cáp mạng loại 6".to_owned() };
                json!({ "mhhdvu": "", "ten": name, "dvtinh": "mét", "sluong": 1.0, "dgia": 5000, "thtien": 5000, "ltsuat": "10%", "tthue": 500, "tchat": 1 })
            })
            .collect();
        let net = 5000 * lines as i64;
        json!({ "invoice": { "direction": "purchase", "source": "gdt", "portal": "standard", "seller_tax_code": tax, "form_no": "1", "series": "C26TZZ", "number": "999999",
            "issue_date": "2026-12-20", "party_name": "Nhà cung cấp", "party_tax_code": tax, "net_amount": net, "vat_amount": net / 10, "gross_amount": net * 11 / 10, "invoice_status": "1",
            "detail": { "nbmst": tax, "nbten": "Nhà cung cấp", "nmmst": "0101234567", "nmten": "ACME", "khmshdon": 1, "khhdon": "C26TZZ", "shdon": "999999", "tdlap": "2026-12-20T00:00:00Z",
                "dvtte": "VND", "tgtcthue": net, "tgtthue": net / 10, "tgtttbso": net * 11 / 10, "hdhhdvu": rows } } })
    };
    let mut slow = 0.0f64;
    for (who, tax, lines) in [
        ("nhiều phiếu nhất", "0100000001", 1),
        ("nhiều phiếu nhất", "0100000001", 30),
        ("thường", "0100000008", 5),
        ("mới", "0109999999", 5),
    ] {
        api.ok("POST", "/api/v1/gdt/suggest", Some(ask(tax, lines)))
            .await;
        let t = Instant::now();
        let v = api
            .ok("POST", "/api/v1/gdt/suggest", Some(ask(tax, lines)))
            .await;
        let s = t.elapsed().as_secs_f64();
        slow = slow.max(s);
        println!(
            "NCC {who}, {lines} dòng: {:.0} ms, {} phiếu cùng NCC",
            s * 1000.0,
            v["vouchers"]
        );
    }
    let many: Vec<Value> = (1..=2000)
        .map(|i| json!({ "direction": "purchase", "source": "gdt", "portal": "standard", "seller_tax_code": format!("01{:08}", 1 + i % SUPPLIERS), "form_no": "1", "series": "C26TAA", "number": format!("{i}"), "issue_date": "2026-01-10" }))
        .collect();
    let t = Instant::now();
    api.ok(
        "POST",
        "/api/v1/gdt/booked",
        Some(json!({ "direction": "purchase", "keys": many })),
    )
    .await;
    let booked = t.elapsed().as_secs_f64();
    println!("đánh dấu 2.000 hóa đơn: {:.0} ms", booked * 1000.0);
    if !cfg!(debug_assertions) {
        assert!(slow < 0.5, "gợi ý {slow} giây");
        assert!(booked < 1.0, "đánh dấu {booked} giây");
    }
}

async fn cols(c: &mut SqliteConnection, table: &str, prefix: &str, set: &[(&str, &str)]) -> String {
    let names: Vec<String> = sqlx::query_scalar(AssertSqlSafe(format!(
        "SELECT name FROM pragma_table_info('{table}') ORDER BY cid"
    )))
    .fetch_all(c)
    .await
    .unwrap();
    names
        .iter()
        .map(|n| {
            set.iter()
                .find(|(k, _)| k == n)
                .map_or_else(|| format!("{prefix}{n}"), |(_, v)| (*v).to_owned())
        })
        .collect::<Vec<_>>()
        .join(", ")
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "cần VAB_DIEN_LAI=<bản sao tệp .vab>"]
async fn replaying_real_vouchers_never_fills_a_wrong_cell() {
    let Ok(src) = std::env::var("VAB_DIEN_LAI") else {
        return;
    };
    let dir = vab_testkit::temp_dir("dien_lai");
    let file = dir.join("ban-sao.vab");
    std::fs::copy(&src, &file).unwrap();
    let db = Db::open_file(&file).await.unwrap();
    let c = &mut open(&file).await;
    let docs: Vec<(Vec<u8>, String, String, String, String, String)> = sqlx::query_as(
        "SELECT v.id, v.voucher_no, t.doc_date, o.tax_code, o.name, i.input FROM trade_doc t JOIN voucher v ON v.id = t.voucher_id \
         JOIN accounting_object o ON o.id = t.partner_id JOIN trade_input i ON i.voucher_id = v.id \
         WHERE t.kind = 'purchase' AND v.status = 'posted' AND v.reversed_by IS NULL AND v.reversal_of IS NULL ORDER BY t.doc_date, v.created_at",
    )
    .fetch_all(&mut *c)
    .await
    .unwrap();
    run(
        c,
        "CREATE TEMP TABLE keep AS SELECT id, posting_date FROM voucher WHERE status = 'posted'"
            .into(),
    )
    .await;
    run(
        c,
        "UPDATE voucher SET status = 'draft' WHERE status = 'posted'".into(),
    )
    .await;
    let actor = Actor::new(
        UserId::new(),
        "dien-lai",
        true,
        true,
        std::collections::HashMap::new(),
    );
    let mut seen: BTreeMap<(String, String), [usize; 3]> = BTreeMap::new();
    let (mut lines, mut any, mut wrong) = (0, 0, Vec::new());
    for (id, no, date, tax, name, input) in &docs {
        sqlx::query("UPDATE voucher SET status = 'posted' WHERE id IN (SELECT id FROM keep WHERE posting_date < ?1)").bind(date).execute(&mut *c).await.unwrap();
        let t: TradeInput = serde_json::from_str(input).unwrap();
        let ask = SuggestQuery {
            seller_tax_code: tax.clone(),
            seller_name: name.clone(),
            series: "DIENLAI".into(),
            number: "0".into(),
            date: date.clone(),
            lines: t.lines.iter().map(new_line).collect(),
            ..SuggestQuery::default()
        };
        let a = db.trade().purchase_suggest(&actor, &ask).await.unwrap();
        for (l, s) in t.lines.iter().zip(&a.lines) {
            lines += 1;
            any += usize::from(!s.fields.is_empty());
            for f in &s.fields {
                let truth = match f.field.as_str() {
                    "item" => l.item.clone().unwrap_or_default(),
                    "mode" => {
                        if l.item.is_none() {
                            "none".into()
                        } else {
                            l.mode.clone().unwrap_or_else(|| "stock".into())
                        }
                    }
                    "warehouse" => l.warehouse.clone().unwrap_or_default(),
                    "account" => l.account.clone().unwrap_or_default(),
                    "department" => l.dims.department.clone().unwrap_or_default(),
                    "expense_item" => l.dims.expense_item.clone().unwrap_or_default(),
                    _ => continue,
                };
                let ok = f.options.first().is_some_and(|o| o.value == truth);
                let e = seen.entry((f.field.clone(), f.label.clone())).or_default();
                e[0] += 1;
                e[1] += usize::from(ok);
                if f.prefill && !ok {
                    e[2] += 1;
                    wrong.push(format!("{no} dòng {} ô {}", s.line_no, f.field));
                }
            }
        }
        sqlx::query("UPDATE voucher SET status = 'posted' WHERE id = ?1")
            .bind(id)
            .execute(&mut *c)
            .await
            .unwrap();
    }
    println!(
        "DIỄN LẠI: {} phiếu mua, {lines} dòng, {any} dòng có gợi ý",
        docs.len()
    );
    for ((f, l), [n, ok, bad]) in &seen {
        println!("  {f:<13} {l:<11} có {n}, trùng {ok}, điền sẵn sai {bad}");
    }
    println!("  ô điền sẵn sai: {wrong:?}");
    assert!(
        wrong.is_empty(),
        "có ô điền sẵn sai: đưa bản này lên thì đặt mức Chỉ hiện"
    );
}

fn new_line(l: &vab_app::trade::TradeLine) -> NewLine {
    let num = |s: &Option<String>| s.as_deref().and_then(|x| x.parse().ok()).unwrap_or(0.0);
    let s = l.seller.clone().unwrap_or_default();
    let or = |a: String, b: String| if a.is_empty() { b } else { a };
    NewLine {
        code: s.code,
        name: or(s.name, l.description.clone()),
        unit: or(s.unit, l.unit.clone().unwrap_or_default()),
        qty: num(&l.qty),
        unit_price: num(&l.unit_price),
        amount: l.amount,
        discount: l.discount.unwrap_or(0),
        vat_code: l.vat_code.clone().unwrap_or_default(),
        ..NewLine::default()
    }
}
