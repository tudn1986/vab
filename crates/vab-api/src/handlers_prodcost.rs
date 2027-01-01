use crate::{ApiJson, ApiResult, Ctx};
use axum::Json;
use axum::extract::{Path, Query};
use std::collections::HashMap;
use vab_app::AppError;
use vab_app::prodcost::ProdCostInput;
use vab_app::stock::StockCancelInput;

type Cx = axum::Extension<Ctx>;
type Q = Query<HashMap<String, String>>;

pub(crate) async fn preview(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<ProdCostInput>,
) -> ApiResult<Json<vab_app::prodcost::ProdCostView>> {
    Ok(Json(
        cx.db
            .prodcost()
            .prodcost_preview(&cx.session.actor, &b)
            .await?,
    ))
}

pub(crate) async fn runs(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<vab_app::prodcost::ProdCostView>>> {
    let year = q
        .get("year")
        .and_then(|y| y.parse().ok())
        .ok_or_else(|| AppError::bad_request("invalid_input", "Phải chọn năm."))?;
    Ok(Json(
        cx.db
            .prodcost()
            .prodcost_runs(&cx.session.actor, year)
            .await?,
    ))
}

pub(crate) async fn post_run(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<ProdCostInput>,
) -> ApiResult<Json<vab_app::prodcost::ProdCostView>> {
    Ok(Json(
        cx.db
            .prodcost()
            .prodcost_post(&cx.session.actor, &b)
            .await?,
    ))
}

pub(crate) async fn cancel_run(
    axum::Extension(cx): Cx,
    Path(id): Path<String>,
    ApiJson(b): ApiJson<StockCancelInput>,
) -> ApiResult<Json<vab_app::prodcost::ProdCostView>> {
    let id: i64 = id
        .parse()
        .map_err(|_| AppError::bad_request("invalid_input", "Mã không hợp lệ."))?;
    Ok(Json(
        cx.db
            .prodcost()
            .prodcost_cancel(&cx.session.actor, id, &b)
            .await?,
    ))
}
