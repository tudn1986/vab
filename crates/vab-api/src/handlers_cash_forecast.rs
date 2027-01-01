use crate::handlers_core::date_q;
use crate::{ApiJson, ApiResult, Ctx};
use axum::Json;
use axum::extract::{Path, Query};
use std::collections::HashMap;
use vab_app::AppError;
use vab_app::cash_forecast::*;

type Cx = axum::Extension<Ctx>;
type Q = Query<HashMap<String, String>>;

pub(crate) async fn view(axum::Extension(cx): Cx, Query(q): Q) -> ApiResult<Json<CashForecast>> {
    let as_of = if q.get("as_of").is_some_and(|s| !s.trim().is_empty()) {
        date_q(&q, "as_of")?
    } else {
        vab_domain::dates::business_today()
    };
    let step = q.get("step").map_or("week", String::as_str);
    let count = match q.get("count").map(|s| s.trim()).filter(|s| !s.is_empty()) {
        Some(s) => s
            .parse()
            .map_err(|_| AppError::bad_request("invalid_input", "Số kỳ dự báo không hợp lệ."))?,
        None if step == "month" => 6,
        None => 8,
    };
    let overdue = q.get("overdue").is_some_and(|s| s == "1" || s == "true");
    Ok(Json(
        cx.db
            .cash_forecasts()
            .cash_forecast(&cx.session.actor, as_of, step, count, overdue)
            .await?,
    ))
}

pub(crate) async fn plans(axum::Extension(cx): Cx) -> ApiResult<Json<Vec<CashPlanView>>> {
    Ok(Json(
        cx.db
            .cash_forecasts()
            .list_cash_plans(&cx.session.actor)
            .await?,
    ))
}

pub(crate) async fn create_plan(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<CashPlanInput>,
) -> ApiResult<Json<CashPlanView>> {
    Ok(Json(
        cx.db
            .cash_forecasts()
            .create_cash_plan(&cx.session.actor, &b)
            .await?,
    ))
}

pub(crate) async fn update_plan(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
    ApiJson(b): ApiJson<CashPlanInput>,
) -> ApiResult<Json<CashPlanView>> {
    Ok(Json(
        cx.db
            .cash_forecasts()
            .update_cash_plan(&cx.session.actor, id, &b)
            .await?,
    ))
}

pub(crate) async fn delete_plan(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
) -> ApiResult<Json<crate::OkOut>> {
    cx.db
        .cash_forecasts()
        .delete_cash_plan(&cx.session.actor, id)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}
