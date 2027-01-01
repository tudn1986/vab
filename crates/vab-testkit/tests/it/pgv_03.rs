use crate::common::{ADMIN, Api, PASSWORD};
use axum::http::StatusCode;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};
use time::macros::date;
use vab_api::handlers_start::ClientOrigin;
use vab_api::{AppState, router};
use vab_store_sqlite::{Db, backup, create_data, data_path, read_registry};
use vab_testkit::*;

struct Site {
    base: PathBuf,
    backups: PathBuf,
}

fn site(tag: &str) -> Site {
    let root = temp_dir(tag);
    Site {
        base: root.join("data"),
        backups: root.join("backups"),
    }
}

async fn post(db: &Db, n: usize) {
    let l = db.login("admin", "matkhau-123").await.unwrap();
    let admin = db.authenticate(&l.token).await.unwrap().actor;
    for _ in 0..n {
        let v = voucher(
            "PKT",
            date!(2026 - 03 - 01),
            vec![line("111", "711", 1_000)],
        );
        db.save_and_post(&admin, &v, None).await.unwrap();
    }
}

async fn entries(file: &Path) -> i64 {
    let db = Db::open_file(file).await.unwrap();
    let r = db.verify().await.unwrap();
    db.close().await;
    assert!(r.ok(), "{}: {:?}", file.display(), r.issues);
    r.entries
}

fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

fn vab_files(dir: &Path) -> Vec<PathBuf> {
    names(dir)
        .into_iter()
        .filter(|n| n.ends_with(".vab"))
        .map(|n| dir.join(n))
        .collect()
}

async fn saved(tag: &str, n: usize, more: usize) -> (Site, PathBuf, PathBuf) {
    let s = site(tag);
    let db = create_data(&s.base, &create_input("cty", false))
        .await
        .unwrap();
    post(&db, n).await;
    let made = db.backup_into(&s.backups, "cty").await.unwrap();
    let copy = s.base.parent().unwrap().join("ban-sao.vab");
    std::fs::copy(&made, &copy).unwrap();
    post(&db, more).await;
    db.close().await;
    let file = data_path(&s.base, "cty");
    (s, file, copy)
}

#[tokio::test]
async fn data_001_restore_is_refused_while_the_file_is_open() {
    let (s, file, copy) = saved("p3-open", 1, 2).await;
    let server = Db::open_file(&file).await.unwrap();
    server.login("admin", "matkhau-123").await.unwrap();
    let e = backup::restore(&file, &s.backups, "cty", &copy)
        .await
        .unwrap_err();
    assert_eq!((e.code, e.http_status()), ("data_file_in_use", 409), "{e}");
    assert!(e.message_vi.contains("tắt máy chủ"), "{e}");
    post(&server, 1).await;
    server.close().await;
    assert_eq!(entries(&file).await, 4);
    assert!(
        !names(&s.base).iter().any(|n| n.contains("restoring")),
        "không để lại tệp tạm: {:?}",
        names(&s.base)
    );
}

#[tokio::test]
async fn data_001_work_left_in_the_wal_is_kept_in_the_safety_copy() {
    let (s, file, copy) = saved("p3-wal", 1, 0).await;
    let live = Db::open_file(&file).await.unwrap();
    post(&live, 3).await;
    let crash = s.base.join("may-tat");
    std::fs::create_dir_all(&crash).unwrap();
    for ext in ["", "-wal"] {
        let from = format!("{}{ext}", file.display());
        std::fs::copy(from, crash.join(format!("cty.vab{ext}"))).unwrap();
    }
    live.close().await;
    let file = crash.join("cty.vab");
    let r = backup::restore(&file, &s.backups, "cty", &copy)
        .await
        .unwrap();
    assert!(r.ok() && r.entries == 1, "{r:?}");
    assert_eq!(entries(&file).await, 1);
    let safety: Vec<PathBuf> = vab_files(&s.backups)
        .into_iter()
        .filter(|p| p.to_string_lossy().contains("before-restore"))
        .collect();
    assert_eq!(safety.len(), 1);
    assert_eq!(entries(&safety[0]).await, 4, "đủ cả phần ở -wal");
}

