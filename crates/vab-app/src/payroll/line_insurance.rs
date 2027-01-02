use serde::Deserialize;

pub const INSURANCE_MANUAL: &str = "insurance_manual";

#[derive(Clone, Debug, Default, Deserialize, utoipa::ToSchema)]
pub struct LineInsuranceInput {
    pub insured: bool,
    #[serde(default)]
    pub unemployment: bool,
    #[serde(default)]
    pub insurance_salary: i64,
    #[serde(default)]
    pub base_social: Option<i64>,
    #[serde(default)]
    pub base_unemployment: Option<i64>,
    #[serde(default)]
    pub emp_bhxh: Option<i64>,
    #[serde(default)]
    pub emp_bhyt: Option<i64>,
    #[serde(default)]
    pub emp_bhtn: Option<i64>,
    #[serde(default)]
    pub er_bhxh: Option<i64>,
    #[serde(default)]
    pub er_tnld: Option<i64>,
    #[serde(default)]
    pub er_bhyt: Option<i64>,
    #[serde(default)]
    pub er_bhtn: Option<i64>,
    #[serde(default)]
    pub er_kpcd: Option<i64>,
    #[serde(default)]
    pub union_due: Option<i64>,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct LineInsuranceEdit {
    #[serde(default)]
    pub manual: Option<LineInsuranceInput>,
    #[serde(default)]
    pub expected_version: Option<i64>,
}
