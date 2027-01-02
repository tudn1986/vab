use crate::{ApiJson, ApiResult, Ctx};
use axum::Json;
use axum::extract::{Path, Query};
use std::collections::HashMap;
use vab_app::AppError;
use vab_app::assembly::{AssemblyCompleteInput, AssemblyInput, AssemblyView};
use vab_app::stock::StockCancelInput;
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

pub(crate) async fn list(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<AssemblyView>>> {
    Ok(Json(
        cx.db
            .assembly()
            .list_assemblies(
                &cx.session.actor,
                opt_q(&q, "kind"),
                opt_q(&q, "status"),
                opt_date_q(&q, "from")?,
                opt_date_q(&q, "to")?,
            )
            .await?,
    ))
}

pub(crate) async fn get(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
) -> ApiResult<Json<AssemblyView>> {
    Ok(Json(
        cx.db.assembly().get_assembly(&cx.session.actor, id).await?,
    ))
}

pub(crate) async fn add(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<AssemblyInput>,
) -> ApiResult<Json<AssemblyView>> {
    Ok(Json(
        cx.db.assembly().add_assembly(&cx.session.actor, &b).await?,
    ))
}

pub(crate) async fn complete(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
    ApiJson(b): ApiJson<AssemblyCompleteInput>,
) -> ApiResult<Json<AssemblyView>> {
    Ok(Json(
        cx.db
            .assembly()
            .complete_assembly(&cx.session.actor, id, &b)
            .await?,
    ))
}

pub(crate) async fn reopen(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
    ApiJson(b): ApiJson<StockCancelInput>,
) -> ApiResult<Json<AssemblyView>> {
    Ok(Json(
        cx.db
            .assembly()
            .reopen_assembly(&cx.session.actor, id, &b)
            .await?,
    ))
}

pub(crate) async fn cancel(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
    ApiJson(b): ApiJson<StockCancelInput>,
) -> ApiResult<Json<AssemblyView>> {
    Ok(Json(
        cx.db
            .assembly()
            .cancel_assembly(&cx.session.actor, id, &b)
            .await?,
    ))
}
