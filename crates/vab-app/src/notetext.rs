use serde::{Deserialize, Serialize};

pub const MAX_BODY: usize = 20_000;

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct NoteTextRow {
    pub section: String,
    pub body: String,
    pub updated_by: String,
    pub updated_at: String,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct NoteTextSave {
    pub year: i32,
    #[serde(default)]
    pub body: String,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct InterimNoteTextSave {
    pub to: String,
    #[serde(default)]
    pub from: String,
    #[serde(default)]
    pub body: String,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct NoteTextCopy {
    pub from_year: i32,
    pub year: i32,
    #[serde(default)]
    pub overwrite: bool,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct InterimNoteTextCopy {
    pub from_to: String,
    pub to: String,
    #[serde(default)]
    pub from: String,
    #[serde(default)]
    pub overwrite: bool,
}

#[derive(Clone, Debug, Default, Serialize, utoipa::ToSchema)]
pub struct NoteFacts {
    pub name: String,
    pub tax_code: String,
    pub address: String,
    pub regime: String,
    pub fy_start_month: u8,
    pub books_start_date: String,
    pub functional_currency: String,
    pub foreign_enabled: bool,
    pub vat_method: String,
    pub vat_period: String,
    pub stock_methods: Vec<String>,
    pub fixed_assets: i64,
    pub signers: crate::signers::ReportSigners,
}
