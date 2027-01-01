use crate::handlers_core::date_q;
use crate::{ApiJson, ApiResult, Ctx};
use axum::Json;
use axum::extract::{Path, Query};
use std::collections::HashMap;
use vab_app::assets::AssetRunInput;
use vab_app::deferred::*;
use vab_app::stock::StockCancelInput;

type Cx = axum::Extension<Ctx>;
type Q = Query<HashMap<String, String>>;

pub(crate) async fn list(axum::Extension(cx): Cx) -> ApiResult<Json<Vec<DeferredRevenue>>> {
    Ok(Json(
        cx.db
            .deferred()
            .list_deferred_revenues(&cx.session.actor)
            .await?,
    ))
}

pub(crate) async fn get(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
) -> ApiResult<Json<DeferredRevenue>> {
    Ok(Json(
        cx.db
            .deferred()
            .deferred_revenue(&cx.session.actor, id)
            .await?,
    ))
}

pub(crate) async fn create(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<DeferredRevenueInput>,
) -> ApiResult<Json<DeferredRevenue>> {
    Ok(Json(
        cx.db
            .deferred()
            .create_deferred_revenue(&cx.session.actor, &b)
            .await?,
    ))
}

pub(crate) async fn update(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
    ApiJson(b): ApiJson<DeferredRevenueInput>,
) -> ApiResult<Json<DeferredRevenue>> {
    Ok(Json(
        cx.db
            .deferred()
            .update_deferred_revenue(&cx.session.actor, id, &b)
            .await?,
    ))
}

pub(crate) async fn status(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
    ApiJson(b): ApiJson<DeferredStatusInput>,
) -> ApiResult<Json<DeferredRevenue>> {
    Ok(Json(
        cx.db
            .deferred()
            .set_deferred_status(&cx.session.actor, id, &b)
            .await?,
    ))
}

pub(crate) async fn remove(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
) -> ApiResult<Json<crate::OkOut>> {
    cx.db
        .deferred()
        .delete_deferred_revenue(&cx.session.actor, id)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}

pub(crate) async fn run_preview(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<DeferredRunView>> {
    let m = q.get("month").map(String::as_str).unwrap_or_default();
    Ok(Json(
        cx.db
            .deferred()
            .deferred_run_preview(&cx.session.actor, m)
            .await?,
    ))
}

pub(crate) async fn run_post(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<AssetRunInput>,
) -> ApiResult<Json<DeferredRunView>> {
    Ok(Json(
        cx.db
            .deferred()
            .deferred_run_post(&cx.session.actor, &b.month)
            .await?,
    ))
}

pub(crate) async fn runs(axum::Extension(cx): Cx) -> ApiResult<Json<Vec<DeferredRunRecord>>> {
    Ok(Json(
        cx.db.deferred().deferred_runs(&cx.session.actor).await?,
    ))
}

pub(crate) async fn run_cancel(
    axum::Extension(cx): Cx,
    Path(month): Path<String>,
    ApiJson(b): ApiJson<StockCancelInput>,
) -> ApiResult<Json<crate::OkOut>> {
    cx.db
        .deferred()
        .deferred_run_cancel(&cx.session.actor, &month, &b)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}

pub(crate) async fn check(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<DeferredCheck>>> {
    let as_of = date_q(&q, "as_of")?;
    Ok(Json(
        cx.db
            .deferred()
            .deferred_check(&cx.session.actor, as_of)
            .await?,
    ))
}
