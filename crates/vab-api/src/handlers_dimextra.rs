use crate::handlers_core::{date_q, id};
use crate::{ApiJson, ApiResult, Ctx};
use axum::Json;
use axum::extract::{Path, Query};
use std::collections::HashMap;
use vab_app::AppError;
use vab_app::dim_extra::*;
use vab_domain::{DimId, DimKind};

type Cx = axum::Extension<Ctx>;
type Q = Query<HashMap<String, String>>;

fn kind_q(q: &HashMap<String, String>) -> Result<Option<DimKind>, AppError> {
    match q.get("kind").map(String::as_str).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(k) => DimKind::parse(k)
            .map(Some)
            .map_err(|_| AppError::bad_request("invalid_dimension", "Loại chiều không hợp lệ")),
    }
}

pub(crate) async fn list_dim_categories(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<DimCategory>>> {
    Ok(Json(
        cx.db
            .dim_extra()
            .list_dim_categories(&cx.session.actor, kind_q(&q)?)
            .await?,
    ))
}

pub(crate) async fn save_dim_category(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<DimCategory>,
) -> ApiResult<Json<DimCategory>> {
    Ok(Json(
        cx.db
            .dim_extra()
            .save_dim_category(&cx.session.actor, &b)
            .await?,
    ))
}

pub(crate) async fn delete_dim_category(
    axum::Extension(cx): Cx,
    Path((kind, code)): Path<(String, String)>,
) -> ApiResult<Json<crate::OkOut>> {
    let kind = DimKind::parse(&kind)
        .map_err(|_| AppError::bad_request("invalid_dimension", "Loại chiều không hợp lệ"))?;
    cx.db
        .dim_extra()
        .delete_dim_category(&cx.session.actor, kind, &code)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}

pub(crate) async fn list_dim_details(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<DimDetail>>> {
    Ok(Json(
        cx.db
            .dim_extra()
            .list_dim_details(&cx.session.actor, kind_q(&q)?)
            .await?,
    ))
}

pub(crate) async fn dim_detail(
    axum::Extension(cx): Cx,
    Path(did): Path<String>,
) -> ApiResult<Json<DimDetail>> {
    let did: DimId = id(&did)?;
    Ok(Json(
        cx.db.dim_extra().dim_detail(&cx.session.actor, did).await?,
    ))
}

pub(crate) async fn set_dim_detail(
    axum::Extension(cx): Cx,
    Path(did): Path<String>,
    ApiJson(b): ApiJson<DimDetailInput>,
) -> ApiResult<Json<DimDetail>> {
    let did: DimId = id(&did)?;
    Ok(Json(
        cx.db
            .dim_extra()
            .set_dim_detail(&cx.session.actor, did, &b)
            .await?,
    ))
}

pub(crate) async fn dim_budget(
    axum::Extension(cx): Cx,
    Path(did): Path<String>,
) -> ApiResult<Json<DimBudget>> {
    let did: DimId = id(&did)?;
    Ok(Json(
        cx.db.dim_extra().dim_budget(&cx.session.actor, did).await?,
    ))
}

pub(crate) async fn set_dim_budget(
    axum::Extension(cx): Cx,
    Path(did): Path<String>,
    ApiJson(b): ApiJson<DimBudgetInput>,
) -> ApiResult<Json<DimBudget>> {
    let did: DimId = id(&did)?;
    Ok(Json(
        cx.db
            .dim_extra()
            .set_dim_budget(&cx.session.actor, did, &b)
            .await?,
    ))
}

pub(crate) async fn dim_budget_report(
    axum::Extension(cx): Cx,
    Path(did): Path<String>,
    Query(q): Q,
) -> ApiResult<Json<BudgetReport>> {
    let did: DimId = id(&did)?;
    let from = match q.get("from").filter(|s| !s.is_empty()) {
        Some(_) => Some(date_q(&q, "from")?),
        None => None,
    };
    Ok(Json(
        cx.db
            .dim_extra()
            .dim_budget_report(&cx.session.actor, did, from, date_q(&q, "to")?)
            .await?,
    ))
}
