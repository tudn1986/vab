use crate::{ApiJson, ApiResult, Ctx};
use axum::Json;
use axum::extract::{Path, Query};
use std::collections::HashMap;
use vab_app::AppError;
use vab_app::closing::{
    ClosingCancelInput, ClosingCancelOut, FxCancelOut, LockDateInput, LockDateResult, LockDateView,
};
use vab_app::ext101h::*;

type Cx = axum::Extension<Ctx>;

#[derive(serde::Serialize, utoipa::ToSchema)]
pub struct BackupFileOut {
    pub file: String,
    pub size: u64,
}

#[derive(serde::Deserialize, utoipa::ToSchema)]
pub struct RestoreCopyInput {
    pub file: String,
    pub new_code: String,
    pub new_name: String,
}

#[derive(serde::Serialize, utoipa::ToSchema)]
pub struct RestoreCopyOut {
    pub code: String,
    pub entries: i64,
    pub audit_events: i64,
}

pub(crate) async fn backups(axum::Extension(cx): Cx) -> ApiResult<Json<Vec<BackupFileOut>>> {
    Ok(Json(
        vab_store_sqlite::backup::backup_files(&cx.state.backups_dir(), &cx.code)
            .into_iter()
            .map(|(file, size)| BackupFileOut { file, size })
            .collect(),
    ))
}

pub(crate) async fn restore_copy(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<RestoreCopyInput>,
) -> ApiResult<Json<RestoreCopyOut>> {
    let r = vab_store_sqlite::backup::restore_copy(
        &cx.state.data_dir,
        &cx.state.backups_dir(),
        &cx.code,
        &b.file,
        &b.new_code,
        &b.new_name,
    )
    .await?;
    Ok(Json(RestoreCopyOut {
        code: b.new_code,
        entries: r.entries,
        audit_events: r.audit_events,
    }))
}

pub(crate) async fn merge_object(
    axum::Extension(cx): Cx,
    Path(code): Path<String>,
    ApiJson(b): ApiJson<MergeInput>,
) -> ApiResult<Json<MergeView>> {
    Ok(Json(
        cx.db
            .ext101h()
            .merge_object(&cx.session.actor, &code, &b)
            .await?,
    ))
}

pub(crate) async fn merge_item(
    axum::Extension(cx): Cx,
    Path(code): Path<String>,
    ApiJson(b): ApiJson<MergeInput>,
) -> ApiResult<Json<MergeView>> {
    Ok(Json(
        cx.db
            .ext101h()
            .merge_item(&cx.session.actor, &code, &b)
            .await?,
    ))
}

pub(crate) async fn save_currency(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<CurrencyInput>,
) -> ApiResult<Json<vab_domain::money::Currency>> {
    Ok(Json(
        cx.db.ext101h().save_currency(&cx.session.actor, &b).await?,
    ))
}

pub(crate) async fn closing_rules(axum::Extension(cx): Cx) -> ApiResult<Json<ClosingRulesView>> {
    Ok(Json(
        cx.db.ext101h().closing_rules(&cx.session.actor).await?,
    ))
}

pub(crate) async fn save_closing_rules(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<ClosingRulesInput>,
) -> ApiResult<Json<ClosingRulesView>> {
    Ok(Json(
        cx.db
            .ext101h()
            .save_closing_rules(&cx.session.actor, &b)
            .await?,
    ))
}

pub(crate) async fn closing_cancel(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<ClosingCancelInput>,
) -> ApiResult<Json<ClosingCancelOut>> {
    Ok(Json(
        cx.db
            .closing_ops()
            .closing_cancel(&cx.session.actor, b.entry_no, &b.reason)
            .await?,
    ))
}

pub(crate) async fn fx_cancel(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<ClosingCancelInput>,
) -> ApiResult<Json<FxCancelOut>> {
    Ok(Json(
        cx.db
            .closing_ops()
            .fx_revaluation_cancel(&cx.session.actor, b.entry_no, &b.reason)
            .await?,
    ))
}

#[derive(serde::Serialize, utoipa::ToSchema)]
pub struct LockFinding {
    pub month: String,
    pub code: String,
    pub name: String,
    pub message: String,
}

#[derive(serde::Serialize, utoipa::ToSchema)]
pub struct LockDateCheck {
    pub date: String,
    pub current: Option<String>,
    pub months: Vec<String>,
    pub blocking: Vec<LockFinding>,
    pub warnings: Vec<LockFinding>,
}

