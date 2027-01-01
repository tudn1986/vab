use crate::handlers_core::{date_q, id};
use crate::{ApiJson, ApiResult, Ctx};
use axum::Json;
use axum::extract::{Path, Query};
use axum::http::HeaderMap;
use std::collections::HashMap;
use vab_app::stock::StockCancelInput;
use vab_app::trade::{AdjustInput, OffsetInput, TradeInput, TradeView};
use vab_domain::VoucherId;

type Cx = axum::Extension<Ctx>;
type Q = Query<HashMap<String, String>>;

fn idem(h: &HeaderMap) -> Option<String> {
    h.get("idempotency-key")
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned)
        .filter(|s| !s.is_empty())
}

pub(crate) async fn post_sale(
    axum::Extension(cx): Cx,
    h: HeaderMap,
    Query(q): Q,
    ApiJson(b): ApiJson<TradeInput>,
) -> ApiResult<Json<vab_app::trade::TradeView>> {
    let src = crate::handlers_books::copied_from(&q)?;
    let t = cx
        .db
        .trade()
        .post_sale(&cx.session.actor, &b, idem(&h).as_deref())
        .await?;
    if let Some(src) = src {
        cx.db
            .mark_copied(&cx.session.actor, id(&t.voucher_id)?, src)
            .await?;
    }
    Ok(Json(t))
}

pub(crate) async fn post_purchase(
    axum::Extension(cx): Cx,
    h: HeaderMap,
    Query(q): Q,
    ApiJson(b): ApiJson<TradeInput>,
) -> ApiResult<Json<vab_app::trade::TradeView>> {
    let src = crate::handlers_books::copied_from(&q)?;
    let t = cx
        .db
        .trade()
        .post_purchase(&cx.session.actor, &b, idem(&h).as_deref())
        .await?;
    if let Some(src) = src {
        cx.db
            .mark_copied(&cx.session.actor, id(&t.voucher_id)?, src)
            .await?;
    }
    Ok(Json(t))
}

