use crate::common::Api;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use vab_testkit::*;

struct S {
    env: TestEnv,
    api: Api,
}

async fn setup(foreign: bool) -> S {
    let env = env_with(foreign).await;
    let state = vab_api::AppState::new(&env.dir);
    state.insert("test", env.db.clone()).await;
    let api = Api {
        app: vab_api::router(state),
        token: format!("test~{}", env.admin_token),
    };
    let s = S { env, api };
    s.ok(
        "POST",
        "/stock/warehouses",
        json!({ "code": "K1", "name": "Kho K1" }),
    )
    .await;
    for code in ["H1", "H2", "H3"] {
        s.ok(
            "POST",
            "/stock/items",
            json!({ "code": code, "name": format!("Hàng {code}"), "unit": "cái", "method": "moving_average",
                    "inventory_account": "156", "cogs_account": "632" }),
        )
        .await;
    }
    for (code, kind, tax) in [
        ("NCC1", "supplier", "0101234567"),
        ("NCC2", "supplier", "0309999999"),
        ("KH1", "customer", "0100109106"),
    ] {
        s.ok(
            "POST",
            "/objects",
            json!({ "code": code, "name": format!("Đối tượng {code}"), "kind": kind, "tax_code": tax, "address": "" }),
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
        code: &str,
    ) -> String {
        let (s, v) = self.call(method, path, body).await;
        assert_eq!(
            (s.as_u16(), v["code"].as_str().unwrap_or_default()),
            (status, code),
            "{method} {path}: {v}"
        );
        v["message_vi"].as_str().unwrap_or_default().to_owned()
    }

    async fn net(&self, account: &str) -> i64 {
        self.env.nets().await.get(account).copied().unwrap_or(0)
    }

    async fn count(&self, sql: &'static str) -> i64 {
        let mut c = self.env.db.write_conn().await.expect("conn");
        sqlx::query_scalar(sql).fetch_one(&mut *c).await.expect(sql)
    }

    async fn member(&self, name: &str, grants: Value) -> S2<'_> {
        self.ok("PUT", "/roles/KTTH", json!({ "grants": grants }))
            .await;
        self.env.user(name, &["KTTH"], true).await;
        let login = self
            .env
            .db
            .login(name, "matkhau-456")
            .await
            .expect("login member");
        S2 {
            app: &self.api,
            token: format!("test~{}", login.token),
        }
    }

    async fn import_xml(&self, xml: &str) {
        let req = Request::builder()
            .method("POST")
            .uri("/api/v1/gdt/invoices/import?direction=purchase")
            .header("authorization", format!("Bearer {}", self.api.token))
            .header("content-type", "application/octet-stream")
            .body(Body::from(xml.to_owned()))
            .unwrap();
        let resp = self.api.app.clone().oneshot(req).await.unwrap();
        let status = resp.status();
        let body = resp.into_body().collect().await.unwrap().to_bytes();
        assert!(
            status.is_success(),
            "{status} {}",
            String::from_utf8_lossy(&body)
        );
    }
}

struct S2<'a> {
    app: &'a Api,
    token: String,
}

impl S2<'_> {
    async fn call(&self, method: &str, path: &str, body: Value) -> (StatusCode, Value) {
        let api = Api {
            app: self.app.app.clone(),
            token: self.token.clone(),
        };
        let body = (!body.is_null()).then_some(body);
        api.json(method, &format!("/api/v1{path}"), body).await
    }

    async fn status(&self, method: &str, path: &str, body: Value) -> u16 {
        self.call(method, path, body).await.0.as_u16()
    }
}

fn inv(number: &str, date: &str) -> Value {
    json!({ "form_no": "1", "series": "C26TBB", "number": number, "date": date })
}

fn id_of(v: &Value) -> String {
    v["voucher_id"].as_str().unwrap().to_owned()
}

fn purchase(number: &str) -> Value {
    json!({ "date": "2026-03-05", "partner": "NCC1", "invoice": inv(number, "2026-03-05"),
            "lines": [{ "item": "H1", "warehouse": "K1", "qty": "10", "amount": 1_000_000, "vat_code": "10" }] })
}

