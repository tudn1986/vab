use crate::codec::*;
use crate::{Db, audit, db, in_tx};
use sha2::{Digest, Sha256};
use vab_app::AppError;
use vab_app::review::*;
use vab_catalog::trang_thai;
use vab_domain::permission::Actor;

pub(crate) fn version_of(text: &str) -> String {
    hex::encode(&Sha256::digest(text.as_bytes())[..8])
}

fn status_of(signed_version: &Option<String>, version: &str) -> &'static str {
    match signed_version {
        None => "open",
        Some(v) if v == version => "signed",
        Some(_) => "changed",
    }
}

fn item(row: &sqlx::sqlite::SqliteRow) -> Result<ReviewItem, AppError> {
    let version: String = col(row, "version")?;
    let signed_version: Option<String> = col(row, "signed_version")?;
    Ok(ReviewItem {
        code: col(row, "code")?,
        group: col(row, "grp")?,
        title: col(row, "title")?,
        text: col(row, "text")?,
        status: status_of(&signed_version, &version).to_owned(),
        version,
        signed_by: col(row, "signed_by")?,
        signed_at: col(row, "signed_at")?,
        note: col(row, "note")?,
    })
}

impl Db {
    pub(crate) async fn list_review_items(
        &self,
        _actor: &Actor,
        defs: &[ReviewDef],
    ) -> Result<Vec<ReviewItem>, AppError> {
        let stamp = t2s(now());
        in_tx!(self, |tx| {
            let c = tx.c();
            for d in defs {
                let v = version_of(&d.text);
                let cu: Option<String> = sqlx::query_scalar(
                    "SELECT text FROM review_item WHERE code = ?1 AND version <> ?2 AND signed_version = version",
                )
                .bind(&d.code)
                .bind(&v)
                .fetch_optional(&mut *c)
                .await
                .map_err(db)?;
                let giu_chu_ky = cu.is_some_and(|t| trang_thai::cung_noi_dung(&t, &d.text));
                sqlx::query(
                    "INSERT INTO review_item (code, grp, title, text, version, signed_version, signed_by, signed_at, note, updated_at) \
                     VALUES (?1, ?2, ?3, ?4, ?5, NULL, '', '', '', ?6) \
                     ON CONFLICT(code) DO UPDATE SET grp = ?2, title = ?3, text = ?4, version = ?5, \
                     signed_version = CASE WHEN ?7 THEN ?5 ELSE review_item.signed_version END, \
                     updated_at = CASE WHEN review_item.version = ?5 THEN review_item.updated_at ELSE ?6 END",
                )
                .bind(&d.code)
                .bind(&d.group)
                .bind(&d.title)
                .bind(&d.text)
                .bind(&v)
                .bind(&stamp)
                .bind(giu_chu_ky)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            }
            Ok::<(), AppError>(())
        })?;
        let mut r = self.read().await?;
        let rows = sqlx::query("SELECT * FROM review_item ORDER BY grp, code")
            .fetch_all(&mut *r)
            .await
            .map_err(db)?;
        let mut out = Vec::new();
        for row in &rows {
            let it = item(row)?;
            if defs.iter().any(|d| d.code == it.code) {
                out.push(it);
            }
        }
        Ok(out)
    }

    async fn review_row(&self, code: &str) -> Result<Option<ReviewItem>, AppError> {
        let mut r = self.read().await?;
        let row = sqlx::query("SELECT * FROM review_item WHERE code = ?1")
            .bind(code)
            .fetch_optional(&mut *r)
            .await
            .map_err(db)?;
        row.as_ref().map(item).transpose()
    }

    pub(crate) async fn sign_review_item(
        &self,
        actor: &Actor,
        code: &str,
        input: &ReviewSignInput,
    ) -> Result<ReviewItem, AppError> {
        let note = input.note.trim();
        if note.chars().count() > 500 {
            return Err(AppError::bad_request(
                "invalid_input",
                "Ghi chú tối đa 500 ký tự.",
            ));
        }
        let cur = self
            .review_row(code)
            .await?
            .ok_or_else(|| AppError::not_found("điểm cần rà soát"))?;
        if cur.version != input.version {
            return Err(AppError::conflict(
                "review_changed",
                "Nội dung của điểm này đã đổi so với bản bạn đã đọc. Hãy tải lại và đọc lại trước khi ký.",
            ));
        }
        let stamp = t2s(now());
        in_tx!(self, |tx| {
            let c = tx.c();
            sqlx::query(
                "UPDATE review_item SET signed_version = ?2, signed_by = ?3, signed_at = ?4, note = ?5 WHERE code = ?1",
            )
            .bind(code)
            .bind(&cur.version)
            .bind(&actor.username)
            .bind(&stamp)
            .bind(note)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            audit::append(c, &actor.username, "review_signed", code, note).await?;
            Ok::<(), AppError>(())
        })?;
        self.review_row(code)
            .await?
            .ok_or_else(|| AppError::not_found("điểm cần rà soát"))
    }

    pub(crate) async fn unsign_review_item(
        &self,
        actor: &Actor,
        code: &str,
        input: &ReviewSignInput,
    ) -> Result<ReviewItem, AppError> {
        let note = input.note.trim();
        if note.is_empty() {
            return Err(AppError::bad_request(
                "reason_required",
                "Phải nhập lý do rút chữ ký.",
            ));
        }
        let cur = self
            .review_row(code)
            .await?
            .ok_or_else(|| AppError::not_found("điểm cần rà soát"))?;
        if cur.status == "open" {
            return Err(AppError::conflict("not_signed", "Điểm này chưa được ký."));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            sqlx::query(
                "UPDATE review_item SET signed_version = NULL, signed_by = '', signed_at = '', note = ?2 WHERE code = ?1",
            )
            .bind(code)
            .bind(note)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            audit::append(c, &actor.username, "review_unsigned", code, note).await?;
            Ok::<(), AppError>(())
        })?;
        self.review_row(code)
            .await?
            .ok_or_else(|| AppError::not_found("điểm cần rà soát"))
    }

    pub(crate) async fn review_text(
        &self,
        _actor: &Actor,
        code: &str,
        draft: &str,
    ) -> Result<String, AppError> {
        let Some(row) = self.review_row(code).await? else {
            return Ok(draft.to_owned());
        };
        let signed = row.status != "open";
        let status = if !signed {
            "open"
        } else if row.status == "signed" && trang_thai::cung_noi_dung(&row.text, draft) {
            "signed"
        } else {
            "changed"
        };
        let line = status_line(draft, status, &row.signed_by, &row.signed_at, &row.note);
        let cau = trang_thai::cau(draft);
        Ok(if status == "signed" && !cau.is_empty() {
            format!("{line} {cau}")
        } else {
            line
        })
    }
}

vab_app::review_ops!(impl_port);

impl Db {
    pub fn review(&self) -> vab_app::service::ReviewService<'_, Db> {
        vab_app::service::ReviewService::new(self)
    }
}
