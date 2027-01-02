use serde::{Deserialize, Serialize};
use vab_domain::BankAccountId;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct BankAccountRow {
    pub id: BankAccountId,
    pub code: String,
    pub bank_name: String,
    pub branch: String,
    pub number: String,
    pub holder: String,
    pub gl_account: String,
    pub note: String,
    pub active: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct NewBankAccountInput {
    pub code: String,
    pub bank_name: String,
    #[serde(default)]
    pub branch: String,
    pub number: String,
    #[serde(default)]
    pub holder: String,
    pub gl_account: String,
    #[serde(default)]
    pub note: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct UpdateBankAccountInput {
    pub bank_name: String,
    #[serde(default)]
    pub branch: String,
    pub number: String,
    #[serde(default)]
    pub holder: String,
    #[serde(default)]
    pub note: String,
}
