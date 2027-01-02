use crate::handlers_core::date_q;
use crate::handlers_taxreturn::gtgt01_form;
use crate::{ApiJson, ApiResult, Ctx};
use axum::Json;
use axum::extract::{Path, Query};
use std::collections::HashMap;
use vab_app::AppError;
use vab_app::stock::StockCancelInput;
use vab_app::vat::VatOffsetInput;

type Cx = axum::Extension<Ctx>;
type Q = Query<HashMap<String, String>>;

pub(crate) async fn summary(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<vab_reports::vat::VatSummary>> {
    let v = vab_reports::vat::summary(
        &crate::handlers_books::ledger_of(&cx).await?,
        date_q(&q, "from")?,
        date_q(&q, "to")?,
    )
    .await?;
    Ok(Json(
        crate::handlers_core::reviewed(&cx, vab_reports::review::VAT_SUMMARY, v).await?,
    ))
}

pub(crate) async fn return_01gtgt(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<vab_reports::gtgt01::Gtgt01Form>> {
    let (from, to) = (date_q(&q, "from")?, date_q(&q, "to")?);
    Ok(Json(gtgt01_form(&cx, from, to, &q).await?))
}

pub(crate) async fn offset(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<VatOffsetInput>,
) -> ApiResult<Json<vab_app::vat::VatOffsetView>> {
    Ok(Json(
        cx.db
            .vat_ops()
            .vat_offset_post(&cx.session.actor, &b)
            .await?,
    ))
}

pub(crate) async fn offsets(
    axum::Extension(cx): Cx,
) -> ApiResult<Json<Vec<vab_app::vat::VatOffsetView>>> {
    Ok(Json(cx.db.vat_ops().vat_offsets(&cx.session.actor).await?))
}

pub(crate) async fn cancel(
    axum::Extension(cx): Cx,
    Path(id): Path<String>,
    ApiJson(b): ApiJson<StockCancelInput>,
) -> ApiResult<Json<crate::OkOut>> {
    let id: i64 = id
        .parse()
        .map_err(|_| AppError::bad_request("invalid_input", "Mã kết chuyển không hợp lệ."))?;
    cx.db
        .vat_ops()
        .vat_offset_cancel(&cx.session.actor, id, &b)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}
