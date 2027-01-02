use crate::{ApiJson, ApiResult, Ctx};
use axum::Json;
use axum::extract::{Path, Query};
use axum::http::HeaderMap;
use std::collections::HashMap;
use time::Date;
use vab_app::AppError;
use vab_app::custody::{CustodyBalance, CustodyDoc, CustodyEntry, CustodyInput};
use vab_app::stock_doc::{StockDocAction, StockTransitReceiveInput, StockTransitView};
use vab_domain::dates::parse_date;

type Cx = axum::Extension<Ctx>;
type Q = Query<HashMap<String, String>>;

fn idem(h: &HeaderMap) -> Option<String> {
    h.get("idempotency-key")
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned)
}

fn day(q: &HashMap<String, String>, key: &str) -> Result<Date, AppError> {
    let s = q
        .get(key)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::bad_request("invalid_input", "Phải chọn ngày."))?;
    parse_date(s).map_err(AppError::from)
}

pub(crate) async fn transits(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<StockTransitView>>> {
    let all = q.get("all").is_some_and(|v| v == "1" || v == "true");
    Ok(Json(
        cx.db
            .stock_doc()
            .stock_transits(&cx.session.actor, day(&q, "as_of")?, all)
            .await?,
    ))
}

pub(crate) async fn transit_receive(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
    h: HeaderMap,
    ApiJson(b): ApiJson<StockTransitReceiveInput>,
) -> ApiResult<Json<StockTransitView>> {
    Ok(Json(
        cx.db
            .stock_doc()
            .stock_transit_receive(&cx.session.actor, id, &b, idem(&h).as_deref())
            .await?,
    ))
}

pub(crate) async fn docs(axum::Extension(cx): Cx, Query(q): Q) -> ApiResult<Json<Vec<CustodyDoc>>> {
    Ok(Json(
        cx.db
            .custody()
            .custody_docs(&cx.session.actor, day(&q, "from")?, day(&q, "to")?)
            .await?,
    ))
}

pub(crate) async fn doc(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
) -> ApiResult<Json<CustodyDoc>> {
    Ok(Json(
        cx.db.custody().custody_doc(&cx.session.actor, id).await?,
    ))
}

pub(crate) async fn create(
    axum::Extension(cx): Cx,
    h: HeaderMap,
    ApiJson(b): ApiJson<CustodyInput>,
) -> ApiResult<Json<CustodyDoc>> {
    Ok(Json(
        cx.db
            .custody()
            .custody_create(&cx.session.actor, &b, idem(&h).as_deref())
            .await?,
    ))
}

pub(crate) async fn update(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
    ApiJson(b): ApiJson<CustodyInput>,
) -> ApiResult<Json<CustodyDoc>> {
    Ok(Json(
        cx.db
            .custody()
            .custody_update(&cx.session.actor, id, &b)
            .await?,
    ))
}

pub(crate) async fn cancel(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
    ApiJson(b): ApiJson<StockDocAction>,
) -> ApiResult<Json<CustodyDoc>> {
    Ok(Json(
        cx.db
            .custody()
            .custody_cancel(&cx.session.actor, id, &b)
            .await?,
    ))
}

pub(crate) async fn balance(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<CustodyBalance>>> {
    Ok(Json(
        cx.db
            .custody()
            .custody_balance(&cx.session.actor, day(&q, "from")?, day(&q, "to")?)
            .await?,
    ))
}

pub(crate) async fn entries(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<CustodyEntry>>> {
    Ok(Json(
        cx.db
            .custody()
            .custody_entries(&cx.session.actor, day(&q, "from")?, day(&q, "to")?)
            .await?,
    ))
}
