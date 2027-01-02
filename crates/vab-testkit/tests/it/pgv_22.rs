use crate::common::Api;
use axum::http::StatusCode;
use serde_json::{Value, json};
use sqlx::ConnectOptions;
use sqlx::sqlite::SqliteConnectOptions;
use std::path::{Path, PathBuf};
use time::macros::date;
use vab_app::stock::{NewStockItemInput, NewWarehouseInput, StockReceiptInput};
use vab_store_sqlite::{Db, data_path};
use vab_testkit::*;

async fn run(db: &Db, sql: &'static str) {
    let mut c = db.write_conn().await.expect("conn");
    sqlx::query(sql)
        .execute(&mut *c)
        .await
        .unwrap_or_else(|e| panic!("{sql}: {e}"));
}

async fn refused(db: &Db, sql: &'static str, mark: &str) {
    let mut c = db.write_conn().await.expect("conn");
    match sqlx::query(sql).execute(&mut *c).await {
        Ok(_) => panic!("phải bị từ chối: {sql}"),
        Err(e) => assert!(e.to_string().contains(mark), "{sql}: {e}"),
    }
}

async fn count(db: &Db, sql: &'static str) -> i64 {
    let mut c = db.write_conn().await.expect("conn");
    sqlx::query_scalar(sql)
        .fetch_one(&mut *c)
        .await
        .unwrap_or_else(|e| panic!("{sql}: {e}"))
}

async fn post(env: &TestEnv, d: time::Date, debit: &str, credit: &str, amount: i64) {
    env.db
        .save_and_post(
            &env.admin,
            &voucher("PKT", d, vec![line(debit, credit, amount)]),
            None,
        )
        .await
        .expect("voucher");
}

async fn lock_first_period(env: &TestEnv) {
    let periods = env
        .db
        .catalog_ops()
        .list_periods(&env.admin)
        .await
        .expect("periods");
    env.db
        .catalog_ops()
        .lock_period(&env.admin, periods[0].id)
        .await
        .expect("lock");
}

const RAW_JAN: &str = "INSERT INTO ledger_entry (id, entry_no, kind, period_id, posting_date, source, source_key, posted_by, posted_at) \
    SELECT x'f1', (SELECT MAX(entry_no) + 1 FROM ledger_entry), 'normal', (SELECT id FROM period WHERE start_date = '2026-01-01'), \
    '2026-01-10', 'raw', 'jan', posted_by, posted_at FROM ledger_entry LIMIT 1";
const RAW_FEB: &str = "INSERT INTO ledger_entry (id, entry_no, kind, period_id, posting_date, source, source_key, posted_by, posted_at) \
    SELECT x'f2', (SELECT MAX(entry_no) + 1 FROM ledger_entry), 'normal', (SELECT id FROM period WHERE start_date = '2026-02-01'), \
    '2026-02-10', 'raw', 'feb', posted_by, posted_at FROM ledger_entry LIMIT 1";

#[tokio::test]
async fn data_005_database_refuses_an_unbalanced_entry_and_new_lines_on_a_closed_one() {
    let env = env().await;
    post(&env, date!(2026 - 01 - 05), "112", "4118", 1_000).await;
    let db = &env.db;
    run(db, RAW_FEB).await;
    refused(
        db,
        "UPDATE ledger_entry SET sealed = 1 WHERE id = x'f2'",
        "ledger_unbalanced",
    )
    .await;
    run(db, "INSERT INTO ledger_line (entry_id, line_no, account_id, side, amount) SELECT x'f2', 1, id, 'D', 5 FROM account WHERE code = '112'").await;
    run(db, "INSERT INTO ledger_line (entry_id, line_no, account_id, side, amount) SELECT x'f2', 2, id, 'C', 4 FROM account WHERE code = '4118'").await;
    refused(
        db,
        "UPDATE ledger_entry SET sealed = 1 WHERE id = x'f2'",
        "ledger_unbalanced",
    )
    .await;
    refused(
        db,
        "INSERT INTO ledger_line (entry_id, line_no, account_id, side, amount) \
         SELECT e.id, 9, a.id, 'D', 5 FROM ledger_entry e, account a WHERE e.entry_no = 1 AND a.code = '112'",
        "ledger_unbalanced",
    )
    .await;
    refused(
        db,
        "UPDATE ledger_entry SET sealed = 0 WHERE entry_no = 1",
        "ledger_",
    )
    .await;
    refused(
        db,
        "INSERT INTO ledger_entry (id, entry_no, kind, period_id, posting_date, source, source_key, posted_by, posted_at, sealed) \
         SELECT x'f3', 99, 'normal', period_id, posting_date, 'raw', 'sealed', posted_by, posted_at, 1 FROM ledger_entry LIMIT 1",
        "ledger_unbalanced",
    )
    .await;
}

