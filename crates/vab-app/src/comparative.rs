use crate::input::VoucherLineInput;
use serde::{Deserialize, Serialize};
use time::Date;
use vab_domain::ObjectId;
use vab_domain::dates::serde_date;

pub const STATEMENTS: [&str; 4] = ["B02", "B03", "B03G", "TK"];

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct ComparativeFigure {
    pub code: String,
    pub amount: i64,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct ComparativeInput {
    pub statement: String,
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2025-01-01")]
    pub from: Date,
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2025-12-31")]
    pub to: Date,
    #[serde(default)]
    pub note: String,
    pub figures: Vec<ComparativeFigure>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct ComparativeRow {
    pub code: String,
    pub name: String,
    pub level: u8,
    pub entry: bool,
    pub amount: i64,
    pub parts: Vec<ComparativePart>,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct ComparativePart {
    pub code: String,
    pub sign: i64,
}

pub fn formula_parts(formula: &str) -> Option<Vec<ComparativePart>> {
    if !formula.contains('[') {
        return None;
    }
    let mut out = Vec::new();
    let mut sign = 1;
    let mut rest = formula.trim();
    while let Some(ch) = rest.chars().next() {
        match ch {
            '+' => sign = 1,
            '-' => sign = -1,
            ' ' => {}
            '[' => {
                let end = rest.find(']')?;
                out.push(ComparativePart {
                    code: rest[1..end].to_owned(),
                    sign,
                });
                rest = &rest[end..];
            }
            _ => return Some(Vec::new()),
        }
        rest = &rest[1..];
    }
    Some(out)
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct ComparativeForm {
    pub statement: String,
    pub from: String,
    pub to: String,
    pub note: String,
    pub saved: bool,
    pub books_start: String,
    pub updated_by: Option<String>,
    pub updated_at: Option<String>,
    pub rows: Vec<ComparativeRow>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct ComparativeSetInfo {
    pub statement: String,
    pub from: String,
    pub to: String,
    pub note: String,
    pub figures: i64,
    pub updated_by: String,
    pub updated_at: String,
}

#[derive(Clone, Debug, Default)]
pub struct ComparativeSaved {
    pub note: String,
    pub updated_by: String,
    pub updated_at: String,
    pub figures: Vec<ComparativeFigure>,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct RetroInput {
    pub code: String,
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2027-01-01")]
    pub posting_date: Date,
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-12-31")]
    pub error_date: Date,
    pub description: String,
    pub lines: Vec<VoucherLineInput>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct RetroLineView {
    pub debit: String,
    pub credit: String,
    pub amount: i64,
    pub debit_object: Option<String>,
    pub credit_object: Option<String>,
    pub memo: String,
    pub posted_debit: Option<String>,
    pub posted_credit: Option<String>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct RetroView {
    pub id: i64,
    pub code: String,
    pub posting_date: String,
    pub error_date: String,
    pub description: String,
    pub voucher_id: Option<String>,
    pub voucher_no: Option<String>,
    pub retained_effect: i64,
    pub lines: Vec<RetroLineView>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RetroObject {
    pub id: ObjectId,
    pub code: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RetroLine {
    pub debit: String,
    pub credit: String,
    pub amount: i64,
    pub debit_object: Option<RetroObject>,
    pub credit_object: Option<RetroObject>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RetroEffect {
    pub code: String,
    pub description: String,
    pub posting_date: Date,
    pub error_date: Date,
    pub original: Vec<RetroLine>,
    pub posted: Vec<RetroLine>,
}

pub fn is_result(code: &str) -> bool {
    matches!(code.as_bytes().first(), Some(b'5'..=b'8'))
}

pub fn posted_account(code: &str) -> &str {
    if is_result(code) { "4211" } else { code }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_total_is_read_as_its_signed_parts() {
        assert_eq!(formula_parts("PsCo(511) - PsNo(511)"), None);
        assert_eq!(formula_parts("0"), None);
        assert_eq!(formula_parts("PsNo(111) - [20]"), Some(Vec::new()));
        let p = formula_parts("[50] - [51] - [52]").unwrap();
        let v: Vec<(&str, i64)> = p.iter().map(|x| (x.code.as_str(), x.sign)).collect();
        assert_eq!(v, [("50", 1), ("51", -1), ("52", -1)]);
    }
}
