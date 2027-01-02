use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use vab_api::gate::{ENDPOINTS, Gate, openapi};
use vab_api::{AppState, router};
use vab_domain::permission::{Action, Function, default_roles};
use vab_testkit::*;

struct Api {
    app: Router,
}

impl Api {
    async fn call(
        &self,
        method: &str,
        path: &str,
        token: Option<&str>,
        body: Option<Value>,
        extra: &[(&str, &str)],
    ) -> (StatusCode, Value) {
        let mut b = Request::builder().method(method).uri(path);
        if let Some(t) = token {
            b = b.header("authorization", format!("Bearer {t}"));
        }
        for (k, v) in extra {
            b = b.header(*k, *v);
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

    async fn login(&self, user: &str, pw: &str) -> String {
        let (s, v) = self
            .call(
                "POST",
                "/api/v1/auth/login",
                None,
                Some(json!({ "data": "acme", "username": user, "password": pw })),
                &[],
            )
            .await;
        assert_eq!(s, StatusCode::OK, "login {user}: {v}");
        let mut token = v["token"].as_str().unwrap().to_owned();
        if v["must_change_password"] == json!(true) {
            let tmp = format!("{pw}-tam");
            for (old, new) in [(pw, tmp.as_str()), (tmp.as_str(), pw)] {
                let (s, v) = self
                    .call(
                        "POST",
                        "/api/v1/auth/change-password",
                        Some(&token),
                        Some(json!({ "old_password": old, "new_password": new })),
                        &[],
                    )
                    .await;
                assert_eq!(s, StatusCode::OK, "đổi mật khẩu {user}: {v}");
                token = v["token"].as_str().unwrap().to_owned();
            }
        }
        token
    }
}

async fn fresh() -> (Api, std::path::PathBuf) {
    let dir = temp_dir("api");
    let state = AppState::new(&dir);
    (Api { app: router(state) }, dir)
}

fn create_body() -> Value {
    json!({
        "code": "acme", "company_name": "Công ty ACME", "tax_code": "0101234567", "address": "Hà Nội",
        "books_start_date": "2026-01-01", "foreign_enabled": true,
        "admin_username": "admin", "admin_password": "matkhau-123"
    })
}

#[tokio::test]
async fn gate_g2_end_to_end_cycle() {
    let (api, dir) = fresh().await;
    let (s, v) = api
        .call(
            "POST",
            "/api/v1/setup/data-files",
            None,
            Some(create_body()),
            &[],
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let (s, v) = api.call("GET", "/api/v1/data-files", None, None, &[]).await;
    assert_eq!((s, v[0]["code"].as_str()), (StatusCode::OK, Some("acme")));
    assert_eq!(
        api.call(
            "POST",
            "/api/v1/setup/data-files",
            None,
            Some(create_body()),
            &[]
        )
        .await
        .0,
        StatusCode::CONFLICT,
        "same code twice"
    );

    let admin = api.login("admin", "matkhau-123").await;
    for (u, role, self_post) in [("ktt", "KTT", true), ("ketoan", "KTTT", false)] {
        let (s, v) = api.call("POST", "/api/v1/users", Some(&admin), Some(json!({ "username": u, "password": "matkhau-456", "role_codes": [role], "self_posting": self_post })), &[]).await;
        assert_eq!(s, StatusCode::OK, "{v}");
    }
    let ktt = api.login("ktt", "matkhau-456").await;
    let ketoan = api.login("ketoan", "matkhau-456").await;

    let (_, cust) = api.call("POST", "/api/v1/objects", Some(&ktt), Some(json!({ "code": "KH01", "name": "Khách 01", "kind": "customer", "tax_code": "0309876543" })), &[]).await;
    let cust_id = cust["id"].as_str().unwrap().to_owned();
    let (s, _) = api
        .call(
            "PUT",
            "/api/v1/exchange-rates",
            Some(&ktt),
            Some(json!({ "currency": "USD", "date": "2026-03-01", "rate": "25000" })),
            &[],
        )
        .await;
    assert_eq!(s, StatusCode::OK);

    let v = |ty: &str, date: &str, lines: Value| json!({ "voucher_type": ty, "voucher_date": date, "posting_date": date, "memo": "thử", "lines": lines });
    let line =
        |d: &str, c: &str, amt: i64| json!({ "debit_code": d, "credit_code": c, "amount": amt });

    let (s, pt) = api
        .call(
            "POST",
            "/api/v1/vouchers",
            Some(&ketoan),
            Some(v(
                "PT",
                "2026-03-02",
                json!([line("111", "511", 2_000_000)]),
            )),
            &[("idempotency-key", "k-1")],
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{pt}");
    assert_eq!(pt["voucher"]["voucher_no"], "PT2026-00001");
    let (_, again) = api
        .call(
            "POST",
            "/api/v1/vouchers",
            Some(&ketoan),
            Some(v(
                "PT",
                "2026-03-02",
                json!([line("111", "511", 2_000_000)]),
            )),
            &[("idempotency-key", "k-1")],
        )
        .await;
    assert_eq!(
        again["voucher"]["id"], pt["voucher"]["id"],
        "same Idempotency-Key, same voucher"
    );
    let pt_id = pt["voucher"]["id"].as_str().unwrap();
    assert!(
        pt["allowed_actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a == "submit")
    );
    assert!(
        !pt["allowed_actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a == "self_post" || a == "post")
    );
    assert_eq!(
        api.call(
            "POST",
            &format!("/api/v1/vouchers/{pt_id}/actions/self_post"),
            Some(&ketoan),
            None,
            &[]
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    for (who, act) in [(&ketoan, "submit"), (&ktt, "approve"), (&ktt, "post")] {
        let (s, r) = api
            .call(
                "POST",
                &format!("/api/v1/vouchers/{pt_id}/actions/{act}"),
                Some(who),
                None,
                &[],
            )
            .await;
        assert_eq!(s, StatusCode::OK, "{act}: {r}");
    }
    let (s, pc) = api
        .call(
            "POST",
            "/api/v1/vouchers/save-and-post",
            Some(&ktt),
            Some(v("PC", "2026-03-03", json!([line("6428", "111", 300_000)]))),
            &[],
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{pc}");
    let (s, bc) = api
        .call(
            "POST",
            "/api/v1/vouchers/save-and-post",
            Some(&ktt),
            Some(v("BC", "2026-03-04", json!([line("112", "511", 700_000)]))),
            &[],
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{bc}");
    let (s, bn) = api
        .call(
            "POST",
            "/api/v1/vouchers/save-and-post",
            Some(&ktt),
            Some(v("BN", "2026-03-05", json!([line("6428", "112", 100_000)]))),
            &[],
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{bn}");
    let usd = json!({ "voucher_type": "PKT", "voucher_date": "2026-03-06", "posting_date": "2026-03-06", "currency": "USD",
        "lines": [{ "debit_code": "131", "credit_code": "511", "original": 10000, "debit_object": cust_id }] });
    let (s, pkt) = api
        .call(
            "POST",
            "/api/v1/vouchers/save-and-post",
            Some(&ktt),
            Some(usd),
            &[],
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{pkt}");
    assert_eq!(pkt["voucher"]["lines"][0]["amount"]["amount"], 2_500_000);

    let pc_id = pc["voucher"]["id"].as_str().unwrap();
    let (s, e) = api
        .call(
            "POST",
            &format!("/api/v1/vouchers/{pc_id}/actions/unpost"),
            Some(&ktt),
            Some(json!({})),
            &[],
        )
        .await;
    assert_eq!(
        (s, e["code"].as_str()),
        (StatusCode::BAD_REQUEST, Some("reason_required"))
    );
    let (s, _) = api
        .call(
            "POST",
            &format!("/api/v1/vouchers/{pc_id}/actions/unpost"),
            Some(&ktt),
            Some(json!({ "reason": "sửa số tiền" })),
            &[],
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let (s, r) = api
        .call(
            "POST",
            &format!("/api/v1/vouchers/{pc_id}/actions/self_post"),
            Some(&ktt),
            None,
            &[],
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{r}");

    let (s, tb) = api
        .call(
            "GET",
            "/api/v1/reports/trial-balance?from=2026-03-01&to=2026-03-31",
            Some(&ktt),
            None,
            &[],
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{tb}");
    assert_eq!(tb["balanced"], true);
    let (_, b02) = api
        .call(
            "GET",
            "/api/v1/reports/statements/B02?from=2026-01-01&to=2026-12-31",
            Some(&ktt),
            None,
            &[],
        )
        .await;
    let rev = b02["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["code"] == "01")
        .unwrap()["values"][0]
        .as_i64()
        .unwrap();
    assert_eq!(rev, 2_000_000 + 700_000 + 2_500_000);
    let (_, ver) = api
        .call("GET", "/api/v1/system/verify", Some(&admin), None, &[])
        .await;
    assert_eq!(ver["ok"], true, "{ver}");
    assert!(ver["entries"].as_i64().unwrap() >= 5);

    let (s, e) = api
        .call(
            "POST",
            "/api/v1/vouchers",
            Some(&ktt),
            Some(json!({ "oops": 1 })),
            &[],
        )
        .await;
    assert_eq!(
        (s, e["code"].as_str()),
        (StatusCode::BAD_REQUEST, Some("invalid_input"))
    );
    let mut dup = v("PT", "2026-03-09", json!([line("111", "511", 1)]));
    dup["voucher_no"] = json!("PT2026-00001");
    let (s, e) = api
        .call("POST", "/api/v1/vouchers", Some(&ktt), Some(dup), &[])
        .await;
    assert_eq!(
        (s, e["code"].as_str()),
        (StatusCode::CONFLICT, Some("voucher_no_taken")),
        "{e}"
    );
    assert!(e["details"]["suggestion"].is_string());
    assert_eq!(
        api.call("GET", "/api/v1/vouchers", None, None, &[]).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        api.call("GET", "/api/v1/vouchers", Some("acme~deadbeef"), None, &[])
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    let _ = std::fs::remove_dir_all(dir);
}

fn expected_ok(gate: Gate, role: &str) -> Option<bool> {
    let roles = default_roles();
    let r = roles.iter().find(|r| r.code == role)?;
    match gate {
        Gate::Public | Gate::Auth => Some(true),
        Gate::Admin => Some(r.is_admin),
        Gate::Perm(f, a) => {
            let mut g: std::collections::HashMap<_, _> = r.grants.clone().into_iter().collect();
            vab_domain::permission::resolve_children(&mut g);
            Some(r.is_admin || g.get(&f).is_some_and(|g| g.contains(a)))
        }
    }
}

#[tokio::test]
async fn permission_matrix_every_role_times_every_endpoint() {
    let (api, dir) = fresh().await;
    api.call(
        "POST",
        "/api/v1/setup/data-files",
        None,
        Some(create_body()),
        &[],
    )
    .await;
    let admin = api.login("admin", "matkhau-123").await;
    let roles: Vec<String> = default_roles()
        .into_iter()
        .filter(|r| !r.is_admin)
        .map(|r| r.code)
        .collect();
    let mut tokens = vec![("QTDL".to_owned(), admin.clone())];
    for r in &roles {
        let name = format!("u_{}", r.to_lowercase());
        let (s, v) = api
            .call(
                "POST",
                "/api/v1/users",
                Some(&admin),
                Some(json!({ "username": name, "password": "matkhau-456", "role_codes": [r] })),
                &[],
            )
            .await;
        assert_eq!(s, StatusCode::OK, "{v}");
        tokens.push((r.clone(), api.login(&name, "matkhau-456").await));
    }
    let any_id = "0191aaaa-bbbb-7ccc-8ddd-eeeeffff0000";
    let mut checked = 0;
    for ep in ENDPOINTS {
        if matches!(ep.gate, Gate::Public)
            || matches!(
                ep.path,
                "/api/v1/system/shutdown" | "/api/v1/auth/logout" | "/api/v1/auth/change-password"
            )
        {
            continue;
        }
        let path = ep
            .path
            .replace("{id}", any_id)
            .replace("{action}", "submit")
            .replace("{code}", "B01")
            .replace("export/{kind}", "export/trial-balance");
        for (role, tok) in &tokens {
            let mut want = expected_ok(ep.gate, role).unwrap();
            if ep.path == "/api/v1/years/{id}/close" {
                want &=
                    expected_ok(Gate::Perm(Function::PeriodClosing, Action::CREATE), role).unwrap();
            }
            if ep.path == "/api/v1/import/vouchers" && role != "QTDL" {
                want = default_roles()
                    .iter()
                    .find(|r| &r.code == role)
                    .is_some_and(|r| {
                        r.grants.iter().any(|(f, a)| {
                            (f.is_voucher() || *f == Function::PeriodClosing)
                                && a.contains(Action::CREATE)
                        })
                    });
            }
            let body = if ep.method == "GET" || ep.method == "DELETE" {
                None
            } else {
                Some(json!({}))
            };
            let (s, v) = api.call(ep.method, &path, Some(tok), body, &[]).await;
            if want {
                assert!(
                    s != StatusCode::FORBIDDEN && s != StatusCode::UNAUTHORIZED,
                    "{role} must reach {} {} but got {s} {v}",
                    ep.method,
                    ep.path
                );
            } else {
                assert_eq!(
                    s,
                    StatusCode::FORBIDDEN,
                    "{role} must be refused on {} {}",
                    ep.method,
                    ep.path
                );
            }
            checked += 1;
        }
    }
    assert!(
        checked >= ENDPOINTS.len() * 5,
        "matrix covered {checked} cells"
    );
    let tok = &tokens.iter().find(|t| t.0 == "KTTT").unwrap().1;
    assert_ne!(
        api.call(
            "GET",
            "/api/v1/reports/trial-balance?from=2026-01-01&to=2026-12-31",
            Some(tok),
            None,
            &[]
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    let (s, _) = api
        .call(
            "PUT",
            "/api/v1/roles/KTTT",
            Some(&admin),
            Some(json!({ "grants": [{ "function": "accounts", "actions": Action::USE.bits() }] })),
            &[],
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(
        api.call(
            "GET",
            "/api/v1/reports/trial-balance?from=2026-01-01&to=2026-12-31",
            Some(tok),
            None,
            &[]
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        api.call(
            "PUT",
            "/api/v1/roles/QTDL",
            Some(&admin),
            Some(json!({ "grants": [] })),
            &[]
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    let _ = Function::ALL;
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn openapi_contract_matches_the_snapshot() {
    let doc = serde_json::to_string_pretty(&openapi()).unwrap() + "\n";
    let snap = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/openapi.snapshot.json");
    if std::env::var("UPDATE_SNAPSHOT").is_ok() || !snap.exists() {
        std::fs::write(&snap, &doc).unwrap();
    }
    let old = std::fs::read_to_string(&snap)
        .unwrap()
        .replace("\r\n", "\n");
    assert_eq!(
        old, doc,
        "the API contract changed: review it, then run with UPDATE_SNAPSHOT=1"
    );
}

#[tokio::test]
async fn stock_cycle_and_rights_over_http() {
    let (api, dir) = fresh().await;
    let (s, v) = api
        .call(
            "POST",
            "/api/v1/setup/data-files",
            None,
            Some(create_body()),
            &[],
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let admin = api.login("admin", "matkhau-123").await;
    let a = Some(admin.as_str());

    for (u, role) in [("viewer", "XEM"), ("payer", "KTTT")] {
        let (s, v) = api
            .call(
                "POST",
                "/api/v1/users",
                a,
                Some(json!({ "username": u, "password": "matkhau-456", "role_codes": [role], "self_posting": false })),
                &[],
            )
            .await;
        assert_eq!(s, StatusCode::OK, "{v}");
    }
    let viewer = api.login("viewer", "matkhau-456").await;
    let payer = api.login("payer", "matkhau-456").await;

    let (s, _) = api
        .call(
            "POST",
            "/api/v1/stock/warehouses",
            a,
            Some(json!({ "code": "K1", "name": "Kho chính" })),
            &[],
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let (s, _) = api
        .call("GET", "/api/v1/stock/warehouses", Some(&viewer), None, &[])
        .await;
    assert_eq!(s, StatusCode::OK);
    let (s, _) = api
        .call(
            "POST",
            "/api/v1/stock/warehouses",
            Some(&viewer),
            Some(json!({ "code": "K2", "name": "x" })),
            &[],
        )
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, _) = api
        .call("GET", "/api/v1/stock/items", Some(&payer), None, &[])
        .await;
    assert_eq!(s, StatusCode::OK);
    let (s, _) = api
        .call(
            "POST",
            "/api/v1/stock/costing",
            Some(&payer),
            Some(json!({ "to": "2026-01-31" })),
            &[],
        )
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN);

    let (s, v) = api
        .call(
            "POST",
            "/api/v1/stock/items",
            a,
            Some(json!({ "code": "H1", "name": "Hàng 1", "unit": "cái" })),
            &[],
        )
        .await;
    assert_eq!(
        (s, v["method"].as_str()),
        (StatusCode::OK, Some("moving_average")),
        "{v}"
    );

    let rec = json!({ "item": "H1", "warehouse": "K1", "date": "2026-01-05", "qty": "10", "amount": 1000000, "counter_account": "111" });
    let (s, v1) = api
        .call(
            "POST",
            "/api/v1/stock/receipts",
            a,
            Some(rec.clone()),
            &[("idempotency-key", "k-1")],
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v1}");
    let (_, v2) = api
        .call(
            "POST",
            "/api/v1/stock/receipts",
            a,
            Some(rec),
            &[("idempotency-key", "k-1")],
        )
        .await;
    assert_eq!(v1["id"], v2["id"], "a retry returns the same movement");

    let (s, _) = api
        .call(
            "POST",
            "/api/v1/stock/issues",
            a,
            Some(json!({ "item": "H1", "warehouse": "K1", "date": "2026-01-10", "qty": "4" })),
            &[],
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let (s, v) = api
        .call(
            "POST",
            "/api/v1/stock/issues",
            a,
            Some(json!({ "item": "H1", "warehouse": "K1", "date": "2026-01-11", "qty": "7" })),
            &[],
        )
        .await;
    assert_eq!(
        (s, v["code"].as_str()),
        (StatusCode::CONFLICT, Some("insufficient_stock"))
    );

    let (s, v) = api
        .call("GET", "/api/v1/stock/costing?to=2026-01-31", a, None, &[])
        .await;
    assert_eq!(
        (s, v["total_cost"].as_i64()),
        (StatusCode::OK, Some(400_000)),
        "{v}"
    );
    let (s, v) = api
        .call(
            "POST",
            "/api/v1/stock/costing",
            a,
            Some(json!({ "to": "2026-01-31" })),
            &[],
        )
        .await;
    assert_eq!(
        (s, v["issues_costed"].as_i64()),
        (StatusCode::OK, Some(1)),
        "{v}"
    );

    let (_, v) = api
        .call(
            "GET",
            "/api/v1/stock/summary?from=2026-01-01&to=2026-01-31",
            a,
            None,
            &[],
        )
        .await;
    assert_eq!(v[0]["closing_amount"].as_i64(), Some(600_000), "{v}");
    let (_, v) = api
        .call(
            "GET",
            "/api/v1/stock/reconciliation?as_of=2026-01-31",
            a,
            None,
            &[],
        )
        .await;
    assert_eq!(v[0]["difference"].as_i64(), Some(0), "{v}");
    let (_, v) = api
        .call("GET", "/api/v1/stock/card?item=H1", a, None, &[])
        .await;
    assert_eq!(v.as_array().map(Vec::len), Some(2));

    let vid = v1["voucher_id"].as_str().unwrap().to_owned();
    let (s, v) = api
        .call(
            "POST",
            &format!("/api/v1/vouchers/{vid}/actions/unpost"),
            a,
            Some(json!({ "reason": "nhầm" })),
            &[],
        )
        .await;
    assert_eq!(
        (s, v["code"].as_str()),
        (StatusCode::CONFLICT, Some("owned_by_module"))
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn trade_and_partner_reports_over_http() {
    let (api, dir) = fresh().await;
    let (s, v) = api
        .call(
            "POST",
            "/api/v1/setup/data-files",
            None,
            Some(create_body()),
            &[],
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let admin = api.login("admin", "matkhau-123").await;
    let a = Some(admin.as_str());
    let (s, v) = api
        .call(
            "POST",
            "/api/v1/users",
            a,
            Some(json!({ "username": "viewer", "password": "matkhau-456", "role_codes": ["XEM"], "self_posting": false })),
            &[],
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let viewer = api.login("viewer", "matkhau-456").await;
    for (code, kind) in [("KH1", "customer"), ("NCC1", "supplier")] {
        let (s, v) = api
            .call(
                "POST",
                "/api/v1/objects",
                a,
                Some(json!({ "code": code, "name": code, "kind": kind, "tax_code": "0309876543" })),
                &[],
            )
            .await;
        assert_eq!(s, StatusCode::OK, "{v}");
    }
    let sale = json!({
        "date": "2026-03-05", "partner": "KH1",
        "invoice": { "form_no": "1", "series": "C26TBB", "number": "0000001", "date": "2026-03-05" },
        "lines": [{ "description": "Dịch vụ tư vấn", "amount": 2000000, "vat_code": "10", "account": "511" }]
    });
    let (s, _) = api
        .call(
            "POST",
            "/api/v1/trade/sales",
            Some(&viewer),
            Some(sale.clone()),
            &[],
        )
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, v) = api
        .call(
            "POST",
            "/api/v1/trade/sales",
            a,
            Some(sale),
            &[("idempotency-key", "s-1")],
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(
        (v["vat_amount"].as_i64(), v["gross_amount"].as_i64()),
        (Some(200_000), Some(2_200_000))
    );
    let vid = v["voucher_id"].as_str().unwrap().to_owned();

    let (s, v) = api
        .call(
            "GET",
            "/api/v1/trade/documents?from=2026-03-01&to=2026-03-31&kind=sale",
            Some(&viewer),
            None,
            &[],
        )
        .await;
    assert_eq!(
        (s, v.as_array().map(Vec::len)),
        (StatusCode::OK, Some(1)),
        "{v}"
    );

    let (_, v) = api
        .call(
            "GET",
            "/api/v1/reports/partner-balances?account=131&from=2026-03-01&to=2026-03-31",
            a,
            None,
            &[],
        )
        .await;
    assert_eq!(
        v["rows"][0]["closing_debit"].as_i64(),
        Some(2_200_000),
        "{v}"
    );
    let (_, v) = api
        .call(
            "GET",
            "/api/v1/reports/partner-aging?account=131&as_of=2026-04-30&bounds=30,60",
            a,
            None,
            &[],
        )
        .await;
    assert_eq!(v["rows"][0]["buckets"], json!([0, 2_200_000, 0]), "{v}");
    let (s, v) = api
        .call(
            "GET",
            "/api/v1/reports/partner-aging?account=131&as_of=2026-04-30&bounds=60,30",
            a,
            None,
            &[],
        )
        .await;
    assert_eq!(
        (s, v["code"].as_str()),
        (StatusCode::BAD_REQUEST, Some("invalid_input"))
    );

    let (s, v) = api
        .call(
            "POST",
            &format!("/api/v1/vouchers/{vid}/actions/unpost"),
            a,
            Some(json!({ "reason": "x" })),
            &[],
        )
        .await;
    assert_eq!(
        (s, v["code"].as_str()),
        (StatusCode::CONFLICT, Some("owned_by_module"))
    );
    let (s, v) = api
        .call(
            "POST",
            &format!("/api/v1/trade/documents/{vid}/cancel"),
            a,
            Some(json!({ "reason": "lập nhầm" })),
            &[],
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let (_, v) = api
        .call(
            "GET",
            &format!("/api/v1/trade/documents/{vid}"),
            a,
            None,
            &[],
        )
        .await;
    assert_eq!(v["active"], json!(false));
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn sx06_admin_resets_a_forgotten_password() {
    let (api, dir) = fresh().await;
    api.call(
        "POST",
        "/api/v1/setup/data-files",
        None,
        Some(create_body()),
        &[],
    )
    .await;
    let admin = api.login("admin", "matkhau-123").await;
    let a = Some(admin.as_str());
    for u in ["ketoan", "ketoan2"] {
        let (s, v) = api
            .call(
                "POST",
                "/api/v1/users",
                a,
                Some(json!({ "username": u, "password": "matkhau-456", "role_codes": ["KTTT"] })),
                &[],
            )
            .await;
        assert_eq!(s, StatusCode::OK, "{v}");
    }
    let (_, users) = api.call("GET", "/api/v1/users", a, None, &[]).await;
    let id_of = |n: &str| {
        users
            .as_array()
            .unwrap()
            .iter()
            .find(|u| u["username"] == n)
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let (kt, kt2, adm) = (id_of("ketoan"), id_of("ketoan2"), id_of("admin"));
    let old = api.login("ketoan", "matkhau-456").await;
    let other = api.login("ketoan2", "matkhau-456").await;

    let (s, _) = api
        .call(
            "POST",
            &format!("/api/v1/users/{kt}/reset-password"),
            Some(&other),
            None,
            &[],
        )
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, v) = api
        .call(
            "POST",
            &format!("/api/v1/users/{adm}/reset-password"),
            a,
            None,
            &[],
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    let (s, _) = api
        .call(
            "POST",
            "/api/v1/users/0191aaaa-bbbb-7ccc-8ddd-eeeeffff0000/reset-password",
            a,
            None,
            &[],
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);

    let (s, v) = api
        .call(
            "POST",
            &format!("/api/v1/users/{kt}/reset-password"),
            a,
            None,
            &[],
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let temp = v["temp_password"].as_str().unwrap().to_owned();
    assert_eq!(temp.len(), 12);
    let (s, _) = api
        .call("GET", "/api/v1/auth/me", Some(&old), None, &[])
        .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    let (s, _) = api
        .call(
            "POST",
            "/api/v1/auth/login",
            None,
            Some(json!({ "data": "acme", "username": "ketoan", "password": "matkhau-456" })),
            &[],
        )
        .await;
    assert_ne!(s, StatusCode::OK);
    let (s, v) = api
        .call(
            "POST",
            "/api/v1/auth/login",
            None,
            Some(json!({ "data": "acme", "username": "ketoan", "password": temp })),
            &[],
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["must_change_password"], json!(true));
    let tok = v["token"].as_str().unwrap().to_owned();
    let (s, _) = api
        .call("GET", "/api/v1/objects", Some(&tok), None, &[])
        .await;
    assert_ne!(s, StatusCode::OK);
    let (s, v) = api
        .call(
            "POST",
            "/api/v1/auth/change-password",
            Some(&tok),
            Some(json!({ "old_password": temp, "new_password": "matkhau-789" })),
            &[],
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["must_change_password"], json!(false));
    let _ = api.login("ketoan", "matkhau-789").await;
    let (_, log) = api.call("GET", "/api/v1/audit", a, None, &[]).await;
    assert!(log.to_string().contains("password_reset"), "{log}");
    let _ = kt2;
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn sxc_vat_period_changes_by_date_and_settings_live_with_the_data() {
    let (api, dir) = fresh().await;
    api.call(
        "POST",
        "/api/v1/setup/data-files",
        None,
        Some(create_body()),
        &[],
    )
    .await;
    let admin = api.login("admin", "matkhau-123").await;
    let a = Some(admin.as_str());
    let (s, v) = api
        .call("GET", "/api/v1/settings/vat-period", a, None, &[])
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let initial = v["initial"].as_str().unwrap().to_owned();
    assert_eq!(v["current"], v["initial"]);
    assert_eq!(v["history"].as_array().unwrap().len(), 0);
    let other = if initial == "month" {
        "quarter"
    } else {
        "month"
    };
    let (s, _) = api
        .call(
            "POST",
            "/api/v1/settings/vat-period",
            a,
            Some(
                json!({ "period": "quarter", "effective_from": "2026-02-01", "reason": "TB thuế" }),
            ),
            &[],
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, _) = api
        .call(
            "POST",
            "/api/v1/settings/vat-period",
            a,
            Some(json!({ "period": other, "effective_from": "2026-04-01", "reason": "" })),
            &[],
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, v) = api.call("POST", "/api/v1/settings/vat-period", a, Some(json!({ "period": other, "effective_from": "2026-04-01", "reason": "Thông báo của cơ quan thuế" })), &[]).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["history"][0]["period"], json!(other));
    assert_eq!(v["initial"], json!(initial), "kỳ ban đầu không đổi");
    let (s, _) = api
        .call(
            "POST",
            "/api/v1/settings/vat-period",
            a,
            Some(json!({ "period": initial, "effective_from": "2026-01-01", "reason": "x" })),
            &[],
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (_, c) = api.call("GET", "/api/v1/company", a, None, &[]).await;
    assert!(
        c["vat_period"] == json!(other) || c["vat_period"] == json!(initial),
        "{c}"
    );

    let (s, _) = api
        .call("GET", "/api/v1/settings/app/la", a, None, &[])
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (s, v) = api
        .call("GET", "/api/v1/settings/app/gdt_lookup", a, None, &[])
        .await;
    assert_eq!((s, v["value"].as_str()), (StatusCode::OK, Some("")));
    let (s, _) = api
        .call(
            "PUT",
            "/api/v1/settings/app/gdt_lookup",
            a,
            Some(json!({ "value": "{khong" })),
            &[],
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, v) = api
        .call(
            "PUT",
            "/api/v1/settings/app/gdt_lookup",
            a,
            Some(json!({ "value": "{\"delayMs\":3000}" })),
            &[],
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let (_, v) = api
        .call("GET", "/api/v1/settings/app/gdt_lookup", a, None, &[])
        .await;
    assert_eq!(v["value"], json!("{\"delayMs\":3000}"));
    assert_eq!(v["updated_by"], json!("admin"));
    let (s, v) = api
        .call(
            "POST",
            "/api/v1/users",
            a,
            Some(json!({ "username": "kt", "password": "matkhau-456", "role_codes": ["KTTT"] })),
            &[],
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let kt = api.login("kt", "matkhau-456").await;
    let (s, _) = api
        .call(
            "PUT",
            "/api/v1/settings/app/tax_xml_signer",
            Some(&kt),
            Some(json!({ "value": "\"A\"" })),
            &[],
        )
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, v) = api
        .call(
            "PUT",
            "/api/v1/settings/app/default_accounts",
            a,
            Some(json!({ "value": "{\"sale_revenue\":\"5111\"}" })),
            &[],
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let (s, v) = api
        .call(
            "POST",
            "/api/v1/users",
            a,
            Some(json!({ "username": "th", "password": "matkhau-789", "role_codes": ["KTTH"] })),
            &[],
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let th = api.login("th", "matkhau-789").await;
    let (s, v) = api
        .call(
            "GET",
            "/api/v1/settings/default-accounts",
            Some(&th),
            None,
            &[],
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["value"], json!("{\"sale_revenue\":\"5111\"}"));
    let (s, _) = api
        .call(
            "PUT",
            "/api/v1/settings/app/default_accounts",
            Some(&th),
            Some(json!({ "value": "{}" })),
            &[],
        )
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, _) = api
        .call(
            "GET",
            "/api/v1/settings/default-accounts",
            Some(&kt),
            None,
            &[],
        )
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn ds_voucher_grid_and_view_templates() {
    let (api, dir) = fresh().await;
    api.call(
        "POST",
        "/api/v1/setup/data-files",
        None,
        Some(create_body()),
        &[],
    )
    .await;
    let admin = api.login("admin", "matkhau-123").await;
    for (u, role) in [("ktt", "KTT"), ("ketoan", "KTTT")] {
        let (s, v) = api.call("POST", "/api/v1/users", Some(&admin), Some(json!({ "username": u, "password": "matkhau-456", "role_codes": [role], "self_posting": true })), &[]).await;
        assert_eq!(s, StatusCode::OK, "{v}");
    }
    let ktt = api.login("ktt", "matkhau-456").await;
    let kt = api.login("ketoan", "matkhau-456").await;
    let mk = |t: &str, d: &str, memo: &str, dr: &str, cr: &str, amt: i64| {
        json!({ "voucher_type": t, "voucher_date": d, "posting_date": d, "memo": memo,
            "lines": [{ "debit_code": dr, "credit_code": cr, "amount": amt, "memo": memo }] })
    };
    for b in [
        mk(
            "PT",
            "2026-03-02",
            "Thu tiền bán hàng",
            "111",
            "511",
            20_000_000,
        ),
        mk(
            "PC",
            "2026-03-03",
            "Chi trả tiền điện",
            "6428",
            "111",
            900_000,
        ),
        mk(
            "PC",
            "2026-03-04",
            "Chi mua văn phòng phẩm",
            "6428",
            "111",
            12_000_000,
        ),
    ] {
        let (s, v) = api
            .call(
                "POST",
                "/api/v1/vouchers/save-and-post",
                Some(&ktt),
                Some(b),
                &[],
            )
            .await;
        assert_eq!(s, StatusCode::OK, "{v}");
    }
    let (s, v) = api
        .call(
            "POST",
            "/api/v1/vouchers",
            Some(&ktt),
            Some(mk(
                "PC",
                "2026-03-05",
                "Tạm ứng nháp",
                "811",
                "111",
                300_000,
            )),
            &[],
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let grid = |extra: &str| {
        format!("/api/v1/vouchers/grid?types=PT,PC&from=2026-03-01&to=2026-03-31{extra}")
    };

    let (s, v) = api
        .call(
            "GET",
            &grid("&sort=total:desc&limit=1"),
            Some(&kt),
            None,
            &[],
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["total"], json!(4));
    assert_eq!(v["rows"].as_array().unwrap().len(), 1);
    assert_eq!(v["rows"][0]["memo"], json!("Thu tiền bán hàng"));
    assert_eq!(v["rows"][0]["debit_account"], json!("111"));
    assert_eq!(v["totals"]["posted_receipt"], json!(20_000_000));
    assert_eq!(v["totals"]["posted_payment"], json!(12_900_000));
    assert_eq!(v["totals"]["unposted_count"], json!(1));
    assert_eq!(v["status_counts"]["draft"], json!(1));
    let (_, led) = api
        .call(
            "GET",
            "/api/v1/reports/ledger?account=111&from=2026-03-01&to=2026-03-31",
            Some(&kt),
            None,
            &[],
        )
        .await;
    let net = led["period_debit"].as_i64().unwrap() - led["period_credit"].as_i64().unwrap();
    assert_eq!(net, 20_000_000 - 12_900_000, "{led}");

    let (_, v) = api
        .call("GET", &grid("&q=tien%20dien"), Some(&kt), None, &[])
        .await;
    assert_eq!(v["total"], json!(1), "{v}");
    let f = "&grain=line&filter=%5B%7B%22field%22%3A%22debit_account%22%2C%22op%22%3A%22prefix%22%2C%22value%22%3A%22642%22%7D%5D";
    let (s, v) = api.call("GET", &grid(f), Some(&kt), None, &[]).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["total"], json!(2), "{v}");
    let bad = "&filter=%5B%7B%22field%22%3A%22password_hash%22%2C%22op%22%3A%22in%22%2C%22value%22%3A%22x%22%7D%5D";
    let (s, _) = api.call("GET", &grid(bad), Some(&kt), None, &[]).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    let (s, v) = api.call("GET", "/api/v1/trade/documents/grid?kind=purchase&from=2026-03-01&to=2026-03-31&sort=total:desc", Some(&ktt), None, &[]).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["total"], json!(0));
    let (s, _) = api
        .call(
            "GET",
            "/api/v1/trade/documents/grid?kind=khac",
            Some(&ktt),
            None,
            &[],
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    let tpl = |scope: &str, name: &str| json!({ "screen": "cash.list", "name": name, "scope": scope, "content": "{\"cols\":[\"voucher_no\"]}" });
    let (s, _) = api
        .call(
            "POST",
            "/api/v1/view-templates",
            Some(&kt),
            Some(tpl("shared", "Của tổ")),
            &[],
        )
        .await;
    assert_eq!(
        s,
        StatusCode::FORBIDDEN,
        "kế toán viên không có quyền mẫu dùng chung"
    );
    let (s, mine) = api
        .call(
            "POST",
            "/api/v1/view-templates",
            Some(&kt),
            Some(tpl("personal", "Của tôi")),
            &[],
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{mine}");
    let (s, shared) = api
        .call(
            "POST",
            "/api/v1/view-templates",
            Some(&ktt),
            Some(tpl("shared", "Định khoản")),
            &[],
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{shared}");
    let (s, _) = api
        .call(
            "POST",
            "/api/v1/view-templates",
            Some(&ktt),
            Some(tpl("shared", "Định khoản")),
            &[],
        )
        .await;
    assert_eq!(s, StatusCode::CONFLICT, "trùng tên");
    let (_, l) = api
        .call(
            "GET",
            "/api/v1/view-templates?screen=cash.list",
            Some(&kt),
            None,
            &[],
        )
        .await;
    assert_eq!(l.as_array().unwrap().len(), 2, "{l}");
    let (_, l) = api
        .call(
            "GET",
            "/api/v1/view-templates?screen=cash.list",
            Some(&ktt),
            None,
            &[],
        )
        .await;
    assert_eq!(
        l.as_array().unwrap().len(),
        1,
        "mẫu cá nhân của người khác không hiện: {l}"
    );
    let id = shared["id"].as_i64().unwrap();
    let mut upd = tpl("shared", "Định khoản đủ");
    upd["version"] = json!(1);
    let (s, v) = api
        .call(
            "PUT",
            &format!("/api/v1/view-templates/{id}"),
            Some(&ktt),
            Some(upd.clone()),
            &[],
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["version"], json!(2));
    let (s, v) = api
        .call(
            "PUT",
            &format!("/api/v1/view-templates/{id}"),
            Some(&ktt),
            Some(upd),
            &[],
        )
        .await;
    assert_eq!(s, StatusCode::CONFLICT, "{v}");
    assert_eq!(v["code"], json!("template_changed"));
    let (s, _) = api
        .call(
            "PUT",
            &format!("/api/v1/view-templates/{id}"),
            Some(&kt),
            Some(tpl("shared", "Sửa trộm")),
            &[],
        )
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (_, h) = api
        .call(
            "GET",
            &format!("/api/v1/view-templates/{id}/history"),
            Some(&ktt),
            None,
            &[],
        )
        .await;
    assert_eq!(h.as_array().unwrap().len(), 1, "{h}");
    let (s, v) = api
        .call(
            "POST",
            &format!("/api/v1/view-templates/{id}/restore/1"),
            Some(&ktt),
            None,
            &[],
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["name"], json!("Định khoản"));
    let mid = mine["id"].as_i64().unwrap();
    let (s, _) = api
        .call(
            "DELETE",
            &format!("/api/v1/view-templates/{mid}"),
            Some(&ktt),
            None,
            &[],
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (s, _) = api
        .call(
            "PUT",
            "/api/v1/view-templates/default",
            Some(&kt),
            Some(json!({ "screen": "cash.list", "key": format!("id:{mid}") })),
            &[],
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let (_, d) = api
        .call(
            "GET",
            "/api/v1/view-templates/default?screen=cash.list",
            Some(&kt),
            None,
            &[],
        )
        .await;
    assert_eq!(d["key"], json!(format!("id:{mid}")));
    let (_, log) = api
        .call("GET", "/api/v1/audit", Some(&admin), None, &[])
        .await;
    assert!(log.to_string().contains("view_template_updated"), "{log}");
    let _ = std::fs::remove_dir_all(dir);
}
