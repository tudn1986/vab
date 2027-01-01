use crate::codec::*;
use crate::{Db, audit, db, in_tx};
use sqlx::SqliteConnection;
use time::Duration;
use vab_app::AppError;
use vab_app::ext101h::{VoucherDueInput, VoucherDueView};
use vab_domain::VoucherId;
use vab_domain::permission::Actor;

async fn view(c: &mut SqliteConnection, id: VoucherId) -> Result<VoucherDueView, AppError> {
    let row = sqlx::query(
        "SELECT t.doc_date, COALESCE(d.due_date, '') AS due, o.code AS ocode FROM trade_doc t \
         JOIN accounting_object o ON o.id = t.partner_id \
         LEFT JOIN voucher_due d ON d.voucher_id = t.voucher_id WHERE t.voucher_id = ?1",
    )
    .bind(id.as_uuid().as_bytes().to_vec())
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?
    .ok_or_else(|| AppError::not_found("chứng từ mua bán"))?;
    let ocode: String = col(&row, "ocode")?;
    let terms = crate::partners::term_days_of(c, &ocode).await?;
    Ok(VoucherDueView {
        voucher_id: id.as_uuid().to_string(),
        doc_date: col(&row, "doc_date")?,
        due_date: col(&row, "due")?,
        term_days: terms,
    })
}

impl Db {
    pub(crate) async fn voucher_due(
        &self,
        _actor: &Actor,
        id: VoucherId,
    ) -> Result<VoucherDueView, AppError> {
        let mut r = self.read().await?;
        view(&mut r, id).await
    }

    pub(crate) async fn save_voucher_due(
        &self,
        actor: &Actor,
        id: VoucherId,
        input: &VoucherDueInput,
    ) -> Result<VoucherDueView, AppError> {
        let due = input.due_date.trim().to_owned();
        in_tx!(self, |tx| {
            let c = tx.c();
            let cur = view(c, id).await?;
            let key = id.as_uuid().as_bytes().to_vec();
            if due.is_empty() {
                sqlx::query("DELETE FROM voucher_due WHERE voucher_id = ?1")
                    .bind(&key)
                    .execute(&mut *c)
                    .await
                    .map_err(db)?;
            } else {
                let d = s2d(&due).map_err(|_| {
                    AppError::bad_request("invalid_input", "Hạn thanh toán không phải ngày hợp lệ.")
                })?;
                let doc = s2d(&cur.doc_date)?;
                if d < doc || d > doc.checked_add(Duration::days(3650)).unwrap_or(doc) {
                    return Err(AppError::bad_request(
                        "invalid_input",
                        "Hạn thanh toán phải từ ngày chứng từ đến tối đa 10 năm sau.",
                    ));
                }
                sqlx::query(
                    "INSERT INTO voucher_due (voucher_id, due_date) VALUES (?1, ?2) \
                     ON CONFLICT (voucher_id) DO UPDATE SET due_date = excluded.due_date",
                )
                .bind(&key)
                .bind(d2s(d))
                .execute(&mut *c)
                .await
                .map_err(db)?;
            }
            audit::append(
                c,
                &actor.username,
                "voucher_due_saved",
                &id.as_uuid().to_string(),
                if due.is_empty() {
                    "theo điều khoản của đối tượng"
                } else {
                    &due
                },
            )
            .await?;
            view(c, id).await
        })
    }
}