#[tokio::test]
async fn data_005_database_refuses_writes_into_a_locked_period_or_closed_year() {
    let env = env().await;
    post(&env, date!(2026 - 01 - 05), "112", "4118", 1_000).await;
    lock_first_period(&env).await;
    let db = &env.db;
    refused(db, RAW_JAN, "period_closed").await;
    refused(
        db,
        "UPDATE ledger_entry SET voided = 1 WHERE entry_no = 1",
        "period_closed",
    )
    .await;
    refused(
        db,
        "INSERT INTO ledger_entry (id, entry_no, kind, period_id, posting_date, source, source_key, posted_by, posted_at) \
         SELECT x'f4', 99, 'normal', (SELECT id FROM period WHERE start_date = '2026-02-01'), '2026-01-20', 'raw', 'x', posted_by, posted_at \
         FROM ledger_entry LIMIT 1",
        "period_closed",
    )
    .await;
    run(db, "UPDATE fiscal_year SET closed = 1").await;
    refused(db, RAW_FEB, "period_closed").await;
}

#[tokio::test]
async fn data_005_database_honours_the_lock_date_inside_a_period() {
    let env = env().await;
    post(&env, date!(2026 - 01 - 05), "112", "4118", 1_000).await;
    env.db
        .catalog_ops()
        .lock_to_date(&env.admin, date!(2026 - 03 - 15), "kiểm thử")
        .await
        .expect("lock date");
    refused(
        &env.db,
        "INSERT INTO ledger_entry (id, entry_no, kind, period_id, posting_date, source, source_key, posted_by, posted_at) \
         SELECT x'f5', 99, 'normal', (SELECT id FROM period WHERE start_date = '2026-03-01'), '2026-03-15', 'raw', 'in', posted_by, posted_at \
         FROM ledger_entry LIMIT 1",
        "period_closed",
    )
    .await;
    post(&env, date!(2026 - 03 - 16), "112", "4118", 2_000).await;
    env.verify_clean().await;
}

#[tokio::test]
async fn data_005_database_refuses_stock_changes_in_a_locked_period() {
    let env = env().await;
    let st = env.db.stock();
    st.add_warehouse(
        &env.admin,
        &NewWarehouseInput {
            code: "K1".into(),
            name: "Kho".into(),
        },
    )
    .await
    .expect("warehouse");
    st.add_stock_item(
        &env.admin,
        &NewStockItemInput {
            code: "H1".into(),
            name: "Hàng".into(),
            unit: "cái".into(),
            method: "moving_average".into(),
            inventory_account: "156".into(),
            cogs_account: "632".into(),
        },
    )
    .await
    .expect("item");
    for date in ["2026-01-05", "2026-02-05"] {
        let input: StockReceiptInput = serde_json::from_value(json!({
            "item": "H1", "warehouse": "K1", "date": date, "qty": "10", "amount": 1_000_000, "counter_account": "112"
        }))
        .expect("input");
        st.stock_receipt(&env.admin, &input, None)
            .await
            .expect("receipt");
    }
    lock_first_period(&env).await;
    let db = &env.db;
    for sql in [
        "UPDATE stock_move SET amount = amount + 1 WHERE move_date = '2026-01-05'",
        "UPDATE stock_move SET qty = '11' WHERE move_date = '2026-01-05'",
        "UPDATE stock_move SET move_date = '2026-02-05' WHERE move_date = '2026-01-05'",
        "UPDATE stock_move SET move_date = '2026-01-05' WHERE move_date = '2026-02-05'",
        "DELETE FROM stock_move WHERE move_date = '2026-01-05'",
        "INSERT INTO stock_move (item_id, warehouse_id, move_date, kind, qty, amount, memo, created_by, created_at, inventory_account) \
         SELECT item_id, warehouse_id, '2026-01-10', kind, qty, amount, '', created_by, created_at, inventory_account FROM stock_move LIMIT 1",
    ] {
        refused(db, sql, "period_closed").await;
    }
    run(
        db,
        "UPDATE stock_move SET lot_no = 'L1' WHERE move_date = '2026-01-05'",
    )
    .await;
    run(
        db,
        "UPDATE stock_move SET amount = amount + 1 WHERE move_date = '2026-02-05'",
    )
    .await;
}

