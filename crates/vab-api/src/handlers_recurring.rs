use crate::{ApiJson, ApiResult, Ctx};
use axum::Json;
use axum::extract::{Path, Query};
use std::collections::HashMap;
use vab_app::AppError;
use vab_app::recurring::{
    RecurringFromVoucher, RecurringInput, RecurringInvoiceInput, RecurringRunInput,
};

type Cx = axum::Extension<Ctx>;
type Q = Query<HashMap<String, String>>;

fn num(s: &str) -> Result<i64, AppError> {
    s.parse().map_err(|_| {
        AppError::bad_request("invalid_input", "Mã mẫu chứng từ định kỳ không hợp lệ.")
    })
}

pub(crate) async fn list(
    axum::Extension(cx): Cx,
) -> ApiResult<Json<Vec<vab_app::recurring::RecurringView>>> {
    Ok(Json(
        cx.db.recurring().list_recurring(&cx.session.actor).await?,
    ))
}

pub(crate) async fn due(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<vab_app::recurring::RecurringDueView>>> {
    let month = q
        .get("month")
        .map(String::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::bad_request("invalid_input", "Thiếu tham số month."))?;
    Ok(Json(
        cx.db
            .recurring()
            .recurring_due(&cx.session.actor, month)
            .await?,
    ))
}

pub(crate) async fn create(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<RecurringInput>,
) -> ApiResult<Json<vab_app::recurring::RecurringView>> {
    Ok(Json(
        cx.db
            .recurring()
            .create_recurring(&cx.session.actor, &b)
            .await?,
    ))
}

pub(crate) async fn from_voucher(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<RecurringFromVoucher>,
) -> ApiResult<Json<vab_app::recurring::RecurringView>> {
    Ok(Json(
        cx.db
            .recurring()
            .create_recurring_from_voucher(&cx.session.actor, &b)
            .await?,
    ))
}

pub(crate) async fn update(
    axum::Extension(cx): Cx,
    Path(id): Path<String>,
    ApiJson(b): ApiJson<RecurringInput>,
) -> ApiResult<Json<vab_app::recurring::RecurringView>> {
    Ok(Json(
        cx.db
            .recurring()
            .update_recurring(&cx.session.actor, num(&id)?, &b)
            .await?,
    ))
}

pub(crate) async fn remove(
    axum::Extension(cx): Cx,
    Path(id): Path<String>,
) -> ApiResult<Json<crate::OkOut>> {
    cx.db
        .recurring()
        .delete_recurring(&cx.session.actor, num(&id)?)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}

pub(crate) async fn run(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<RecurringRunInput>,
) -> ApiResult<Json<vab_app::recurring::RecurringRunView>> {
    Ok(Json(
        cx.db
            .recurring()
            .recurring_run(&cx.session.actor, &b)
            .await?,
    ))
}

pub(crate) async fn add_invoice(
    axum::Extension(cx): Cx,
    Path(id): Path<String>,
    ApiJson(b): ApiJson<RecurringInvoiceInput>,
) -> ApiResult<Json<vab_app::recurring::RecurringRunItem>> {
    Ok(Json(
        cx.db
            .recurring()
            .recurring_add_invoice(&cx.session.actor, num(&id)?, &b)
            .await?,
    ))
}
