use axum::Router;
use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use tower::ServiceExt;
use vab_api::gate::openapi;
use vab_api::{AppState, router};
use vab_store_sqlite::{Db, data_path};
use vab_testkit::*;

struct Api {
    app: Router,
    dir: PathBuf,
    admin: String,
}

struct Answer {
    status: StatusCode,
    headers: HeaderMap,
    body: Value,
}

impl Api {
    async fn send(
        &self,
        method: &str,
        path: &str,
        token: Option<&str>,
        body: String,
        extra: &[(&str, &str)],
    ) -> Answer {
        let mut b = Request::builder().method(method).uri(path);
        if let Some(t) = token {
            b = b.header("authorization", format!("Bearer {t}"));
        }
        for (k, v) in extra {
            b = b.header(*k, *v);
        }
        if !body.is_empty() {
            b = b.header("content-type", "application/json");
        }
        let resp = self
            .app
            .clone()
            .oneshot(b.body(Body::from(body)).unwrap())
            .await
            .unwrap();
        let status = resp.status();
        let headers = resp.headers().clone();
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        Answer {
            status,
            headers,
            body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        }
    }

    async fn get(&self, path: &str) -> Answer {
        self.send("GET", path, Some(&self.admin), String::new(), &[])
            .await
    }

    async fn post(&self, path: &str, body: &Value, key: Option<&str>) -> Answer {
        let extra: Vec<(&str, &str)> = key.map(|k| ("idempotency-key", k)).into_iter().collect();
        self.send("POST", path, Some(&self.admin), body.to_string(), &extra)
            .await
    }

    async fn ok(&self, path: &str, body: Value) -> Value {
        let a = self.post(path, &body, None).await;
        assert_eq!(a.status, StatusCode::OK, "{path}: {}", a.body);
        a.body
    }

    async fn login(&self, user: &str, pw: &str) -> String {
        let a = self
            .send(
                "POST",
                "/api/v1/auth/login",
                None,
                json!({ "data": "acme", "username": user, "password": pw }).to_string(),
                &[],
            )
            .await;
        assert_eq!(a.status, StatusCode::OK, "login {user}: {}", a.body);
        let mut token = a.body["token"].as_str().unwrap().to_owned();
        if a.body["must_change_password"] == json!(true) {
            let tmp = format!("{pw}-tam");
            for (old, new) in [(pw, tmp.as_str()), (tmp.as_str(), pw)] {
                let a = self
                    .send(
                        "POST",
                        "/api/v1/auth/change-password",
                        Some(&token),
                        json!({ "old_password": old, "new_password": new }).to_string(),
                        &[],
                    )
                    .await;
                assert_eq!(a.status, StatusCode::OK, "đổi mật khẩu {user}: {}", a.body);
                token = a.body["token"].as_str().unwrap().to_owned();
            }
        }
        token
    }

    async fn file(&self) -> Db {
        Db::open_file(&data_path(&self.dir, "acme")).await.unwrap()
    }

    async fn scalar(&self, sql: &'static str) -> i64 {
        scalar(&self.file().await, sql).await
    }

    async fn vouchers(&self) -> i64 {
        self.scalar("SELECT COUNT(*) FROM voucher").await
    }

    async fn twice(&self, path: &str, body: Value, key: &str) -> Value {
        let first = self.post(path, &body, Some(key)).await;
        assert_eq!(first.status, StatusCode::OK, "{path}: {}", first.body);
        let before = (
            self.vouchers().await,
            self.scalar("SELECT COUNT(*) FROM ledger_entry").await,
        );
        let again = self.post(path, &body, Some(key)).await;
        assert_eq!(again.status, StatusCode::OK, "{path} again: {}", again.body);
        assert_eq!(again.body, first.body, "{path}: same answer");
        let after = (
            self.vouchers().await,
            self.scalar("SELECT COUNT(*) FROM ledger_entry").await,
        );
        assert_eq!(before, after, "{path}: nothing more written");
        first.body
    }
}

async fn scalar(db: &Db, sql: &'static str) -> i64 {
    let mut c = db.write_conn().await.unwrap();
    let row: (i64,) = sqlx::query_as(sql).fetch_one(&mut *c).await.unwrap();
    row.0
}

