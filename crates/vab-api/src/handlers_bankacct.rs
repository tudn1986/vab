use crate::handlers_core::{ActiveBody, id};
use crate::{ApiJson, ApiResult, Ctx};
use axum::Json;
use axum::extract::{Path, Query};
use std::collections::HashMap;
use vab_app::AppError;
use vab_app::bankacct::{BankAccountRow, NewBankAccountInput, UpdateBankAccountInput};
use vab_domain::BankAccountId;
use vab_reports::deposit::{DepositBook, DepositSummary};

type Cx = axum::Extension<Ctx>;
type Q = Query<HashMap<String, String>>;

pub(crate) async fn list_bank_accounts(
    axum::Extension(cx): Cx,
) -> ApiResult<Json<Vec<BankAccountRow>>> {
    Ok(Json(
        cx.db
            .bank_accounts()
            .list_bank_accounts(&cx.session.actor)
            .await?,
    ))
}

pub(crate) async fn add_bank_account(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<NewBankAccountInput>,
) -> ApiResult<Json<BankAccountRow>> {
    Ok(Json(
        cx.db
            .bank_accounts()
            .add_bank_account(&cx.session.actor, &b)
            .await?,
    ))
}

pub(crate) async fn update_bank_account(
    axum::Extension(cx): Cx,
    Path(bid): Path<String>,
    ApiJson(b): ApiJson<UpdateBankAccountInput>,
) -> ApiResult<Json<BankAccountRow>> {
    let bid: BankAccountId = id(&bid)?;
    Ok(Json(
        cx.db
            .bank_accounts()
            .update_bank_account(&cx.session.actor, bid, &b)
            .await?,
    ))
}

pub(crate) async fn set_bank_account_active(
    axum::Extension(cx): Cx,
    Path(bid): Path<String>,
    ApiJson(b): ApiJson<ActiveBody>,
) -> ApiResult<Json<crate::OkOut>> {
    let bid: BankAccountId = id(&bid)?;
    cx.db
        .bank_accounts()
        .set_bank_account_active(&cx.session.actor, bid, b.active)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}

pub(crate) async fn bank_account_q(
    cx: &Ctx,
    q: &HashMap<String, String>,
) -> Result<BankAccountRow, AppError> {
    let raw = q
        .get("bank_account")
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            AppError::bad_request("invalid_input", "Thiếu tài khoản ngân hàng (bank_account).")
        })?;
    let bid: BankAccountId = id(raw)?;
    cx.db
        .bank_accounts()
        .list_bank_accounts(&cx.session.actor)
        .await?
        .into_iter()
        .find(|a| a.id == bid)
        .ok_or_else(|| AppError::not_found("tài khoản ngân hàng"))
}

pub(crate) async fn deposit_book(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<DepositBook>> {
    let acct = bank_account_q(&cx, &q).await?;
    Ok(Json(
        vab_reports::deposit::deposit_book(
            &crate::handlers_books::ledger_of(&cx).await?,
            &acct,
            crate::handlers_core::date_q(&q, "from")?,
            crate::handlers_core::date_q(&q, "to")?,
            crate::handlers_books::book_opts(&q),
        )
        .await?,
    ))
}

pub(crate) async fn deposit_summary(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<DepositSummary>> {
    let accounts = cx
        .db
        .bank_accounts()
        .list_bank_accounts(&cx.session.actor)
        .await?;
    Ok(Json(
        vab_reports::deposit::deposit_summary(
            &crate::handlers_books::ledger_of(&cx).await?,
            &accounts,
            crate::handlers_core::date_q(&q, "from")?,
            crate::handlers_core::date_q(&q, "to")?,
            crate::handlers_books::book_opts(&q),
        )
        .await?,
    ))
}
