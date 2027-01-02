use serde::Serialize;
use utoipa::ToSchema;

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct StatementRunInfo {
    pub id: String,
    pub code: String,
    pub created_at: String,
    pub rule_package_version: String,
    pub params_json: String,
    #[serde(default)]
    pub created_by: String,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct VatRateView {
    pub code: String,
    pub name: String,
    pub percent: String,
}
