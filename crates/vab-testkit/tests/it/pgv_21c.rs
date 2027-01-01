use crate::common::Api;
use axum::http::StatusCode;
use serde_json::{Value, json};
use vab_testkit::*;

struct S {
    env: TestEnv,
    api: Api,
}

async fn setup() -> S {
    let env = env_with(false).await;
    for (code, kind) in [
        ("KH1", "customer"),
        ("KH2", "customer"),
        ("NCC1", "supplier"),
    ] {
        env.object(code, kind).await;
    }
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
    s.ok(
        "POST",
        "/stock/items",
        json!({ "code": "H1", "name": "Hàng 1", "unit": "cái", "method": "moving_average",
                "inventory_account": "156", "cogs_account": "632" }),
    )
    .await;
    s.ok(
        "POST",
        "/stock/receipts",
        json!({ "item": "H1", "warehouse": "K1", "date": "2026-03-01", "qty": "20", "amount": 2_000_000,
                "counter_account": "111", "memo": "" }),
    )
    .await;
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

    async fn sql(&self, sql: &'static str) -> u64 {
        let mut c = self.env.db.write_conn().await.expect("conn");
        sqlx::query(sql)
            .execute(&mut *c)
            .await
            .expect(sql)
            .rows_affected()
    }

    async fn count(&self, sql: &'static str) -> i64 {
        let mut c = self.env.db.write_conn().await.expect("conn");
        sqlx::query_scalar(sql).fetch_one(&mut *c).await.expect(sql)
    }

    async fn order(&self, kind: &str, partner: &str, qty: &str) -> i64 {
        let o = self
            .ok(
                "POST",
                "/orders",
                order_body(kind, partner, "2026-03-05", qty, "10"),
            )
            .await;
        let id = o["id"].as_i64().unwrap();
        self.ok("POST", &format!("/orders/{id}/confirm"), json!({}))
            .await;
        id
    }

    async fn sell(&self, qty: &str, amount: i64, number: &str) -> String {
        let v = self
            .ok(
                "POST",
                "/trade/sales",
                json!({ "date": "2026-03-10", "partner": "KH1", "invoice": invoice(number, "2026-03-10"),
                        "lines": [{ "item": "H1", "warehouse": "K1", "qty": qty, "amount": amount, "vat_code": "10" }] }),
            )
            .await;
        v["voucher_id"].as_str().unwrap().to_owned()
    }

    async fn link(&self, order: i64, voucher: &str) -> Value {
        self.ok(
            "POST",
            &format!("/orders/{order}/documents"),
            json!({ "voucher_id": voucher }),
        )
        .await
    }

    async fn get_order(&self, order: i64) -> Value {
        self.ok("GET", &format!("/orders/{order}"), Value::Null)
            .await
    }

    async fn profit(&self) -> Value {
        self.ok(
            "GET",
            "/orders/profit?from=2026-01-01&to=2026-12-31",
            Value::Null,
        )
        .await[0]
            .clone()
    }
}

fn invoice(number: &str, date: &str) -> Value {
    json!({ "form_no": "1", "series": "C26TBB", "number": number, "date": date })
}

fn order_body(kind: &str, partner: &str, date: &str, qty: &str, vat: &str) -> Value {
    json!({ "kind": kind, "date": date, "partner": partner, "memo": "",
            "lines": [{ "item": "H1", "qty": qty, "unit_price": 200_000, "vat_code": vat }] })
}

#[tokio::test]
async fn trade_016_changing_the_partner_drops_the_order_link_and_says_so() {
    let s = setup().await;
    let order = s.order("sales_order", "KH1", "10").await;
    let sale = s.sell("10", 2_000_000, "0000201").await;
    s.link(order, &sale).await;
    let mut input = s
        .ok(
            "GET",
            &format!("/trade/documents/{sale}/input"),
            Value::Null,
        )
        .await;
    input["partner"] = json!("KH2");
    let v = s
        .ok("PUT", &format!("/trade/documents/{sale}"), input)
        .await;
    let o = s.get_order(order).await;
    assert_eq!(o["documents"].as_array().unwrap().len(), 0, "{o}");
    assert_eq!(o["fulfilled_net"], 0, "{o}");
    let no = o["order_no"].as_str().unwrap();
    assert!(
        v["link_notes"].to_string().contains(no),
        "phải báo đã gỡ khỏi đơn {no}: {v}"
    );
    assert_eq!(
        s.count("SELECT COUNT(*) FROM audit_event WHERE kind = 'order_unlinked'")
            .await,
        1
    );
}