async fn findings(cx: &Ctx, date: time::Date) -> Result<LockDateCheck, AppError> {
    use vab_app::ledger_read::ClosingRead;
    use vab_reports::preclose::{Level, Outcome, pre_close_run};
    let now = cx.db.lock_date_unchecked().await?;
    let start = vab_domain::dates::parse_date(&now.books_start)?;
    let cat = cx.db.rule_catalog().await?;
    let mut out = LockDateCheck {
        date: vab_domain::dates::format_date(date),
        current: now.date,
        months: vec![],
        blocking: vec![],
        warnings: vec![],
    };
    for p in cx.db.periods_unchecked().await? {
        if p.locked || p.end > date || p.end < start {
            continue;
        }
        let month = format!("{:02}/{}", p.start.month() as u8, p.start.year());
        for c in pre_close_run(&cx.db, &cat, p.id).await?.checks {
            if c.outcome != Outcome::Fail || c.code == "PC-15" {
                continue;
            }
            let list = match c.level {
                Level::Block => &mut out.blocking,
                Level::Warn => &mut out.warnings,
            };
            if !list
                .iter()
                .any(|f| f.code == c.code && f.message == c.message)
            {
                list.push(LockFinding {
                    month: month.clone(),
                    code: c.code.to_owned(),
                    name: c.name.to_owned(),
                    message: c.message,
                });
            }
        }
        out.months.push(month);
    }
    if out.months.is_empty() {
        let rep = cx.db.verify_books().await?;
        if !rep.ok() {
            out.blocking.push(LockFinding {
                month: String::new(),
                code: "PC-01".into(),
                name: "Toàn vẹn sổ cái".into(),
                message: format!(
                    "Có {} điểm sai trong sổ: phải xử lý trước khi khóa sổ.",
                    rep.issues.len()
                ),
            });
        }
    }
    Ok(out)
}

fn refused(code: &'static str, head: &str, list: &[LockFinding], key: &str) -> AppError {
    let lines: Vec<String> = list
        .iter()
        .map(|f| format!("{} {}: {}", f.month, f.code, f.message))
        .collect();
    AppError::conflict(code, format!("{head} {}", lines.join(" ")))
        .with_details(serde_json::json!({ key: list }))
}

pub(crate) async fn lock_date(axum::Extension(cx): Cx) -> ApiResult<Json<LockDateView>> {
    Ok(Json(
        cx.db.catalog_ops().lock_date(&cx.session.actor).await?,
    ))
}

pub(crate) async fn lock_date_check(
    axum::Extension(cx): Cx,
    Query(q): Query<HashMap<String, String>>,
) -> ApiResult<Json<LockDateCheck>> {
    let date = crate::handlers_core::date_q(&q, "date")?;
    Ok(Json(findings(&cx, date).await?))
}

pub(crate) async fn lock_to_date(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<LockDateInput>,
) -> ApiResult<Json<LockDateResult>> {
    let date = vab_domain::dates::parse_date(b.date.trim()).map_err(AppError::from)?;
    let f = findings(&cx, date).await?;
    if !f.blocking.is_empty() {
        let head = format!(
            "Chưa khóa được sổ: còn {} kiểm tra bắt buộc chưa đạt.",
            f.blocking.len()
        );
        return Err(refused("pre_close_blocked", &head, &f.blocking, "blocking").into());
    }
    if !f.warnings.is_empty() && !b.acknowledged && b.reason.trim().is_empty() {
        let head = format!(
            "Còn {} cảnh báo trước khi khóa sổ. Xem danh sách, xác nhận rồi khóa lại.",
            f.warnings.len()
        );
        return Err(refused("pre_close_warnings", &head, &f.warnings, "warnings").into());
    }
    let mut note = b.reason.trim().to_owned();
    if b.acknowledged && !f.warnings.is_empty() {
        let mut codes: Vec<&str> = f.warnings.iter().map(|w| w.code.as_str()).collect();
        codes.sort_unstable();
        codes.dedup();
        let seen = format!("Đã xem cảnh báo: {}", codes.join(", "));
        note = if note.is_empty() {
            seen
        } else {
            format!("{note}; {seen}")
        };
    }
    Ok(Json(
        cx.db
            .catalog_ops()
            .lock_to_date(&cx.session.actor, date, &note)
            .await?,
    ))
}

pub(crate) async fn unlock_to_date(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<LockDateInput>,
) -> ApiResult<Json<LockDateResult>> {
    let date = vab_domain::dates::parse_date(b.date.trim()).map_err(AppError::from)?;
    Ok(Json(
        cx.db
            .catalog_ops()
            .unlock_to_date(&cx.session.actor, date, &b.reason)
            .await?,
    ))
}

pub(crate) async fn voucher_due(
    axum::Extension(cx): Cx,
    Path(vid): Path<String>,
) -> ApiResult<Json<VoucherDueView>> {
    let vid: vab_domain::VoucherId = crate::handlers_core::id(&vid)?;
    Ok(Json(
        cx.db.ext101h().voucher_due(&cx.session.actor, vid).await?,
    ))
}

pub(crate) async fn save_voucher_due(
    axum::Extension(cx): Cx,
    Path(vid): Path<String>,
    ApiJson(b): ApiJson<VoucherDueInput>,
) -> ApiResult<Json<VoucherDueView>> {
    let vid: vab_domain::VoucherId = crate::handlers_core::id(&vid)?;
    Ok(Json(
        cx.db
            .ext101h()
            .save_voucher_due(&cx.session.actor, vid, &b)
            .await?,
    ))
}

pub(crate) async fn list_merges(axum::Extension(cx): Cx) -> ApiResult<Json<Vec<MergeView>>> {
    Ok(Json(cx.db.ext101h().list_merges(&cx.session.actor).await?))
}
