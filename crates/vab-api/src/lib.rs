#![forbid(unsafe_code)]

mod ai_host;
mod ai_model;
mod ai_secret;
pub mod desktop;
mod endpoints;
pub mod gate;
mod gdt;
mod gdt_account;
#[cfg(test)]
mod gdt_login_tests;
mod gdt_rules;
mod handlers_ai;
mod handlers_ai_skills;
mod handlers_appsettings;
mod handlers_assembly;
mod handlers_assets;
pub mod handlers_backup;
mod handlers_bank;
mod handlers_bankacct;
mod handlers_books;
mod handlers_branch;
mod handlers_cash;
mod handlers_cash_forecast;
mod handlers_cashcount;
mod handlers_cashitem;
mod handlers_catalog_ext;
mod handlers_cit;
mod handlers_contracts;
mod handlers_core;
mod handlers_costing;
mod handlers_custody;
mod handlers_deferred;
mod handlers_dimensions;
mod handlers_dimextra;
mod handlers_drill;
mod handlers_export;
mod handlers_ext101h;
mod handlers_fx_issue;
mod handlers_fx_reval;
mod handlers_gdt;
mod handlers_gdt_account;
mod handlers_gdt_ds;
mod handlers_general;
mod handlers_import;
mod handlers_jobcost;
mod handlers_listing;
mod handlers_loans;
mod handlers_orders;
mod handlers_pairs;
mod handlers_partners;
mod handlers_payroll;
mod handlers_policy;
mod handlers_prodcost;
mod handlers_production;
mod handlers_recurring;
mod handlers_review;
pub mod handlers_start;
mod handlers_stock;
mod handlers_stock_doc;
mod handlers_taxreturn;
mod handlers_taxxml;
mod handlers_trade;
mod handlers_tvan;
mod handlers_vat;
pub mod schemas;
mod schemas_fx_reval;
mod tvan;
mod tvan_captcha;
#[cfg(test)]
mod tvan_captcha_tests;
mod tvan_direct;
#[cfg(test)]
mod tvan_direct_tests;
mod tvan_known;
mod tvan_page;
#[cfg(test)]
mod tvan_tests;

