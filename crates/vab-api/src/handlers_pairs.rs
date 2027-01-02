use crate::handlers_core::date_q;
use crate::{ApiError, ApiJson, ApiResult, Ctx};
use axum::Json;
use axum::extract::{Path, Query};
use axum::response::{IntoResponse, Response};
use std::collections::HashMap;
use vab_app::AppError;
use vab_app::pairs::{PairCheckInput, PairFinding, PairRule, PairRuleInput};

type Cx = axum::Extension<Ctx>;

pub(crate) async fn rules(axum::Extension(cx): Cx) -> ApiResult<Json<Vec<PairRule>>> {
    Ok(Json(cx.db.pairs().pair_rules(&cx.session.actor).await?))
}

pub(crate) async fn add_rule(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<PairRuleInput>,
) -> ApiResult<Json<PairRule>> {
    Ok(Json(
        cx.db.pairs().pair_rule_add(&cx.session.actor, &b).await?,
    ))
}

pub(crate) async fn update_rule(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
    ApiJson(b): ApiJson<PairRuleInput>,
) -> ApiResult<Json<PairRule>> {
    Ok(Json(
        cx.db
            .pairs()
            .pair_rule_update(&cx.session.actor, id, &b)
            .await?,
    ))
}

pub(crate) async fn delete_rule(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
) -> ApiResult<Json<crate::OkOut>> {
    cx.db
        .pairs()
        .pair_rule_delete(&cx.session.actor, id)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}

pub(crate) async fn check(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<PairCheckInput>,
) -> ApiResult<Json<Vec<PairFinding>>> {
    Ok(Json(cx.db.pairs().pair_check(&cx.session.actor, &b).await?))
}

pub(crate) async fn scan(
    axum::Extension(cx): Cx,
    Query(q): Query<HashMap<String, String>>,
) -> ApiResult<Json<Vec<PairFinding>>> {
    Ok(Json(
        cx.db
            .pairs()
            .pair_scan(&cx.session.actor, date_q(&q, "from")?, date_q(&q, "to")?)
            .await?,
    ))
}

pub(crate) const PREVIEW_HEADER: &str = "x-vab-preview";

const PREVIEWABLE: &[&str] = &[
    "/api/v1/trade/sales",
    "/api/v1/trade/purchases",
    "/api/v1/trade/documents/{id}",
    "/api/v1/trade/documents/{id}/post",
    "/api/v1/trade/offset",
    "/api/v1/trade/adjustments",
    "/api/v1/trade/invoice-receipts",
    "/api/v1/trade/transit-arrivals",
    "/api/v1/trade/purchase-costs",
    "/api/v1/vouchers/save-and-post",
    "/api/v1/stock/opening",
    "/api/v1/stock/receipts",
    "/api/v1/stock/issues",
    "/api/v1/stock/transfers",
    "/api/v1/stock/slips/receipt",
    "/api/v1/stock/slips/issue",
    "/api/v1/stock/slips/transfer",
    "/api/v1/stock/docs",
    "/api/v1/stock/docs/{id}",
    "/api/v1/stock/docs/{id}/post",
    "/api/v1/stock/transits/{id}/receive",
    "/api/v1/stock/costing",
    "/api/v1/stock/costing/items",
    "/api/v1/stock/provisions",
    "/api/v1/assemblies/{id}/complete",
    "/api/v1/assets/runs",
    "/api/v1/assets/{id}/dispose",
    "/api/v1/assets/{id}/increase",
    "/api/v1/assets/{id}/upgrade",
    "/api/v1/assets/{id}/revalue",
    "/api/v1/payroll/runs/{id}/post",
    "/api/v1/payroll/runs/{id}/pay",
    "/api/v1/prodcost/runs",
    "/api/v1/jobcost/runs",
    "/api/v1/overhead/runs",
    "/api/v1/stagecost/runs",
    "/api/v1/deferred-revenues/runs",
    "/api/v1/advances/settlements",
    "/api/v1/vat/offset",
    "/api/v1/cit/runs",
];

pub(crate) fn wants_preview(headers: &axum::http::HeaderMap, method: &str) -> bool {
    method != "GET" && headers.contains_key(PREVIEW_HEADER)
}

pub(crate) async fn run_preview<F: Future<Output = Response>>(path: &str, f: F) -> Response {
    let unsupported = || {
        ApiError(AppError::bad_request(
            "preview_unsupported",
            "Nghiệp vụ này chưa xem trước được bút toán.",
        ))
        .into_response()
    };
    if !PREVIEWABLE.contains(&path) {
        return unsupported();
    }
    let (r, got) = vab_store_sqlite::pairs::preview(f).await;
    if !r.status().is_success() {
        return r;
    }
    match got {
        Some(p) => Json(p).into_response(),
        None => unsupported(),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn previewable_requests_are_endpoints_of_the_table() {
        for p in super::PREVIEWABLE {
            assert!(
                crate::gate::lookup("POST", p).is_some() || crate::gate::lookup("PUT", p).is_some(),
                "{p}"
            );
        }
    }
}
