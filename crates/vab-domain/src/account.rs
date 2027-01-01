use crate::error::DomainError;
use crate::ids::{AccountId, ObjectId};
use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(value_type = String))]
pub struct AccountCode(String);

impl AccountCode {
    pub fn new(s: &str) -> Result<Self, DomainError> {
        let ok = (3..=8).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit());
        if !ok {
            return Err(DomainError::InvalidAccountCode(s.to_owned()));
        }
        Ok(AccountCode(s.to_owned()))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
    pub fn class(&self) -> u8 {
        self.0.as_bytes()[0] - b'0'
    }
    pub fn starts_with(&self, prefix: &str) -> bool {
        self.0.starts_with(prefix)
    }
}
impl fmt::Display for AccountCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl TryFrom<String> for AccountCode {
    type Error = DomainError;
    fn try_from(s: String) -> Result<Self, DomainError> {
        AccountCode::new(&s)
    }
}
impl From<AccountCode> for String {
    fn from(c: AccountCode) -> String {
        c.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Debit,
    Credit,
}
impl Side {
    pub fn opposite(self) -> Side {
        match self {
            Side::Debit => Side::Credit,
            Side::Credit => Side::Debit,
        }
    }
    pub fn as_char(self) -> char {
        match self {
            Side::Debit => 'D',
            Side::Credit => 'C',
        }
    }
    pub fn from_char(c: char) -> Result<Self, DomainError> {
        match c {
            'D' => Ok(Side::Debit),
            'C' => Ok(Side::Credit),
            _ => Err(DomainError::InvalidInput(format!("phía không hợp lệ: {c}"))),
        }
    }
}

macro_rules! text_enum {
    ($name:ident { $($var:ident = $s:literal),+ $(,)? }) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        #[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
        pub enum $name { $($var),+ }
        impl $name {
            pub fn as_str(self) -> &'static str { match self { $(Self::$var => $s),+ } }
            pub fn parse(s: &str) -> Result<Self, DomainError> {
                match s { $($s => Ok(Self::$var),)+ _ => Err(DomainError::InvalidInput(format!("{}: giá trị không hợp lệ {s:?}", stringify!($name)))) }
            }
        }
    };
}

text_enum!(AccountKind { Asset = "asset", Liability = "liability", Equity = "equity", Revenue = "revenue", Expense = "expense", ResultDetermination = "result" });
text_enum!(BalanceNature { Debit = "debit", Credit = "credit", Both = "both" });
text_enum!(ObjectKind { Customer = "customer", Supplier = "supplier", Employee = "employee", InternalUnit = "internal_unit", Other = "other" });
text_enum!(ObjectRole { Customer = "customer", Supplier = "supplier", Employee = "employee", InternalUnit = "internal_unit" });

impl ObjectKind {
    pub fn as_role(self) -> Option<ObjectRole> {
        match self {
            Self::Customer => Some(ObjectRole::Customer),
            Self::Supplier => Some(ObjectRole::Supplier),
            Self::Employee => Some(ObjectRole::Employee),
            Self::InternalUnit => Some(ObjectRole::InternalUnit),
            Self::Other => None,
        }
    }
}

impl ObjectRole {
    pub fn label(self) -> &'static str {
        match self {
            Self::Customer => "Khách hàng",
            Self::Supplier => "Nhà cung cấp",
            Self::Employee => "Nhân viên",
            Self::InternalUnit => "Đơn vị nội bộ",
        }
    }
    pub fn as_kind(self) -> ObjectKind {
        match self {
            Self::Customer => ObjectKind::Customer,
            Self::Supplier => ObjectKind::Supplier,
            Self::Employee => ObjectKind::Employee,
            Self::InternalUnit => ObjectKind::InternalUnit,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct ObjectRoleInfo {
    pub role: ObjectRole,
    pub active: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct Account {
    pub id: AccountId,
    pub code: AccountCode,
    pub name: String,
    pub parent: Option<AccountId>,
    pub level: u8,
    pub kind: AccountKind,
    pub nature: BalanceNature,
    pub is_contra: bool,
    pub object_kind: Option<ObjectKind>,
    pub track_fx: bool,
    pub is_system: bool,
    pub active: bool,
    #[serde(default)]
    pub dim_required: Vec<crate::dims::DimKind>,
}

impl Account {
    pub fn is_pnl(&self) -> bool {
        matches!(self.code.class(), 5..=8)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct AccountingObject {
    pub id: ObjectId,
    pub code: String,
    pub name: String,
    pub kind: ObjectKind,
    #[serde(default)]
    pub roles: Vec<ObjectRoleInfo>,
    pub tax_code: String,
    pub address: String,
    pub active: bool,
}

impl AccountingObject {
    pub fn has_role(&self, r: ObjectRole) -> bool {
        self.roles.iter().any(|x| x.role == r && x.active)
    }

    pub fn satisfies(&self, req: ObjectKind) -> bool {
        match req.as_role() {
            None => true,
            Some(r) => self.has_role(r),
        }
    }

    pub fn primary_kind(&self) -> ObjectKind {
        const ORDER: [ObjectRole; 4] = [
            ObjectRole::Customer,
            ObjectRole::Supplier,
            ObjectRole::Employee,
            ObjectRole::InternalUnit,
        ];
        ORDER
            .into_iter()
            .find(|r| self.has_role(*r))
            .map(ObjectRole::as_kind)
            .unwrap_or(ObjectKind::Other)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn account_code_rules() {
        assert!(AccountCode::new("111").is_ok());
        assert!(AccountCode::new("11211111").is_ok());
        assert!(AccountCode::new("11").is_err());
        assert!(AccountCode::new("111111111").is_err());
        assert!(AccountCode::new("11a").is_err());
        assert_eq!(AccountCode::new("511").unwrap().class(), 5);
    }
}