#[tokio::test]
async fn trade_016_cancelling_an_order_releases_its_unposted_documents() {
    let s = setup().await;
    let first = s.order("sales_order", "KH1", "10").await;
    let sale = s.sell("10", 2_000_000, "0000201").await;
    s.link(first, &sale).await;
    s.ok(
        "POST",
        &format!("/trade/documents/{sale}/unpost"),
        json!({ "reason": "sửa" }),
    )
    .await;
    s.ok(
        "POST",
        &format!("/orders/{first}/cancel"),
        json!({ "reason": "khách đổi đơn" }),
    )
    .await;
    s.ok("POST", &format!("/trade/documents/{sale}/post"), json!({}))
        .await;
    assert_eq!(s.count("SELECT COUNT(*) FROM order_link").await, 0);
    let second = s.order("sales_order", "KH1", "10").await;
    s.link(second, &sale).await;
}

#[tokio::test]
async fn trade_016_a_stale_link_on_a_cancelled_order_can_be_removed() {
    let s = setup().await;
    let order = s.order("sales_order", "KH1", "10").await;
    let sale = s.sell("10", 2_000_000, "0000201").await;
    s.ok(
        "POST",
        &format!("/orders/{order}/cancel"),
        json!({ "reason": "hủy" }),
    )
    .await;
    s.sql(
        "INSERT INTO order_link (order_id, voucher_id, linked_by, linked_at) \
         SELECT (SELECT MAX(id) FROM order_doc), voucher_id, 'cu', '2026-03-10T00:00:00Z' FROM trade_doc WHERE kind = 'sale'",
    )
    .await;
    s.ok(
        "DELETE",
        &format!("/orders/{order}/documents/{sale}"),
        Value::Null,
    )
    .await;
    assert_eq!(s.count("SELECT COUNT(*) FROM order_link").await, 0);
}

fn give_back(qty: &str, amount: i64, cost: i64) -> Value {
    json!({ "kind": "sale_return", "date": "2026-03-12", "partner": "KH1", "settlement": "credit", "memo": "",
            "original_invoice": invoice("201", "2026-03-10"),
            "lines": [{ "item": "H1", "warehouse": "K1", "qty": qty, "amount": amount, "cost": cost, "vat_code": "10" }] })
}

#[tokio::test]
async fn trade_017_returns_and_discounts_come_off_the_order() {
    let s = setup().await;
    let order = s.order("sales_order", "KH1", "10").await;
    let sale = s.sell("10", 2_000_000, "0000201").await;
    s.link(order, &sale).await;
    let back = s
        .ok(
            "POST",
            "/trade/adjustments",
            give_back("4", 800_000, 400_000),
        )
        .await;
    s.ok(
        "POST",
        "/trade/adjustments",
        json!({ "kind": "sale_discount", "date": "2026-03-13", "partner": "KH1", "settlement": "credit", "memo": "",
                "original_invoice": invoice("201", "2026-03-10"),
                "lines": [{ "amount": 100_000, "vat_code": "10" }] }),
    )
    .await;
    s.ok("POST", "/stock/costing", json!({ "to": "2026-03-31" }))
        .await;
    let p = s.profit().await;
    assert_eq!(
        (&p["revenue"], &p["cogs"], &p["profit"], &p["returns"]),
        (
            &json!(1_100_000),
            &json!(600_000),
            &json!(500_000),
            &json!(900_000)
        ),
        "{p}"
    );
    let o = s.get_order(order).await;
    assert_eq!(o["lines"][0]["fulfilled_qty"], "6", "{o}");
    assert_eq!(o["lines"][0]["remaining_qty"], "4", "{o}");
    assert_eq!(o["fulfilment"], "partial", "{o}");
    assert_eq!(o["fulfilled_net"], 1_200_000, "{o}");
    assert_eq!(o["returned_net"], 800_000, "{o}");
    s.sql("UPDATE trade_adjust_doc SET source_voucher_id = NULL")
        .await;
    assert_eq!(s.profit().await["revenue"], 1_100_000);
    let id = back["voucher_id"].as_str().unwrap();
    let runs = s.ok("GET", "/stock/costing/runs", Value::Null).await;
    let run = runs[0]["voucher_id"].as_str().unwrap();
    s.ok(
        "POST",
        &format!("/stock/costing/runs/{run}/cancel"),
        json!({ "reason": "làm lại" }),
    )
    .await;
    s.ok(
        "POST",
        &format!("/trade/adjustments/{id}/cancel"),
        json!({ "reason": "nhập nhầm" }),
    )
    .await;
    assert_eq!(s.get_order(order).await["fulfilment"], "complete");
    assert_eq!(s.profit().await["revenue"], 1_900_000);
}

