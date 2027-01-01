use serde::Serialize;
use time::Date;

pub const NONE: &str = "chưa gắn";

#[derive(Clone, Debug)]
pub struct DetailQuery {
    pub accounts: Vec<String>,
    pub from: Date,
    pub to: Date,
    pub object: Option<String>,
    pub department: Option<String>,
    pub expense_item: Option<String>,
    pub project: Option<String>,
    pub contract: Option<String>,
    pub cost_object: Option<String>,
    pub statistic: Option<String>,
    pub order: Option<String>,
    pub buyer: Option<String>,
    pub cash_item: Option<String>,
    pub cost_incurred: bool,
    pub turnover_only: bool,
}

impl DetailQuery {
    pub fn new(accounts: Vec<String>, from: Date, to: Date) -> Self {
        DetailQuery {
            accounts,
            from,
            to,
            object: None,
            department: None,
            expense_item: None,
            project: None,
            contract: None,
            cost_object: None,
            statistic: None,
            order: None,
            buyer: None,
            cash_item: None,
            cost_incurred: false,
            turnover_only: false,
        }
    }
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct DebtInvoiceRow {
    pub partner: String,
    pub partner_name: String,
    pub account: String,
    pub date: String,
    pub voucher_no: String,
    pub voucher_id: Option<String>,
    pub voucher_type: String,
    pub invoice_no: String,
    pub memo: String,
    pub due_date: String,
    pub amount: i64,
    pub paid: i64,
    pub open: i64,
    pub overdue_days: i64,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct DebtPrepaidRow {
    pub partner: String,
    pub partner_name: String,
    pub amount: i64,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct DebtInvoices {
    pub account: String,
    pub as_of: String,
    pub rows: Vec<DebtInvoiceRow>,
    pub prepaid: Vec<DebtPrepaidRow>,
    pub total_open: i64,
    pub total_prepaid: i64,
}
