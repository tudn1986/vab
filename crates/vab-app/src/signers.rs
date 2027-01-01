use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize, utoipa::ToSchema)]
pub struct ReportSigners {
    pub place: String,
    pub preparer_name: String,
    pub chief_accountant_name: String,
    pub director_title: String,
    pub director_name: String,
}

impl ReportSigners {
    pub fn director_title_or_default(&self) -> &str {
        let t = self.director_title.trim();
        if t.is_empty() { "Giám đốc" } else { t }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize, utoipa::ToSchema)]
pub struct PrintHeader {
    pub name: String,
    pub tax_code: String,
    pub address: String,
    pub signers: ReportSigners,
}
