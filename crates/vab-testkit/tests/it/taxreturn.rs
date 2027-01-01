use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use vab_api::{AppState, router};
use vab_testkit::*;

const M: i64 = 1_000_000;

struct Api {
    app: Router,
    token: String,
}

impl Api {
    async fn call(&self, method: &str, path: &str, body: Option<Value>) -> (StatusCode, Value) {
        let mut b = Request::builder().method(method).uri(path);
        if !self.token.is_empty() {
            b = b.header("authorization", format!("Bearer {}", self.token));
        }
        let req = match body {
            Some(v) => b
                .header("content-type", "application/json")
                .body(Body::from(v.to_string()))
                .unwrap(),
            None => b.body(Body::empty()).unwrap(),
        };
        let resp = self.app.clone().oneshot(req).await.unwrap();
        let status = resp.status();
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    async fn ok(&self, method: &str, path: &str, body: Option<Value>) -> Value {
        let (s, v) = self.call(method, path, body).await;
        assert_eq!(s, StatusCode::OK, "{method} {path}: {v}");
        v
    }

    async fn post_voucher(&self, date: &str, debit: &str, credit: &str, amount: i64) {
        self.ok(
            "POST",
            "/api/v1/vouchers/save-and-post",
            Some(json!({
                "voucher_type": "PKT", "voucher_date": date, "posting_date": date, "memo": "Thử",
                "lines": [{ "debit_code": debit, "credit_code": credit, "amount": amount, "memo": "Thử" }]
            })),
        )
        .await;
    }
}

async fn setup() -> Api {
    let dir = temp_dir("taxreturn");
    let mut api = Api {
        app: router(AppState::new(&dir)),
        token: String::new(),
    };
    api.ok(
        "POST",
        "/api/v1/setup/data-files",
        Some(json!({
            "code": "acme", "company_name": "Công ty ACME", "tax_code": "0101234567", "address": "Hà Nội",
            "books_start_date": "2026-01-01", "admin_username": "admin", "admin_password": "matkhau-123"
        })),
    )
    .await;
    let v = api
        .ok(
            "POST",
            "/api/v1/auth/login",
            Some(json!({ "data": "acme", "username": "admin", "password": "matkhau-123" })),
        )
        .await;
    api.token = v["token"].as_str().unwrap().to_owned();
    api
}

fn change<'a>(changes: &'a Value, code: &str) -> Option<&'a Value> {
    changes
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["code"] == code)
}

