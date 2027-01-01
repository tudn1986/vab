use crate::handlers_start::{Here, read_server_config};
use crate::{ApiError, ApiJson, ApiResult, AppState, Ctx, OkOut};
use axum::Json;
use axum::body::Body;
use axum::extract::{Path as UrlPath, Query, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};
use time::OffsetDateTime;
use vab_app::{AppError, ErrorKind};
use vab_store_sqlite::backup::{self, FileInfo};
use vab_store_sqlite::{data_path, read_registry};

type Cx = axum::Extension<Ctx>;
type St = State<Arc<AppState>>;

pub const MAX_UPLOAD: usize = 200 * 1024 * 1024;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, utoipa::ToSchema)]
pub struct BackupConfig {
    pub mode: String,
    pub every_hours: u32,
    pub daily_time: String,
    pub tz_offset_min: i32,
    pub copy_dir: String,
}

impl Default for BackupConfig {
    fn default() -> Self {
        BackupConfig {
            mode: "hours".into(),
            every_hours: 4,
            daily_time: "18:00".into(),
            tz_offset_min: 420,
            copy_dir: String::new(),
        }
    }
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct BackupConfigOut {
    pub mode: String,
    pub every_hours: u32,
    pub daily_time: String,
    pub tz_offset_min: i32,
    pub copy_dir: String,
    pub last_file: Option<String>,
    pub last_at: Option<i64>,
    pub error: Option<String>,
    pub copy_separately: Vec<SeparateFile>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct SeparateFile {
    pub name: String,
    pub what: String,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct BackupInfoOut {
    pub vouchers: i64,
    pub last_voucher_date: Option<String>,
    pub current_vouchers: i64,
    pub current_last_voucher_date: Option<String>,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct RestoreInPlaceInput {
    pub file: String,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct UploadRestoreOut {
    pub status: String,
    pub code: String,
    pub name: String,
    pub id: Option<String>,
    pub vouchers: i64,
    pub last_voucher_date: Option<String>,
    pub current_vouchers: Option<i64>,
    pub current_last_voucher_date: Option<String>,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct UploadChoiceInput {
    pub mode: String,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub password: String,
}

fn invalid(m: &str) -> ApiError {
    ApiError(AppError::bad_request("invalid_input", m.to_owned()))
}

fn root(st: &AppState) -> PathBuf {
    st.data_dir
        .parent()
        .map_or_else(|| st.data_dir.clone(), Path::to_path_buf)
}

fn config_path(st: &AppState) -> PathBuf {
    root(st).join("backup-config.json")
}

fn read_configs(st: &AppState) -> HashMap<String, BackupConfig> {
    std::fs::read_to_string(config_path(st))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn config_of(st: &AppState, code: &str) -> BackupConfig {
    read_configs(st).remove(code).unwrap_or_default()
}

fn minutes_of(s: &str) -> Option<i64> {
    let (h, m) = s.split_once(':')?;
    let (h, m): (i64, i64) = (h.parse().ok()?, m.parse().ok()?);
    ((0..24).contains(&h) && (0..60).contains(&m)).then_some(h * 60 + m)
}

fn dir_allowed(st: &AppState, here: bool, code: &str, dir: &Path) -> Result<(), ApiError> {
    if here || config_of(st, code).copy_dir == dir.to_string_lossy() {
        return Ok(());
    }
    let climbs = dir
        .components()
        .any(|c| matches!(c, std::path::Component::ParentDir));
    let config = read_server_config(&root(st));
    let command_line = st.server.get().map_or(&[][..], |s| &s.backup_dirs);
    let listed = config
        .backup_dirs
        .iter()
        .chain(command_line)
        .any(|a| a.is_absolute() && dir.starts_with(a) && stays_inside(dir, a));
    if !climbs && listed {
        return Ok(());
    }
    Err(ApiError(AppError::new(
        ErrorKind::Forbidden,
        "backup_dir_not_allowed",
        "Thư mục này chưa được người quản lý máy chủ cho phép.",
    )))
}

fn stays_inside(dir: &Path, allowed: &Path) -> bool {
    let Ok(allowed) = std::fs::canonicalize(allowed) else {
        return false;
    };
    dir.ancestors()
        .find_map(|p| std::fs::canonicalize(p).ok())
        .is_some_and(|p| p.starts_with(&allowed))
}

fn validate(st: &AppState, here: bool, code: &str, c: &BackupConfig) -> Result<(), ApiError> {
    if !matches!(c.mode.as_str(), "off" | "hours" | "daily") {
        return Err(invalid("Kiểu sao lưu tự động không hợp lệ."));
    }
    if c.mode == "hours" && !(1..=168).contains(&c.every_hours) {
        return Err(invalid("Số giờ giữa hai lần sao lưu phải từ 1 đến 168."));
    }
    if minutes_of(&c.daily_time).is_none() {
        return Err(invalid("Giờ sao lưu phải có dạng HH:MM."));
    }
    if !(-840..=840).contains(&c.tz_offset_min) {
        return Err(invalid("Múi giờ không hợp lệ."));
    }
    if c.copy_dir.is_empty() {
        return Ok(());
    }
    let dir = PathBuf::from(&c.copy_dir);
    if !dir.is_absolute() {
        return Err(invalid(
            "Thư mục thứ hai phải là đường dẫn đầy đủ trên máy chủ.",
        ));
    }
    dir_allowed(st, here, code, &dir)?;
    let fail = |_| invalid("Máy chủ không ghi được vào thư mục thứ hai.");
    std::fs::create_dir_all(&dir).map_err(fail)?;
    let probe = dir.join(".vab-write-test");
    std::fs::write(&probe, b"ok").map_err(fail)?;
    let _ = std::fs::remove_file(probe);
    let real = |p: &Path| std::fs::canonicalize(p).ok();
    let chosen = real(&dir);
    if chosen.is_some() && (chosen == real(&st.backups_dir()) || chosen == real(&st.data_dir)) {
        return Err(invalid(
            "Thư mục thứ hai phải khác thư mục dữ liệu và thư mục sao lưu.",
        ));
    }
    Ok(())
}

pub fn due(
    c: &BackupConfig,
    now: SystemTime,
    last: Option<SystemTime>,
    modified: Option<SystemTime>,
) -> bool {
    if c.mode == "off" {
        return false;
    }
    let Some(modified) = modified else {
        return false;
    };
    if last.is_some_and(|l| modified <= l) {
        return false;
    }
    if c.mode == "hours" {
        let gap = Duration::from_secs(u64::from(c.every_hours.max(1)) * 3600);
        return last.is_none_or(|l| now.duration_since(l).is_ok_and(|d| d >= gap));
    }
    let Some(at) = minutes_of(&c.daily_time) else {
        return false;
    };
    let secs = |t: SystemTime| OffsetDateTime::from(t).unix_timestamp();
    let offset = i64::from(c.tz_offset_min) * 60;
    let local = secs(now) + offset;
    let mut slot = local - local.rem_euclid(86_400) + at * 60;
    if slot > local {
        slot -= 86_400;
    }
    last.is_none_or(|l| secs(l) + offset < slot)
}

impl AppState {
    pub(crate) fn after_backup(&self, code: &str, file: &Path) {
        backup::write_separate_note(&self.backups_dir(), &separate(self));
        let c = config_of(self, code);
        let mut error = None;
        if !c.copy_dir.is_empty() {
            let dir = PathBuf::from(&c.copy_dir);
            match backup::copy_backup(file, &dir) {
                Ok(_) => backup::prune(&dir, code, OffsetDateTime::now_utc().date()),
                Err(e) => error = Some(format!("Không chép được sang thư mục thứ hai: {e}")),
            }
        }
        self.note_backup(code, error);
    }

    fn note_backup(&self, code: &str, error: Option<String>) {
        if let Ok(mut m) = self.backup_errors.lock() {
            match error {
                Some(e) => m.insert(code.to_owned(), e),
                None => m.remove(code),
            };
        }
    }

    pub async fn auto_backup_tick(&self, now: SystemTime) -> Vec<String> {
        sweep(self);
        let mut made = Vec::new();
        for e in read_registry(&self.data_dir) {
            let path = data_path(&self.data_dir, &e.code);
            let dir = self.backups_dir();
            let last = backup::latest_backup(&dir, &e.code).map(|x| x.1);
            if !due(
                &config_of(self, &e.code),
                now,
                last,
                backup::data_modified(&path),
            ) {
                continue;
            }
            match backup::backup_file(&path, &dir, &e.code).await {
                Ok(p) => {
                    tracing::info!("auto backup {}: {}", e.code, p.display());
                    self.after_backup(&e.code, &p);
                    made.push(e.code);
                }
                Err(err) => {
                    tracing::error!("auto backup {} failed: {err}", e.code);
                    self.note_backup(&e.code, Some(format!("Sao lưu tự động lỗi: {err}")));
                }
            }
        }
        made
    }
}

fn separate(st: &AppState) -> Vec<(PathBuf, &'static str)> {
    backup::separate_files(&root(st), &st.secrets_dir)
}

fn config_out(st: &AppState, code: &str) -> BackupConfigOut {
    let c = config_of(st, code);
    let last = backup::latest_backup(&st.backups_dir(), code);
    BackupConfigOut {
        mode: c.mode,
        every_hours: c.every_hours,
        daily_time: c.daily_time,
        tz_offset_min: c.tz_offset_min,
        copy_dir: c.copy_dir,
        last_at: last
            .as_ref()
            .map(|x| OffsetDateTime::from(x.1).unix_timestamp()),
        last_file: last.and_then(|x| x.0.file_name().map(|n| n.to_string_lossy().into_owned())),
        error: st
            .backup_errors
            .lock()
            .ok()
            .and_then(|m| m.get(code).cloned()),
        copy_separately: separate(st)
            .into_iter()
            .map(|(p, what)| SeparateFile {
                name: p
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                what: what.to_owned(),
            })
            .collect(),
    }
}

pub(crate) async fn get_config(axum::Extension(cx): Cx) -> ApiResult<Json<BackupConfigOut>> {
    Ok(Json(config_out(&cx.state, &cx.code)))
}

pub(crate) async fn put_config(
    axum::Extension(cx): Cx,
    Here(here): Here,
    ApiJson(mut c): ApiJson<BackupConfig>,
) -> ApiResult<Json<BackupConfigOut>> {
    c.copy_dir = c.copy_dir.trim().to_owned();
    validate(&cx.state, here, &cx.code, &c)?;
    let mut all = read_configs(&cx.state);
    let detail = format!(
        "{} {}h {} {}",
        c.mode, c.every_hours, c.daily_time, c.copy_dir
    );
    all.insert(cx.code.clone(), c);
    let text = serde_json::to_string_pretty(&all).map_err(AppError::internal)?;
    let path = config_path(&cx.state);
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text)
        .and_then(|()| std::fs::rename(&tmp, &path))
        .map_err(AppError::internal)?;
    cx.db
        .audit_note(
            &cx.session.actor.username,
            "backup_config",
            &cx.code,
            &detail,
        )
        .await?;
    Ok(Json(config_out(&cx.state, &cx.code)))
}

fn backup_path(cx: &Ctx, file: &str) -> Result<PathBuf, ApiError> {
    backup::list_backups(&cx.state.backups_dir(), &cx.code)
        .into_iter()
        .find(|p| p.file_name().is_some_and(|n| n.to_string_lossy() == file))
        .ok_or_else(|| ApiError(AppError::not_found("tệp sao lưu")))
}

pub(crate) async fn download(
    axum::Extension(cx): Cx,
    UrlPath(file): UrlPath<String>,
) -> ApiResult<Response> {
    let path = backup_path(&cx, &file)?;
    let body = tokio::fs::read(&path).await.map_err(AppError::internal)?;
    cx.db
        .audit_note(
            &cx.session.actor.username,
            "backup_download",
            &cx.code,
            &file,
        )
        .await?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/octet-stream".to_owned()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{file}\""),
            ),
        ],
        body,
    )
        .into_response())
}

async fn info_of(st: &AppState, source: &Path) -> Result<FileInfo, AppError> {
    let dir = work_dir(st, &uuid::Uuid::now_v7().to_string())?;
    let copy = dir.join("probe.vab");
    let r = match std::fs::copy(source, &copy) {
        Ok(_) => backup::inspect(&copy).await,
        Err(e) => Err(AppError::internal(e)),
    };
    let _ = std::fs::remove_dir_all(dir);
    r
}

async fn current_info(st: &AppState, code: &str) -> Result<FileInfo, AppError> {
    let dir = work_dir(st, &uuid::Uuid::now_v7().to_string())?;
    let copy = dir.join("current.vab");
    let r = match backup::snapshot(&data_path(&st.data_dir, code), &copy).await {
        Ok(()) => backup::inspect(&copy).await,
        Err(e) => Err(e),
    };
    let _ = std::fs::remove_dir_all(dir);
    r
}

pub(crate) async fn info(
    axum::Extension(cx): Cx,
    UrlPath(file): UrlPath<String>,
) -> ApiResult<Json<BackupInfoOut>> {
    let b = info_of(&cx.state, &backup_path(&cx, &file)?).await?;
    let now = current_info(&cx.state, &cx.code).await?;
    Ok(Json(BackupInfoOut {
        vouchers: b.vouchers,
        last_voucher_date: b.last_voucher_date,
        current_vouchers: now.vouchers,
        current_last_voucher_date: now.last_voucher_date,
    }))
}

fn tmp_root(st: &AppState) -> PathBuf {
    root(st).join("tmp-restore")
}

pub(crate) fn work_dir(st: &AppState, id: &str) -> Result<PathBuf, AppError> {
    let d = tmp_root(st).join(id);
    std::fs::create_dir_all(&d).map_err(AppError::internal)?;
    Ok(d)
}

const MAX_PENDING: usize = 5;

pub(crate) fn room_for_upload(st: &AppState) -> Result<(), AppError> {
    let waiting = std::fs::read_dir(tmp_root(st))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().join("upload.vab").exists())
        .count();
    if waiting < MAX_PENDING {
        return Ok(());
    }
    Err(AppError::conflict(
        "restoring",
        format!(
            "Đang có {waiting} tệp sao lưu chờ chọn cách mở. Chọn xong các tệp đó, hoặc đợi một giờ để VAB tự bỏ, rồi thử lại."
        ),
    ))
}

