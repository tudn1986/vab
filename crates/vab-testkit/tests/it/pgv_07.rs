use crate::common::{Api, PASSWORD};
use axum::body::Body;
use axum::http::Request;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use std::path::PathBuf;
use tower::ServiceExt;
use vab_store_sqlite::{Db, data_path};

const V: &str = "/api/v1/vouchers";
const POST: &str = "/api/v1/vouchers/save-and-post";
const BUY: &str = "/api/v1/trade/purchases";
const SELL: &str = "/api/v1/trade/sales";
const DOC: &str = "/api/v1/trade/documents";
const CONFIRM: &[(&str, &str)] = &[("x-vab-confirm-pending", "1")];

struct T {
    api: Api,
    dir: PathBuf,
}

type Answer = (u16, Value);

impl T {
    async fn new(tag: &str) -> T {
        let (api, dir, _) = Api::setup_dirs(tag).await;
        T { api, dir }
    }

    async fn trade(tag: &str) -> T {
        let t = T::new(tag).await;
        t.ok(
            "POST",
            "/api/v1/stock/warehouses",
            json!({ "code": "K1", "name": "Kho" }),
        )
        .await;
        t.item("H1", "156").await;
        for (code, kind, tax) in [
            ("NCC1", "supplier", "0101234567"),
            ("NCC2", "supplier", "0309999999"),
            ("KH1", "customer", "0309876543"),
            ("KH2", "customer", "0100109106"),
        ] {
            t.object(code, kind, tax).await;
        }
        t
    }

    async fn item(&self, code: &str, inventory: &str) {
        self.ok(
            "POST",
            "/api/v1/stock/items",
            json!({ "code": code, "name": code, "unit": "cái", "method": "moving_average",
                    "inventory_account": inventory, "cogs_account": "632" }),
        )
        .await;
    }

    async fn object(&self, code: &str, kind: &str, tax: &str) {
        self.ok(
            "POST",
            "/api/v1/objects",
            json!({ "code": code, "name": code, "kind": kind, "tax_code": tax }),
        )
        .await;
    }

    async fn send(
        &self,
        token: &str,
        method: &str,
        path: &str,
        body: Value,
        extra: &[(&str, &str)],
    ) -> Answer {
        let mut b = Request::builder()
            .method(method)
            .uri(path)
            .header("authorization", format!("Bearer {token}"));
        for (k, v) in extra {
            b = b.header(*k, *v);
        }
        let req = if body.is_null() {
            b.body(Body::empty())
        } else {
            b.header("content-type", "application/json")
                .body(Body::from(body.to_string()))
        };
        let resp = self.api.app.clone().oneshot(req.unwrap()).await.unwrap();
        let status = resp.status().as_u16();
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    async fn call(&self, method: &str, path: &str, body: Value) -> Answer {
        self.send(&self.api.token, method, path, body, &[]).await
    }

    async fn confirmed(&self, method: &str, path: &str, body: Value) -> Answer {
        self.send(&self.api.token, method, path, body, CONFIRM)
            .await
    }

    async fn ok(&self, method: &str, path: &str, body: Value) -> Value {
        let (s, v) = self.call(method, path, body).await;
        assert_eq!(s, 200, "{method} {path}: {v}");
        v
    }

    async fn get(&self, path: &str) -> Value {
        self.ok("GET", path, Value::Null).await
    }

    async fn user(&self, name: &str, roles: &[&str]) -> String {
        self.ok(
            "POST",
            "/api/v1/users",
            json!({ "username": name, "password": PASSWORD, "role_codes": roles, "self_posting": true, "all_branches": true }),
        )
        .await;
        let v = self
            .ok(
                "POST",
                "/api/v1/auth/login",
                json!({ "data": "acme", "username": name, "password": PASSWORD }),
            )
            .await;
        let mut token = v["token"].as_str().unwrap().to_owned();
        if v["must_change_password"] == json!(true) {
            let tmp = format!("{PASSWORD}-tam");
            for (old, new) in [(PASSWORD, tmp.as_str()), (tmp.as_str(), PASSWORD)] {
                let (s, v) = self
                    .send(
                        &token,
                        "POST",
                        "/api/v1/auth/change-password",
                        json!({ "old_password": old, "new_password": new }),
                        &[],
                    )
                    .await;
                assert_eq!(s, 200, "đổi mật khẩu {name}: {v}");
                token = v["token"].as_str().unwrap().to_owned();
            }
        }
        token
    }

    async fn db(&self) -> Db {
        Db::open_file(&data_path(&self.dir, "acme")).await.unwrap()
    }

    async fn int(&self, sql: &'static str) -> i64 {
        let db = self.db().await;
        let mut c = db.write_conn().await.unwrap();
        sqlx::query_scalar(sql).fetch_one(&mut *c).await.unwrap()
    }

    async fn text(&self, sql: &'static str) -> String {
        let db = self.db().await;
        let mut c = db.write_conn().await.unwrap();
        sqlx::query_scalar::<_, Option<String>>(sql)
            .fetch_one(&mut *c)
            .await
            .unwrap()
            .unwrap_or_default()
    }

    async fn run(&self, sql: &'static str) {
        let db = self.db().await;
        let mut c = db.write_conn().await.unwrap();
        sqlx::query(sql).execute(&mut *c).await.unwrap();
    }

    async fn balance(&self, prefix: &str) -> i64 {
        let db = self.db().await;
        let mut c = db.write_conn().await.unwrap();
        sqlx::query_scalar(
            "SELECT COALESCE(SUM(CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END), 0) FROM ledger_line l \
             JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
             WHERE e.voided = 0 AND a.code LIKE ?1 || '%'",
        )
        .bind(prefix)
        .fetch_one(&mut *c)
        .await
        .unwrap()
    }

    async fn written(&self) -> (i64, i64, i64) {
        (
            self.int("SELECT COUNT(*) FROM voucher").await,
            self.int("SELECT COUNT(*) FROM ledger_entry").await,
            self.int("SELECT COUNT(*) FROM stock_move").await,
        )
    }

    async fn verify(&self) {
        let v = self.get("/api/v1/system/verify").await;
        assert_eq!(v["ok"], true, "{v}");
    }

    async fn lock(&self, month: &str) {
        let periods = self.get("/api/v1/periods").await;
        let p = periods
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["start"].as_str().unwrap().starts_with(month))
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned();
        self.ok(
            "POST",
            &format!("/api/v1/periods/{p}/lock"),
            json!({ "reason": "khóa kỳ", "acknowledged": true, "confirm": true }),
        )
        .await;
    }

    async fn account_id(&self, code: &str) -> Value {
        id_in(&self.get("/api/v1/accounts").await, code)
    }

    async fn object_id(&self, code: &str) -> Value {
        id_in(&self.get("/api/v1/objects").await, code)
    }

    async fn rule_mode(&self, kind: &str, mode: &str) -> Answer {
        let rules = self.get("/api/v1/account-pairs/rules").await;
        let r = rules
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["kind"] == kind)
            .unwrap()
            .clone();
        self.call(
            "PUT",
            &format!("/api/v1/account-pairs/rules/{}", r["id"]),
            json!({ "kind": kind, "doc_type": "", "debit": "", "credit": "", "mode": mode, "message": r["message"] }),
        )
        .await
    }

    async fn sale_and_receipt(&self) -> (Value, Value) {
        let sale = self.ok("POST", SELL, sale("KH1", 1_000_000)).await;
        let mut l = line("111", "131", 1_100_000);
        l["credit_object"] = self.object_id("KH1").await;
        let pt = self
            .ok("POST", POST, voucher("PT", "2026-03-15", vec![l]))
            .await;
        let d = self
            .get("/api/v1/partners/open-docs?account=131&object=KH1&as_of=2026-03-31")
            .await;
        self.ok(
            "POST",
            "/api/v1/partners/offsets",
            json!({ "account": "131", "object_code": "KH1", "date": "2026-03-31", "pairs": [
                { "raise_ref": d["raises"][0]["doc_ref"], "settle_ref": d["settles"][0]["doc_ref"], "amount": 1_100_000 }] }),
        )
        .await;
        (sale, pt)
    }

    async fn edit_doc(&self, voucher_id: &Value, change: impl FnOnce(&mut Value)) -> Value {
        let id = voucher_id.as_str().unwrap();
        let mut i = self.get(&format!("{DOC}/{id}/input")).await;
        change(&mut i);
        self.ok("PUT", &format!("{DOC}/{id}"), i).await
    }
}