#[tokio::test]
async fn a_draft_is_saved_compared_filed_and_then_frozen() {
    let api = setup().await;
    api.post_voucher("2026-02-10", "111", "511", 1_000 * M)
        .await;
    api.post_voucher("2026-03-01", "6424", "111", 400 * M).await;
    api.ok(
        "POST",
        "/api/v1/cit/adjustments",
        Some(json!({ "date": "2026-03-15", "direction": "add", "amount": 20 * M, "reason": "Tiền phạt" })),
    )
    .await;

    let draft = api
        .ok(
            "POST",
            "/api/v1/tax-returns",
            Some(json!({
                "kind": "tndn03", "from": "2026-01-01", "to": "2026-12-31",
                "manual": { "G2": 100 * M, "ZZ": 5 }, "note": "Bản nháp đầu"
            })),
        )
        .await;
    let id = draft["id"].as_i64().unwrap();
    assert_eq!(
        (
            draft["status"].as_str(),
            draft["label"].as_str(),
            draft["headline_amount"].as_i64(),
            draft["created_by"].as_str(),
            draft["note"].as_str()
        ),
        (
            Some("draft"),
            Some("Năm 2026"),
            Some(24 * M),
            Some("admin"),
            Some("Bản nháp đầu")
        )
    );
    assert_eq!(draft["manual"], json!({ "G2": 100 * M }));
    assert!(draft["headline_label"].as_str().unwrap().contains("[I]"));

    let again = api
        .ok(
            "POST",
            "/api/v1/tax-returns",
            Some(json!({ "kind": "tndn03", "from": "2026-01-01", "to": "2026-12-31", "manual": { "G2": 120 * M } })),
        )
        .await;
    assert_eq!(
        (again["id"].as_i64(), again["headline_amount"].as_i64()),
        (Some(id), Some(4 * M))
    );
    let list = api
        .ok("GET", "/api/v1/tax-returns?kind=tndn03&year=2026", None)
        .await;
    assert_eq!(list.as_array().unwrap().len(), 1);
    let exact = api
        .ok(
            "GET",
            "/api/v1/tax-returns?kind=tndn03&from=2026-01-01&to=2026-12-31",
            None,
        )
        .await;
    assert_eq!(exact.as_array().unwrap().len(), 1);
    let other = api.ok("GET", "/api/v1/tax-returns?kind=gtgt01", None).await;
    assert!(other.as_array().unwrap().is_empty());

    let d = api
        .ok("GET", &format!("/api/v1/tax-returns/{id}"), None)
        .await;
    assert_eq!(d["meta"]["id"].as_i64(), Some(id));
    assert!(
        d["changes"].as_array().unwrap().is_empty(),
        "{}",
        d["changes"]
    );
    assert!(d["snapshot"]["rows"].as_array().unwrap().len() > 50);

    api.post_voucher("2026-04-01", "6424", "111", 10 * M).await;
    let d = api
        .ok("GET", &format!("/api/v1/tax-returns/{id}"), None)
        .await;
    let ch = &d["changes"];
    for (code, saved, current) in [
        ("A1", 600 * M, 590 * M),
        ("B13", 620 * M, 610 * M),
        ("C9", 124 * M, 122 * M),
        ("I", 4 * M, 2 * M),
    ] {
        let c = change(ch, code).unwrap_or_else(|| panic!("thiếu chỉ tiêu lệch {code}: {ch}"));
        assert_eq!(
            (c["saved"].as_i64(), c["current"].as_i64()),
            (Some(saved), Some(current)),
            "{code}"
        );
    }
    assert!(change(ch, "B4").is_none(), "B4 không đổi");

    let filed = api
        .ok(
            "POST",
            &format!("/api/v1/tax-returns/{id}/file"),
            Some(json!({ "filed_date": "2027-03-30", "filed_ref": "ETAX-0001" })),
        )
        .await;
    assert_eq!(
        (
            filed["status"].as_str(),
            filed["filed_date"].as_str(),
            filed["filed_ref"].as_str(),
            filed["headline_amount"].as_i64(),
            filed["note"].as_str()
        ),
        (
            Some("filed"),
            Some("2027-03-30"),
            Some("ETAX-0001"),
            Some(2 * M),
            Some("")
        )
    );
    let d = api
        .ok("GET", &format!("/api/v1/tax-returns/{id}"), None)
        .await;
    assert!(d["changes"].as_array().unwrap().is_empty());
    api.post_voucher("2026-05-01", "6424", "111", 10 * M).await;
    let d = api
        .ok("GET", &format!("/api/v1/tax-returns/{id}"), None)
        .await;
    assert_eq!(
        change(&d["changes"], "A1").unwrap()["saved"].as_i64(),
        Some(590 * M)
    );
    assert_eq!(d["meta"]["headline_amount"].as_i64(), Some(2 * M));

    for (m, path, body) in [
        (
            "POST",
            format!("/api/v1/tax-returns/{id}/file"),
            Some(json!({ "filed_date": "2027-04-01" })),
        ),
        ("DELETE", format!("/api/v1/tax-returns/{id}"), None),
    ] {
        let (s, v) = api.call(m, &path, body).await;
        assert_eq!(
            (s, v["code"].as_str()),
            (StatusCode::CONFLICT, Some("tax_return_filed")),
            "{m}"
        );
    }

    let supp = api
        .ok(
            "POST",
            "/api/v1/tax-returns",
            Some(json!({ "kind": "tndn03", "from": "2026-01-01", "to": "2026-12-31", "manual": {}, "note": "Bổ sung" })),
        )
        .await;
    let sid = supp["id"].as_i64().unwrap();
    assert_ne!(sid, id);
    assert_eq!(supp["status"].as_str(), Some("draft"));
    let list = api
        .ok("GET", "/api/v1/tax-returns?kind=tndn03&year=2026", None)
        .await;
    let order: Vec<(i64, &str)> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (r["id"].as_i64().unwrap(), r["status"].as_str().unwrap()))
        .collect();
    assert_eq!(order, vec![(sid, "draft"), (id, "filed")]);
    api.ok("DELETE", &format!("/api/v1/tax-returns/{sid}"), None)
        .await;
    let list = api.ok("GET", "/api/v1/tax-returns", None).await;
    assert_eq!(list.as_array().unwrap().len(), 1);
    let (s, v) = api
        .call("GET", &format!("/api/v1/tax-returns/{sid}"), None)
        .await;
    assert_eq!(
        (s, v["code"].as_str()),
        (StatusCode::NOT_FOUND, Some("not_found"))
    );
}

