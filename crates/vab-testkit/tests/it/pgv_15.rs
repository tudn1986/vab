mod danh_muc;
mod gia_von;

use crate::common::Api;
use axum::http::StatusCode;
use serde_json::{Value, json};
use vab_testkit::*;

struct S {
    env: TestEnv,
    api: Api,
}

fn code(v: &Value) -> &str {
    v["code"].as_str().unwrap_or_default()
}

fn says(v: &Value) -> &str {
    v["message_vi"].as_str().unwrap_or_default()
}

async fn setup() -> S {
    let env = env().await;
    let state = vab_api::AppState::new(&env.dir);
    state.insert("test", env.db.clone()).await;
    let api = Api {
        app: vab_api::router(state),
        token: format!("test~{}", env.admin_token),
    };
    let s = S { env, api };
    for w in ["K1", "K2"] {
        s.ok(
            "POST",
            "/stock/warehouses",
            json!({ "code": w, "name": format!("Kho {w}") }),
        )
        .await;
    }
    s
}

impl S {
    async fn call(&self, method: &str, path: &str, body: Value) -> (StatusCode, Value) {
        let body = (!body.is_null()).then_some(body);
        self.api.json(method, &format!("/api/v1{path}"), body).await
    }

    async fn ok(&self, method: &str, path: &str, body: Value) -> Value {
        let (s, v) = self.call(method, path, body).await;
        assert!(s.is_success(), "{method} {path}: {s} {v}");
        v
    }

    async fn refused(
        &self,
        method: &str,
        path: &str,
        body: Value,
        status: u16,
        want: &str,
    ) -> String {
        let (s, v) = self.call(method, path, body).await;
        assert_eq!(
            (s.as_u16(), code(&v)),
            (status, want),
            "{method} {path}: {v}"
        );
        says(&v).to_owned()
    }

    async fn item(&self, code: &str, method: &str, account: &str) {
        self.ok(
            "POST",
            "/stock/items",
            json!({ "code": code, "name": format!("Hàng {code}"), "unit": "cái", "method": method,
                    "inventory_account": account, "cogs_account": "632" }),
        )
        .await;
    }

    async fn receive(&self, item: &str, wh: &str, date: &str, qty: &str, amount: i64) -> i64 {
        let v = self
            .ok(
                "POST",
                "/stock/receipts",
                json!({ "item": item, "warehouse": wh, "date": date, "qty": qty, "amount": amount,
                        "counter_account": "111", "memo": "" }),
            )
            .await;
        v["id"].as_i64().unwrap()
    }

    fn issue_body(item: &str, wh: &str, date: &str, qty: &str) -> Value {
        json!({ "item": item, "warehouse": wh, "date": date, "qty": qty, "memo": "" })
    }

    async fn issue(&self, item: &str, wh: &str, date: &str, qty: &str) -> i64 {
        let v = self
            .ok("POST", "/stock/issues", S::issue_body(item, wh, date, qty))
            .await;
        v["id"].as_i64().unwrap()
    }

    fn move_body(item: &str, from: &str, to: &str, date: &str, qty: &str) -> Value {
        json!({ "item": item, "from_warehouse": from, "to_warehouse": to, "date": date, "qty": qty, "memo": "" })
    }

    async fn transfer(&self, item: &str, from: &str, to: &str, date: &str, qty: &str) -> i64 {
        let v = self
            .ok(
                "POST",
                "/stock/transfers",
                S::move_body(item, from, to, date, qty),
            )
            .await;
        v["out_move_id"].as_i64().unwrap()
    }

    async fn cost(&self, to: &str) -> (StatusCode, Value) {
        self.call("POST", "/stock/costing", json!({ "to": to }))
            .await
    }

    fn doc(kind: &str, reason: &str, date: &str, account: &str, lines: Value) -> Value {
        json!({ "kind": kind, "reason": reason, "date": date, "warehouse": "K1", "account": account,
                "post": true, "lines": lines })
    }

