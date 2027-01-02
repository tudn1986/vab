use crate::handlers_core::{ActiveBody, date_q, id};
use crate::{ApiJson, ApiResult, Ctx};
use axum::Json;
use axum::extract::{Path, Query};
use axum::http::HeaderMap;
use serde::Deserialize;
use std::collections::HashMap;
use vab_app::AppError;
use vab_app::stock::{
    NewStockItemInput, NewWarehouseInput, StockCancelInput, StockIssueInput, StockOpeningInput,
    StockReceiptInput, StockTransferInput, StocktakeBatchInput, StocktakeInput,
};
use vab_domain::VoucherId;
use vab_domain::dates::serde_date;

type Cx = axum::Extension<Ctx>;
type Q = Query<HashMap<String, String>>;

fn idem(h: &HeaderMap) -> Option<String> {
    h.get("idempotency-key")
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned)
        .filter(|s| !s.is_empty())
}

fn opt<'a>(q: &'a HashMap<String, String>, k: &str) -> Option<&'a str> {
    q.get(k).map(String::as_str).filter(|s| !s.is_empty())
}

#[derive(Deserialize, utoipa::ToSchema)]
pub(crate) struct CostingBody {
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-01-31")]
    pub to: time::Date,
}

pub(crate) async fn list_warehouses(
    axum::Extension(cx): Cx,
) -> ApiResult<Json<Vec<vab_app::stock::WarehouseView>>> {
    Ok(Json(
        cx.db.stock().list_warehouses(&cx.session.actor).await?,
    ))
}

pub(crate) async fn add_warehouse(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<NewWarehouseInput>,
) -> ApiResult<Json<vab_app::stock::WarehouseView>> {
    Ok(Json(
        cx.db.stock().add_warehouse(&cx.session.actor, &b).await?,
    ))
}

pub(crate) async fn set_warehouse_active(
    axum::Extension(cx): Cx,
    Path(code): Path<String>,
    ApiJson(b): ApiJson<ActiveBody>,
) -> ApiResult<Json<crate::OkOut>> {
    cx.db
        .stock()
        .set_warehouse_active(&cx.session.actor, &code, b.active)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}

pub(crate) async fn list_items(
    axum::Extension(cx): Cx,
) -> ApiResult<Json<Vec<vab_app::stock::StockItemView>>> {
    Ok(Json(
        cx.db.stock().list_stock_items(&cx.session.actor).await?,
    ))
}

pub(crate) async fn add_item(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<NewStockItemInput>,
) -> ApiResult<Json<vab_app::stock::StockItemView>> {
    Ok(Json(
        cx.db.stock().add_stock_item(&cx.session.actor, &b).await?,
    ))
}

pub(crate) async fn set_item_active(
    axum::Extension(cx): Cx,
    Path(code): Path<String>,
    ApiJson(b): ApiJson<ActiveBody>,
) -> ApiResult<Json<crate::OkOut>> {
    cx.db
        .stock()
        .set_stock_item_active(&cx.session.actor, &code, b.active)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}

pub(crate) async fn opening(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<StockOpeningInput>,
) -> ApiResult<Json<vab_app::stock::StockMoveView>> {
    Ok(Json(
        cx.db.stock().stock_opening(&cx.session.actor, &b).await?,
    ))
}

pub(crate) async fn cancel_opening(
    axum::Extension(cx): Cx,
    Path(mid): Path<i64>,
) -> ApiResult<Json<crate::OkOut>> {
    cx.db
        .stock()
        .stock_cancel_opening(&cx.session.actor, mid)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}

pub(crate) async fn receipt(
    axum::Extension(cx): Cx,
    h: HeaderMap,
    ApiJson(b): ApiJson<StockReceiptInput>,
) -> ApiResult<Json<vab_app::stock::StockMoveView>> {
    Ok(Json(
        cx.db
            .stock()
            .stock_receipt(&cx.session.actor, &b, idem(&h).as_deref())
            .await?,
    ))
}

pub(crate) async fn receipt_slip(
    axum::Extension(cx): Cx,
    h: HeaderMap,
    ApiJson(b): ApiJson<vab_app::stock::StockReceiptSlipInput>,
) -> ApiResult<Json<vab_app::stock::StockSlipView>> {
    Ok(Json(
        cx.db
            .stock()
            .stock_receipt_slip(&cx.session.actor, &b, idem(&h).as_deref())
            .await?,
    ))
}

pub(crate) async fn issue_slip(
    axum::Extension(cx): Cx,
    h: HeaderMap,
    ApiJson(b): ApiJson<vab_app::stock::StockIssueSlipInput>,
) -> ApiResult<Json<vab_app::stock::StockSlipView>> {
    Ok(Json(
        cx.db
            .stock()
            .stock_issue_slip(&cx.session.actor, &b, idem(&h).as_deref())
            .await?,
    ))
}

pub(crate) async fn transfer_slip(
    axum::Extension(cx): Cx,
    h: HeaderMap,
    ApiJson(b): ApiJson<vab_app::stock::StockTransferSlipInput>,
) -> ApiResult<Json<vab_app::stock::StockSlipView>> {
    Ok(Json(
        cx.db
            .stock()
            .stock_transfer_slip(&cx.session.actor, &b, idem(&h).as_deref())
            .await?,
    ))
}

