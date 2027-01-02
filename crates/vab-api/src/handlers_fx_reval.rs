use crate::handlers_core::date_q;
use crate::{ApiJson, ApiResult, Ctx, OkOut};
use axum::Json;
use axum::extract::{Path, Query};
use std::collections::HashMap;
use vab_app::AppError;
use vab_app::fx_reval::*;

type Cx = axum::Extension<Ctx>;
type Q = Query<HashMap<String, String>>;

pub(crate) async fn list(cx: Cx, Query(q): Q) -> ApiResult<Json<FxDocList>> {
    let pick = |k: &str| q.get(k).filter(|s| !s.is_empty()).cloned();
    let filter = FxDocFilter {
        from: pick("from"),
        to: pick("to"),
        status: pick("status"),
        q: pick("q"),
    };
    Ok(Json(
        cx.db
            .fx_reval()
            .list_docs(&cx.session.actor, &filter)
            .await?,
    ))
}

pub(crate) async fn get(cx: Cx, Path(id): Path<String>) -> ApiResult<Json<FxDocView>> {
    Ok(Json(
        cx.db.fx_reval().get_doc(&cx.session.actor, &id).await?,
    ))
}

pub(crate) async fn plan(cx: Cx, ApiJson(b): ApiJson<FxDocInput>) -> ApiResult<Json<FxPlanView>> {
    Ok(Json(cx.db.fx_reval().plan(&cx.session.actor, &b).await?))
}

pub(crate) async fn create(cx: Cx, ApiJson(b): ApiJson<FxDocInput>) -> ApiResult<Json<FxDocView>> {
    Ok(Json(
        cx.db.fx_reval().create_doc(&cx.session.actor, &b).await?,
    ))
}

pub(crate) async fn update(
    cx: Cx,
    Path(id): Path<String>,
    ApiJson(b): ApiJson<FxDocInput>,
) -> ApiResult<Json<FxDocView>> {
    Ok(Json(
        cx.db
            .fx_reval()
            .update_doc(&cx.session.actor, &id, &b)
            .await?,
    ))
}

pub(crate) async fn remove(cx: Cx, Path(id): Path<String>) -> ApiResult<Json<OkOut>> {
    cx.db.fx_reval().delete_doc(&cx.session.actor, &id).await?;
    Ok(Json(OkOut { ok: true }))
}

pub(crate) async fn post(
    cx: Cx,
    Path(id): Path<String>,
    ApiJson(b): ApiJson<FxPostInput>,
) -> ApiResult<Json<FxDocView>> {
    Ok(Json(
        cx.db
            .fx_reval()
            .post_doc(&cx.session.actor, &id, &b)
            .await?,
    ))
}

pub(crate) async fn unpost(
    cx: Cx,
    Path(id): Path<String>,
    ApiJson(b): ApiJson<FxUnpostInput>,
) -> ApiResult<Json<FxDocView>> {
    Ok(Json(
        cx.db
            .fx_reval()
            .unpost_doc(&cx.session.actor, &id, &b.reason)
            .await?,
    ))
}

pub(crate) async fn state(cx: Cx, Query(q): Q) -> ApiResult<Json<FxStateView>> {
    let date = date_q(&q, "date")?;
    Ok(Json(cx.db.fx_reval().state(&cx.session.actor, date).await?))
}

pub(crate) async fn exclusions(cx: Cx) -> ApiResult<Json<Vec<FxExclusionView>>> {
    Ok(Json(
        cx.db.fx_reval().list_exclusions(&cx.session.actor).await?,
    ))
}

pub(crate) async fn add_exclusion(
    cx: Cx,
    ApiJson(b): ApiJson<FxExclusionInput>,
) -> ApiResult<Json<FxExclusionView>> {
    Ok(Json(
        cx.db
            .fx_reval()
            .add_exclusion(&cx.session.actor, &b)
            .await?,
    ))
}

pub(crate) async fn remove_exclusion(cx: Cx, Path(id): Path<String>) -> ApiResult<Json<OkOut>> {
    let id: i64 = id
        .parse()
        .map_err(|_| AppError::not_found("khai phần không đánh giá lại"))?;
    cx.db
        .fx_reval()
        .remove_exclusion(&cx.session.actor, id)
        .await?;
    Ok(Json(OkOut { ok: true }))
}

pub(crate) async fn settings(cx: Cx) -> ApiResult<Json<FxRevalSettings>> {
    Ok(Json(
        cx.db.fx_reval().reval_settings(&cx.session.actor).await?,
    ))
}

pub(crate) async fn save_settings(
    cx: Cx,
    ApiJson(b): ApiJson<FxRevalSettings>,
) -> ApiResult<Json<FxRevalSettings>> {
    Ok(Json(
        cx.db
            .fx_reval()
            .save_reval_settings(&cx.session.actor, &b)
            .await?,
    ))
}
