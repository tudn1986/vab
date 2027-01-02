use crate::{ApiJson, ApiResult, Ctx};
use axum::Json;
use axum::extract::{Path, Query};
use std::collections::HashMap;
use vab_app::AppError;
use vab_app::listing::{
    GridPage, ViewDefaultInput, ViewTemplateInput, ViewTemplateVersion, ViewTemplateView,
    parse_query,
};

type Cx = axum::Extension<Ctx>;
type Q = Query<HashMap<String, String>>;

pub(crate) async fn voucher_grid(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<GridPage>> {
    let g = parse_query(&q)?;
    Ok(Json(
        cx.db.listing().voucher_grid(&cx.session.actor, &g).await?,
    ))
}

pub(crate) async fn trade_grid(axum::Extension(cx): Cx, Query(q): Q) -> ApiResult<Json<GridPage>> {
    let g = parse_query(&q)?;
    let kind = q.get("kind").cloned().unwrap_or_default();
    Ok(Json(
        cx.db
            .listing()
            .trade_grid(&cx.session.actor, &kind, &g)
            .await?,
    ))
}

fn screen_of(q: &HashMap<String, String>) -> Result<String, AppError> {
    q.get("screen")
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::bad_request("invalid_input", "Thiếu màn hình của mẫu (screen)."))
}

pub(crate) async fn list_templates(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<ViewTemplateView>>> {
    let s = screen_of(&q)?;
    Ok(Json(
        cx.db
            .listing()
            .list_view_templates(&cx.session.actor, &s)
            .await?,
    ))
}

pub(crate) async fn create_template(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<ViewTemplateInput>,
) -> ApiResult<Json<ViewTemplateView>> {
    Ok(Json(
        cx.db
            .listing()
            .create_view_template(&cx.session.actor, &b)
            .await?,
    ))
}

pub(crate) async fn update_template(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
    ApiJson(b): ApiJson<ViewTemplateInput>,
) -> ApiResult<Json<ViewTemplateView>> {
    Ok(Json(
        cx.db
            .listing()
            .update_view_template(&cx.session.actor, id, &b)
            .await?,
    ))
}

pub(crate) async fn delete_template(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
) -> ApiResult<Json<ViewTemplateView>> {
    Ok(Json(
        cx.db
            .listing()
            .delete_view_template(&cx.session.actor, id)
            .await?,
    ))
}

pub(crate) async fn template_history(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
) -> ApiResult<Json<Vec<ViewTemplateVersion>>> {
    Ok(Json(
        cx.db
            .listing()
            .view_template_history(&cx.session.actor, id)
            .await?,
    ))
}

pub(crate) async fn restore_template(
    axum::Extension(cx): Cx,
    Path((id, version)): Path<(i64, i64)>,
) -> ApiResult<Json<ViewTemplateView>> {
    Ok(Json(
        cx.db
            .listing()
            .restore_view_template(&cx.session.actor, id, version)
            .await?,
    ))
}

pub(crate) async fn get_default(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<ViewDefaultInput>> {
    let s = screen_of(&q)?;
    Ok(Json(
        cx.db.listing().view_default(&cx.session.actor, &s).await?,
    ))
}

pub(crate) async fn set_default(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<ViewDefaultInput>,
) -> ApiResult<Json<ViewDefaultInput>> {
    Ok(Json(
        cx.db
            .listing()
            .set_view_default(&cx.session.actor, &b)
            .await?,
    ))
}
