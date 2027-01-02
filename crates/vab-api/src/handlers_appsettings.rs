use crate::{ApiJson, ApiResult, Ctx};
use axum::Json;
use axum::extract::Path;
use vab_app::appsettings::{AppSettingInput, AppSettingView, VatPeriodInput, VatPeriodView};

type Cx = axum::Extension<Ctx>;

pub(crate) async fn my_prefs(
    axum::Extension(cx): axum::Extension<crate::Ctx>,
) -> ApiResult<Json<std::collections::BTreeMap<String, String>>> {
    Ok(Json(cx.db.user_prefs(&cx.session.actor).await?))
}

pub(crate) async fn put_my_pref(
    axum::Extension(cx): axum::Extension<crate::Ctx>,
    Path(key): Path<String>,
    ApiJson(b): ApiJson<AppSettingInput>,
) -> ApiResult<Json<crate::OkOut>> {
    cx.db
        .set_user_pref(&cx.session.actor, &key, &b.value)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}

#[derive(serde::Serialize, utoipa::ToSchema)]
pub struct KeepSessionOut {
    pub on: bool,
}

pub(crate) async fn keep_session(
    axum::Extension(cx): axum::Extension<crate::Ctx>,
) -> ApiResult<Json<KeepSessionOut>> {
    Ok(Json(KeepSessionOut {
        on: cx.db.keep_session().await?,
    }))
}

pub(crate) async fn get_setting(
    axum::Extension(cx): Cx,
    Path(key): Path<String>,
) -> ApiResult<Json<AppSettingView>> {
    Ok(Json(
        cx.db
            .appsettings()
            .get_app_setting(&cx.session.actor, &key)
            .await?,
    ))
}

pub(crate) async fn put_setting(
    axum::Extension(cx): Cx,
    Path(key): Path<String>,
    ApiJson(b): ApiJson<AppSettingInput>,
) -> ApiResult<Json<AppSettingView>> {
    Ok(Json(
        cx.db
            .appsettings()
            .set_app_setting(&cx.session.actor, &key, &b)
            .await?,
    ))
}

pub(crate) async fn get_vat_period(axum::Extension(cx): Cx) -> ApiResult<Json<VatPeriodView>> {
    Ok(Json(
        cx.db.appsettings().vat_period(&cx.session.actor).await?,
    ))
}

pub(crate) async fn change_vat_period(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<VatPeriodInput>,
) -> ApiResult<Json<VatPeriodView>> {
    Ok(Json(
        cx.db
            .appsettings()
            .change_vat_period(&cx.session.actor, &b)
            .await?,
    ))
}

pub(crate) async fn get_default_accounts(
    axum::Extension(cx): Cx,
) -> ApiResult<Json<AppSettingView>> {
    Ok(Json(
        cx.db
            .appsettings()
            .default_accounts(&cx.session.actor)
            .await?,
    ))
}
