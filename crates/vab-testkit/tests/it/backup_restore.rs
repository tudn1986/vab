use crate::common::{ADMIN, Api, PASSWORD};
use axum::http::StatusCode;
use serde_json::{Value, json};
use std::time::{Duration, SystemTime};
use vab_api::{AppState, router};
use vab_testkit::temp_dir;

const OCTET: &str = "application/octet-stream";

fn own(tag: &str) -> (Api, std::sync::Arc<AppState>) {
    let data = temp_dir(tag).join("data");
    std::fs::create_dir_all(&data).unwrap();
    let state = AppState::new(&data);
    let api = Api {
        app: router(state.clone()),
        token: String::new(),
    };
    (api, state)
}

async fn with_data(tag: &str) -> (Api, std::sync::Arc<AppState>) {
    let (mut api, state) = own(tag);
    api.ok(
        "POST",
        "/api/v1/setup/data-files",
        Some(json!({
            "code": "acme", "company_name": "ACME", "tax_code": "0101234567", "address": "Hà Nội",
            "books_start_date": "2026-01-01", "admin_username": ADMIN, "admin_password": PASSWORD
        })),
    )
    .await;
    api.login(ADMIN, PASSWORD).await;
    (api, state)
}

async fn voucher(api: &Api, day: &str) {
    api.ok(
        "POST",
        "/api/v1/vouchers/save-and-post",
        Some(json!({
            "voucher_type": "PT", "voucher_date": day, "posting_date": day, "memo": "thu",
            "lines": [{"debit_code": "111", "credit_code": "511", "amount": 1000}]
        })),
    )
    .await;
}

async fn take_backup(api: &Api) -> (String, Vec<u8>) {
    let v = api.ok("POST", "/api/v1/system/backup", None).await;
    let file = v["file"].as_str().expect("tên tệp").to_owned();
    let (s, bytes, _) = api
        .bytes(
            "GET",
            &format!("/api/v1/system/backups/{file}/download"),
            None,
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    (file, bytes)
}

async fn upload(api: &Api, bytes: Vec<u8>) -> (StatusCode, Value) {
    let (s, out, _) = api
        .raw(
            "POST",
            "/api/v1/setup/restore?name=acme-20261223-1100.vab",
            OCTET,
            bytes,
        )
        .await;
    (s, serde_json::from_slice(&out).unwrap_or(Value::Null))
}

#[tokio::test]
async fn a_backup_opens_on_an_empty_machine() {
    let (old, _) = with_data("bk-src").await;
    voucher(&old, "2026-03-02").await;
    let (_, bytes) = take_backup(&old).await;
    let (mut new, _) = own("bk-dst");
    let (s, v) = upload(&new, bytes).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(
        (v["status"].as_str(), v["code"].as_str()),
        (Some("done"), Some("acme"))
    );
    assert_eq!(v["vouchers"], 1);
    new.login(ADMIN, PASSWORD).await;
}

#[tokio::test]
async fn same_code_asks_then_keeps_both_or_replaces() {
    let (mut api, _) = with_data("bk-conflict").await;
    voucher(&api, "2026-03-02").await;
    let (_, bytes) = take_backup(&api).await;
    voucher(&api, "2026-03-03").await;

    let (_, v) = upload(&api, bytes.clone()).await;
    assert_eq!(v["status"], "conflict", "{v}");
    assert_eq!(v["current_vouchers"], 2);
    let id = v["id"].as_str().unwrap();
    let path = format!("/api/v1/setup/restore/{id}");

    let wrong = json!({"mode": "replace", "username": ADMIN, "password": "sai-mat-khau"});
    let (s, _) = api.json("POST", &path, Some(wrong)).await;
    assert_ne!(s, StatusCode::OK);
    let still = api.ok("GET", "/api/v1/system/backups", None).await;
    assert!(still.is_array(), "sai mật khẩu thì dữ liệu cũ còn nguyên");

    let both = api
        .ok("POST", &path, Some(json!({"mode": "keep_both"})))
        .await;
    assert_eq!(both["code"], "acme-2", "{both}");

    let (_, v) = upload(&api, bytes).await;
    let path = format!("/api/v1/setup/restore/{}", v["id"].as_str().unwrap());
    let done = api
        .ok(
            "POST",
            &path,
            Some(json!({"mode": "replace", "username": ADMIN, "password": PASSWORD})),
        )
        .await;
    assert_eq!(done["code"], "acme", "{done}");
    let (s, _) = api.json("GET", "/api/v1/system/backups", None).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED, "phiên cũ hết hiệu lực");
    api.login(ADMIN, PASSWORD).await;
    let list = api.ok("GET", "/api/v1/system/backups", None).await;
    assert!(
        list.to_string().contains("before-restore"),
        "bản hiện tại được giữ trước khi thay: {list}"
    );
}

