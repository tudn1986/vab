use crate::codec::*;
use crate::stock::bad;
use crate::{Db, audit, db, in_tx};
use vab_app::AppError;
use vab_app::notetext::*;
use vab_domain::permission::Actor;

fn check(year: i32, section: &str) -> Result<(), AppError> {
    if !(2000..=2100).contains(&year) {
        return Err(bad("Năm phải trong khoảng 2000 đến 2100."));
    }
    let ok = !section.is_empty()
        && section.len() <= 12
        && section
            .chars()
            .all(|c| matches!(c, 'I' | 'V' | 'X' | '.') || c.is_ascii_digit());
    if ok {
        Ok(())
    } else {
        Err(bad("Mã mục thuyết minh không hợp lệ."))
    }
}

impl Db {
    pub(crate) async fn list_note_texts(
        &self,
        _actor: &Actor,
        year: i32,
    ) -> Result<Vec<NoteTextRow>, AppError> {
        check(year, "I")?;
        let mut r = self.read().await?;
        let rows: Vec<(String, String, String, String)> = sqlx::query_as(
            "SELECT section, body, updated_by, updated_at FROM report_note_text WHERE year = ?1 ORDER BY section",
        )
        .bind(year)
        .fetch_all(&mut *r)
        .await
        .map_err(db)?;
        Ok(rows
            .into_iter()
            .map(|(section, body, updated_by, updated_at)| NoteTextRow {
                section,
                body,
                updated_by,
                updated_at,
            })
            .collect())
    }

    pub(crate) async fn save_note_text(
        &self,
        actor: &Actor,
        year: i32,
        section: &str,
        body: &str,
    ) -> Result<Option<NoteTextRow>, AppError> {
        check(year, section)?;
        let body = body.trim();
        if body.chars().count() > MAX_BODY {
            return Err(bad(format!("Mỗi mục tối đa {MAX_BODY} ký tự.")));
        }
        let stamp = t2s(now());
        in_tx!(self, |tx| {
            let c = tx.c();
            let cleared = body.is_empty();
            if cleared {
                sqlx::query("DELETE FROM report_note_text WHERE year = ?1 AND section = ?2")
                    .bind(year)
                    .bind(section)
                    .execute(&mut *c)
                    .await
                    .map_err(db)?;
            } else {
                sqlx::query(
                    "INSERT INTO report_note_text (year, section, body, updated_by, updated_at) VALUES (?1,?2,?3,?4,?5) \
                     ON CONFLICT (year, section) DO UPDATE SET body = excluded.body, updated_by = excluded.updated_by, updated_at = excluded.updated_at",
                )
                .bind(year)
                .bind(section)
                .bind(body)
                .bind(&actor.username)
                .bind(&stamp)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            }
            audit::append(
                c,
                &actor.username,
                if cleared {
                    "note_text_cleared"
                } else {
                    "note_text_saved"
                },
                &format!("{year} {section}"),
                &format!("{} ký tự", body.chars().count()),
            )
            .await?;
            Ok::<(), AppError>(())
        })?;
        Ok((!body.is_empty()).then(|| NoteTextRow {
            section: section.to_owned(),
            body: body.to_owned(),
            updated_by: actor.username.clone(),
            updated_at: stamp,
        }))
    }

    pub(crate) async fn note_facts(&self, _actor: &Actor) -> Result<NoteFacts, AppError> {
        let company = self.company().await?;
        let signers = self.load_report_signers().await?;
        let mut r = self.read().await?;
        let s: (String, i64, String, String, i64, String, String) = sqlx::query_as(
            "SELECT regime, fy_start_month, books_start_date, functional_currency, foreign_enabled, vat_method, vat_period \
             FROM accounting_settings WHERE id = 1",
        )
        .fetch_one(&mut *r)
        .await
        .map_err(db)?;
        let stock_methods: Vec<String> = sqlx::query_scalar(
            "SELECT DISTINCT method FROM stock_item WHERE active = 1 ORDER BY method",
        )
        .fetch_all(&mut *r)
        .await
        .map_err(db)?;
        let fixed_assets: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM asset WHERE kind = 'fixed' AND disposed_on IS NULL",
        )
        .fetch_one(&mut *r)
        .await
        .map_err(db)?;
        Ok(NoteFacts {
            name: company.name,
            tax_code: company.tax_code,
            address: company.address,
            regime: s.0,
            fy_start_month: u8::try_from(s.1).map_err(AppError::internal)?,
            books_start_date: s.2,
            functional_currency: s.3,
            foreign_enabled: s.4 != 0,
            vat_method: s.5,
            vat_period: s.6,
            stock_methods,
            fixed_assets,
            signers,
        })
    }
}

impl Db {
    pub(crate) async fn copy_note_texts(
        &self,
        actor: &Actor,
        from_year: i32,
        year: i32,
        overwrite: bool,
    ) -> Result<usize, AppError> {
        check(from_year, "I")?;
        check(year, "I")?;
        if from_year == year {
            return Err(bad("Năm nguồn phải khác năm đang soạn."));
        }
        let stamp = t2s(now());
        let n = in_tx!(self, |tx| {
            let c = tx.c();
            let sql = if overwrite {
                "INSERT INTO report_note_text (year, section, body, updated_by, updated_at) \
                 SELECT ?2, section, body, ?3, ?4 FROM report_note_text WHERE year = ?1 \
                 ON CONFLICT (year, section) DO UPDATE SET body = excluded.body, updated_by = excluded.updated_by, updated_at = excluded.updated_at"
            } else {
                "INSERT INTO report_note_text (year, section, body, updated_by, updated_at) \
                 SELECT ?2, section, body, ?3, ?4 FROM report_note_text WHERE year = ?1 \
                 ON CONFLICT (year, section) DO NOTHING"
            };
            let n = sqlx::query(sql)
                .bind(from_year)
                .bind(year)
                .bind(&actor.username)
                .bind(&stamp)
                .execute(&mut *c)
                .await
                .map_err(db)?
                .rows_affected();
            audit::append(
                c,
                &actor.username,
                "note_text_copied",
                &format!("{from_year} -> {year}"),
                &format!(
                    "{n} mục{}",
                    if overwrite {
                        " (thay chữ đã lưu)"
                    } else {
                        ""
                    }
                ),
            )
            .await?;
            Ok::<u64, AppError>(n)
        })?;
        Ok(n as usize)
    }
}

