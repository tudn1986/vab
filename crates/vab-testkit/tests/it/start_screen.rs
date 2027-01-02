use crate::common::{ADMIN, Api, PASSWORD};
use axum::http::StatusCode;
use serde_json::json;
use vab_api::handlers_start::ClientOrigin;
use vab_api::{AppState, router};
use vab_testkit::temp_dir;

fn own(tag: &str, from_lan: bool) -> (Api, std::sync::Arc<AppState>) {
    let data = temp_dir(tag).join("data");
    std::fs::create_dir_all(&data).unwrap();
    let state = AppState::new(&data);
    let mut app = router(state.clone());
    if from_lan {
        app = app.layer(axum::Extension(ClientOrigin { local: false }));
    }
    (
        Api {
            app,
            token: String::new(),
        },
        state,
    )
}

async fn create(api: &Api, code: &str) {
    api.ok(
        "POST",
        "/api/v1/setup/data-files",
        Some(json!({
            "code": code, "company_name": format!("Công ty {code}"), "tax_code": "0101234567",
            "books_start_date": "2026-01-01", "admin_username": ADMIN, "admin_password": PASSWORD
        })),
    )
    .await;
}

#[tokio::test]
async fn data_list_shows_size_and_last_backup() {
    let (mut api, _) = own("start-list", false);
    create(&api, "acme").await;
    let v = api.ok("GET", "/api/v1/data-files", None).await;
    assert!(v[0]["size_bytes"].as_u64().unwrap() > 0, "{v}");
    assert!(v[0]["modified_at"].as_i64().is_some(), "{v}");
    assert!(v[0]["last_backup_at"].is_null(), "{v}");
    api.login(ADMIN, PASSWORD).await;
    api.ok("POST", "/api/v1/system/backup", None).await;
    let v = api.ok("GET", "/api/v1/data-files", None).await;
    assert!(v[0]["last_backup_at"].as_i64().is_some(), "{v}");
}

#[tokio::test]
async fn a_server_backup_reopens_as_a_copy_or_new_data() {
    let (mut api, state) = own("start-backups", false);
    create(&api, "acme").await;
    api.login(ADMIN, PASSWORD).await;
    let file = api.ok("POST", "/api/v1/system/backup", None).await["file"]
        .as_str()
        .unwrap()
        .to_owned();
    let list = api.ok("GET", "/api/v1/setup/backups", None).await;
    let row = list
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["file"] == file.as_str())
        .expect("bản vừa sao lưu có trong danh sách");
    assert_eq!(row["code"], "acme");
    assert_eq!(row["name"], "Công ty acme");

    let v = api
        .ok("POST", &format!("/api/v1/setup/backups/{file}/open"), None)
        .await;
    assert_eq!(v["status"], "conflict", "{v}");
    let id = v["id"].as_str().unwrap();
    let v = api
        .ok(
            "POST",
            &format!("/api/v1/setup/restore/{id}"),
            Some(json!({"mode": "keep_both"})),
        )
        .await;
    assert_eq!(v["code"], "acme-2", "{v}");

    let lost = state.backups_dir().join("cty-cu-20261201-0800.vab");
    std::fs::copy(state.backups_dir().join(&file), &lost).unwrap();
    let v = api
        .ok(
            "POST",
            "/api/v1/setup/backups/cty-cu-20261201-0800.vab/open",
            None,
        )
        .await;
    assert_eq!(v["status"], "conflict", "mã ghi trong tệp vẫn là acme: {v}");

    for bad in ["..%2Fdata%2Facme.vab", "khong-co.vab", "x.txt"] {
        let (s, _) = api
            .call("POST", &format!("/api/v1/setup/backups/{bad}/open"), None)
            .await;
        assert_eq!(s, StatusCode::NOT_FOUND, "{bad}");
    }
}

