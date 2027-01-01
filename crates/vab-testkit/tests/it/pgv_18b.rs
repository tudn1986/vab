use super::common::{ADMIN, Api, PASSWORD};
use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use std::path::PathBuf;
use tower::ServiceExt;
use vab_store_sqlite::{Db, data_path};

const OFFSETS: &str = "/api/v1/partners/offsets";
const SETTLE: &str = "/api/v1/partners/settlements";
const NET: &str = "/api/v1/trade/offset";

struct T {
    api: Api,
    dir: PathBuf,
}

impl T {
    async fn new(tag: &str) -> T {
        let dir = vab_testkit::temp_dir(tag);
        let mut api = Api {
            app: vab_api::router(vab_api::AppState::new(&dir)),
            token: String::new(),
        };
        api.ok(
            "POST",
            "/api/v1/setup/data-files",
            Some(json!({
                "code": "acme", "company_name": "Công ty ACME", "tax_code": "0101234567", "address": "Hà Nội",
                "books_start_date": "2026-01-01", "foreign_enabled": true,
                "admin_username": ADMIN, "admin_password": PASSWORD
            })),
        )
        .await;
        api.login(ADMIN, PASSWORD).await;
        let t = T { api, dir };
        t.object("KH1", "customer", "0101234567").await;
        t.object("NCC1", "supplier", "0101234567-001").await;
        t
    }

    async fn object(&self, code: &str, kind: &str, tax_code: &str) {
        self.api
            .ok(
                "POST",
                "/api/v1/objects",
                Some(
                    json!({ "code": code, "name": format!("Đối tượng {code}"), "kind": kind,
                    "tax_code": tax_code, "address": "" }),
                ),
            )
            .await;
    }

    async fn id(&self, code: &str) -> Value {
        let list = self.api.ok("GET", "/api/v1/objects", None).await;
        list.as_array()
            .unwrap()
            .iter()
            .find(|o| o["code"] == code)
            .unwrap()["id"]
            .clone()
    }

    async fn post(&self, path: &str, body: Value) -> (StatusCode, Value) {
        self.api.call("POST", path, Some(body)).await
    }

    async fn voucher(
        &self,
        vt: &str,
        date: &str,
        debit: &str,
        credit: &str,
        amount: i64,
        object: &str,
    ) {
        let body = self.body(vt, date, debit, credit, amount, object).await;
        let (s, v) = self.post("/api/v1/vouchers/save-and-post", body).await;
        assert_eq!(s, StatusCode::OK, "{v}");
    }

    async fn body(
        &self,
        vt: &str,
        date: &str,
        debit: &str,
        credit: &str,
        amount: i64,
        object: &str,
    ) -> Value {
        let id = self.id(object).await;
        let tracked = |a: &str| a.starts_with("131") || a.starts_with("331");
        json!({
            "voucher_type": vt, "voucher_no": null, "voucher_date": date, "posting_date": date,
            "memo": "kiểm thử", "object_id": id, "version": null,
            "lines": [{
                "debit_code": debit, "credit_code": credit, "amount": amount,
                "debit_object": if tracked(debit) { id.clone() } else { Value::Null },
                "credit_object": if tracked(credit) { id.clone() } else { Value::Null },
                "memo": ""
            }]
        })
    }

    async fn invoice(&self, date: &str, amount: i64) {
        self.voucher("PKT", date, "131", "511", amount, "KH1").await;
    }

    async fn receipt(&self, date: &str, amount: i64) {
        self.voucher("PT", date, "111", "131", amount, "KH1").await;
    }

    async fn usd(&self, vt: &str, date: &str, debit: &str, credit: &str) {
        let mut body = self.body(vt, date, debit, credit, 0, "KH1").await;
        body["currency"] = json!("USD");
        body["exchange_rate"] = json!("25000");
        body["lines"][0].as_object_mut().unwrap().remove("amount");
        body["lines"][0]["original"] = json!(100_000);
        let (s, v) = self.post("/api/v1/vouchers/save-and-post", body).await;
        assert_eq!(s, StatusCode::OK, "{v}");
    }

