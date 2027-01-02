use crate::handlers_core::date_q;
use crate::{ApiResult, Ctx};
use axum::Json;
use axum::extract::Query;
use std::collections::HashMap;
use vab_app::AppError;
use vab_app::drill::{DebtInvoices, DetailQuery};
use vab_domain::permission::{Action, Function};
use vab_reports::books::{ObjectBook, object_books};
use vab_reports::drill::{DetailReport, detail_report};

type Cx = axum::Extension<Ctx>;
type Q = Query<HashMap<String, String>>;

const REST: &str = "Chưa gắn đối tượng";

fn text(q: &HashMap<String, String>, k: &str) -> Option<String> {
    q.get(k)
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
}

fn detail_query(q: &HashMap<String, String>) -> Result<DetailQuery, AppError> {
    let accounts = q
        .get("account")
        .map(String::as_str)
        .unwrap_or("")
        .split(',')
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .collect();
    let mut d = DetailQuery::new(accounts, date_q(q, "from")?, date_q(q, "to")?);
    d.object = text(q, "object");
    d.department = text(q, "department");
    d.expense_item = text(q, "expense_item");
    d.project = text(q, "project");
    d.contract = text(q, "contract");
    d.cost_object = text(q, "cost_object");
    d.statistic = text(q, "statistic");
    d.order = text(q, "order");
    d.buyer = text(q, "buyer");
    d.cost_incurred = q.get("incurred").is_some_and(|v| v == "1");
    d.turnover_only = q.get("turnover").is_some_and(|v| v == "1" || v == "true");
    Ok(d)
}

pub(crate) async fn debt_detail(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<ObjectBook>>> {
    let d = detail_query(&q)?;
    let ok = |a: &String| a.starts_with("131") || a.starts_with("331");
    if d.accounts.len() != 1 || !d.accounts.iter().all(ok) {
        return Err(AppError::bad_request(
            "invalid_input",
            "Sổ chi tiết công nợ chỉ có cho tài khoản 131 và 331.",
        )
        .into());
    }
    let mut books = object_books(
        cx.db.detail_lines_for(&cx.session.actor, &d, true).await?,
        d.from,
    );
    if let Some(i) = books.iter().position(|b| b.object_code.is_empty()) {
        let mut rest = books.remove(i);
        rest.object_name = REST.to_owned();
        books.push(rest);
    }
    Ok(Json(books))
}

pub(crate) async fn debt_invoices(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<DebtInvoices>> {
    let account = text(&q, "account").unwrap_or_default();
    Ok(Json(
        cx.db
            .debt_invoices(
                &account,
                date_q(&q, "as_of")?,
                text(&q, "object").as_deref(),
            )
            .await?,
    ))
}

pub(crate) async fn detail_lines(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<DetailReport>> {
    let d = detail_query(&q)?;
    let lines = cx.db.detail_lines_for(&cx.session.actor, &d, false).await?;
    Ok(Json(detail_report(&d, lines)))
}

pub(crate) async fn cash_item_lines(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<DetailReport>> {
    let actor = &cx.session.actor;
    if !actor.has(Function::CashBooks, Action::USE) && !actor.has(Function::Reports, Action::USE) {
        return Err(AppError::forbidden().into());
    }
    let item = text(&q, "cash_item")
        .ok_or_else(|| AppError::bad_request("invalid_input", "Thiếu mục thu chi (cash_item)."))?;
    let mut d = DetailQuery::new(
        vec!["111".into(), "112".into()],
        date_q(&q, "from")?,
        date_q(&q, "to")?,
    );
    d.turnover_only = true;
    d.cash_item = Some(item);
    let lines = cx.db.detail_lines_for(&cx.session.actor, &d, false).await?;
    Ok(Json(detail_report(&d, lines)))
}
