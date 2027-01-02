use crate::{ApiJson, ApiResult, Ctx};
use axum::Json;
use axum::extract::{Path, Query};
use std::collections::HashMap;
use vab_app::AppError;
use vab_app::orders::{OrderCancelInput, OrderInput, OrderLinkInput, OrderUpdateInput, OrderView};
use vab_domain::dates::parse_date;

type Cx = axum::Extension<Ctx>;
type Q = Query<HashMap<String, String>>;

fn opt_date_q(q: &HashMap<String, String>, key: &str) -> Result<Option<time::Date>, AppError> {
    match q.get(key).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(s) => parse_date(s).map(Some).map_err(AppError::from),
    }
}

fn opt_q<'a>(q: &'a HashMap<String, String>, key: &str) -> Option<&'a str> {
    q.get(key).map(String::as_str).filter(|s| !s.is_empty())
}

pub(crate) async fn order_profit(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<vab_app::ext101h::OrderProfitRow>>> {
    Ok(Json(
        cx.db
            .ext101h()
            .order_profit(
                &cx.session.actor,
                opt_date_q(&q, "from")?,
                opt_date_q(&q, "to")?,
            )
            .await?,
    ))
}

pub(crate) async fn list_orders(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<OrderView>>> {
    Ok(Json(
        cx.db
            .orders()
            .list_orders(
                &cx.session.actor,
                opt_q(&q, "kind"),
                opt_q(&q, "status"),
                opt_date_q(&q, "from")?,
                opt_date_q(&q, "to")?,
            )
            .await?,
    ))
}

pub(crate) async fn get_order(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
) -> ApiResult<Json<OrderView>> {
    Ok(Json(cx.db.orders().get_order(&cx.session.actor, id).await?))
}

pub(crate) async fn add_order(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<OrderInput>,
) -> ApiResult<Json<OrderView>> {
    Ok(Json(cx.db.orders().add_order(&cx.session.actor, &b).await?))
}

pub(crate) async fn update_order(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
    ApiJson(b): ApiJson<OrderUpdateInput>,
) -> ApiResult<Json<OrderView>> {
    Ok(Json(
        cx.db
            .orders()
            .update_order_checked(&cx.session.actor, id, &b.order, b.expected_version)
            .await?,
    ))
}

pub(crate) async fn delete_order(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
) -> ApiResult<Json<crate::OkOut>> {
    cx.db.orders().delete_order(&cx.session.actor, id).await?;
    Ok(Json(crate::OkOut { ok: true }))
}

pub(crate) async fn confirm_order(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
) -> ApiResult<Json<OrderView>> {
    Ok(Json(
        cx.db.orders().confirm_order(&cx.session.actor, id).await?,
    ))
}

pub(crate) async fn close_order(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
) -> ApiResult<Json<OrderView>> {
    Ok(Json(
        cx.db.orders().close_order(&cx.session.actor, id).await?,
    ))
}

pub(crate) async fn cancel_order(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
    ApiJson(b): ApiJson<OrderCancelInput>,
) -> ApiResult<Json<OrderView>> {
    Ok(Json(
        cx.db
            .orders()
            .cancel_order(&cx.session.actor, id, &b)
            .await?,
    ))
}

pub(crate) async fn convert_quote(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
) -> ApiResult<Json<OrderView>> {
    Ok(Json(
        cx.db.orders().convert_quote(&cx.session.actor, id).await?,
    ))
}

pub(crate) async fn link_document(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
    ApiJson(b): ApiJson<OrderLinkInput>,
) -> ApiResult<Json<OrderView>> {
    Ok(Json(
        cx.db
            .orders()
            .link_order_document(&cx.session.actor, id, &b)
            .await?,
    ))
}

pub(crate) async fn unlink_document(
    axum::Extension(cx): Cx,
    Path((id, voucher)): Path<(i64, String)>,
) -> ApiResult<Json<OrderView>> {
    Ok(Json(
        cx.db
            .orders()
            .unlink_order_document(&cx.session.actor, id, &voucher)
            .await?,
    ))
}
