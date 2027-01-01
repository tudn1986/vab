use crate::handlers_core::date_q;
use crate::{ApiResult, Ctx};
use axum::Json;
use axum::extract::Query;
use axum::http::HeaderMap;
use std::collections::HashMap;
use vab_app::AppError;

type Cx = axum::Extension<Ctx>;
type Q = Query<HashMap<String, String>>;

fn need<'a>(q: &'a HashMap<String, String>, k: &str, what: &str) -> Result<&'a str, AppError> {
    q.get(k)
        .map(String::as_str)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| AppError::bad_request("invalid_input", format!("Thiếu {what} ({k}).")))
}

pub(crate) async fn balances(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<vab_app::partners::PartnerBalances>> {
    let account = need(&q, "account", "số tài khoản")?;
    let from = date_q(&q, "from")?;
    let to = date_q(&q, "to")?;
    if let Some(currency) = q.get("currency").filter(|s| !s.trim().is_empty()) {
        return Ok(Json(
            cx.db
                .partner_balances_fc(&cx.session.actor, account, from, to, currency)
                .await?,
        ));
    }
    Ok(Json(
        cx.db
            .partner_balances_by(
                &cx.session.actor,
                account,
                from,
                to,
                q.get("group_by").map(String::as_str),
            )
            .await?,
    ))
}

pub(crate) async fn aging(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<vab_app::partners::PartnerAging>> {
    let account = need(&q, "account", "số tài khoản")?;
    let as_of = date_q(&q, "as_of")?;
    let bounds: Option<Vec<i64>> = match q.get("bounds").filter(|s| !s.trim().is_empty()) {
        None => None,
        Some(s) => Some(
            s.split(',')
                .map(|x| x.trim().parse::<i64>())
                .collect::<Result<Vec<_>, _>>()
                .map_err(|_| {
                    AppError::bad_request(
                        "invalid_input",
                        "bounds phải là danh sách số ngày cách nhau bằng dấu phẩy, ví dụ 30,60,90.",
                    )
                })?,
        ),
    };
    if let Some(currency) = q.get("currency").filter(|s| !s.trim().is_empty()) {
        return Ok(Json(
            cx.db
                .partner_aging_fc(
                    &cx.session.actor,
                    account,
                    as_of,
                    bounds.as_deref(),
                    q.get("owed_side").map(String::as_str),
                    q.get("basis").map(String::as_str),
                    currency,
                )
                .await?,
        ));
    }
    Ok(Json(
        cx.db
            .partner_aging_by(
                &cx.session.actor,
                account,
                as_of,
                bounds.as_deref(),
                q.get("owed_side").map(String::as_str),
                q.get("basis").map(String::as_str),
            )
            .await?,
    ))
}

pub(crate) async fn open_docs(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<vab_app::partners::DebtDocs>> {
    let account = need(&q, "account", "số tài khoản")?;
    let object = need(&q, "object", "mã đối tượng")?;
    let as_of = date_q(&q, "as_of")?;
    Ok(Json(
        cx.db
            .debt_docs(&cx.session.actor, account, object, as_of)
            .await?,
    ))
}

pub(crate) async fn offsets(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<vab_app::partners::DebtOffsetRow>>> {
    let account = need(&q, "account", "số tài khoản")?;
    let object = q.get("object").map(String::as_str).unwrap_or("");
    Ok(Json(
        cx.db
            .debt_offsets(&cx.session.actor, account, object)
            .await?,
    ))
}

pub(crate) async fn save_offsets(
    axum::Extension(cx): Cx,
    crate::ApiJson(b): crate::ApiJson<vab_app::partners::DebtOffsetInput>,
) -> ApiResult<Json<Vec<vab_app::partners::DebtOffsetRow>>> {
    Ok(Json(cx.db.save_offsets(&cx.session.actor, &b).await?))
}

pub(crate) async fn settle(
    axum::Extension(cx): Cx,
    h: HeaderMap,
    crate::ApiJson(b): crate::ApiJson<vab_app::partners::SettlementInput>,
) -> ApiResult<Json<vab_app::partners::SettlementView>> {
    let key = h
        .get("idempotency-key")
        .and_then(|v| v.to_str().ok())
        .filter(|s| !s.is_empty());
    Ok(Json(
        cx.db.settle_by_invoice(&cx.session.actor, &b, key).await?,
    ))
}

pub(crate) async fn delete_offset(
    axum::Extension(cx): Cx,
    axum::extract::Path(id): axum::extract::Path<i64>,
) -> ApiResult<Json<crate::OkOut>> {
    cx.db.delete_offset(&cx.session.actor, id).await?;
    Ok(Json(crate::OkOut { ok: true }))
}
