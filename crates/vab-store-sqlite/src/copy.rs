use crate::codec::*;
use crate::vouchers::load_voucher;
use crate::{Db, audit, db, in_tx};
use sqlx::SqliteConnection;
use vab_app::AppError;
use vab_app::cancel::{HistoryRow, TradeCopy, VoucherCopy};
use vab_app::input::{VoucherInput, VoucherLineInput};
use vab_domain::permission::{Action, Actor, Function};
use vab_domain::*;

fn may_copy(actor: &Actor, f: Function) -> Result<(), AppError> {
    if actor.has(f, Action::USE) && actor.has(f, Action::CREATE) {
        Ok(())
    } else {
        Err(AppError::forbidden())
    }
}

async fn shown_no(c: &mut SqliteConnection, id: VoucherId) -> Result<Option<String>, AppError> {
    sqlx::query_scalar("SELECT COALESCE(cancelled_no, voucher_no) FROM voucher WHERE id = ?1")
        .bind(id.blob())
        .fetch_optional(&mut *c)
        .await
        .map_err(db)
}

async fn inactive_account(
    c: &mut SqliteConnection,
    id: AccountId,
) -> Result<Option<String>, AppError> {
    sqlx::query_scalar("SELECT code FROM account WHERE id = ?1 AND active = 0")
        .bind(id.blob())
        .fetch_optional(&mut *c)
        .await
        .map_err(db)
}

async fn inactive_object(
    c: &mut SqliteConnection,
    id: ObjectId,
) -> Result<Option<String>, AppError> {
    sqlx::query_scalar("SELECT code FROM accounting_object WHERE id = ?1 AND active = 0")
        .bind(id.blob())
        .fetch_optional(&mut *c)
        .await
        .map_err(db)
}

impl Db {
    pub async fn voucher_copy(
        &self,
        actor: &Actor,
        id: VoucherId,
    ) -> Result<VoucherCopy, AppError> {
        let mut r = self.read().await?;
        let c = &mut *r;
        let (v, _, _) = load_voucher(c, id).await?;
        may_copy(actor, Function::for_voucher_type(&v.voucher_type))?;
        let no = shown_no(c, id)
            .await?
            .unwrap_or_else(|| v.voucher_no.to_string());
        if let Some(o) = crate::cancel::voucher_owner(c, id).await? {
            let e = if o.run {
                AppError::conflict(
                    "copy_run_voucher",
                    format!(
                        "Chứng từ {no} do {} tạo nên không sao chép được: chép sẽ ghi trùng. Hãy chạy lại ở màn hình {}.",
                        o.label, o.screen
                    ),
                )
            } else {
                AppError::conflict(
                    "copy_not_available",
                    format!(
                        "Chứng từ {no} thuộc {}: sao chép ở màn hình {}.",
                        o.label, o.screen
                    ),
                )
            };
            return Err(e.with_details(serde_json::json!({ "owner": o })));
        }
        let today = vab_domain::dates::business_today();
        let mut notes = Vec::new();
        let mut gone: Vec<String> = Vec::new();
        if let Some(o) = v.object_id
            && let Some(code) = inactive_object(c, o).await?
        {
            gone.push(format!("đối tượng {code}"));
        }
        let mut lines = Vec::with_capacity(v.lines.len());
        let mut invoice = false;
        for l in &v.lines {
            for a in [l.debit_account, l.credit_account] {
                if let Some(code) = inactive_account(c, a).await? {
                    gone.push(format!("tài khoản {code}"));
                }
            }
            for o in [l.debit_object, l.credit_object].into_iter().flatten() {
                if let Some(code) = inactive_object(c, o).await? {
                    gone.push(format!("đối tượng {code}"));
                }
            }
            let tax = l.tax.clone().map(|mut t| {
                if let Some(i) = t.invoice.as_mut() {
                    invoice = true;
                    i.form_no.clear();
                    i.series.clear();
                    i.number.clear();
                    i.date = today;
                }
                t
            });
            let foreign = l.amount.foreign.as_ref();
            lines.push(VoucherLineInput {
                debit_account: Some(l.debit_account),
                credit_account: Some(l.credit_account),
                amount: foreign.is_none().then_some(l.amount.amount.get()),
                original: foreign.map(|f| f.original.get()),
                debit_object: l.debit_object,
                credit_object: l.credit_object,
                memo: l.memo.clone(),
                tax,
                dims: l.dims,
                ..VoucherLineInput::default()
            });
        }
        if invoice {
            notes.push(
                "Chưa có số hóa đơn: nhập mẫu số, ký hiệu, số, ngày hóa đơn trước khi cất."
                    .to_owned(),
            );
        }
        gone.sort();
        gone.dedup();
        if !gone.is_empty() {
            notes.push(format!(
                "Đã ngừng theo dõi: {}. Đổi trước khi cất.",
                gone.join(", ")
            ));
        }
        let cash_item: Option<String> = sqlx::query_scalar(
            "SELECT ci.code FROM voucher_cash_item vci JOIN cash_item ci ON ci.id = vci.item_id WHERE vci.voucher_id = ?1",
        )
        .bind(id.blob())
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?;
        Ok(VoucherCopy {
            input: VoucherInput {
                memo: v.memo.clone(),
                object_id: v.object_id,
                currency: v.currency.map(|x| x.to_string()),
                ..VoucherInput::new(v.voucher_type.to_string(), today, today, lines)
            },
            copied_from: id.to_string(),
            copied_from_no: no,
            cash_item,
            notes,
        })
    }