    async fn docs(&self, as_of: &str) -> (Vec<Value>, Vec<Value>) {
        let v = self
            .api
            .ok(
                "GET",
                &format!("/api/v1/partners/open-docs?account=131&object=KH1&as_of={as_of}"),
                None,
            )
            .await;
        (
            v["raises"].as_array().unwrap().clone(),
            v["settles"].as_array().unwrap().clone(),
        )
    }

    async fn offset(
        &self,
        date: &str,
        raise: &Value,
        settle: &Value,
        amount: i64,
    ) -> (StatusCode, Value) {
        self.post(
            OFFSETS,
            json!({ "account": "131", "object_code": "KH1", "date": date,
                "pairs": [{ "raise_ref": raise["doc_ref"], "settle_ref": settle["doc_ref"], "amount": amount }] }),
        )
        .await
    }

    async fn saved(&self) -> Vec<Value> {
        self.api
            .ok("GET", &format!("{OFFSETS}?account=131"), None)
            .await
            .as_array()
            .unwrap()
            .clone()
    }

    async fn vouchers(&self) -> usize {
        self.api
            .ok("GET", "/api/v1/vouchers?limit=500", None)
            .await
            .as_array()
            .unwrap()
            .len()
    }

    async fn lock_to(&self, date: &str) {
        self.api
            .ok(
                "POST",
                "/api/v1/periods/lock-date",
                Some(json!({ "date": date, "reason": "khóa sổ", "acknowledged": true })),
            )
            .await;
    }

    async fn text(&self, sql: &'static str) -> String {
        let db = Db::open_file(&data_path(&self.dir, "acme")).await.unwrap();
        let mut c = db.write_conn().await.unwrap();
        sqlx::query_scalar(sql).fetch_one(&mut *c).await.unwrap()
    }

    async fn verify(&self) {
        let v = self.api.ok("GET", "/api/v1/system/verify", None).await;
        assert_eq!(v["ok"], true, "{v}");
    }

    async fn keyed(&self, path: &str, key: &str, body: &Value) -> (StatusCode, Value) {
        let req = Request::builder()
            .method("POST")
            .uri(path)
            .header("authorization", format!("Bearer {}", self.api.token))
            .header("content-type", "application/json")
            .header("idempotency-key", key)
            .body(Body::from(body.to_string()))
            .unwrap();
        let resp = self.api.app.clone().oneshot(req).await.unwrap();
        let status = resp.status();
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }
}

fn open(docs: &[Value]) -> Vec<i64> {
    docs.iter().map(|d| d["open"].as_i64().unwrap()).collect()
}

