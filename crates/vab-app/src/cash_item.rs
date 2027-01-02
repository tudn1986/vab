use serde::{Deserialize, Serialize};

pub const B03_LEAVES: [&str; 20] = [
    "01", "02", "03", "04", "05", "06", "07", "21", "22", "23", "24", "25", "26", "27", "31", "32",
    "33", "34", "35", "36",
];

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct CashItemView {
    pub id: String,
    pub code: String,
    pub name: String,
    pub kind: String,
    pub b03: String,
    pub note: String,
    pub active: bool,
    pub vouchers: i64,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct CashItemInput {
    #[serde(default)]
    pub id: Option<String>,
    pub code: String,
    pub name: String,
    pub kind: String,
    #[serde(default)]
    pub b03: String,
    #[serde(default)]
    pub note: String,
    #[serde(default = "yes")]
    pub active: bool,
}

fn yes() -> bool {
    true
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct CashItemPick {
    #[serde(default)]
    pub item: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct VoucherCashItemView {
    pub voucher_id: String,
    pub voucher_no: String,
    pub status: String,
    pub item: String,
    pub item_name: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct CashItemSummaryRow {
    pub code: String,
    pub name: String,
    pub kind: String,
    pub b03: String,
    pub receipts: i64,
    pub payments: i64,
    pub vouchers: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CashItemTurnover {
    pub code: String,
    pub contra: Option<String>,
    pub b03: String,
    pub debit: i64,
    pub credit: i64,
}