pub(crate) async fn list(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<(HeaderMap, Json<Vec<vab_app::trade::TradeView>>)> {
    let from = date_q(&q, "from")?;
    let to = date_q(&q, "to")?;
    let kind = vab_app::service::trade::viewable_kind(
        &cx.session.actor,
        q.get("kind").map(String::as_str),
    )?;
    let mut h = HeaderMap::new();
    if let Some(buyer) = q
        .get("buyer")
        .map(String::as_str)
        .filter(|s| !s.trim().is_empty())
    {
        return Ok((
            h,
            Json(
                cx.db
                    .purchase()
                    .list_trades_by_buyer(&cx.session.actor, kind, from, to, buyer)
                    .await?,
            ),
        ));
    }
    if let Some(offset) = q.get("offset").and_then(|s| s.parse::<i64>().ok()) {
        let limit = q
            .get("limit")
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or(100);
        let status = q.get("status").map(String::as_str);
        let text = q.get("q").map(String::as_str);
        let t = cx.db.trade();
        let rows = t
            .list_trades_page(
                &cx.session.actor,
                kind,
                from,
                to,
                limit,
                offset,
                status,
                text,
            )
            .await?;
        let n = t
            .count_trades(&cx.session.actor, kind, from, to, status, text)
            .await?;
        h.insert("x-total-count", axum::http::HeaderValue::from(n));
        h.insert("x-filtered", axum::http::HeaderValue::from_static("1"));
        return Ok((h, Json(rows)));
    }
    Ok((
        h,
        Json(
            cx.db
                .trade()
                .list_trades(&cx.session.actor, kind, from, to)
                .await?,
        ),
    ))
}

pub(crate) async fn get(
    axum::Extension(cx): Cx,
    Path(vid): Path<String>,
) -> ApiResult<Json<vab_app::trade::TradeView>> {
    let vid: VoucherId = id(&vid)?;
    Ok(Json(cx.db.trade().get_trade(&cx.session.actor, vid).await?))
}

pub(crate) async fn update(
    axum::Extension(cx): Cx,
    Path(vid): Path<String>,
    q: Q,
    ApiJson(b): ApiJson<TradeInput>,
) -> ApiResult<Json<vab_app::trade::TradeView>> {
    let vid: VoucherId = id(&vid)?;
    let version = match q.get("version").map(|s| s.trim()).filter(|s| !s.is_empty()) {
        None => None,
        Some(s) => Some(s.parse::<i64>().map_err(|_| {
            vab_app::AppError::bad_request("invalid_input", "Tham số version phải là số nguyên.")
        })?),
    };
    Ok(Json(
        cx.db
            .trade()
            .update_trade_checked(&cx.session.actor, vid, &b, version)
            .await?,
    ))
}

pub(crate) async fn copy(
    axum::Extension(cx): Cx,
    Path(vid): Path<String>,
) -> ApiResult<Json<vab_app::cancel::TradeCopy>> {
    let vid: VoucherId = id(&vid)?;
    Ok(Json(cx.db.trade_copy(&cx.session.actor, vid).await?))
}

pub(crate) async fn input(
    axum::Extension(cx): Cx,
    Path(vid): Path<String>,
) -> ApiResult<Json<TradeInput>> {
    let vid: VoucherId = id(&vid)?;
    Ok(Json(
        cx.db.trade().trade_input(&cx.session.actor, vid).await?,
    ))
}

pub(crate) async fn cancel(
    axum::Extension(cx): Cx,
    Path(vid): Path<String>,
    ApiJson(b): ApiJson<StockCancelInput>,
) -> ApiResult<Json<crate::OkOut>> {
    let vid: VoucherId = id(&vid)?;
    cx.db
        .trade()
        .cancel_trade(&cx.session.actor, vid, &b)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}

pub(crate) async fn unpost(
    axum::Extension(cx): Cx,
    Path(vid): Path<String>,
    ApiJson(b): ApiJson<StockCancelInput>,
) -> ApiResult<Json<TradeView>> {
    let vid: VoucherId = id(&vid)?;
    Ok(Json(
        cx.db
            .trade()
            .unpost_trade(&cx.session.actor, vid, &b)
            .await?,
    ))
}

pub(crate) async fn seen(
    axum::Extension(cx): Cx,
    Path(vid): Path<String>,
    ApiJson(b): ApiJson<vab_app::suggest::SeenInput>,
) -> ApiResult<Json<TradeInput>> {
    let vid: VoucherId = id(&vid)?;
    Ok(Json(
        cx.db
            .trade()
            .mark_trade_seen(&cx.session.actor, vid, &b)
            .await?,
    ))
}

pub(crate) async fn repost(
    axum::Extension(cx): Cx,
    Path(vid): Path<String>,
) -> ApiResult<Json<TradeView>> {
    let vid: VoucherId = id(&vid)?;
    Ok(Json(
        cx.db.trade().repost_trade(&cx.session.actor, vid).await?,
    ))
}

pub(crate) async fn offset(
    axum::Extension(cx): Cx,
    h: HeaderMap,
    ApiJson(b): ApiJson<OffsetInput>,
) -> ApiResult<Json<vab_app::ports::VoucherView>> {
    Ok(Json(
        cx.db
            .trade()
            .partner_offset(&cx.session.actor, &b, idem(&h).as_deref())
            .await?,
    ))
}

pub(crate) async fn post_adjust(
    axum::Extension(cx): Cx,
    h: HeaderMap,
    ApiJson(b): ApiJson<AdjustInput>,
) -> ApiResult<Json<vab_app::trade::AdjustView>> {
    Ok(Json(
        cx.db
            .trade_adjust()
            .post_trade_adjust(&cx.session.actor, &b, idem(&h).as_deref())
            .await?,
    ))
}

pub(crate) async fn list_adjusts(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<vab_app::trade::AdjustView>>> {
    let from = date_q(&q, "from")?;
    let to = date_q(&q, "to")?;
    let kind = q.get("kind").map(String::as_str).filter(|s| !s.is_empty());
    Ok(Json(
        cx.db
            .trade_adjust()
            .list_trade_adjusts(&cx.session.actor, kind, from, to)
            .await?,
    ))
}

pub(crate) async fn get_adjust(
    axum::Extension(cx): Cx,
    Path(vid): Path<String>,
) -> ApiResult<Json<vab_app::trade::AdjustView>> {
    let vid: VoucherId = id(&vid)?;
    Ok(Json(
        cx.db
            .trade_adjust()
            .get_trade_adjust(&cx.session.actor, vid)
            .await?,
    ))
}

pub(crate) async fn cancel_adjust(
    axum::Extension(cx): Cx,
    Path(vid): Path<String>,
    ApiJson(b): ApiJson<StockCancelInput>,
) -> ApiResult<Json<crate::OkOut>> {
    let vid: VoucherId = id(&vid)?;
    cx.db
        .trade_adjust()
        .cancel_trade_adjust(&cx.session.actor, vid, &b)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}

fn opt<'a>(q: &'a HashMap<String, String>, k: &str) -> Option<&'a str> {
    q.get(k)
        .map(String::as_str)
        .filter(|s| !s.trim().is_empty())
}