async fn text(db: &Db, sql: &'static str) -> String {
    let mut c = db.write_conn().await.unwrap();
    let row: (String,) = sqlx::query_as(sql).fetch_one(&mut *c).await.unwrap();
    row.0
}

async fn run(db: &Db, sql: &'static str) {
    let mut c = db.write_conn().await.unwrap();
    sqlx::raw_sql(sql).execute(&mut *c).await.unwrap();
}

async fn api() -> Api {
    let dir = temp_dir("pgv02");
    let app = router(AppState::new(&dir));
    let mut api = Api {
        app,
        dir,
        admin: String::new(),
    };
    let created = json!({
        "code": "acme", "company_name": "Công ty ACME", "tax_code": "0101234567", "address": "Hà Nội",
        "books_start_date": "2026-01-01", "foreign_enabled": true,
        "admin_username": "admin", "admin_password": "matkhau-123"
    });
    let a = api
        .send(
            "POST",
            "/api/v1/setup/data-files",
            None,
            created.to_string(),
            &[],
        )
        .await;
    assert_eq!(a.status, StatusCode::OK, "{}", a.body);
    api.admin = api.login("admin", "matkhau-123").await;
    api
}

fn voucher_body(ty: &str, date: &str, debit: &str, credit: &str, amount: i64) -> Value {
    json!({ "voucher_type": ty, "voucher_date": date, "posting_date": date, "memo": "thử",
            "lines": [{ "debit_code": debit, "credit_code": credit, "amount": amount }] })
}

async fn partner(api: &Api, code: &str, kind: &str) -> String {
    let v = api
        .ok(
            "/api/v1/objects",
            json!({ "code": code, "name": format!("Đối tượng {code}"), "kind": kind, "tax_code": "0309876543" }),
        )
        .await;
    v["id"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn data_004_salary_advance_loan_draw_upgrade_and_cit_write_once() {
    let api = api().await;

    let employee = api
        .ok(
            "/api/v1/payroll/employees",
            json!({ "code": "NV1", "name": "Nguyễn An", "group": "admin", "base_salary": 30_000_000,
                    "insurance_salary": 5_310_000, "insured": true, "unemployment": true, "start_date": "2026-01-01" }),
        )
        .await;
    api.twice(
        "/api/v1/payroll/advances",
        json!({ "employee_id": employee["id"], "date": "2026-05-10", "amount": 5_000_000, "account": "111" }),
        "advance-1",
    )
    .await;

    partner(&api, "NH1", "supplier").await;
    let loan = api
        .ok(
            "/api/v1/loan-contracts",
            json!({ "code": "KU1", "name": "Vay vốn", "lender_code": "NH1", "amount": 1_000_000_000_i64,
                    "rate": "8", "start_date": "2026-01-01", "maturity_date": "2026-12-31" }),
        )
        .await;
    api.twice(
        &format!("/api/v1/loan-contracts/{}/vouchers", loan["id"]),
        json!({ "kind": "draw", "date": "2026-01-02", "cash_account": "112", "principal": 100_000_000 }),
        "draw-1",
    )
    .await;

    let asset = api
        .ok(
            "/api/v1/assets",
            json!({ "code": "M1", "name": "Máy M1", "kind": "fixed", "cost_account": "211", "credit_account": "2141",
                    "expense_account": "6424", "cost": 60_000_000, "life_months": 60, "in_service": "2026-03-15" }),
        )
        .await;
    api.twice(
        &format!("/api/v1/assets/{}/upgrade", asset["id"]),
        json!({ "added_cost": 20_000_000, "months": 60, "source_account": "112", "date": "2026-04-10" }),
        "upgrade-1",
    )
    .await;

    api.twice(
        "/api/v1/cit/adjustments",
        json!({ "date": "2026-03-31", "direction": "add", "amount": 1_000_000, "reason": "phạt" }),
        "cit-1",
    )
    .await;
    assert_eq!(api.scalar("SELECT COUNT(*) FROM cit_adjustment").await, 1);
}

#[tokio::test]
async fn data_004_same_key_with_another_body_is_refused() {
    let api = api().await;
    let body = voucher_body("PT", "2026-03-02", "111", "511", 2_000_000);
    let first = api.post("/api/v1/vouchers", &body, Some("k")).await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.body);
    let edited = voucher_body("PT", "2026-03-02", "111", "511", 1_000_000);
    let again = api.post("/api/v1/vouchers", &edited, Some("k")).await;
    assert_eq!(
        (again.status, again.body["code"].as_str()),
        (StatusCode::CONFLICT, Some("idempotency_mismatch")),
        "{}",
        again.body
    );
    assert_eq!(api.vouchers().await, 1);
}

#[tokio::test]
async fn data_004_two_entries_at_once_with_one_key_write_one() {
    let api = std::sync::Arc::new(api().await);
    let body = voucher_body("PT", "2026-03-02", "111", "511", 2_000_000);
    let calls: Vec<_> = (0..20)
        .map(|_| {
            let (api, body) = (api.clone(), body.clone());
            tokio::spawn(async move {
                api.post("/api/v1/vouchers/save-and-post", &body, Some("double"))
                    .await
            })
        })
        .collect();
    let mut ids = std::collections::BTreeSet::new();
    for call in calls {
        let a = call.await.unwrap();
        assert_eq!(a.status, StatusCode::OK, "{}", a.body);
        ids.insert(a.body["voucher"]["id"].to_string());
    }
    assert_eq!((ids.len(), api.vouchers().await), (1, 1));
}

#[tokio::test]
async fn data_004_written_but_answer_lost_is_reported_not_rewritten() {
    let api = api().await;
    let body = voucher_body("PT", "2026-03-02", "111", "511", 2_000_000);
    let first = api.post("/api/v1/vouchers", &body, Some("k")).await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.body);
    run(&api.file().await, "UPDATE request_log SET response = NULL").await;
    let again = api.post("/api/v1/vouchers", &body, Some("k")).await;
    assert_eq!(
        (again.status, again.body["code"].as_str()),
        (StatusCode::CONFLICT, Some("request_already_done")),
        "{}",
        again.body
    );
    assert_eq!(api.vouchers().await, 1);
}