use axum::body::{Body, Bytes};
use axum::extract::{FromRequest, MatchedPath, Request, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::{Json, Router};
use gate::{Endpoint, Flag, Gate};
use serde::de::DeserializeOwned;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{Notify, RwLock};
use tower_http::compression::CompressionLayer;
use tower_http::timeout::TimeoutLayer;
use tower_http::trace::TraceLayer;
use vab_app::AppError;
use vab_store_sqlite::request_log::{self, RequestKey};
use vab_store_sqlite::{Db, Session, data_path};

pub struct AppState {
    pub data_dir: PathBuf,
    pub secrets_dir: PathBuf,
    dbs: RwLock<HashMap<String, Db>>,
    pub shutdown: Notify,
    planned_stop: std::sync::Mutex<PlannedStop>,
    pub(crate) gdt: gdt::Gdt,
    pub(crate) gdt_account: std::sync::Mutex<()>,
    pub(crate) tvan: tvan::Tvan,
    busy: std::sync::Mutex<std::collections::HashSet<String>>,
    pub(crate) backup_errors: std::sync::Mutex<HashMap<String, String>>,
    pub server: std::sync::OnceLock<handlers_start::ServerSetup>,
    in_flight: std::sync::Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
}

impl AppState {
    pub fn new(data_dir: &Path) -> Arc<AppState> {
        Self::new_with_secrets(data_dir, &ai_secret::secrets_dir(data_dir))
    }

    pub fn new_with_secrets(data_dir: &Path, secrets_dir: &Path) -> Arc<AppState> {
        Arc::new(AppState {
            data_dir: data_dir.to_owned(),
            secrets_dir: secrets_dir.to_owned(),
            dbs: RwLock::new(HashMap::new()),
            shutdown: Notify::new(),
            planned_stop: Default::default(),
            gdt: gdt::Gdt::default(),
            gdt_account: Default::default(),
            tvan: Default::default(),
            busy: Default::default(),
            backup_errors: Default::default(),
            server: std::sync::OnceLock::new(),
            in_flight: Default::default(),
        })
    }

    pub fn backups_dir(&self) -> PathBuf {
        vab_store_sqlite::backup::backups_dir(&self.data_dir)
    }

    pub async fn db(&self, code: &str) -> Result<Db, AppError> {
        if let Some(d) = self.dbs.read().await.get(code) {
            return Ok(d.clone());
        }
        if code.is_empty()
            || !code
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err(AppError::not_found("dữ liệu"));
        }
        if self.busy.lock().is_ok_and(|b| b.contains(code)) {
            return Err(restoring());
        }
        let path = data_path(&self.data_dir, code);
        let d = Db::open_file(&path).await.map_err(|e| {
            if e.code == "not_found" {
                AppError::not_found("dữ liệu")
            } else {
                e
            }
        })?;
        let _ = d.ai_turns_abandon().await;
        let _ = d.request_log_prune().await;
        self.dbs.write().await.insert(code.to_owned(), d.clone());
        Ok(d)
    }

    pub async fn insert(&self, code: &str, db: Db) {
        self.dbs.write().await.insert(code.to_owned(), db);
    }

    pub(crate) fn set_busy(&self, code: &str, on: bool) -> Result<(), AppError> {
        let mut b = self
            .busy
            .lock()
            .map_err(|_| AppError::internal("khóa phục hồi"))?;
        if on {
            if !b.insert(code.to_owned()) {
                return Err(restoring());
            }
        } else {
            b.remove(code);
        }
        Ok(())
    }

    pub async fn remove(&self, code: &str) -> Option<Db> {
        self.dbs.write().await.remove(code)
    }

    pub(crate) async fn open_dbs(&self) -> Vec<(String, Db)> {
        self.dbs
            .read()
            .await
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    }

    pub fn schedule_stop(self: &Arc<Self>, delay: Duration) {
        let Ok(mut p) = self.planned_stop.lock() else {
            return;
        };
        p.number += 1;
        p.at = Some(tokio::time::Instant::now() + delay);
        let (number, state) = (p.number, self.clone());
        drop(p);
        tokio::spawn(async move {
            tokio::time::sleep(delay).await;
            let due = state
                .planned_stop
                .lock()
                .is_ok_and(|p| p.number == number && p.at.is_some());
            if !due {
                return;
            }
            for (code, r) in state.backup_all().await {
                if let Err(e) = r {
                    tracing::error!("backup {code} failed: {e}");
                }
            }
            state.shutdown.notify_one();
        });
    }

    pub fn cancel_stop(&self) {
        if let Ok(mut p) = self.planned_stop.lock() {
            p.number += 1;
            p.at = None;
        }
    }

    pub fn stop_in_seconds(&self) -> Option<u64> {
        let at = self.planned_stop.lock().ok()?.at?;
        Some(
            at.saturating_duration_since(tokio::time::Instant::now())
                .as_secs(),
        )
    }

    pub async fn backup_all(&self) -> Vec<(String, Result<PathBuf, AppError>)> {
        let open: Vec<(String, Db)> = self
            .dbs
            .read()
            .await
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        let mut out = Vec::new();
        for (code, db) in open {
            let r = db.backup_into(&self.backups_dir(), &code).await;
            if let Ok(p) = &r {
                self.after_backup(&code, p);
            }
            out.push((code, r));
        }
        out
    }

    pub async fn close_all(&self) {
        let all: Vec<Db> = self.dbs.write().await.drain().map(|x| x.1).collect();
        for d in all {
            d.close().await;
        }
    }
}

#[derive(Default)]
struct PlannedStop {
    number: u64,
    at: Option<tokio::time::Instant>,
}

fn restoring() -> AppError {
    AppError::conflict(
        "restoring",
        "Dữ liệu đang được phục hồi. Thử lại sau ít phút.",
    )
}

