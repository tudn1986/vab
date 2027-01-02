use crate::handlers_books::opt_date;
use crate::handlers_core::date_q;
use crate::{ApiJson, ApiResult, Ctx};
use axum::Json;
use axum::extract::{Path, Query};
use std::collections::HashMap;
use vab_app::AppError;
use vab_app::advance::*;
use vab_app::comparative::*;
use vab_app::cost_alloc::*;
use vab_domain::DimKind;

type Cx = axum::Extension<Ctx>;
type Q = Query<HashMap<String, String>>;

fn text_q<'a>(q: &'a HashMap<String, String>, key: &str) -> Result<&'a str, AppError> {
    q.get(key)
        .map(String::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::bad_request("invalid_input", format!("Thiếu tham số {key}.")))
}

fn kind_q(q: &HashMap<String, String>) -> Result<DimKind, AppError> {
    DimKind::parse(text_q(q, "kind")?)
        .map_err(|_| AppError::bad_request("invalid_dimension", "Loại chiều không hợp lệ."))
}

pub(crate) async fn advance_open(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<AdvanceOpenView>> {
    Ok(Json(
        cx.db
            .advance()
            .advance_open(&cx.session.actor, date_q(&q, "as_of")?)
            .await?,
    ))
}

pub(crate) async fn advance_list(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<AdvanceSettlementView>>> {
    Ok(Json(
        cx.db
            .advance()
            .list_advance_settlements(
                &cx.session.actor,
                opt_date(&q, "from")?,
                opt_date(&q, "to")?,
            )
            .await?,
    ))
}

pub(crate) async fn advance_get(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
) -> ApiResult<Json<AdvanceSettlementView>> {
    Ok(Json(
        cx.db
            .advance()
            .advance_settlement(&cx.session.actor, id)
            .await?,
    ))
}

pub(crate) async fn advance_create(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<AdvanceSettlementInput>,
) -> ApiResult<Json<AdvanceSettlementView>> {
    Ok(Json(
        cx.db
            .advance()
            .create_advance_settlement(&cx.session.actor, &b)
            .await?,
    ))
}

pub(crate) async fn advance_update(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
    ApiJson(b): ApiJson<AdvanceSettlementInput>,
) -> ApiResult<Json<AdvanceSettlementView>> {
    Ok(Json(
        cx.db
            .advance()
            .update_advance_settlement(&cx.session.actor, id, &b)
            .await?,
    ))
}

pub(crate) async fn advance_cancel(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
    ApiJson(b): ApiJson<ReasonInput>,
) -> ApiResult<Json<crate::OkOut>> {
    cx.db
        .advance()
        .cancel_advance_settlement(&cx.session.actor, id, &b)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}

pub(crate) async fn advance_difference(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
    ApiJson(b): ApiJson<AdvanceDifferenceInput>,
) -> ApiResult<Json<AdvanceSettlementView>> {
    Ok(Json(
        cx.db
            .advance()
            .settle_advance_difference(&cx.session.actor, id, &b)
            .await?,
    ))
}

pub(crate) async fn advance_difference_cancel(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
    ApiJson(b): ApiJson<ReasonInput>,
) -> ApiResult<Json<AdvanceSettlementView>> {
    Ok(Json(
        cx.db
            .advance()
            .cancel_advance_difference(&cx.session.actor, id, &b)
            .await?,
    ))
}

pub(crate) async fn alloc_sources(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<AllocSource>>> {
    let exclude = q
        .get("exclude")
        .filter(|s| !s.is_empty())
        .map(|s| {
            s.parse::<i64>()
                .map_err(|_| AppError::bad_request("invalid_input", "exclude không hợp lệ."))
        })
        .transpose()?;
    Ok(Json(
        cx.db
            .cost_alloc()
            .cost_alloc_sources(
                &cx.session.actor,
                kind_q(&q)?,
                date_q(&q, "from")?,
                date_q(&q, "to")?,
                exclude,
            )
            .await?,
    ))
}

pub(crate) async fn alloc_basis(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<AllocBasisRow>>> {
    Ok(Json(
        cx.db
            .cost_alloc()
            .cost_alloc_basis(
                &cx.session.actor,
                kind_q(&q)?,
                date_q(&q, "from")?,
                date_q(&q, "to")?,
                text_q(&q, "basis")?,
            )
            .await?,
    ))
}

pub(crate) async fn alloc_list(axum::Extension(cx): Cx) -> ApiResult<Json<Vec<CostAllocView>>> {
    Ok(Json(
        cx.db
            .cost_alloc()
            .list_cost_allocs(&cx.session.actor)
            .await?,
    ))
}

pub(crate) async fn alloc_create(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<CostAllocInput>,
) -> ApiResult<Json<CostAllocView>> {
    Ok(Json(
        cx.db
            .cost_alloc()
            .create_cost_alloc(&cx.session.actor, &b)
            .await?,
    ))
}

#[derive(serde::Deserialize, utoipa::ToSchema)]
pub(crate) struct CostAllocUpdateInput {
    #[serde(flatten)]
    sheet: CostAllocInput,
    #[serde(default)]
    expected_version: Option<i64>,
}

pub(crate) async fn alloc_update(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
    ApiJson(b): ApiJson<CostAllocUpdateInput>,
) -> ApiResult<Json<CostAllocView>> {
    Ok(Json(
        cx.db
            .cost_alloc()
            .update_cost_alloc_checked(&cx.session.actor, id, &b.sheet, b.expected_version)
            .await?,
    ))
}

pub(crate) async fn alloc_remove(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
) -> ApiResult<Json<crate::OkOut>> {
    cx.db
        .cost_alloc()
        .delete_cost_alloc(&cx.session.actor, id)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}

pub(crate) async fn alloc_report(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<AllocReport>> {
    Ok(Json(
        cx.db
            .cost_alloc()
            .cost_alloc_report(
                &cx.session.actor,
                kind_q(&q)?,
                date_q(&q, "from")?,
                date_q(&q, "to")?,
            )
            .await?,
    ))
}

pub(crate) async fn comparative_list(
    axum::Extension(cx): Cx,
) -> ApiResult<Json<Vec<ComparativeSetInfo>>> {
    Ok(Json(
        cx.db
            .comparative()
            .list_comparatives(&cx.session.actor)
            .await?,
    ))
}

pub(crate) async fn comparative_form(
    axum::Extension(cx): Cx,
    Path(statement): Path<String>,
    Query(q): Q,
) -> ApiResult<Json<ComparativeForm>> {
    Ok(Json(
        cx.db
            .comparative()
            .comparative_form(
                &cx.session.actor,
                &statement,
                date_q(&q, "from")?,
                date_q(&q, "to")?,
            )
            .await?,
    ))
}

pub(crate) async fn comparative_save(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<ComparativeInput>,
) -> ApiResult<Json<ComparativeForm>> {
    Ok(Json(
        cx.db
            .comparative()
            .save_comparative(&cx.session.actor, &b)
            .await?,
    ))
}

pub(crate) async fn retro_list(axum::Extension(cx): Cx) -> ApiResult<Json<Vec<RetroView>>> {
    Ok(Json(
        cx.db
            .comparative()
            .list_retro_adjustments(&cx.session.actor)
            .await?,
    ))
}

pub(crate) async fn retro_create(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<RetroInput>,
) -> ApiResult<Json<RetroView>> {
    Ok(Json(
        cx.db
            .comparative()
            .create_retro_adjustment(&cx.session.actor, &b)
            .await?,
    ))
}

pub(crate) async fn retro_cancel(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
    ApiJson(b): ApiJson<ReasonInput>,
) -> ApiResult<Json<crate::OkOut>> {
    cx.db
        .comparative()
        .cancel_retro_adjustment(&cx.session.actor, id, &b)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}

pub(crate) async fn restatement(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<vab_reports::restate::RestatementNote>> {
    let cat = cx.db.rule_catalog().await?;
    Ok(Json(
        vab_reports::restate::restatement_note(
            &cx.db.ledger_snapshot().await?,
            &cat,
            date_q(&q, "from")?,
            date_q(&q, "to")?,
        )
        .await?,
    ))
}