fn id_in(list: &Value, code: &str) -> Value {
    list.as_array()
        .unwrap()
        .iter()
        .find(|x| x["code"] == code)
        .unwrap_or_else(|| panic!("không có {code}"))["id"]
        .clone()
}

fn line(debit: &str, credit: &str, amount: i64) -> Value {
    let code = |c: &str| {
        if c.is_empty() { Value::Null } else { json!(c) }
    };
    json!({ "debit_code": code(debit), "credit_code": code(credit), "amount": amount, "memo": "Thử" })
}

fn voucher(ty: &str, date: &str, lines: Vec<Value>) -> Value {
    json!({ "voucher_type": ty, "voucher_date": date, "posting_date": date, "memo": "Thử", "lines": lines })
}

fn purchase(number: &str, amount: i64) -> Value {
    json!({ "date": "2026-03-05", "partner": "NCC1", "settlement": "credit",
        "invoice": { "form_no": "1", "series": "C26TAA", "number": number, "date": "2026-03-05" },
        "lines": [{ "item": "H1", "warehouse": "K1", "qty": "10", "amount": amount, "vat_code": "10", "description": "" }] })
}

fn sale(partner: &str, amount: i64) -> Value {
    json!({ "date": "2026-03-10", "partner": partner, "settlement": "credit",
        "invoice": { "form_no": "1", "series": "C26TBB", "number": "0000201", "date": "2026-03-10" },
        "lines": [{ "description": "Dịch vụ", "amount": amount, "vat_code": "10" }] })
}

fn code_of(a: &Answer) -> (u16, String) {
    (a.0, a.1["code"].as_str().unwrap_or_default().to_owned())
}

fn is(a: &Answer, status: u16, code: &str) {
    assert_eq!(code_of(a), (status, code.to_owned()), "{}", a.1);
}

fn says(a: &Answer, part: &str) {
    let m = a.1["message_vi"].as_str().unwrap_or_default();
    assert!(m.contains(part), "thiếu {part:?} trong {m:?}");
}

fn vid(v: &Value) -> String {
    v["voucher"]["id"].as_str().unwrap().to_owned()
}

fn actions(v: &Value) -> Vec<String> {
    serde_json::from_value(v["allowed_actions"].clone()).unwrap()
}

#[tokio::test]
async fn trade_001_an_unposted_purchase_is_posted_again_only_at_its_module() {
    let t = T::trade("p7_t1").await;
    let id = t.ok("POST", BUY, purchase("0000101", 1_000_000)).await["voucher_id"]
        .as_str()
        .unwrap()
        .to_owned();
    t.ok(
        "POST",
        &format!("{DOC}/{id}/unpost"),
        json!({ "reason": "thử" }),
    )
    .await;
    let view = t.get(&format!("{V}/{id}")).await;
    assert_eq!(view["owner"]["module"], "trade");
    let a = actions(&view);
    for gone in ["post", "self_post", "submit", "approve", "edit", "delete"] {
        assert!(!a.contains(&gone.to_owned()), "{gone} còn trong {a:?}");
    }
    let before = t.written().await;
    for action in ["self_post", "post", "submit", "approve"] {
        let r = t
            .call("POST", &format!("{V}/{id}/actions/{action}"), json!({}))
            .await;
        is(&r, 409, "owned_by_module");
        assert_eq!(r.1["details"]["owner"]["module"], "trade", "{action}");
        says(&r, "Mua hàng");
    }
    let mut b = voucher("PKT", "2026-03-05", vec![line("6422", "111", 5_000_000)]);
    b["version"] = view["voucher"]["version"].clone();
    let r = t.call("PUT", &format!("{V}/{id}"), b).await;
    is(&r, 409, "owned_by_module");
    assert_eq!(t.written().await, before);
    assert_eq!(t.balance("156").await, 0);
    let same = t.get(&format!("{V}/{id}")).await;
    assert_eq!(same["voucher"], view["voucher"]);

    t.ok("POST", &format!("{DOC}/{id}/post"), json!({})).await;
    assert_eq!(t.balance("156").await, 1_000_000);
    assert_eq!(
        t.int("SELECT COALESCE(SUM(amount), 0) FROM stock_move")
            .await,
        1_000_000
    );
    t.verify().await;
}

#[tokio::test]
async fn trade_001_every_owner_table_protects_its_voucher() {
    let t = T::new("p7_t1b").await;
    let v = t
        .ok(
            "POST",
            V,
            voucher("PKT", "2026-03-05", vec![line("6422", "111", 1_000)]),
        )
        .await;
    let id = vid(&v);
    let blob = uuid::Uuid::parse_str(&id).unwrap().as_bytes().to_vec();
    let owners: &[(&str, &str)] = &[
        ("trade_doc", "voucher_id"),
        ("trade_adjust_doc", "voucher_id"),
        ("invoice_receipt", "voucher_id"),
        ("transit_arrival", "voucher_id"),
        ("purchase_cost", "voucher_id"),
        ("assembly", "completion_voucher_id"),
        ("stage_run", "voucher_id"),
        ("stock_move", "costed_voucher_id"),
        ("stock_move", "voucher_id"),
        ("stock_count_resolution", "voucher_id"),
        ("stock_provision", "voucher_id"),
        ("asset_run", "voucher_id"),
        ("asset_increase", "voucher_id"),
        ("asset_disposal_doc", "voucher_id"),
        ("asset_upgrade", "voucher_id"),
        ("asset_revalue", "voucher_id"),
        ("jobcost_run", "voucher_id"),
        ("prodcost_run", "voucher_id"),
        ("overhead_run", "voucher_id"),
        ("cit_run", "voucher_id"),
        ("deferred_revenue_run", "voucher_id"),
        ("vat_offset", "voucher_id"),
        ("payroll_run", "voucher_id"),
        ("payroll_payment", "voucher_id"),
        ("advance_settlement", "voucher_id"),
        ("retro_adjustment", "voucher_id"),
        ("loan_interest", "voucher_id"),
        ("loan_voucher", "voucher_id"),
        ("cash_count", "voucher_id"),
    ];
    let db = t.db().await;
    for (table, column) in owners {
        {
            let mut c = db.write_conn().await.unwrap();
            for p in [
                "PRAGMA foreign_keys = OFF",
                "PRAGMA ignore_check_constraints = ON",
            ] {
                sqlx::query(p).execute(&mut *c).await.unwrap();
            }
            let cols: Vec<(String, String, i64, Option<String>)> = sqlx::query_as(
                "SELECT name, type, \"notnull\", dflt_value FROM pragma_table_info(?1)",
            )
            .bind(table)
            .fetch_all(&mut *c)
            .await
            .unwrap();
            assert!(cols.iter().any(|x| x.0 == *column), "{table}.{column}");
            let used: Vec<_> = cols
                .iter()
                .filter(|x| x.0 == *column || (x.2 != 0 && x.3.is_none()))
                .collect();
            let names: Vec<&str> = used.iter().map(|x| x.0.as_str()).collect();
            let values: Vec<&str> = used
                .iter()
                .map(|x| {
                    if x.0 == *column {
                        "?1"
                    } else if x.1 == "INTEGER" {
                        "1"
                    } else if x.1 == "BLOB" {
                        "x'00'"
                    } else {
                        "'x'"
                    }
                })
                .collect();
            let sql = format!(
                "INSERT INTO {table} ({}) VALUES ({})",
                names.join(", "),
                values.join(", ")
            );
            sqlx::query(sqlx::AssertSqlSafe(sql))
                .bind(&blob)
                .execute(&mut *c)
                .await
                .unwrap_or_else(|e| panic!("{table}: {e}"));
        }
        for action in ["self_post", "post", "submit", "approve", "unpost", "cancel"] {
            let r = t
                .call(
                    "POST",
                    &format!("{V}/{id}/actions/{action}"),
                    json!({ "reason": "thử" }),
                )
                .await;
            assert_eq!(
                code_of(&r),
                (409, "owned_by_module".into()),
                "{table}.{column} {action}: {}",
                r.1
            );
        }
        let mut b = voucher("PKT", "2026-03-05", vec![line("6422", "111", 2_000)]);
        b["version"] = json!(1);
        let r = t.call("PUT", &format!("{V}/{id}"), b).await;
        assert_eq!(
            code_of(&r),
            (409, "owned_by_module".into()),
            "{table}.{column} PUT: {}",
            r.1
        );
        let mut c = db.write_conn().await.unwrap();
        sqlx::query(sqlx::AssertSqlSafe(format!("DELETE FROM {table}")))
            .execute(&mut *c)
            .await
            .unwrap();
        sqlx::query("PRAGMA ignore_check_constraints = OFF")
            .execute(&mut *c)
            .await
            .unwrap();
    }
    t.ok("POST", &format!("{V}/{id}/actions/self_post"), json!({}))
        .await;
}

