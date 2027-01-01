use serde::Serialize;
use utoipa::ToSchema;

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct AuditRow {
    pub seq: i64,
    pub at: String,
    pub actor: String,
    pub kind: String,
    pub subject: String,
    pub detail: String,
}

#[derive(Clone, Debug, Default)]
pub struct AuditQuery {
    pub from: Option<time::Date>,
    pub to: Option<time::Date>,
    pub actor: Option<String>,
    pub text: Option<String>,
    pub kinds: Vec<String>,
    pub before: Option<i64>,
    pub limit: i64,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct AuditPage {
    pub rows: Vec<AuditRow>,
    pub total: i64,
    pub all: i64,
    pub actors: Vec<String>,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct UserRow {
    pub id: String,
    pub username: String,
    pub display_name: String,
    pub is_admin: bool,
    pub self_posting: bool,
    pub active: bool,
    pub roles: Vec<String>,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct RoleRow {
    pub code: String,
    pub name: String,
    pub is_admin: bool,
    pub grants: Vec<(String, u16)>,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct ExchangeRateRow {
    pub currency: String,
    pub date: String,
    pub rate: String,
}

#[derive(Clone, Debug, Serialize, Default, ToSchema)]
pub struct VerifyReport {
    pub entries: i64,
    pub audit_events: i64,
    pub issues: Vec<String>,
    pub warnings: Vec<String>,
}

impl VerifyReport {
    pub fn ok(&self) -> bool {
        self.issues.is_empty()
    }
}