fn sale(number: &str) -> Value {
    json!({ "date": "2026-03-10", "partner": "KH1", "invoice": inv(number, "2026-03-10"),
            "lines": [{ "description": "Dịch vụ", "amount": 1_000_000, "vat_code": "10" }] })
}

const ALL: i64 = 1023;

fn grants(sale: i64, purchase: i64) -> Value {
    json!([
        { "function": "trade", "actions": ALL },
        { "function": "sale", "actions": sale },
        { "function": "purchase", "actions": purchase },
        { "function": "general_journal", "actions": ALL },
        { "function": "reports", "actions": ALL },
    ])
}

#[tokio::test]
async fn trade_003_a_role_without_purchase_rights_cannot_see_or_cancel_purchase_documents() {
    let s = setup(false).await;
    let buy = s.ok("POST", "/trade/purchases", purchase("101")).await;
    let pid = id_of(&buy);
    let sid = id_of(&s.ok("POST", "/trade/sales", sale("201")).await);
    let cost = s
        .ok(
            "POST",
            "/trade/purchase-costs",
            json!({ "date": "2026-03-06", "partner": "NCC2", "amount": 100_000, "settlement": "credit",
                    "description": "Vận chuyển", "memo": "", "allocate": "value",
                    "targets": [{ "voucher_id": pid }] }),
        )
        .await;
    let cid = id_of(&cost);
    let u = s.member("an", grants(ALL, 0)).await;
    let cancel = json!({ "reason": "thử" });
    let range = "from=2026-01-01&to=2026-12-31";
    for (method, path, body) in [
        (
            "GET",
            format!("/trade/documents?kind=purchase&{range}"),
            Value::Null,
        ),
        (
            "GET",
            format!("/trade/documents?kind=purchase&offset=0&{range}"),
            Value::Null,
        ),
        (
            "GET",
            format!("/trade/documents/grid?kind=purchase&{range}"),
            Value::Null,
        ),
        ("GET", format!("/trade/documents/{pid}"), Value::Null),
        ("GET", format!("/trade/documents/{pid}/input"), Value::Null),
        ("GET", format!("/trade/documents/{pid}/due"), Value::Null),
        (
            "PUT",
            format!("/trade/documents/{pid}/due"),
            json!({ "due_date": "2026-04-01" }),
        ),
        (
            "POST",
            format!("/trade/documents/{pid}/cancel"),
            cancel.clone(),
        ),
        (
            "POST",
            format!("/trade/documents/{pid}/unpost"),
            cancel.clone(),
        ),
        ("GET", format!("/trade/purchase-costs?{range}"), Value::Null),
        ("GET", format!("/trade/purchase-costs/{cid}"), Value::Null),
        (
            "POST",
            format!("/trade/purchase-costs/{cid}/cancel"),
            cancel.clone(),
        ),
        (
            "GET",
            format!("/trade/invoice-receipts?{range}"),
            Value::Null,
        ),
        (
            "GET",
            format!("/trade/invoice-receipts/candidates?{range}"),
            Value::Null,
        ),
        (
            "GET",
            "/trade/transit-open?as_of=2026-12-31".to_owned(),
            Value::Null,
        ),
        (
            "GET",
            format!("/trade/transit-arrivals?{range}"),
            Value::Null,
        ),
    ] {
        assert_eq!(u.status(method, &path, body).await, 403, "{method} {path}");
    }
    let (st, list) = u
        .call("GET", &format!("/trade/documents?{range}"), Value::Null)
        .await;
    assert_eq!(st, StatusCode::OK, "{list}");
    let kinds: Vec<&str> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["sale"], "{list}");
    assert_eq!(
        u.status("GET", &format!("/trade/documents/{sid}"), Value::Null)
            .await,
        200
    );
    let (_, denied) = u
        .call(
            "POST",
            &format!("/trade/documents/{pid}/cancel"),
            json!({ "reason": "thử" }),
        )
        .await;
    assert!(
        denied["message_vi"].as_str().unwrap().contains("Mua hàng"),
        "{denied}"
    );
    assert_eq!(
        s.count("SELECT COUNT(*) FROM voucher WHERE status = 'posted'")
            .await,
        3
    );
}

