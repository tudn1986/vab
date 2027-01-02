use crate::{AppState, gdt::Gdt, router};
use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const MST: &str = "0101234567";
const PW: &str = "Mat-khau#Cong 1";

struct Portal {
    password: Mutex<String>,
    logins: Mutex<Vec<Value>>,
}

async fn authenticate(
    State(p): State<Arc<Portal>>,
    Json(b): Json<Value>,
) -> (StatusCode, Json<Value>) {
    p.logins.lock().unwrap().push(b.clone());
    if b["cvalue"] != "abcd" || b["ckey"] != "khoa-1" {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "message": "Mã captcha không đúng." })),
        );
    }
    if b["username"] != MST || b["password"] != p.password.lock().unwrap().as_str() {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "message": "Tên đăng nhập hoặc mật khẩu không đúng" })),
        );
    }
    (StatusCode::OK, Json(json!({ "token": "phien-1" })))
}

async fn serve(app: Router) -> String {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    url
}

struct Env {
    root: PathBuf,
    portal: Arc<Portal>,
    vab: String,
    http: reqwest::Client,
}

impl Env {
    async fn call(&self, m: &str, path: &str, token: &str, body: Value) -> (u16, Value) {
        let mut r = self
            .http
            .request(m.parse().unwrap(), format!("{}/api/v1{path}", self.vab))
            .bearer_auth(token);
        if m != "GET" {
            r = r.json(&body);
        }
        let r = r.send().await.unwrap();
        let s = r.status().as_u16();
        (s, r.json().await.unwrap_or(Value::Null))
    }
    async fn login(&self, user: &str) -> String {
        let (s, v) = self
            .call(
                "POST",
                "/auth/login",
                "",
                json!({ "data": "acme", "username": user, "password": "matkhau-123" }),
            )
            .await;
        assert_eq!(s, 200, "{v}");
        let token = v["token"].as_str().unwrap().to_owned();
        if v["must_change_password"] != json!(true) {
            return token;
        }
        let (s, v) = self
            .call(
                "POST",
                "/auth/change-password",
                &token,
                json!({ "old_password": "matkhau-123", "new_password": "matkhau-124" }),
            )
            .await;
        assert_eq!(s, 200, "{v}");
        v["token"].as_str().unwrap().to_owned()
    }
    async fn portal_login(&self, token: &str, body: Value) -> (u16, Value) {
        let (s, v) = self.call("POST", "/gdt/captcha", token, json!({})).await;
        assert_eq!(s, 200, "{v}");
        self.call("POST", "/gdt/login", token, body).await
    }
    fn calls(&self) -> usize {
        self.portal.logins.lock().unwrap().len()
    }
}

async fn env(name: &str) -> (Env, String) {
    let root = std::env::temp_dir().join(format!("vab-gdtlogin-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("data")).unwrap();
    let portal = Arc::new(Portal {
        password: Mutex::new(PW.into()),
        logins: Mutex::default(),
    });
    let origin = serve(
        Router::new()
            .route(
                "/api/captcha",
                get(|| async { Json(json!({ "key": "khoa-1", "content": "<svg xmlns=\"http://www.w3.org/2000/svg\"/>" })) }),
            )
            .route("/api/security-taxpayer/authenticate", post(authenticate))
            .with_state(portal.clone()),
    )
    .await;
    let mut st = Arc::into_inner(AppState::new_with_secrets(
        &root.join("data"),
        &root.join("secrets"),
    ))
    .unwrap();
    st.gdt = Gdt::at(&origin);
    let vab = serve(router(Arc::new(st))).await;
    let e = Env {
        root,
        portal,
        vab,
        http: reqwest::Client::builder().no_proxy().build().unwrap(),
    };
    let (s, v) = e
        .call(
            "POST",
            "/setup/data-files",
            "",
            json!({ "code": "acme", "company_name": "Công ty ACME", "tax_code": MST, "address": "Hà Nội",
                "books_start_date": "2026-01-01", "foreign_enabled": false,
                "admin_username": "admin", "admin_password": "matkhau-123" }),
        )
        .await;
    assert_eq!(s, 200, "{v}");
    let admin = e.login("admin").await;
    (e, admin)
}

fn files_with(dir: &Path, needle: &str, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            files_with(&p, needle, out);
        } else {
            let b = std::fs::read(&p).unwrap();
            if b.windows(needle.len()).any(|w| w == needle.as_bytes()) {
                out.push(p);
            }
        }
    }
}