#[tokio::test]
async fn trade_011_backdated_offset_cannot_pay_an_invoice_twice() {
    let t = T::new("t011a").await;
    t.invoice("2026-03-05", 1_100_000).await;
    t.receipt("2026-03-10", 1_100_000).await;
    t.receipt("2026-03-10", 1_100_000).await;
    let (raises, settles) = t.docs("2026-03-31").await;
    let (s, v) = t
        .offset("2026-03-31", &raises[0], &settles[0], 1_100_000)
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");

    let (s, v) = t
        .offset("2026-03-15", &raises[0], &settles[1], 1_100_000)
        .await;
    assert_eq!(s, StatusCode::CONFLICT, "{v}");
    assert_eq!(v["code"], "offset_exceeds_balance", "{v}");
    assert!(
        v["message_vi"].as_str().unwrap().contains("Bỏ đối trừ"),
        "{v}"
    );
    assert_eq!(t.saved().await.len(), 1);
    let (s, v) = t
        .post(
            OFFSETS,
            json!({ "account": "131", "object_code": "KH1", "date": "2026-03-15", "auto": true }),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    assert_eq!(t.saved().await.len(), 1);
    t.verify().await;
}

#[tokio::test]
async fn trade_011_counts_settlements_dated_after_the_offset_date() {
    let t = T::new("t011b").await;
    t.invoice("2026-03-05", 1_100_000).await;
    t.receipt("2026-03-10", 1_100_000).await;
    t.receipt("2026-03-20", 1_100_000).await;
    let (raises, settles) = t.docs("2026-03-31").await;
    let (s, v) = t
        .offset("2026-03-31", &raises[0], &settles[1], 700_000)
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let (s, v) = t
        .offset("2026-03-15", &raises[0], &settles[0], 500_000)
        .await;
    assert_eq!(s, StatusCode::CONFLICT, "{v}");
    let (s, v) = t
        .offset("2026-03-15", &raises[0], &settles[0], 400_000)
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let (raises, _) = t.docs("2026-03-31").await;
    assert_eq!(open(&raises), [0]);
    assert_eq!(t.saved().await.len(), 2);
    t.verify().await;
}

#[tokio::test]
async fn trade_011_holds_for_foreign_currency_documents() {
    let t = T::new("t011c").await;
    t.api
        .ok(
            "PUT",
            "/api/v1/exchange-rates",
            Some(json!({ "currency": "USD", "date": "2026-01-02", "rate": "25000" })),
        )
        .await;
    t.usd("PKT", "2026-03-05", "131", "511").await;
    t.usd("PT", "2026-03-10", "112", "131").await;
    t.usd("PT", "2026-03-10", "112", "131").await;
    let (raises, settles) = t.docs("2026-03-31").await;
    let amount = raises[0]["amount"].as_i64().unwrap();
    let (s, v) = t
        .offset("2026-03-31", &raises[0], &settles[0], amount)
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let (s, v) = t
        .offset("2026-03-15", &raises[0], &settles[1], amount)
        .await;
    assert_eq!(s, StatusCode::CONFLICT, "{v}");
    assert_eq!(t.saved().await.len(), 1);
    t.verify().await;
}

#[tokio::test]
async fn trade_021_offsets_of_a_locked_period_are_frozen() {
    let t = T::new("t021").await;
    t.invoice("2026-03-05", 1_100_000).await;
    t.invoice("2026-03-06", 500_000).await;
    t.receipt("2026-03-10", 1_100_000).await;
    t.receipt("2026-03-10", 500_000).await;
    let (raises, settles) = t.docs("2026-03-31").await;
    let (s, saved) = t
        .offset("2026-03-31", &raises[0], &settles[0], 1_100_000)
        .await;
    assert_eq!(s, StatusCode::OK, "{saved}");
    let id = saved[0]["id"].as_i64().unwrap();
    t.lock_to("2026-03-31").await;

    let (s, v) = t
        .offset("2026-03-31", &raises[1], &settles[1], 500_000)
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{v}");
    assert_eq!(v["code"], "period_closed", "{v}");
    let (s, v) = t.api.call("DELETE", &format!("{OFFSETS}/{id}"), None).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{v}");
    assert_eq!(v["code"], "period_closed", "{v}");
    assert_eq!(t.saved().await.len(), 1);

    let (s, saved) = t
        .offset("2026-04-01", &raises[1], &settles[1], 500_000)
        .await;
    assert_eq!(s, StatusCode::OK, "{saved}");
    let id = saved[0]["id"].as_i64().unwrap();
    let (s, v) = t.api.call("DELETE", &format!("{OFFSETS}/{id}"), None).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    t.verify().await;
}

#[tokio::test]
async fn trade_025_netting_two_tax_codes_needs_a_reason() {
    let t = T::new("t025").await;
    t.object("NCC2", "supplier", "0309999999").await;
    t.object("KH2", "customer", "").await;
    t.invoice("2026-03-05", 1_100_000).await;
    t.voucher("PKT", "2026-03-05", "6428", "331", 1_100_000, "NCC1")
        .await;
    t.voucher("PKT", "2026-03-05", "6428", "331", 1_100_000, "NCC2")
        .await;
    t.voucher("PKT", "2026-03-05", "131", "511", 300_000, "KH2")
        .await;
    let net = |customer: &str, supplier: &str| json!({ "date": "2026-03-31", "customer": customer, "supplier": supplier, "amount": 100_000 });

    let before = t.vouchers().await;
    let (s, v) = t.post(NET, net("KH1", "NCC2")).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    assert_eq!(v["code"], "reason_required", "{v}");
    let msg = v["message_vi"].as_str().unwrap();
    assert!(
        msg.contains("0101234567") && msg.contains("0309999999"),
        "{v}"
    );
    assert_eq!(t.vouchers().await, before);

    let mut with = net("KH1", "NCC2");
    with["three_party_reason"] = json!("Biên bản cấn trừ ba bên số 01/BB");
    let (s, v) = t.post(NET, with).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let log = t
        .text("SELECT detail FROM audit_event WHERE kind = 'partner_offset_other_tax_code'")
        .await;
    assert!(log.contains("0309999999") && log.contains("01/BB"), "{log}");

    let (s, v) = t.post(NET, net("KH1", "NCC1")).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["warnings"].as_array().map(Vec::len), Some(0), "{v}");

    let (s, v) = t.post(NET, net("KH2", "NCC2")).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["warnings"][0]["code"], "offset_tax_code_unknown", "{v}");
    t.verify().await;
}

