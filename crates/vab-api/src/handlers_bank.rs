use crate::{ApiJson, ApiResult, Ctx};
use axum::Json;
use axum::extract::{Path, Query};
use std::collections::HashMap;
use vab_app::AppError;
use vab_app::bank::*;
use vab_domain::dates::parse_date;

#[derive(serde::Serialize, utoipa::ToSchema)]
pub struct MatchedOut {
    pub matched: usize,
}

type Cx = axum::Extension<Ctx>;
type Q = Query<HashMap<String, String>>;

fn arg<'a>(q: &'a HashMap<String, String>, k: &str) -> Result<&'a str, AppError> {
    q.get(k)
        .map(String::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::bad_request("invalid_input", format!("Thiếu tham số {k}.")))
}

pub(crate) async fn view(axum::Extension(cx): Cx, Query(q): Q) -> ApiResult<Json<BankRecView>> {
    let account = arg(&q, "account")?;
    let currency = q.get("currency").map_or("", String::as_str);
    let from = parse_date(arg(&q, "from")?).map_err(AppError::from)?;
    let to = parse_date(arg(&q, "to")?).map_err(AppError::from)?;
    Ok(Json(
        cx.db
            .bank()
            .bank_view(&cx.session.actor, account, currency, from, to)
            .await?,
    ))
}

pub(crate) async fn set_balance(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<BankStmtBalanceInput>,
) -> ApiResult<Json<crate::OkOut>> {
    cx.db.bank().bank_set_balance(&cx.session.actor, &b).await?;
    Ok(Json(crate::OkOut { ok: true }))
}

pub(crate) async fn import_lines(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<BankImportInput>,
) -> ApiResult<Json<BankImportResult>> {
    Ok(Json(cx.db.bank().bank_import(&cx.session.actor, &b).await?))
}

pub(crate) async fn auto_match(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<BankAutoInput>,
) -> ApiResult<Json<MatchedOut>> {
    let n = cx.db.bank().bank_auto_match(&cx.session.actor, &b).await?;
    Ok(Json(MatchedOut { matched: n }))
}

pub(crate) async fn match_one(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<BankMatchInput>,
) -> ApiResult<Json<crate::OkOut>> {
    cx.db.bank().bank_match(&cx.session.actor, &b).await?;
    Ok(Json(crate::OkOut { ok: true }))
}

pub(crate) async fn unmatch(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<BankUnmatchInput>,
) -> ApiResult<Json<crate::OkOut>> {
    cx.db
        .bank()
        .bank_unmatch(&cx.session.actor, b.stmt_id)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}

pub(crate) async fn delete(
    axum::Extension(cx): Cx,
    Path(id): Path<String>,
) -> ApiResult<Json<crate::OkOut>> {
    let id: i64 = id
        .parse()
        .map_err(|_| AppError::bad_request("invalid_input", "Mã không hợp lệ."))?;
    cx.db.bank().bank_delete(&cx.session.actor, id).await?;
    Ok(Json(crate::OkOut { ok: true }))
}

pub(crate) async fn match_group(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<BankGroupInput>,
) -> ApiResult<Json<crate::OkOut>> {
    cx.db.bank().bank_match_group(&cx.session.actor, &b).await?;
    Ok(Json(crate::OkOut { ok: true }))
}

pub(crate) async fn voucher(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<BankVoucherInput>,
) -> ApiResult<Json<BankVoucherResult>> {
    Ok(Json(
        cx.db.bank().bank_voucher(&cx.session.actor, &b).await?,
    ))
}

pub(crate) async fn voucher_batch(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<BankBatchInput>,
) -> ApiResult<Json<BankBatchResult>> {
    Ok(Json(
        cx.db
            .bank()
            .bank_voucher_batch(&cx.session.actor, &b)
            .await?,
    ))
}

pub(crate) async fn rules(axum::Extension(cx): Cx) -> ApiResult<Json<Vec<BankRuleView>>> {
    Ok(Json(cx.db.bank().list_bank_rules(&cx.session.actor).await?))
}

pub(crate) async fn create_rule(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<BankRuleInput>,
) -> ApiResult<Json<BankRuleView>> {
    Ok(Json(
        cx.db.bank().create_bank_rule(&cx.session.actor, &b).await?,
    ))
}

pub(crate) async fn update_rule(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
    ApiJson(b): ApiJson<BankRuleInput>,
) -> ApiResult<Json<BankRuleView>> {
    Ok(Json(
        cx.db
            .bank()
            .update_bank_rule(&cx.session.actor, id, &b)
            .await?,
    ))
}

pub(crate) async fn delete_rule(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
) -> ApiResult<Json<crate::OkOut>> {
    cx.db.bank().delete_bank_rule(&cx.session.actor, id).await?;
    Ok(Json(crate::OkOut { ok: true }))
}
