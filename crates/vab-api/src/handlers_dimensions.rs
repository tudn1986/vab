use crate::handlers_core::{ActiveBody, id};
use crate::{ApiJson, ApiResult, Ctx};
use axum::Json;
use axum::extract::{Path, Query};
use std::collections::HashMap;
use vab_app::AppError;
use vab_app::dimensions::{DimensionValue, NewDimensionInput, UpdateDimensionInput};
use vab_domain::{DimId, DimKind};

type Cx = axum::Extension<Ctx>;
type Q = Query<HashMap<String, String>>;

pub(crate) async fn list_dimensions(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<DimensionValue>>> {
    let kind =
        match q.get("kind").map(String::as_str).filter(|s| !s.is_empty()) {
            None => None,
            Some(k) => Some(DimKind::parse(k).map_err(|_| {
                AppError::bad_request("invalid_dimension", "Loại chiều không hợp lệ")
            })?),
        };
    Ok(Json(
        cx.db
            .dimensions()
            .list_dimensions(&cx.session.actor, kind)
            .await?,
    ))
}

pub(crate) async fn add_dimension(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<NewDimensionInput>,
) -> ApiResult<Json<DimensionValue>> {
    Ok(Json(
        cx.db
            .dimensions()
            .add_dimension(&cx.session.actor, &b)
            .await?,
    ))
}

pub(crate) async fn update_dimension(
    axum::Extension(cx): Cx,
    Path(did): Path<String>,
    ApiJson(b): ApiJson<UpdateDimensionInput>,
) -> ApiResult<Json<DimensionValue>> {
    let did: DimId = id(&did)?;
    Ok(Json(
        cx.db
            .dimensions()
            .update_dimension(&cx.session.actor, did, &b)
            .await?,
    ))
}

pub(crate) async fn set_dimension_active(
    axum::Extension(cx): Cx,
    Path(did): Path<String>,
    ApiJson(b): ApiJson<ActiveBody>,
) -> ApiResult<Json<crate::OkOut>> {
    let did: DimId = id(&did)?;
    cx.db
        .dimensions()
        .set_dimension_active(&cx.session.actor, did, b.active)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}
