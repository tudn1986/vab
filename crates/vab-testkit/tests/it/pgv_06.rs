use super::common::{ADMIN, Api, PASSWORD};
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;
use tower::ServiceExt;
use vab_store_sqlite::{Db, data_path};

const GIVEN: &str = "matkhau-456";
const OWN: &str = "matkhau-cua-toi-7";
const HOME: &str = "192.168.1.10";
const STRANGER: &str = "192.168.1.66";

struct Site {
    api: Api,
    dir: PathBuf,
    admin: String,
}

struct Reply {
    status: StatusCode,
    body: Value,
}

impl Reply {
    fn code(&self) -> &str {
        self.body["code"].as_str().unwrap_or_default()
    }
}

async fn site(tag: &str) -> Site {
    let (api, dir, _) = Api::setup_dirs(tag).await;
    let admin = api.token.clone();
    Site { api, dir, admin }
}

impl Site {
    async fn send(
        &self,
        ip: Option<&str>,
        token: Option<&str>,
        (method, path): (&str, &str),
        body: Option<Value>,
    ) -> Reply {
        let mut b = Request::builder()
            .method(method)
            .uri(format!("/api/v1{path}"));
        if let Some(t) = token {
            b = b.header("authorization", format!("Bearer {t}"));
        }
        let mut req = match body {
            Some(v) => b
                .header("content-type", "application/json")
                .body(Body::from(v.to_string())),
            None => b.body(Body::empty()),
        }
        .unwrap();
        if let Some(ip) = ip {
            let ip: IpAddr = ip.parse().unwrap();
            req.extensions_mut()
                .insert(ConnectInfo(SocketAddr::new(ip, 50_000)));
        }
        let res = self.api.app.clone().oneshot(req).await.unwrap();
        let status = res.status();
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        Reply {
            status,
            body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        }
    }

    async fn as_user(&self, token: &str, what: (&str, &str), body: Value) -> Reply {
        let body = (!body.is_null()).then_some(body);
        self.send(None, Some(token), what, body).await
    }

    async fn ok(&self, method: &str, path: &str, body: Value) -> Value {
        let r = self.as_user(&self.admin, (method, path), body).await;
        assert_eq!(r.status, StatusCode::OK, "{method} {path}: {}", r.body);
        r.body
    }

    async fn sign_in(&self, ip: Option<&str>, user: &str, pw: &str) -> Reply {
        let body = json!({ "data": "acme", "username": user, "password": pw });
        self.send(ip, None, ("POST", "/auth/login"), Some(body))
            .await
    }

    async fn member(&self, name: &str, roles: &[&str]) -> String {
        self.ok(
            "POST",
            "/users",
            json!({ "username": name, "password": GIVEN, "role_codes": roles, "all_branches": true }),
        )
        .await;
        let r = self.sign_in(None, name, GIVEN).await;
        assert_eq!(r.status, StatusCode::OK, "{}", r.body);
        let token = r.body["token"].as_str().unwrap().to_owned();
        if r.body["must_change_password"] != json!(true) {
            return token;
        }
        let r = self
            .as_user(
                &token,
                ("POST", "/auth/change-password"),
                json!({ "old_password": GIVEN, "new_password": OWN }),
            )
            .await;
        assert_eq!(r.status, StatusCode::OK, "{}", r.body);
        r.body["token"].as_str().unwrap().to_owned()
    }

    async fn users(&self) -> Vec<Value> {
        let list = self.ok("GET", "/users", Value::Null).await;
        list.as_array().unwrap().clone()
    }

    async fn user(&self, name: &str) -> Value {
        let mut all = self.users().await.into_iter();
        all.find(|u| u["username"] == name).unwrap()
    }

    async fn id(&self, name: &str) -> String {
        self.user(name).await["id"].as_str().unwrap().to_owned()
    }

    async fn role(&self, code: &str) -> Value {
        let list = self.ok("GET", "/roles", Value::Null).await;
        let mut all = list.as_array().unwrap().iter();
        all.find(|r| r["code"] == code).unwrap().clone()
    }

    async fn file(&self) -> Db {
        Db::open_file(&data_path(&self.dir, "acme")).await.unwrap()
    }

