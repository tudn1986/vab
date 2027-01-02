use crate::codec::*;
use crate::{Db, audit, db, in_tx};
use sqlx::Row;
use vab_app::AppError;
use vab_domain::UserId;

pub use vab_app::reports::{StatementRunInfo, VatRateView};

#[derive(Clone, Debug, serde::Serialize)]
pub struct VatRateRow {
    #[serde(flatten)]
    pub rate: VatRateView,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub valid_to: Option<String>,
}

impl Db {
    pub fn whole_company(&self) -> Db {
        let mut d = self.clone();
        d.scope = None;
        d
    }

    pub async fn limited_branches(&self, user: UserId) -> Result<Option<Vec<String>>, AppError> {
        let mut r = self.read().await?;
        let all: Option<bool> =
            sqlx::query_scalar("SELECT all_branches FROM app_user WHERE id = ?1")
                .bind(user.blob())
                .fetch_optional(&mut *r)
                .await
                .map_err(db)?;
        if all.unwrap_or(true) {
            return Ok(None);
        }
        sqlx::query_scalar(
            "SELECT b.code FROM user_branch_access a JOIN branch b ON b.id = a.branch_id \
             WHERE a.user_id = ?1 ORDER BY b.code",
        )
        .bind(user.blob())
        .fetch_all(&mut *r)
        .await
        .map(Some)
        .map_err(db)
    }

    pub async fn log_export(&self, by: &str, kind: &str, range: &str) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            audit::append(tx.c(), by, "report_exported", kind, range).await?;
            Ok::<(), AppError>(())
        })
    }

    pub async fn vat_rate_rows(
        &self,
        date: time::Date,
        expired: bool,
    ) -> Result<Vec<VatRateRow>, AppError> {
        let now = self.vat_rates_on(date).await?;
        let old: Vec<(String, String, String, String)> = if expired {
            let mut r = self.read().await?;
            sqlx::query_as(
                "SELECT code, name, percent, valid_to FROM vat_rate v WHERE valid_to < ?1 \
                 AND valid_to = (SELECT MAX(x.valid_to) FROM vat_rate x WHERE x.code = v.code AND x.valid_to < ?1) \
                 AND NOT EXISTS (SELECT 1 FROM vat_rate x WHERE x.code = v.code AND x.valid_from <= ?1 \
                     AND (x.valid_to IS NULL OR x.valid_to >= ?1)) ORDER BY code",
            )
            .bind(d2s(date))
            .fetch_all(&mut *r)
            .await
            .map_err(db)?
        } else {
            Vec::new()
        };
        let live = now.into_iter().map(|rate| VatRateRow {
            rate,
            valid_to: None,
        });
        let gone = old.into_iter().map(|(code, name, percent, to)| VatRateRow {
            rate: VatRateView {
                code,
                name,
                percent,
            },
            valid_to: Some(to),
        });
        Ok(live.chain(gone).collect())
    }

    pub async fn vat_rates_on(&self, date: time::Date) -> Result<Vec<VatRateView>, AppError> {
        let mut r = self.read().await?;
        let d = d2s(date);
        let rows = sqlx::query("SELECT * FROM vat_rate WHERE valid_from <= ?1 AND (valid_to IS NULL OR valid_to >= ?1) ORDER BY code")
            .bind(d)
            .fetch_all(&mut *r)
            .await
            .map_err(db)?;
        rows.iter()
            .map(|x| {
                Ok(VatRateView {
                    code: col(x, "code")?,
                    name: col(x, "name")?,
                    percent: col(x, "percent")?,
                })
            })
            .collect()
    }

    pub async fn company(&self) -> Result<vab_domain::CompanyProfile, AppError> {
        let mut r = self.read().await?;
        let row = sqlx::query("SELECT * FROM company_profile WHERE id = 1")
            .fetch_one(&mut *r)
            .await
            .map_err(db)?;
        Ok(vab_domain::CompanyProfile {
            name: col(&row, "name")?,
            tax_code: col(&row, "tax_code")?,
            address: col(&row, "address")?,
        })
    }

    pub async fn save_statement_run(
        &self,
        by: UserId,
        username: &str,
        code: &str,
        params_json: &str,
        package_version: &str,
        values_json: &str,
    ) -> Result<String, AppError> {
        let id = uuid::Uuid::now_v7();
        in_tx!(self, |tx| {
            let c = tx.c();
            sqlx::query(
                "INSERT INTO statement_run (id, code, params_json, rule_package_version, created_at, created_by, values_json) VALUES (?1,?2,?3,?4,?5,?6,?7)",
            )
            .bind(id.as_bytes().to_vec())
            .bind(code)
            .bind(params_json)
            .bind(package_version)
            .bind(t2s(now()))
            .bind(by.blob())
            .bind(values_json)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            audit::append(c, username, "statement_run", code, params_json).await?;
            Ok::<(), AppError>(())
        })?;
        Ok(id.hyphenated().to_string())
    }

    pub async fn get_statement_run(
        &self,
        id: &str,
    ) -> Result<(StatementRunInfo, String), AppError> {
        let u = uuid::Uuid::parse_str(id).map_err(|_| {
            AppError::bad_request("invalid_input", "Mã lần lập báo cáo không hợp lệ.")
        })?;
        let mut r = self.read().await?;
        let row = sqlx::query("SELECT s.*, COALESCE((SELECT u.username FROM app_user u WHERE u.id = s.created_by), '') AS created_by_name FROM statement_run s WHERE s.id = ?1")
            .bind(u.as_bytes().to_vec())
            .fetch_optional(&mut *r)
            .await
            .map_err(db)?
            .ok_or_else(|| AppError::not_found("lần lập báo cáo"))?;
        Ok((
            StatementRunInfo {
                id: id.to_owned(),
                code: col(&row, "code")?,
                created_at: col(&row, "created_at")?,
                rule_package_version: col(&row, "rule_package_version")?,
                params_json: col(&row, "params_json")?,
                created_by: col(&row, "created_by_name")?,
            },
            row.try_get::<String, _>("values_json")
                .map_err(AppError::internal)?,
        ))
    }

    pub async fn list_statement_runs(&self) -> Result<Vec<StatementRunInfo>, AppError> {
        let mut r = self.read().await?;
        let rows = sqlx::query("SELECT s.*, COALESCE((SELECT u.username FROM app_user u WHERE u.id = s.created_by), '') AS created_by_name FROM statement_run s ORDER BY s.created_at DESC LIMIT 200")
            .fetch_all(&mut *r)
            .await
            .map_err(db)?;
        rows.iter()
            .map(|row| {
                Ok(StatementRunInfo {
                    id: uuid_of(&col::<Vec<u8>>(row, "id")?)?
                        .hyphenated()
                        .to_string(),
                    code: col(row, "code")?,
                    created_at: col(row, "created_at")?,
                    rule_package_version: col(row, "rule_package_version")?,
                    params_json: col(row, "params_json")?,
                    created_by: col(row, "created_by_name")?,
                })
            })
            .collect()
    }
}
