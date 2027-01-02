use serde::{Deserialize, Serialize};
use time::Date;
use vab_domain::dates::serde_date;

fn moving_average() -> String {
    "moving_average".into()
}
fn default_inventory() -> String {
    "156".into()
}
fn default_cogs() -> String {
    "632".into()
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct NewWarehouseInput {
    pub code: String,
    pub name: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct NewStockItemInput {
    pub code: String,
    pub name: String,
    pub unit: String,
    #[serde(default = "moving_average")]
    pub method: String,
    #[serde(default = "default_inventory")]
    pub inventory_account: String,
    #[serde(default = "default_cogs")]
    pub cogs_account: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct StockOpeningInput {
    pub item: String,
    pub warehouse: String,
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-01-01")]
    pub date: Date,
    pub qty: String,
    pub amount: i64,
    #[serde(default)]
    pub memo: String,
    #[serde(default)]
    pub replace: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct StockReceiptInput {
    pub item: String,
    pub warehouse: String,
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-01-05")]
    pub date: Date,
    pub qty: String,
    pub amount: i64,
    pub counter_account: String,
    #[serde(default)]
    pub object_code: Option<String>,
    #[serde(default)]
    pub memo: String,
    #[serde(default)]
    pub inventory_account: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct StockIssueInput {
    pub item: String,
    pub warehouse: String,
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-01-10")]
    pub date: Date,
    pub qty: String,
    #[serde(default)]
    pub memo: String,
    #[serde(default)]
    pub lots: Vec<IssueLotInput>,
    #[serde(default)]
    pub inventory_account: Option<String>,
    #[serde(default)]
    pub debit_account: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize, utoipa::ToSchema)]
pub struct IssueLotInput {
    pub receipt_move_id: i64,
    pub qty: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct StockLotView {
    pub move_id: i64,
    pub date: String,
    pub kind: String,
    pub qty: String,
    pub remaining_qty: String,
    pub amount: i64,
    pub memo: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct StockTransferInput {
    pub item: String,
    pub from_warehouse: String,
    pub to_warehouse: String,
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-01-12")]
    pub date: Date,
    pub qty: String,
    #[serde(default)]
    pub memo: String,
    #[serde(default)]
    pub inventory_account: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct StocktakeInput {
    pub item: String,
    pub warehouse: String,
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-01-31")]
    pub date: Date,
    pub counted_qty: String,
    #[serde(default)]
    pub loss_account: Option<String>,
    #[serde(default)]
    pub gain_account: Option<String>,
    #[serde(default)]
    pub gain_amount: Option<i64>,
    #[serde(default)]
    pub memo: String,
    #[serde(default)]
    pub inventory_account: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct StocktakeBatchInput {
    pub lines: Vec<StocktakeInput>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct StocktakeView {
    pub id: i64,
    pub date: String,
    pub item: String,
    pub warehouse: String,
    pub book_qty: String,
    pub counted_qty: String,
    pub diff_qty: String,
    pub move_id: Option<i64>,
    pub amount: Option<i64>,
    pub memo: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct StockTransferView {
    pub out_move_id: i64,
    pub in_move_id: i64,
    pub item: String,
    pub from_warehouse: String,
    pub to_warehouse: String,
    pub date: String,
    pub qty: String,
    pub amount: Option<i64>,
    pub memo: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct WarehouseView {
    pub code: String,
    pub name: String,
    pub active: bool,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct StockItemView {
    pub code: String,
    pub name: String,
    pub unit: String,
    pub method: String,
    pub inventory_account: String,
    pub cogs_account: String,
    pub active: bool,
    pub last_receipt_account: Option<String>,
    pub has_moves: bool,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct StockMoveView {
    pub id: i64,
    pub item: String,
    pub warehouse: String,
    pub date: String,
    pub kind: String,
    pub qty: String,
    pub amount: Option<i64>,
    pub voucher_id: Option<String>,
    pub costed_voucher_id: Option<String>,
    pub memo: String,
    pub inventory_account: String,
    pub adjust_of: Option<i64>,
    pub transit_of: Option<i64>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct StockCardLine {
    #[serde(flatten)]
    pub movement: StockMoveView,
    pub running_qty: String,
    pub voucher_no: Option<String>,
    pub contra_account: String,
    pub doc_no: String,
    pub doc_id: Option<i64>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct CostedItem {
    pub item: String,
    pub warehouse: String,
    pub issues: usize,
    pub cost: i64,
    pub transfers: usize,
    pub transfer_cost: i64,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct CostingRun {
    pub to_date: String,
    pub voucher_id: Option<String>,
    pub issues_costed: usize,
    pub total_cost: i64,
    pub transfers_costed: usize,
    pub transfer_value: i64,
    pub items: Vec<CostedItem>,
    #[serde(default)]
    pub pulled_in: Vec<String>,
    #[serde(default)]
    pub errors: Vec<CostingError>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct CostingError {
    pub item: String,
    pub code: String,
    pub message: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct StockReconciliationRow {
    pub account: String,
    pub ledger: i64,
    pub sub_ledger: i64,
    pub difference: i64,
    pub uncosted_issues: i64,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct StockCancelInput {
    pub reason: String,
    #[serde(default, with = "serde_date_opt")]
    #[schema(value_type = Option<String>, format = Date, example = "2026-02-01")]
    pub date: Option<Date>,
}

pub(crate) mod serde_date_opt {
    use serde::{Deserialize, Deserializer, Serializer};
    use time::Date;
    use vab_domain::dates::{format_date, parse_date};
    pub fn serialize<S: Serializer>(d: &Option<Date>, s: S) -> Result<S::Ok, S::Error> {
        match d {
            Some(d) => s.serialize_str(&format_date(*d)),
            None => s.serialize_none(),
        }
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(de: D) -> Result<Option<Date>, D::Error> {
        let o = Option::<String>::deserialize(de)?;
        o.map(|x| parse_date(&x).map_err(serde::de::Error::custom))
            .transpose()
    }
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct CostingRunView {
    pub voucher_id: String,
    pub voucher_no: String,
    pub date: String,
    pub issues: i64,
    pub total_cost: i64,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct StockSummaryRow {
    pub item: String,
    pub item_name: String,
    pub unit: String,
    pub warehouse: String,
    pub method: String,
    pub opening_qty: String,
    pub opening_amount: i64,
    pub in_qty: String,
    pub in_amount: i64,
    pub out_qty: String,
    pub out_amount: i64,
    pub closing_qty: String,
    pub closing_amount: i64,
    pub provisional: bool,
    pub account: String,
    #[serde(default)]
    pub error: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct StockSlipLineInput {
    pub item: String,
    pub qty: String,
    #[serde(default)]
    pub amount: Option<i64>,
    #[serde(default)]
    pub memo: String,
    #[serde(default)]
    pub inventory_account: Option<String>,
    #[serde(default)]
    pub lots: Vec<IssueLotInput>,
    #[serde(default)]
    pub debit_account: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct StockReceiptSlipInput {
    pub warehouse: String,
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-01-05")]
    pub date: Date,
    pub counter_account: String,
    #[serde(default)]
    pub object_code: Option<String>,
    #[serde(default)]
    pub memo: String,
    pub lines: Vec<StockSlipLineInput>,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct StockIssueSlipInput {
    pub warehouse: String,
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-01-10")]
    pub date: Date,
    #[serde(default)]
    pub memo: String,
    #[serde(default)]
    pub debit_account: Option<String>,
    pub lines: Vec<StockSlipLineInput>,
    #[serde(default)]
    #[schema(value_type = Object)]
    pub dims: vab_domain::Dims,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct StockTransferSlipInput {
    pub from_warehouse: String,
    pub to_warehouse: String,
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-01-12")]
    pub date: Date,
    #[serde(default)]
    pub memo: String,
    pub lines: Vec<StockSlipLineInput>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct StockSlipView {
    pub voucher_id: Option<String>,
    pub moves: Vec<StockMoveView>,
    pub transfers: Vec<StockTransferView>,
}