#[tokio::test]
async fn data_001_a_damaged_data_file_can_still_be_replaced() {
    let (s, file, copy) = saved("p3-damaged", 1, 2).await;
    std::fs::write(&file, b"khong con la tep SQLite nua, chi con chu").unwrap();
    let r = backup::restore(&file, &s.backups, "cty", &copy)
        .await
        .unwrap();
    assert!(r.ok() && r.entries == 1);
    let kept = vab_files(&s.backups)
        .into_iter()
        .find(|p| p.to_string_lossy().contains("before-restore"))
        .expect("giữ tệp hỏng");
    assert!(
        std::fs::read(kept)
            .unwrap()
            .starts_with(b"khong con la tep")
    );
}

#[tokio::test]
async fn data_002_restoring_twice_keeps_both_safety_copies() {
    let (s, file, copy) = saved("p3-twice", 1, 5).await;
    for _ in 0..3 {
        backup::restore(&file, &s.backups, "cty", &copy)
            .await
            .unwrap();
    }
    let mut kept = Vec::new();
    for p in vab_files(&s.backups) {
        if p.to_string_lossy().contains("before-restore") {
            kept.push(entries(&p).await);
        }
    }
    kept.sort_unstable();
    assert_eq!(kept, [1, 1, 6], "mỗi lần khôi phục một bản an toàn");
}

#[tokio::test]
async fn data_002_a_snapshot_never_overwrites() {
    let (s, file, _) = saved("p3-snap", 1, 0).await;
    let dest = s.backups.join("co-san.vab");
    for old in [&b""[..], b"tep cua nguoi khac"] {
        std::fs::write(&dest, old).unwrap();
        let e = backup::snapshot(&file, &dest).await.unwrap_err();
        assert_eq!(e.code, "data_exists");
        assert_eq!(std::fs::read(&dest).unwrap(), old, "tệp cũ còn nguyên");
    }
}

#[tokio::test]
async fn data_007_a_half_made_file_does_not_block_the_code() {
    let s = site("p3-half");
    std::fs::create_dir_all(&s.base).unwrap();
    std::fs::write(data_path(&s.base, "rong"), b"").unwrap();
    Db::create_file(&data_path(&s.base, "do"))
        .await
        .unwrap()
        .close()
        .await;
    for code in ["rong", "do"] {
        let db = create_data(&s.base, &create_input(code, false))
            .await
            .unwrap_or_else(|e| panic!("{code}: {e}"));
        db.login("admin", "matkhau-123").await.unwrap();
        db.close().await;
        assert!(
            names(&s.base)
                .iter()
                .any(|n| n.starts_with(&format!("{code}.vab.hong-"))),
            "tệp dở được giữ dưới tên khác: {:?}",
            names(&s.base)
        );
    }
    let e = create_data(&s.base, &create_input("do", false))
        .await
        .map(|_| ())
        .unwrap_err();
    assert_eq!(e.code, "data_exists");
}

#[tokio::test]
async fn data_007_creating_leaves_no_temporary_file() {
    let s = site("p3-tmp");
    let db = create_data(&s.base, &create_input("cty", false))
        .await
        .unwrap();
    db.close().await;
    assert_eq!(names(&s.base), ["cty.vab", "registry.json"]);
    let mut bad = create_input("loi", false);
    bad.functional_currency = "XYZ".into();
    assert!(create_data(&s.base, &bad).await.is_err());
    assert_eq!(names(&s.base), ["cty.vab", "registry.json"]);
}

#[tokio::test]
async fn data_007_a_finished_file_missing_from_the_list_comes_back() {
    let s = site("p3-lost");
    let db = create_data(&s.base, &create_input("cty", false))
        .await
        .unwrap();
    db.close().await;
    let again = temp_dir("p3-lost-2").join("data");
    std::fs::create_dir_all(&again).unwrap();
    std::fs::copy(data_path(&s.base, "cty"), data_path(&again, "cty")).unwrap();
    std::fs::write(again.join("rong.vab"), b"").unwrap();
    std::fs::write(again.join("la.vab"), b"khong phai SQLite, chi la chu thoi").unwrap();
    let reg = read_registry(&again);
    assert_eq!(
        reg.iter()
            .map(|e| (e.code.as_str(), e.name.as_str()))
            .collect::<Vec<_>>(),
        [("cty", "Công ty TNHH Thử Nghiệm")]
    );
}

