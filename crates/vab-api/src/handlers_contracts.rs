use crate::handlers_core::{date_q, id};
use crate::{ApiJson, ApiResult, Ctx};
use axum::Json;
use axum::extract::{Path, Query};
use std::collections::HashMap;
use vab_app::AppError;
use vab_app::contracts::*;
use vab_domain::DimId;

type Cx = axum::Extension<Ctx>;
type Q = Query<HashMap<String, String>>;

fn as_of(q: &HashMap<String, String>) -> Result<time::Date, AppError> {
    if q.get("as_of").is_some_and(|s| !s.trim().is_empty()) {
        date_q(q, "as_of")
    } else {
        Ok(vab_domain::dates::business_today())
    }
}

pub(crate) async fn sale_list(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<ContractListView>> {
    let d = as_of(&q)?;
    Ok(Json(
        cx.db
            .contracts()
            .sale_contracts(&cx.session.actor, d)
            .await?,
    ))
}

pub(crate) async fn sale_get(
    axum::Extension(cx): Cx,
    Path(did): Path<String>,
    Query(q): Q,
) -> ApiResult<Json<Contract>> {
    let did: DimId = id(&did)?;
    let d = as_of(&q)?;
    Ok(Json(
        cx.db
            .contracts()
            .sale_contract(&cx.session.actor, did, d)
            .await?,
    ))
}

pub(crate) async fn sale_create(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<ContractInput>,
) -> ApiResult<Json<Contract>> {
    Ok(Json(
        cx.db
            .contracts()
            .create_sale_contract(&cx.session.actor, &b)
            .await?,
    ))
}

pub(crate) async fn sale_update(
    axum::Extension(cx): Cx,
    Path(did): Path<String>,
    ApiJson(b): ApiJson<ContractInput>,
) -> ApiResult<Json<Contract>> {
    let did: DimId = id(&did)?;
    Ok(Json(
        cx.db
            .contracts()
            .update_sale_contract(&cx.session.actor, did, &b)
            .await?,
    ))
}

pub(crate) async fn sale_status(
    axum::Extension(cx): Cx,
    Path(did): Path<String>,
    ApiJson(b): ApiJson<ContractStatusInput>,
) -> ApiResult<Json<Contract>> {
    let did: DimId = id(&did)?;
    Ok(Json(
        cx.db
            .contracts()
            .set_sale_contract_status(&cx.session.actor, did, &b)
            .await?,
    ))
}

pub(crate) async fn sale_remove(
    axum::Extension(cx): Cx,
    Path(did): Path<String>,
) -> ApiResult<Json<crate::OkOut>> {
    let did: DimId = id(&did)?;
    cx.db
        .contracts()
        .delete_sale_contract(&cx.session.actor, did)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}

pub(crate) async fn purchase_list(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<ContractListView>> {
    let d = as_of(&q)?;
    Ok(Json(
        cx.db
            .contracts()
            .purchase_contracts(&cx.session.actor, d)
            .await?,
    ))
}

pub(crate) async fn purchase_get(
    axum::Extension(cx): Cx,
    Path(did): Path<String>,
    Query(q): Q,
) -> ApiResult<Json<Contract>> {
    let did: DimId = id(&did)?;
    let d = as_of(&q)?;
    Ok(Json(
        cx.db
            .contracts()
            .purchase_contract(&cx.session.actor, did, d)
            .await?,
    ))
}

pub(crate) async fn purchase_create(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<ContractInput>,
) -> ApiResult<Json<Contract>> {
    Ok(Json(
        cx.db
            .contracts()
            .create_purchase_contract(&cx.session.actor, &b)
            .await?,
    ))
}

pub(crate) async fn purchase_update(
    axum::Extension(cx): Cx,
    Path(did): Path<String>,
    ApiJson(b): ApiJson<ContractInput>,
) -> ApiResult<Json<Contract>> {
    let did: DimId = id(&did)?;
    Ok(Json(
        cx.db
            .contracts()
            .update_purchase_contract(&cx.session.actor, did, &b)
            .await?,
    ))
}

pub(crate) async fn purchase_status(
    axum::Extension(cx): Cx,
    Path(did): Path<String>,
    ApiJson(b): ApiJson<ContractStatusInput>,
) -> ApiResult<Json<Contract>> {
    let did: DimId = id(&did)?;
    Ok(Json(
        cx.db
            .contracts()
            .set_purchase_contract_status(&cx.session.actor, did, &b)
            .await?,
    ))
}

pub(crate) async fn purchase_remove(
    axum::Extension(cx): Cx,
    Path(did): Path<String>,
) -> ApiResult<Json<crate::OkOut>> {
    let did: DimId = id(&did)?;
    cx.db
        .contracts()
        .delete_purchase_contract(&cx.session.actor, did)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}
