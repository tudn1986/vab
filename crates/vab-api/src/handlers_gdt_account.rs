use crate::gdt_account::{self, GdtAccountView, MAX_FAILURES};
use crate::handlers_gdt_ds::company_tax;
use crate::{ApiJson, ApiResult, Ctx};
use axum::Json;
use serde::Deserialize;
use time::format_description::well_known::Rfc3339;
use vab_app::AppError;

type Cx = axum::Extension<Ctx>;

#[derive(Deserialize, utoipa::ToSchema)]
pub struct GdtAccountInput {
    pub username: String,
    pub password: String,
}

pub(crate) async fn get(axum::Extension(cx): Cx) -> ApiResult<Json<GdtAccountView>> {
    Ok(Json(gdt_account::view(
        &cx.state,
        &cx.code,
        &company_tax(&cx).await,
    )?))
}

pub(crate) async fn put(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<GdtAccountInput>,
) -> ApiResult<Json<GdtAccountView>> {
    let by = &cx.session.actor.username;
    let at = time::OffsetDateTime::now_utc()
        .replace_nanosecond(0)
        .map_err(AppError::internal)?
        .format(&Rfc3339)
        .map_err(AppError::internal)?;
    let v = gdt_account::save(
        &cx.state,
        &cx.code,
        &company_tax(&cx).await,
        &b.username,
        &b.password,
        by,
        &at,
    )?;
    cx.db
        .gdt_account_event(by, "gdt_account_saved", &v.username, "")
        .await?;
    Ok(Json(v))
}

pub(crate) async fn delete(axum::Extension(cx): Cx) -> ApiResult<Json<GdtAccountView>> {
    if let Some(username) = gdt_account::remove(&cx.state, &cx.code)? {
        cx.db
            .gdt_account_event(
                &cx.session.actor.username,
                "gdt_account_removed",
                &username,
                "",
            )
            .await?;
    }
    Ok(Json(gdt_account::view(
        &cx.state,
        &cx.code,
        &company_tax(&cx).await,
    )?))
}

pub(crate) async fn login_saved(cx: &Ctx, captcha: &str) -> Result<String, AppError> {
    let by = &cx.session.actor.username;
    let acc = gdt_account::open(&cx.state, &cx.code, &company_tax(cx).await)?;
    match cx
        .state
        .gdt
        .login(&cx.token, &acc.username, &acc.password, captcha)
        .await
    {
        Ok(u) => {
            gdt_account::record(&cx.state, &cx.code, &acc, false)?;
            cx.db
                .gdt_account_event(by, "gdt_account_used", &u, "")
                .await?;
            Ok(u)
        }
        Err(mut e) if e.code == "gdt_login_failed" => {
            let n = gdt_account::record(&cx.state, &cx.code, &acc, true)?;
            if !e.message_vi.ends_with(['.', '!', '?', ')']) {
                e.message_vi.push('.');
            }
            if n >= MAX_FAILURES {
                cx.db
                    .gdt_account_event(
                        by,
                        "gdt_account_paused",
                        &acc.username,
                        &format!("Cổng từ chối {n} lần liền"),
                    )
                    .await?;
                e.message_vi.push_str(&format!(
                    " VAB tạm ngừng dùng tài khoản đã lưu sau {n} lần bị từ chối, để tránh Cổng khóa tài khoản: nhập lại mật khẩu ở Thiết lập, Cổng hóa đơn điện tử."
                ));
            } else if n > 0 {
                e.message_vi.push_str(&format!(
                    " Nếu mật khẩu Cổng đã đổi, lưu lại ở Thiết lập, Cổng hóa đơn điện tử. Bị từ chối thêm {} lần nữa thì VAB tạm ngừng dùng tài khoản đã lưu.",
                    MAX_FAILURES - n
                ));
            }
            Err(e)
        }
        Err(e) => Err(e),
    }
}