    async fn sql(&self, sql: &'static str) {
        let db = self.file().await;
        let mut c = db.write_conn().await.unwrap();
        sqlx::raw_sql(sql).execute(&mut *c).await.unwrap();
    }

    async fn scalar(&self, sql: &'static str) -> i64 {
        let db = self.file().await;
        let mut c = db.write_conn().await.unwrap();
        let row: (i64,) = sqlx::query_as(sql).fetch_one(&mut *c).await.unwrap();
        row.0
    }

    async fn events(&self, kind: &str) -> Vec<(String, String, String)> {
        let db = self.file().await;
        let mut c = db.write_conn().await.unwrap();
        sqlx::query_as(
            "SELECT actor, subject, detail FROM audit_event WHERE kind = ?1 ORDER BY seq",
        )
        .bind(kind)
        .fetch_all(&mut *c)
        .await
        .unwrap()
    }

    async fn change(&self, kind: &str) -> Value {
        let all = self.events(kind).await;
        let (_, _, detail) = all.last().unwrap_or_else(|| panic!("no event {kind}"));
        serde_json::from_str(detail).unwrap_or_else(|e| panic!("{kind}: {e}: {detail}"))
    }

    async fn verify(&self) {
        let v = self.ok("GET", "/system/verify", Value::Null).await;
        assert_eq!(v["ok"], json!(true), "{v}");
    }

    async fn set_role(&self, code: &str, grants: Value) {
        self.ok(
            "PUT",
            &format!("/roles/{code}"),
            json!({ "grants": grants }),
        )
        .await;
    }
}

async fn with_manager(tag: &str) -> (Site, String) {
    let s = site(tag).await;
    s.set_role(
        "KTTT",
        json!([{ "function": "users", "actions": 7 }, { "function": "roles", "actions": 5 },
               { "function": "reports", "actions": 17 }]),
    )
    .await;
    let boss = s.member("truongphong", &["KTTT"]).await;
    (s, boss)
}

#[tokio::test]
async fn sec_003_nobody_reaches_rights_above_their_own() {
    let (s, boss) = with_manager("pgv06-up").await;
    s.member("ktt", &["KTT"]).await;
    let (me, ktt) = (s.id("truongphong").await, s.id("ktt").await);

    let own = s
        .as_user(
            &boss,
            ("PUT", &format!("/users/{me}")),
            json!({ "role_codes": ["KTT"], "self_posting": true }),
        )
        .await;
    assert_eq!(
        (own.status, own.code()),
        (StatusCode::FORBIDDEN, "own_role_change"),
        "{}",
        own.body
    );
    let own = s
        .as_user(
            &boss,
            ("PUT", &format!("/users/{me}")),
            json!({ "self_posting": true }),
        )
        .await;
    assert_eq!(own.code(), "own_role_change", "{}", own.body);

    let made = s
        .as_user(
            &boss,
            ("POST", "/users"),
            json!({ "username": "taydo", "password": GIVEN, "role_codes": ["KTT"], "all_branches": true }),
        )
        .await;
    assert_eq!(
        (made.status, made.code()),
        (StatusCode::FORBIDDEN, "grant_exceeds_own"),
        "{}",
        made.body
    );
    let said = made.body["message_vi"].as_str().unwrap();
    assert!(
        said.starts_with("Bạn không cấp được quyền mà mình không có:"),
        "{said}"
    );
    assert!(
        s.users().await.iter().all(|u| u["username"] != "taydo"),
        "nothing is left behind"
    );

    let role = s
        .as_user(
            &boss,
            ("PUT", "/roles/KTTT"),
            json!({ "grants": [{ "function": "users", "actions": 7 }, { "function": "roles", "actions": 5 },
                               { "function": "payroll", "actions": 1 }] }),
        )
        .await;
    assert_eq!(
        (role.status, role.code()),
        (StatusCode::FORBIDDEN, "own_role_change"),
        "{}",
        role.body
    );
    let other = s
        .as_user(
            &boss,
            ("PUT", "/roles/XEM"),
            json!({ "grants": [{ "function": "payroll", "actions": 1 }] }),
        )
        .await;
    assert_eq!(
        (other.status, other.code()),
        (StatusCode::FORBIDDEN, "grant_exceeds_own"),
        "{}",
        other.body
    );
    let said = other.body["message_vi"].as_str().unwrap();
    assert!(said.contains("Tiền lương – Xem"), "{said}");

    let reset = s
        .as_user(
            &boss,
            ("POST", &format!("/users/{ktt}/reset-password")),
            Value::Null,
        )
        .await;
    assert_eq!(
        (reset.status, reset.code()),
        (StatusCode::FORBIDDEN, "grant_exceeds_own"),
        "{}",
        reset.body
    );

    let me = s
        .as_user(&boss, ("GET", "/auth/me"), Value::Null)
        .await
        .body;
    let payroll = me["grants"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["function"] == "payroll")
        .unwrap();
    assert_eq!(payroll["actions"], json!(0), "rights are what they were");
}

