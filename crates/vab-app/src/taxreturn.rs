use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use time::Date;
use vab_domain::dates::serde_date;

pub const KINDS: [&str; 4] = ["gtgt01", "tndn03", "kk05", "qtt05"];

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct TaxReturnSave {
    pub kind: String,
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-07-01")]
    pub from: Date,
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-07-31")]
    pub to: Date,
    #[serde(default)]
    pub manual: BTreeMap<String, i64>,
    #[serde(default)]
    pub note: String,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct TaxReturnFile {
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-08-20")]
    pub filed_date: Date,
    #[serde(default)]
    pub filed_ref: String,
    #[serde(default)]
    pub note: String,
}

#[derive(Clone, Debug)]
pub struct TaxReturnRecord {
    pub kind: String,
    pub from: Date,
    pub to: Date,
    pub label: String,
    pub manual_json: String,
    pub snapshot_json: String,
    pub headline_label: String,
    pub headline_amount: i64,
    pub note: String,
}

#[derive(Clone, Debug)]
pub struct TaxReturnSnapshot {
    pub snapshot_json: String,
    pub headline_label: String,
    pub headline_amount: i64,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct TaxReturnMeta {
    pub id: i64,
    pub kind: String,
    pub from: String,
    pub to: String,
    pub label: String,
    pub status: String,
    pub manual: BTreeMap<String, i64>,
    pub headline_label: String,
    pub headline_amount: i64,
    pub note: String,
    pub filed_date: Option<String>,
    pub filed_ref: String,
    pub created_by: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct TaxOverride {
    pub sheet: String,
    pub row_key: String,
    pub code: String,
    pub op: String,
    pub value: String,
    pub note: String,
    pub user: String,
    pub updated_at: String,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct TaxOverrideChange {
    #[serde(default)]
    pub sheet: String,
    #[serde(default)]
    pub row_key: String,
    #[serde(default)]
    pub code: String,
    pub op: String,
    #[serde(default)]
    pub value: String,
    #[serde(default)]
    pub note: String,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct TaxOverrideSave {
    pub kind: String,
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-07-01")]
    pub from: Date,
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-07-31")]
    pub to: Date,
    pub changes: Vec<TaxOverrideChange>,
}

#[derive(Clone, Debug, Default)]
pub struct TaxEdits {
    pub edits: Vec<TaxOverride>,
    pub filed_date: Option<String>,
    pub has_draft: bool,
    pub other_periods: Vec<(String, String)>,
}

impl TaxEdits {
    pub fn locked(&self) -> bool {
        self.filed_date.is_some() && !self.has_draft
    }
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct TaxOverrideList {
    pub kind: String,
    pub from: String,
    pub to: String,
    pub filed_date: Option<String>,
    pub locked: bool,
    pub edits: Vec<TaxOverride>,
}
