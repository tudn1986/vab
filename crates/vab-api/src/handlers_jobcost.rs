use crate::{ApiJson, ApiResult, Ctx};
use axum::Json;
use axum::extract::{Path, Query};
use std::collections::HashMap;
use vab_app::AppError;
use vab_app::jobcost::{JobCostInput, JobCostSummary, JobCostView};
use vab_app::stock::StockCancelInput;
use vab_domain::dates::parse_date;

type Cx = axum::Extension<Ctx>;
type Q = Query<HashMap<String, String>>;

pub(crate) async fn summary(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<JobCostSummary>> {
    let kind = q
        .get("kind")
        .map(String::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or("project");
    let to = q
        .get("to")
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::bad_request("invalid_input", "Phải chọn ngày chốt (to)."))?;
    let to = parse_date(to).map_err(AppError::from)?;
    Ok(Json(
        cx.db
            .jobcost()
            .jobcost_summary(&cx.session.actor, kind, to)
            .await?,
    ))
}

pub(crate) async fn preview(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<JobCostInput>,
) -> ApiResult<Json<JobCostView>> {
    Ok(Json(
        cx.db
            .jobcost()
            .jobcost_preview(&cx.session.actor, &b)
            .await?,
    ))
}

pub(crate) async fn runs(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<JobCostView>>> {
    let opt = |k: &str| q.get(k).map(String::as_str).filter(|s| !s.is_empty());
    Ok(Json(
        cx.db
            .jobcost()
            .jobcost_runs(&cx.session.actor, opt("kind"), opt("code"))
            .await?,
    ))
}

pub(crate) async fn post_run(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<JobCostInput>,
) -> ApiResult<Json<JobCostView>> {
    Ok(Json(
        cx.db.jobcost().jobcost_post(&cx.session.actor, &b).await?,
    ))
}

pub(crate) async fn cancel_run(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
    ApiJson(b): ApiJson<StockCancelInput>,
) -> ApiResult<Json<JobCostView>> {
    Ok(Json(
        cx.db
            .jobcost()
            .jobcost_cancel(&cx.session.actor, id, &b)
            .await?,
    ))
}