    pub async fn trade_copy(&self, actor: &Actor, id: VoucherId) -> Result<TradeCopy, AppError> {
        let mut r = self.read().await?;
        let c = &mut *r;
        let kind: String = sqlx::query_scalar("SELECT kind FROM trade_doc WHERE voucher_id = ?1")
            .bind(id.blob())
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?
            .ok_or_else(|| AppError::not_found("chứng từ mua bán"))?;
        may_copy(
            actor,
            if kind == "sale" {
                Function::Sale
            } else {
                Function::Purchase
            },
        )?;
        let no = shown_no(c, id).await?.unwrap_or_default();
        let mut t = crate::purchase::load_trade_input(c, id)
            .await?
            .ok_or_else(|| {
                AppError::conflict(
                    "copy_not_available",
                    format!(
                        "Chứng từ {no} lập trước khi VAB lưu nội dung nhập nên không sao chép được."
                    ),
                )
            })?;
        let today = vab_domain::dates::business_today();
        let mut notes = Vec::new();
        t.voucher_no = None;
        t.date = today;
        if let Some(i) = t.invoice.as_mut() {
            i.form_no.clear();
            i.series.clear();
            i.number.clear();
            i.date = today;
            notes.push(
                "Chưa có số hóa đơn: nhập số hóa đơn hoặc tắt mục hóa đơn trước khi cất."
                    .to_owned(),
            );
        }
        if t.customs.take().is_some() {
            notes.push("Tờ khai hải quan không chép: nhập tờ khai mới.".to_owned());
        }
        if !t.costs.is_empty() {
            t.costs.clear();
            notes.push("Chi phí mua hàng phân bổ không chép.".to_owned());
        }
        vab_app::suggest::strip_marks(&mut t);
        t.attachments.clear();
        t.reference.clear();
        t.exchange_rate = None;
        t.rate_reason.clear();
        t.customs_rate = None;
        Ok(TradeCopy {
            kind,
            input: t,
            copied_from: id.to_string(),
            copied_from_no: no,
            notes,
        })
    }