#[tokio::test]
async fn stock_005_the_receipt_of_a_costing_run_belongs_to_the_run() {
    let t = T::trade("p7_s5").await;
    t.item("A", "155").await;
    t.ok(
        "POST",
        POST,
        voucher("PKT", "2026-01-10", vec![line("621", "111", 6_000_000)]),
    )
    .await;
    let run = t
        .ok(
            "POST",
            "/api/v1/prodcost/runs",
            json!({ "month": "2026-01", "wip_close": 0, "outputs": [{ "code": "A", "qty": "60", "warehouse": "K1" }] }),
        )
        .await;
    assert!(run["outputs"][0]["receipt_move_id"].is_i64(), "{run}");
    let receipt = t
        .text(
            "SELECT lower(hex(m.voucher_id)) FROM stock_move m JOIN prodcost_output o ON o.receipt_move_id = m.id",
        )
        .await;
    let id = uuid::Uuid::parse_str(&receipt).unwrap().to_string();
    let v = t.get(&format!("{V}/{id}")).await;
    assert_eq!(v["owner"]["module"], "prodcost", "{}", v["owner"]);
    t.ok(
        "POST",
        &format!("/api/v1/prodcost/runs/{}/cancel", run["id"]),
        json!({ "reason": "thử" }),
    )
    .await;
    t.verify().await;
}

const OFFSETS: &str = "SELECT COUNT(*) FROM debt_offset";
const OFFSET_SUM: &str = "SELECT COALESCE(SUM(amount), 0) FROM debt_offset";

