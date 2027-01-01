use crate::books::{BookOptions, general_ledger};
use crate::deposit::DepositRow;
use serde::Serialize;
use time::Date;
use vab_app::AppError;
use vab_app::ledger_read::LedgerRead;
use vab_domain::dates::format_date;

#[derive(Clone, Debug, Serialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct CashDay {
    pub date: String,
    pub receipt: i64,
    pub payment: i64,
    pub closing: i64,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct CashBook {
    pub gl_account: String,
    pub from: String,
    pub to: String,
    pub opening: i64,
    pub rows: Vec<DepositRow>,
    pub total_receipt: i64,
    pub total_payment: i64,
    pub closing: i64,
    pub days: Vec<CashDay>,
    pub negative_days: Vec<String>,
}

pub async fn cash_book<R: LedgerRead>(
    r: &R,
    gl_account: &str,
    from: Date,
    to: Date,
    opt: BookOptions,
) -> Result<CashBook, AppError> {
    let gl = gl_account.trim();
    if !gl.starts_with("111") {
        return Err(AppError::bad_request(
            "invalid_input",
            format!("Tài khoản quỹ {gl} phải là tiền mặt (111…)."),
        ));
    }
    let g = general_ledger(r, gl, from, to, opt).await?;
    let opening = g.open_debit - g.open_credit;
    let mut bal = opening;
    let mut rows = Vec::with_capacity(g.rows.len());
    let mut days: Vec<CashDay> = Vec::new();
    for l in g.rows {
        bal += l.debit - l.credit;
        match days.last_mut() {
            Some(d) if d.date == l.posting_date => {
                d.receipt += l.debit;
                d.payment += l.credit;
                d.closing = bal;
            }
            _ => days.push(CashDay {
                date: l.posting_date.clone(),
                receipt: l.debit,
                payment: l.credit,
                closing: bal,
            }),
        }
        rows.push(DepositRow {
            entry_no: l.entry_no,
            posting_date: l.posting_date,
            voucher_no: l.voucher_no,
            voucher_id: l.voucher_id,
            voucher_type: l.voucher_type,
            memo: l.memo,
            contra_code: l.contra_code,
            debit: l.debit,
            credit: l.credit,
            balance: bal,
        });
    }
    let negative_days = days
        .iter()
        .filter(|d| d.closing < 0)
        .map(|d| d.date.clone())
        .collect();
    Ok(CashBook {
        gl_account: gl.to_owned(),
        from: format_date(from),
        to: format_date(to),
        opening,
        rows,
        total_receipt: g.period_debit,
        total_payment: g.period_credit,
        closing: g.close_debit - g.close_credit,
        days,
        negative_days,
    })
}
