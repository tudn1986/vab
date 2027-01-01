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
        ("NCC1", "supplier"),
        ("KH1", "customer"),
        ("KH2", "customer"),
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
        json!({ "code": "H1", "name": "Hàng H1", "unit": "cái", "method": "moving_average",
                "inventory_account": "156", "cogs_account": "632" }),
    )
    .await;
    s
}

fn text(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}

fn id(v: &Value) -> String {
    text(&v["voucher_id"]).to_owned()
}

fn invoice(series: &str, number: &str) -> Value {
    json!({ "form_no": "1", "series": series, "number": number, "date": "2026-03-05" })
}

fn goods(qty: &str, amount: i64) -> Value {
    json!({ "item": "H1", "warehouse": "K1", "qty": qty, "amount": amount, "vat_code": "10" })
}

fn purchase(number: &str) -> Value {
    json!({ "date": "2026-03-05", "partner": "NCC1", "invoice": invoice("C26TAA", number),
            "lines": [goods("10", 1_000_000)] })
}

fn sale(number: &str) -> Value {
    json!({ "date": "2026-03-05", "partner": "KH1", "invoice": invoice("C26TBB", number),
            "lines": [{ "description": "Dịch vụ", "amount": 1_000_000, "vat_code": "10" }] })
}

fn with(mut body: Value, more: Value) -> Value {
    for (k, v) in more.as_object().unwrap() {
        body[k] = v.clone();
    }
    body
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
            (s.as_u16(), text(&v["code"])),
            (status, want),
            "{method} {path}: {v}"
        );
        text(&v["message_vi"]).to_owned()
    }

    async fn buy(&self, body: Value) -> Value {
        self.ok("POST", "/trade/purchases", body).await
    }

    async fn sell(&self, body: Value) -> Value {
        self.ok("POST", "/trade/sales", body).await
    }

    async fn net(&self, account: &str) -> i64 {
        self.env.nets().await.get(account).copied().unwrap_or(0)
    }

    async fn count(&self, sql: &'static str) -> i64 {
        let mut c = self.env.db.write_conn().await.expect("conn");
        sqlx::query_scalar(sql).fetch_one(&mut *c).await.expect(sql)
    }

    async fn input_of(&self, v: &Value) -> Value {
        self.ok(
            "GET",
            &format!("/trade/documents/{}/input", id(v)),
            Value::Null,
        )
        .await
    }

    async fn issue(&self, qty: &str, date: &str) {
        self.ok(
            "POST",
            "/stock/issues",
            json!({ "item": "H1", "warehouse": "K1", "date": date, "qty": qty, "memo": "" }),
        )
        .await;
    }
}

#[tokio::test]
async fn trade_002_a_resent_document_writes_nothing() {
    let s = setup().await;
    let port = s.env.db.trade();
    let first: vab_app::trade::TradeInput = serde_json::from_value(purchase("101")).expect("input");
    let mut other = first.clone();
    other.lines[0].amount = 2_000_000;
    let a = port
        .post_purchase(&s.env.admin, &first, Some("lan-1"))
        .await
        .expect("first");
    let logs = s.count("SELECT COUNT(*) FROM audit_event").await;
    let b = port
        .post_purchase(&s.env.admin, &other, Some("lan-1"))
        .await
        .expect("resent");
    assert_eq!(a.voucher_id, b.voucher_id);
    assert_eq!(b.net_amount, 1_000_000);
    let v = serde_json::to_value(&b).unwrap();
    assert_eq!(s.input_of(&v).await["lines"][0]["amount"], 1_000_000);
    assert_eq!(s.net("156").await, 1_000_000);
    assert_eq!(s.count("SELECT COUNT(*) FROM audit_event").await, logs);
}

#[tokio::test]
async fn trade_004_an_input_invoice_enters_once_unless_confirmed() {
    let s = setup().await;
    let first = s.buy(purchase("101")).await;
    let msg = s
        .refused(
            "POST",
            "/trade/purchases",
            purchase("0000101"),
            409,
            "invoice_duplicate",
        )
        .await;
    assert!(msg.contains(text(&first["voucher_no"])), "{msg}");
    assert_eq!(s.count("SELECT COUNT(*) FROM trade_doc").await, 1);
    let again = s
        .buy(with(
            purchase("101"),
            json!({ "accept_duplicate": "Giao hai đợt, đã kiểm tra" }),
        ))
        .await;
    assert!(
        again["warnings"].to_string().contains("invoice_duplicate"),
        "{again}"
    );
    for v in [&first, &again] {
        s.ok(
            "POST",
            &format!("/trade/documents/{}/cancel", id(v)),
            json!({ "reason": "thử" }),
        )
        .await;
    }
    s.buy(purchase("101")).await;
}