#[tokio::test]
async fn data_005_every_posted_entry_is_sealed_and_verify_reports_one_that_is_not() {
    let env = env().await;
    post(&env, date!(2026 - 01 - 05), "112", "4118", 1_000).await;
    assert_eq!(
        count(
            &env.db,
            "SELECT COUNT(*) FROM ledger_entry WHERE sealed = 1"
        )
        .await,
        1
    );
    env.verify_clean().await;
    run(&env.db, RAW_FEB).await;
    let r = env.db.verify().await.expect("verify");
    assert!(
        r.issues.iter().any(|i| i.contains("chưa được đóng")),
        "{:?}",
        r.issues
    );
    run(&env.db, "DROP TRIGGER ledger_entry_period_i").await;
    let r = env.db.verify().await.expect("verify");
    assert!(
        r.issues.iter().any(|i| i.contains("ledger_entry_period_i")),
        "{:?}",
        r.issues
    );
}

fn data_dir(tag: &str) -> PathBuf {
    let d = temp_dir(tag).join("data");
    std::fs::create_dir_all(&d).expect("data dir");
    d
}

async fn old_file(dir: &Path, version: i64, debit: i64, credit: i64) -> PathBuf {
    let path = dir.join(format!("v{version}-{debit}-{credit}.vab"));
    let db = Db::create_file_at_version(&path, version)
        .await
        .expect("old file");
    db.close().await;
    let mut c = SqliteConnectOptions::new()
        .filename(&path)
        .foreign_keys(false)
        .connect()
        .await
        .expect("open");
    sqlx::query(
        "INSERT INTO ledger_entry (id, entry_no, kind, period_id, posting_date, source, source_key, posted_by, posted_at) \
         VALUES (x'0a', 1, 'normal', x'ff', '2026-01-05', 't', 'a', x'ff', '2026-01-05T00:00:00Z')",
    )
    .execute(&mut c)
    .await
    .expect("entry");
    sqlx::query(
        "INSERT INTO ledger_line (entry_id, line_no, account_id, side, amount) VALUES (x'0a', 1, x'ee', 'D', ?1), (x'0a', 2, x'ee', 'C', ?2)",
    )
    .bind(debit)
    .bind(credit)
    .execute(&mut c)
    .await
    .expect("lines");
    sqlx::Connection::close(c).await.expect("close");
    path
}

#[tokio::test]
async fn data_005_upgrade_seals_old_entries() {
    let dir = data_dir("pgv22-up");
    for version in [1, 30, 57, 67, 71] {
        let path = old_file(&dir, version, 5, 5).await;
        let db = Db::open_file(&path)
            .await
            .unwrap_or_else(|e| panic!("{version}: {e:?}"));
        assert_eq!(
            count(&db, "SELECT COUNT(*) FROM ledger_entry WHERE sealed = 1").await,
            1,
            "{version}"
        );
        refused(
            &db,
            "INSERT INTO ledger_line (entry_id, line_no, account_id, side, amount) VALUES (x'0a', 3, x'ee', 'D', 1)",
            "ledger_unbalanced",
        )
        .await;
        db.close().await;
    }
}

#[tokio::test]
async fn data_005_upgrade_stops_on_an_unbalanced_entry_and_leaves_the_file() {
    let dir = data_dir("pgv22-stop");
    let path = old_file(&dir, 71, 5, 4).await;
    let e = Db::open_file(&path)
        .await
        .map(|_| ())
        .expect_err("must stop");
    assert_eq!(e.code, "unbalanced", "{e:?}");
    assert!(e.message_vi.contains("số 1"), "{}", e.message_vi);
    let mut c = SqliteConnectOptions::new()
        .filename(&path)
        .connect()
        .await
        .expect("open");
    let v: String = sqlx::query_scalar("SELECT value FROM meta WHERE key = 'schema_version'")
        .fetch_one(&mut c)
        .await
        .expect("version");
    assert_eq!(v, "71");
}

struct Web {
    api: Api,
    dir: PathBuf,
}

