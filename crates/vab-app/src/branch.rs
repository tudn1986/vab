use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct BranchView {
    pub id: String,
    pub code: String,
    pub name: String,
    pub parent: String,
    pub is_head: bool,
    pub independent: bool,
    pub tax_code: String,
    pub address: String,
    pub note: String,
    pub active: bool,
    pub vouchers: i64,
    #[serde(default = "yes")]
    pub member: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct BranchInput {
    #[serde(default)]
    pub id: Option<String>,
    pub code: String,
    pub name: String,
    #[serde(default)]
    pub parent: String,
    #[serde(default)]
    pub independent: bool,
    #[serde(default)]
    pub tax_code: String,
    #[serde(default)]
    pub address: String,
    #[serde(default)]
    pub note: String,
    #[serde(default = "yes")]
    pub active: bool,
}

fn yes() -> bool {
    true
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct BranchPick {
    #[serde(default)]
    pub branch: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct VoucherBranchView {
    pub voucher_id: String,
    pub voucher_no: String,
    pub status: String,
    pub branch: String,
    pub branch_name: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct UserBranchesView {
    pub user_id: String,
    pub username: String,
    pub display_name: String,
    pub is_admin: bool,
    pub active: bool,
    pub all_branches: bool,
    pub branches: Vec<String>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, utoipa::ToSchema)]
pub struct UserBranchesInput {
    #[serde(default)]
    pub all_branches: bool,
    #[serde(default)]
    pub branches: Vec<String>,
}