fn check_interim(to: &str, section: &str) -> Result<(), AppError> {
    let d = vab_domain::dates::parse_date(to)
        .map_err(|_| bad("Ngày kết thúc kỳ báo cáo giữa niên độ không hợp lệ (yyyy-MM-dd)."))?;
    check(d.year(), section)
}

impl Db {
    pub(crate) async fn list_interim_note_texts(
        &self,
        _actor: &Actor,
        to: &str,
    ) -> Result<Vec<NoteTextRow>, AppError> {
        check_interim(to, "I")?;
        let mut r = self.read().await?;
        let rows: Vec<(String, String, String, String)> = sqlx::query_as(
            "SELECT section, body, updated_by, updated_at FROM report_note_text_interim WHERE period_end = ?1 ORDER BY section",
        )
        .bind(to)
        .fetch_all(&mut *r)
        .await
        .map_err(db)?;
        Ok(rows
            .into_iter()
            .map(|(section, body, updated_by, updated_at)| NoteTextRow {
                section,
                body,
                updated_by,
                updated_at,
            })
            .collect())
    }

    pub(crate) async fn save_interim_note_text(
        &self,
        actor: &Actor,
        to: &str,
        section: &str,
        body: &str,
    ) -> Result<Option<NoteTextRow>, AppError> {
        check_interim(to, section)?;
        let body = body.trim();
        if body.chars().count() > MAX_BODY {
            return Err(bad(format!("Mỗi mục tối đa {MAX_BODY} ký tự.")));
        }
        let stamp = t2s(now());
        in_tx!(self, |tx| {
            let c = tx.c();
            let cleared = body.is_empty();
            if cleared {
                sqlx::query(
                    "DELETE FROM report_note_text_interim WHERE period_end = ?1 AND section = ?2",
                )
                .bind(to)
                .bind(section)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            } else {
                sqlx::query(
                    "INSERT INTO report_note_text_interim (period_end, section, body, updated_by, updated_at) VALUES (?1,?2,?3,?4,?5) \
                     ON CONFLICT (period_end, section) DO UPDATE SET body = excluded.body, updated_by = excluded.updated_by, updated_at = excluded.updated_at",
                )
                .bind(to)
                .bind(section)
                .bind(body)
                .bind(&actor.username)
                .bind(&stamp)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            }
            audit::append(
                c,
                &actor.username,
                if cleared {
                    "interim_note_text_cleared"
                } else {
                    "interim_note_text_saved"
                },
                &format!("{to} {section}"),
                &format!("{} ký tự", body.chars().count()),
            )
            .await?;
            Ok::<(), AppError>(())
        })?;
        Ok((!body.is_empty()).then(|| NoteTextRow {
            section: section.to_owned(),
            body: body.to_owned(),
            updated_by: actor.username.clone(),
            updated_at: stamp,
        }))
    }
}

impl Db {
    pub(crate) async fn copy_interim_note_texts(
        &self,
        actor: &Actor,
        from_to: &str,
        to: &str,
        overwrite: bool,
    ) -> Result<usize, AppError> {
        check_interim(from_to, "I")?;
        check_interim(to, "I")?;
        if from_to == to {
            return Err(bad("Kỳ nguồn phải khác kỳ đang soạn."));
        }
        let stamp = t2s(now());
        let n = in_tx!(self, |tx| {
            let c = tx.c();
            let sql = if overwrite {
                "INSERT INTO report_note_text_interim (period_end, section, body, updated_by, updated_at) \
                 SELECT ?2, section, body, ?3, ?4 FROM report_note_text_interim WHERE period_end = ?1 \
                 ON CONFLICT (period_end, section) DO UPDATE SET body = excluded.body, updated_by = excluded.updated_by, updated_at = excluded.updated_at"
            } else {
                "INSERT INTO report_note_text_interim (period_end, section, body, updated_by, updated_at) \
                 SELECT ?2, section, body, ?3, ?4 FROM report_note_text_interim WHERE period_end = ?1 \
                 ON CONFLICT (period_end, section) DO NOTHING"
            };
            let n = sqlx::query(sql)
                .bind(from_to)
                .bind(to)
                .bind(&actor.username)
                .bind(&stamp)
                .execute(&mut *c)
                .await
                .map_err(db)?
                .rows_affected();
            audit::append(
                c,
                &actor.username,
                "interim_note_text_copied",
                &format!("{from_to} -> {to}"),
                &format!(
                    "{n} mục{}",
                    if overwrite {
                        " (thay chữ đã lưu)"
                    } else {
                        ""
                    }
                ),
            )
            .await?;
            Ok::<u64, AppError>(n)
        })?;
        Ok(n as usize)
    }
}

vab_app::notetext_ops!(impl_port);

impl Db {
    pub fn notetext(&self) -> vab_app::service::NotetextService<'_, Db> {
        vab_app::service::NotetextService::new(self)
    }
}