#[tokio::test]
async fn a_saved_account_logs_in_with_only_the_captcha() {
    let (e, admin) = env("ok").await;
    let (_, v) = e.call("GET", "/gdt/status", &admin, Value::Null).await;
    assert_eq!(
        (v["logged_in"].clone(), v["saved"]["state"].clone()),
        (json!(false), json!("none"))
    );
    let (s, v) = e
        .portal_login(&admin, json!({ "saved": true, "captcha": "abcd" }))
        .await;
    assert_eq!((s, v["code"].as_str()), (409, Some("gdt_saved_none")));
    assert_eq!(e.calls(), 0, "chưa lưu thì không gọi Cổng");

    let (s, v) = e
        .call(
            "PUT",
            "/gdt/account",
            &admin,
            json!({ "username": MST, "password": PW }),
        )
        .await;
    assert_eq!(
        (s, v["state"].as_str(), v["updated_by"].as_str()),
        (200, Some("ready"), Some("admin")),
        "{v}"
    );
    assert!(!v.to_string().contains(PW));

    let (s, v) = e
        .portal_login(&admin, json!({ "saved": true, "captcha": "abcd" }))
        .await;
    assert_eq!(
        (s, v["logged_in"].clone(), v["username"].as_str()),
        (200, json!(true), Some(MST)),
        "{v}"
    );
    let sent = e.portal.logins.lock().unwrap().last().unwrap().clone();
    assert_eq!(
        (sent["username"].as_str(), sent["password"].as_str()),
        (Some(MST), Some(PW))
    );
    for path in [
        "/gdt/status",
        "/gdt/account",
        "/settings/app/gdt_lookup",
        "/audit?limit=200",
    ] {
        let (_, v) = e.call("GET", path, &admin, Value::Null).await;
        assert!(!v.to_string().contains(PW), "{path}");
    }
    let (s, v) = e.call("POST", "/system/backup", &admin, json!({})).await;
    assert_eq!(s, 200, "{v}");
    let mut hit = Vec::new();
    files_with(&e.root, PW, &mut hit);
    assert!(hit.is_empty(), "{hit:?}");
    let raw: Value = serde_json::from_slice(
        &std::fs::read(e.root.join("secrets").join("gdt-login-acme")).unwrap(),
    )
    .unwrap();
    files_with(&e.root, raw["sealed"].as_str().unwrap(), &mut hit);
    assert_eq!(hit, vec![e.root.join("secrets").join("gdt-login-acme")]);

    let (s, _) = e.call("POST", "/gdt/logout", &admin, json!({})).await;
    assert_eq!(s, 200);
    let (s, v) = e.call("DELETE", "/gdt/account", &admin, Value::Null).await;
    assert_eq!((s, v["state"].as_str()), (200, Some("none")));
    let (s, v) = e
        .portal_login(
            &admin,
            json!({ "username": MST, "password": PW, "captcha": "abcd" }),
        )
        .await;
    assert_eq!((s, v["logged_in"].clone()), (200, json!(true)), "{v}");
    let _ = std::fs::remove_dir_all(&e.root);
}

