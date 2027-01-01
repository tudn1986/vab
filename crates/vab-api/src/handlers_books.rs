use crate::handlers_core::{date_q, id};
use crate::{ApiJson, ApiResult, Ctx, OkOut, OpeningOut, VoucherNoOut, body_or_default};
use axum::Json;
use axum::body::Bytes;
use axum::extract::{Path, Query};
use axum::http::HeaderMap;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashMap;
use vab_app::AppError;
use vab_app::closing::{ClosingPreview, FxPreview, LockResult, YearCloseResult};
use vab_app::input::{OpeningLineInput, VoucherInput};
use vab_app::ports::{VoucherRow, VoucherView};
use vab_app::reports::StatementRunInfo;
use vab_catalog::Catalog;
use vab_domain::dates::parse_date;
use vab_domain::period::{FiscalYear, Period};
use vab_domain::permission::{Action, Function};
use vab_domain::workflow::WorkflowAction;
use vab_domain::{FiscalYearId, PeriodId, VoucherId};
use vab_reports::books::{self, BookOptions};
use vab_reports::{preclose, statements};
use vab_store_sqlite::{LedgerSnapshot, VoucherFilter};

mod notes;
pub(crate) use notes::*;

type Cx = axum::Extension<Ctx>;
type Q = Query<HashMap<String, String>>;

pub(crate) fn opt_date(
    q: &HashMap<String, String>,
    k: &str,
) -> Result<Option<time::Date>, AppError> {
    q.get(k)
        .filter(|s| !s.is_empty())
        .map(|s| parse_date(s).map_err(AppError::from))
        .transpose()
}

fn idem(h: &HeaderMap) -> Option<String> {
    h.get("idempotency-key")
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned)
        .filter(|s| !s.is_empty())
}

pub(crate) async fn ledger_of(cx: &Ctx) -> Result<LedgerSnapshot, AppError> {
    cx.db.ledger_snapshot_for(&cx.session.actor).await
}

#[derive(Serialize)]
pub(crate) struct VoucherOut {
    #[serde(flatten)]
    view: VoucherView,
    #[serde(skip_serializing_if = "Option::is_none")]
    total: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    restricted: Option<&'static str>,
}

async fn shown(cx: &Ctx, mut view: VoucherView) -> ApiResult<Json<VoucherOut>> {
    let total = cx.db.hide_pay(&cx.session.actor, &mut view).await?;
    Ok(Json(VoucherOut {
        view,
        total,
        restricted: total.map(|_| "payroll"),
    }))
}