    async fn lock(&self, month: u8) {
        let p = self
            .env
            .db
            .catalog_ops()
            .list_periods(&self.env.admin)
            .await
            .expect("periods")
            .into_iter()
            .find(|p| p.number == month && p.start.year() == 2026)
            .expect("period");
        self.env
            .db
            .catalog_ops()
            .lock_period(&self.env.admin, p.id)
            .await
            .unwrap_or_else(|e| panic!("khóa tháng {month}: {e:?}"));
    }

    async fn moves_to(&self, to: &str) -> Vec<String> {
        let mut c = self.env.db.write_conn().await.expect("conn");
        sqlx::query_scalar(
            "SELECT id || '|' || move_date || '|' || kind || '|' || qty || '|' || COALESCE(amount, '-') || '|' || \
             COALESCE(inventory_account, '-') || '|' || COALESCE(debit_account, '-') || '|' || COALESCE(HEX(costed_voucher_id), '-') \
             FROM stock_move WHERE move_date <= ?1 ORDER BY id",
        )
        .bind(to)
        .fetch_all(&mut *c)
        .await
        .expect("moves")
    }

    async fn count(&self, sql: &'static str) -> i64 {
        let mut c = self.env.db.write_conn().await.expect("conn");
        sqlx::query_scalar(sql).fetch_one(&mut *c).await.expect(sql)
    }

    async fn run_sql(&self, sql: &'static str) {
        let mut c = self.env.db.write_conn().await.expect("conn");
        sqlx::query(sql).execute(&mut *c).await.expect(sql);
    }

    async fn net(&self, account: &str) -> i64 {
        self.env.nets().await.get(account).copied().unwrap_or(0)
    }

    async fn on_hand(&self, item: &str, wh: &str) -> f64 {
        let v = self
            .ok(
                "GET",
                &format!("/stock/summary?from=2026-01-01&to=2026-12-31&item={item}&warehouse={wh}"),
                Value::Null,
            )
            .await;
        v.as_array()
            .unwrap()
            .iter()
            .map(|r| r["closing_qty"].as_str().unwrap().parse::<f64>().unwrap())
            .sum()
    }
}