#[derive(Clone)]
pub struct Ctx {
    pub db: Db,
    pub session: Session,
    pub code: String,
    pub token: String,
    pub state: Arc<AppState>,
}

pub struct ApiError(pub AppError);

impl From<AppError> for ApiError {
    fn from(e: AppError) -> Self {
        ApiError(e)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status =
            StatusCode::from_u16(self.0.http_status()).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        let mut res = (status, Json(&self.0)).into_response();
        if let Some(incident) = self.0.incident() {
            res.extensions_mut().insert(Failure {
                code: self.0.code,
                incident: incident.to_owned(),
                cause: self.0.cause.clone(),
            });
        }
        res
    }
}

#[derive(Clone)]
struct Failure {
    code: &'static str,
    incident: String,
    cause: Option<Box<str>>,
}

async fn log_failures(req: Request, next: Next) -> Response {
    let method = req.method().clone();
    let path = req.uri().path().to_owned();
    let data = split_token(req.headers()).map(|t| t.0).unwrap_or_default();
    let res = next.run(req).await;
    if let Some(f) = res.extensions().get::<Failure>() {
        tracing::error!(
            %method,
            %path,
            %data,
            code = f.code,
            incident = %f.incident,
            cause = f.cause.as_deref().unwrap_or(""),
            "lỗi hệ thống"
        );
    }
    res
}

pub type ApiResult<T> = Result<T, ApiError>;

#[derive(serde::Serialize, utoipa::ToSchema)]
pub struct OkOut {
    pub ok: bool,
}

#[derive(serde::Serialize, utoipa::ToSchema)]
pub struct VoucherNoOut {
    pub voucher_no: String,
}

#[derive(serde::Serialize, utoipa::ToSchema)]
pub struct OpeningOut {
    pub entry_no: i64,
    pub difference: i64,
    pub difference_account: Option<String>,
    pub warnings: Vec<String>,
    pub preview: bool,
    pub replace: String,
    pub replaced_lines: usize,
    pub kept_lines: usize,
    pub new_lines: usize,
    pub old_debit: i64,
    pub old_credit: i64,
    pub new_debit: i64,
    pub new_credit: i64,
    pub removed: Vec<vab_app::closing::OpeningRemoved>,
    pub affected: Vec<vab_app::closing::OpeningAffected>,
}

impl From<vab_app::closing::OpeningResult> for OpeningOut {
    fn from(r: vab_app::closing::OpeningResult) -> Self {
        Self {
            entry_no: r.entry_no,
            difference: r.difference,
            difference_account: r.difference_account,
            warnings: r.warnings,
            preview: r.preview,
            replace: r.replace,
            replaced_lines: r.replaced_lines,
            kept_lines: r.kept_lines,
            new_lines: r.new_lines,
            old_debit: r.old_debit,
            old_credit: r.old_credit,
            new_debit: r.new_debit,
            new_credit: r.new_credit,
            removed: r.removed,
            affected: r.affected,
        }
    }
}

pub struct ApiJson<T>(pub T);

impl<S: Send + Sync, T: DeserializeOwned> FromRequest<S> for ApiJson<T> {
    type Rejection = ApiError;
    async fn from_request(req: Request, state: &S) -> Result<Self, ApiError> {
        let (parts, body) = req.into_parts();
        let bytes = Bytes::from_request(Request::from_parts(parts.clone(), body), state)
            .await
            .map_err(|e| invalid_body(&e.body_text()))?;
        check_depth(&bytes)?;
        let req = Request::from_parts(parts, Body::from(bytes));
        match Json::<T>::from_request(req, state).await {
            Ok(Json(v)) => Ok(ApiJson(v)),
            Err(e) => Err(invalid_body(&e.body_text())),
        }
    }
}

fn invalid_body(why: &str) -> ApiError {
    ApiError(AppError::bad_request(
        "invalid_input",
        format!("Dữ liệu gửi lên không hợp lệ: {why}"),
    ))
}

