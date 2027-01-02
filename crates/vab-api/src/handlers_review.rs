use crate::{ApiJson, ApiResult, Ctx};
use axum::Json;
use axum::extract::Path;
use vab_app::review::{ReviewItem, ReviewSignInput};

type Cx = axum::Extension<Ctx>;

async fn defs(cx: &crate::Ctx) -> Result<Vec<vab_app::review::ReviewDef>, vab_app::AppError> {
    let pack = cx.db.rule_catalog().await?;
    Ok(vab_reports::review::catalog(&pack))
}

pub(crate) async fn list(axum::Extension(cx): Cx) -> ApiResult<Json<Vec<ReviewItem>>> {
    let v = cx
        .db
        .review()
        .list_review_items(&cx.session.actor, &defs(&cx).await?)
        .await?;
    Ok(Json(v))
}

pub(crate) async fn sign(
    axum::Extension(cx): Cx,
    Path(code): Path<String>,
    ApiJson(b): ApiJson<ReviewSignInput>,
) -> ApiResult<Json<ReviewItem>> {
    let v = cx
        .db
        .review()
        .sign_review_item(&cx.session.actor, &code, &b)
        .await?;
    Ok(Json(v))
}

pub(crate) async fn unsign(
    axum::Extension(cx): Cx,
    Path(code): Path<String>,
    ApiJson(b): ApiJson<ReviewSignInput>,
) -> ApiResult<Json<ReviewItem>> {
    let v = cx
        .db
        .review()
        .unsign_review_item(&cx.session.actor, &code, &b)
        .await?;
    Ok(Json(v))
}