#[tokio::test]
async fn trade_017_a_purchase_return_comes_off_the_purchase_order() {
    let s = setup().await;
    let order = s.order("purchase_order", "NCC1", "10").await;
    let buy = s
        .ok(
            "POST",
            "/trade/purchases",
            json!({ "date": "2026-03-10", "partner": "NCC1", "invoice": invoice("0000301", "2026-03-10"),
                    "lines": [{ "item": "H1", "warehouse": "K1", "qty": "10", "amount": 1_000_000, "vat_code": "10" }] }),
        )
        .await;
    s.link(order, buy["voucher_id"].as_str().unwrap()).await;
    s.ok(
        "POST",
        "/trade/adjustments",
        json!({ "kind": "purchase_return", "date": "2026-03-12", "partner": "NCC1", "settlement": "credit", "memo": "",
                "original_invoice": invoice("301", "2026-03-10"),
                "lines": [{ "item": "H1", "warehouse": "K1", "qty": "3", "amount": 300_000, "vat_code": "10" }] }),
    )
    .await;
    let o = s.get_order(order).await;
    assert_eq!(o["lines"][0]["remaining_qty"], "3", "{o}");
    assert_eq!(o["fulfilled_net"], 700_000, "{o}");
}

#[tokio::test]
async fn rep_017_service_lines_are_counted_once_by_buyer() {
    let s = setup().await;
    s.ok(
        "POST",
        "/trade/purchases",
        json!({ "date": "2026-03-05", "partner": "NCC1", "invoice": invoice("0000001", "2026-03-05"),
                "lines": [{ "description": "DV", "account": "6427", "amount": 1_000_000, "vat_code": "10" }] }),
    )
    .await;
    let r = s
        .ok(
            "GET",
            "/reports/purchase/by-buyer?from=2026-01-01&to=2026-12-31",
            Value::Null,
        )
        .await;
    let rows = r.as_array().unwrap();
    assert_eq!(rows.len(), 2, "{r}");
    assert_eq!(
        (&rows[0]["item_name"], &rows[0]["amount"]),
        (&json!(""), &json!(1_000_000)),
        "dòng cộng: {r}"
    );
    assert_eq!(
        (&rows[1]["item"], &rows[1]["item_name"], &rows[1]["amount"]),
        (&json!(""), &json!("Không theo mặt hàng"), &json!(1_000_000)),
        "{r}"
    );
}

macro_rules! many_lines {
    ($s:expr, $n:literal) => {
        $s.sql(concat!(
            "WITH RECURSIVE n(i) AS (SELECT 2 UNION ALL SELECT i + 1 FROM n WHERE i < ",
            $n,
            ") INSERT INTO trade_line (voucher_id, line_no, item_code, description, unit, qty, unit_price, price_derived, amount, \
             vat_code, discount, seller_code, seller_name, seller_unit, unseen) \
             SELECT voucher_id, n.i, item_code, description, unit, qty, unit_price, price_derived, amount, vat_code, discount, \
             seller_code, seller_name, seller_unit, unseen FROM trade_line, n WHERE line_no = 1"
        ))
    };
}

async fn service_purchase(s: &S) {
    s.ok(
        "POST",
        "/trade/purchases",
        json!({ "date": "2026-03-05", "partner": "NCC1", "invoice": invoice("0000001", "2026-03-05"),
                "lines": [{ "description": "DV", "account": "6427", "amount": 1_000, "vat_code": "10" }] }),
    )
    .await;
}

#[tokio::test]
async fn trade_019_purchase_reports_add_up_beyond_twenty_thousand_lines() {
    let s = setup().await;
    service_purchase(&s).await;
    many_lines!(s, "20005").await;
    let q = "from=2026-01-01&to=2026-12-31";
    let d = s
        .ok("GET", &format!("/reports/purchase/detail?{q}"), Value::Null)
        .await;
    assert_eq!(d.as_array().unwrap().len(), 20_005);
    let r = s
        .ok(
            "GET",
            &format!("/reports/purchase/by-buyer?{q}"),
            Value::Null,
        )
        .await;
    assert_eq!(r[0]["amount"], 20_005_000, "{}", r[0]);
}

