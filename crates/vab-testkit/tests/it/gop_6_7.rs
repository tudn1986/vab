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
    let state = vab_api::AppState::new(&env.dir);
    state.insert("test", env.db.clone()).await;
    let api = Api {
        app: vab_api::router(state),
        token: format!("test~{}", env.admin_token),
    };
    let s = S { env, api };
    s.ok(
        "POST",
        "/objects",
        json!({ "code": "NCC1", "name": "Người bán 1", "kind": "supplier", "tax_code": "0101234567", "address": "" }),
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
}

fn invoice(number: &str) -> Value {
    json!({ "form_no": "1", "series": "C26TAA", "number": number, "date": "2026-03-05" })
}

fn purchase(number: Option<&str>) -> Value {
    let mut body = json!({ "date": "2026-03-05", "partner": "NCC1",
        "lines": [{ "description": "Dịch vụ", "account": "6428", "amount": 1_000_000 }] });
    if let Some(n) = number {
        body["invoice"] = invoice(n);
        body["lines"][0]["vat_code"] = json!("10");
    }
    body
}

fn cost(target: &str, number: &str) -> Value {
    json!({ "date": "2026-03-06", "partner": "NCC1", "amount": 100_000, "settlement": "credit",
            "description": "Bốc xếp", "memo": "", "allocate": "value", "vat_code": "10",
            "non_deductible": true, "invoice": invoice(number), "targets": [{ "voucher_id": target }] })
}

async fn goods_purchase(s: &S) -> String {
    s.ok(
        "POST",
        "/stock/warehouses",
        json!({ "code": "K1", "name": "Kho K1" }),
    )
    .await;
    s.ok(
        "POST",
        "/stock/items",
        json!({ "code": "H1", "name": "Hàng H1", "unit": "cái", "method": "moving_average",
                "inventory_account": "156", "cogs_account": "632" }),
    )
    .await;
    let v = s
        .ok(
            "POST",
            "/trade/purchases",
            json!({ "date": "2026-03-05", "partner": "NCC1",
                    "lines": [{ "item": "H1", "warehouse": "K1", "qty": "10", "amount": 1_000_000 }] }),
        )
        .await;
    v["voucher_id"].as_str().expect("id").to_owned()
}

#[tokio::test]
async fn trade_004_an_invoice_on_a_non_deductible_cost_is_seen() {
    let s = setup().await;
    let target = goods_purchase(&s).await;
    s.ok("POST", "/trade/purchase-costs", cost(&target, "77"))
        .await;
    let (status, v) = s
        .call("POST", "/trade/purchases", purchase(Some("0077")))
        .await;
    assert_eq!(
        (status.as_u16(), v["code"].as_str()),
        (409, Some("invoice_duplicate")),
        "{v}"
    );
}

#[tokio::test]
async fn web_004_a_retry_key_of_costs_and_receipts_belongs_to_its_sender() {
    let s = setup().await;
    let target = goods_purchase(&s).await;
    let other = s.env.user("khac", &["KTT"], true).await;
    let port = s.env.db.purchase();
    let cost_input = |n: &str| serde_json::from_value(cost(&target, n)).expect("cost");
    let mine = port
        .post_purchase_cost(&s.env.admin, &cost_input("11"), Some("khoa-1"))
        .await
        .expect("first");
    let theirs = port
        .post_purchase_cost(&other, &cost_input("12"), Some("khoa-1"))
        .await
        .expect("other sender");
    assert_ne!(mine.voucher_id, theirs.voucher_id);
    let again = port
        .post_purchase_cost(&other, &cost_input("12"), Some("khoa-1"))
        .await
        .expect("resent by the same sender");
    assert_eq!(theirs.voucher_id, again.voucher_id);

    let source = s.ok("POST", "/trade/purchases", purchase(None)).await;
    let source2 = s.ok("POST", "/trade/purchases", purchase(None)).await;
    let receipt = |v: &Value, n: &str| {
        let id = &v["voucher_id"];
        serde_json::from_value(
            json!({ "date": "2026-03-07", "partner": "NCC1", "sources": [id],
            "settlement": "credit", "memo": "", "invoice": invoice(n),
            "lines": [{ "voucher_id": id, "line_no": 1, "vat_code": "10" }] }),
        )
        .expect("receipt")
    };
    let mine = port
        .post_invoice_receipt(&s.env.admin, &receipt(&source, "21"), Some("khoa-2"))
        .await
        .expect("first receipt");
    let theirs = port
        .post_invoice_receipt(&other, &receipt(&source2, "22"), Some("khoa-2"))
        .await
        .expect("other sender's receipt");
    assert_ne!(mine.voucher_id, theirs.voucher_id);
    let again = port
        .post_invoice_receipt(&other, &receipt(&source2, "22"), Some("khoa-2"))
        .await
        .expect("resent receipt");
    assert_eq!(theirs.voucher_id, again.voucher_id);
}

#[tokio::test]
async fn trade_004_editing_a_document_does_not_trip_on_its_own_costs() {
    let s = setup().await;
    goods_purchase(&s).await;
    let mut body = json!({ "date": "2026-03-05", "partner": "NCC1", "invoice": invoice("31"),
        "lines": [{ "item": "H1", "warehouse": "K1", "qty": "10", "amount": 1_000_000, "vat_code": "10" }],
        "costs": [{ "description": "Vận chuyển", "amount": 100_000, "partner": "NCC1", "vat_code": "10",
                    "non_deductible": true, "invoice": invoice("32") }] });
    let doc = s.ok("POST", "/trade/purchases", body.clone()).await;
    let id = doc["voucher_id"].as_str().expect("id");
    body["memo"] = json!("sửa diễn giải");
    s.ok("PUT", &format!("/trade/documents/{id}"), body).await;
}