#[tokio::test]
async fn stock_009_every_stock_route_refuses_a_locked_period() {
    let s = setup().await;
    for i in ["H1", "H2", "LK1", "TP"] {
        s.item(i, "moving_average", "156").await;
    }
    for i in ["H1", "H2", "LK1"] {
        s.receive(i, "K1", "2026-01-05", "100", 10_000_000).await;
    }
    let issue = s.issue("H1", "K1", "2026-01-06", "1").await;
    let transfer = s.transfer("H1", "K1", "K2", "2026-01-06", "1").await;
    let receipt = s.receive("H1", "K2", "2026-01-07", "5", 500_000).await;
    let asm = |date: &str| {
        json!({ "kind": "assemble", "date": date, "memo": "",
                "inputs": [{ "item": "LK1", "warehouse": "K1", "qty": "1" }],
                "outputs": [{ "item": "TP", "warehouse": "K1", "qty": "1" }] })
    };
    let open_asm = s.ok("POST", "/assemblies", asm("2026-01-08")).await["id"].clone();
    let short = |date: &str| json!({ "item": "LK1", "warehouse": "K1", "date": date, "counted_qty": "98", "memo": "" });
    let taken = s.ok("POST", "/stock/stocktakes", short("2026-01-20")).await["id"].clone();
    let slip = |kind: &str, reason: &str, date: &str| {
        S::doc(
            kind,
            reason,
            date,
            "632",
            json!([{ "item": "H1", "qty": "1" }]),
        )
    };
    let doc = s
        .ok(
            "POST",
            "/stock/docs",
            slip("issue", "XK_KHAC", "2026-01-09"),
        )
        .await["id"]
        .clone();
    let count = |date: &str| {
        json!({ "date": date, "warehouse": "K2", "purpose": "", "conclusion": "", "members": [],
                "lines": [{ "item": "H1", "counted_qty": "5", "poor_qty": "0", "lost_qty": "0", "note": "" }] })
    };
    let counted = s.ok("POST", "/stock/counts", count("2026-01-25")).await["id"].clone();
    s.ok(
        "POST",
        &format!("/stock/counts/{counted}/process"),
        json!({}),
    )
    .await;
    s.lock(1).await;

    let d = "2026-01-28";
    let why = json!({ "reason": "thử" });
    let lines = json!([{ "item": "H1", "qty": "1", "memo": "" }]);
    let routes: Vec<(&str, String, Value)> = vec![
        (
            "POST",
            "/stock/issues".into(),
            S::issue_body("H1", "K1", d, "1"),
        ),
        (
            "POST",
            "/stock/transfers".into(),
            S::move_body("H1", "K1", "K2", d, "1"),
        ),
        (
            "POST",
            "/stock/slips/issue".into(),
            json!({ "warehouse": "K1", "date": d, "memo": "", "lines": lines }),
        ),
        (
            "POST",
            "/stock/slips/transfer".into(),
            json!({ "from_warehouse": "K1", "to_warehouse": "K2", "date": d, "memo": "", "lines": lines }),
        ),
        ("POST", "/stock/docs".into(), slip("issue", "XK_KHAC", d)),
        ("POST", "/assemblies".into(), asm(d)),
        ("POST", "/stock/stocktakes".into(), short(d)),
        (
            "POST",
            "/stock/items/H1/merge".into(),
            json!({ "into": "H2", "date": d, "reason": "trùng" }),
        ),
        ("DELETE", format!("/stock/issues/{issue}"), Value::Null),
        (
            "DELETE",
            format!("/stock/transfers/{transfer}"),
            Value::Null,
        ),
        (
            "POST",
            format!("/stock/receipts/{receipt}/cancel"),
            why.clone(),
        ),
        ("POST", format!("/stock/docs/{doc}/unpost"), why.clone()),
        (
            "POST",
            format!("/stock/stocktakes/{taken}/cancel"),
            why.clone(),
        ),
        (
            "POST",
            format!("/stock/counts/{counted}/reopen"),
            why.clone(),
        ),
        (
            "POST",
            format!("/assemblies/{open_asm}/cancel"),
            why.clone(),
        ),
        (
            "POST",
            "/stock/costing".into(),
            json!({ "to": "2026-02-28" }),
        ),
        (
            "POST",
            "/stock/costing/items".into(),
            json!({ "to": "2026-02-28", "items": ["H1"] }),
        ),
    ];
    let before = s.moves_to("2026-01-31").await;
    let mut wrong = Vec::new();
    for (method, path, body) in routes {
        let (st, v) = s.call(method, &path, body).await;
        if (st.as_u16(), code(&v)) != (422, "period_closed") {
            wrong.push(format!("{method} {path}: {st} {v}"));
        } else {
            assert!(says(&v).contains("01/2026"), "nêu kỳ: {v}");
        }
        if s.moves_to("2026-01-31").await != before {
            wrong.push(format!("{method} {path}: đổi sổ kho kỳ khóa"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    s.issue("H1", "K1", "2026-02-03", "1").await;
    s.env.verify_clean().await;
}

#[tokio::test]
async fn stock_009_a_mid_month_lock_is_checked_day_by_day() {
    let s = setup().await;
    s.item("H1", "moving_average", "156").await;
    s.receive("H1", "K1", "2026-01-05", "10", 1_000_000).await;
    let early = s.issue("H1", "K1", "2026-01-10", "1").await;
    s.ok(
        "POST",
        "/periods/lock-date",
        json!({ "date": "2026-01-15", "reason": "khóa giữa tháng" }),
    )
    .await;
    for (m, p, b) in [
        (
            "POST",
            "/stock/issues".to_owned(),
            S::issue_body("H1", "K1", "2026-01-15", "1"),
        ),
        (
            "POST",
            "/stock/transfers".to_owned(),
            S::move_body("H1", "K1", "K2", "2026-01-12", "1"),
        ),
        ("DELETE", format!("/stock/issues/{early}"), Value::Null),
        (
            "POST",
            "/stock/costing".to_owned(),
            json!({ "to": "2026-01-31" }),
        ),
    ] {
        s.refused(m, &p, b, 422, "period_closed").await;
    }
    let late = s.issue("H1", "K1", "2026-01-16", "1").await;
    s.transfer("H1", "K1", "K2", "2026-01-20", "1").await;
    s.ok("DELETE", &format!("/stock/issues/{late}"), Value::Null)
        .await;
}

#[tokio::test]
async fn stock_009_recosting_never_changes_a_locked_period() {
    let s = setup().await;
    s.item("H1", "moving_average", "156").await;
    s.receive("H1", "K1", "2026-01-05", "10", 1_000_000).await;
    s.transfer("H1", "K1", "K2", "2026-01-10", "4").await;
    let (st, v) = s.cost("2026-01-31").await;
    assert_eq!(st, StatusCode::OK, "{v}");
    s.issue("H1", "K1", "2026-02-10", "1").await;
    s.lock(1).await;
    let before = s.moves_to("2026-01-31").await;
    for to in [json!("2026-02-28"), Value::Null] {
        let body = json!({ "from": "2026-01-01", "to": to, "reason": "thử", "preview": false });
        let msg = s
            .refused("POST", "/stock/costing/redo", body, 422, "period_closed")
            .await;
        assert!(msg.contains("01/2026"), "{msg}");
    }
    assert_eq!(s.moves_to("2026-01-31").await, before);
    let body =
        json!({ "from": "2026-02-01", "to": "2026-02-28", "reason": "thử", "preview": false });
    s.ok("POST", "/stock/costing/redo", body).await;
    assert_eq!(s.net("632").await, 100_000);
}

#[test]
fn stock_009_only_the_shared_functions_write_the_stock_ledger() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../vab-store-sqlite/src");
    let later: [&str; 0] = [];
    let mut dirs = vec![root.clone()];
    let mut found = Vec::new();
    while let Some(d) = dirs.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                dirs.push(p);
                continue;
            }
            let name = p
                .strip_prefix(&root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if name == "stock/moves_tx.rs" || later.contains(&name.as_str()) {
                continue;
            }
            let text = std::fs::read_to_string(&p).unwrap_or_default();
            for verb in ["INSERT INTO", "UPDATE", "DELETE FROM"] {
                let n = text
                    .match_indices(&format!("{verb} stock_move"))
                    .filter(|(i, m)| {
                        !text[i + m.len()..]
                            .starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
                    })
                    .count();
                if n > 0 {
                    found.push(format!("{name}: {n} câu {verb}"));
                }
            }
        }
    }
    assert!(found.is_empty(), "{found:#?}");
}

fn two_lines(second: &str) -> Value {
    json!([
        { "item": "H1", "qty": "6", "amount": 600_000 },
        { "item": second, "qty": "4", "amount": 400_000 }
    ])
}

#[tokio::test]
async fn stock_003_cancelling_a_two_line_receipt_looks_at_the_final_stock() {
    let s = setup().await;
    s.item("H1", "moving_average", "156").await;
    s.item("H2", "moving_average", "156").await;
    let body = S::doc("receipt", "NK_KHAC", "2026-01-05", "111", two_lines("H1"));
    let id = s.ok("POST", "/stock/docs", body).await["id"].clone();
    let out = s.issue("H1", "K1", "2026-01-10", "3").await;
    let path = format!("/stock/docs/{id}/unpost");
    let msg = s
        .refused(
            "POST",
            &path,
            json!({ "reason": "thử" }),
            409,
            "would_go_negative",
        )
        .await;
    assert!(msg.contains("H1") && msg.contains("K1"), "{msg}");
    assert_eq!(s.on_hand("H1", "K1").await, 7.0);
    let v = s
        .ok(
            "POST",
            "/stock/slips/receipt",
            json!({ "warehouse": "K2", "date": "2026-01-05", "memo": "", "counter_account": "111", "lines": two_lines("H1") }),
        )
        .await;
    let first = v["moves"][0]["id"].as_i64().unwrap();
    let k2 = s.issue("H1", "K2", "2026-01-10", "3").await;
    let cancel = format!("/stock/receipts/{first}/cancel");
    s.refused(
        "POST",
        &cancel,
        json!({ "reason": "thử" }),
        409,
        "would_go_negative",
    )
    .await;
    for m in [out, k2] {
        s.ok("DELETE", &format!("/stock/issues/{m}"), Value::Null)
            .await;
    }
    s.ok("POST", &path, json!({ "reason": "thử" })).await;
    s.ok("POST", &cancel, json!({ "reason": "thử" })).await;
    assert_eq!(s.count("SELECT COUNT(*) FROM stock_move").await, 0);
    s.env.verify_clean().await;
}

#[tokio::test]
async fn stock_003_lots_of_two_lines_are_checked_together() {
    let s = setup().await;
    s.item("H1", "moving_average", "156").await;
    s.receive("H1", "K1", "2026-01-02", "10", 1_000_000).await;
    let lines = json!([
        { "item": "H1", "qty": "6", "amount": 600_000, "lot_no": "L1" },
        { "item": "H1", "qty": "4", "amount": 400_000, "lot_no": "L1" }
    ]);
    let body = S::doc("receipt", "NK_KHAC", "2026-01-05", "111", lines);
    let id = s.ok("POST", "/stock/docs", body).await["id"].clone();
    let out = S::doc(
        "issue",
        "XK_KHAC",
        "2026-01-10",
        "632",
        json!([{ "item": "H1", "qty": "3", "lot_no": "L1" }]),
    );
    s.ok("POST", "/stock/docs", out).await;
    let msg = s
        .refused(
            "POST",
            &format!("/stock/docs/{id}/unpost"),
            json!({ "reason": "thử" }),
            409,
            "lot_in_use",
        )
        .await;
    assert!(msg.contains("L1"), "{msg}");
}

#[tokio::test]
async fn stock_004_a_transfer_already_issued_from_the_receiving_warehouse_stays() {
    let s = setup().await;
    s.item("H1", "moving_average", "156").await;
    s.receive("H1", "K1", "2026-01-05", "10", 1_000_000).await;
    let out = s.transfer("H1", "K1", "K2", "2026-01-06", "10").await;
    let used = s.issue("H1", "K2", "2026-01-10", "5").await;
    let path = format!("/stock/transfers/{out}");
    let msg = s
        .refused("DELETE", &path, Value::Null, 409, "would_go_negative")
        .await;
    assert!(msg.contains("K2"), "{msg}");
    let other = format!("/stock/transfers/{}", out + 1);
    s.refused("DELETE", &other, Value::Null, 409, "would_go_negative")
        .await;
    s.ok("DELETE", &format!("/stock/issues/{used}"), Value::Null)
        .await;
    s.ok("DELETE", &path, Value::Null).await;
    assert_eq!(
        (s.on_hand("H1", "K1").await, s.on_hand("H1", "K2").await),
        (10.0, 0.0)
    );
}

#[tokio::test]
async fn stock_004_a_numbered_transfer_with_two_lines_is_checked_as_a_whole() {
    let s = setup().await;
    s.item("H1", "moving_average", "156").await;
    s.receive("H1", "K1", "2026-01-05", "10", 1_000_000).await;
    let body = json!({ "kind": "transfer", "reason": "CK_KHO", "date": "2026-01-06", "warehouse": "K1",
        "to_warehouse": "K2", "post": true, "lines": [{ "item": "H1", "qty": "6" }, { "item": "H1", "qty": "4" }] });
    let id = s.ok("POST", "/stock/docs", body).await["id"].clone();
    s.issue("H1", "K2", "2026-01-10", "3").await;
    let msg = s
        .refused(
            "POST",
            &format!("/stock/docs/{id}/unpost"),
            json!({ "reason": "thử" }),
            409,
            "would_go_negative",
        )
        .await;
    assert!(msg.contains("K2"), "{msg}");
}

#[tokio::test]
async fn stock_005_a_receipt_made_by_a_costing_run_leaves_only_with_that_run() {
    let s = setup().await;
    s.item("A", "moving_average", "155").await;
    let v = voucher(
        "PKT",
        time::macros::date!(2026 - 01 - 10),
        vec![line("621", "111", 6_000_000)],
    );
    s.env
        .db
        .save_and_post(&s.env.admin, &v, None)
        .await
        .expect("621");
    let run = s
        .ok(
            "POST",
            "/prodcost/runs",
            json!({ "month": "2026-01", "wip_close": 0, "outputs": [{ "code": "A", "qty": "60", "warehouse": "K1" }] }),
        )
        .await;
    let m = run["outputs"][0]["receipt_move_id"].as_i64().unwrap();
    let list = s
        .ok(
            "GET",
            "/stock/docs?from=2026-01-01&to=2026-01-31",
            Value::Null,
        )
        .await;
    let row = list
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["kind"] == "receipt")
        .expect("phiếu nhập trong danh sách");
    assert_eq!(row["source"], "production", "{row}");
    let cancel = format!("/stock/receipts/{m}/cancel");
    let msg = s
        .refused(
            "POST",
            &cancel,
            json!({ "reason": "thử" }),
            409,
            "owned_by_prodcost",
        )
        .await;
    assert!(
        msg.contains("01/2026") && msg.contains("Giá thành"),
        "{msg}"
    );
    assert_eq!(s.net("155").await, 6_000_000);
    let path = format!("/prodcost/runs/{}/cancel", run["id"]);
    s.ok("POST", &path, json!({ "reason": "thử" })).await;
    assert_eq!(s.net("155").await, 0);
    s.env.verify_clean().await;
}