    pub async fn mark_copied(
        &self,
        actor: &Actor,
        new_id: VoucherId,
        src: VoucherId,
    ) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let Some(src_no) = shown_no(c, src).await? else {
                return Ok::<(), AppError>(());
            };
            let no: String = sqlx::query_scalar("SELECT voucher_no FROM voucher WHERE id = ?1")
                .bind(new_id.blob())
                .fetch_one(&mut *c)
                .await
                .map_err(db)?;
            let n = sqlx::query("UPDATE voucher SET copied_from = ?2 WHERE id = ?1 AND copied_from IS NULL AND id <> ?2")
                .bind(new_id.blob())
                .bind(src.blob())
                .execute(&mut *c)
                .await
                .map_err(db)?
                .rows_affected();
            if n == 1 {
                audit::append(
                    c,
                    &actor.username,
                    "voucher_copied",
                    &no,
                    &format!("Sao chép từ {src_no}"),
                )
                .await?;
            }
            Ok::<(), AppError>(())
        })
    }

    pub async fn voucher_history(
        &self,
        actor: &Actor,
        id: VoucherId,
    ) -> Result<Vec<HistoryRow>, AppError> {
        let mut r = self.read().await?;
        let c = &mut *r;
        let (v, _, _) = load_voucher(c, id).await?;
        if !actor.has(Function::for_voucher_type(&v.voucher_type), Action::USE) {
            return Err(AppError::forbidden());
        }
        let cancelled_no: Option<String> =
            sqlx::query_scalar("SELECT cancelled_no FROM voucher WHERE id = ?1")
                .bind(id.blob())
                .fetch_one(&mut *c)
                .await
                .map_err(db)?;
        let mut nos: Vec<String> = vec![v.voucher_no.to_string()];
        nos.extend(cancelled_no);
        let from = t2s(v.created_at);
        for _ in 0..5 {
            let mut added = false;
            for n in nos.clone() {
                let ds: Vec<String> = sqlx::query_scalar(
                    "SELECT detail FROM audit_event WHERE kind = 'voucher_no_changed' AND subject = ?1 AND at >= ?2",
                )
                .bind(&n)
                .bind(&from)
                .fetch_all(&mut *c)
                .await
                .map_err(db)?;
                for d in ds {
                    if let Some((old, _)) = d.split_once(" → ")
                        && !nos.iter().any(|x| x == old)
                    {
                        nos.push(old.to_owned());
                        added = true;
                    }
                }
            }
            if !added {
                break;
            }
        }
        let list = serde_json::to_string(&nos).map_err(AppError::internal)?;
        type Row = (i64, String, String, String, String, String, Option<String>);
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT e.seq, e.at, e.actor, e.kind, e.subject, e.detail, s.content FROM audit_event e \
             LEFT JOIN voucher_snapshot s ON s.seq = e.seq \
             WHERE e.subject IN (SELECT value FROM json_each(?1)) AND e.at >= ?2 \
             AND (s.voucher_id IS NULL OR s.voucher_id = ?3) ORDER BY e.seq LIMIT 2000",
        )
        .bind(&list)
        .bind(&from)
        .bind(id.blob())
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        let cancelled = v.status == VoucherStatus::Cancelled;
        let mut out = Vec::new();
        for (seq, at, who, kind, subject, detail, snapshot) in rows {
            let end =
                cancelled && matches!(kind.as_str(), "voucher_cancelled" | "voucher_converted");
            out.push(HistoryRow {
                seq,
                at,
                actor: who,
                kind,
                subject,
                detail,
                snapshot,
            });
            if end {
                break;
            }
        }
        Ok(out)
    }
}

impl Db {
    pub async fn vouchers_copy_many(
        &self,
        actor: &Actor,
        ids: &[VoucherId],
        date: time::Date,
    ) -> Result<vab_app::cancel::BulkCopyOut, AppError> {
        use vab_app::cancel::{BulkCopied, BulkCopyOut, BulkSkipped};
        if ids.is_empty() || ids.len() > 200 {
            return Err(AppError::bad_request(
                "invalid_input",
                "Chọn từ 1 đến 200 chứng từ để sao chép.",
            ));
        }
        let mut out = BulkCopyOut {
            created: Vec::new(),
            skipped: Vec::new(),
        };
        let mut seen = std::collections::HashSet::new();
        for id in ids {
            if !seen.insert(*id) {
                continue;
            }
            let no = {
                let mut r = self.read().await?;
                shown_no(&mut r, *id)
                    .await?
                    .unwrap_or_else(|| id.to_string())
            };
            let cp = match self.voucher_copy(actor, *id).await {
                Ok(cp) => cp,
                Err(e) => {
                    out.skipped.push(BulkSkipped {
                        voucher_no: no,
                        reason: e.message_vi,
                    });
                    continue;
                }
            };
            let cash_item = cp.cash_item.clone();
            let mut input = cp.input;
            input.voucher_date = date;
            input.posting_date = date;
            for l in &mut input.lines {
                if let Some(i) = l.tax.as_mut().and_then(|t| t.invoice.as_mut()) {
                    i.date = date;
                }
            }
            match self.save_voucher(actor, None, &input, None).await {
                Ok(v) => {
                    self.mark_copied(actor, v.voucher.id, *id).await?;
                    if let Some(item) = cash_item {
                        let _ = self
                            .set_voucher_cash_item(
                                actor,
                                v.voucher.id,
                                &vab_app::cash_item::CashItemPick { item },
                            )
                            .await;
                    }
                    out.created.push(BulkCopied {
                        from_no: no,
                        id: v.voucher.id.to_string(),
                        voucher_no: v.voucher.voucher_no.to_string(),
                    });
                }
                Err(e) => out.skipped.push(BulkSkipped {
                    voucher_no: no,
                    reason: e.message_vi,
                }),
            }
        }
        Ok(out)
    }
}