#[tokio::test]
async fn trade_003_the_other_way_round_and_with_neither_right() {
    let s = setup(false).await;
    let pid = id_of(&s.ok("POST", "/trade/purchases", purchase("101")).await);
    let sid = id_of(&s.ok("POST", "/trade/sales", sale("201")).await);
    let range = "from=2026-01-01&to=2026-12-31";
    let u = s.member("binh", grants(0, ALL)).await;
    for path in [
        format!("/trade/documents/{sid}"),
        format!("/trade/documents?kind=sale&{range}"),
    ] {
        assert_eq!(u.status("GET", &path, Value::Null).await, 403, "{path}");
    }
    assert_eq!(
        u.status("GET", &format!("/trade/documents/{pid}"), Value::Null)
            .await,
        200
    );
    assert_eq!(
        u.status(
            "POST",
            &format!("/trade/documents/{sid}/cancel"),
            json!({ "reason": "x" })
        )
        .await,
        403
    );
    let none = s.member("chi", grants(0, 0)).await;
    assert_eq!(
        none.status("GET", &format!("/trade/documents?{range}"), Value::Null)
            .await,
        403
    );
}

async fn contract(s: &S, side: &str, code: &str, partner: &str, value: i64) -> String {
    let v = s
        .ok(
            "POST",
            &format!("/{side}-contracts"),
            json!({ "side": side, "code": code, "name": code, "partner_code": partner,
                    "signed_date": "2026-03-01", "value": value }),
        )
        .await;
    v["id"].as_str().unwrap().to_owned()
}

async fn invoiced(s: &S, side: &str, id: &str) -> i64 {
    s.ok(
        "GET",
        &format!("/{side}-contracts/{id}?as_of=2026-12-31"),
        Value::Null,
    )
    .await["invoiced"]
        .as_i64()
        .unwrap()
}

async fn by_contract(s: &S, account: &str) -> Vec<(String, i64, i64)> {
    let v = s
        .ok(
            "GET",
            &format!("/reports/partner-balances?account={account}&from=2026-01-01&to=2026-12-31&group_by=contract"),
            Value::Null,
        )
        .await;
    v["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["group_code"].as_str().unwrap().to_owned(),
                r["debit"].as_i64().unwrap(),
                r["credit"].as_i64().unwrap(),
            )
        })
        .collect()
}

fn contract_line(amount: i64, code: Option<&str>, vat: &str) -> Value {
    json!({ "description": "Dịch vụ", "amount": amount, "vat_code": vat, "dims": { "contract": code } })
}

#[tokio::test]
async fn trade_007_contract_progress_includes_the_vat_of_its_own_lines() {
    let s = setup(false).await;
    let a = contract(&s, "sale", "HD01", "KH1", 2_000_000).await;
    let b = contract(&s, "sale", "HD02", "KH1", 2_000_000).await;
    let body = json!({ "date": "2026-03-10", "partner": "KH1", "invoice": inv("201", "2026-03-10"),
        "lines": [contract_line(333_335, Some("HD01"), "10"), contract_line(666_670, Some("HD02"), "10"),
                  contract_line(100_000, None, "10")] });
    s.ok("POST", "/trade/sales", body).await;
    let (va, vb) = (
        invoiced(&s, "sale", &a).await - 333_335,
        invoiced(&s, "sale", &b).await - 666_670,
    );
    let total = -s.net("33311").await;
    assert_eq!(total, 110_001, "33.334 + 66.667 + 10.000");
    assert_eq!(
        va + vb + 10_000,
        total,
        "phần thuế của hai hợp đồng và phần không hợp đồng"
    );
    assert!(
        (33_333..=33_334).contains(&va) && (66_667..=66_668).contains(&vb),
        "{va} {vb}"
    );
    let rows = by_contract(&s, "131").await;
    assert_eq!(rows.iter().map(|r| r.1).sum::<i64>(), 1_100_005 + total);
    assert!(rows.contains(&("HD01".into(), 333_335 + va, 0)), "{rows:?}");
    let book = s
        .ok(
            "GET",
            "/reports/vat/invoices?direction=output&from=2026-03-01&to=2026-03-31",
            Value::Null,
        )
        .await;
    let lines = book["rows"].as_array().unwrap();
    assert_eq!(lines.len(), 1, "{book}");
    assert_eq!(lines[0]["base"], 1_100_005);
    assert_eq!(lines[0]["vat"], total);
}

