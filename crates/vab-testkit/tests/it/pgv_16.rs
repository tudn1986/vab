use crate::common::Api;
use axum::body::Body;
use axum::http::Request;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use time::macros::date;
use tower::ServiceExt;
use vab_testkit::*;

#[tokio::test]
async fn web_013_the_table_rate_is_the_one_of_the_posting_date() {
    let env = env().await;
    for (d, r) in [
        (date!(2026 - 01 - 01), "25000"),
        (date!(2026 - 03 - 01), "25500"),
    ] {
        env.db
            .catalog_ops()
            .set_exchange_rate(&env.admin, "USD", d, r)
            .await
            .unwrap();
    }
    let supplier = env.object("NCC-US", "supplier").await;
    let bn = |rate: Option<&str>| {
        let mut v = voucher(
            "BN",
            date!(2026 - 03 - 05),
            vec![vab_app::input::VoucherLineInput {
                debit_code: Some("331".into()),
                credit_code: Some("112".into()),
                debit_object: Some(supplier),
                original: Some(10_000),
                ..Default::default()
            }],
        );
        v.voucher_date = date!(2026 - 02 - 28);
        v.currency = Some("USD".into());
        v.exchange_rate = rate.map(Into::into);
        v
    };
    for rate in [Some("25500"), None] {
        let v = env
            .db
            .save_voucher(&env.admin, None, &bn(rate), None)
            .await
            .unwrap();
        assert_eq!(v.voucher.lines[0].amount.amount.get(), 2_550_000);
    }
    let e = env
        .db
        .save_voucher(&env.admin, None, &bn(Some("25000")), None)
        .await
        .unwrap_err();
    assert_eq!((e.code, e.http_status()), ("fx_rate_reason_required", 422));
}

async fn post(api: &Api, path: &str, key: &str, body: &Value) -> (u16, Value) {
    let req = Request::builder()
        .method("POST")
        .uri(path)
        .header("authorization", format!("Bearer {}", api.token))
        .header("content-type", "application/json")
        .header("idempotency-key", key)
        .body(Body::from(body.to_string()))
        .unwrap();
    let res = api.app.clone().oneshot(req).await.unwrap();
    let status = res.status().as_u16();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

#[tokio::test]
async fn web_004_a_mismatch_says_which_voucher_exists() {
    let api = Api::setup("p16_w4").await;
    let body = |amount: i64| {
        json!({ "voucher_type": "PKT", "voucher_date": "2026-03-05", "posting_date": "2026-03-05", "memo": "Thử",
            "lines": [{ "debit_code": "6427", "credit_code": "335", "amount": amount, "memo": "Thử" }] })
    };
    for path in ["/api/v1/vouchers", "/api/v1/vouchers/save-and-post"] {
        let (s, first) = post(&api, path, "z1", &body(1_000)).await;
        assert_eq!(s, 200, "{first}");
        let (s, again) = post(&api, path, "z1", &body(9_000)).await;
        assert_eq!((s, &again["code"]), (409, &json!("idempotency_mismatch")));
        let saved = &again["details"]["saved"]["voucher"];
        assert_eq!(saved["id"], first["voucher"]["id"], "{again}");
        assert_eq!(saved["lines"][0]["amount"]["amount"], 1_000);
        let (s, same) = post(&api, path, "z1", &body(1_000)).await;
        assert_eq!((s, &same), (200, &first));
    }
}
