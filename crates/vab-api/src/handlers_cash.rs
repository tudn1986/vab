use crate::{ApiJson, ApiResult, Ctx};
use axum::Json;
use vab_app::cash_control::CashControl;

type Cx = axum::Extension<Ctx>;

pub(crate) async fn get_control(axum::Extension(cx): Cx) -> ApiResult<Json<CashControl>> {
    let v = cx.db.cashctl().cash_control(&cx.session.actor).await?;
    Ok(Json(v))
}

pub(crate) async fn put_control(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<CashControl>,
) -> ApiResult<Json<CashControl>> {
    let v = cx
        .db
        .cashctl()
        .set_cash_control(&cx.session.actor, &b)
        .await?;
    Ok(Json(v))
}

pub(crate) async fn get_signers(
    axum::Extension(cx): Cx,
) -> ApiResult<Json<vab_app::signers::ReportSigners>> {
    let v = cx.db.signers().report_signers(&cx.session.actor).await?;
    Ok(Json(v))
}

pub(crate) async fn put_signers(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<vab_app::signers::ReportSigners>,
) -> ApiResult<Json<vab_app::signers::ReportSigners>> {
    let v = cx
        .db
        .signers()
        .set_report_signers(&cx.session.actor, &b)
        .await?;
    Ok(Json(v))
}