#[tokio::test]
async fn trade_006_editing_the_memo_keeps_the_offset() {
    let t = T::trade("p7_t6").await;
    let (hd, _) = t.sale_and_receipt().await;
    const AGE: &str = "/api/v1/reports/debt-invoices?account=131&as_of=2026-03-31";
    let age = t.get(AGE).await;
    t.edit_doc(&hd["voucher_id"], |i| i["memo"] = json!("sửa diễn giải"))
        .await;
    assert_eq!(t.int(OFFSETS).await, 1);
    assert_eq!(t.int(OFFSET_SUM).await, 1_100_000);
    let list = t
        .get("/api/v1/partners/offsets?account=131&object=KH1")
        .await;
    assert_eq!(list[0]["valid"], true, "{list}");
    let open = |v: &Value| {
        v.as_array()
            .or_else(|| v["rows"].as_array())
            .map(|r| {
                r.iter()
                    .map(|x| (x["amount"].clone(), x["open"].clone(), x["paid"].clone()))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    };
    assert_eq!(open(&t.get(AGE).await), open(&age));
    t.verify().await;
}

#[tokio::test]
async fn trade_006_a_smaller_amount_shrinks_the_offset_and_the_journal_says_so() {
    let t = T::trade("p7_t6b").await;
    let (hd, _) = t.sale_and_receipt().await;
    t.edit_doc(&hd["voucher_id"], |i| {
        i["lines"][0]["amount"] = json!(400_000)
    })
    .await;
    assert_eq!(
        (t.int(OFFSETS).await, t.int(OFFSET_SUM).await),
        (1, 440_000)
    );
    let log = t
        .text(
            "SELECT group_concat(detail, ' / ') FROM audit_event WHERE kind = 'voucher_links_kept'",
        )
        .await;
    assert!(
        log.contains("1.100.000") && log.contains("440.000"),
        "{log}"
    );
}

#[tokio::test]
async fn trade_006_another_customer_releases_the_offset_and_the_journal_says_so() {
    let t = T::trade("p7_t6c").await;
    let (hd, pt) = t.sale_and_receipt().await;
    t.edit_doc(&hd["voucher_id"], |i| i["partner"] = json!("KH2"))
        .await;
    assert_eq!(t.int(OFFSETS).await, 0);
    let log = t
        .text(
            "SELECT group_concat(detail, ' / ') FROM audit_event WHERE kind = 'voucher_links_kept'",
        )
        .await;
    let no = pt["voucher"]["voucher_no"].as_str().unwrap();
    assert!(
        log.contains("Đã gỡ") && log.contains("1.100.000") && log.contains(no),
        "{log}"
    );
}

#[tokio::test]
async fn trade_006_the_bank_match_follows_the_new_entry() {
    let t = T::trade("p7_t6d").await;
    let mut s = sale("KH1", 1_000_000);
    s["settlement"] = json!("bank");
    s["settlement_account"] = json!("112");
    let hd = t.ok("POST", SELL, s).await;
    t.ok(
        "POST",
        "/api/v1/bank/statements",
        json!({ "account": "112", "lines": [{ "date": "2026-03-10", "description": "KH1 trả", "reference": "FT1", "amount": 1_100_000 }] }),
    )
    .await;
    let n = t
        .ok(
            "POST",
            "/api/v1/bank/auto-match",
            json!({ "account": "112", "from": "2026-03-01", "to": "2026-03-31" }),
        )
        .await;
    assert_eq!(n["matched"], 1, "{n}");
    const MATCHED: &str = "SELECT COUNT(DISTINCT s.id) FROM bank_stmt s JOIN bank_match_book k ON k.match_id = s.match_id \
         JOIN ledger_entry e ON e.entry_no = k.entry_no AND e.voided = 0";
    t.edit_doc(&hd["voucher_id"], |i| i["memo"] = json!("sửa diễn giải"))
        .await;
    assert_eq!(t.int(MATCHED).await, 1);
    t.edit_doc(&hd["voucher_id"], |i| {
        i["lines"][0]["amount"] = json!(500_000)
    })
    .await;
    assert_eq!(t.int("SELECT COUNT(*) FROM bank_match").await, 0);
    let log = t
        .text(
            "SELECT group_concat(detail, ' / ') FROM audit_event WHERE kind = 'voucher_links_kept'",
        )
        .await;
    assert!(log.contains("sao kê"), "{log}");
}

#[tokio::test]
async fn trade_006_a_plain_unpost_does_not_bring_links_back_later() {
    let t = T::trade("p7_t6e").await;
    let (hd, _) = t.sale_and_receipt().await;
    let id = hd["voucher_id"].as_str().unwrap();
    t.ok(
        "POST",
        &format!("{DOC}/{id}/unpost"),
        json!({ "reason": "thử" }),
    )
    .await;
    assert_eq!(t.int(OFFSETS).await, 0);
    t.ok("POST", &format!("{DOC}/{id}/post"), json!({})).await;
    assert_eq!(t.int(OFFSETS).await, 0);
    let log = t
        .text("SELECT detail FROM audit_event WHERE kind = 'voucher_unposted' ORDER BY seq DESC LIMIT 1")
        .await;
    assert!(log.contains("1 dòng đối trừ công nợ"), "{log}");
}

#[tokio::test]
async fn gl_019_a_blank_side_is_refused_without_confirmation() {
    let t = T::new("p7_g19").await;
    let before = t.written().await;
    for (d, k, what, wait) in [("6427", "", "TK Có", "3381"), ("", "111", "TK Nợ", "1381")] {
        for path in [POST, V] {
            let b = voucher(
                "PKT",
                "2026-03-05",
                vec![line("6422", "111", 7_000), line(d, k, 1_000_000)],
            );
            let r = t.call("POST", path, b).await;
            is(&r, 422, "account_missing");
            says(&r, &format!("Dòng 2 chưa chọn {what}"));
            says(&r, &format!("1.000.000 vào TK {wait}"));
            assert_eq!(r.1["details"]["can_confirm"], true);
            let l = &r.1["details"]["lines"];
            assert_eq!(l.as_array().unwrap().len(), 1, "{l}");
            assert_eq!(
                (&l[0]["line"], &l[0]["amount"], &l[0]["account"]),
                (&json!(2), &json!(1_000_000), &json!(wait))
            );
        }
    }
    assert_eq!(t.written().await, before);
}

#[tokio::test]
async fn gl_019_every_blank_line_is_listed_at_once() {
    let t = T::new("p7_g19b").await;
    let b = voucher(
        "PKT",
        "2026-03-05",
        vec![
            line("6427", "", 1_000),
            line("6422", "111", 5),
            line("6427", "", 2_000),
            line("", "", 300),
        ],
    );
    let r = t.call("POST", POST, b).await;
    is(&r, 422, "account_missing");
    let l = r.1["details"]["lines"].as_array().unwrap();
    let got: Vec<(i64, &str)> = l
        .iter()
        .map(|x| (x["line"].as_i64().unwrap(), x["field"].as_str().unwrap()))
        .collect();
    assert_eq!(
        got,
        [(1, "credit"), (3, "credit"), (4, "debit"), (4, "credit")]
    );
}

#[tokio::test]
async fn gl_019_a_confirmed_line_waits_on_3381_with_a_name_and_a_mark() {
    let t = T::new("p7_g19c").await;
    let b = voucher("PKT", "2026-03-05", vec![line("6427", "", 1_000_000)]);
    let (s, v) = t.confirmed("POST", POST, b.clone()).await;
    assert_eq!(s, 200, "{v}");
    assert_eq!(t.balance("3381").await, -1_000_000);
    let id = vid(&v);
    let mark = v["pending_account"].as_str().unwrap_or_default().to_owned();
    assert!(mark.contains("3381"), "{mark}");
    assert_eq!(
        t.get(&format!("{V}/{id}")).await["pending_account"],
        json!(mark)
    );
    assert_eq!(
        t.text("SELECT created_by FROM voucher_flag WHERE kind = 'pending_account'")
            .await,
        "admin"
    );
    let log = t
        .text("SELECT actor || ': ' || detail FROM audit_event WHERE kind = 'voucher_flag_set'")
        .await;
    assert!(log.starts_with("admin: ") && log.contains("3381"), "{log}");
    let r = t.call("POST", POST, b).await;
    is(&r, 422, "account_missing");

    let v = t
        .ok(
            "POST",
            &format!("{V}/{id}/actions/unpost"),
            json!({ "reason": "sửa" }),
        )
        .await;
    let mut b = voucher("PKT", "2026-03-05", vec![line("6427", "111", 1_000_000)]);
    b["version"] = v["voucher"]["version"].clone();
    let v = t.ok("PUT", &format!("{V}/{id}"), b).await;
    assert_eq!(v["pending_account"], Value::Null);
    assert_eq!(t.int("SELECT COUNT(*) FROM voucher_flag").await, 0);
}

#[tokio::test]
async fn gl_019_the_block_level_refuses_even_a_confirmation() {
    let t = T::new("p7_g19d").await;
    for old in ["allow", "warn"] {
        let (s, v) = t.rule_mode("account_missing", old).await;
        assert_eq!(s, 400, "{old}: {v}");
    }
    let (s, v) = t.rule_mode("account_missing", "block").await;
    assert_eq!(s, 200, "{v}");
    let b = voucher("PKT", "2026-03-05", vec![line("6427", "", 1_000_000)]);
    let r = t.confirmed("POST", POST, b).await;
    is(&r, 422, "account_missing");
    assert_eq!(r.1["details"]["can_confirm"], false);
    assert_eq!(t.rule_mode("account_class", "allow").await.0, 200);
}

#[tokio::test]
async fn gl_019_an_old_level_reads_as_the_default() {
    let t = T::new("p7_g19e").await;
    let rules = t.get("/api/v1/account-pairs/rules").await;
    let r = rules
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["kind"] == "account_missing")
        .unwrap();
    assert_eq!(r["mode"], "ask");
}

#[tokio::test]
async fn gl_019_the_other_operations_follow_the_same_rule() {
    let t = T::trade("p7_g19f").await;
    t.object("NV1", "employee", "").await;
    let nv = t.object_id("NV1").await;
    let mut adv = line("141", "111", 5_000_000);
    adv["debit_object"] = nv.clone();
    t.ok(
        "POST",
        POST,
        voucher(
            "PKT",
            "2026-01-02",
            vec![
                line("111", "4118", 900_000_000),
                line("112", "4118", 900_000_000),
                adv,
            ],
        ),
    )
    .await;
    t.ok("POST", BUY, purchase("0000101", 1_000_000)).await;
    let card = |code: &str, kind: &str, cost: &str, credit: &str| {
        json!({ "code": code, "name": code, "kind": kind, "cost_account": cost, "credit_account": credit,
                "expense_account": "6423", "cost": 60_000_000, "life_months": 60, "in_service": "2026-03-15" })
    };
    let fixed = t
        .ok("POST", "/api/v1/assets", card("M1", "fixed", "211", "2141"))
        .await["id"]
        .clone();
    let tool = t
        .ok(
            "POST",
            "/api/v1/assets",
            card("CC1", "prepaid", "242", "242"),
        )
        .await["id"]
        .clone();
    t.ok(
        "POST",
        "/api/v1/bank/statements",
        json!({ "account": "112", "lines": [{ "date": "2026-03-20", "description": "Phí", "reference": "FT9", "amount": -220_000 }] }),
    )
    .await;
    let stmt = t.int("SELECT id FROM bank_stmt").await;
    let count = t
        .ok(
            "POST",
            "/api/v1/stock/counts",
            json!({ "date": "2026-03-25", "warehouse": "K1", "lines": [{ "item": "H1", "counted_qty": "11" }] }),
        )
        .await;
    let count = t
        .ok(
            "POST",
            &format!("/api/v1/stock/counts/{}/process", count["id"]),
            json!({}),
        )
        .await;
    let gain = count["gain_value"].as_i64().unwrap();
    t.item("A", "155").await;
    let asm = json!({ "kind": "assemble", "date": "2026-03-26", "extra_cost": 50_000,
        "inputs": [{ "item": "H1", "warehouse": "K1", "qty": "1" }],
        "outputs": [{ "item": "A", "warehouse": "K1", "qty": "1" }] });
    for r in [
        t.call("POST", "/api/v1/assemblies", asm.clone()).await,
        t.confirmed("POST", "/api/v1/assemblies", asm).await,
    ] {
        is(&r, 422, "account_missing");
        assert_eq!(r.1["details"]["can_confirm"], false);
        says(&r, "TK ghi Có của chi phí thêm");
    }
    assert_eq!(t.int("SELECT COUNT(*) FROM assembly").await, 0);
    t.ok(
        "POST",
        "/api/v1/stock/costing",
        json!({ "to": "2026-03-31" }),
    )
    .await;

    let ops: Vec<(&str, String, Value)> = vec![
        (
            "mua dịch vụ",
            BUY.into(),
            json!({ "date": "2026-03-06", "partner": "NCC1", "settlement": "credit", "doc_type": "service",
                "invoice": { "form_no": "1", "series": "C26TAA", "number": "0000102", "date": "2026-03-06" },
                "lines": [{ "description": "Phí", "amount": 200_000, "vat_code": "10" }] }),
        ),
        (
            "giảm giá hàng mua",
            "/api/v1/trade/adjustments".into(),
            json!({ "kind": "purchase_discount", "date": "2026-03-20", "partner": "NCC1", "settlement": "credit",
                "lines": [{ "description": "Giảm giá", "amount": 100_000, "vat_code": "10" }] }),
        ),
        (
            "quyết toán tạm ứng",
            "/api/v1/advances/settlements".into(),
            json!({ "date": "2026-03-21", "employee": nv, "advance_account": "141", "memo": "Quyết toán",
                "lines": [{ "debit_account": "", "amount": 300_000, "memo": "Taxi" }] }),
        ),
        (
            "phiếu nhập kho",
            "/api/v1/stock/docs".into(),
            json!({ "kind": "receipt", "reason": "NK_KHAC", "date": "2026-03-22", "warehouse": "K1", "post": true,
                "lines": [{ "item": "H1", "qty": "1", "amount": 100_000 }] }),
        ),
        (
            "xử lý kiểm kê",
            format!("/api/v1/stock/counts/{}/resolutions", count["id"]),
            json!({ "date": "2026-03-28", "decision": "QĐ1", "lines": [{ "side": "gain", "account": "", "amount": gain }] }),
        ),
        (
            "ghi tăng tài sản",
            format!("/api/v1/assets/{fixed}/increase"),
            json!({ "source_account": "", "date": "2026-03-15" }),
        ),
        (
            "đánh giá lại công cụ",
            format!("/api/v1/assets/{tool}/revalue"),
            json!({ "new_cost": 60_000_000, "new_accumulated": 6_000_000, "months": 50, "reserve_account": "", "note": "Hỏng" }),
        ),
        (
            "chứng từ ngân hàng từ sao kê",
            "/api/v1/bank/vouchers".into(),
            json!({ "stmt_ids": [stmt], "lines": [{ "account": "", "amount": 220_000 }] }),
        ),
    ];
    for (name, path, body) in ops {
        let before = (
            t.written().await,
            t.balance("1381").await,
            t.balance("3381").await,
        );
        let r = t.call("POST", &path, body.clone()).await;
        assert_eq!(
            code_of(&r),
            (422, "account_missing".into()),
            "{name}: {}",
            r.1
        );
        assert_eq!(r.1["details"]["can_confirm"], true, "{name}");
        assert!(
            r.1["details"]["lines"][0]["amount"].as_i64().unwrap_or(0) > 0,
            "{name}: {}",
            r.1
        );
        assert_eq!(
            (
                t.written().await,
                t.balance("1381").await,
                t.balance("3381").await
            ),
            before,
            "{name}"
        );
        let flags = t.int("SELECT COUNT(*) FROM voucher_flag").await;
        let (s, v) = t.confirmed("POST", &path, body).await;
        assert_eq!(s, 200, "{name}: {v}");
        assert_ne!(
            (t.balance("1381").await, t.balance("3381").await),
            (before.1, before.2),
            "{name}"
        );
        assert_eq!(
            t.int("SELECT COUNT(*) FROM voucher_flag").await,
            flags + 1,
            "{name}"
        );
    }
    t.verify().await;
}

#[tokio::test]
async fn gl_019_several_sub_accounts_must_be_chosen() {
    let t = T::trade("p7_g19g").await;
    let parent = t.account_id("331").await;
    for c in ["3311", "3312"] {
        t.ok(
            "POST",
            "/api/v1/accounts",
            json!({ "code": c, "name": c, "parent": parent, "policy_note": "" }),
        )
        .await;
    }
    let r = t
        .confirmed("POST", BUY, purchase("0000101", 1_000_000))
        .await;
    is(&r, 422, "account_ambiguous");
    assert_eq!(r.1["details"]["accounts"], json!(["3311", "3312"]));
    let mut b = purchase("0000101", 1_000_000);
    b["settlement_account"] = json!("3312");
    t.ok("POST", BUY, b).await;
    assert_eq!(t.balance("3312").await, -1_100_000);
}

#[tokio::test]
async fn gl_019_an_item_in_several_stock_accounts_must_be_chosen() {
    let t = T::trade("p7_g19h").await;
    for (acc, no) in [("156", "0000101"), ("152", "0000102")] {
        let mut b = purchase(no, 1_000_000);
        b["lines"][0]["stock_account"] = json!(acc);
        t.ok("POST", BUY, b).await;
    }
    let issue =
        json!({ "item": "H1", "warehouse": "K1", "date": "2026-03-10", "qty": "1", "memo": "" });
    let r = t.confirmed("POST", "/api/v1/stock/issues", issue).await;
    is(&r, 409, "choose_inventory_account");
    says(&r, "152");
}

#[tokio::test]
async fn gl_019_an_import_never_waits_on_a_pending_account() {
    let env = vab_testkit::env().await;
    let mut v = vab_testkit::voucher(
        "PKT",
        time::macros::date!(2026 - 03 - 05),
        vec![vab_testkit::line("6427", "111", 1_000)],
    );
    v.lines[0].credit_code = None;
    let e = vab_store_sqlite::request_log::confirm_pending_scope(
        env.db.vouchers_import(&env.admin, &[v]),
    )
    .await
    .unwrap_err();
    assert_eq!(e.code, "account_missing");
    assert_eq!(e.details.unwrap()["can_confirm"], false);
    assert!(!e.message_vi.contains("xác nhận"), "{}", e.message_vi);
    assert!(env.nets().await.is_empty());
}

#[tokio::test]
async fn gl_019_the_preview_still_shows_the_entry() {
    let t = T::trade("p7_g19i").await;
    let mut b = purchase("0000101", 200_000);
    b["doc_type"] = json!("service");
    b["lines"] = json!([{ "description": "Phí", "amount": 200_000, "vat_code": "10" }]);
    let (s, p) = t.api.preview("POST", BUY, b).await;
    assert_eq!(s, 200, "{p}");
    let f = &p["findings"][0];
    assert_eq!(
        (&f["kind"], &f["line"], &f["field"], &f["debit"]),
        (
            &json!("account_missing"),
            &json!(1),
            &json!("debit"),
            &json!("1381")
        )
    );
}

#[tokio::test]
async fn sec_004_branch_and_cash_item_follow_the_right_to_edit_the_voucher() {
    let t = T::new("p7_s4").await;
    t.ok(
        "POST",
        "/api/v1/branches",
        json!({ "code": "CN1", "name": "CN 1" }),
    )
    .await;
    t.ok(
        "POST",
        "/api/v1/cash-items",
        json!({ "code": "CHIX1", "name": "Chi khác", "kind": "chi", "b03": "", "note": "", "active": true }),
    )
    .await;
    let gj = json!({ "function": "general_journal", "actions": 7 });
    t.ok("PUT", "/api/v1/roles/KTTH", json!({ "grants": [gj] }))
        .await;
    t.ok(
        "PUT",
        "/api/v1/roles/KTTT",
        json!({ "grants": [gj, { "function": "cash_payment", "actions": 7 }] }),
    )
    .await;
    let x = t.user("x", &["KTTH"]).await;
    let y = t.user("y", &["KTTT"]).await;
    let z = t.user("z", &["KTTT"]).await;
    let pc = voucher("PC", "2026-01-05", vec![line("6427", "111", 100_000)]);
    let (s, v) = t.send(&y, "POST", V, pc, &[]).await;
    assert_eq!(s, 200, "{v}");
    let id = vid(&v);
    let (branch, item) = (format!("{V}/{id}/branch"), format!("{V}/{id}/cash-item"));
    let cn1 = json!({ "branch": "CN1" });
    let chi = json!({ "item": "CHIX1" });

    is(
        &t.send(&x, "GET", &branch, Value::Null, &[]).await,
        403,
        "forbidden",
    );
    is(
        &t.send(&x, "PUT", &branch, cn1.clone(), &[]).await,
        403,
        "forbidden",
    );
    is(
        &t.send(&x, "PUT", &item, chi.clone(), &[]).await,
        403,
        "forbidden",
    );
    is(
        &t.send(&z, "PUT", &branch, cn1.clone(), &[]).await,
        403,
        "not_own_voucher",
    );
    is(
        &t.send(&z, "PUT", &item, chi.clone(), &[]).await,
        403,
        "not_own_voucher",
    );
    let (s, b) = t.send(&y, "PUT", &branch, cn1.clone(), &[]).await;
    assert_eq!((s, &b["branch"]), (200, &json!("CN1")));
    assert_eq!(t.int("SELECT version FROM voucher").await, 2);
    let (s, b) = t.send(&y, "PUT", &item, chi.clone(), &[]).await;
    assert_eq!((s, &b["item"]), (200, &json!("CHIX1")));

    t.ok("POST", &format!("{V}/{id}/actions/submit"), json!({}))
        .await;
    is(
        &t.call("PUT", &branch, cn1.clone()).await,
        409,
        "invalid_transition",
    );
    is(
        &t.call("PUT", &item, chi.clone()).await,
        409,
        "invalid_transition",
    );
}

#[tokio::test]
async fn sec_008_a_user_outside_the_branch_cannot_switch_to_it() {
    let t = T::new("p7_s8").await;
    for c in ["CN1", "CN2"] {
        t.ok("POST", "/api/v1/branches", json!({ "code": c, "name": c }))
            .await;
    }
    let u = t.user("lan", &["KTTH"]).await;
    let put = |b: &'static str| {
        let (t, u) = (&t, &u);
        async move {
            t.send(
                u,
                "PUT",
                "/api/v1/branches/current",
                json!({ "branch": b }),
                &[],
            )
            .await
        }
    };
    assert_eq!(put("CN2").await.0, 200, "mặc định thuộc mọi chi nhánh");
    t.run("UPDATE app_user SET all_branches = 0 WHERE username = 'lan'")
        .await;
    t.run(
        "INSERT INTO user_branch_access (user_id, branch_id) SELECT u.id, b.id FROM app_user u, branch b \
         WHERE u.username = 'lan' AND b.code = 'CN1'",
    )
    .await;
    let r = put("CN2").await;
    is(&r, 403, "branch_forbidden");
    says(&r, "Bạn không thuộc chi nhánh CN2");
    is(&put("").await, 403, "branch_forbidden");
    assert_eq!(put("CN1").await.0, 200);

    let b = voucher("PKT", "2026-01-05", vec![line("6427", "111", 100_000)]);
    let (_, v) = t.send(&u, "POST", V, b, &[]).await;
    let path = format!("{V}/{}/branch", vid(&v));
    is(
        &t.send(&u, "PUT", &path, json!({ "branch": "CN2" }), &[])
            .await,
        403,
        "branch_forbidden",
    );
    t.ok("PUT", &path, json!({ "branch": "CN2" })).await;
}

