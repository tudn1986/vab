use crate::handlers_core::date_q;
use crate::{ApiJson, ApiResult, Ctx};
use axum::Json;
use axum::extract::{Path, Query};
use axum::http::HeaderMap;
use serde::Deserialize;
use std::collections::HashMap;
use vab_app::stock::CostingRun;
use vab_app::stock_doc::*;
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

fn list(s: Option<&str>) -> Vec<String> {
    s.unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|x| !x.is_empty())
        .map(str::to_owned)
        .collect()
}

#[derive(Deserialize, utoipa::ToSchema)]
pub(crate) struct CostingItemsBody {
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-01-31")]
    pub to: time::Date,
    #[serde(default)]
    pub items: Vec<String>,
}

pub(crate) async fn reasons(axum::Extension(cx): Cx) -> ApiResult<Json<Vec<StockReasonView>>> {
    Ok(Json(
        cx.db.stock_doc().stock_reasons(&cx.session.actor).await?,
    ))
}

pub(crate) async fn set_reason(
    axum::Extension(cx): Cx,
    Path(code): Path<String>,
    ApiJson(b): ApiJson<StockReasonInput>,
) -> ApiResult<Json<StockReasonView>> {
    Ok(Json(
        cx.db
            .stock_doc()
            .set_stock_reason(&cx.session.actor, &code, &b)
            .await?,
    ))
}

