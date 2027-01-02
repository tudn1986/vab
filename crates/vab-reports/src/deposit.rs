use crate::books::{BookOptions, general_ledger};
use serde::Serialize;
use time::Date;
use vab_app::AppError;
use vab_app::bankacct::BankAccountRow;
use vab_app::ledger_read::LedgerRead;
use vab_domain::BankAccountId;
use vab_domain::dates::format_date;

#[derive(Clone, Debug, Serialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct DepositRow {
    pub entry_no: i64,
    pub posting_date: String,
    pub voucher_no: Option<String>,
    pub voucher_id: Option<String>,
    pub voucher_type: Option<String>,
    pub memo: String,
    pub contra_code: Option<String>,
    pub debit: i64,
    pub credit: i64,
    pub balance: i64,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct DepositBook {
    pub bank_account: BankAccountRow,
    pub from: String,
    pub to: String,
    pub opening: i64,
    pub rows: Vec<DepositRow>,
    pub total_debit: i64,
    pub total_credit: i64,
    pub closing: i64,
}

pub async fn deposit_book<R: LedgerRead>(
    r: &R,
    account: &BankAccountRow,
    from: Date,
    to: Date,
    opt: BookOptions,
) -> Result<DepositBook, AppError> {
    let g = general_ledger(r, &account.gl_account, from, to, opt).await?;
    let opening = g.open_debit - g.open_credit;
    let mut bal = opening;
    let rows = g
        .rows
        .into_iter()
        .map(|l| {
            bal += l.debit - l.credit;
            DepositRow {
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
            }
        })
        .collect();
    Ok(DepositBook {
        bank_account: account.clone(),
        from: format_date(from),
        to: format_date(to),
        opening,
        rows,
        total_debit: g.period_debit,
        total_credit: g.period_credit,
        closing: g.close_debit - g.close_credit,
    })
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct DepositSummaryRow {
    pub id: BankAccountId,
    pub code: String,
    pub bank_name: String,
    pub number: String,
    pub gl_account: String,
    pub active: bool,
    pub opening: i64,
    pub debit: i64,
    pub credit: i64,
    pub closing: i64,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq, Default, utoipa::ToSchema)]
pub struct DepositRest {
    pub opening: i64,
    pub debit: i64,
    pub credit: i64,
    pub closing: i64,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct DepositSummary {
    pub from: String,
    pub to: String,
    pub rows: Vec<DepositSummaryRow>,
    pub rest: DepositRest,
    pub total: DepositRest,
}

pub async fn deposit_summary<R: LedgerRead>(
    r: &R,
    accounts: &[BankAccountRow],
    from: Date,
    to: Date,
    opt: BookOptions,
) -> Result<DepositSummary, AppError> {
    let whole = general_ledger(r, "112", from, to, opt).await?;
    let total = DepositRest {
        opening: whole.open_debit - whole.open_credit,
        debit: whole.period_debit,
        credit: whole.period_credit,
        closing: whole.close_debit - whole.close_credit,
    };
    let mut rows = Vec::new();
    let mut sum = DepositRest::default();
    for a in accounts {
        let g = general_ledger(r, &a.gl_account, from, to, opt).await?;
        let row = DepositSummaryRow {
            id: a.id,
            code: a.code.clone(),
            bank_name: a.bank_name.clone(),
            number: a.number.clone(),
            gl_account: a.gl_account.clone(),
            active: a.active,
            opening: g.open_debit - g.open_credit,
            debit: g.period_debit,
            credit: g.period_credit,
            closing: g.close_debit - g.close_credit,
        };
        if !a.active && row.opening == 0 && row.debit == 0 && row.credit == 0 && row.closing == 0 {
            continue;
        }
        sum.opening += row.opening;
        sum.debit += row.debit;
        sum.credit += row.credit;
        sum.closing += row.closing;
        rows.push(row);
    }
    let rest = DepositRest {
        opening: total.opening - sum.opening,
        debit: total.debit - sum.debit,
        credit: total.credit - sum.credit,
        closing: total.closing - sum.closing,
    };
    Ok(DepositSummary {
        from: format_date(from),
        to: format_date(to),
        rows,
        rest,
        total,
    })
}
