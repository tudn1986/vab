use crate::handlers_core::date_q;
use crate::{ApiJson, ApiResult, Ctx};
use axum::Json;
use axum::extract::{Path, Query};
use std::collections::HashMap;
use vab_app::AppError;
use vab_app::loans::*;

type Cx = axum::Extension<Ctx>;
type Q = Query<HashMap<String, String>>;

fn as_of(q: &HashMap<String, String>) -> Result<time::Date, AppError> {
    if q.get("as_of").is_some_and(|s| !s.trim().is_empty()) {
        date_q(q, "as_of")
    } else {
        Ok(vab_domain::dates::business_today())
    }
}

pub(crate) async fn list(axum::Extension(cx): Cx, Query(q): Q) -> ApiResult<Json<LoanTermView>> {
    let d = as_of(&q)?;
    Ok(Json(cx.db.loans().list_loans(&cx.session.actor, d).await?))
}

pub(crate) async fn get(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
    Query(q): Q,
) -> ApiResult<Json<LoanContract>> {
    let d = as_of(&q)?;
    Ok(Json(cx.db.loans().loan(&cx.session.actor, id, d).await?))
}

pub(crate) async fn create(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<LoanInput>,
) -> ApiResult<Json<LoanContract>> {
    Ok(Json(
        cx.db.loans().create_loan(&cx.session.actor, &b).await?,
    ))
}

pub(crate) async fn update(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
    ApiJson(b): ApiJson<LoanInput>,
) -> ApiResult<Json<LoanContract>> {
    Ok(Json(
        cx.db.loans().update_loan(&cx.session.actor, id, &b).await?,
    ))
}

pub(crate) async fn status(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
    ApiJson(b): ApiJson<LoanStatusInput>,
) -> ApiResult<Json<LoanContract>> {
    Ok(Json(
        cx.db
            .loans()
            .set_loan_status(&cx.session.actor, id, &b)
            .await?,
    ))
}

pub(crate) async fn remove(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
) -> ApiResult<Json<crate::OkOut>> {
    cx.db.loans().delete_loan(&cx.session.actor, id).await?;
    Ok(Json(crate::OkOut { ok: true }))
}

pub(crate) async fn interest_preview(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<LoanInterestLine>>> {
    let (from, to) = (date_q(&q, "from")?, date_q(&q, "to")?);
    Ok(Json(
        cx.db
            .loans()
            .loan_interest_preview(&cx.session.actor, from, to)
            .await?,
    ))
}

pub(crate) async fn post_interest(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<LoanInterestInput>,
) -> ApiResult<Json<Vec<LoanInterestView>>> {
    Ok(Json(
        cx.db
            .loans()
            .post_loan_interest(&cx.session.actor, &b)
            .await?,
    ))
}

pub(crate) async fn cancel_interest(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
    ApiJson(b): ApiJson<LoanCancelInput>,
) -> ApiResult<Json<crate::OkOut>> {
    cx.db
        .loans()
        .cancel_loan_interest(&cx.session.actor, id, &b)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}

pub(crate) async fn history(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
) -> ApiResult<Json<LoanHistory>> {
    Ok(Json(
        cx.db.loans().loan_history(&cx.session.actor, id).await?,
    ))
}

pub(crate) async fn create_voucher(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
    ApiJson(b): ApiJson<LoanVoucherInput>,
) -> ApiResult<Json<LoanVoucherView>> {
    Ok(Json(
        cx.db
            .loans()
            .create_loan_voucher(&cx.session.actor, id, &b)
            .await?,
    ))
}

pub(crate) async fn cancel_voucher(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
    ApiJson(b): ApiJson<LoanCancelInput>,
) -> ApiResult<Json<crate::OkOut>> {
    cx.db
        .loans()
        .cancel_loan_voucher(&cx.session.actor, id, &b)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}