impl T {
    async fn settlement(&self, pairs: Value, amount: i64) -> Value {
        let voucher = self
            .body("PT", "2026-03-10", "111", "131", amount, "KH1")
            .await;
        json!({ "account": "131", "object_code": "KH1", "voucher": voucher, "pairs": pairs })
    }
}

#[tokio::test]
async fn trade_024_receipt_and_offsets_are_one_transaction() {
    let t = T::new("t024a").await;
    t.invoice("2026-03-05", 1_100_000).await;
    t.invoice("2026-03-06", 500_000).await;
    let (raises, _) = t.docs("2026-03-31").await;
    let (first, second) = (raises[0]["doc_ref"].clone(), raises[1]["doc_ref"].clone());
    let before = t.vouchers().await;

    for (pairs, amount) in [
        (
            json!([{ "raise_ref": first, "amount": 2_000_000 }]),
            2_000_000,
        ),
        (
            json!([{ "raise_ref": second, "amount": 500_000 }, { "raise_ref": first, "amount": 1_100_000 }]),
            1_500_000,
        ),
        (json!([{ "raise_ref": "e:00:D", "amount": 100 }]), 100),
        (json!([]), 100),
    ] {
        let body = t.settlement(pairs, amount).await;
        let (s, v) = t.post(SETTLE, body).await;
        assert!(s.is_client_error(), "{s} {v}");
        assert_eq!(t.vouchers().await, before, "{v}");
        assert!(t.saved().await.is_empty());
    }

    let pairs = json!([{ "raise_ref": first, "amount": 1_100_000 }, { "raise_ref": second, "amount": 500_000 }]);
    let body = t.settlement(pairs, 1_600_000).await;
    let (s, v) = t.keyed(SETTLE, "k-1", &body).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["voucher"]["status"], "posted", "{v}");
    assert_eq!(v["offsets"].as_array().map(Vec::len), Some(2), "{v}");
    let (raises, settles) = t.docs("2026-03-31").await;
    assert_eq!(open(&raises), [0, 0]);
    assert_eq!(open(&settles), [0]);

    let (s, again) = t.keyed(SETTLE, "k-1", &body).await;
    assert_eq!(s, StatusCode::OK, "{again}");
    assert_eq!(again["voucher"]["id"], v["voucher"]["id"]);
    assert_eq!(t.vouchers().await, before + 1);
    assert_eq!(t.saved().await.len(), 2);
    t.verify().await;
}

#[tokio::test]
async fn trade_024_refuses_a_voucher_that_is_not_the_settlement() {
    let t = T::new("t024b").await;
    t.object("KH2", "customer", "").await;
    t.invoice("2026-03-05", 1_100_000).await;
    let (raises, _) = t.docs("2026-03-31").await;
    let pairs = json!([{ "raise_ref": raises[0]["doc_ref"], "amount": 100_000 }]);
    let before = t.vouchers().await;

    let mut wrong_type = t.settlement(pairs.clone(), 100_000).await;
    wrong_type["voucher"]["voucher_type"] = json!("PKT");
    let mut other = t.settlement(pairs.clone(), 100_000).await;
    other["voucher"] = t
        .body("PT", "2026-03-10", "111", "131", 100_000, "KH2")
        .await;
    let mut account = t.settlement(pairs, 100_000).await;
    account["account"] = json!("511");
    for body in [wrong_type, other, account] {
        let (s, v) = t.post(SETTLE, body).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
        assert_eq!(t.vouchers().await, before, "{v}");
    }

    t.lock_to("2026-03-31").await;
    let body = t
        .settlement(
            json!([{ "raise_ref": raises[0]["doc_ref"], "amount": 100_000 }]),
            100_000,
        )
        .await;
    let (s, v) = t.post(SETTLE, body).await;
    assert_eq!(v["code"], "period_closed", "{s} {v}");
    assert_eq!(t.vouchers().await, before);
    t.verify().await;
}
