use crate::{Db, db};
use sqlx::SqliteConnection;
use vab_app::AppError;
use vab_catalog::Catalog;

pub(crate) async fn package_code(c: &mut SqliteConnection) -> Result<String, AppError> {
    let code: Option<String> =
        sqlx::query_scalar("SELECT rule_package FROM accounting_settings WHERE id = 1")
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
    code.ok_or_else(|| AppError::not_found("thiết lập kế toán"))
}

pub(crate) async fn catalog(c: &mut SqliteConnection) -> Result<Catalog, AppError> {
    let code = package_code(c).await?;
    Catalog::by_code(&code).map_err(AppError::internal)
}

pub(crate) async fn has_account(c: &mut SqliteConnection, code: &str) -> Result<bool, AppError> {
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM account WHERE code = ?1")
        .bind(code)
        .fetch_one(&mut *c)
        .await
        .map_err(db)?;
    Ok(n > 0)
}

impl Db {
    pub async fn rule_catalog(&self) -> Result<Catalog, AppError> {
        let mut r = self.read().await?;
        catalog(&mut r).await
    }
}