#[tokio::test]
async fn stock_005_a_receipt_made_by_a_job_costing_run_is_kept_too() {
    let s = setup().await;
    s.item("A", "moving_average", "155").await;
    let dim = s
        .ok(
            "POST",
            "/dimensions",
            json!({ "kind": "project", "code": "CT1", "name": "CT1" }),
        )
        .await["id"]
        .clone();
    let v = json!({ "voucher_type": "PKT", "voucher_date": "2026-01-10", "posting_date": "2026-01-10", "memo": "x",
        "lines": [{ "debit_code": "621", "credit_code": "111", "amount": 1_000_000, "dims": { "project": dim } }] });
    s.ok("POST", "/vouchers/save-and-post", v).await;
    let run = s
        .ok(
            "POST",
            "/jobcost/runs",
            json!({ "kind": "project", "code": "CT1", "date": "2026-01-31", "wip_close": 0, "memo": "",
                    "outputs": [{ "code": "A", "qty": "10", "warehouse": "K1" }] }),
        )
        .await;
    let m = run["outputs"][0]["receipt_move_id"].as_i64().unwrap();
    let msg = s
        .refused(
            "POST",
            &format!("/stock/receipts/{m}/cancel"),
            json!({ "reason": "thử" }),
            409,
            "owned_by_prodcost",
        )
        .await;
    assert!(msg.contains("CT1"), "{msg}");
    let path = format!("/jobcost/runs/{}/cancel", run["id"]);
    s.ok("POST", &path, json!({ "reason": "thử" })).await;
    s.env.verify_clean().await;
}