pub(crate) async fn invoice_candidates(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<vab_app::purchase::InvoiceCandidate>>> {
    let from = date_q(&q, "from")?;
    let to = date_q(&q, "to")?;
    Ok(Json(
        cx.db
            .purchase()
            .invoice_receipt_candidates(&cx.session.actor, opt(&q, "partner"), from, to)
            .await?,
    ))
}

pub(crate) async fn post_invoice_receipt(
    axum::Extension(cx): Cx,
    h: HeaderMap,
    ApiJson(b): ApiJson<vab_app::purchase::InvoiceReceiptInput>,
) -> ApiResult<Json<vab_app::purchase::InvoiceReceiptView>> {
    Ok(Json(
        cx.db
            .purchase()
            .post_invoice_receipt(&cx.session.actor, &b, idem(&h).as_deref())
            .await?,
    ))
}

pub(crate) async fn list_invoice_receipts(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<vab_app::purchase::InvoiceReceiptView>>> {
    let from = date_q(&q, "from")?;
    let to = date_q(&q, "to")?;
    Ok(Json(
        cx.db
            .purchase()
            .list_invoice_receipts(&cx.session.actor, opt(&q, "partner"), from, to)
            .await?,
    ))
}

pub(crate) async fn get_invoice_receipt(
    axum::Extension(cx): Cx,
    Path(vid): Path<String>,
) -> ApiResult<Json<vab_app::purchase::InvoiceReceiptView>> {
    let vid: VoucherId = id(&vid)?;
    Ok(Json(
        cx.db
            .purchase()
            .get_invoice_receipt(&cx.session.actor, vid)
            .await?,
    ))
}

pub(crate) async fn cancel_invoice_receipt(
    axum::Extension(cx): Cx,
    Path(vid): Path<String>,
    ApiJson(b): ApiJson<StockCancelInput>,
) -> ApiResult<Json<crate::OkOut>> {
    let vid: VoucherId = id(&vid)?;
    cx.db
        .purchase()
        .cancel_invoice_receipt(&cx.session.actor, vid, &b)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}

pub(crate) async fn transit_open(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<vab_app::purchase::TransitOpenRow>>> {
    let as_of = date_q(&q, "as_of")?;
    Ok(Json(
        cx.db
            .purchase()
            .transit_open(&cx.session.actor, as_of, opt(&q, "partner"))
            .await?,
    ))
}

pub(crate) async fn post_transit_arrival(
    axum::Extension(cx): Cx,
    h: HeaderMap,
    ApiJson(b): ApiJson<vab_app::purchase::TransitArrivalInput>,
) -> ApiResult<Json<vab_app::purchase::TransitArrivalView>> {
    Ok(Json(
        cx.db
            .purchase()
            .post_transit_arrival(&cx.session.actor, &b, idem(&h).as_deref())
            .await?,
    ))
}

pub(crate) async fn list_transit_arrivals(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<vab_app::purchase::TransitArrivalView>>> {
    let from = date_q(&q, "from")?;
    let to = date_q(&q, "to")?;
    Ok(Json(
        cx.db
            .purchase()
            .list_transit_arrivals(&cx.session.actor, from, to)
            .await?,
    ))
}

pub(crate) async fn get_transit_arrival(
    axum::Extension(cx): Cx,
    Path(vid): Path<String>,
) -> ApiResult<Json<vab_app::purchase::TransitArrivalView>> {
    let vid: VoucherId = id(&vid)?;
    Ok(Json(
        cx.db
            .purchase()
            .get_transit_arrival(&cx.session.actor, vid)
            .await?,
    ))
}

pub(crate) async fn cancel_transit_arrival(
    axum::Extension(cx): Cx,
    Path(vid): Path<String>,
    ApiJson(b): ApiJson<StockCancelInput>,
) -> ApiResult<Json<crate::OkOut>> {
    let vid: VoucherId = id(&vid)?;
    cx.db
        .purchase()
        .cancel_transit_arrival(&cx.session.actor, vid, &b)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}

pub(crate) async fn preview_purchase_cost(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<vab_app::purchase::PurchaseCostInput>,
) -> ApiResult<Json<vab_app::purchase::PurchaseCostView>> {
    Ok(Json(
        cx.db
            .purchase()
            .preview_purchase_cost(&cx.session.actor, &b)
            .await?,
    ))
}

pub(crate) async fn post_purchase_cost(
    axum::Extension(cx): Cx,
    h: HeaderMap,
    ApiJson(b): ApiJson<vab_app::purchase::PurchaseCostInput>,
) -> ApiResult<Json<vab_app::purchase::PurchaseCostView>> {
    Ok(Json(
        cx.db
            .purchase()
            .post_purchase_cost(&cx.session.actor, &b, idem(&h).as_deref())
            .await?,
    ))
}

pub(crate) async fn list_purchase_costs(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<vab_app::purchase::PurchaseCostView>>> {
    let from = date_q(&q, "from")?;
    let to = date_q(&q, "to")?;
    Ok(Json(
        cx.db
            .purchase()
            .list_purchase_costs(&cx.session.actor, from, to)
            .await?,
    ))
}

pub(crate) async fn get_purchase_cost(
    axum::Extension(cx): Cx,
    Path(vid): Path<String>,
) -> ApiResult<Json<vab_app::purchase::PurchaseCostView>> {
    let vid: VoucherId = id(&vid)?;
    Ok(Json(
        cx.db
            .purchase()
            .get_purchase_cost(&cx.session.actor, vid)
            .await?,
    ))
}

pub(crate) async fn cancel_purchase_cost(
    axum::Extension(cx): Cx,
    Path(vid): Path<String>,
    ApiJson(b): ApiJson<StockCancelInput>,
) -> ApiResult<Json<crate::OkOut>> {
    let vid: VoucherId = id(&vid)?;
    cx.db
        .purchase()
        .cancel_purchase_cost(&cx.session.actor, vid, &b)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}

const REPORT_MAX_ROWS: usize = 100_000;

pub(crate) fn capped<T>(mut rows: Vec<T>) -> (HeaderMap, Json<Vec<T>>) {
    let mut h = HeaderMap::new();
    h.insert("x-total-count", axum::http::HeaderValue::from(rows.len()));
    if rows.len() > REPORT_MAX_ROWS {
        rows.truncate(REPORT_MAX_ROWS);
        h.insert("x-truncated", axum::http::HeaderValue::from_static("1"));
    }
    (h, Json(rows))
}

pub(crate) async fn report_purchase_detail(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<(HeaderMap, Json<Vec<vab_app::purchase::PurchaseDetailRow>>)> {
    let from = date_q(&q, "from")?;
    let to = date_q(&q, "to")?;
    Ok(capped(
        cx.db
            .purchase()
            .report_purchase_detail(
                &cx.session.actor,
                from,
                to,
                opt(&q, "partner"),
                opt(&q, "item"),
                opt(&q, "buyer"),
            )
            .await?,
    ))
}

pub(crate) async fn report_purchase_by_buyer(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<vab_app::purchase::PurchaseByBuyerRow>>> {
    let from = date_q(&q, "from")?;
    let to = date_q(&q, "to")?;
    Ok(Json(
        cx.db
            .purchase()
            .report_purchase_by_buyer(&cx.session.actor, from, to, opt(&q, "buyer"))
            .await?,
    ))
}

pub(crate) async fn report_payable_invoices(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<vab_app::purchase::PayableInvoiceRow>>> {
    let as_of = date_q(&q, "as_of")?;
    Ok(Json(
        cx.db
            .purchase()
            .report_payable_invoices(&cx.session.actor, as_of, opt(&q, "partner"))
            .await?,
    ))
}

pub(crate) async fn report_order_progress(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<vab_app::purchase::OrderProgressRow>>> {
    let from = date_q(&q, "from")?;
    let to = date_q(&q, "to")?;
    Ok(Json(
        cx.db
            .purchase()
            .report_order_progress(&cx.session.actor, from, to, opt(&q, "partner"))
            .await?,
    ))
}

pub(crate) async fn report_transit(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<vab_app::purchase::TransitOpenRow>>> {
    let as_of = date_q(&q, "as_of")?;
    Ok(Json(
        cx.db
            .purchase()
            .report_transit(&cx.session.actor, as_of, opt(&q, "partner"))
            .await?,
    ))
}

pub(crate) async fn report_purchase_cost_recon(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<vab_app::purchase::PurchaseCostReconRow>>> {
    let from = date_q(&q, "from")?;
    let to = date_q(&q, "to")?;
    Ok(Json(
        cx.db
            .purchase()
            .report_purchase_cost_recon(&cx.session.actor, from, to)
            .await?,
    ))
}
