use crate::error::DomainError;
use crate::ids::DimId;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub enum DimKind {
    Department,
    ExpenseItem,
    Project,
    Contract,
    CostObject,
    Statistic,
}

impl DimKind {
    pub const ALL: [DimKind; 6] = [
        DimKind::Department,
        DimKind::ExpenseItem,
        DimKind::Project,
        DimKind::Contract,
        DimKind::CostObject,
        DimKind::Statistic,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Department => "department",
            Self::ExpenseItem => "expense_item",
            Self::Project => "project",
            Self::Contract => "contract",
            Self::CostObject => "cost_object",
            Self::Statistic => "statistic",
        }
    }

    pub fn parse(s: &str) -> Result<Self, DomainError> {
        Self::ALL
            .into_iter()
            .find(|k| k.as_str() == s)
            .ok_or_else(|| DomainError::InvalidInput(format!("loại chiều không hợp lệ: {s:?}")))
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Department => "Phòng ban",
            Self::ExpenseItem => "Khoản mục chi phí",
            Self::Project => "Công trình, vụ việc",
            Self::Contract => "Hợp đồng",
            Self::CostObject => "Đối tượng tập hợp chi phí",
            Self::Statistic => "Mã thống kê",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct Dims {
    #[serde(default)]
    pub department: Option<DimId>,
    #[serde(default)]
    pub expense_item: Option<DimId>,
    #[serde(default)]
    pub project: Option<DimId>,
    #[serde(default)]
    pub contract: Option<DimId>,
    #[serde(default)]
    pub cost_object: Option<DimId>,
    #[serde(default)]
    pub statistic: Option<DimId>,
}

impl Dims {
    pub fn get(&self, kind: DimKind) -> Option<DimId> {
        match kind {
            DimKind::Department => self.department,
            DimKind::ExpenseItem => self.expense_item,
            DimKind::Project => self.project,
            DimKind::Contract => self.contract,
            DimKind::CostObject => self.cost_object,
            DimKind::Statistic => self.statistic,
        }
    }

    pub fn set_keys(&self) -> Vec<(DimKind, DimId)> {
        DimKind::ALL
            .into_iter()
            .filter_map(|k| self.get(k).map(|id| (k, id)))
            .collect()
    }

    pub fn is_empty(&self) -> bool {
        self.set_keys().is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_round_trip_through_their_text() {
        for k in DimKind::ALL {
            assert_eq!(DimKind::parse(k.as_str()).unwrap(), k);
        }
        assert!(DimKind::parse("region").is_err());
    }

    #[test]
    fn dims_report_the_keys_that_are_set() {
        let d = Dims {
            project: Some(DimId::new()),
            ..Dims::default()
        };
        assert!(Dims::default().is_empty());
        assert!(!d.is_empty());
        assert_eq!(d.set_keys().len(), 1);
        assert_eq!(d.set_keys()[0].0, DimKind::Project);
        assert!(d.get(DimKind::Department).is_none());
    }

    #[test]
    fn missing_keys_in_json_read_as_none() {
        let d: Dims = serde_json::from_str(r#"{"project":null}"#).unwrap();
        assert!(d.is_empty());
        let d: Dims = serde_json::from_str("{}").unwrap();
        assert!(d.is_empty());
    }
}