#[tokio::test]
async fn going_back_to_an_older_backup_counts_and_logs_out() {
    let (mut api, _) = with_data("bk-back").await;
    voucher(&api, "2026-03-02").await;
    let (file, _) = take_backup(&api).await;
    voucher(&api, "2026-03-03").await;
    let info = api
        .ok("GET", &format!("/api/v1/system/backups/{file}/info"), None)
        .await;
    assert_eq!(
        (&info["vouchers"], &info["current_vouchers"]),
        (&json!(1), &json!(2))
    );
    api.ok(
        "POST",
        "/api/v1/system/restore",
        Some(json!({"file": file})),
    )
    .await;
    let (s, _) = api.json("GET", "/api/v1/system/backups", None).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    api.login(ADMIN, PASSWORD).await;
    let next = api
        .ok("GET", &format!("/api/v1/system/backups/{file}/info"), None)
        .await;
    assert_eq!(next["current_vouchers"], 1, "{next}");
}

#[tokio::test]
async fn bad_files_are_refused() {
    let (api, _) = with_data("bk-bad").await;
    let (_, good) = take_backup(&api).await;
    for bytes in [b"khong phai VAB".to_vec(), good[..good.len() / 2].to_vec()] {
        let (s, v) = upload(&api, bytes).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    }
    let (s, _) = api
        .json(
            "POST",
            "/api/v1/setup/restore/..%2F..",
            Some(json!({"mode": "keep_both"})),
        )
        .await;
    assert_ne!(s, StatusCode::OK);
    let (s, _) = api
        .json(
            "GET",
            "/api/v1/system/backups/..%2Fregistry.json/download",
            None,
        )
        .await;
    assert_ne!(s, StatusCode::OK);
}

#[tokio::test]
async fn schedule_is_saved_and_only_backs_up_changes() {
    let second = temp_dir("bk-copy");
    let (api, state) = with_data("bk-auto").await;
    let cfg = json!({"mode": "hours", "every_hours": 1, "daily_time": "18:00", "tz_offset_min": 420, "copy_dir": second});
    api.ok("PUT", "/api/v1/system/backup-config", Some(cfg))
        .await;
    let (s, _) = api
        .json(
            "PUT",
            "/api/v1/system/backup-config",
            Some(json!({"mode": "daily", "every_hours": 4, "daily_time": "25:00", "tz_offset_min": 420, "copy_dir": ""})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    let count = || std::fs::read_dir(&second).unwrap().count();
    voucher(&api, "2026-03-02").await;
    state.auto_backup_tick(SystemTime::now()).await;
    assert_eq!(count(), 1, "bản tự động được chép sang thư mục thứ hai");
    let later = SystemTime::now() + Duration::from_secs(2 * 3600);
    state.auto_backup_tick(later).await;
    assert_eq!(count(), 1);
    let got = api.ok("GET", "/api/v1/system/backup-config", None).await;
    assert!(got["last_file"].is_string(), "{got}");
    assert!(got["error"].is_null(), "{got}");
}