#[tokio::test]
async fn gtgt01_drafts_keep_their_manual_entries() {
    let api = setup().await;
    let d = api
        .ok(
            "POST",
            "/api/v1/tax-returns",
            Some(json!({ "kind": "gtgt01", "from": "2026-07-01", "to": "2026-07-31", "manual": { "37": 5000 } })),
        )
        .await;
    assert_eq!(d["status"].as_str(), Some("draft"));
    assert_eq!(d["manual"], json!({ "37": 5000 }));
    assert!(
        d["label"].as_str().unwrap().contains("07/2026"),
        "{}",
        d["label"]
    );
    assert!(d["headline_label"].as_str().unwrap().contains("[40]"));
    assert_eq!(d["headline_amount"].as_i64(), Some(5000));
    let got = api
        .ok("GET", &format!("/api/v1/tax-returns/{}", d["id"]), None)
        .await;
    assert!(got["changes"].as_array().unwrap().is_empty());
    assert_eq!(got["snapshot"]["form"].as_str(), Some("TT89"));
    let d2 = api
        .ok(
            "POST",
            "/api/v1/tax-returns",
            Some(
                json!({ "kind": "gtgt01", "from": "2026-08-01", "to": "2026-08-31", "manual": {} }),
            ),
        )
        .await;
    assert_ne!(d["id"], d2["id"]);
    let both = api.ok("GET", "/api/v1/tax-returns?kind=gtgt01", None).await;
    let tos: Vec<&str> = both
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["to"].as_str().unwrap())
        .collect();
    assert_eq!(tos, vec!["2026-08-31", "2026-07-31"]);
}

#[tokio::test]
async fn invalid_requests_are_refused() {
    let api = setup().await;
    let bad = |body: Value| {
        let api = &api;
        async move {
            let (s, v) = api.call("POST", "/api/v1/tax-returns", Some(body)).await;
            (s, v["code"].as_str().map(str::to_owned))
        }
    };
    let want = (StatusCode::BAD_REQUEST, Some("invalid_input".to_owned()));
    assert_eq!(
        bad(json!({ "kind": "xx", "from": "2026-01-01", "to": "2026-12-31" })).await,
        want
    );
    assert_eq!(
        bad(json!({ "kind": "tndn03", "from": "2026-01-01", "to": "2026-06-30" })).await,
        want
    );
    assert_eq!(
        bad(json!({ "kind": "tndn03", "from": "2026-03-01", "to": "2026-12-31" })).await,
        want
    );
    assert_eq!(bad(json!({ "kind": "tndn03", "from": "2026-01-01", "to": "2026-12-31", "manual": { "G2": -1 } })).await, want);
    assert_eq!(
        bad(json!({ "kind": "gtgt01", "from": "2026-08-01", "to": "2026-07-01" }))
            .await
            .0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        api.call("GET", "/api/v1/tax-returns?year=abc", None)
            .await
            .0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        api.call("GET", "/api/v1/tax-returns/abc", None).await.0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        api.call("GET", "/api/v1/tax-returns/999", None).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        api.call(
            "POST",
            "/api/v1/tax-returns/999/file",
            Some(json!({ "filed_date": "2027-01-01" }))
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    let anon = Api {
        app: api.app.clone(),
        token: String::new(),
    };
    assert_eq!(
        anon.call("GET", "/api/v1/tax-returns", None).await.0,
        StatusCode::UNAUTHORIZED
    );
}
