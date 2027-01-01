use crate::{ApiJson, ApiResult, Ctx};
use axum::Json;
use axum::extract::{Path, Query};
use std::collections::HashMap;
use time::Date;
use vab_app::AppError;
use vab_app::overhead::{OverheadInput, OverheadSource, OverheadView};
use vab_app::stagecost::{StageRouteInput, StageRouteView, StageRunInput, StageRunView};
use vab_app::stock::StockCancelInput;
use vab_domain::dates::parse_date;

type Cx = axum::Extension<Ctx>;
type Q = Query<HashMap<String, String>>;

fn day(q: &HashMap<String, String>, key: &str) -> Result<Date, AppError> {
    let s = q
        .get(key)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::bad_request("invalid_input", "Phải chọn từ ngày và đến ngày."))?;
    parse_date(s).map_err(AppError::from)
}

fn number<T: std::str::FromStr>(
    q: &HashMap<String, String>,
    key: &str,
    message: &str,
) -> Result<T, AppError> {
    q.get(key)
        .and_then(|s| s.trim().parse().ok())
        .ok_or_else(|| AppError::bad_request("invalid_input", message))
}

pub(crate) async fn overhead_sources(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<OverheadSource>>> {
    let (from, to) = (day(&q, "from")?, day(&q, "to")?);
    Ok(Json(
        cx.db
            .overheads()
            .overhead_sources(&cx.session.actor, from, to)
            .await?,
    ))
}

pub(crate) async fn overhead_preview(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<OverheadInput>,
) -> ApiResult<Json<OverheadView>> {
    Ok(Json(
        cx.db
            .overheads()
            .overhead_preview(&cx.session.actor, &b)
            .await?,
    ))
}

pub(crate) async fn overhead_runs(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<OverheadView>>> {
    let year = number(&q, "year", "Phải chọn năm (year).")?;
    Ok(Json(
        cx.db
            .overheads()
            .overhead_runs(&cx.session.actor, year)
            .await?,
    ))
}

pub(crate) async fn overhead_post(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<OverheadInput>,
) -> ApiResult<Json<OverheadView>> {
    Ok(Json(
        cx.db
            .overheads()
            .overhead_post(&cx.session.actor, &b)
            .await?,
    ))
}

pub(crate) async fn overhead_cancel(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
    ApiJson(b): ApiJson<StockCancelInput>,
) -> ApiResult<Json<OverheadView>> {
    Ok(Json(
        cx.db
            .overheads()
            .overhead_cancel(&cx.session.actor, id, &b)
            .await?,
    ))
}

pub(crate) async fn routes(axum::Extension(cx): Cx) -> ApiResult<Json<Vec<StageRouteView>>> {
    Ok(Json(
        cx.db
            .stagecosts()
            .list_stage_routes(&cx.session.actor)
            .await?,
    ))
}

pub(crate) async fn create_route(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<StageRouteInput>,
) -> ApiResult<Json<StageRouteView>> {
    Ok(Json(
        cx.db
            .stagecosts()
            .create_stage_route(&cx.session.actor, &b)
            .await?,
    ))
}

pub(crate) async fn update_route(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
    ApiJson(b): ApiJson<StageRouteInput>,
) -> ApiResult<Json<StageRouteView>> {
    Ok(Json(
        cx.db
            .stagecosts()
            .update_stage_route(&cx.session.actor, id, &b)
            .await?,
    ))
}

pub(crate) async fn delete_route(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
) -> ApiResult<Json<crate::OkOut>> {
    cx.db
        .stagecosts()
        .delete_stage_route(&cx.session.actor, id)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}

pub(crate) async fn runs(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<StageRunView>>> {
    let route = number(&q, "route", "Phải chọn quy trình (route).")?;
    Ok(Json(
        cx.db
            .stagecosts()
            .stage_runs(&cx.session.actor, route)
            .await?,
    ))
}

pub(crate) async fn preview(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<StageRunInput>,
) -> ApiResult<Json<StageRunView>> {
    Ok(Json(
        cx.db
            .stagecosts()
            .stage_preview(&cx.session.actor, &b)
            .await?,
    ))
}

pub(crate) async fn post_run(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<StageRunInput>,
) -> ApiResult<Json<StageRunView>> {
    Ok(Json(
        cx.db.stagecosts().stage_post(&cx.session.actor, &b).await?,
    ))
}

pub(crate) async fn cancel_run(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
    ApiJson(b): ApiJson<StockCancelInput>,
) -> ApiResult<Json<StageRunView>> {
    Ok(Json(
        cx.db
            .stagecosts()
            .stage_cancel(&cx.session.actor, id, &b)
            .await?,
    ))
}