pub(crate) async fn cancel_receipt(
    axum::Extension(cx): Cx,
    Path(mid): Path<i64>,
    ApiJson(b): ApiJson<StockCancelInput>,
) -> ApiResult<Json<crate::OkOut>> {
    cx.db
        .stock()
        .stock_cancel_receipt(&cx.session.actor, mid, &b)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}

pub(crate) async fn issue(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<StockIssueInput>,
) -> ApiResult<Json<vab_app::stock::StockMoveView>> {
    Ok(Json(
        cx.db.stock().stock_issue(&cx.session.actor, &b).await?,
    ))
}

pub(crate) async fn cancel_issue(
    axum::Extension(cx): Cx,
    Path(mid): Path<i64>,
) -> ApiResult<Json<crate::OkOut>> {
    cx.db
        .stock()
        .stock_cancel_issue(&cx.session.actor, mid)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}

pub(crate) async fn transfer(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<StockTransferInput>,
) -> ApiResult<Json<vab_app::stock::StockTransferView>> {
    Ok(Json(
        cx.db.stock().stock_transfer(&cx.session.actor, &b).await?,
    ))
}

pub(crate) async fn cancel_transfer(
    axum::Extension(cx): Cx,
    Path(mid): Path<i64>,
) -> ApiResult<Json<crate::OkOut>> {
    cx.db
        .stock()
        .stock_cancel_transfer(&cx.session.actor, mid)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}

pub(crate) async fn lots(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<vab_app::stock::StockLotView>>> {
    let item = opt(&q, "item").unwrap_or_default().to_owned();
    let warehouse = opt(&q, "warehouse").unwrap_or_default().to_owned();
    Ok(Json(
        cx.db
            .stock()
            .stock_lots(&cx.session.actor, &item, &warehouse)
            .await?,
    ))
}

pub(crate) async fn stocktake(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<StocktakeInput>,
) -> ApiResult<Json<vab_app::stock::StocktakeView>> {
    Ok(Json(
        cx.db.stock().stock_stocktake(&cx.session.actor, &b).await?,
    ))
}

pub(crate) async fn stocktake_batch(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<StocktakeBatchInput>,
) -> ApiResult<Json<Vec<vab_app::stock::StocktakeView>>> {
    Ok(Json(
        cx.db
            .stock()
            .stock_stocktake_batch(&cx.session.actor, &b)
            .await?,
    ))
}

pub(crate) async fn stocktakes(
    axum::Extension(cx): Cx,
) -> ApiResult<Json<Vec<vab_app::stock::StocktakeView>>> {
    Ok(Json(
        cx.db.stock().stock_stocktakes(&cx.session.actor).await?,
    ))
}

pub(crate) async fn cancel_stocktake(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
    ApiJson(b): ApiJson<StockCancelInput>,
) -> ApiResult<Json<crate::OkOut>> {
    cx.db
        .stock()
        .stock_cancel_stocktake(&cx.session.actor, id, &b)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}

pub(crate) async fn costing_preview(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<vab_app::stock::CostingRun>> {
    let to = date_q(&q, "to")?;
    Ok(Json(
        cx.db
            .stock()
            .stock_costing_preview(&cx.session.actor, to)
            .await?,
    ))
}

pub(crate) async fn costing_post(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<CostingBody>,
) -> ApiResult<Json<vab_app::stock::CostingRun>> {
    Ok(Json(
        cx.db
            .stock()
            .stock_costing_post(&cx.session.actor, b.to)
            .await?,
    ))
}

pub(crate) async fn costing_runs(
    axum::Extension(cx): Cx,
) -> ApiResult<Json<Vec<vab_app::stock::CostingRunView>>> {
    Ok(Json(
        cx.db.stock().stock_costing_runs(&cx.session.actor).await?,
    ))
}

pub(crate) async fn cancel_costing(
    axum::Extension(cx): Cx,
    Path(vid): Path<String>,
    ApiJson(b): ApiJson<StockCancelInput>,
) -> ApiResult<Json<crate::OkOut>> {
    let vid: VoucherId = id(&vid)?;
    cx.db
        .stock()
        .stock_cancel_costing(&cx.session.actor, vid, &b)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}

pub(crate) async fn card(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<vab_app::stock::StockCardLine>>> {
    let item = opt(&q, "item")
        .ok_or_else(|| AppError::bad_request("invalid_input", "Thiếu mã mặt hàng (item)."))?;
    Ok(Json(
        cx.db
            .stock()
            .stock_card(&cx.session.actor, item, opt(&q, "warehouse"))
            .await?,
    ))
}

pub(crate) async fn summary(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<vab_app::stock::StockSummaryRow>>> {
    let from = date_q(&q, "from")?;
    let to = date_q(&q, "to")?;
    Ok(Json(
        cx.db
            .stock()
            .stock_summary(
                &cx.session.actor,
                from,
                to,
                opt(&q, "item"),
                opt(&q, "warehouse"),
            )
            .await?,
    ))
}

pub(crate) async fn reconciliation(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<vab_app::stock::StockReconciliationRow>>> {
    let as_of = date_q(&q, "as_of")?;
    Ok(Json(
        cx.db
            .stock()
            .stock_reconciliation(&cx.session.actor, as_of)
            .await?,
    ))
}