#[tokio::test]
async fn gl_011_unposting_a_foreign_payment_gives_its_picks_back() {
    let (api, dir, _) = Api::setup_dirs("p7_g11").await;
    let t = T { api, dir };
    t.run("UPDATE accounting_settings SET foreign_enabled = 1")
        .await;
    t.ok(
        "PUT",
        "/api/v1/exchange-rates",
        json!({ "currency": "USD", "date": "2026-01-02", "rate": "25000" }),
    )
    .await;
    let usd = |ty: &str, date: &str, d: &str, k: &str| {
        let mut v = voucher(
            ty,
            date,
            vec![json!({ "debit_code": d, "credit_code": k, "original": 10_000 })],
        );
        v["currency"] = json!("USD");
        v
    };
    t.ok("POST", POST, usd("BC", "2026-01-02", "112", "711"))
        .await;
    t.ok(
        "PUT",
        "/api/v1/fx-issue/method",
        json!({ "method": "specific_identification" }),
    )
    .await;
    let v = t
        .ok("POST", POST, usd("PKT", "2026-01-10", "156", "112"))
        .await;
    let id = vid(&v);
    let pick = || {
        let t = &t;
        async move {
            let l = t
                .get("/api/v1/fx-issue?from=2026-01-01&to=2026-01-31")
                .await["lines"][0]["line"]
                .clone();
            let s = t
                .get(&format!(
                    "/api/v1/fx-issue/sources?line={}",
                    l.as_str().unwrap()
                ))
                .await["sources"][0]["line"]
                .clone();
            t.call(
                "PUT",
                "/api/v1/fx-issue/picks",
                json!({ "line": l, "picks": [{ "source": s, "original": 10_000 }] }),
            )
            .await
        }
    };
    let first = pick().await;
    assert_eq!(first.0, 200, "{}", first.1);
    t.ok(
        "POST",
        &format!("{V}/{id}/actions/unpost"),
        json!({ "reason": "sửa" }),
    )
    .await;
    assert_eq!(t.int("SELECT COUNT(*) FROM fx_issue_pick").await, 0);
    t.ok("POST", &format!("{V}/{id}/actions/self_post"), json!({}))
        .await;
    let again = pick().await;
    assert_eq!(again.0, 200, "{}", again.1);
    t.ok(
        "POST",
        &format!("{V}/{id}/actions/cancel"),
        json!({ "reason": "hủy" }),
    )
    .await;
    assert_eq!(t.int("SELECT COUNT(*) FROM fx_issue_pick").await, 0);
}

