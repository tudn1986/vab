use crate::codec::*;
use crate::stock::bad;
use crate::{Db, audit, db, in_tx};
use vab_app::AppError;
use vab_app::signers::{PrintHeader, ReportSigners};
use vab_domain::permission::Actor;

fn clean(label: &str, v: &str) -> Result<String, AppError> {
    let t = v.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.chars().count() > 120 {
        return Err(bad(format!("{label}: tối đa 120 ký tự.")));
    }
    if t.chars().any(char::is_control) {
        return Err(bad(format!("{label}: không được có ký tự điều khiển.")));
    }
    Ok(t)
}

impl Db {
    pub(crate) async fn load_report_signers(&self) -> Result<ReportSigners, AppError> {
        let mut r = self.read().await?;
        let row = sqlx::query(
            "SELECT place, preparer_name, chief_accountant_name, director_title, director_name FROM report_signers WHERE id = 1",
        )
        .fetch_one(&mut *r)
        .await
        .map_err(db)?;
        Ok(ReportSigners {
            place: col(&row, "place")?,
            preparer_name: col(&row, "preparer_name")?,
            chief_accountant_name: col(&row, "chief_accountant_name")?,
            director_title: col(&row, "director_title")?,
            director_name: col(&row, "director_name")?,
        })
    }

    pub(crate) async fn print_header(&self, _actor: &Actor) -> Result<PrintHeader, AppError> {
        let company = self.company().await?;
        let signers = self.load_report_signers().await?;
        Ok(PrintHeader {
            name: company.name,
            tax_code: company.tax_code,
            address: company.address,
            signers,
        })
    }

    pub(crate) async fn report_signers(&self, _actor: &Actor) -> Result<ReportSigners, AppError> {
        self.load_report_signers().await
    }

    pub(crate) async fn set_report_signers(
        &self,
        actor: &Actor,
        input: &ReportSigners,
    ) -> Result<ReportSigners, AppError> {
        let v = ReportSigners {
            place: clean("Địa danh", &input.place)?,
            preparer_name: clean("Người lập biểu", &input.preparer_name)?,
            chief_accountant_name: clean("Kế toán trưởng", &input.chief_accountant_name)?,
            director_title: clean("Chức danh người đại diện", &input.director_title)?,
            director_name: clean("Người đại diện", &input.director_name)?,
        };
        let stamp = t2s(now());
        in_tx!(self, |tx| {
            let c = tx.c();
            sqlx::query(
                "UPDATE report_signers SET place = ?1, preparer_name = ?2, chief_accountant_name = ?3, director_title = ?4, \
                 director_name = ?5, updated_by = ?6, updated_at = ?7 WHERE id = 1",
            )
            .bind(&v.place)
            .bind(&v.preparer_name)
            .bind(&v.chief_accountant_name)
            .bind(&v.director_title)
            .bind(&v.director_name)
            .bind(&actor.username)
            .bind(&stamp)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "report_signers_saved",
                "",
                &format!(
                    "lập: {}; KTT: {}; {}: {}",
                    v.preparer_name,
                    v.chief_accountant_name,
                    v.director_title_or_default(),
                    v.director_name
                ),
            )
            .await?;
            Ok::<(), AppError>(())
        })?;
        Ok(v)
    }
}

vab_app::signers_ops!(impl_port);

impl Db {
    pub fn signers(&self) -> vab_app::service::SignersService<'_, Db> {
        vab_app::service::SignersService::new(self)
    }
}