#[tokio::test]
async fn data_004_a_refused_request_can_be_sent_again() {
    let api = api().await;
    let bad = voucher_body("PT", "2026-03-02", "111", "khong-co", 2_000_000);
    let a = api.post("/api/v1/vouchers", &bad, Some("k")).await;
    assert!(a.status.is_client_error(), "{}", a.body);
    let good = voucher_body("PT", "2026-03-02", "111", "511", 2_000_000);
    let a = api.post("/api/v1/vouchers", &good, Some("k")).await;
    assert_eq!(a.status, StatusCode::OK, "nothing was written: {}", a.body);
}

#[test]
fn data_004_the_six_operations_of_the_defect_are_marked() {
    let doc = openapi();
    for path in [
        "/api/v1/payroll/advances",
        "/api/v1/loan-contracts/{id}/vouchers",
        "/api/v1/assets/{id}/upgrade",
        "/api/v1/advances/settlements",
        "/api/v1/stock/slips/issue",
        "/api/v1/stock/slips/transfer",
        "/api/v1/cit/adjustments",
        "/api/v1/trade/offset",
        "/api/v1/trade/adjustments",
    ] {
        let flags = doc["paths"][path]["post"]["x-flags"].to_string();
        assert!(flags.contains("idem"), "{path}: {flags}");
    }
}

#[tokio::test]
async fn trade_023_offset_sent_twice_answers_the_same() {
    let api = api().await;
    let customer = partner(&api, "KH1", "customer").await;
    let supplier = partner(&api, "NCC1", "supplier").await;
    let mut sale = voucher_body("PKT", "2026-03-05", "131", "511", 1_100_000);
    sale["lines"][0]["debit_object"] = json!(customer);
    api.ok("/api/v1/vouchers/save-and-post", sale).await;
    let mut buy = voucher_body("PKT", "2026-03-06", "6428", "331", 1_100_000);
    buy["lines"][0]["credit_object"] = json!(supplier);
    api.ok("/api/v1/vouchers/save-and-post", buy).await;
    api.twice(
        "/api/v1/trade/offset",
        json!({ "date": "2026-03-31", "customer": "KH1", "supplier": "NCC1", "amount": 1_100_000 }),
        "offset-1",
    )
    .await;
}