#[tokio::test]
async fn lan_choice_is_saved_for_the_next_start() {
    let (api, state) = own("start-lan", false);
    let v = api.ok("GET", "/api/v1/start/info", None).await;
    assert_eq!(
        (
            v["on_server"].as_bool(),
            v["lan"].as_bool(),
            v["can_setup"].as_bool()
        ),
        (Some(true), Some(false), Some(true)),
        "{v}"
    );
    let v = api
        .ok(
            "PUT",
            "/api/v1/start/lan",
            Some(json!({"enabled": true, "port": 9100})),
        )
        .await;
    assert_eq!(
        (
            v["saved_lan"].as_bool(),
            v["saved_port"].as_u64(),
            v["restart_needed"].as_bool()
        ),
        (Some(true), Some(9100), Some(true)),
        "{v}"
    );
    let root = state.data_dir.parent().unwrap();
    let cfg = vab_api::handlers_start::read_server_config(root);
    assert!(cfg.lan);
    assert_eq!(cfg.port, Some(9100));
    assert!(cfg.https_on());
    assert_eq!(v["saved_https"], true);
    let v = api
        .ok(
            "PUT",
            "/api/v1/start/lan",
            Some(json!({"enabled": true, "port": 9100, "https": false})),
        )
        .await;
    assert_eq!(v["saved_https"], false, "{v}");
    let v = api
        .ok("PUT", "/api/v1/start/icon", Some(json!({"icon": 4})))
        .await;
    assert_eq!(v["icon"], 4, "{v}");
    let cfg = vab_api::handlers_start::read_server_config(root);
    assert_eq!((cfg.lan, cfg.https, cfg.icon), (true, Some(false), Some(4)));
    let (s, _) = api
        .call("PUT", "/api/v1/start/icon", Some(json!({"icon": 7})))
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, _) = api
        .call(
            "PUT",
            "/api/v1/start/lan",
            Some(json!({"enabled": true, "port": 80})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    let v = api
        .ok(
            "PUT",
            "/api/v1/start/servers",
            Some(json!({"servers": [
                {"url": "192.168.1.10", "name": "Máy kế toán trưởng"},
                {"url": "https://192.168.1.10:2945/"}
            ]})),
        )
        .await;
    assert_eq!(
        v.as_array().unwrap().len(),
        1,
        "trùng địa chỉ thì giữ một: {v}"
    );
    assert_eq!(v[0]["url"], "https://192.168.1.10:2945/");
    let v = api.ok("GET", "/api/v1/start/servers", None).await;
    assert_eq!(v[0]["name"], "Máy kế toán trưởng");

    let (s, v) = api
        .call(
            "POST",
            "/api/v1/start/probe",
            Some(json!({"address": "127.0.0.1:1"})),
        )
        .await;
    assert_eq!(
        (s, v["code"].as_str()),
        (StatusCode::BAD_REQUEST, Some("server_unreachable")),
        "{v}"
    );
}

#[tokio::test]
async fn other_machines_in_the_lan_cannot_touch_the_server() {
    let (lan, _) = own("start-remote", true);
    let v = lan.ok("GET", "/api/v1/start/info", None).await;
    assert_eq!(v["on_server"], false);
    assert_eq!(v["lan_urls"], json!([]));
    for (m, p, b) in [
        ("PUT", "/api/v1/start/lan", Some(json!({"enabled": false}))),
        (
            "POST",
            "/api/v1/start/probe",
            Some(json!({"address": "10.0.0.1"})),
        ),
        ("PUT", "/api/v1/start/servers", Some(json!({"servers": []}))),
        ("PUT", "/api/v1/start/icon", Some(json!({"icon": 2}))),
        ("GET", "/api/v1/setup/backups", None),
        (
            "POST",
            "/api/v1/setup/backups/a-20261201-0800.vab/open",
            None,
        ),
    ] {
        let (s, v) = lan.call(m, p, b).await;
        assert_eq!(
            (s, v["code"].as_str()),
            (StatusCode::FORBIDDEN, Some("server_only")),
            "{m} {p}: {v}"
        );
    }
    assert_eq!(
        lan.ok("GET", "/api/v1/start/servers", None).await,
        json!([])
    );
}

#[tokio::test]
async fn a_planned_stop_is_announced_and_can_be_cancelled() {
    let (mut api, _) = own("start-stop-plan", false);
    create(&api, "acme").await;
    api.login(ADMIN, PASSWORD).await;
    let first = api.token.clone();
    api.login(ADMIN, PASSWORD).await;

    let v = api.ok("GET", "/api/v1/system/shutdown/plan", None).await;
    assert!(v["stop_in_seconds"].is_null(), "{v}");
    assert_ne!(api.token, first);
    assert_eq!(v["users"].as_array().unwrap().len(), 1, "{v}");
    assert_eq!(v["users"][0]["data"], "Công ty acme", "{v}");

    let (s, _) = api
        .call(
            "POST",
            "/api/v1/system/shutdown/schedule",
            Some(json!({"minutes": 0})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    api.ok(
        "POST",
        "/api/v1/system/shutdown/schedule",
        Some(json!({"minutes": 5})),
    )
    .await;
    let v = api.ok("GET", "/api/v1/health", None).await;
    let left = v["stop_in_seconds"].as_u64().unwrap();
    assert!((290..=300).contains(&left), "{v}");

    api.ok("DELETE", "/api/v1/system/shutdown/schedule", None)
        .await;
    let v = api.ok("GET", "/api/v1/health", None).await;
    assert!(v["stop_in_seconds"].is_null(), "{v}");
}
