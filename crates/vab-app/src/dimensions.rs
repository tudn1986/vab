use serde::{Deserialize, Serialize};
use vab_domain::{DimId, DimKind};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct DimensionValue {
    pub id: DimId,
    pub kind: DimKind,
    pub code: String,
    pub name: String,
    pub note: String,
    pub active: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct NewDimensionInput {
    pub kind: DimKind,
    pub code: String,
    pub name: String,
    #[serde(default)]
    pub note: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct UpdateDimensionInput {
    pub name: String,
    #[serde(default)]
    pub note: String,
}