#[tokio::test]
async fn gl_012_the_cash_out_rate_adjustment_is_not_a_receipt() {
    let t = T::new("p7_g12").await;
    t.run("UPDATE accounting_settings SET foreign_enabled = 1")
        .await;
    for (d, r) in [("2026-01-02", "25000"), ("2026-01-20", "27000")] {
        t.ok(
            "PUT",
            "/api/v1/exchange-rates",
            json!({ "currency": "USD", "date": d, "rate": r }),
        )
        .await;
    }
    let method = |m: &'static str| {
        let t = &t;
        async move {
            t.ok("PUT", "/api/v1/fx-issue/method", json!({ "method": m }))
                .await
        }
    };
    let usd = |ty: &str, date: &str, d: &str, k: &str, original: i64| {
        let mut v = voucher(
            ty,
            date,
            vec![json!({ "debit_code": d, "credit_code": k, "original": original })],
        );
        v["currency"] = json!("USD");
        v
    };
    t.ok("POST", POST, usd("BC", "2026-01-02", "112", "711", 10_000))
        .await;
    t.ok("POST", POST, usd("BC", "2026-01-20", "112", "711", 10_000))
        .await;
    method("specific_identification").await;
    t.ok("POST", POST, usd("PKT", "2026-01-25", "156", "112", 5_000))
        .await;
    method("weighted_average").await;
    const SUM: &str = "/api/v1/cash-items/summary?from=2026-01-01&to=2026-01-31";
    let before = t.get(SUM).await;
    let r = t
        .ok(
            "POST",
            "/api/v1/fx-issue",
            json!({ "from": "2026-01-01", "to": "2026-01-31" }),
        )
        .await;
    assert!(r["entry_no"].is_i64(), "{r}");
    assert_eq!(t.get(SUM).await, before);
}

#[tokio::test]
async fn gl_013_the_cash_out_rate_is_not_booked_before_a_later_revaluation() {
    let t = T::new("p7_g13").await;
    t.run("UPDATE accounting_settings SET foreign_enabled = 1")
        .await;
    for (d, r) in [
        ("2026-01-02", "25000"),
        ("2026-01-20", "27000"),
        ("2026-03-31", "25500"),
    ] {
        t.ok(
            "PUT",
            "/api/v1/exchange-rates",
            json!({ "currency": "USD", "date": d, "rate": r }),
        )
        .await;
    }
    let method = "/api/v1/fx-issue/method";
    let usd = |ty: &str, date: &str, d: &str, k: &str, original: i64| {
        let mut v = voucher(
            ty,
            date,
            vec![json!({ "debit_code": d, "credit_code": k, "original": original })],
        );
        v["currency"] = json!("USD");
        v
    };
    t.ok("POST", POST, usd("BC", "2026-01-02", "112", "711", 10_000))
        .await;
    t.ok("POST", POST, usd("BC", "2026-01-20", "112", "711", 10_000))
        .await;
    t.ok(
        "PUT",
        method,
        json!({ "method": "specific_identification" }),
    )
    .await;
    t.ok("POST", POST, usd("PKT", "2026-01-25", "156", "112", 5_000))
        .await;
    t.ok("PUT", method, json!({ "method": "weighted_average" }))
        .await;
    t.ok(
        "POST",
        "/api/v1/closing/fx-revaluation",
        json!({ "date": "2026-03-31" }),
    )
    .await;
    assert_eq!(t.balance("112").await, 3_825_000);

    let issue = |to: &'static str| {
        let t = &t;
        async move {
            t.call(
                "POST",
                "/api/v1/fx-issue",
                json!({ "from": "2026-01-01", "to": to }),
            )
            .await
        }
    };
    let r = issue("2026-01-31").await;
    is(&r, 409, "not_latest_run");
    says(&r, "31/03/2026");
    assert_eq!(t.balance("112").await, 3_825_000);

    let r = issue("2026-03-31").await;
    assert_eq!(r.0, 200, "{}", r.1);
    t.ok(
        "POST",
        "/api/v1/closing/fx-revaluation",
        json!({ "date": "2026-03-31" }),
    )
    .await;
    assert_eq!(t.balance("112").await, 3_825_000);
    t.verify().await;
}