#[tokio::test]
async fn trade_007_no_vat_lines_and_purchase_contracts() {
    let s = setup(false).await;
    let sale_hd = contract(&s, "sale", "HD01", "KH1", 1_000_000).await;
    let buy_hd = contract(&s, "purchase", "MH01", "NCC1", 1_100_000).await;
    let body = json!({ "date": "2026-03-10", "partner": "KH1", "invoice": inv("201", "2026-03-10"),
        "lines": [contract_line(1_000_000, Some("HD01"), "KCT")] });
    s.ok("POST", "/trade/sales", body).await;
    assert_eq!(invoiced(&s, "sale", &sale_hd).await, 1_000_000);
    let mut p = purchase("101");
    p["lines"][0]["dims"] = json!({ "contract": "MH01" });
    s.ok("POST", "/trade/purchases", p).await;
    assert_eq!(invoiced(&s, "purchase", &buy_hd).await, 1_100_000);
}

#[tokio::test]
async fn trade_007_a_later_invoice_receipt_counts_its_vat_on_the_contract() {
    let s = setup(false).await;
    let buy_hd = contract(&s, "purchase", "MH01", "NCC1", 1_100_000).await;
    let body = json!({ "date": "2026-03-05", "partner": "NCC1",
        "lines": [{ "item": "H1", "warehouse": "K1", "qty": "10", "amount": 1_000_000, "dims": { "contract": "MH01" } }] });
    let pid = id_of(&s.ok("POST", "/trade/purchases", body).await);
    s.ok(
        "POST",
        "/trade/invoice-receipts",
        receipt(&pid, "2026-03-20", "501", "10"),
    )
    .await;
    assert_eq!(invoiced(&s, "purchase", &buy_hd).await, 1_100_000);
}

#[tokio::test]
async fn trade_007_old_documents_whose_vat_line_has_no_contract_are_still_counted() {
    let s = setup(false).await;
    let a = contract(&s, "sale", "HD01", "KH1", 1_100_000).await;
    let body = json!({ "date": "2026-03-10", "partner": "KH1", "invoice": inv("201", "2026-03-10"),
        "lines": [contract_line(1_000_000, Some("HD01"), "10")] });
    s.ok("POST", "/trade/sales", body).await;
    {
        let mut c = s.env.db.write_conn().await.expect("conn");
        sqlx::query("DROP TRIGGER ledger_line_append_only_u")
            .execute(&mut *c)
            .await
            .expect("drop");
        sqlx::query(
            "UPDATE ledger_line SET dim_contract = NULL WHERE (entry_id, line_no) IN (SELECT l.entry_id, l.line_no \
             FROM ledger_line l JOIN account a ON a.id = l.account_id JOIN account x ON x.id = l.contra_account_id \
             WHERE a.code LIKE '3331%' OR x.code LIKE '3331%')",
        )
        .execute(&mut *c)
        .await
        .expect("update");
    }
    assert_eq!(invoiced(&s, "sale", &a).await, 1_100_000);
    let rows = by_contract(&s, "131").await;
    assert_eq!(rows, [("HD01".to_owned(), 1_100_000, 0)]);
}

#[tokio::test]
async fn trade_009_a_cost_invoice_split_over_three_lines_posts_the_invoice_vat() {
    let s = setup(false).await;
    let lines: Vec<Value> = ["H1", "H2", "H3"]
        .iter()
        .map(|h| json!({ "item": h, "warehouse": "K1", "qty": "1", "amount": 1_000_000 }))
        .collect();
    let body = json!({ "date": "2026-03-05", "partner": "NCC1", "lines": lines,
        "costs": [{ "description": "Vận chuyển", "amount": 1_000_000, "partner": "NCC2", "vat_code": "10",
                    "invoice": inv("55", "2026-03-05") }] });
    s.ok("POST", "/trade/purchases", body).await;
    assert_eq!(s.net("156").await, 4_000_000);
    assert_eq!(s.net("1331").await, 100_000);
}

const XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?><HDon><DLHDon><TTChung><KHMSHDon>1</KHMSHDon><KHHDon>C26TAA</KHHDon><SHDon>777</SHDon><NLap>2026-03-05</NLap><DVTTe>VND</DVTTe></TTChung><NDHDon><NBan><Ten>Công ty A</Ten><MST>0101234567</MST></NBan><NMua><Ten>ABC</Ten><MST>0101234567</MST></NMua><DSHHDVu><HHDVu><THHDVu>Tiep khach</THHDVu><SLuong>1</SLuong><ThTien>1000000</ThTien><TSuat>10%</TSuat><TThue>100000</TThue></HHDVu></DSHHDVu><TToan><TgTCThue>1000000</TgTCThue><TgTThue>100000</TgTThue><TgTTTBSo>1100000</TgTTTBSo></TToan></NDHDon></DLHDon></HDon>"#;

fn receipt(source: &str, date: &str, number: &str, vat_code: &str) -> Value {
    json!({ "date": date, "partner": "NCC1", "sources": [source], "settlement": "credit", "memo": "",
            "invoice": { "form_no": "1", "series": "C26TAA", "number": number, "date": date },
            "lines": [{ "voucher_id": source, "line_no": 1, "vat_code": vat_code }] })
}

#[tokio::test]
async fn trade_013_a_fully_non_deductible_invoice_is_known_as_booked() {
    let s = setup(false).await;
    s.import_xml(XML).await;
    let nd = json!({ "date": "2026-03-05", "partner": "NCC1",
        "invoice": { "form_no": "1", "series": "C26TAA", "number": "777", "date": "2026-03-05" },
        "lines": [{ "description": "Tiếp khách", "account": "6428", "amount": 1_000_000, "vat_code": "10",
                    "non_deductible": true }] });
    let doc = s.ok("POST", "/trade/purchases", nd).await;
    let list = s
        .ok(
            "GET",
            "/gdt/invoices?direction=purchase&from=2026-03-01&to=2026-03-31",
            Value::Null,
        )
        .await;
    assert_eq!(list[0]["voucher_no"], doc["voucher_no"], "{list}");
    s.refused(
        "PUT",
        "/gdt/skipped",
        json!({ "direction": "purchase", "reason": "thử",
                "keys": [{ "seller_tax_code": "0101234567", "series": "C26TAA", "number": "777" }] }),
        409,
        "einv_booked",
    )
    .await;
    let plain = json!({ "date": "2026-03-06", "partner": "NCC1",
        "lines": [{ "description": "Dịch vụ", "account": "6428", "amount": 500_000 }] });
    let src = id_of(&s.ok("POST", "/trade/purchases", plain).await);
    s.refused(
        "POST",
        "/trade/invoice-receipts",
        receipt(&src, "2026-03-06", "0000777", "10"),
        409,
        "invoice_duplicate",
    )
    .await;
    s.ok(
        "POST",
        &format!("/trade/documents/{}/cancel", id_of(&doc)),
        json!({ "reason": "thử" }),
    )
    .await;
    let list = s
        .ok(
            "GET",
            "/gdt/invoices?direction=purchase&from=2026-03-01&to=2026-03-31",
            Value::Null,
        )
        .await;
    assert_eq!(list[0]["voucher_no"], "", "{list}");
}

#[tokio::test]
async fn trade_015_dong_amounts_must_match_the_original_times_the_rate() {
    let s = setup(true).await;
    let body = |amount: i64, reason: &str| {
        json!({ "date": "2026-03-05", "partner": "NCC1", "currency": "USD", "exchange_rate": "25000",
            "rate_reason": reason,
            "lines": [{ "item": "H1", "warehouse": "K1", "qty": "10", "amount": amount, "original": 100_000 }] })
    };
    let msg = s
        .refused(
            "POST",
            "/trade/purchases",
            body(2_500_000, ""),
            400,
            "invalid_input",
        )
        .await;
    assert!(msg.contains("25000000"), "{msg}");
    s.refused(
        "POST",
        "/trade/purchases",
        body(25_000_002, ""),
        400,
        "invalid_input",
    )
    .await;
    s.ok("POST", "/trade/purchases", body(25_000_001, "")).await;
    s.ok(
        "POST",
        "/trade/purchases",
        body(24_999_000, "Ngân hàng làm tròn"),
    )
    .await;
    assert_eq!(s.count("SELECT COUNT(*) FROM trade_doc").await, 2);
}