#[tokio::test]
async fn trade_004_an_output_invoice_number_is_used_once() {
    let s = setup().await;
    s.sell(sale("201")).await;
    for body in [
        sale("0000201"),
        with(sale("201"), json!({ "accept_duplicate": "cố ghi" })),
    ] {
        s.refused("POST", "/trade/sales", body, 409, "invoice_duplicate")
            .await;
    }
    s.sell(with(
        sale("201"),
        json!({ "invoice": invoice("C26TCC", "201") }),
    ))
    .await;
}

#[tokio::test]
async fn trade_004_a_document_is_not_its_own_duplicate() {
    let s = setup().await;
    let v = s.buy(purchase("101")).await;
    let mut body = s.input_of(&v).await;
    body["memo"] = json!("sửa diễn giải");
    let path = format!("/trade/documents/{}", id(&v));
    s.ok("PUT", &path, body).await;
    s.ok(
        "POST",
        &format!("{path}/unpost"),
        json!({ "reason": "thử" }),
    )
    .await;
    s.ok("POST", &format!("{path}/post"), json!({})).await;
}

#[tokio::test]
async fn trade_005_a_partner_with_two_roles_can_be_bought_from() {
    let s = setup().await;
    let object = s.env.object("DT01", "supplier").await;
    let roles = format!("/objects/{object}/roles");
    s.ok("PUT", &roles, json!({ "roles": ["customer", "supplier"] }))
        .await;
    s.buy(with(purchase("101"), json!({ "partner": "DT01" })))
        .await;
    s.sell(with(sale("201"), json!({ "partner": "DT01" })))
        .await;
    s.ok("PUT", &roles, json!({ "roles": ["customer"] })).await;
    let msg = s
        .refused(
            "POST",
            "/trade/purchases",
            with(purchase("102"), json!({ "partner": "DT01" })),
            409,
            "object_role_missing",
        )
        .await;
    assert!(msg.contains("Nhà cung cấp"), "{msg}");
}

#[tokio::test]
async fn trade_006_an_edit_says_which_links_it_could_not_keep() {
    let s = setup().await;
    let v = s.sell(sale("201")).await;
    let customer: String = {
        let list = s.ok("GET", "/objects", Value::Null).await;
        let one = list
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["code"] == "KH1")
            .unwrap();
        text(&one["id"]).to_owned()
    };
    s.ok(
        "POST",
        "/vouchers/save-and-post",
        json!({ "voucher_type": "PT", "voucher_date": "2026-03-15", "posting_date": "2026-03-15", "memo": "",
                "lines": [{ "debit_code": "111", "credit_code": "131", "amount": 1_100_000, "credit_object": customer }] }),
    )
    .await;
    let open = s
        .ok(
            "GET",
            "/partners/open-docs?account=131&object=KH1&as_of=2026-03-31",
            Value::Null,
        )
        .await;
    s.ok(
        "POST",
        "/partners/offsets",
        json!({ "account": "131", "object_code": "KH1", "date": "2026-03-31",
                "pairs": [{ "raise_ref": open["raises"][0]["doc_ref"], "settle_ref": open["settles"][0]["doc_ref"],
                            "amount": 1_100_000 }] }),
    )
    .await;
    let mut body = s.input_of(&v).await;
    body["lines"][0]["amount"] = json!(500_000);
    let edited = s
        .ok("PUT", &format!("/trade/documents/{}", id(&v)), body)
        .await;
    assert!(
        edited["link_notes"].to_string().contains("Đối trừ"),
        "{edited}"
    );
}