pub(crate) async fn list_vouchers(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<(HeaderMap, Json<Vec<VoucherRow>>)> {
    let f = VoucherFilter {
        status: q.get("status").cloned().filter(|s| !s.is_empty()),
        voucher_type: q.get("type").cloned().filter(|s| !s.is_empty()),
        from: opt_date(&q, "from")?,
        to: opt_date(&q, "to")?,
        limit: q.get("limit").and_then(|s| s.parse().ok()),
        offset: q.get("offset").and_then(|s| s.parse().ok()),
        purpose: q.get("purpose").cloned().filter(|s| !s.is_empty()),
        types: q
            .get("types")
            .map(|s| {
                s.split(',')
                    .map(str::trim)
                    .filter(|t| !t.is_empty())
                    .map(str::to_owned)
                    .collect::<Vec<_>>()
            })
            .filter(|v| !v.is_empty()),
        q: q.get("q").cloned().filter(|s| !s.trim().is_empty()),
    };
    let rows = cx.db.list_vouchers_for(&cx.session.actor, &f).await?;
    let mut h = HeaderMap::new();
    let n = cx.db.count_vouchers(&cx.session.actor, &f).await?;
    h.insert("x-total-count", axum::http::HeaderValue::from(n));
    let read = i64::try_from(rows.len()).map_err(AppError::internal)?;
    if f.offset.unwrap_or(0).max(0) + read < n {
        h.insert("x-truncated", axum::http::HeaderValue::from_static("1"));
    }
    Ok((h, Json(rows)))
}

pub(crate) async fn create_voucher(
    axum::Extension(cx): Cx,
    h: HeaderMap,
    Query(q): Q,
    ApiJson(b): ApiJson<VoucherInput>,
) -> ApiResult<Json<VoucherOut>> {
    let src = copied_from(&q)?;
    let v = cx
        .db
        .save_voucher(&cx.session.actor, None, &b, idem(&h).as_deref())
        .await?;
    if let Some(src) = src {
        cx.db
            .mark_copied(&cx.session.actor, v.voucher.id, src)
            .await?;
    }
    shown(&cx, v).await
}

pub(crate) async fn save_and_post(
    axum::Extension(cx): Cx,
    h: HeaderMap,
    Query(q): Q,
    ApiJson(b): ApiJson<VoucherInput>,
) -> ApiResult<Json<VoucherOut>> {
    let src = copied_from(&q)?;
    let v = cx
        .db
        .save_and_post(&cx.session.actor, &b, idem(&h).as_deref())
        .await?;
    if let Some(src) = src {
        cx.db
            .mark_copied(&cx.session.actor, v.voucher.id, src)
            .await?;
    }
    shown(&cx, v).await
}

pub(crate) fn copied_from(
    q: &std::collections::HashMap<String, String>,
) -> Result<Option<VoucherId>, AppError> {
    q.get("copied_from")
        .filter(|s| !s.trim().is_empty())
        .map(|s| id(s))
        .transpose()
}

pub(crate) async fn voucher_copy(
    axum::Extension(cx): Cx,
    Path(vid): Path<String>,
) -> ApiResult<Json<vab_app::cancel::VoucherCopy>> {
    let vid: VoucherId = id(&vid)?;
    cx.db.refuse_pay(&cx.session.actor, vid).await?;
    Ok(Json(cx.db.voucher_copy(&cx.session.actor, vid).await?))
}

pub(crate) async fn voucher_reversal(
    axum::Extension(cx): Cx,
    Path(vid): Path<String>,
    ApiJson(b): ApiJson<vab_app::cancel::ReversalInput>,
) -> ApiResult<Json<VoucherOut>> {
    let vid: VoucherId = id(&vid)?;
    cx.db.refuse_pay(&cx.session.actor, vid).await?;
    shown(
        &cx,
        cx.db.voucher_reversal(&cx.session.actor, vid, &b).await?,
    )
    .await
}

pub(crate) async fn vouchers_copy(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<vab_app::cancel::BulkCopyInput>,
) -> ApiResult<Json<vab_app::cancel::BulkCopyOut>> {
    let ids = b
        .ids
        .iter()
        .map(|s| id(s))
        .collect::<Result<Vec<VoucherId>, _>>()?;
    for vid in &ids {
        cx.db.refuse_pay(&cx.session.actor, *vid).await?;
    }
    Ok(Json(
        cx.db
            .vouchers_copy_many(&cx.session.actor, &ids, b.date)
            .await?,
    ))
}

pub(crate) async fn voucher_history(
    axum::Extension(cx): Cx,
    Path(vid): Path<String>,
) -> ApiResult<Json<Vec<vab_app::cancel::HistoryRow>>> {
    let vid: VoucherId = id(&vid)?;
    let mut rows = cx.db.voucher_history(&cx.session.actor, vid).await?;
    if cx.db.hides_pay(&cx.session.actor, vid).await? {
        rows.iter_mut().for_each(|r| r.snapshot = None);
    }
    Ok(Json(rows))
}

pub(crate) async fn next_no(axum::Extension(cx): Cx, Query(q): Q) -> ApiResult<Json<VoucherNoOut>> {
    let t = q
        .get("type")
        .ok_or_else(|| AppError::bad_request("invalid_input", "Thiếu loại chứng từ."))?;
    let d = date_q(&q, "date")?;
    Ok(Json(VoucherNoOut {
        voucher_no: cx.db.next_voucher_no(&cx.session.actor, t, d).await?,
    }))
}

pub(crate) async fn renumber_voucher(
    axum::Extension(cx): Cx,
    Path(vid): Path<String>,
    ApiJson(b): ApiJson<vab_app::input::RenumberInput>,
) -> ApiResult<Json<VoucherOut>> {
    let vid: VoucherId = id(&vid)?;
    shown(
        &cx,
        cx.db.renumber_voucher(&cx.session.actor, vid, &b).await?,
    )
    .await
}

pub(crate) async fn get_voucher(
    axum::Extension(cx): Cx,
    Path(vid): Path<String>,
) -> ApiResult<Json<VoucherOut>> {
    let vid: VoucherId = id(&vid)?;
    shown(&cx, cx.db.get_voucher(&cx.session.actor, vid).await?).await
}

pub(crate) async fn update_voucher(
    axum::Extension(cx): Cx,
    Path(vid): Path<String>,
    ApiJson(b): ApiJson<VoucherInput>,
) -> ApiResult<Json<VoucherOut>> {
    let vid: VoucherId = id(&vid)?;
    cx.db.refuse_pay(&cx.session.actor, vid).await?;
    let v = cx
        .db
        .save_voucher(&cx.session.actor, Some(vid), &b, None)
        .await?;
    shown(&cx, v).await
}

pub(crate) async fn delete_voucher(
    axum::Extension(cx): Cx,
    Path(vid): Path<String>,
) -> ApiResult<Json<OkOut>> {
    let vid: VoucherId = id(&vid)?;
    cx.db.delete_voucher(&cx.session.actor, vid).await?;
    Ok(Json(OkOut { ok: true }))
}

#[derive(Deserialize, Default)]
struct ActionBody {
    #[serde(default)]
    reason: String,
    #[serde(default)]
    date: Option<String>,
}

#[derive(Deserialize, Default)]
struct LockBody {
    #[serde(default)]
    reason: String,
    #[serde(default)]
    acknowledged: bool,
}

pub(crate) async fn voucher_action(
    axum::Extension(cx): Cx,
    Path((vid, action)): Path<(String, String)>,
    body: Bytes,
) -> ApiResult<Json<VoucherOut>> {
    let vid: VoucherId = id(&vid)?;
    if action == "reverse" {
        return Err(AppError::conflict(
            "reverse_replaced",
            "Lập bút toán đảo đã bỏ: dùng Hủy (chứng từ ra khỏi sổ ở chính kỳ phát sinh). Kỳ gốc đã khóa thì lập chứng từ điều chỉnh ở kỳ đang mở.",
        )
        .into());
    }
    let a = WorkflowAction::ALL
        .into_iter()
        .find(|x| x.as_str() == action)
        .ok_or_else(|| {
            AppError::bad_request("invalid_input", format!("Thao tác không có: {action}."))
        })?;
    let b: ActionBody = body_or_default(&body)?;
    let date = b
        .date
        .as_deref()
        .filter(|s| !s.is_empty())
        .map(|s| parse_date(s).map_err(AppError::from))
        .transpose()?;
    let v = cx
        .db
        .voucher_action(&cx.session.actor, vid, a, &b.reason, date)
        .await?;
    shown(&cx, v).await
}

pub(crate) async fn cancel_check(
    axum::Extension(cx): Cx,
    Path(vid): Path<String>,
) -> ApiResult<Json<vab_app::cancel::CancelCheck>> {
    let vid: VoucherId = id(&vid)?;
    Ok(Json(cx.db.cancel_check(&cx.session.actor, vid).await?))
}

pub(crate) async fn list_cancelled(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<vab_app::cancel::CancelledRow>>> {
    let f = vab_app::cancel::CancelledFilter {
        from: opt_date(&q, "from")?.map(vab_store_sqlite_date),
        to: opt_date(&q, "to")?.map(vab_store_sqlite_date),
        q: q.get("q").cloned().filter(|s| !s.trim().is_empty()),
        voucher_type: q.get("type").cloned().filter(|s| !s.is_empty()),
    };
    let mut rows = cx.db.list_cancelled(&cx.session.actor, &f).await?;
    cx.db.hide_cancelled(&cx.session.actor, &mut rows).await?;
    Ok(Json(rows))
}

fn vab_store_sqlite_date(d: time::Date) -> String {
    format!("{:04}-{:02}-{:02}", d.year(), u8::from(d.month()), d.day())
}

pub(crate) async fn convert_preview(
    axum::Extension(cx): Cx,
) -> ApiResult<Json<vab_app::cancel::ConvertReport>> {
    Ok(Json(
        cx.db.convert_cancelled(&cx.session.actor, false).await?,
    ))
}

pub(crate) async fn convert_apply(
    axum::Extension(cx): Cx,
) -> ApiResult<Json<vab_app::cancel::ConvertReport>> {
    Ok(Json(
        cx.db.convert_cancelled(&cx.session.actor, true).await?,
    ))
}

pub(crate) async fn list_periods(axum::Extension(cx): Cx) -> ApiResult<Json<Vec<Period>>> {
    Ok(Json(
        cx.db.catalog_ops().list_periods(&cx.session.actor).await?,
    ))
}

pub(crate) async fn pre_close_check(
    axum::Extension(cx): Cx,
    Path(pid): Path<String>,
) -> ApiResult<Json<preclose::PreCloseReport>> {
    let pid: PeriodId = id(&pid)?;
    Ok(Json(
        preclose::pre_close_check(&cx.db, &cx.session.actor, &catalog(&cx).await?, pid).await?,
    ))
}

pub(crate) async fn lock_period(
    axum::Extension(cx): Cx,
    Path(pid): Path<String>,
    body: Bytes,
) -> ApiResult<Json<LockResult>> {
    let pid: PeriodId = id(&pid)?;
    let b: LockBody = body_or_default(&body)?;
    if cx.session.actor.has(Function::PeriodLock, Action::CREATE) {
        let rep = preclose::pre_close_run(&cx.db, &catalog(&cx).await?, pid).await?;
        if rep.blocking > 0 {
            let errors: Vec<String> = rep
                .checks
                .iter()
                .filter(|c| {
                    c.level == preclose::Level::Block && c.outcome == preclose::Outcome::Fail
                })
                .map(|c| format!("{}: {}", c.code, c.message))
                .collect();
            return Err(AppError::conflict(
                "pre_close_blocked",
                format!(
                    "Chưa khóa được kỳ: còn {} kiểm tra bắt buộc chưa đạt. {}",
                    errors.len(),
                    errors.join(" ")
                ),
            )
            .with_details(json!({ "errors": errors }))
            .into());
        }
        if rep.warnings > 0 && !b.acknowledged && b.reason.trim().is_empty() {
            let warnings: Vec<_> = rep
                .checks
                .iter()
                .filter(|c| {
                    c.level == preclose::Level::Warn && c.outcome == preclose::Outcome::Fail
                })
                .collect();
            return Err(AppError::conflict(
                "pre_close_warnings",
                format!(
                    "Kỳ còn {} cảnh báo trước khóa sổ. Xem danh sách, ghi lý do rồi khóa lại.",
                    warnings.len()
                ),
            )
            .with_details(json!({ "warnings": warnings }))
            .into());
        }
    }
    Ok(Json(
        cx.db
            .catalog_ops()
            .lock_period_with_note(&cx.session.actor, pid, &b.reason)
            .await?,
    ))
}

pub(crate) async fn unlock_period(
    axum::Extension(cx): Cx,
    Path(pid): Path<String>,
    body: Bytes,
) -> ApiResult<Json<Period>> {
    let pid: PeriodId = id(&pid)?;
    let b: ActionBody = body_or_default(&body)?;
    Ok(Json(
        cx.db
            .catalog_ops()
            .unlock_period(&cx.session.actor, pid, &b.reason)
            .await?,
    ))
}

pub(crate) async fn list_years(axum::Extension(cx): Cx) -> ApiResult<Json<Vec<FiscalYear>>> {
    Ok(Json(
        cx.db.closing_ops().list_years(&cx.session.actor).await?,
    ))
}

pub(crate) async fn close_year(
    axum::Extension(cx): Cx,
    Path(yid): Path<String>,
) -> ApiResult<Json<YearCloseResult>> {
    let yid: FiscalYearId = id(&yid)?;
    Ok(Json(
        cx.db
            .closing_ops()
            .close_year(&cx.session.actor, yid)
            .await?,
    ))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub(crate) struct OpeningBody {
    lines: Vec<OpeningLineInput>,
    #[serde(default)]
    replace: Option<String>,
    #[serde(default)]
    reason: Option<String>,
    #[serde(default)]
    preview: bool,
    #[serde(default)]
    expected_version: Option<i64>,
}

pub(crate) async fn set_opening(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<OpeningBody>,
) -> ApiResult<Json<OpeningOut>> {
    let mut save = vab_app::input::OpeningSaveInput::new();
    save.replace = b.replace;
    save.reason = b.reason;
    save.preview = b.preview;
    let accounts: Vec<_> = b.lines.iter().map(|l| l.account).collect();
    let all = save.replace.as_deref() == Some("all");
    cx.db
        .refuse_pay_opening(&cx.session.actor, all, &accounts)
        .await?;
    let r = cx
        .db
        .closing_ops()
        .save_opening_checked(&cx.session.actor, &b.lines, &save, b.expected_version)
        .await?;
    Ok(Json(r.into()))
}

pub(crate) async fn get_opening(
    axum::Extension(cx): Cx,
) -> ApiResult<Json<vab_app::closing::OpeningView>> {
    let mut view = cx.db.closing_ops().get_opening(&cx.session.actor).await?;
    cx.db.hide_pay_opening(&cx.session.actor, &mut view);
    Ok(Json(view))
}

pub(crate) async fn fx_preview(axum::Extension(cx): Cx, Query(q): Q) -> ApiResult<Json<FxPreview>> {
    Ok(Json(
        cx.db
            .closing_ops()
            .fx_revaluation_preview(&cx.session.actor, date_q(&q, "date")?)
            .await?,
    ))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub(crate) struct DateBody {
    date: String,
}

pub(crate) async fn fx_post(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<DateBody>,
) -> ApiResult<Json<FxPreview>> {
    let d = parse_date(&b.date).map_err(AppError::from)?;
    Ok(Json(
        cx.db
            .closing_ops()
            .fx_revaluation_post(&cx.session.actor, d)
            .await?,
    ))
}

pub(crate) async fn fx_post_413(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<DateBody>,
) -> ApiResult<Json<FxPreview>> {
    let d = parse_date(&b.date).map_err(AppError::from)?;
    Ok(Json(
        cx.db
            .closing_ops()
            .fx_revaluation_post_413(&cx.session.actor, d)
            .await?,
    ))
}

pub(crate) async fn closing_preview(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<ClosingPreview>> {
    Ok(Json(
        cx.db
            .closing_ops()
            .closing_preview(&cx.session.actor, date_q(&q, "from")?, date_q(&q, "to")?)
            .await?,
    ))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub(crate) struct RangeBody {
    from: String,
    to: String,
    #[serde(default)]
    branch: Option<String>,
    #[serde(default)]
    branch_only: bool,
}

pub(crate) async fn closing_post(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<RangeBody>,
) -> ApiResult<Json<ClosingPreview>> {
    let (f, t) = (
        parse_date(&b.from).map_err(AppError::from)?,
        parse_date(&b.to).map_err(AppError::from)?,
    );
    Ok(Json(
        cx.db
            .closing_ops()
            .closing_post(&cx.session.actor, f, t)
            .await?,
    ))
}

pub(crate) fn book_opts(q: &HashMap<String, String>) -> BookOptions {
    BookOptions {
        include_voided: q
            .get("include_voided")
            .is_some_and(|v| v == "true" || v == "1"),
    }
}

pub(crate) async fn print_header(
    axum::Extension(cx): Cx,
) -> ApiResult<Json<vab_app::signers::PrintHeader>> {
    Ok(Json(cx.db.signers().print_header(&cx.session.actor).await?))
}

pub(crate) async fn trial_balance(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<books::TrialBalance>> {
    let level = q.get("level").and_then(|s| s.parse::<u8>().ok());
    Ok(Json(
        books::trial_balance(
            &ledger_of(&cx).await?,
            date_q(&q, "from")?,
            date_q(&q, "to")?,
            level,
            book_opts(&q),
        )
        .await?,
    ))
}

pub(crate) async fn dashboard(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<vab_reports::dashboard::Dashboard>> {
    let months = match q.get("months").filter(|s| !s.is_empty()) {
        None => 6,
        Some(s) => s.parse::<u32>().map_err(|_| {
            AppError::bad_request("invalid_input", "months phải là số nguyên từ 1 đến 24.")
        })?,
    };
    Ok(Json(
        vab_reports::dashboard::dashboard(&ledger_of(&cx).await?, date_q(&q, "as_of")?, months)
            .await?,
    ))
}

pub(crate) async fn journal(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<books::Journal>> {
    Ok(Json(
        books::general_journal(
            &ledger_of(&cx).await?,
            date_q(&q, "from")?,
            date_q(&q, "to")?,
            book_opts(&q),
        )
        .await?,
    ))
}

pub(crate) async fn ledger(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<books::LedgerBook>> {
    let acct = q
        .get("account")
        .ok_or_else(|| AppError::bad_request("invalid_input", "Thiếu tài khoản."))?;
    Ok(Json(
        books::general_ledger(
            &ledger_of(&cx).await?,
            acct,
            date_q(&q, "from")?,
            date_q(&q, "to")?,
            book_opts(&q),
        )
        .await?,
    ))
}

pub(crate) async fn detail_ledger(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<books::ObjectBook>>> {
    let acct = q
        .get("account")
        .ok_or_else(|| AppError::bad_request("invalid_input", "Thiếu tài khoản."))?;
    let obj = q
        .get("object")
        .map(String::as_str)
        .filter(|s| !s.is_empty());
    Ok(Json(
        books::detail_ledger(
            &ledger_of(&cx).await?,
            acct,
            obj,
            date_q(&q, "from")?,
            date_q(&q, "to")?,
            book_opts(&q),
        )
        .await?,
    ))
}

async fn catalog(cx: &Ctx) -> Result<Catalog, AppError> {
    cx.db.rule_catalog().await
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Interim {
    No,
    Full,
    Short,
}

pub(crate) fn interim_q(q: &HashMap<String, String>) -> Result<Interim, AppError> {
    match q.get("interim").map(|v| v.trim()) {
        None | Some("" | "0" | "false") => Ok(Interim::No),
        Some("1" | "true" | "full") => Ok(Interim::Full),
        Some("short") => Ok(Interim::Short),
        Some(_) => Err(AppError::bad_request(
            "invalid_input",
            "interim chỉ nhận 1 (dạng đầy đủ) hoặc short (dạng tóm lược).",
        )),
    }
}

pub(crate) async fn run_statement_mode(
    cx: &Ctx,
    code: &str,
    from: time::Date,
    to: time::Date,
    mode: Interim,
) -> Result<statements::StatementResult, AppError> {
    let ledger = ledger_of(cx).await?;
    run_statement_on(cx, &ledger, code, from, to, mode).await
}

pub(crate) async fn run_statement_query(
    cx: &Ctx,
    code: &str,
    from: time::Date,
    to: time::Date,
    q: &HashMap<String, String>,
) -> Result<statements::StatementResult, AppError> {
    let mode = interim_q(q)?;
    let Some(doc) = q.get("fx_doc").filter(|s| !s.trim().is_empty()) else {
        return run_statement_mode(cx, code, from, to, mode).await;
    };
    let (ledger, trial) = cx
        .db
        .fx_trial_snapshot(&cx.session.actor, doc.trim())
        .await?;
    let mut r = run_statement_on(cx, &ledger, code, from, to, mode).await?;
    r.simulated = Some(format!(
        "Số liệu xem thử theo phiếu {}, ngày {:02}/{:02}/{}, chưa ghi sổ",
        trial.doc_no,
        trial.date.day(),
        u8::from(trial.date.month()),
        trial.date.year()
    ));
    Ok(r)
}

async fn run_statement_on(
    cx: &Ctx,
    ledger: &LedgerSnapshot,
    code: &str,
    from: time::Date,
    to: time::Date,
    mode: Interim,
) -> Result<statements::StatementResult, AppError> {
    let cat = &catalog(cx).await?;
    if mode != Interim::No && cat.regime != "TT99" {
        return Err(AppError::bad_request(
            "invalid_input",
            format!(
                "Chế độ kế toán {} không có mẫu báo cáo tài chính giữa niên độ (mẫu B 01a/01b-DN chỉ thuộc Thông tư 99/2025).",
                cat.regime
            ),
        ));
    }
    let r = match mode {
        Interim::No => statements::run_statement(ledger, cat, code, from, to).await?,
        Interim::Full => statements::run_interim_statement(ledger, cat, code, from, to).await?,
        Interim::Short => statements::run_interim_short(ledger, cat, code, from, to).await?,
    };
    crate::handlers_core::reviewed(cx, vab_reports::review::PACK, r).await
}

#[derive(Serialize, utoipa::ToSchema)]
pub(crate) struct StatementRunOut {
    run_id: String,
    result: statements::StatementResult,
}

#[derive(Serialize, utoipa::ToSchema)]
pub(crate) struct StatementRunGet {
    run: StatementRunInfo,
    result: statements::StatementResult,
}

pub(crate) async fn statement_preview(
    axum::Extension(cx): Cx,
    Path(code): Path<String>,
    Query(q): Q,
) -> ApiResult<Json<statements::StatementResult>> {
    let (from, to) = (date_q(&q, "from")?, date_q(&q, "to")?);
    let r = run_statement_query(&cx, &code, from, to, &q).await?;
    Ok(Json(r))
}

pub(crate) async fn statement_run(
    axum::Extension(cx): Cx,
    Path(code): Path<String>,
    Query(q): Q,
    ApiJson(b): ApiJson<RangeBody>,
) -> ApiResult<Json<StatementRunOut>> {
    if q.contains_key("fx_doc") {
        return Err(AppError::bad_request(
            "invalid_input",
            "Báo cáo thử không lưu được: ghi sổ phiếu đánh giá lại rồi lập báo cáo.",
        )
        .into());
    }
    let cat = &catalog(&cx).await?;
    let flag = |k: &str| q.get(k).is_some_and(|s| s == "1" || s == "true");
    let branch = b
        .branch
        .as_ref()
        .or_else(|| q.get("branch"))
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    let only = b.branch_only || flag("branch_only");
    let db = match branch.as_deref() {
        Some(code) => cx.db.with_branch(code, !only).await?,
        None => cx.db.clone(),
    };
    let (f, t) = (
        parse_date(&b.from).map_err(AppError::from)?,
        parse_date(&b.to).map_err(AppError::from)?,
    );
    let snap = db.ledger_snapshot_for(&cx.session.actor).await?;
    let r = statements::run_statement(&snap, cat, &code, f, t).await?;
    drop(snap);
    let json = serde_json::to_string(&r).map_err(AppError::internal)?;
    let mut params = json!({ "from": b.from, "to": b.to });
    if let Some(code) = db.branch_scope().map(|s| s.code.clone()) {
        params["branch"] = json!(code);
        params["branch_only"] = json!(only);
    }
    if db.limited_to().is_some() {
        params["branches"] = json!(db.branches_shown().await?);
    }
    let params = params.to_string();
    let actor = &cx.session.actor;
    let run_id = cx
        .db
        .save_statement_run(
            actor.user_id,
            &actor.username,
            &code,
            &params,
            &cat.version,
            &json,
        )
        .await?;
    Ok(Json(StatementRunOut { run_id, result: r }))
}

pub(crate) async fn statement_runs(
    axum::Extension(cx): Cx,
    Query(q): Query<HashMap<String, String>>,
) -> ApiResult<Json<Vec<vab_app::reports::StatementRunInfo>>> {
    let code = q
        .get("code")
        .map(|s| s.trim().to_uppercase())
        .filter(|s| !s.is_empty());
    let all = cx.db.list_statement_runs().await?;
    Ok(Json(
        all.into_iter()
            .filter(|r| code.as_deref().is_none_or(|c| r.code == c))
            .collect(),
    ))
}

pub(crate) async fn statement_run_get(
    axum::Extension(cx): Cx,
    Path(rid): Path<String>,
) -> ApiResult<Json<StatementRunGet>> {
    let (info, values) = cx.db.get_statement_run(&rid).await?;
    let result: statements::StatementResult =
        serde_json::from_str(&values).map_err(AppError::internal)?;
    Ok(Json(StatementRunGet { run: info, result }))
}

pub(crate) fn dimension_q(
    q: &HashMap<String, String>,
) -> Result<(vab_domain::DimKind, String), AppError> {
    let kind = q
        .get("kind")
        .ok_or_else(|| AppError::bad_request("invalid_dimension", "Thiếu loại chiều."))?;
    let kind = vab_domain::DimKind::parse(kind)
        .map_err(|_| AppError::bad_request("invalid_dimension", "Loại chiều không hợp lệ."))?;
    let prefix = q.get("prefix").cloned().unwrap_or_default();
    Ok((kind, prefix))
}

pub(crate) async fn by_dimension(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<vab_reports::dimension::DimensionReport>> {
    let (kind, prefix) = dimension_q(&q)?;
    Ok(Json(
        vab_reports::dimension::by_dimension(
            &ledger_of(&cx).await?,
            kind,
            &prefix,
            date_q(&q, "from")?,
            date_q(&q, "to")?,
        )
        .await?,
    ))
}