#[tokio::test]
async fn rep_005_vat_return_is_for_the_whole_company() {
    let api = api().await;
    partner(&api, "KH1", "customer").await;
    api.ok(
        "/api/v1/branches",
        json!({ "code": "CN1", "name": "Chi nhánh 1" }),
    )
    .await;
    api.ok(
        "/api/v1/trade/sales",
        json!({ "date": "2026-03-10", "partner": "KH1", "settlement": "credit",
                "invoice": { "form_no": "1", "series": "C26TBB", "number": "0000201", "date": "2026-03-10" },
                "lines": [{ "description": "Dịch vụ", "amount": 1_000_000, "vat_code": "10" }] }),
    )
    .await;
    let base = "/api/v1/reports/vat/return-01gtgt?from=2026-03-01&to=2026-03-31";
    let all = api.get(base).await;
    assert_eq!(all.status, StatusCode::OK, "{}", all.body);
    let branch = api.get(&format!("{base}&branch=CN1")).await;
    assert_eq!(branch.status, StatusCode::OK, "{}", branch.body);
    assert_eq!(branch.body, all.body);
    assert_eq!(
        branch.headers.get("x-branch-ignored").map(|v| v.as_bytes()),
        Some(&b"1"[..])
    );
    let tb = api
        .get("/api/v1/reports/trial-balance?from=2026-03-01&to=2026-03-31&branch=CN1")
        .await;
    assert_eq!(tb.status, StatusCode::OK, "{}", tb.body);
    assert!(tb.headers.get("x-branch-ignored").is_none());
    assert_eq!(tb.body["totals"]["period_debit"], json!(0));
}

#[tokio::test]
async fn rep_005_every_whole_company_route_ignores_the_branch() {
    let api = api().await;
    partner(&api, "KH1", "customer").await;
    api.ok(
        "/api/v1/branches",
        json!({ "code": "CN1", "name": "Chi nhánh 1" }),
    )
    .await;
    api.ok(
        "/api/v1/trade/sales",
        json!({ "date": "2026-03-10", "partner": "KH1", "settlement": "credit",
                "invoice": { "form_no": "1", "series": "C26TBB", "number": "0000201", "date": "2026-03-10" },
                "lines": [{ "description": "Dịch vụ", "amount": 1_000_000, "vat_code": "10" }] }),
    )
    .await;
    let saved = api
        .ok(
            "/api/v1/tax-returns",
            json!({ "kind": "gtgt01", "from": "2026-03-01", "to": "2026-03-31" }),
        )
        .await;
    let id = saved["id"].to_string();
    let doc = openapi();
    let routes: Vec<String> = doc["paths"]
        .as_object()
        .unwrap()
        .iter()
        .filter(|(_, item)| item["get"]["x-flags"].to_string().contains("whole_company"))
        .map(|(path, _)| path.replace("{id}", &id).replace("{kind}", "gtgt01"))
        .collect();
    assert!(routes.len() >= 14, "{routes:?}");
    for path in &routes {
        let url = format!("{path}?from=2026-03-01&to=2026-03-31&year=2026&month=2026-03&quarter=1");
        let all = api.get(&url).await;
        let branch = api.get(&format!("{url}&branch=CN1")).await;
        assert_eq!(all.status, StatusCode::OK, "{path}: {}", all.body);
        assert_eq!(branch.status, StatusCode::OK, "{path}: {}", branch.body);
        assert_eq!(branch.body, all.body, "{path}");
        assert!(all.headers.get("x-branch-ignored").is_none(), "{path}");
        assert_eq!(
            branch.headers.get("x-branch-ignored").map(|v| v.as_bytes()),
            Some(&b"1"[..]),
            "{path}"
        );
    }
}

#[tokio::test]
async fn sec_012_a_system_error_carries_a_lookup_code() {
    let api = api().await;
    run(&api.file().await, "DROP TABLE cit_adjustment").await;
    let a = api.get("/api/v1/cit/adjustments?year=2026").await;
    assert_eq!(a.status, StatusCode::INTERNAL_SERVER_ERROR, "{}", a.body);
    let code = a.body["details"]["incident"].as_str().unwrap_or_default();
    assert!(!code.is_empty(), "{}", a.body);
    let message = a.body["message_vi"].as_str().unwrap();
    assert!(message.contains(code), "{message}");
    assert!(
        !a.body.to_string().contains("cit_adjustment"),
        "the cause stays on the server: {}",
        a.body
    );
}