const MAX_JSON_DEPTH: usize = 64;

fn check_depth(body: &[u8]) -> Result<(), ApiError> {
    let (mut depth, mut in_string, mut escaped) = (0_usize, false, false);
    for &c in body {
        if in_string {
            match c {
                _ if escaped => escaped = false,
                b'\\' => escaped = true,
                b'"' => in_string = false,
                _ => {}
            }
            continue;
        }
        match c {
            b'"' => in_string = true,
            b'{' | b'[' => {
                depth += 1;
                if depth > MAX_JSON_DEPTH {
                    return Err(ApiError(AppError::bad_request(
                        "json_too_deep",
                        "Nội dung gửi lên không hợp lệ.",
                    )));
                }
            }
            b'}' | b']' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    Ok(())
}

pub fn split_token(h: &HeaderMap) -> Result<(String, String, String), AppError> {
    let v = h
        .get(header::AUTHORIZATION)
        .and_then(|x| x.to_str().ok())
        .ok_or_else(AppError::unauthorized)?;
    let tok = v
        .strip_prefix("Bearer ")
        .ok_or_else(AppError::unauthorized)?
        .trim();
    let (code, raw) = tok.split_once('~').ok_or_else(AppError::unauthorized)?;
    Ok((code.to_owned(), raw.to_owned(), tok.to_owned()))
}

async fn authorize(
    State(st): State<Arc<AppState>>,
    matched: MatchedPath,
    mut req: Request,
    next: Next,
) -> Response {
    let method = req.method().as_str().to_owned();
    let Some(ep) = gate::lookup(&method, matched.as_str()) else {
        return ApiError(AppError::forbidden()).into_response();
    };
    if ep.gate == Gate::Public {
        return next.run(req).await;
    }
    let headers = req.headers().clone();
    let uri = req.uri().clone();
    let (cx, branch_ignored) = match context(&st, ep, &headers, &uri).await {
        Ok(x) => x,
        Err(e) => return ApiError(e).into_response(),
    };
    if cx.db.limited_to().is_some() && !matches!(ep.raw_body, Some(gate::RawBody::File)) {
        req = match check_body(&cx, &headers, req).await {
            Ok(req) => req,
            Err(e) => return ApiError(e).into_response(),
        };
    }
    req.extensions_mut().insert(cx.clone());
    if handlers_pairs::wants_preview(&headers, &method) {
        return handlers_pairs::run_preview(ep.path, next.run(req)).await;
    }
    let key = headers
        .get("idempotency-key")
        .filter(|_| ep.has(Flag::Idem));
    let run = async {
        match key {
            Some(key) => once(&cx, key, req, next)
                .await
                .unwrap_or_else(|e| ApiError(e).into_response()),
            None => next.run(req).await,
        }
    };
    let mut res = if headers
        .get("x-vab-confirm-pending")
        .is_some_and(|v| v == "1")
    {
        request_log::confirm_pending_scope(run).await
    } else {
        run.await
    };
    if branch_ignored {
        res.headers_mut().insert(
            HeaderName::from_static("x-branch-ignored"),
            HeaderValue::from_static("1"),
        );
    }
    res
}

async fn check_body(cx: &Ctx, headers: &HeaderMap, req: Request) -> Result<Request, AppError> {
    let user = cx.session.actor.user_id;
    if let Some(key) = headers.get("idempotency-key").and_then(|k| k.to_str().ok()) {
        cx.db.check_request(user, key.trim()).await?;
    }
    if req.method() == axum::http::Method::GET {
        return Ok(req);
    }
    let (parts, body) = req.into_parts();
    let bytes = axum::body::to_bytes(body, body_limit(parts.uri.path()))
        .await
        .map_err(|_| {
            AppError::bad_request(
                "invalid_input",
                "Dữ liệu gửi lên quá lớn hoặc bị đứt giữa chừng.",
            )
        })?;
    cx.db.check_text(&String::from_utf8_lossy(&bytes)).await?;
    let sent: Option<serde_json::Value> = serde_json::from_slice(&bytes).ok();
    if let Some(key) = sent.as_ref().and_then(|v| v["request_id"].as_str()) {
        cx.db.check_request(user, key.trim()).await?;
    }
    Ok(Request::from_parts(parts, Body::from(bytes)))
}

async fn context(
    st: &Arc<AppState>,
    ep: &Endpoint,
    headers: &HeaderMap,
    uri: &axum::http::Uri,
) -> Result<(Ctx, bool), AppError> {
    let (code, raw, token) = split_token(headers)?;
    let db = st.db(&code).await.map_err(|e| {
        if e.code == "database_busy" {
            return e;
        }
        if let Some(incident) = e.incident() {
            tracing::error!(data = %code, incident, cause = e.cause.as_deref().unwrap_or(""), "không mở được dữ liệu");
        }
        AppError::unauthorized()
    })?;
    let session = db.authenticate(&raw).await?;
    match ep.gate {
        Gate::Perm(f, a) if !session.actor.has(f, a) => return Err(AppError::forbidden()),
        Gate::Admin if !session.actor.is_data_admin => return Err(AppError::forbidden()),
        _ => {}
    }
    let allowed_while_expired = matches!(
        ep.path,
        "/api/v1/auth/change-password" | "/api/v1/auth/me" | "/api/v1/auth/logout"
    );
    if session.must_change_password && !allowed_while_expired {
        return Err(AppError::new(
            vab_app::ErrorKind::Forbidden,
            "must_change_password",
            "Bạn phải đổi mật khẩu trước khi tiếp tục.",
        ));
    }
    let db = db
        .for_request(session.actor.user_id, ep.method, ep.path)
        .await?;
    db.check_refs(ep.path, uri.path(), ep.has(Flag::CompanyOnly))
        .await?;
    db.check_text(uri.query().unwrap_or_default()).await?;
    let q = axum::extract::Query::<std::collections::HashMap<String, String>>::try_from_uri(uri)
        .map(|q| q.0)
        .unwrap_or_default();
    let only = q
        .get("branch_only")
        .is_some_and(|s| s == "1" || s == "true");
    let branch = q
        .get("branch")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty() && ep.method == "GET");
    let ignored = branch.is_some() && ep.has(Flag::WholeCompany);
    let db = match branch {
        Some(code) if !ignored => db.with_branch(code, !only).await?,
        _ => db,
    };
    let cx = Ctx {
        db,
        session,
        code,
        token,
        state: st.clone(),
    };
    Ok((cx, ignored))
}

struct InFlight {
    state: Arc<AppState>,
    name: String,
    slot: Arc<tokio::sync::Mutex<()>>,
}

impl InFlight {
    fn new(state: &Arc<AppState>, name: String) -> InFlight {
        let slot = state
            .in_flight
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .entry(name.clone())
            .or_default()
            .clone();
        InFlight {
            state: state.clone(),
            name,
            slot,
        }
    }
}

impl Drop for InFlight {
    fn drop(&mut self) {
        let mut all = self
            .state
            .in_flight
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if Arc::strong_count(&self.slot) <= 2 {
            all.remove(&self.name);
        }
    }
}

async fn once(cx: &Ctx, key: &HeaderValue, req: Request, next: Next) -> Result<Response, AppError> {
    let key = key
        .to_str()
        .ok()
        .map(str::trim)
        .filter(|k| !k.is_empty() && k.len() <= 200)
        .ok_or_else(|| {
            AppError::bad_request(
                "invalid_input",
                "Idempotency-Key dài 1 đến 200 ký tự ASCII.",
            )
        })?
        .to_owned();
    let (parts, body) = req.into_parts();
    let path = parts.uri.path().to_owned();
    let bytes = axum::body::to_bytes(body, body_limit(&path))
        .await
        .map_err(|_| {
            AppError::bad_request(
                "invalid_input",
                "Dữ liệu gửi lên quá lớn hoặc bị đứt giữa chừng.",
            )
        })?;
    let request = RequestKey {
        user_id: cx.session.actor.user_id.to_string(),
        route: format!("POST {path}"),
        key,
        body_sha256: request_log::body_hash(parts.uri.query(), &bytes),
    };
    let flight = InFlight::new(
        &cx.state,
        format!(
            "{}\n{}\n{}\n{}",
            cx.code, request.user_id, request.route, request.key
        ),
    );
    let _turn = flight.slot.clone().lock_owned().await;
    match cx.db.request_lookup(&request).await? {
        Some((hash, saved)) if hash != request.body_sha256 => {
            let e = AppError::conflict(
                "idempotency_mismatch",
                "Yêu cầu này đã gửi trước đó với nội dung khác. Tải lại chứng từ rồi sửa tiếp.",
            );
            let saved = saved.and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok());
            return Err(match saved {
                Some(v) => e.with_details(serde_json::json!({ "saved": v })),
                None => e,
            });
        }
        Some((_, Some(saved))) => {
            cx.db.check_text(&saved).await?;
            let headers = [
                (header::CONTENT_TYPE, "application/json"),
                (HeaderName::from_static("x-idempotent-replay"), "1"),
            ];
            return Ok((headers, saved).into_response());
        }
        Some((_, None)) => {
            return Err(AppError::conflict(
                "request_already_done",
                "Yêu cầu này đã ghi xong. Tải lại danh sách để xem kết quả.",
            ));
        }
        None => {}
    }
    let req = Request::from_parts(parts, Body::from(bytes));
    let (res, recorded) = request_log::scope(request.clone(), next.run(req)).await;
    if !res.status().is_success() {
        return Ok(res);
    }
    let (parts, body) = res.into_parts();
    let bytes = axum::body::to_bytes(body, usize::MAX)
        .await
        .map_err(AppError::internal)?;
    if let Ok(text) = std::str::from_utf8(&bytes)
        && let Err(e) = cx.db.request_finish(&request, text, recorded).await
    {
        tracing::warn!(route = %request.route, error = %e.message_vi, "không lưu được câu trả lời");
    }
    Ok(Response::from_parts(parts, Body::from(bytes)))
}