#[tokio::test]
async fn a_stale_password_stops_after_three_refusals_and_a_wrong_captcha_does_not_count() {
    let (e, admin) = env("stale").await;
    e.call(
        "PUT",
        "/gdt/account",
        &admin,
        json!({ "username": MST, "password": PW }),
    )
    .await;
    for _ in 0..4 {
        let (s, v) = e
            .portal_login(&admin, json!({ "saved": true, "captcha": "sai" }))
            .await;
        assert_eq!(
            (s, v["code"].as_str()),
            (409, Some("gdt_captcha_wrong")),
            "{v}"
        );
    }
    *e.portal.password.lock().unwrap() = "da-doi".into();
    for n in 1..=3 {
        let (s, v) = e
            .portal_login(&admin, json!({ "saved": true, "captcha": "abcd" }))
            .await;
        assert_eq!(
            (s, v["code"].as_str()),
            (409, Some("gdt_login_failed")),
            "{v}"
        );
        assert_eq!(
            v["message_vi"]
                .as_str()
                .unwrap()
                .contains("tạm ngừng dùng tài khoản đã lưu sau 3 lần"),
            n == 3,
            "{v}"
        );
        assert!(
            v["message_vi"].as_str().unwrap().contains("không đúng. "),
            "{v}"
        );
        assert!(!v.to_string().contains(PW));
    }
    let before = e.calls();
    let (s, v) = e
        .portal_login(&admin, json!({ "saved": true, "captcha": "abcd" }))
        .await;
    assert_eq!(
        (s, v["code"].as_str()),
        (409, Some("gdt_saved_paused")),
        "{v}"
    );
    assert_eq!(e.calls(), before, "tạm ngừng thì không gọi Cổng nữa");
    let (_, v) = e.call("GET", "/gdt/status", &admin, Value::Null).await;
    assert_eq!(v["saved"]["state"], "paused");
    let (_, v) = e
        .call(
            "PUT",
            "/gdt/account",
            &admin,
            json!({ "username": MST, "password": "da-doi" }),
        )
        .await;
    assert_eq!(v["state"], "ready");
    let (s, v) = e
        .portal_login(&admin, json!({ "saved": true, "captcha": "abcd" }))
        .await;
    assert_eq!(s, 200, "{v}");
    let _ = std::fs::remove_dir_all(&e.root);
}

#[tokio::test]
async fn who_may_save_and_who_may_use_the_saved_account() {
    let (e, admin) = env("rights").await;
    for (u, role) in [("ktt", "KTT"), ("xem", "XEM")] {
        let (s, v) = e
            .call("POST", "/users", &admin, json!({ "username": u, "password": "matkhau-123", "role_codes": [role], "self_posting": false }))
            .await;
        assert_eq!(s, 200, "{v}");
    }
    let (ktt, xem) = (e.login("ktt").await, e.login("xem").await);
    let acc = json!({ "username": MST, "password": PW });
    assert_eq!(
        e.call("PUT", "/gdt/account", &ktt, acc.clone()).await.0,
        403
    );
    let (s, v) = e
        .call(
            "PUT",
            "/gdt/account",
            &admin,
            json!({ "username": "0309999999", "password": "x" }),
        )
        .await;
    assert_eq!((s, v["code"].as_str()), (409, Some("gdt_other_company")));
    assert_eq!(e.call("PUT", "/gdt/account", &admin, acc).await.0, 200);
    let (s, v) = e.call("GET", "/gdt/account", &ktt, Value::Null).await;
    assert_eq!((s, v["username"].as_str()), (200, Some(MST)));
    assert_eq!(
        e.call("DELETE", "/gdt/account", &ktt, Value::Null).await.0,
        403
    );
    assert_eq!(
        e.portal_login(&ktt, json!({ "saved": true, "captcha": "abcd" }))
            .await
            .0,
        200
    );
    assert_eq!(
        e.call(
            "POST",
            "/gdt/login",
            &xem,
            json!({ "saved": true, "captcha": "abcd" })
        )
        .await
        .0,
        403
    );
    let (s, v) = e.call("GET", "/audit?limit=200", &admin, Value::Null).await;
    assert_eq!(s, 200, "{v}");
    let t = v.to_string();
    assert!(
        t.contains("gdt_account_saved") && t.contains("gdt_account_used"),
        "{t}"
    );
    let _ = std::fs::remove_dir_all(&e.root);
}
