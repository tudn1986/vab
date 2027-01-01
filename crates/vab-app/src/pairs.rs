use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

pub const DOC_GROUPS: &[(&str, &str)] = &[
    ("voucher", "Phiếu thu, chi, báo có, báo nợ, kế toán khác"),
    ("purchase", "Mua hàng"),
    ("sale", "Bán hàng"),
    ("adjust", "Trả lại, giảm giá"),
    ("stock", "Kho và tính giá xuất"),
    ("asset", "Tài sản, công cụ"),
    ("payroll", "Tiền lương"),
    ("cost", "Giá thành"),
    ("other", "Bút toán khác do VAB lập"),
];

pub const RULE_KINDS: &[(&str, &str)] = &[
    ("pair", "Cặp đầu số tài khoản"),
    ("stock_nature", "Tài khoản kho không hợp tính chất mặt hàng"),
    (
        "material_cogs",
        "Vật liệu, công cụ xuất kho ghi thẳng vào giá vốn",
    ),
    (
        "service_revenue",
        "Doanh thu dịch vụ ghi vào tài khoản bán hàng hóa",
    ),
    ("asset_vat", "Mua sắm tài sản nhưng thuế ghi vào 1331"),
    ("account_missing", "Bỏ trống tài khoản"),
    ("account_class", "Tài khoản ngoài nhóm thường dùng của ô"),
];

pub const SINGLE_KINDS: &[&str] = &["account_missing", "account_class"];

pub const MODES: &[&str] = &["allow", "warn", "ask", "block"];

pub fn stock_prefixes(nature: &str) -> &'static [&'static str] {
    match nature {
        "material" => &["152", "151", "157", "158"],
        "tool" => &["153", "151", "157", "158"],
        "finished" => &["155", "157", "158"],
        "goods" => &["156", "152", "153", "151", "157", "158"],
        _ => &["15"],
    }
}

pub fn matches(list: &str, code: &str) -> bool {
    let mut any = false;
    for p in list.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        any = true;
        if code.starts_with(p) {
            return true;
        }
    }
    !any
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct PairRule {
    pub id: i64,
    pub kind: String,
    pub doc_type: String,
    pub debit: String,
    pub credit: String,
    pub mode: String,
    pub message: String,
    pub builtin: bool,
    pub updated_by: String,
    pub updated_at: String,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, ToSchema)]
pub struct PairRuleInput {
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub doc_type: String,
    #[serde(default)]
    pub debit: String,
    #[serde(default)]
    pub credit: String,
    pub mode: String,
    #[serde(default)]
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct PairFinding {
    pub rule_id: i64,
    pub kind: String,
    pub mode: String,
    pub message: String,
    pub voucher_id: String,
    pub voucher_no: String,
    pub date: String,
    pub doc_type: String,
    pub item: String,
    pub debit: String,
    pub credit: String,
    pub amount: i64,
    pub memo: String,
    pub line: i64,
    pub field: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct PreviewLine {
    pub debit: String,
    pub debit_name: String,
    pub debit_object: String,
    pub credit: String,
    pub credit_name: String,
    pub credit_object: String,
    pub amount: i64,
    pub memo: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct PreviewLater {
    pub item: String,
    pub name: String,
    pub qty: String,
    pub debit: String,
    pub debit_name: String,
    pub credit: String,
    pub credit_name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, ToSchema)]
pub struct PostingPreview {
    pub lines: Vec<PreviewLine>,
    pub later: Vec<PreviewLater>,
    pub findings: Vec<PairFinding>,
}

#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
pub struct PairCheckLine {
    pub debit: String,
    pub credit: String,
    #[serde(default)]
    pub amount: i64,
}

#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
pub struct PairCheckInput {
    pub doc_type: String,
    #[serde(default)]
    pub voucher_type: String,
    pub lines: Vec<PairCheckLine>,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn prefixes() {
        assert!(matches("152, 153", "1521"));
        assert!(!matches("152,153", "156"));
        assert!(matches("", "156"));
        assert!(matches(" , ", "156"));
        assert!(stock_prefixes("material").contains(&"152"));
        assert!(stock_prefixes("goods").contains(&"156"));
    }
}