#[tokio::test]
async fn api_004_a_busy_data_file_says_try_again() {
    let api = api().await;
    let other = api.file().await;
    let mut hold = other.write_conn().await.unwrap();
    sqlx::raw_sql("BEGIN IMMEDIATE")
        .execute(&mut *hold)
        .await
        .unwrap();
    let a = api
        .post(
            "/api/v1/objects",
            &json!({ "code": "KH1", "name": "Khách", "kind": "customer" }),
            None,
        )
        .await;
    sqlx::raw_sql("ROLLBACK").execute(&mut *hold).await.unwrap();
    assert_eq!(
        (a.status, a.body["code"].as_str()),
        (StatusCode::SERVICE_UNAVAILABLE, Some("database_busy")),
        "{}",
        a.body
    );
}

#[test]
fn api_002_every_post_and_put_documents_its_body() {
    let doc = openapi();
    let mut missing = Vec::new();
    for (path, item) in doc["paths"].as_object().unwrap() {
        for method in ["post", "put"] {
            let op = &item[method];
            if op.is_object() && op["requestBody"].is_null() && op["x-request-body"] != "none" {
                missing.push(format!("{method} {path}"));
            }
        }
    }
    assert!(missing.is_empty(), "{}: {missing:?}", missing.len());
}

#[tokio::test]
async fn sec_009_deep_json_and_oversized_body_are_refused() {
    let api = api().await;
    let deep = format!("{}{}", "[".repeat(100_000), "]".repeat(100_000));
    for path in ["/api/v1/ai/conversations/1/turns", "/api/v1/objects"] {
        let body = format!("{{\"text\":\"a\",\"context\":{deep}}}");
        let a = api.send("POST", path, Some(&api.admin), body, &[]).await;
        assert_eq!(
            (a.status, a.body["code"].as_str()),
            (StatusCode::BAD_REQUEST, Some("json_too_deep")),
            "{path}: {}",
            a.body
        );
    }
    let memo = "[{".repeat(200);
    let mut ok = voucher_body("PT", "2026-03-02", "111", "511", 1_000);
    ok["memo"] = json!(memo);
    assert_eq!(
        api.post("/api/v1/vouchers", &ok, None).await.status,
        StatusCode::OK
    );
    let big = json!({ "code": "KH1", "name": "x".repeat(3 * 1024 * 1024), "kind": "customer" });
    let a = api.post("/api/v1/objects", &big, None).await;
    assert!(a.status.is_client_error(), "{}", a.status);
}

#[tokio::test]
async fn gl_020_closing_a_year_needs_the_period_lock_right() {
    let api = api().await;
    let grants = json!({ "grants": [{ "function": "period_closing", "actions": 255 }] });
    let a = api
        .send(
            "PUT",
            "/api/v1/roles/XEM",
            Some(&api.admin),
            grants.to_string(),
            &[],
        )
        .await;
    assert_eq!(a.status, StatusCode::OK, "{}", a.body);
    api.ok(
        "/api/v1/users",
        json!({ "username": "ketchuyen", "password": "matkhau-456", "role_codes": ["XEM"] }),
    )
    .await;
    let user = api.login("ketchuyen", "matkhau-456").await;
    let me = api
        .send("GET", "/api/v1/auth/me", Some(&user), String::new(), &[])
        .await;
    if me.body["must_change_password"] == json!(true) {
        panic!("test user must not be forced to change the password");
    }
    let years = api.get("/api/v1/years").await;
    let year = years.body[0]["id"].as_str().unwrap();
    let a = api
        .send(
            "POST",
            &format!("/api/v1/years/{year}/close"),
            Some(&user),
            String::new(),
            &[],
        )
        .await;
    assert_eq!(
        (a.status, a.body["code"].as_str()),
        (StatusCode::FORBIDDEN, Some("forbidden")),
        "{}",
        a.body
    );
}

