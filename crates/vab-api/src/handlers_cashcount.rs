use crate::handlers_core::date_q;
use crate::{ApiJson, ApiResult, Ctx};
use axum::Json;
use axum::extract::{Path, Query};
use std::collections::HashMap;
use vab_app::AppError;
use vab_app::cashcount::{CashBookBalance, CashCancelInput, CashCountInput, CashCountView};
use vab_domain::dates::parse_date;
use vab_reports::cashbook::CashBook;

type Cx = axum::Extension<Ctx>;
type Q = Query<HashMap<String, String>>;

fn opt_date_q(q: &HashMap<String, String>, key: &str) -> Result<Option<time::Date>, AppError> {
    match q.get(key).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(s) => parse_date(s).map(Some).map_err(AppError::from),
    }
}

pub(crate) async fn list_cash_counts(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<CashCountView>>> {
    Ok(Json(
        cx.db
            .cash_counts()
            .list_cash_counts(
                &cx.session.actor,
                opt_date_q(&q, "from")?,
                opt_date_q(&q, "to")?,
            )
            .await?,
    ))
}

pub(crate) async fn get_cash_count(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
) -> ApiResult<Json<CashCountView>> {
    Ok(Json(
        cx.db
            .cash_counts()
            .get_cash_count(&cx.session.actor, id)
            .await?,
    ))
}

pub(crate) async fn cash_book_balance(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<CashBookBalance>> {
    let gl = q.get("gl_account").map(String::as_str).unwrap_or_default();
    Ok(Json(
        cx.db
            .cash_counts()
            .cash_book_balance(&cx.session.actor, gl, date_q(&q, "date")?)
            .await?,
    ))
}

pub(crate) async fn add_cash_count(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<CashCountInput>,
) -> ApiResult<Json<CashCountView>> {
    Ok(Json(
        cx.db
            .cash_counts()
            .add_cash_count(&cx.session.actor, &b)
            .await?,
    ))
}

pub(crate) async fn update_cash_count(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
    ApiJson(b): ApiJson<CashCountInput>,
) -> ApiResult<Json<CashCountView>> {
    Ok(Json(
        cx.db
            .cash_counts()
            .update_cash_count(&cx.session.actor, id, &b)
            .await?,
    ))
}

pub(crate) async fn confirm_cash_count(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
) -> ApiResult<Json<CashCountView>> {
    Ok(Json(
        cx.db
            .cash_counts()
            .confirm_cash_count(&cx.session.actor, id)
            .await?,
    ))
}

pub(crate) async fn cancel_cash_count(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
    ApiJson(b): ApiJson<CashCancelInput>,
) -> ApiResult<Json<CashCountView>> {
    Ok(Json(
        cx.db
            .cash_counts()
            .cancel_cash_count(&cx.session.actor, id, &b)
            .await?,
    ))
}

pub(crate) async fn export_cash_count(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
) -> Result<axum::response::Response, crate::ApiError> {
    use axum::http::header;
    use axum::response::IntoResponse;
    let v = cx
        .db
        .cash_counts()
        .get_cash_count(&cx.session.actor, id)
        .await?;
    let c = cx.db.company().await?;
    let head = vab_reports::export::Header {
        company: c.name,
        address: c.address,
        tax_code: c.tax_code,
        form: "Mẫu số 08a-TT (bản nháp, chờ kế toán trưởng)".into(),
        title: "BIÊN BẢN KIỂM KÊ QUỸ".into(),
        period: format!("Ngày {}", v.date),
    };
    let bytes = vab_reports::export::cash_count_xlsx(&head, &v)?;
    let disp = format!("attachment; filename=\"kiem-ke-quy-{}.xlsx\"", v.count_no);
    Ok((
        [
            (
                header::CONTENT_TYPE,
                "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet".to_owned(),
            ),
            (header::CONTENT_DISPOSITION, disp),
        ],
        bytes,
    )
        .into_response())
}

fn gl_q(q: &HashMap<String, String>) -> Result<String, AppError> {
    q.get("gl_account")
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::bad_request("invalid_input", "Thiếu tài khoản quỹ (gl_account)."))
}

pub(crate) async fn cash_book(axum::Extension(cx): Cx, Query(q): Q) -> ApiResult<Json<CashBook>> {
    Ok(Json(
        vab_reports::cashbook::cash_book(
            &crate::handlers_books::ledger_of(&cx).await?,
            &gl_q(&q)?,
            date_q(&q, "from")?,
            date_q(&q, "to")?,
            crate::handlers_books::book_opts(&q),
        )
        .await?,
    ))
}

pub(crate) async fn cash_book_xlsx(
    cx: &Ctx,
    q: &HashMap<String, String>,
    head: &vab_reports::export::Header,
    from: time::Date,
    to: time::Date,
) -> Result<Vec<u8>, AppError> {
    let gl = gl_q(q)?;
    let rep = vab_reports::cashbook::cash_book(
        &crate::handlers_books::ledger_of(cx).await?,
        &gl,
        from,
        to,
        crate::handlers_books::book_opts(q),
    )
    .await?;
    vab_reports::export::cash_book_xlsx(head, &rep)
}