impl Web {
    async fn new(tag: &str) -> Web {
        let (api, dir, _) = Api::setup_dirs(tag).await;
        Web { api, dir }
    }

    async fn ok(&self, method: &str, path: &str, body: Value) -> Value {
        let body = (!body.is_null()).then_some(body);
        self.api.ok(method, &format!("/api/v1{path}"), body).await
    }

    async fn send(&self, method: &str, path: &str, body: Value) -> (StatusCode, Value) {
        self.api
            .json(method, &format!("/api/v1{path}"), Some(body))
            .await
    }

    async fn account(&self, code: &str) -> Value {
        let list = self.ok("GET", "/accounts", Value::Null).await;
        list.as_array()
            .expect("accounts")
            .iter()
            .find(|a| a["code"] == code)
            .unwrap_or_else(|| panic!("no account {code}"))["id"]
            .clone()
    }

    fn entry(date: &str, debit: &str, credit: &str, amount: i64) -> Value {
        json!({ "voucher_type": "PKT", "voucher_date": date, "posting_date": date, "memo": "kiểm thử",
                "lines": [{ "debit_code": debit, "credit_code": credit, "amount": amount }] })
    }

    async fn book(&self, date: &str, debit: &str, credit: &str, amount: i64) {
        self.ok(
            "POST",
            "/vouchers/save-and-post",
            Self::entry(date, debit, credit, amount),
        )
        .await;
    }

    async fn control_cash(&self) {
        self.ok(
            "PUT",
            "/settings/cash-control",
            json!({ "block_negative_cash": true }),
        )
        .await;
    }

    async fn object(&self, code: &str, kind: &str) -> Value {
        self.ok(
            "POST",
            "/objects",
            json!({ "code": code, "name": format!("Đối tượng {code}"), "kind": kind, "tax_code": "0101234567", "address": "" }),
        )
        .await["id"]
            .clone()
    }
}

fn assert_cash(answer: &(StatusCode, Value), words: &[&str]) {
    let (status, body) = answer;
    assert_eq!(*status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["code"], "cash_negative", "{body}");
    let text = body.to_string();
    for w in words {
        assert!(text.contains(w), "thiếu {w}: {text}");
    }
}

#[tokio::test]
async fn gl_006_entering_the_opening_again_checks_only_the_final_cash() {
    let s = Web::new("pgv22-gl6a").await;
    let cash = s.account("111").await;
    let capital = s.account("4118").await;
    let opening = |amount: i64| {
        json!({ "replace": "all", "reason": "sửa số dư đầu", "lines": [
            { "account": cash, "side": "debit", "amount": amount },
            { "account": capital, "side": "credit", "amount": amount }] })
    };
    s.ok("POST", "/opening", opening(100_000_000)).await;
    s.book("2026-01-05", "6428", "111", 10_000_000).await;
    s.control_cash().await;
    s.ok("POST", "/opening", opening(120_000_000)).await;
    let r = s.send("POST", "/opening", opening(5_000_000)).await;
    assert_cash(&r, &["5000000"]);
}

#[tokio::test]
async fn gl_006_editing_a_posted_cash_sale_checks_only_the_final_cash() {
    let s = Web::new("pgv22-gl6b").await;
    s.object("KH1", "customer").await;
    let sale = s
        .ok(
            "POST",
            "/trade/sales",
            json!({ "date": "2026-03-10", "partner": "KH1", "settlement": "cash",
                    "invoice": { "form_no": "1", "series": "C26TBB", "number": "0000001", "date": "2026-03-10" },
                    "lines": [{ "description": "Dịch vụ", "amount": 5_000_000, "vat_code": "10" }] }),
        )
        .await;
    let id = sale["voucher_id"].as_str().expect("voucher").to_owned();
    s.book("2026-03-11", "6428", "111", 5_500_000).await;
    s.control_cash().await;
    let path = format!("/trade/documents/{id}");
    let mut input = s.ok("GET", &format!("{path}/input"), Value::Null).await;
    input["memo"] = json!("sửa diễn giải");
    s.ok("PUT", &path, input).await;
    let mut less = s.ok("GET", &format!("{path}/input"), Value::Null).await;
    less["lines"][0]["amount"] = json!(4_000_000);
    less["lines"][0]["vat_amount"] = Value::Null;
    let r = s.send("PUT", &path, less).await;
    assert_cash(&r, &["1100000"]);
    let r = s
        .send(
            "POST",
            &format!("/trade/documents/{id}/unpost"),
            json!({ "reason": "thử" }),
        )
        .await;
    assert_ne!(r.0, StatusCode::OK, "{}", r.1);
}

