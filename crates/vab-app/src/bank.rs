use crate::advance::LineInvoice;
use serde::{Deserialize, Serialize};
use time::Date;
use vab_domain::dates::serde_date;
use vab_domain::{Dims, ObjectId};

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct BankLineInput {
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-03-05")]
    pub date: Date,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub reference: String,
    pub amount: i64,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct BankImportInput {
    pub account: String,
    #[serde(default)]
    pub currency: String,
    pub lines: Vec<BankLineInput>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct BankImportResult {
    pub imported: usize,
    pub skipped: usize,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct BankStmtView {
    pub id: i64,
    pub date: String,
    pub description: String,
    pub reference: String,
    pub amount: i64,
    pub entry_no: Option<i64>,
    pub line_no: Option<i64>,
    pub voucher_no: Option<String>,
    pub match_id: Option<i64>,
    pub suggestion: Option<BankSuggestion>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct BankSuggestion {
    pub rule_id: i64,
    pub contra_account: String,
    #[schema(value_type = Option<String>, format = Uuid)]
    pub object: Option<ObjectId>,
    pub object_code: String,
    pub memo: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct BankBookLine {
    pub entry_no: i64,
    pub line_no: i64,
    pub date: String,
    pub voucher_no: Option<String>,
    pub memo: String,
    pub amount: i64,
    pub stmt_id: Option<i64>,
    pub match_id: Option<i64>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct BankStmtBalance {
    pub as_of: String,
    pub balance: i64,
    pub updated_by: String,
    pub updated_at: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct BankStmtBalanceInput {
    pub account: String,
    #[serde(default)]
    pub currency: String,
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-03-31")]
    pub as_of: Date,
    #[serde(default)]
    pub balance: Option<i64>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct BankRecView {
    pub account: String,
    pub currency: String,
    pub minor_units: u8,
    pub from: String,
    pub to: String,
    pub statement: Vec<BankStmtView>,
    pub book: Vec<BankBookLine>,
    pub stmt_unmatched: i64,
    pub book_unmatched: i64,
    pub book_balance: i64,
    pub expected_balance: i64,
    pub stmt_balance: Option<BankStmtBalance>,
    pub balance_difference: Option<i64>,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct BankAutoInput {
    pub account: String,
    #[serde(default)]
    pub currency: String,
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-03-01")]
    pub from: Date,
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-03-31")]
    pub to: Date,
    #[serde(default)]
    pub days: Option<u32>,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct BankMatchInput {
    pub stmt_id: i64,
    pub entry_no: i64,
    pub line_no: i64,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct BankUnmatchInput {
    pub stmt_id: i64,
}

#[derive(
    Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord, utoipa::ToSchema,
)]
pub struct BankBookRef {
    pub entry_no: i64,
    pub line_no: i64,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct BankGroupInput {
    pub stmt_ids: Vec<i64>,
    pub book: Vec<BankBookRef>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, utoipa::ToSchema)]
pub struct BankRuleInput {
    #[serde(default)]
    pub position: Option<i64>,
    #[serde(default)]
    pub account: String,
    pub direction: String,
    pub keyword: String,
    pub contra_account: String,
    #[serde(default)]
    #[schema(value_type = Option<String>, format = Uuid)]
    pub object: Option<ObjectId>,
    #[serde(default)]
    pub memo: String,
    #[serde(default = "yes")]
    pub active: bool,
}

fn yes() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct BankRuleView {
    pub id: i64,
    pub position: i64,
    pub account: String,
    pub direction: String,
    pub keyword: String,
    pub contra_account: String,
    #[schema(value_type = Option<String>, format = Uuid)]
    pub object: Option<ObjectId>,
    pub object_code: String,
    pub object_name: String,
    pub memo: String,
    pub active: bool,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, utoipa::ToSchema)]
pub struct BankVoucherLine {
    pub account: String,
    pub amount: i64,
    #[serde(default)]
    pub memo: String,
    #[serde(default)]
    #[schema(value_type = Option<String>, format = Uuid)]
    pub object: Option<ObjectId>,
    #[serde(default)]
    pub dims: Dims,
    #[serde(default)]
    pub vat_code: Option<String>,
    #[serde(default)]
    pub vat_amount: Option<i64>,
    #[serde(default)]
    pub non_deductible: bool,
    #[serde(default)]
    pub invoice: Option<LineInvoice>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, utoipa::ToSchema)]
pub struct BankVoucherInput {
    pub stmt_ids: Vec<i64>,
    #[serde(default)]
    pub date: Option<String>,
    #[serde(default)]
    pub voucher_no: Option<String>,
    #[serde(default)]
    pub memo: String,
    #[serde(default)]
    #[schema(value_type = Option<String>, format = Uuid)]
    pub object: Option<ObjectId>,
    pub lines: Vec<BankVoucherLine>,
    #[serde(default)]
    pub exchange_rate: Option<String>,
    #[serde(default)]
    pub rate_reason: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct BankVoucherResult {
    pub voucher_id: String,
    pub voucher_no: String,
    pub voucher_type: String,
    pub stmt_ids: Vec<i64>,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct BankBatchInput {
    pub stmt_ids: Vec<i64>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct BankBatchSkip {
    pub stmt_id: i64,
    pub reason: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct BankBatchResult {
    pub created: Vec<BankVoucherResult>,
    pub skipped: Vec<BankBatchSkip>,
}

pub fn rule_matches(r: &BankRuleView, account: &str, amount: i64, text: &str) -> bool {
    let dir = match r.direction.as_str() {
        "in" => amount > 0,
        "out" => amount < 0,
        _ => true,
    };
    if !r.active || !dir || !(r.account.is_empty() || r.account == account) {
        return false;
    }
    let text = crate::listing::fold(text);
    let mut keys = r
        .keyword
        .split(';')
        .map(|k| crate::listing::fold(k.trim()))
        .filter(|k| !k.is_empty())
        .peekable();
    keys.peek().is_some() && keys.all(|k| text.contains(&k))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(direction: &str, keyword: &str, account: &str) -> BankRuleView {
        BankRuleView {
            id: 1,
            position: 1,
            account: account.into(),
            direction: direction.into(),
            keyword: keyword.into(),
            contra_account: "6428".into(),
            object: None,
            object_code: String::new(),
            object_name: String::new(),
            memo: String::new(),
            active: true,
        }
    }

    #[test]
    fn a_rule_needs_the_direction_the_account_and_every_keyword() {
        let r = rule("out", "phí; sms", "1121");
        assert!(rule_matches(&r, "1121", -11_000, "PHI DICH VU SMS T03"));
        assert!(!rule_matches(&r, "1121", 11_000, "PHI DICH VU SMS T03"));
        assert!(!rule_matches(&r, "1122", -11_000, "PHI DICH VU SMS T03"));
        assert!(!rule_matches(&r, "1121", -11_000, "Phí quản lý tài khoản"));
        assert!(rule_matches(
            &rule("any", "lãi", ""),
            "1121",
            5,
            "Tra lai tien gui"
        ));
        assert!(!rule_matches(&rule("any", " ; ", ""), "1121", 5, "x"));
    }
}
