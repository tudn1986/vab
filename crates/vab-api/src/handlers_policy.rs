use crate::handlers_core::id;
use crate::{ApiJson, ApiResult, Ctx};
use axum::Json;
use axum::extract::Path;
use vab_app::input::UpdateAccountInput;
use vab_app::policy::{PolicyInput, PolicyView};
use vab_domain::account::Account;
use vab_domain::ids::AccountId;

type Cx = axum::Extension<Ctx>;

pub(crate) async fn list_policies(axum::Extension(cx): Cx) -> ApiResult<Json<Vec<PolicyView>>> {
    Ok(Json(cx.db.policy().list_policies(&cx.session.actor).await?))
}

pub(crate) async fn set_policy(
    axum::Extension(cx): Cx,
    Path(key): Path<String>,
    ApiJson(b): ApiJson<PolicyInput>,
) -> ApiResult<Json<PolicyView>> {
    Ok(Json(
        cx.db
            .policy()
            .set_policy(&cx.session.actor, &key, &b)
            .await?,
    ))
}

pub(crate) async fn object_split(
    axum::Extension(cx): Cx,
    Path(aid): Path<String>,
    axum::extract::Query(q): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> ApiResult<Json<vab_app::input::ObjectSplitView>> {
    let aid: AccountId = id(&aid)?;
    let kind = q.get("object_kind").map_or("", String::as_str);
    Ok(Json(
        cx.db
            .catalog_ops()
            .object_split(&cx.session.actor, aid, kind)
            .await?,
    ))
}

pub(crate) async fn apply_object_split(
    axum::Extension(cx): Cx,
    Path(aid): Path<String>,
    ApiJson(b): ApiJson<vab_app::input::ObjectSplitInput>,
) -> ApiResult<Json<Account>> {
    let aid: AccountId = id(&aid)?;
    Ok(Json(
        cx.db
            .catalog_ops()
            .apply_object_split(&cx.session.actor, aid, &b)
            .await?,
    ))
}

pub(crate) async fn update_account(
    axum::Extension(cx): Cx,
    Path(aid): Path<String>,
    ApiJson(b): ApiJson<UpdateAccountInput>,
) -> ApiResult<Json<Account>> {
    let aid: AccountId = id(&aid)?;
    Ok(Json(
        cx.db
            .catalog_ops()
            .update_account(&cx.session.actor, aid, &b)
            .await?,
    ))
}