#[tokio::test]
async fn gl_016_a_voucher_on_a_parent_account_is_not_undone_after_the_split() {
    let t = T::new("p7_g16").await;
    let v = t
        .ok(
            "POST",
            POST,
            voucher("PKT", "2026-01-05", vec![line("1388", "111", 100_000_000)]),
        )
        .await;
    let id = vid(&v);
    let parent = t.account_id("1388").await;
    t.ok(
        "POST",
        "/api/v1/accounts",
        json!({ "code": "13881", "name": "x", "parent": parent, "move_balance": "2026-01-31" }),
    )
    .await;
    assert_eq!(t.balance("13881").await, 100_000_000);
    let moved = t
        .text("SELECT lower(hex(id)) FROM voucher WHERE memo LIKE '%13881%'")
        .await;
    let moved = uuid::Uuid::parse_str(&moved).unwrap().to_string();
    for id in [&id, &moved] {
        for action in ["cancel", "unpost"] {
            let r = t
                .call(
                    "POST",
                    &format!("{V}/{id}/actions/{action}"),
                    json!({ "reason": "x" }),
                )
                .await;
            is(&r, 422, "account_not_postable");
            says(&r, "1388");
            says(&r, "tài khoản con");
        }
        let c = t.get(&format!("{V}/{id}/cancel-check")).await;
        assert_eq!(c["blocked"]["code"], "account_not_postable", "{c}");
    }
    assert_eq!(t.balance("13881").await, 100_000_000);
    assert_eq!(t.balance("1388").await, 100_000_000, "chỉ còn ở TK con");
}

#[tokio::test]
async fn pay_006_a_refunded_salary_advance_is_not_undone() {
    let t = T::new("p7_p6").await;
    let e = t
        .ok(
            "POST",
            "/api/v1/payroll/employees",
            json!({ "code": "NV1", "name": "Nguyễn An", "group": "admin", "base_salary": 30_000_000, "insurance_salary": 5_310_000,
                    "insured": true, "unemployment": true, "start_date": "2026-01-01", "tax_code": "8000000001" }),
        )
        .await["id"]
        .clone();
    let cash = |amount: i64, date: &str| json!({ "employee_id": e, "date": date, "amount": amount, "account": "111" });
    t.ok(
        "POST",
        "/api/v1/payroll/advances",
        cash(5_000_000, "2026-05-10"),
    )
    .await;
    t.run(
        "INSERT OR IGNORE INTO salary_advance_doc (voucher_id, employee_id, kind, doc_date, amount, account, created_at) \
         SELECT v.id, m.id, 'advance', v.voucher_date, 5000000, '141', v.created_at FROM voucher v, employee m",
    )
    .await;
    let id = t
        .text("SELECT lower(hex(voucher_id)) FROM salary_advance_doc")
        .await;
    let id = uuid::Uuid::parse_str(&id).unwrap().to_string();
    let why = json!({ "reason": "thử" });
    let act = |a: &str| format!("{V}/{id}/actions/{a}");
    t.ok(
        "POST",
        "/api/v1/payroll/advances/refund",
        cash(2_000_000, "2026-06-20"),
    )
    .await;
    for a in ["unpost", "cancel"] {
        let r = t.call("POST", &act(a), why.clone()).await;
        is(&r, 409, "advance_over_balance");
        says(&r, "NV1");
        says(&r, "2.000.000");
    }
    let c = t.get(&format!("{V}/{id}/cancel-check")).await;
    assert_eq!(c["blocked"]["code"], "advance_over_balance", "{c}");
    t.ok(
        "POST",
        "/api/v1/payroll/advances",
        cash(2_000_000, "2026-05-12"),
    )
    .await;
    t.ok("POST", &act("cancel"), why).await;
    assert_eq!(t.balance("141").await, 0);
}

#[tokio::test]
async fn gl_022_a_cash_item_used_in_a_locked_period_keeps_its_b03_code() {
    let t = T::new("p7_g22").await;
    let item = |id: &Value, name: &str, kind: &str, b03: &str| json!({ "id": id, "code": "THULAI", "name": name, "kind": kind, "b03": b03, "note": "", "active": true });
    let id = t
        .ok(
            "POST",
            "/api/v1/cash-items",
            item(&Value::Null, "Thu lãi", "thu", "27"),
        )
        .await["id"]
        .clone();
    t.ok(
        "POST",
        "/api/v1/cash-items",
        item(&id, "Thu lãi", "thu", "06"),
    )
    .await;
    let log = t
        .text("SELECT detail FROM audit_event WHERE kind = 'cash_item_updated' ORDER BY seq DESC LIMIT 1")
        .await;
    assert!(log.contains("27") && log.contains("06"), "{log}");
    t.ok(
        "POST",
        "/api/v1/cash-items",
        item(&id, "Thu lãi", "thu", "27"),
    )
    .await;

    let v = t
        .ok(
            "POST",
            V,
            voucher("PT", "2026-01-05", vec![line("111", "515", 1_000_000)]),
        )
        .await;
    let v = vid(&v);
    t.ok(
        "PUT",
        &format!("{V}/{v}/cash-item"),
        json!({ "item": "THULAI" }),
    )
    .await;
    t.ok("POST", &format!("{V}/{v}/actions/self_post"), json!({}))
        .await;
    t.lock("2026-01").await;
    for (kind, b03) in [("thu", "06"), ("ca", "27")] {
        let r = t
            .call(
                "POST",
                "/api/v1/cash-items",
                item(&id, "Thu lãi", kind, b03),
            )
            .await;
        is(&r, 409, "cash_item_in_use");
        says(&r, "1 chứng từ");
        says(&r, "lập mục mới");
    }
    t.ok(
        "POST",
        "/api/v1/cash-items",
        item(&id, "Lãi tiền gửi", "thu", "27"),
    )
    .await;
}

#[tokio::test]
async fn gl_022_a_lock_date_inside_a_month_keeps_the_b03_code_too() {
    let t = T::new("p7_g22n").await;
    let item = |id: &Value, b03: &str| json!({ "id": id, "code": "THULAI", "name": "Thu lãi", "kind": "thu", "b03": b03, "note": "", "active": true });
    let id = t
        .ok("POST", "/api/v1/cash-items", item(&Value::Null, "27"))
        .await["id"]
        .clone();
    let v = t
        .ok(
            "POST",
            V,
            voucher("PT", "2026-01-05", vec![line("111", "515", 1_000_000)]),
        )
        .await;
    let v = vid(&v);
    t.ok(
        "PUT",
        &format!("{V}/{v}/cash-item"),
        json!({ "item": "THULAI" }),
    )
    .await;
    t.ok("POST", &format!("{V}/{v}/actions/self_post"), json!({}))
        .await;
    let lock =
        |d: &str| json!({ "date": d, "reason": "khóa sổ", "acknowledged": true, "confirm": true });
    t.ok("POST", "/api/v1/periods/lock-date", lock("2026-01-04"))
        .await;
    t.ok("POST", "/api/v1/cash-items", item(&id, "06")).await;
    t.ok("POST", "/api/v1/cash-items", item(&id, "27")).await;
    t.ok("POST", "/api/v1/periods/lock-date", lock("2026-01-15"))
        .await;
    let r = t.call("POST", "/api/v1/cash-items", item(&id, "06")).await;
    is(&r, 409, "cash_item_in_use");
}

