use crate::{ApiJson, ApiResult, Ctx};
use axum::Json;
use axum::extract::{Path, Query};
use std::collections::HashMap;
use vab_app::production::*;

type Cx = axum::Extension<Ctx>;

pub(crate) async fn list_production_orders(
    axum::Extension(cx): Cx,
    Query(q): Query<HashMap<String, String>>,
) -> ApiResult<Json<Vec<ProductionOrder>>> {
    let status = q
        .get("status")
        .map(String::as_str)
        .filter(|s| !s.is_empty());
    Ok(Json(
        cx.db
            .production()
            .list_production_orders(&cx.session.actor, status)
            .await?,
    ))
}

pub(crate) async fn production_order(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
) -> ApiResult<Json<ProductionOrder>> {
    Ok(Json(
        cx.db
            .production()
            .production_order(&cx.session.actor, id)
            .await?,
    ))
}

pub(crate) async fn create_production_order(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<ProductionOrderInput>,
) -> ApiResult<Json<ProductionOrder>> {
    Ok(Json(
        cx.db
            .production()
            .create_production_order(&cx.session.actor, &b)
            .await?,
    ))
}

pub(crate) async fn update_production_order(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
    ApiJson(b): ApiJson<ProductionOrderInput>,
) -> ApiResult<Json<ProductionOrder>> {
    Ok(Json(
        cx.db
            .production()
            .update_production_order(&cx.session.actor, id, &b)
            .await?,
    ))
}

pub(crate) async fn set_production_status(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
    ApiJson(b): ApiJson<ProductionStatusInput>,
) -> ApiResult<Json<ProductionOrder>> {
    Ok(Json(
        cx.db
            .production()
            .set_production_status(&cx.session.actor, id, &b)
            .await?,
    ))
}

pub(crate) async fn opening_wip(axum::Extension(cx): Cx) -> ApiResult<Json<OpeningWip>> {
    Ok(Json(
        cx.db.production().opening_wip(&cx.session.actor).await?,
    ))
}

#[derive(serde::Deserialize, utoipa::ToSchema)]
pub(crate) struct OpeningWipSaveInput {
    #[serde(flatten)]
    wip: OpeningWipInput,
    #[serde(default)]
    reason: Option<String>,
}

pub(crate) async fn set_opening_wip(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<OpeningWipSaveInput>,
) -> ApiResult<Json<OpeningWip>> {
    Ok(Json(
        cx.db
            .production()
            .set_opening_wip_checked(&cx.session.actor, &b.wip, b.reason.as_deref())
            .await?,
    ))
}