#[tokio::test]
async fn pay_001_routes_that_read_the_ledger_are_marked_and_answer_a_user_without_payroll_right() {
    let doc = openapi();
    let marked: Vec<&String> = doc["paths"]
        .as_object()
        .unwrap()
        .iter()
        .filter(|(_, item)| item["get"]["x-flags"].to_string().contains("reads_ledger"))
        .map(|(path, _)| path)
        .collect();
    for path in [
        "/api/v1/reports/ledger",
        "/api/v1/reports/journal",
        "/api/v1/reports/detail-ledger",
        "/api/v1/reports/trial-balance",
        "/api/v1/reports/cash-book",
        "/api/v1/vouchers",
        "/api/v1/vouchers/{id}",
        "/api/v1/audit",
        "/api/v1/opening",
    ] {
        assert!(marked.iter().any(|p| *p == path), "{path} is not marked");
    }
    let api = api().await;
    api.ok(
        "/api/v1/users",
        json!({ "username": "xem", "password": "matkhau-456", "role_codes": ["XEM"] }),
    )
    .await;
    let user = api.login("xem", "matkhau-456").await;
    for path in marked.iter().filter(|p| !p.contains('{')) {
        let a = api
            .send(
                "GET",
                &format!("{path}?from=2026-01-01&to=2026-12-31&year=2026"),
                Some(&user),
                String::new(),
                &[],
            )
            .await;
        assert!(!a.status.is_server_error(), "{path}: {}", a.body);
    }
}

async fn upgraded(seed: &'static str) -> (Db, PathBuf) {
    let dir = temp_dir("pgv02-upgrade");
    let path = dir.join("old.vab");
    let old = Db::create_file_at_version(&path, 67).await.unwrap();
    run(&old, seed).await;
    old.close().await;
    (reopen(&path).await, path)
}

async fn reopen(path: &Path) -> Db {
    Db::open_file(path).await.unwrap()
}

#[tokio::test]
async fn gl_020_upgrade_takes_the_lock_rights_from_other_roles() {
    let (db, _) = upgraded(
        "INSERT INTO role (id, code, name, is_admin) VALUES (x'01','QTDL','Quản trị',1), (x'02','KTT','Kế toán trưởng',0),
                (x'03','KTTH','Kế toán tổng hợp',0), (x'04','TUTAO','Vai trò tự tạo',0);
         INSERT INTO role_grant (role_id, function, actions) VALUES (x'01','period_lock',3), (x'02','period_lock',3),
                (x'02','period_unlock',3), (x'03','period_lock',3), (x'04','period_unlock',3), (x'03','reports',1);",
    )
    .await;
    assert_eq!(
        text(
            &db,
            "SELECT group_concat(x) FROM (SELECT r.code || ':' || g.function AS x FROM role_grant g JOIN role r ON r.id = g.role_id ORDER BY x)"
        )
        .await,
        "KTT:period_lock,KTT:period_unlock,KTTH:fx_revaluation,KTTH:reports,QTDL:period_lock"
    );
    assert_eq!(
        text(
            &db,
            "SELECT group_concat(subject) FROM (SELECT subject FROM audit_event WHERE kind = 'role_rights_revoked' ORDER BY subject)"
        )
        .await,
        "KTTH,TUTAO"
    );
    assert!(db.verify().await.unwrap().ok(), "audit chain");
}

#[tokio::test]
async fn gl_019_upgrade_no_longer_lets_an_empty_account_pass_silently() {
    let (db, _) =
        upgraded("UPDATE account_pair_rule SET mode = 'allow' WHERE kind = 'account_missing'")
            .await;
    assert_eq!(
        text(
            &db,
            "SELECT mode FROM account_pair_rule WHERE kind = 'account_missing'"
        )
        .await,
        "ask"
    );
    assert_eq!(scalar(&db, "SELECT COUNT(*) FROM voucher_flag").await, 0);
}