#[tokio::test]
async fn data_008_a_damaged_list_is_rebuilt_not_overwritten() {
    let s = site("p3-reg");
    for code in ["a", "b"] {
        create_data(&s.base, &create_input(code, false))
            .await
            .unwrap()
            .close()
            .await;
    }
    let file = s.base.join("registry.json");
    let broken = b"[{\"code\":\"a";
    std::fs::write(&file, broken).unwrap();
    create_data(&s.base, &create_input("c", false))
        .await
        .unwrap()
        .close()
        .await;
    let codes: Vec<String> = read_registry(&s.base).into_iter().map(|e| e.code).collect();
    assert_eq!(codes, ["a", "b", "c"]);
    let kept = names(&s.base)
        .into_iter()
        .find(|n| n.starts_with("registry.json.hong-"))
        .expect("giữ tệp hỏng để xem lại");
    assert_eq!(std::fs::read(s.base.join(kept)).unwrap(), broken);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn data_013_one_code_is_created_once() {
    let s = site("p3-race");
    let base = Arc::new(s.base);
    for round in 0..20 {
        let mut set = tokio::task::JoinSet::new();
        for _ in 0..6 {
            let base = base.clone();
            set.spawn(async move {
                create_data(&base, &create_input(&format!("d{round}"), false))
                    .await
                    .map(|_| ())
                    .map_err(|e| e.code)
            });
        }
        let r = set.join_all().await;
        let refused = r.iter().filter(|x| **x == Err("data_exists")).count();
        assert_eq!(
            (r.iter().filter(|x| x.is_ok()).count(), refused),
            (1, 5),
            "lượt {round}: {r:?}"
        );
    }
    let mut set = tokio::task::JoinSet::new();
    for i in 0..8 {
        let base = base.clone();
        set.spawn(async move {
            create_data(&base, &create_input(&format!("k{i}"), false))
                .await
                .map(|_| ())
        });
    }
    assert!(set.join_all().await.iter().all(Result::is_ok));
    assert_eq!(read_registry(&base).len(), 28);
}

#[tokio::test]
async fn data_009_a_failed_backup_leaves_nothing_behind() {
    let (s, file, _) = saved("p3-fail", 3, 0).await;
    let before = names(&s.backups);
    let mut bytes = std::fs::read(&file).unwrap();
    let half = bytes.len() / 2;
    bytes[half..].fill(0xA5);
    std::fs::write(&file, bytes).unwrap();
    assert!(backup::backup_file(&file, &s.backups, "cty").await.is_err());
    assert_eq!(names(&s.backups), before);
    let into = s.backups.join("rieng.vab");
    assert!(backup::snapshot(&file, &into).await.is_err());
    assert!(!into.exists());
}

fn own(tag: &str) -> (Api, Arc<AppState>, PathBuf) {
    let root = temp_dir(tag);
    let data = root.join("data");
    std::fs::create_dir_all(&data).unwrap();
    let state = AppState::new(&data);
    let api = Api {
        app: router(state.clone()),
        token: String::new(),
    };
    (api, state, root)
}

async fn with_data(tag: &str) -> (Api, Arc<AppState>, PathBuf) {
    let (mut api, state, root) = own(tag);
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
    (api, state, root)
}

async fn take(api: &Api) -> String {
    let v = api.ok("POST", "/api/v1/system/backup", None).await;
    v["file"].as_str().expect("tên tệp").to_owned()
}

async fn copy_as(api: &Api, file: &str, code: &str) {
    api.ok(
        "POST",
        "/api/v1/system/backups/restore-copy",
        Some(json!({"file": file, "new_code": code, "new_name": "Bản phục hồi"})),
    )
    .await;
}

async fn upload(api: &Api, name: &str, bytes: Vec<u8>) -> (StatusCode, Value) {
    let (s, out, _) = api
        .raw(
            "POST",
            &format!("/api/v1/setup/restore?name={name}"),
            "application/octet-stream",
            bytes,
        )
        .await;
    (s, serde_json::from_slice(&out).unwrap_or(Value::Null))
}

#[tokio::test]
async fn data_010_the_backup_folder_says_what_it_does_not_hold() {
    let (api, _, root) = with_data("p3-note").await;
    let secrets = root.join("secrets");
    std::fs::create_dir_all(&secrets).unwrap();
    std::fs::write(secrets.join("ai-key-acme"), "KHOA-BI-MAT").unwrap();
    take(&api).await;
    let note = std::fs::read_to_string(root.join("backups").join("CHEP-RIENG.txt")).unwrap();
    for want in ["secrets", "registry.json"] {
        assert!(note.contains(want), "{want}: {note}");
    }
    assert!(!note.contains("KHOA-BI-MAT") && !note.contains("server-config.json"));
    let cfg = api.ok("GET", "/api/v1/system/backup-config", None).await;
    let list: Vec<&str> = cfg["copy_separately"]
        .as_array()
        .expect("danh sách phải chép riêng")
        .iter()
        .filter_map(|x| x["name"].as_str())
        .collect();
    assert_eq!(list, ["secrets", "registry.json"]);
    let all = api.ok("GET", "/api/v1/system/backups", None).await;
    assert_eq!(all.as_array().unwrap().len(), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn data_011_backups_at_the_same_time_all_succeed() {
    let (api, state, root) = with_data("p3-many").await;
    let (api, file) = (Arc::new(api), root.join("data").join("acme.vab"));
    let mut set = tokio::task::JoinSet::new();
    for i in 0..12 {
        let (api, file, dir) = (api.clone(), file.clone(), state.backups_dir());
        set.spawn(async move {
            if i % 2 == 0 {
                take(&api).await
            } else {
                let p = backup::backup_file(&file, &dir, "acme").await.unwrap();
                p.file_name().unwrap().to_string_lossy().into_owned()
            }
        });
    }
    let mut made = set.join_all().await;
    made.sort();
    made.dedup();
    assert_eq!(made.len(), 12, "mỗi lần một tệp riêng: {made:?}");
    assert!(
        !names(&state.backups_dir())
            .iter()
            .any(|n| n.ends_with(".part"))
    );
}

#[tokio::test]
async fn sec_010_a_restored_copy_carries_its_own_code() {
    let (mut api, state, _) = with_data("p3-copy").await;
    let file = take(&api).await;
    copy_as(&api, &file, "acme-b").await;
    let v = api
        .ok(
            "POST",
            "/api/v1/auth/login",
            Some(json!({"data": "acme-b", "username": ADMIN, "password": PASSWORD})),
        )
        .await;
    api.token = v["token"].as_str().unwrap().to_owned();
    let made = take(&api).await;
    let bytes = std::fs::read(state.backups_dir().join(&made)).unwrap();
    for name in [made.as_str(), "tai-ve.vab"] {
        let (s, v) = upload(&api, name, bytes.clone()).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        assert_eq!(
            (&v["status"], &v["code"]),
            (&json!("conflict"), &json!("acme-b")),
            "{name}: {v}"
        );
    }
}

#[tokio::test]
async fn sec_010_data_restored_by_an_older_build_is_recognised() {
    let (api, state, _) = with_data("p3-legacy").await;
    let file = take(&api).await;
    copy_as(&api, &file, "acme-b").await;
    let old = state.backups_dir().join(&file);
    let named = file.replacen("acme-", "acme-b-", 1);
    let (_, v) = upload(&api, &named, std::fs::read(&old).unwrap()).await;
    assert_eq!(
        (&v["status"], &v["code"]),
        (&json!("conflict"), &json!("acme-b")),
        "{v}"
    );
    let done = api
        .ok(
            "POST",
            &format!("/api/v1/setup/restore/{}", v["id"].as_str().unwrap()),
            Some(json!({"mode": "replace", "username": ADMIN, "password": PASSWORD})),
        )
        .await;
    assert_eq!(done["code"], "acme-b", "{done}");
    api.ok("GET", "/api/v1/auth/me", None).await;
}

#[tokio::test]
async fn sec_020_old_sessions_do_not_open_a_restored_copy() {
    let (mut api, _, _) = with_data("p3-session").await;
    let file = take(&api).await;
    copy_as(&api, &file, "acme-b").await;
    let token = api.token.split_once('~').unwrap().1.to_owned();
    api.token = format!("acme-b~{token}");
    let (s, _) = api.json("GET", "/api/v1/auth/me", None).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn sec_020_old_sessions_do_not_survive_a_command_line_restore() {
    let s = site("p3-session-cli");
    let db = create_data(&s.base, &create_input("cty", false))
        .await
        .unwrap();
    let token = db.login("admin", "matkhau-123").await.unwrap().token;
    let copy = db.backup_into(&s.backups, "cty").await.unwrap();
    db.close().await;
    let file = data_path(&s.base, "cty");
    backup::restore(&file, &s.backups, "cty", &copy)
        .await
        .unwrap();
    let db = Db::open_file(&file).await.unwrap();
    assert!(db.authenticate(&token).await.is_err());
    db.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn data_012_replacing_waits_for_the_request_in_progress() {
    let (api, state, root) = with_data("p3-drain").await;
    let file = take(&api).await;
    let db = state.db("acme").await.unwrap();
    let tx = db.begin().await.unwrap();
    let api = Arc::new(api);
    let going = {
        let (api, file) = (api.clone(), file.clone());
        tokio::spawn(async move {
            api.json(
                "POST",
                "/api/v1/system/restore",
                Some(json!({"file": file})),
            )
            .await
        })
    };
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert!(!going.is_finished(), "phải chờ yêu cầu đang ghi");
    assert!(
        !names(&root.join("backups"))
            .iter()
            .any(|n| n.contains("before-restore")),
        "chưa đụng tới tệp đang dùng"
    );
    tx.commit().await.unwrap();
    let (s, v) = going.await.unwrap();
    assert_eq!(s, StatusCode::OK, "{v}");
}

fn config(dir: &Path) -> Value {
    json!({"mode": "hours", "every_hours": 4, "daily_time": "18:00", "tz_offset_min": 420, "copy_dir": dir})
}

#[tokio::test]
async fn sec_001_a_remote_admin_cannot_choose_where_the_server_writes() {
    let (mut api, _, root) = with_data("p3-dir").await;
    let near = api.app.clone();
    let far = near
        .clone()
        .layer(axum::Extension(ClientOrigin { local: false }));
    let (nas, other) = (root.join("nas"), root.join("cho-khac"));
    std::fs::create_dir_all(&nas).unwrap();
    std::fs::write(
        root.join("server-config.json"),
        json!({"lan": true, "backup_dirs": [nas]}).to_string(),
    )
    .unwrap();
    let path = "/api/v1/system/backup-config";

    api.app = far.clone();
    for bad in [&other, &nas.join("..").join("cho-khac")] {
        let (s, v) = api.json("PUT", path, Some(config(bad))).await;
        assert_eq!(
            (s, v["code"].as_str()),
            (StatusCode::FORBIDDEN, Some("backup_dir_not_allowed")),
            "{v}"
        );
    }
    assert!(!other.exists(), "bị từ chối thì không tạo thư mục nào");
    api.ok("PUT", path, Some(config(&nas.join("vab")))).await;
    api.ok("PUT", path, Some(config(Path::new("")))).await;

    api.app = near;
    api.ok("PUT", path, Some(config(&other))).await;
    api.app = far;
    api.ok("PUT", path, Some(config(&other))).await;
}

#[cfg(unix)]
#[tokio::test]
async fn sec_001_a_link_does_not_lead_out_of_an_allowed_folder() {
    let (mut api, _, root) = with_data("p3-link").await;
    let (nas, out) = (root.join("nas"), root.join("ngoai"));
    std::fs::create_dir_all(&nas).unwrap();
    std::fs::create_dir_all(&out).unwrap();
    std::os::unix::fs::symlink(&out, nas.join("loi")).unwrap();
    std::fs::write(
        root.join("server-config.json"),
        json!({"backup_dirs": [nas]}).to_string(),
    )
    .unwrap();
    api.app = api
        .app
        .clone()
        .layer(axum::Extension(ClientOrigin { local: false }));
    let body = config(&nas.join("loi").join("moi"));
    let (s, v) = api
        .json("PUT", "/api/v1/system/backup-config", Some(body))
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN, "{v}");
    assert!(names(&out).is_empty());
}

#[tokio::test]
async fn sec_001_unfinished_uploads_are_limited_and_expire() {
    let (api, state, root) = with_data("p3-pending").await;
    let file = take(&api).await;
    let bytes = std::fs::read(state.backups_dir().join(&file)).unwrap();
    for i in 0..5 {
        let (s, v) = upload(&api, &file, bytes.clone()).await;
        assert_eq!(s, StatusCode::OK, "{i}: {v}");
    }
    let (s, v) = upload(&api, &file, bytes.clone()).await;
    assert_eq!(s, StatusCode::CONFLICT, "{v}");
    assert!(v["message_vi"].as_str().unwrap().contains("5 tệp"), "{v}");
    let tmp = root.join("tmp-restore");
    let old = SystemTime::now() - Duration::from_secs(2 * 3600);
    for n in names(&tmp) {
        let mut options = std::fs::File::options();
        #[cfg(windows)]
        std::os::windows::fs::OpenOptionsExt::custom_flags(options.write(true), 0x0200_0000);
        #[cfg(not(windows))]
        options.read(true);
        options
            .open(tmp.join(n))
            .unwrap()
            .set_modified(old)
            .unwrap();
    }
    state.auto_backup_tick(SystemTime::now()).await;
    assert!(names(&tmp).is_empty());
    let (s, _) = upload(&api, &file, bytes).await;
    assert_eq!(s, StatusCode::OK);
}