fn flagged(v: &Value) -> bool {
    v["warnings"]
        .as_array()
        .is_some_and(|w| w.iter().any(|x| x["code"] == "vat_rate_expired"))
}

async fn flags(s: &S) -> i64 {
    s.count("SELECT COUNT(*) FROM voucher_flag WHERE kind = 'vat_rate_expired'")
        .await
}

#[tokio::test]
async fn trade_026_an_expired_rate_warns_and_does_not_block_sales_and_purchases() {
    let s = setup(false).await;
    let line = |nd: bool| {
        json!({ "description": "Dịch vụ", "account": "6428", "amount": 1_000_000, "vat_code": "8",
                "non_deductible": nd.then_some(true) })
    };
    let buy = |number: &str, nd: bool| json!({ "date": "2027-01-05", "partner": "NCC1", "invoice": inv(number, "2027-01-05"), "lines": [line(nd)] });
    let a = s.ok("POST", "/trade/purchases", buy("1", false)).await;
    assert!(flagged(&a), "{a}");
    let again = s
        .ok(
            "GET",
            &format!("/trade/documents/{}", id_of(&a)),
            Value::Null,
        )
        .await;
    assert!(flagged(&again), "{again}");
    let b = s.ok("POST", "/trade/purchases", buy("2", true)).await;
    assert!(flagged(&b), "{b}");
    let sale = json!({ "date": "2027-01-05", "partner": "KH1", "invoice": inv("3", "2027-01-05"),
        "lines": [{ "description": "Dịch vụ", "amount": 1_000_000, "vat_code": "8" }] });
    let c = s.ok("POST", "/trade/sales", sale).await;
    assert!(flagged(&c), "{c}");
    assert_eq!(flags(&s).await, 3);
    let mut bad = buy("4", false);
    bad["lines"][0]["vat_code"] = json!("7");
    let msg = s
        .refused("POST", "/trade/purchases", bad, 400, "invalid_input")
        .await;
    assert!(msg.contains("danh mục"), "{msg}");
    let mut ok = buy("5", false);
    ok["date"] = json!("2026-12-31");
    ok["invoice"]["date"] = json!("2026-12-31");
    let d = s.ok("POST", "/trade/purchases", ok).await;
    assert!(!flagged(&d), "{d}");
}

#[tokio::test]
async fn trade_026_costs_and_invoice_receipts_accept_an_expired_rate_with_a_warning() {
    let s = setup(false).await;
    let body = json!({ "date": "2027-01-05", "partner": "NCC1",
        "lines": [{ "item": "H1", "warehouse": "K1", "qty": "10", "amount": 1_000_000 }],
        "costs": [{ "description": "Vận chuyển", "amount": 100_000, "partner": "NCC2", "vat_code": "8",
                    "invoice": inv("56", "2027-01-05") }] });
    let doc = s.ok("POST", "/trade/purchases", body).await;
    assert!(flagged(&doc), "{doc}");
    let pid = id_of(&doc);
    let cost = s
        .ok(
            "POST",
            "/trade/purchase-costs",
            json!({ "date": "2027-01-06", "partner": "NCC2", "amount": 100_000, "settlement": "credit",
                    "description": "Bốc xếp", "memo": "", "allocate": "value", "vat_code": "8",
                    "non_deductible": true, "invoice": inv("57", "2027-01-06"),
                    "targets": [{ "voucher_id": pid }] }),
        )
        .await;
    assert!(flagged(&cost), "{cost}");
    let got = s
        .ok(
            "GET",
            &format!("/trade/purchase-costs/{}", id_of(&cost)),
            Value::Null,
        )
        .await;
    assert!(flagged(&got), "{got}");
    let r = s
        .ok(
            "POST",
            "/trade/invoice-receipts",
            receipt(&pid, "2027-01-07", "58", "8"),
        )
        .await;
    assert!(flagged(&r), "{r}");
    assert_eq!(flags(&s).await, 3);
}
