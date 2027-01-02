use sqlx::Row;
use sqlx::sqlite::SqliteRow;
use time::format_description::well_known::Rfc3339;
use time::{Date, OffsetDateTime};
use uuid::Uuid;
use vab_app::AppError;
use vab_domain::dates::{format_date, parse_date};

pub trait IdBlob {
    fn blob(&self) -> Vec<u8>;
}

macro_rules! idblob {
    ($($t:ident),+) => {$(
        impl IdBlob for vab_domain::$t {
            fn blob(&self) -> Vec<u8> { self.as_uuid().as_bytes().to_vec() }
        }
    )+};
}
idblob!(
    VoucherId,
    AccountId,
    ObjectId,
    UserId,
    RoleId,
    PeriodId,
    FiscalYearId,
    LedgerEntryId,
    NumberRuleId,
    DimId,
    BankAccountId
);

pub fn uuid_of(b: &[u8]) -> Result<Uuid, AppError> {
    Uuid::from_slice(b).map_err(AppError::internal)
}

macro_rules! idget {
    ($fn:ident, $t:ident) => {
        pub fn $fn(row: &SqliteRow, col: &str) -> Result<vab_domain::$t, AppError> {
            let b: Vec<u8> = row.try_get(col).map_err(AppError::internal)?;
            Ok(vab_domain::$t::from_uuid(uuid_of(&b)?))
        }
    };
}
idget!(get_voucher_id, VoucherId);
idget!(get_account_id, AccountId);
idget!(get_object_id, ObjectId);
idget!(get_user_id, UserId);
idget!(get_role_id, RoleId);
idget!(get_period_id, PeriodId);
idget!(get_fiscal_year_id, FiscalYearId);
idget!(get_entry_id, LedgerEntryId);
idget!(get_rule_id, NumberRuleId);
idget!(get_dim_id, DimId);
idget!(get_bank_account_id, BankAccountId);

pub fn opt_blob_id<T>(
    row: &SqliteRow,
    col: &str,
    mk: fn(Uuid) -> T,
) -> Result<Option<T>, AppError> {
    let b: Option<Vec<u8>> = row.try_get(col).map_err(AppError::internal)?;
    b.map(|b| uuid_of(&b).map(mk)).transpose()
}

pub fn d2s(d: Date) -> String {
    format_date(d)
}

pub fn s2d(s: &str) -> Result<Date, AppError> {
    parse_date(s).map_err(AppError::from)
}

pub fn now() -> OffsetDateTime {
    OffsetDateTime::now_utc()
}

pub fn t2s(t: OffsetDateTime) -> String {
    t.format(&Rfc3339).expect("RFC 3339 format")
}

pub fn s2t(s: &str) -> Result<OffsetDateTime, AppError> {
    OffsetDateTime::parse(s, &Rfc3339).map_err(AppError::internal)
}

pub fn col<'r, T>(row: &'r SqliteRow, name: &str) -> Result<T, AppError>
where
    T: sqlx::Decode<'r, sqlx::Sqlite> + sqlx::Type<sqlx::Sqlite>,
{
    row.try_get(name).map_err(AppError::internal)
}

pub fn dims_of(row: &SqliteRow) -> Result<vab_domain::Dims, AppError> {
    use vab_domain::DimId;
    Ok(vab_domain::Dims {
        department: opt_blob_id(row, "dim_department", DimId::from_uuid)?,
        expense_item: opt_blob_id(row, "dim_expense_item", DimId::from_uuid)?,
        project: opt_blob_id(row, "dim_project", DimId::from_uuid)?,
        contract: opt_blob_id(row, "dim_contract", DimId::from_uuid)?,
        cost_object: opt_blob_id(row, "dim_cost_object", DimId::from_uuid)?,
        statistic: opt_blob_id(row, "dim_statistic", DimId::from_uuid)?,
    })
}

pub fn dim_blobs(d: &vab_domain::Dims) -> [Option<Vec<u8>>; 6] {
    [
        d.department.map(|v| v.blob()),
        d.expense_item.map(|v| v.blob()),
        d.project.map(|v| v.blob()),
        d.contract.map(|v| v.blob()),
        d.cost_object.map(|v| v.blob()),
        d.statistic.map(|v| v.blob()),
    ]
}

pub fn dim_column(kind: vab_domain::DimKind) -> &'static str {
    use vab_domain::DimKind;
    match kind {
        DimKind::Department => "l.dim_department",
        DimKind::ExpenseItem => "l.dim_expense_item",
        DimKind::Project => "l.dim_project",
        DimKind::Contract => "l.dim_contract",
        DimKind::CostObject => "l.dim_cost_object",
        DimKind::Statistic => "l.dim_statistic",
    }
}