#[tokio::test]
async fn trade_010_a_document_with_a_live_return_stays() {
    let s = setup().await;
    let v = s.sell(sale("201")).await;
    let back = s
        .ok(
            "POST",
            "/trade/adjustments",
            json!({ "date": "2026-03-10", "kind": "sale_discount", "partner": "KH1", "settlement": "credit",
                    "memo": "", "original_invoice": invoice("C26TBB", "201"),
                    "lines": [{ "amount": 100_000, "vat_code": "10" }] }),
        )
        .await;
    let path = format!("/trade/documents/{}", id(&v));
    let body = s.input_of(&v).await;
    let reason = json!({ "reason": "thử" });
    for (method, url, send) in [
        ("POST", format!("{path}/cancel"), reason.clone()),
        ("POST", format!("{path}/unpost"), reason.clone()),
        ("PUT", path.clone(), body),
    ] {
        let msg = s.refused(method, &url, send, 409, "has_dependents").await;
        assert!(msg.contains(text(&back["voucher_no"])), "{msg}");
    }
    s.ok(
        "POST",
        &format!("/trade/adjustments/{}/cancel", id(&back)),
        reason.clone(),
    )
    .await;
    s.ok("POST", &format!("{path}/cancel"), reason).await;
}

#[tokio::test]
async fn trade_014_a_renumbered_document_keeps_its_new_number() {
    let s = setup().await;
    let v = s
        .buy(with(purchase("101"), json!({ "voucher_no": "MH-A1" })))
        .await;
    s.ok(
        "POST",
        &format!("/vouchers/{}/renumber", id(&v)),
        json!({ "voucher_no": "MH-B2", "reason": "đổi số" }),
    )
    .await;
    let body = s.input_of(&v).await;
    assert_eq!(body["voucher_no"], "MH-B2", "{body}");
    let path = format!("/trade/documents/{}", id(&v));
    let edited = s.ok("PUT", &path, body).await;
    assert_eq!(edited["voucher_no"], "MH-B2", "{edited}");
    s.ok(
        "POST",
        &format!("{path}/unpost"),
        json!({ "reason": "thử" }),
    )
    .await;
    let again = s.ok("POST", &format!("{path}/post"), json!({})).await;
    assert_eq!(again["voucher_no"], "MH-B2", "{again}");
}

#[tokio::test]
async fn trade_020_a_disposal_sale_is_not_cancelled_from_the_trade_screen() {
    let s = setup().await;
    let card = s
        .ok(
            "POST",
            "/assets",
            json!({ "code": "TS01", "name": "Xe", "kind": "fixed", "cost_account": "211", "credit_account": "2141",
                    "expense_account": "6424", "cost": 60_000_000, "life_months": 60, "in_service": "2026-01-15" }),
        )
        .await;
    for month in ["2026-01", "2026-02", "2026-03"] {
        s.ok("POST", "/assets/runs", json!({ "month": month }))
            .await;
    }
    s.ok(
        "POST",
        &format!("/assets/{}/dispose", card["id"]),
        json!({ "date": "2026-03-10", "reason": "bán",
                "sale": { "partner": "KH1", "amount": 30_000_000, "vat_code": "10", "description": "Bán xe",
                          "invoice": invoice("C26TBB", "300") } }),
    )
    .await;
    let list = s
        .ok(
            "GET",
            "/trade/documents?kind=sale&from=2026-01-01&to=2026-12-31",
            Value::Null,
        )
        .await;
    let msg = s
        .refused(
            "POST",
            &format!("/trade/documents/{}/cancel", id(&list[0])),
            json!({ "reason": "thử" }),
            409,
            "owned_by_module",
        )
        .await;
    assert!(msg.contains("TS01") && msg.contains("Tài sản"), "{msg}");
    s.ok(
        "POST",
        &format!("/assets/{}/undispose", card["id"]),
        json!({ "reason": "thử" }),
    )
    .await;
}

#[tokio::test]
async fn stock_003_two_lines_of_one_item_leave_together() {
    let s = setup().await;
    let v = s
        .buy(with(
            purchase("101"),
            json!({ "lines": [goods("6", 600_000), goods("4", 400_000)] }),
        ))
        .await;
    s.issue("3", "2026-03-06").await;
    let path = format!("/trade/documents/{}", id(&v));
    for url in [format!("{path}/cancel"), format!("{path}/unpost")] {
        s.refused(
            "POST",
            &url,
            json!({ "reason": "thử" }),
            409,
            "would_go_negative",
        )
        .await;
    }
    assert_eq!(
        s.count("SELECT COUNT(*) FROM stock_move WHERE kind = 'receipt'")
            .await,
        2
    );
}