#[tokio::test]
async fn gl_007_each_cash_account_is_checked_on_its_own() {
    let s = Web::new("pgv22-gl7").await;
    let cash = s.account("111").await;
    for code in ["1111", "1112"] {
        s.ok(
            "POST",
            "/accounts",
            json!({ "code": code, "name": format!("Quỹ {code}"), "parent": cash }),
        )
        .await;
    }
    s.control_cash().await;
    s.book("2026-01-02", "1112", "4118", 100_000_000).await;
    s.book("2026-01-02", "1111", "4118", 5_000_000).await;
    let r = s
        .send(
            "POST",
            "/vouchers/save-and-post",
            Web::entry("2026-01-03", "6428", "1111", 50_000_000),
        )
        .await;
    assert_cash(&r, &["1111", "45000000", "2026-01-03"]);
    s.book("2026-01-03", "1111", "1112", 45_000_000).await;
    s.book("2026-01-04", "6428", "1111", 50_000_000).await;
    s.book("2026-01-05", "6428", "1112", 55_000_000).await;
}

async fn warnings(s: &Web) -> Vec<String> {
    let v = s.ok("GET", "/system/verify", Value::Null).await;
    assert_eq!(v["ok"], json!(true), "{v}");
    v["warnings"]
        .as_array()
        .unwrap_or_else(|| panic!("không có warnings: {v}"))
        .iter()
        .map(|w| w.as_str().expect("chữ").to_owned())
        .collect()
}

#[tokio::test]
async fn stock_014_verify_reports_stock_that_disagrees_with_the_ledger() {
    let s = Web::new("pgv22-st14").await;
    s.ok(
        "POST",
        "/stock/warehouses",
        json!({ "code": "K1", "name": "Kho" }),
    )
    .await;
    s.ok(
        "POST",
        "/stock/items",
        json!({ "code": "H1", "name": "Hàng", "unit": "cái", "inventory_account": "156" }),
    )
    .await;
    s.ok(
        "POST",
        "/stock/receipts",
        json!({ "item": "H1", "warehouse": "K1", "date": "2026-01-05", "qty": "10", "amount": 1_000_000, "counter_account": "112" }),
    )
    .await;
    assert_eq!(warnings(&s).await, Vec::<String>::new());
    s.book("2026-01-06", "156", "112", 500).await;
    let w = warnings(&s).await;
    assert!(
        w.len() == 1 && w[0].contains("156") && w[0].contains("500"),
        "{w:?}"
    );
}

#[tokio::test]
async fn trade_011_verify_reports_offsets_larger_than_the_document() {
    let s = Web::new("pgv22-tr11").await;
    let customer = s.object("KH1", "customer").await;
    for (ty, date, debit, credit) in [
        ("PKT", "2026-01-05", "131", "511"),
        ("PT", "2026-01-10", "111", "131"),
    ] {
        let mut body = Web::entry(date, debit, credit, 1_000_000);
        body["voucher_type"] = json!(ty);
        body["object_id"] = customer.clone();
        let side = if debit == "131" {
            "debit_object"
        } else {
            "credit_object"
        };
        body["lines"][0][side] = customer.clone();
        s.ok("POST", "/vouchers/save-and-post", body).await;
    }
    s.ok(
        "POST",
        "/partners/offsets",
        json!({ "account": "131", "object_code": "KH1", "date": "2026-01-31", "auto": true }),
    )
    .await;
    assert_eq!(warnings(&s).await, Vec::<String>::new());
    let db = Db::open_file(&data_path(&s.dir, "acme"))
        .await
        .expect("file");
    run(
        &db,
        "INSERT INTO debt_offset (account, object_code, raise_ref, settle_ref, amount, offset_date, created_by, created_at) \
         SELECT account, object_code, raise_ref, settle_ref, amount, offset_date, created_by, created_at FROM debt_offset",
    )
    .await;
    db.close().await;
    let w = warnings(&s).await;
    assert!(
        !w.is_empty()
            && w.iter()
                .all(|x| x.contains("Đối trừ vượt") && x.contains("KH1")),
        "{w:?}"
    );
}