#[tokio::test]
async fn sec_003_a_stopped_account_with_higher_rights_is_not_reopened_from_below() {
    let (s, boss) = with_manager("pgv06-reopen").await;
    s.member("ktt", &["KTT"]).await;
    let ktt = format!("/users/{}", s.id("ktt").await);
    s.ok("PUT", &ktt, json!({ "active": false })).await;
    let r = s
        .as_user(&boss, ("PUT", &ktt), json!({ "active": true }))
        .await;
    assert_eq!(
        (r.status, r.code()),
        (StatusCode::FORBIDDEN, "grant_exceeds_own"),
        "{}",
        r.body
    );
    s.member("xem", &["XEM"]).await;
    s.set_role("XEM", json!([{ "function": "reports", "actions": 1 }]))
        .await;
    let xem = format!("/users/{}", s.id("xem").await);
    let r = s
        .as_user(&boss, ("PUT", &xem), json!({ "self_posting": true }))
        .await;
    assert_eq!(r.code(), "grant_exceeds_own", "{}", r.body);
    s.ok("PUT", &ktt, json!({ "active": true })).await;
}

#[tokio::test]
async fn sec_003_rights_at_or_below_ones_own_can_be_given() {
    let (s, boss) = with_manager("pgv06-below").await;
    s.member("ktt", &["KTT"]).await;
    s.set_role("XEM", json!([{ "function": "reports", "actions": 1 }]))
        .await;
    let r = s
        .as_user(
            &boss,
            ("POST", "/users"),
            json!({ "username": "nhanvien", "password": GIVEN, "role_codes": ["XEM"], "all_branches": true }),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    let who = format!("/users/{}", s.id("nhanvien").await);
    let r = s
        .as_user(&boss, ("PUT", &who), json!({ "role_codes": ["KTTT"] }))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    let r = s
        .as_user(
            &boss,
            ("PUT", "/roles/XEM"),
            json!({ "grants": [{ "function": "reports", "actions": 17 }] }),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    let ktt = format!("/users/{}", s.id("ktt").await);
    let r = s
        .as_user(
            &boss,
            ("PUT", &ktt),
            json!({ "display_name": "Lê Thị Kế", "role_codes": ["KTT"], "self_posting": false, "active": true }),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    assert_eq!(s.user("ktt").await["display_name"], "Lê Thị Kế");
}

#[tokio::test]
async fn sec_003_the_data_administrator_stands_outside_the_rule() {
    let (s, _) = with_manager("pgv06-admin").await;
    s.member("ktt", &["KTT"]).await;
    let ktt = s.id("ktt").await;
    let who = format!("/users/{}", s.id("truongphong").await);
    s.ok(
        "PUT",
        &who,
        json!({ "role_codes": ["KTT"], "self_posting": true }),
    )
    .await;
    s.set_role("KTTT", json!([{ "function": "payroll", "actions": 1 }]))
        .await;
    let r = s
        .ok("POST", &format!("/users/{ktt}/reset-password"), Value::Null)
        .await;
    assert!(r["temp_password"].is_string(), "{r}");
}

#[tokio::test]
async fn sec_003_rights_are_read_again_inside_the_write() {
    let (s, boss) = with_manager("pgv06-stale").await;
    let db = s.file().await;
    let raw = boss.split_once('~').unwrap().1;
    let stale = db.authenticate(raw).await.unwrap().actor;
    s.member("nhanvien", &["XEM"]).await;
    let target = s.id("nhanvien").await.parse().unwrap();
    s.set_role("KTTT", json!([{ "function": "reports", "actions": 17 }]))
        .await;
    let e = db
        .users()
        .update_user(&stale, target, Some("Tên mới"), None, None, None)
        .await
        .unwrap_err();
    assert_eq!(e.code, "forbidden");
}

#[tokio::test]
async fn sec_018_wrong_passwords_sent_at_once_are_all_counted() {
    let s = Arc::new(site("pgv06-atomic").await);
    s.member("u1", &["XEM"]).await;
    for round in 1..=5 {
        s.sql("UPDATE app_user SET failed_attempts = 0, locked_until = NULL")
            .await;
        let calls: Vec<_> = (0..4)
            .map(|_| {
                let s = s.clone();
                let ip = format!("10.0.0.{round}");
                tokio::spawn(async move { s.sign_in(Some(&ip), "u1", "sai").await.status })
            })
            .collect();
        for call in calls {
            assert_eq!(call.await.unwrap(), StatusCode::UNAUTHORIZED);
        }
        let n = s
            .scalar("SELECT failed_attempts FROM app_user WHERE username = 'u1'")
            .await;
        assert_eq!(n, 4, "round {round}");
    }
}

#[tokio::test]
async fn sec_015_others_cannot_lock_a_person_out_of_their_own_machine() {
    let s = site("pgv06-lock").await;
    assert_eq!(
        s.sign_in(Some(HOME), ADMIN, PASSWORD).await.status,
        StatusCode::OK
    );
    for _ in 0..5 {
        s.sign_in(Some(STRANGER), ADMIN, "x").await;
    }
    let home = s.sign_in(Some(HOME), ADMIN, PASSWORD).await;
    assert_eq!(home.status, StatusCode::OK, "{}", home.body);
    let guess = s.sign_in(Some(STRANGER), ADMIN, PASSWORD).await;
    assert_eq!(guess.status, StatusCode::UNAUTHORIZED, "{}", guess.body);
}

#[tokio::test]
async fn sec_015_mistyping_on_ones_own_machine_does_not_shut_the_door() {
    let s = site("pgv06-own").await;
    assert_eq!(
        s.sign_in(Some(HOME), ADMIN, PASSWORD).await.status,
        StatusCode::OK
    );
    for _ in 0..5 {
        s.sign_in(Some(HOME), ADMIN, "x").await;
    }
    let r = s.sign_in(Some(HOME), ADMIN, PASSWORD).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
}

#[tokio::test]
async fn sec_015_the_answer_does_not_tell_which_names_exist() {
    let s = site("pgv06-same").await;
    let wrong = s.sign_in(Some(STRANGER), ADMIN, "x").await;
    let nobody = s.sign_in(Some(STRANGER), "khongco", "x").await;
    for _ in 0..5 {
        s.sign_in(Some(STRANGER), ADMIN, "x").await;
    }
    let locked = s.sign_in(Some(STRANGER), ADMIN, "x").await;
    assert_eq!(wrong.status, StatusCode::UNAUTHORIZED);
    assert_eq!(wrong.code(), "invalid_credentials");
    for other in [nobody, locked] {
        assert_eq!(
            (other.status, &other.body),
            (wrong.status, &wrong.body),
            "same status, code and words"
        );
    }
}

#[tokio::test]
async fn sec_015_one_source_has_a_limited_number_of_tries() {
    let s = site("pgv06-rate").await;
    s.member("u1", &["XEM"]).await;
    let r = s.sign_in(Some(HOME), "u1", OWN).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    for _ in 0..10 {
        s.sign_in(Some(HOME), "u1", "x").await;
    }
    let r = s.sign_in(Some(HOME), "u1", OWN).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{}", r.body);
    let who = s.user("u1").await;
    assert!(who["locked_until"].is_string(), "{who}");
    let path = format!("/users/{}", who["id"].as_str().unwrap());
    s.ok("PUT", &path, json!({ "unlock": true })).await;
    assert!(s.user("u1").await["locked_until"].is_null());
    let r = s.sign_in(Some(HOME), "u1", OWN).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    assert_eq!(s.events("user_unlocked").await.len(), 1);
}

#[tokio::test]
async fn sec_016_a_weak_password_is_refused() {
    let s = site("pgv06-weak").await;
    for (name, pw) in [
        ("kt2", "12345678"),
        ("kt2", "matkhau123"),
        ("kt2", "aaaaaaaaaa"),
        ("ketoantruong", "KeToanTruong"),
    ] {
        let r = s
            .as_user(
                &s.admin,
                ("POST", "/users"),
                json!({ "username": name, "password": pw, "role_codes": ["XEM"], "all_branches": true }),
            )
            .await;
        assert_eq!(
            (r.status, r.code()),
            (StatusCode::UNPROCESSABLE_ENTITY, "weak_password"),
            "{pw}: {}",
            r.body
        );
    }
}

#[tokio::test]
async fn sec_016_the_first_sign_in_makes_the_person_choose_another_password() {
    let s = site("pgv06-first").await;
    s.ok(
        "POST",
        "/users",
        json!({ "username": "kt2", "password": GIVEN, "role_codes": ["XEM"], "all_branches": true }),
    )
    .await;
    let r = s.sign_in(None, "kt2", GIVEN).await;
    assert_eq!(r.body["must_change_password"], json!(true), "{}", r.body);
    let token = r.body["token"].as_str().unwrap().to_owned();
    let change = ("POST", "/auth/change-password");
    let same = s
        .as_user(
            &token,
            change,
            json!({ "old_password": GIVEN, "new_password": GIVEN }),
        )
        .await;
    assert_eq!(same.code(), "weak_password", "{}", same.body);
    let new = s
        .as_user(
            &token,
            change,
            json!({ "old_password": GIVEN, "new_password": OWN }),
        )
        .await;
    assert_eq!(new.status, StatusCode::OK, "{}", new.body);
    assert_eq!(new.body["must_change_password"], json!(false));

    let reset = format!("/users/{}/reset-password", s.id("kt2").await);
    let temp = s.ok("POST", &reset, Value::Null).await["temp_password"].clone();
    let r = s.sign_in(None, "kt2", temp.as_str().unwrap()).await;
    let token = r.body["token"].as_str().unwrap().to_owned();
    let r = s
        .as_user(
            &token,
            change,
            json!({ "old_password": temp, "new_password": temp }),
        )
        .await;
    assert_eq!(r.code(), "weak_password", "{}", r.body);
}

#[tokio::test]
async fn sec_016_guessing_the_old_password_is_counted() {
    let s = site("pgv06-old").await;
    let token = s.member("u1", &["XEM"]).await;
    let change = ("POST", "/auth/change-password");
    for i in 1..=5 {
        let r = s
            .as_user(
                &token,
                change,
                json!({ "old_password": "doan-thu", "new_password": "matkhau-moi-99" }),
            )
            .await;
        assert_eq!(r.code(), "invalid_credentials", "try {i}: {}", r.body);
    }
    let r = s
        .as_user(
            &token,
            change,
            json!({ "old_password": OWN, "new_password": "matkhau-moi-99" }),
        )
        .await;
    assert_eq!(
        (r.status, r.code()),
        (StatusCode::UNAUTHORIZED, "account_locked"),
        "{}",
        r.body
    );
}

#[tokio::test]
async fn sec_025_a_session_ends_even_when_it_is_used_all_the_time() {
    let s = site("pgv06-session").await;
    let me = ("GET", "/auth/me");
    let r = s.as_user(&s.admin, me, Value::Null).await;
    assert_eq!(r.status, StatusCode::OK);
    s.sql("UPDATE session SET created_at = '2026-01-01T00:00:00Z'")
        .await;
    let r = s.as_user(&s.admin, me, Value::Null).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{}", r.body);
    assert_eq!(s.scalar("SELECT COUNT(*) FROM session").await, 1);
    s.sign_in(None, ADMIN, PASSWORD).await;
    let old = "SELECT COUNT(*) FROM session WHERE created_at < '2026-02-01'";
    assert_eq!(s.scalar(old).await, 0);
}

#[tokio::test]
async fn sec_007_every_listed_event_says_what_it_was_and_what_it_became() {
    let s = site("pgv06-log").await;
    s.member("u1", &["KTTT"]).await;
    let made = s.change("user_created").await;
    assert_eq!(made["roles"]["after"], json!(["KTTT"]), "{made}");

    s.set_role("XEM", json!([{ "function": "payroll", "actions": 3 }]))
        .await;
    let role = s.change("role_changed").await;
    assert_eq!(role["payroll"]["before"], Value::Null, "{role}");
    assert_eq!(role["payroll"]["after"], json!("Xem; Thêm"), "{role}");
    assert!(role["accounts"]["before"].is_string(), "{role}");
    assert_eq!(role["accounts"]["after"], Value::Null, "{role}");

    let who = format!("/users/{}", s.id("u1").await);
    s.ok(
        "PUT",
        &who,
        json!({ "role_codes": ["XEM", "TQ"], "self_posting": true, "display_name": "Tên mới" }),
    )
    .await;
    assert_eq!(
        s.change("user_roles_changed").await["roles"],
        json!({ "before": ["KTTT"], "after": ["TQ", "XEM"] })
    );
    assert_eq!(
        s.change("self_posting_granted").await["self_posting"],
        json!({ "before": false, "after": true })
    );
    assert_eq!(
        s.change("user_updated").await["display_name"],
        json!({ "before": "u1", "after": "Tên mới" })
    );
    s.ok("PUT", &who, json!({ "active": false })).await;
    assert_eq!(
        s.change("user_deactivated").await["active"],
        json!({ "before": true, "after": false })
    );
    s.ok("PUT", &who, json!({ "active": true })).await;
    assert_eq!(
        s.change("user_reactivated").await["active"],
        json!({ "before": false, "after": true })
    );
    let rows = s.scalar("SELECT COUNT(*) FROM audit_event").await;
    s.ok(
        "PUT",
        &who,
        json!({ "active": true, "role_codes": ["TQ", "XEM"], "self_posting": true, "display_name": "Tên mới" }),
    )
    .await;
    s.set_role("XEM", json!([{ "function": "payroll", "actions": 3 }]))
        .await;
    assert_eq!(s.scalar("SELECT COUNT(*) FROM audit_event").await, rows);
    s.verify().await;
}

#[tokio::test]
async fn sec_007_the_assistant_settings_say_where_data_goes() {
    let s = site("pgv06-ai").await;
    let mut set = json!({ "enabled": true, "provider": "openai", "base_url": "https://ke-toan:bi-mat@mo-hinh.vn/v1?key=abc",
        "model": "m1", "api_key": "khoa-rat-bi-mat", "monthly_token_quota": 1000, "max_drafts_per_turn": 10,
        "mask_pii": true, "ai_role_grants": {} });
    s.ok("PUT", "/ai/settings", set.clone()).await;
    let first = s.change("ai_setting_saved").await;
    assert_eq!(
        first["base_url"]["after"],
        json!("https://mo-hinh.vn/v1"),
        "{first}"
    );
    set["mask_pii"] = json!(false);
    set["api_key"] = json!("");
    s.ok("PUT", "/ai/settings", set).await;
    assert_eq!(
        s.change("ai_setting_saved").await,
        json!({ "mask_pii": { "before": true, "after": false } })
    );
    for (_, _, detail) in s.events("ai_setting_saved").await {
        assert!(
            !detail.contains("bi-mat") && !detail.contains("key="),
            "{detail}"
        );
    }
}

#[tokio::test]
async fn sec_007_wrong_sign_ins_are_logged_together_and_without_the_password() {
    let s = site("pgv06-failed").await;
    s.member("u1", &["XEM"]).await;
    let typed = "mat-khau-go-nham";
    for i in 0..1000 {
        let name = if i % 2 == 0 { "u1" } else { typed };
        s.sign_in(Some(STRANGER), name, typed).await;
    }
    let failed = s.events("login_failed").await;
    assert!(!failed.is_empty() && failed.len() < 50, "{}", failed.len());
    assert!(failed.iter().any(|(_, who, _)| who == "u1"), "{failed:?}");
    assert!(
        failed.iter().any(|(_, _, from)| from.contains(STRANGER)),
        "{failed:?}"
    );
    let all = s
        .scalar("SELECT COUNT(*) FROM audit_event WHERE instr(actor || subject || detail, 'mat-khau-go-nham') > 0")
        .await;
    assert_eq!(all, 0, "the typed password is nowhere");
    assert!(s.scalar("SELECT COUNT(*) FROM audit_event").await < 80);
    s.verify().await;
}

#[tokio::test]
async fn gl_020_only_two_roles_may_hold_the_lock_rights() {
    let s = site("pgv06-lockright").await;
    for function in ["period_lock", "period_unlock"] {
        let grants = json!({ "grants": [{ "function": function, "actions": 3 }] });
        for role in ["KTTT", "KTTH"] {
            let r = s
                .as_user(&s.admin, ("PUT", &format!("/roles/{role}")), grants.clone())
                .await;
            assert_eq!(r.status, StatusCode::FORBIDDEN, "{role}: {}", r.body);
            let said = r.body["message_vi"].as_str().unwrap();
            assert!(said.contains("Kế toán trưởng"), "{said}");
        }
        s.ok("PUT", "/roles/KTT", grants).await;
    }
    s.set_role(
        "KTTT",
        json!([{ "function": "period_lock", "actions": 0 }, { "function": "period_closing", "actions": 7 }]),
    )
    .await;
}

#[tokio::test]
async fn web_010_the_second_person_to_save_a_role_is_told() {
    let s = site("pgv06-version").await;
    let version = s.role("XEM").await["version"].clone();
    assert!(version.is_i64(), "{version}");
    let save = |actions: i64| json!({ "expected_version": version, "grants": [{ "function": "reports", "actions": actions }] });
    s.ok("PUT", "/roles/XEM", save(1)).await;
    let r = s.as_user(&s.admin, ("PUT", "/roles/XEM"), save(17)).await;
    assert_eq!(
        (r.status, r.code()),
        (StatusCode::CONFLICT, "version_conflict"),
        "{}",
        r.body
    );
    assert_eq!(
        r.body["message_vi"],
        "Vai trò này vừa được người khác sửa. Tải bản mới rồi sửa tiếp."
    );
    assert_eq!(r.body["details"]["by"], ADMIN, "{}", r.body);
    assert!(r.body["details"]["at"].is_string(), "{}", r.body);
    assert_eq!(s.role("XEM").await["grants"], json!([["reports", 1]]));
}

#[tokio::test]
async fn web_010_of_two_saves_at_once_exactly_one_is_written() {
    let s = Arc::new(site("pgv06-race").await);
    for round in 0..20 {
        let version = s.role("XEM").await["version"].clone();
        let calls: Vec<_> = [1, 17]
            .into_iter()
            .map(|actions| {
                let body = json!({ "expected_version": version, "grants": [
                    { "function": "reports", "actions": actions },
                    { "function": "accounts", "actions": if round % 2 == 0 { 1 } else { 17 } }] });
                let s = s.clone();
                tokio::spawn(async move {
                    s.as_user(&s.admin, ("PUT", "/roles/XEM"), body)
                        .await
                        .status
                })
            })
            .collect();
        let mut got = Vec::new();
        for call in calls {
            got.push(call.await.unwrap());
        }
        got.sort();
        assert_eq!(got, [StatusCode::OK, StatusCode::CONFLICT], "round {round}");
    }
}

#[tokio::test]
async fn sec_008_a_new_user_is_put_in_branches_when_there_are_several() {
    let s = site("pgv06-branch").await;
    let user = |name: &str| json!({ "username": name, "password": GIVEN, "role_codes": ["XEM"] });
    s.ok("POST", "/users", user("mot")).await;
    assert_eq!(s.user("mot").await["all_branches"], json!(true));

    s.ok(
        "POST",
        "/branches",
        json!({ "code": "CN1", "name": "Chi nhánh 1" }),
    )
    .await;
    let r = s.as_user(&s.admin, ("POST", "/users"), user("hai")).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST, "{}", r.body);
    let said = r.body["message_vi"].as_str().unwrap();
    assert!(said.contains("chi nhánh"), "{said}");

    let mut hai = user("hai");
    hai["branches"] = json!(["CN1"]);
    s.ok("POST", "/users", hai).await;
    let hai = s.user("hai").await;
    assert_eq!(hai["all_branches"], json!(false), "{hai}");
    assert_eq!(hai["branches"], json!(["CN1"]), "{hai}");
    assert_eq!(
        s.change("user_created").await["branches"]["after"],
        json!(["CN1"])
    );

    let mut ba = user("ba");
    ba["all_branches"] = json!(true);
    s.ok("POST", "/users", ba).await;
    assert_eq!(s.user("ba").await["all_branches"], json!(true));

    let mut sai = user("bon");
    sai["branches"] = json!(["CN9"]);
    let r = s.as_user(&s.admin, ("POST", "/users"), sai).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST, "{}", r.body);
}

#[tokio::test]
async fn sec_008_a_person_of_one_branch_does_not_open_the_others() {
    let (s, boss) = with_manager("pgv06-branch-own").await;
    for code in ["CN1", "CN2"] {
        s.ok("POST", "/branches", json!({ "code": code, "name": code }))
            .await;
    }
    s.sql(
        "UPDATE app_user SET all_branches = 0 WHERE username = 'truongphong';
         INSERT INTO user_branch_access (user_id, branch_id)
         SELECT u.id, b.id FROM app_user u, branch b WHERE u.username = 'truongphong' AND b.code = 'CN1';",
    )
    .await;
    s.set_role("XEM", json!([{ "function": "reports", "actions": 1 }]))
        .await;
    let user = |name: &str, branches: Value| json!({ "username": name, "password": GIVEN, "role_codes": ["XEM"], "branches": branches });
    let r = s
        .as_user(&boss, ("POST", "/users"), user("a", json!(["CN2"])))
        .await;
    assert_eq!(r.code(), "grant_exceeds_own", "{}", r.body);
    let r = s
        .as_user(&boss, ("POST", "/users"), user("a", json!(["CN1"])))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
}

#[tokio::test]
async fn pay_004_the_personal_tax_code_of_staff_is_for_those_who_handle_staff() {
    let s = site("pgv06-tax").await;
    for (code, kind, tax) in [
        ("NV1", "employee", "8000000001"),
        ("KH1", "customer", "0309876543"),
    ] {
        s.ok(
            "POST",
            "/objects",
            json!({ "code": code, "name": code, "kind": kind, "tax_code": tax }),
        )
        .await;
    }
    s.set_role("KTTT", json!([{ "function": "objects", "actions": 7 }]))
        .await;
    let clerk = s.member("nhaplieu", &["KTTT"]).await;
    s.set_role(
        "TQ",
        json!([{ "function": "objects", "actions": 1 }, { "function": "employees", "actions": 1 }]),
    )
    .await;
    let hr = s.member("nhansu", &["TQ"]).await;
    let find = |list: &Value, code: &str| {
        let mut all = list.as_array().unwrap().iter();
        all.find(|o| o["code"] == code).unwrap().clone()
    };
    let objects = ("GET", "/objects");
    let seen = s.as_user(&clerk, objects, Value::Null).await.body;
    let nv = find(&seen, "NV1");
    assert_eq!(nv["tax_code"], "", "{nv}");
    assert_eq!(find(&seen, "KH1")["tax_code"], "0309876543");
    let seen = s.as_user(&hr, objects, Value::Null).await.body;
    assert_eq!(find(&seen, "NV1")["tax_code"], "8000000001");

    let path = format!("/objects/{}", nv["id"].as_str().unwrap());
    let r = s
        .as_user(
            &clerk,
            ("PUT", &path),
            json!({ "name": "Nguyễn An", "kind": "employee", "tax_code": "",
                    "expected": { "name": "NV1", "tax_code": "", "address": "" } }),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    assert_eq!(r.body["tax_code"], "", "{}", r.body);
    let list = s.ok("GET", "/objects", Value::Null).await;
    let nv = find(&list, "NV1");
    assert_eq!(
        (&nv["name"], &nv["tax_code"]),
        (&json!("Nguyễn An"), &json!("8000000001"))
    );
}
