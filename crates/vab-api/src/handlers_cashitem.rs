use crate::handlers_core::date_q;
use crate::{ApiJson, ApiResult, Ctx};
use axum::Json;
use axum::extract::{Path, Query};
use std::collections::HashMap;
use vab_app::cash_item::*;

type Cx = axum::Extension<Ctx>;

pub(crate) async fn list_cash_items(axum::Extension(cx): Cx) -> ApiResult<Json<Vec<CashItemView>>> {
    Ok(Json(cx.db.list_cash_items().await?))
}

pub(crate) async fn save_cash_item(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<CashItemInput>,
) -> ApiResult<Json<CashItemView>> {
    Ok(Json(
        cx.db
            .cash_items()
            .save_cash_item(&cx.session.actor, &b)
            .await?,
    ))
}

pub(crate) async fn delete_cash_item(
    axum::Extension(cx): Cx,
    Path(code): Path<String>,
) -> ApiResult<Json<crate::OkOut>> {
    cx.db
        .cash_items()
        .delete_cash_item(&cx.session.actor, &code)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}

pub(crate) async fn voucher_cash_item(
    axum::Extension(cx): Cx,
    Path(vid): Path<String>,
) -> ApiResult<Json<VoucherCashItemView>> {
    let vid: vab_domain::VoucherId = crate::handlers_core::id(&vid)?;
    Ok(Json(
        cx.db
            .cash_items()
            .voucher_cash_item(&cx.session.actor, vid)
            .await?,
    ))
}

pub(crate) async fn set_voucher_cash_item(
    axum::Extension(cx): Cx,
    Path(vid): Path<String>,
    ApiJson(b): ApiJson<CashItemPick>,
) -> ApiResult<Json<VoucherCashItemView>> {
    let vid: vab_domain::VoucherId = crate::handlers_core::id(&vid)?;
    Ok(Json(
        cx.db
            .cash_items()
            .set_voucher_cash_item(&cx.session.actor, vid, &b)
            .await?,
    ))
}

pub(crate) async fn cash_item_summary(
    axum::Extension(cx): Cx,
    Query(q): Query<HashMap<String, String>>,
) -> ApiResult<Json<Vec<CashItemSummaryRow>>> {
    Ok(Json(
        cx.db
            .cash_items()
            .cash_item_summary(&cx.session.actor, date_q(&q, "from")?, date_q(&q, "to")?)
            .await?,
    ))
}
