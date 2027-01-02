use crate::{ApiJson, ApiResult, Ctx};
use axum::Json;
use axum::extract::Query;
use std::collections::HashMap;
use vab_app::fx_issue::*;

type Cx = axum::Extension<Ctx>;
type Q = Query<HashMap<String, String>>;

fn q(m: &HashMap<String, String>, k: &str) -> String {
    m.get(k).cloned().unwrap_or_default()
}

pub(crate) async fn preview(axum::Extension(cx): Cx, Query(m): Q) -> ApiResult<Json<FxIssueView>> {
    let r = FxIssueRange {
        from: q(&m, "from"),
        to: q(&m, "to"),
    };
    Ok(Json(
        cx.db
            .fx_issue()
            .fx_issue_preview(&cx.session.actor, &r)
            .await?,
    ))
}

pub(crate) async fn post(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<FxIssueRange>,
) -> ApiResult<Json<FxIssueView>> {
    Ok(Json(
        cx.db
            .fx_issue()
            .fx_issue_post(&cx.session.actor, &b)
            .await?,
    ))
}

pub(crate) async fn sources(
    axum::Extension(cx): Cx,
    Query(m): Q,
) -> ApiResult<Json<FxIssueSourceView>> {
    Ok(Json(
        cx.db
            .fx_issue()
            .fx_issue_sources(&cx.session.actor, &q(&m, "line"))
            .await?,
    ))
}

pub(crate) async fn picks(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<FxPickInput>,
) -> ApiResult<Json<FxIssueSourceView>> {
    Ok(Json(
        cx.db
            .fx_issue()
            .set_fx_issue_picks(&cx.session.actor, &b)
            .await?,
    ))
}

pub(crate) async fn method(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<FxMethodInput>,
) -> ApiResult<Json<FxMethodView>> {
    Ok(Json(
        cx.db
            .fx_issue()
            .set_fx_issue_method(&cx.session.actor, &b)
            .await?,
    ))
}