#[tokio::test]
async fn gl_011_upgrade_drops_picks_of_voided_entries() {
    let (db, _) = upgraded(
        "PRAGMA foreign_keys = OFF;
         INSERT INTO ledger_entry (id, entry_no, kind, period_id, posting_date, source, source_key, voided, posted_by, posted_at)
         VALUES (x'0a',1,'normal',x'ff','2026-01-05','t','a',0,x'ff','2026-01-05T00:00:00Z'),
                (x'0b',2,'normal',x'ff','2026-01-06','t','b',1,x'ff','2026-01-06T00:00:00Z'),
                (x'0c',3,'normal',x'ff','2026-01-07','t','c',0,x'ff','2026-01-07T00:00:00Z');
         INSERT INTO fx_issue_pick (entry_id, line_no, src_entry_id, src_line_no, original)
         VALUES (x'0b',1,x'0a',1,100), (x'0c',1,x'0b',1,100), (x'0c',1,x'0a',1,100);
         PRAGMA foreign_keys = ON;",
    )
    .await;
    assert_eq!(scalar(&db, "SELECT COUNT(*) FROM fx_issue_pick").await, 1);
}

#[tokio::test]
async fn req_001_upgrade_keeps_the_numbers_typed_into_draft_returns() {
    let (db, _) = upgraded(
        "INSERT INTO tax_return (kind, period_from, period_to, label, status, manual, snapshot, headline_label, headline_amount, note, created_by, created_at, updated_at)
         VALUES ('gtgt01','2026-01-01','2026-01-31','01/2026','draft','{\"21\":5,\"37\":-7}','{}','',0,'','kt','t','t'),
                ('gtgt01','2025-12-01','2025-12-31','12/2025','filed','{\"21\":9}','{}','',0,'','kt','t','t');",
    )
    .await;
    assert_eq!(
        text(
            &db,
            "SELECT group_concat(x) FROM (SELECT code || '=' || value || ' ' || op AS x FROM tax_override ORDER BY code)"
        )
        .await,
        "21=5 set,37=-7 set"
    );
}

#[tokio::test]
async fn web_010_upgrade_adds_versions_and_the_other_columns() {
    let (db, path) = upgraded("SELECT 1").await;
    for table in [
        "advance_settlement",
        "payroll_line",
        "role",
        "company_profile",
        "asset",
        "order_doc",
        "loan_contract",
        "deferred_revenue",
        "cost_alloc",
    ] {
        let mut c = db.write_conn().await.unwrap();
        let (n,): (i64,) =
            sqlx::query_as("SELECT COUNT(*) FROM pragma_table_info(?1) WHERE name = 'version'")
                .bind(table)
                .fetch_one(&mut *c)
                .await
                .unwrap();
        assert_eq!(n, 1, "{table}.version");
    }
    for object in [
        "request_log",
        "user_branch_access",
        "voucher_flag",
        "employee_pit_year",
        "salary_advance_doc",
        "tax_override",
        "voucher_type_date",
    ] {
        let mut c = db.write_conn().await.unwrap();
        let (n,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM sqlite_master WHERE name = ?1")
            .bind(object)
            .fetch_one(&mut *c)
            .await
            .unwrap();
        assert_eq!(n, 1, "{object}");
    }
    assert_eq!(
        scalar(
            &db,
            "SELECT COUNT(*) FROM pragma_table_info('trade_adjust_doc') WHERE name IN ('source_voucher_id','source_line','currency','exchange_rate','original_amount','vat_manual')"
        )
        .await
            + scalar(
                &db,
                "SELECT COUNT(*) FROM pragma_table_info('app_user') WHERE name = 'all_branches' AND dflt_value = '1'"
            )
            .await
            + scalar(
                &db,
                "SELECT COUNT(*) FROM pragma_table_info('employee') WHERE name = 'deduct_elsewhere_from'"
            )
            .await
            + scalar(
                &db,
                "SELECT COUNT(*) FROM pragma_table_info('stock_move') WHERE name = 'inventory_account_was'"
            )
            .await,
        9
    );
    db.close().await;
    let backups = vab_store_sqlite::backup::backups_dir(path.parent().unwrap().parent().unwrap());
    let copies = std::fs::read_dir(&backups)
        .into_iter()
        .flatten()
        .chain(
            std::fs::read_dir(vab_store_sqlite::backup::backups_dir(
                path.parent().unwrap(),
            ))
            .into_iter()
            .flatten(),
        )
        .flatten()
        .filter(|e| {
            e.file_name()
                .to_string_lossy()
                .contains("before-migrate-v67")
        })
        .count();
    assert!(copies > 0);
}
