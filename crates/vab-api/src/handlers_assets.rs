use crate::handlers_core::date_q;
use crate::{ApiJson, ApiResult, Ctx};
use axum::Json;
use axum::extract::{Path, Query};
use std::collections::HashMap;
use vab_app::AppError;
use vab_app::assets::{
    AssetDisposeInput, AssetRunInput, AssetUpdateInput, AssetUpgradeInput, NewAssetInput,
};
use vab_app::stock::StockCancelInput;

type Cx = axum::Extension<Ctx>;
type Q = Query<HashMap<String, String>>;

fn num(s: &str) -> Result<i64, AppError> {
    s.parse()
        .map_err(|_| AppError::bad_request("invalid_input", "Mã thẻ tài sản không hợp lệ."))
}

pub(crate) async fn list(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<vab_app::assets::AssetView>>> {
    let kind = q.get("kind").map(String::as_str).filter(|s| !s.is_empty());
    let active = q.get("active").is_some_and(|v| v == "1" || v == "true");
    Ok(Json(
        cx.db
            .assets()
            .list_assets(&cx.session.actor, kind, active)
            .await?,
    ))
}

pub(crate) async fn add(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<NewAssetInput>,
) -> ApiResult<Json<vab_app::assets::AssetView>> {
    Ok(Json(cx.db.assets().add_asset(&cx.session.actor, &b).await?))
}

pub(crate) async fn update(
    axum::Extension(cx): Cx,
    Path(id): Path<String>,
    ApiJson(b): ApiJson<AssetUpdateInput>,
) -> ApiResult<Json<vab_app::assets::AssetView>> {
    Ok(Json(
        cx.db
            .assets()
            .update_asset_checked(&cx.session.actor, num(&id)?, &b.card, b.expected_version)
            .await?,
    ))
}

pub(crate) async fn get(
    axum::Extension(cx): Cx,
    Path(id): Path<String>,
) -> ApiResult<Json<vab_app::assets::AssetDetail>> {
    Ok(Json(
        cx.db
            .assets()
            .get_asset(&cx.session.actor, num(&id)?)
            .await?,
    ))
}

pub(crate) async fn remove(
    axum::Extension(cx): Cx,
    Path(id): Path<String>,
) -> ApiResult<Json<crate::OkOut>> {
    cx.db
        .assets()
        .delete_asset(&cx.session.actor, num(&id)?)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}

pub(crate) async fn dispose(
    axum::Extension(cx): Cx,
    Path(id): Path<String>,
    ApiJson(b): ApiJson<AssetDisposeInput>,
) -> ApiResult<Json<vab_app::assets::AssetView>> {
    Ok(Json(
        cx.db
            .assets()
            .dispose_asset(&cx.session.actor, num(&id)?, &b)
            .await?,
    ))
}

pub(crate) async fn undispose(
    axum::Extension(cx): Cx,
    Path(id): Path<String>,
    ApiJson(b): ApiJson<StockCancelInput>,
) -> ApiResult<Json<vab_app::assets::AssetView>> {
    Ok(Json(
        cx.db
            .assets()
            .undispose_asset(&cx.session.actor, num(&id)?, &b)
            .await?,
    ))
}

pub(crate) async fn upgrade(
    axum::Extension(cx): Cx,
    Path(id): Path<String>,
    ApiJson(b): ApiJson<AssetUpgradeInput>,
) -> ApiResult<Json<vab_app::assets::AssetView>> {
    Ok(Json(
        cx.db
            .assets()
            .upgrade_asset(&cx.session.actor, num(&id)?, &b)
            .await?,
    ))
}

pub(crate) async fn upgrade_cancel(
    axum::Extension(cx): Cx,
    Path(id): Path<String>,
    ApiJson(b): ApiJson<StockCancelInput>,
) -> ApiResult<Json<vab_app::assets::AssetView>> {
    Ok(Json(
        cx.db
            .assets()
            .cancel_asset_upgrade(&cx.session.actor, num(&id)?, &b)
            .await?,
    ))
}

pub(crate) async fn runs(
    axum::Extension(cx): Cx,
) -> ApiResult<Json<Vec<vab_app::assets::AssetRunRecord>>> {
    Ok(Json(cx.db.assets().assets_runs(&cx.session.actor).await?))
}

pub(crate) async fn run_preview(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<vab_app::assets::AssetRunView>> {
    let m = q.get("month").map(String::as_str).unwrap_or_default();
    let assets = cx.db.assets();
    let actor = &cx.session.actor;
    Ok(Json(
        if q.get("catch_up").is_some_and(|v| v == "1" || v == "true") {
            assets.assets_catch_up_preview(actor, m).await?
        } else {
            assets.assets_run_preview(actor, m).await?
        },
    ))
}

pub(crate) async fn run_post(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<AssetRunInput>,
) -> ApiResult<Json<vab_app::assets::AssetRunView>> {
    let assets = cx.db.assets();
    let actor = &cx.session.actor;
    Ok(Json(if b.catch_up {
        assets.assets_catch_up_post(actor, &b.month).await?
    } else {
        assets.assets_run_post(actor, &b.month).await?
    }))
}

pub(crate) async fn run_cancel(
    axum::Extension(cx): Cx,
    Path(month): Path<String>,
    ApiJson(b): ApiJson<StockCancelInput>,
) -> ApiResult<Json<crate::OkOut>> {
    cx.db
        .assets()
        .assets_run_cancel(&cx.session.actor, &month, &b)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}

pub(crate) async fn reconciliation(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<vab_app::assets::AssetReconciliationRow>>> {
    let as_of = date_q(&q, "as_of")?;
    Ok(Json(
        cx.db
            .assets()
            .assets_reconciliation(&cx.session.actor, as_of)
            .await?,
    ))
}

pub(crate) async fn output_list(
    axum::Extension(cx): Cx,
    Path(id): Path<String>,
) -> ApiResult<Json<Vec<vab_app::assets::AssetOutput>>> {
    Ok(Json(
        cx.db
            .assets()
            .list_asset_output(&cx.session.actor, num(&id)?)
            .await?,
    ))
}

pub(crate) async fn output_set(
    axum::Extension(cx): Cx,
    Path(id): Path<String>,
    ApiJson(b): ApiJson<vab_app::assets::AssetOutputInput>,
) -> ApiResult<Json<Vec<vab_app::assets::AssetOutput>>> {
    Ok(Json(
        cx.db
            .assets()
            .set_asset_output(&cx.session.actor, num(&id)?, &b)
            .await?,
    ))
}

pub(crate) async fn revalue(
    axum::Extension(cx): Cx,
    Path(id): Path<String>,
    ApiJson(b): ApiJson<vab_app::assets::AssetRevalueInput>,
) -> ApiResult<Json<vab_app::assets::AssetView>> {
    Ok(Json(
        cx.db
            .assets()
            .revalue_asset(&cx.session.actor, num(&id)?, &b)
            .await?,
    ))
}

pub(crate) async fn revalue_cancel(
    axum::Extension(cx): Cx,
    Path(id): Path<String>,
    ApiJson(b): ApiJson<StockCancelInput>,
) -> ApiResult<Json<vab_app::assets::AssetView>> {
    Ok(Json(
        cx.db
            .assets()
            .cancel_asset_revalue(&cx.session.actor, num(&id)?, &b)
            .await?,
    ))
}

pub(crate) async fn counts(
    axum::Extension(cx): Cx,
) -> ApiResult<Json<Vec<vab_app::assets::AssetCountSummary>>> {
    Ok(Json(
        cx.db.assets().list_asset_counts(&cx.session.actor).await?,
    ))
}

pub(crate) async fn count_start(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<vab_app::assets::AssetCountInput>,
) -> ApiResult<Json<vab_app::assets::AssetCountView>> {
    Ok(Json(
        cx.db
            .assets()
            .start_asset_count(&cx.session.actor, &b)
            .await?,
    ))
}

pub(crate) async fn count_get(
    axum::Extension(cx): Cx,
    Path(id): Path<String>,
) -> ApiResult<Json<vab_app::assets::AssetCountView>> {
    Ok(Json(
        cx.db
            .assets()
            .get_asset_count(&cx.session.actor, num(&id)?)
            .await?,
    ))
}

pub(crate) async fn count_delete(
    axum::Extension(cx): Cx,
    Path(id): Path<String>,
) -> ApiResult<Json<crate::OkOut>> {
    cx.db
        .assets()
        .delete_asset_count(&cx.session.actor, num(&id)?)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}

pub(crate) async fn count_line(
    axum::Extension(cx): Cx,
    Path(id): Path<String>,
    ApiJson(b): ApiJson<vab_app::assets::AssetCountLineInput>,
) -> ApiResult<Json<vab_app::assets::AssetCountView>> {
    Ok(Json(
        cx.db
            .assets()
            .set_asset_count_line(&cx.session.actor, num(&id)?, &b)
            .await?,
    ))
}

pub(crate) async fn count_extra_add(
    axum::Extension(cx): Cx,
    Path(id): Path<String>,
    ApiJson(b): ApiJson<vab_app::assets::AssetCountExtraInput>,
) -> ApiResult<Json<vab_app::assets::AssetCountView>> {
    Ok(Json(
        cx.db
            .assets()
            .add_asset_count_extra(&cx.session.actor, num(&id)?, &b)
            .await?,
    ))
}

pub(crate) async fn count_extra_remove(
    axum::Extension(cx): Cx,
    Path((id, extra)): Path<(String, String)>,
) -> ApiResult<Json<vab_app::assets::AssetCountView>> {
    Ok(Json(
        cx.db
            .assets()
            .remove_asset_count_extra(&cx.session.actor, num(&id)?, num(&extra)?)
            .await?,
    ))
}

pub(crate) async fn count_close(
    axum::Extension(cx): Cx,
    Path(id): Path<String>,
) -> ApiResult<Json<vab_app::assets::AssetCountView>> {
    Ok(Json(
        cx.db
            .assets()
            .close_asset_count(&cx.session.actor, num(&id)?)
            .await?,
    ))
}

pub(crate) async fn count_reopen(
    axum::Extension(cx): Cx,
    Path(id): Path<String>,
) -> ApiResult<Json<vab_app::assets::AssetCountView>> {
    Ok(Json(
        cx.db
            .assets()
            .reopen_asset_count(&cx.session.actor, num(&id)?)
            .await?,
    ))
}

pub(crate) async fn increase(
    axum::Extension(cx): Cx,
    Path(id): Path<String>,
    ApiJson(b): ApiJson<vab_app::assets::AssetIncreaseInput>,
) -> ApiResult<Json<vab_app::assets::AssetDetail>> {
    Ok(Json(
        cx.db
            .assets()
            .increase_asset(&cx.session.actor, num(&id)?, &b)
            .await?,
    ))
}

pub(crate) async fn increase_cancel(
    axum::Extension(cx): Cx,
    Path(id): Path<String>,
    ApiJson(b): ApiJson<StockCancelInput>,
) -> ApiResult<Json<vab_app::assets::AssetDetail>> {
    Ok(Json(
        cx.db
            .assets()
            .cancel_asset_increase(&cx.session.actor, num(&id)?, &b)
            .await?,
    ))
}