#[tokio::test]
async fn trade_019_a_cut_report_says_how_many_rows_there_are() {
    let s = setup().await;
    service_purchase(&s).await;
    many_lines!(s, "100003").await;
    for path in ["/reports/purchase/detail", "/reports/trade/lines"] {
        let (status, body, headers) = s
            .api
            .bytes(
                "GET",
                &format!("/api/v1{path}?from=2026-01-01&to=2026-12-31"),
                None,
            )
            .await;
        assert!(status.is_success(), "{path}: {status}");
        let rows: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(rows.as_array().unwrap().len(), 100_000, "{path}");
        assert_eq!(headers["x-total-count"], "100003", "{path}");
        assert_eq!(headers["x-truncated"], "1", "{path}");
    }
}

#[tokio::test]
async fn trade_026_an_order_with_an_expired_rate_is_warned_not_refused() {
    let s = setup().await;
    let o = s
        .ok(
            "POST",
            "/orders",
            order_body("sales_order", "KH1", "2027-01-05", "10", "8"),
        )
        .await;
    assert_eq!(o["vat_amount"], 160_000, "{o}");
    let warning = o["warnings"].to_string();
    assert!(
        warning.contains("vat_rate_expired") && warning.contains("31/12/2026"),
        "{o}"
    );
    let id = o["id"].as_i64().unwrap();
    assert!(
        s.get_order(id).await["warnings"]
            .to_string()
            .contains("vat_rate_expired")
    );
    assert_eq!(
        s.count("SELECT COUNT(*) FROM audit_event WHERE kind = 'order_vat_rate_expired'")
            .await,
        1
    );
    let fine = s
        .ok(
            "POST",
            "/orders",
            order_body("sales_order", "KH1", "2026-12-05", "10", "8"),
        )
        .await;
    assert!(fine.get("warnings").is_none(), "{fine}");
    let (status, v) = s
        .call(
            "POST",
            "/orders",
            order_body("sales_order", "KH1", "2027-01-05", "10", "7"),
        )
        .await;
    assert_eq!(status.as_u16(), 400, "{v}");
}

#[tokio::test]
async fn trade_026_the_purchase_report_keeps_the_tax_of_an_expired_rate() {
    let s = setup().await;
    s.ok(
        "POST",
        "/trade/purchases",
        json!({ "date": "2026-03-05", "partner": "NCC1", "invoice": invoice("0000001", "2026-03-05"),
                "lines": [{ "description": "DV", "account": "6427", "amount": 1_000_000, "vat_code": "8" }] }),
    )
    .await;
    s.sql("UPDATE trade_input SET input = json_set(input, '$.invoice.date', '2027-01-05')")
        .await;
    let d = s
        .ok(
            "GET",
            "/reports/purchase/detail?from=2026-01-01&to=2026-12-31",
            Value::Null,
        )
        .await;
    assert_eq!(d[0]["vat_amount"], 80_000, "{d}");
}

#[tokio::test]
async fn web_010_saving_an_order_over_a_newer_version_is_refused() {
    let s = setup().await;
    let body = order_body("sales_order", "KH1", "2026-03-05", "10", "10");
    let o = s.ok("POST", "/orders", body.clone()).await;
    assert_eq!(o["version"], 1, "{o}");
    let id = o["id"].as_i64().unwrap();
    let path = format!("/orders/{id}");
    let mut a = body.clone();
    a["expected_version"] = json!(1);
    a["memo"] = json!("của A");
    assert_eq!(s.ok("PUT", &path, a).await["version"], 2);
    let mut b = body.clone();
    b["expected_version"] = json!(1);
    b["memo"] = json!("của B");
    let (status, v) = s.call("PUT", &path, b).await;
    assert_eq!(
        (status.as_u16(), v["code"].as_str()),
        (409, Some("version_conflict")),
        "{v}"
    );
    assert!(v["message_vi"].as_str().unwrap().contains("admin"), "{v}");
    assert_eq!(s.get_order(id).await["memo"], "của A");
    assert_eq!(s.ok("PUT", &path, body).await["version"], 3);
}
