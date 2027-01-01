use crate::handlers_taxreturn::tndn03_form;
use crate::{ApiJson, ApiResult, Ctx};
use axum::Json;
use axum::extract::{Path, Query};
use std::collections::HashMap;
use vab_app::AppError;
use vab_app::cit::{CitAdjustmentInput, CitRunInput, CitSetting};
use vab_app::stock::StockCancelInput;

type Cx = axum::Extension<Ctx>;
type Q = Query<HashMap<String, String>>;

fn num(s: &str) -> Result<i64, AppError> {
    s.parse()
        .map_err(|_| AppError::bad_request("invalid_input", "Mã không hợp lệ."))
}

fn year_q(q: &HashMap<String, String>) -> Result<i32, AppError> {
    q.get("year")
        .and_then(|y| y.parse().ok())
        .ok_or_else(|| AppError::bad_request("invalid_input", "Phải chọn năm."))
}

pub(crate) async fn get_setting(
    axum::Extension(cx): Cx,
) -> ApiResult<Json<vab_app::cit::CitSetting>> {
    Ok(Json(cx.db.cit().cit_setting(&cx.session.actor).await?))
}

pub(crate) async fn put_setting(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<CitSetting>,
) -> ApiResult<Json<vab_app::cit::CitSetting>> {
    Ok(Json(
        cx.db.cit().set_cit_setting(&cx.session.actor, &b).await?,
    ))
}

pub(crate) async fn adjustments(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<vab_app::cit::CitAdjustmentView>>> {
    Ok(Json(
        cx.db
            .cit()
            .cit_adjustments(&cx.session.actor, year_q(&q)?)
            .await?,
    ))
}

pub(crate) async fn add_adjustment(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<CitAdjustmentInput>,
) -> ApiResult<Json<vab_app::cit::CitAdjustmentView>> {
    Ok(Json(
        cx.db
            .cit()
            .add_cit_adjustment(&cx.session.actor, &b)
            .await?,
    ))
}

pub(crate) async fn delete_adjustment(
    axum::Extension(cx): Cx,
    Path(id): Path<String>,
) -> ApiResult<Json<crate::OkOut>> {
    cx.db
        .cit()
        .delete_cit_adjustment(&cx.session.actor, num(&id)?)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}

pub(crate) async fn preview(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<CitRunInput>,
) -> ApiResult<Json<vab_app::cit::CitRunView>> {
    Ok(Json(cx.db.cit().cit_preview(&cx.session.actor, &b).await?))
}

pub(crate) async fn runs(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<vab_app::cit::CitRunView>>> {
    Ok(Json(
        cx.db.cit().cit_runs(&cx.session.actor, year_q(&q)?).await?,
    ))
}

pub(crate) async fn post_run(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<CitRunInput>,
) -> ApiResult<Json<vab_app::cit::CitRunView>> {
    Ok(Json(cx.db.cit().cit_post(&cx.session.actor, &b).await?))
}

pub(crate) async fn cancel_run(
    axum::Extension(cx): Cx,
    Path(id): Path<String>,
    ApiJson(b): ApiJson<StockCancelInput>,
) -> ApiResult<Json<vab_app::cit::CitRunView>> {
    Ok(Json(
        cx.db
            .cit()
            .cit_cancel(&cx.session.actor, num(&id)?, &b)
            .await?,
    ))
}

pub(crate) async fn return_03tndn(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<vab_reports::tndn03::Tndn03Form>> {
    let year = year_q(&q)?;
    let inp = cx
        .db
        .cit()
        .cit_return_inputs(&cx.session.actor, year)
        .await?;
    Ok(Json(tndn03_form(&cx, &inp, &q).await?))
}