pub(crate) fn body_or_default<T: DeserializeOwned + Default>(
    b: &axum::body::Bytes,
) -> Result<T, ApiError> {
    if b.iter().all(u8::is_ascii_whitespace) {
        return Ok(T::default());
    }
    check_depth(b)?;
    serde_json::from_slice(b).map_err(|e| invalid_body(&e.to_string()))
}

fn body_limit(path: &str) -> usize {
    match path {
        "/api/v1/setup/restore" => handlers_backup::MAX_UPLOAD,
        "/api/v1/import/einvoice" => 2 * 1024 * 1024,
        p if p.starts_with("/api/v1/import/") => handlers_import::MAX_FILE,
        _ => 2 * 1024 * 1024,
    }
}

async fn limit_body(req: Request, next: Next) -> Response {
    let max = body_limit(req.uri().path());
    let declared = req
        .headers()
        .get(header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok());
    if declared.is_some_and(|n| n > max as u64) {
        return StatusCode::PAYLOAD_TOO_LARGE.into_response();
    }
    let (parts, body) = req.into_parts();
    let body = axum::body::Body::new(http_body_util::Limited::new(body, max));
    next.run(Request::from_parts(parts, body)).await
}

pub fn router(state: Arc<AppState>) -> Router {
    let api = endpoints::routes()
        .route_layer(middleware::from_fn_with_state(state.clone(), authorize))
        .with_state(state);
    api.layer(axum::extract::DefaultBodyLimit::disable())
        .layer(middleware::from_fn(limit_body))
        .layer(middleware::from_fn(log_failures))
        .layer(TimeoutLayer::with_status_code(
            StatusCode::REQUEST_TIMEOUT,
            Duration::from_secs(120),
        ))
        .layer(CompressionLayer::new())
        .layer(TraceLayer::new_for_http())
}