pub(crate) fn sweep(st: &AppState) {
    for e in std::fs::read_dir(tmp_root(st))
        .into_iter()
        .flatten()
        .flatten()
    {
        let old = e
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| SystemTime::now().duration_since(t).ok())
            .is_some_and(|d| d > Duration::from_secs(3600));
        if old {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

const DRAIN: Duration = Duration::from_secs(30);

async fn swap_in(st: &AppState, ready: &Path, code: &str, name: &str) -> Result<(), AppError> {
    swap_in_within(st, ready, code, name, DRAIN).await
}

async fn swap_in_within(
    st: &AppState,
    ready: &Path,
    code: &str,
    name: &str,
    wait: Duration,
) -> Result<(), AppError> {
    st.set_busy(code, true)?;
    let end = tokio::time::Instant::now() + wait;
    let r = loop {
        if let Some(old) = st.remove(code).await
            && tokio::time::timeout_at(end, old.close()).await.is_err()
        {
            break Err(AppError::busy());
        }
        match backup::install(&st.data_dir, ready, code, name).await {
            Err(e) if e.code == "data_file_in_use" => {
                if tokio::time::Instant::now() >= end {
                    break Err(AppError::busy());
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            r => break r,
        }
    };
    let _ = st.set_busy(code, false);
    r
}

fn registry_name(st: &AppState, code: &str) -> Option<String> {
    read_registry(&st.data_dir)
        .into_iter()
        .find(|e| e.code == code)
        .map(|e| e.name)
}

pub(crate) async fn restore_in_place(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<RestoreInPlaceInput>,
) -> ApiResult<Json<OkOut>> {
    let source = backup_path(&cx, &b.file)?;
    let work = work_dir(&cx.state, &uuid::Uuid::now_v7().to_string())?;
    let r = async {
        let (ready, info) = backup::prepare(&source, &work).await?;
        let name = registry_name(&cx.state, &cx.code).unwrap_or(info.company_name);
        swap_in(&cx.state, &ready, &cx.code, &name).await?;
        cx.state
            .db(&cx.code)
            .await?
            .audit_note(&cx.session.actor.username, "restore", &cx.code, &b.file)
            .await
    }
    .await;
    let _ = std::fs::remove_dir_all(work);
    r?;
    Ok(Json(OkOut { ok: true }))
}

fn stamped_code(stem: &str) -> Option<&str> {
    let b = stem.as_bytes();
    (0..b.len())
        .find(|&i| {
            b[i] == b'-'
                && b.len() >= i + 14
                && b[i + 1..i + 9].iter().all(u8::is_ascii_digit)
                && b[i + 9] == b'-'
                && b[i + 10..i + 14].iter().all(u8::is_ascii_digit)
        })
        .map(|i| &stem[..i])
}

fn code_on_open(st: &AppState, data_code: Option<&str>, file_name: &str) -> String {
    let inside = code_for(data_code, file_name);
    let stem = file_name.strip_suffix(".vab").unwrap_or(file_name);
    match stamped_code(stem) {
        Some(named) if named != inside && registry_name(st, named).is_some() => named.to_owned(),
        _ => inside,
    }
}

pub fn code_for(data_code: Option<&str>, file_name: &str) -> String {
    let from_name = || {
        let stem = file_name.strip_suffix(".vab").unwrap_or(file_name);
        let stem = stem.split(" (").next().unwrap_or(stem);
        stamped_code(stem).unwrap_or(stem).to_owned()
    };
    let raw = data_code.map_or_else(from_name, str::to_owned);
    let code: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .take(36)
        .collect();
    if code.trim_matches('-').is_empty() {
        "du-lieu".into()
    } else {
        code
    }
}

fn taken(st: &AppState, code: &str) -> bool {
    data_path(&st.data_dir, code).exists() || registry_name(st, code).is_some()
}

fn done(code: &str, name: &str, i: &FileInfo) -> Json<UploadRestoreOut> {
    Json(UploadRestoreOut {
        status: "done".into(),
        code: code.to_owned(),
        name: name.to_owned(),
        id: None,
        vouchers: i.vouchers,
        last_voucher_date: i.last_voucher_date.clone(),
        current_vouchers: None,
        current_last_voucher_date: None,
    })
}

#[derive(Deserialize)]
pub struct UploadQuery {
    #[serde(default)]
    name: String,
}

pub(crate) async fn upload(
    State(st): St,
    Query(q): Query<UploadQuery>,
    body: Body,
) -> ApiResult<Json<UploadRestoreOut>> {
    sweep(&st);
    room_for_upload(&st)?;
    let bytes = axum::body::to_bytes(body, MAX_UPLOAD).await.map_err(|_| {
        ApiError(AppError::bad_request(
            "file_too_large",
            "Tệp quá lớn (tối đa 200 MB) hoặc tải lên bị ngắt.",
        ))
    })?;
    let id = uuid::Uuid::now_v7().to_string();
    let work = work_dir(&st, &id)?;
    if let Err(e) = std::fs::write(work.join("upload.vab"), &bytes) {
        let _ = std::fs::remove_dir_all(&work);
        return Err(ApiError(AppError::internal(e)));
    }
    open_prepared(&st, id, work, &q.name).await
}

pub(crate) async fn open_prepared(
    st: &AppState,
    id: String,
    work: PathBuf,
    file_name: &str,
) -> ApiResult<Json<UploadRestoreOut>> {
    let r = async {
        let source = work.join("upload.vab");
        let (ready, info) = backup::prepare(&source, &work).await?;
        let code = code_on_open(st, info.data_code.as_deref(), file_name);
        backup::set_data_code(&ready, &code).await?;
        if !taken(st, &code) {
            swap_in(st, &ready, &code, &info.company_name).await?;
            st.db(&code)
                .await?
                .audit_note("(mở từ tệp)", "restore", &code, file_name)
                .await?;
            return Ok((done(&code, &info.company_name, &info), false));
        }
        let now = current_info(st, &code).await.ok();
        let out = UploadRestoreOut {
            status: "conflict".into(),
            name: registry_name(st, &code).unwrap_or_else(|| info.company_name.clone()),
            id: Some(id.clone()),
            vouchers: info.vouchers,
            last_voucher_date: info.last_voucher_date,
            current_vouchers: now.as_ref().map(|n| n.vouchers),
            current_last_voucher_date: now.and_then(|n| n.last_voucher_date),
            code,
        };
        Ok::<_, AppError>((Json(out), true))
    }
    .await;
    match r {
        Ok((out, keep)) => {
            if !keep {
                let _ = std::fs::remove_dir_all(work);
            }
            Ok(out)
        }
        Err(e) => {
            let _ = std::fs::remove_dir_all(work);
            Err(ApiError(e))
        }
    }
}

pub(crate) async fn choose(
    State(st): St,
    UrlPath(id): UrlPath<String>,
    ApiJson(b): ApiJson<UploadChoiceInput>,
) -> ApiResult<Json<UploadRestoreOut>> {
    let id = uuid::Uuid::parse_str(&id)
        .map_err(|_| ApiError(AppError::not_found("tệp đã tải lên")))?
        .to_string();
    let work = tmp_root(&st).join(&id);
    let ready = work.join("data").join("restore.vab");
    if !ready.exists() {
        return Err(ApiError(AppError::not_found("tệp đã tải lên")));
    }
    let info = backup::inspect(&ready).await?;
    let original = code_for(info.data_code.as_deref(), "");
    let (code, name) = match b.mode.as_str() {
        "keep_both" => {
            let code = (2..1000)
                .map(|n| format!("{original}-{n}"))
                .find(|c| !taken(&st, c))
                .ok_or_else(|| invalid("Không đặt được mã mới."))?;
            let n = code.rsplit('-').next().unwrap_or("2");
            let name = format!("{} (bản {n})", info.company_name);
            (code, name)
        }
        "replace" => {
            let db = st.db(&original).await?;
            let login = db.login(b.username.trim(), &b.password).await?;
            let session = db.authenticate(&login.token).await?;
            if !session.actor.is_data_admin {
                return Err(ApiError(AppError::forbidden()));
            }
            let name = registry_name(&st, &original).unwrap_or_else(|| info.company_name.clone());
            (original, name)
        }
        _ => return Err(invalid("Chọn giữ cả hai hoặc thay dữ liệu đang có.")),
    };
    swap_in(&st, &ready, &code, &name).await?;
    let who = if b.mode == "replace" {
        b.username.trim().to_owned()
    } else {
        "(mở từ tệp)".to_owned()
    };
    st.db(&code)
        .await?
        .audit_note(&who, "restore", &code, &b.mode)
        .await?;
    let _ = std::fs::remove_dir_all(work);
    Ok(done(&code, &name, &info))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_code_comes_from_the_file_then_from_its_name() {
        assert_eq!(code_for(Some("cty-a"), "x.vab"), "cty-a");
        assert_eq!(code_for(None, "cty-a-20261223-1110.vab"), "cty-a");
        assert_eq!(
            code_for(None, "cty-a-20261223-1110-before-restore.vab"),
            "cty-a"
        );
        assert_eq!(code_for(None, "cty (1).vab"), "cty");
        assert_eq!(code_for(None, "../../etc"), "------etc");
        assert_eq!(code_for(None, ".vab"), "du-lieu");
    }

    #[tokio::test]
    async fn replacing_gives_up_when_a_request_never_ends() {
        let dir = std::env::temp_dir()
            .join(format!("vab-swap-wait-{}", uuid::Uuid::now_v7()))
            .join("data");
        let input = serde_json::from_value(serde_json::json!({
            "code": "cty", "company_name": "Cty", "books_start_date": "2026-01-01",
            "admin_username": "admin", "admin_password": "matkhau-123"
        }))
        .unwrap();
        let st = AppState::new(&dir);
        let db = vab_store_sqlite::create_data(&dir, &input).await.unwrap();
        let copy = db.backup_into(&st.backups_dir(), "cty").await.unwrap();
        st.insert("cty", db.clone()).await;
        let work = dir.join("work");
        let (ready, _) = backup::prepare(&copy, &work).await.unwrap();
        let stuck = db.begin().await.unwrap();
        let wait = Duration::from_millis(300);
        let e = swap_in_within(&st, &ready, "cty", "x", wait)
            .await
            .unwrap_err();
        assert_eq!(e.code, "database_busy", "{e}");
        assert!(ready.exists(), "chưa thay gì");
        drop(stuck);
        let again = st.db("cty").await.unwrap();
        assert!(again.verify().await.unwrap().ok());
        drop(again);
        swap_in_within(&st, &ready, "cty", "x", Duration::from_secs(10))
            .await
            .unwrap();
    }

    #[test]
    fn due_only_after_a_change_and_on_time() {
        let t = |s: u64| SystemTime::UNIX_EPOCH + Duration::from_secs(s);
        let day = 86_400 * 20_000;
        let mut c = BackupConfig::default();
        assert!(due(&c, t(day), None, Some(t(day - 10))));
        assert!(!due(&c, t(day), Some(t(day - 100)), Some(t(day - 200))));
        assert!(!due(&c, t(day + 3600), Some(t(day)), Some(t(day + 10))));
        assert!(due(&c, t(day + 4 * 3600), Some(t(day)), Some(t(day + 10))));
        c.mode = "daily".into();
        let slot = day + 11 * 3600;
        assert!(!due(
            &c,
            t(slot - 60),
            Some(t(slot - 3600)),
            Some(t(slot - 120))
        ));
        assert!(due(
            &c,
            t(slot + 60),
            Some(t(slot - 3600)),
            Some(t(slot - 120))
        ));
        assert!(!due(
            &c,
            t(slot + 7200),
            Some(t(slot + 60)),
            Some(t(slot + 600))
        ));
        c.mode = "off".into();
        assert!(!due(&c, t(slot), None, Some(t(1))));
    }
}
