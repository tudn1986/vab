use crate::{ApiJson, ApiResult, Ctx};
use axum::Json;
use axum::extract::Path;
use vab_app::branch::*;

type Cx = axum::Extension<Ctx>;

pub(crate) async fn list_branches(axum::Extension(cx): Cx) -> ApiResult<Json<Vec<BranchView>>> {
    Ok(Json(cx.db.list_branches().await?))
}

pub(crate) async fn save_branch(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<BranchInput>,
) -> ApiResult<Json<BranchView>> {
    Ok(Json(
        cx.db.branch().save_branch(&cx.session.actor, &b).await?,
    ))
}

pub(crate) async fn delete_branch(
    axum::Extension(cx): Cx,
    Path(code): Path<String>,
) -> ApiResult<Json<crate::OkOut>> {
    cx.db
        .branch()
        .delete_branch(&cx.session.actor, &code)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}

pub(crate) async fn current_branch(axum::Extension(cx): Cx) -> ApiResult<Json<BranchView>> {
    Ok(Json(cx.db.current_branch(&cx.session.actor).await?))
}

pub(crate) async fn set_current_branch(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<BranchPick>,
) -> ApiResult<Json<BranchView>> {
    Ok(Json(cx.db.set_current_branch(&cx.session.actor, &b).await?))
}

pub(crate) async fn voucher_branch(
    axum::Extension(cx): Cx,
    Path(vid): Path<String>,
) -> ApiResult<Json<VoucherBranchView>> {
    let vid: vab_domain::VoucherId = crate::handlers_core::id(&vid)?;
    Ok(Json(
        cx.db
            .branch()
            .voucher_branch(&cx.session.actor, vid)
            .await?,
    ))
}

pub(crate) async fn set_voucher_branch(
    axum::Extension(cx): Cx,
    Path(vid): Path<String>,
    ApiJson(b): ApiJson<BranchPick>,
) -> ApiResult<Json<VoucherBranchView>> {
    let vid: vab_domain::VoucherId = crate::handlers_core::id(&vid)?;
    Ok(Json(
        cx.db
            .branch()
            .set_voucher_branch(&cx.session.actor, vid, &b)
            .await?,
    ))
}

pub(crate) async fn list_user_branches(
    axum::Extension(cx): Cx,
) -> ApiResult<Json<Vec<UserBranchesView>>> {
    Ok(Json(cx.db.user_branches().await?))
}

pub(crate) async fn set_user_branches(
    axum::Extension(cx): Cx,
    Path(uid): Path<String>,
    ApiJson(b): ApiJson<UserBranchesInput>,
) -> ApiResult<Json<UserBranchesView>> {
    let uid: vab_domain::UserId = crate::handlers_core::id(&uid)?;
    Ok(Json(
        cx.db.set_user_branches(&cx.session.actor, uid, &b).await?,
    ))
}