pub(crate) async fn docs(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<StockDocRow>>> {
    let (from, to) = (date_q(&q, "from")?, date_q(&q, "to")?);
    Ok(Json(
        cx.db
            .stock_doc()
            .stock_docs(&cx.session.actor, from, to, opt(&q, "kind"))
            .await?,
    ))
}

pub(crate) async fn doc_lines(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<StockDocLineView>>> {
    let (from, to) = (date_q(&q, "from")?, date_q(&q, "to")?);
    Ok(Json(
        cx.db
            .stock_doc()
            .stock_doc_lines(&cx.session.actor, from, to, opt(&q, "kind"))
            .await?,
    ))
}

pub(crate) async fn doc(
    axum::Extension(cx): Cx,
    Path(id): Path<String>,
) -> ApiResult<Json<StockDocView>> {
    Ok(Json(
        cx.db
            .stock_doc()
            .stock_doc_get(&cx.session.actor, &id)
            .await?,
    ))
}

pub(crate) async fn doc_create(
    axum::Extension(cx): Cx,
    h: HeaderMap,
    ApiJson(b): ApiJson<StockDocInput>,
) -> ApiResult<Json<StockDocView>> {
    Ok(Json(
        cx.db
            .stock_doc()
            .stock_doc_create(&cx.session.actor, &b, idem(&h).as_deref())
            .await?,
    ))
}

pub(crate) async fn doc_update(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
    ApiJson(b): ApiJson<StockDocInput>,
) -> ApiResult<Json<StockDocView>> {
    Ok(Json(
        cx.db
            .stock_doc()
            .stock_doc_update(&cx.session.actor, id, &b)
            .await?,
    ))
}

pub(crate) async fn doc_post(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
) -> ApiResult<Json<StockDocView>> {
    Ok(Json(
        cx.db
            .stock_doc()
            .stock_doc_post(&cx.session.actor, id)
            .await?,
    ))
}

pub(crate) async fn doc_unpost(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
    ApiJson(b): ApiJson<StockDocAction>,
) -> ApiResult<Json<StockDocView>> {
    Ok(Json(
        cx.db
            .stock_doc()
            .stock_doc_unpost(&cx.session.actor, id, &b)
            .await?,
    ))
}

pub(crate) async fn doc_cancel(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
    ApiJson(b): ApiJson<StockDocAction>,
) -> ApiResult<Json<crate::OkOut>> {
    cx.db
        .stock_doc()
        .stock_doc_cancel(&cx.session.actor, id, &b)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}

pub(crate) async fn doc_order(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<StockOrderInput>,
) -> ApiResult<Json<crate::OkOut>> {
    cx.db
        .stock_doc()
        .stock_doc_reorder(&cx.session.actor, &b)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}

pub(crate) async fn on_hand(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<StockOnHandRow>>> {
    let date = date_q(&q, "date")?;
    Ok(Json(
        cx.db
            .stock_doc()
            .stock_on_hand(&cx.session.actor, date, opt(&q, "warehouse"))
            .await?,
    ))
}

fn opt_date(q: &HashMap<String, String>, k: &str) -> Result<Option<time::Date>, vab_app::AppError> {
    match opt(q, k) {
        Some(s) => vab_domain::dates::parse_date(s)
            .map(Some)
            .map_err(vab_app::AppError::from),
        None => Ok(None),
    }
}

pub(crate) async fn issue_sources(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<IssueSourceRow>>> {
    let query = IssueSourceQuery {
        from: opt_date(&q, "from")?,
        to: opt_date(&q, "to")?,
        warehouse: opt(&q, "warehouse").map(str::to_owned),
        partner: opt(&q, "partner").map(str::to_owned),
        item: opt(&q, "item").map(str::to_owned),
        keys: list(opt(&q, "keys")),
        only_open: matches!(opt(&q, "only_open"), Some("1" | "true")),
        as_of: opt_date(&q, "as_of")?,
        except_doc: opt(&q, "except_doc").and_then(|s| s.parse().ok()),
    };
    Ok(Json(
        cx.db
            .stock_doc()
            .stock_issue_sources(&cx.session.actor, &query)
            .await?,
    ))
}

pub(crate) async fn costing_lines(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<CostingLine>>> {
    let to = date_q(&q, "to")?;
    let items = list(opt(&q, "items"));
    Ok(Json(
        cx.db
            .stock_doc()
            .stock_costing_lines(&cx.session.actor, to, &items)
            .await?,
    ))
}

pub(crate) async fn costing_items(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<CostingItemsBody>,
) -> ApiResult<Json<CostingRun>> {
    Ok(Json(
        cx.db
            .stock_doc()
            .stock_costing_post_items(&cx.session.actor, b.to, &b.items)
            .await?,
    ))
}

pub(crate) async fn costing_redo(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<CostingRedoInput>,
) -> ApiResult<Json<CostingRedoView>> {
    Ok(Json(
        cx.db
            .stock_doc()
            .stock_costing_redo(&cx.session.actor, &b)
            .await?,
    ))
}

pub(crate) async fn aging(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<StockAgingRow>>> {
    let as_of = date_q(&q, "as_of")?;
    Ok(Json(
        cx.db
            .stock_doc()
            .stock_aging(&cx.session.actor, as_of, opt(&q, "warehouse"))
            .await?,
    ))
}

pub(crate) async fn lot_balance(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<StockLotBalance>>> {
    let as_of = date_q(&q, "as_of")?;
    Ok(Json(
        cx.db
            .stock_doc()
            .stock_lot_balance(&cx.session.actor, as_of, opt(&q, "warehouse"))
            .await?,
    ))
}

pub(crate) async fn counts(axum::Extension(cx): Cx) -> ApiResult<Json<Vec<StockCountView>>> {
    Ok(Json(
        cx.db.stock_doc().stock_counts(&cx.session.actor).await?,
    ))
}

pub(crate) async fn count(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
) -> ApiResult<Json<StockCountView>> {
    Ok(Json(
        cx.db
            .stock_doc()
            .stock_count_get(&cx.session.actor, id)
            .await?,
    ))
}

pub(crate) async fn count_sheet(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<StockCountLineView>>> {
    let date = date_q(&q, "date")?;
    let warehouse = opt(&q, "warehouse").unwrap_or_default();
    Ok(Json(
        cx.db
            .stock_doc()
            .stock_count_sheet(&cx.session.actor, date, warehouse)
            .await?,
    ))
}

pub(crate) async fn count_create(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<StockCountInput>,
) -> ApiResult<Json<StockCountView>> {
    Ok(Json(
        cx.db
            .stock_doc()
            .stock_count_create(&cx.session.actor, &b)
            .await?,
    ))
}

pub(crate) async fn count_update(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
    ApiJson(b): ApiJson<StockCountInput>,
) -> ApiResult<Json<StockCountView>> {
    Ok(Json(
        cx.db
            .stock_doc()
            .stock_count_update(&cx.session.actor, id, &b)
            .await?,
    ))
}

pub(crate) async fn count_process(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
) -> ApiResult<Json<StockCountView>> {
    Ok(Json(
        cx.db
            .stock_doc()
            .stock_count_process(&cx.session.actor, id)
            .await?,
    ))
}

pub(crate) async fn count_reopen(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
    ApiJson(b): ApiJson<StockDocAction>,
) -> ApiResult<Json<StockCountView>> {
    Ok(Json(
        cx.db
            .stock_doc()
            .stock_count_reopen(&cx.session.actor, id, &b)
            .await?,
    ))
}

pub(crate) async fn count_cancel(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
    ApiJson(b): ApiJson<StockDocAction>,
) -> ApiResult<Json<crate::OkOut>> {
    cx.db
        .stock_doc()
        .stock_count_cancel(&cx.session.actor, id, &b)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}

pub(crate) async fn count_resolve(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
    ApiJson(b): ApiJson<CountResolutionInput>,
) -> ApiResult<Json<StockCountView>> {
    Ok(Json(
        cx.db
            .stock_doc()
            .stock_count_resolve(&cx.session.actor, id, &b)
            .await?,
    ))
}

pub(crate) async fn count_unresolve(
    axum::Extension(cx): Cx,
    Path((id, rid)): Path<(i64, i64)>,
    ApiJson(b): ApiJson<StockDocAction>,
) -> ApiResult<Json<StockCountView>> {
    Ok(Json(
        cx.db
            .stock_doc()
            .stock_count_unresolve(&cx.session.actor, id, rid, &b)
            .await?,
    ))
}

pub(crate) async fn provision_sheet(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<ProvisionView>> {
    let as_of = date_q(&q, "as_of")?;
    Ok(Json(
        cx.db
            .stock_doc()
            .stock_provision_sheet(&cx.session.actor, as_of, opt(&q, "account"))
            .await?,
    ))
}

pub(crate) async fn provisions(axum::Extension(cx): Cx) -> ApiResult<Json<Vec<ProvisionView>>> {
    Ok(Json(
        cx.db
            .stock_doc()
            .stock_provisions(&cx.session.actor)
            .await?,
    ))
}

pub(crate) async fn provision_post(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<ProvisionInput>,
) -> ApiResult<Json<ProvisionView>> {
    Ok(Json(
        cx.db
            .stock_doc()
            .stock_provision_post(&cx.session.actor, &b)
            .await?,
    ))
}

pub(crate) async fn provision_cancel(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
    ApiJson(b): ApiJson<StockDocAction>,
) -> ApiResult<Json<crate::OkOut>> {
    cx.db
        .stock_doc()
        .stock_provision_cancel(&cx.session.actor, id, &b)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}

pub(crate) async fn norms(axum::Extension(cx): Cx) -> ApiResult<Json<Vec<NormView>>> {
    Ok(Json(cx.db.stock_doc().item_norms(&cx.session.actor).await?))
}

pub(crate) async fn set_norm(
    axum::Extension(cx): Cx,
    Path(code): Path<String>,
    ApiJson(b): ApiJson<NormInput>,
) -> ApiResult<Json<NormView>> {
    Ok(Json(
        cx.db
            .stock_doc()
            .set_item_norm(&cx.session.actor, &code, &b)
            .await?,
    ))
}