#[tokio::test]
async fn sec_023_a_viewer_deleting_a_posted_voucher_is_refused_for_rights() {
    let t = T::new("p7_s23").await;
    let v = t
        .ok(
            "POST",
            POST,
            voucher("PKT", "2026-01-05", vec![line("6427", "111", 100_000)]),
        )
        .await;
    let path = format!("{V}/{}", vid(&v));
    t.ok(
        "PUT",
        "/api/v1/roles/KTTH",
        json!({ "grants": [{ "function": "general_journal", "actions": 1 }] }),
    )
    .await;
    let u = t.user("xem", &["KTTH"]).await;
    is(
        &t.send(&u, "DELETE", &path, Value::Null, &[]).await,
        403,
        "forbidden",
    );
    let mut b = voucher("PKT", "2026-01-05", vec![line("6427", "111", 1)]);
    b["version"] = v["voucher"]["version"].clone();
    is(&t.send(&u, "PUT", &path, b, &[]).await, 403, "forbidden");
    is(
        &t.call("DELETE", &path, Value::Null).await,
        409,
        "invalid_transition",
    );
}

#[tokio::test]
async fn trade_022_the_suggested_number_is_taken_when_typed_on_an_edit() {
    let t = T::trade("p7_t22").await;
    let r = t.ok("POST", BUY, purchase("0000101", 1_000_000)).await;
    t.ok("POST", BUY, purchase("0000102", 1_000_000)).await;
    const NEXT: &str = "/api/v1/vouchers/next-no?type=PKT&date=2026-03-05";
    let next = || {
        let t = &t;
        async move {
            let n = t.get(NEXT).await;
            n["voucher_no"].as_str().unwrap().to_owned()
        }
    };
    let no = next().await;
    let old = r["voucher_no"].as_str().unwrap().to_owned();
    let e = t
        .edit_doc(&r["voucher_id"], |i| i["voucher_no"] = json!(no))
        .await;
    assert_eq!(e["voucher_no"], json!(no));
    assert_ne!(old, no);
    assert_ne!(next().await, no);
    let v = t
        .ok(
            "POST",
            V,
            voucher("PKT", "2026-03-05", vec![line("6427", "111", 1)]),
        )
        .await;
    let no = next().await;
    let mut b = voucher("PKT", "2026-03-05", vec![line("6427", "111", 2)]);
    b["version"] = v["voucher"]["version"].clone();
    b["voucher_no"] = json!(no);
    let v = t.ok("PUT", &format!("{V}/{}", vid(&v)), b).await;
    assert_eq!(v["voucher"]["voucher_no"], json!(no));
}

#[tokio::test]
async fn web_010_editing_a_voucher_without_its_version_is_refused() {
    let t = T::new("p7_w10").await;
    let v = t
        .ok(
            "POST",
            V,
            voucher("PKT", "2026-01-05", vec![line("6427", "111", 1_000)]),
        )
        .await;
    let path = format!("{V}/{}", vid(&v));
    let mut b = voucher("PKT", "2026-01-05", vec![line("6427", "111", 2_000)]);
    let r = t.call("PUT", &path, b.clone()).await;
    is(&r, 428, "version_required");
    says(&r, "Tải lại");
    b["version"] = json!(9);
    is(
        &t.call("PUT", &path, b.clone()).await,
        409,
        "version_conflict",
    );
    b["version"] = json!(1);
    t.ok("PUT", &path, b).await;
}

#[tokio::test]
async fn web_001_the_cash_item_is_saved_with_the_voucher() {
    let t = T::new("p7_w1").await;
    for (code, kind) in [("CHIX1", "chi"), ("THUX1", "thu")] {
        t.ok(
            "POST",
            "/api/v1/cash-items",
            json!({ "code": code, "name": code, "kind": kind, "b03": "", "note": "", "active": true }),
        )
        .await;
    }
    let pc = |item: Value| {
        let mut v = voucher("PC", "2026-03-05", vec![line("6427", "111", 1_000_000)]);
        v["cash_item"] = item;
        v
    };
    const LINKED: &str = "SELECT COALESCE(group_concat(c.code), '') FROM voucher_cash_item v JOIN cash_item c ON c.id = v.item_id";
    let before = t.written().await;
    let r = t.call("POST", POST, pc(json!("THUX1"))).await;
    is(&r, 400, "invalid_input");
    assert_eq!(t.written().await, before);
    let v = t.ok("POST", POST, pc(json!("CHIX1"))).await;
    assert_eq!(v["voucher"]["status"], "posted");
    assert_eq!(t.text(LINKED).await, "CHIX1");
    let id = vid(&v);
    let v = t
        .ok(
            "POST",
            &format!("{V}/{id}/actions/unpost"),
            json!({ "reason": "sửa" }),
        )
        .await;
    let mut b = pc(Value::Null);
    b["version"] = v["voucher"]["version"].clone();
    let v = t.ok("PUT", &format!("{V}/{id}"), b).await;
    assert_eq!(t.text(LINKED).await, "CHIX1");
    let mut b = pc(json!(""));
    b["version"] = v["voucher"]["version"].clone();
    t.ok("PUT", &format!("{V}/{id}"), b).await;
    assert_eq!(t.text(LINKED).await, "");
}

#[tokio::test]
async fn web_004_the_request_key_belongs_to_the_person_who_sent_it() {
    let env = vab_testkit::env().await;
    let u = env.user("lan", &["KTTH"], true).await;
    let mk = |amount: i64| {
        vab_testkit::voucher(
            "PKT",
            time::macros::date!(2026 - 03 - 05),
            vec![vab_testkit::line("6427", "111", amount)],
        )
    };
    let mine = env
        .db
        .save_voucher(&env.admin, None, &mk(1_000), Some("k-1"))
        .await
        .unwrap();
    let other = env
        .db
        .save_voucher(&u, None, &mk(2_000), Some("k-1"))
        .await
        .unwrap();
    assert_ne!(mine.voucher.id, other.voucher.id);
    assert_eq!(other.voucher.lines[0].amount.amount.get(), 2_000);
    for (who, id) in [(&env.admin, mine.voucher.id), (&u, other.voucher.id)] {
        let again = env
            .db
            .save_voucher(who, None, &mk(9), Some("k-1"))
            .await
            .unwrap();
        assert_eq!(again.voucher.id, id);
    }
}

#[tokio::test]
async fn trade_004_leading_zeros_do_not_hide_a_duplicate_invoice() {
    let t = T::trade("p7_t4").await;
    t.ok("POST", BUY, purchase("0000101", 1_000_000)).await;
    let inv = |number: &str| {
        json!({ "kind": "gtgt", "form_no": "1", "series": "C26TAA", "number": number, "date": "2026-03-05",
            "direction": "input", "party_tax_code": "0101234567", "party_name": "NCC1" })
    };
    let v = |number: &str| {
        let mut goods = line("6427", "331", 1_000_000);
        goods["tax"] =
            json!({ "group": "g1", "role": "goods", "vat_code": "10", "invoice": inv(number) });
        let mut vat = line("1331", "331", 100_000);
        vat["tax"] =
            json!({ "group": "g1", "role": "vat", "vat_code": "10", "invoice": inv(number) });
        (goods, vat)
    };
    let id = t.object_id("NCC1").await;
    for (number, dup) in [("101", true), ("00101", true), ("1010", false)] {
        let (mut a, mut b) = v(number);
        a["credit_object"] = id.clone();
        b["credit_object"] = id.clone();
        let r = t
            .ok("POST", V, voucher("PKT", "2026-03-06", vec![a, b]))
            .await;
        let found = r["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|w| w["code"] == "invoice_duplicate");
        assert_eq!(found, dup, "{number}: {}", r["warnings"]);
        t.ok("DELETE", &format!("{V}/{}", vid(&r)), Value::Null)
            .await;
    }
}
