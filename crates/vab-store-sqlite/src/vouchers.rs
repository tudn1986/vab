use crate::codec::*;
use crate::load;
use crate::posting::{context_for, load_entry, post_draft, void_pair};
use crate::{Db, audit, db, in_tx};
use rust_decimal::Decimal;
use sqlx::SqliteConnection;
use sqlx::sqlite::SqliteRow;
use time::Date;
use vab_app::input::{VoucherInput, VoucherLineInput};
use vab_app::{AppError, ErrorKind};
use vab_domain::ledger::EntryKind;
use vab_domain::numbering::{NumberPattern, NumberRule, ResetCycle, VoucherNo};
use vab_domain::permission::{Action, Actor, Function};
use vab_domain::posting::{PostingOptions, build_entry_with, build_reversal, check_period};
use vab_domain::tax::{TaxWarning, validate_voucher_tax};
use vab_domain::workflow::{
    WorkflowAction, allowed_actions, can_edit_draft, can_unpost, transition,
};
use vab_domain::*;

pub use vab_app::ports::{VoucherFilter, VoucherRow, VoucherStore, VoucherView};

mod numbering;
use numbering::*;
pub(crate) use numbering::{counter_next, rule_by_code, set_counter};
mod advance;
mod build;
pub(crate) use build::*;
mod relink;
#[allow(unused_imports)]
pub(crate) use relink::released_links;

fn need(actor: &Actor, f: Function, a: Action) -> Result<(), AppError> {
    if actor.has(f, a) {
        Ok(())
    } else {
        Err(AppError::forbidden())
    }
}

pub(crate) fn may_edit(v: &Voucher, actor: &Actor, action: Action) -> Result<(), AppError> {
    let as_draft = Voucher {
        status: VoucherStatus::Draft,
        ..v.clone()
    };
    can_edit_draft(&as_draft, actor, action)?;
    Ok(can_edit_draft(v, actor, action)?)
}

macro_rules! purpose_sql {
    ($p:literal) => {
        concat!(
            " AND (", $p, " IS NULL OR EXISTS (SELECT 1 FROM voucher_line pl JOIN account pd ON pd.id = pl.debit_account \
             JOIN account pc ON pc.id = pl.credit_account WHERE pl.voucher_id = v.id AND CASE ", $p, " \
             WHEN 'transfer' THEN substr(pd.code, 1, 3) IN ('111','112','113') AND substr(pc.code, 1, 3) IN ('111','112','113') \
             AND NOT EXISTS (SELECT 1 FROM voucher_line ql JOIN account qd ON qd.id = ql.debit_account \
             JOIN account qc ON qc.id = ql.credit_account WHERE ql.voucher_id = v.id \
             AND (substr(qd.code, 1, 3) NOT IN ('111','112','113') OR substr(qc.code, 1, 3) NOT IN ('111','112','113'))) \
             WHEN 'customer_receipt' THEN substr(pc.code, 1, 3) = '131' AND substr(pd.code, 1, 3) IN ('111','112','113') \
             WHEN 'supplier_payment' THEN substr(pd.code, 1, 3) = '331' AND substr(pc.code, 1, 3) IN ('111','112','113') \
             ELSE 0 END)) "
        )
    };
}

impl Db {
    pub async fn next_voucher_no(
        &self,
        actor: &Actor,
        voucher_type: &str,
        date: Date,
    ) -> Result<String, AppError> {
        let f = Function::for_voucher_type(&VoucherType::new(voucher_type)?);
        need(actor, f, Action::USE)?;
        let mut r = self.read_whole().await?;
        suggest_no(&mut r, voucher_type, date).await
    }

    pub async fn get_voucher(&self, actor: &Actor, id: VoucherId) -> Result<VoucherView, AppError> {
        let mut r = self.read().await?;
        let (v, rev, reason) = load_voucher(&mut r, id).await?;
        need(
            actor,
            Function::for_voucher_type(&v.voucher_type),
            Action::USE,
        )?;
        let warnings = crate::invoice_lines::saved_warnings(&mut r, id).await?;
        let mut out = view(v, rev, reason, actor, warnings);
        out.owner = crate::cancel::voucher_owner(&mut r, id).await?;
        out.cancel = crate::cancel::cancel_info(&mut r, id).await?;
        crate::reversal::fill_links(&mut r, &mut out).await?;
        out.pending_account = crate::pairs::soft::flag_of(&mut r, id).await?;
        if out.owner.is_some() {
            out.allowed_actions
                .retain(|a| *a == "renumber" || *a == WorkflowAction::Return.as_str());
        }
        Ok(out)
    }

    pub async fn list_vouchers(
        &self,
        actor: &Actor,
        f: &VoucherFilter,
    ) -> Result<Vec<VoucherRow>, AppError> {
        let mut r = self.read().await?;
        no_cancelled_filter(f)?;
        let allowed = allowed_types(&mut r, actor, f).await?;
        if allowed.is_empty() {
            return Ok(Vec::new());
        }
        let sql = concat!(
            "SELECT v.*, (SELECT COALESCE(SUM(amount),0) FROM voucher_line l WHERE l.voucher_id = v.id) AS total FROM voucher v \
             WHERE v.status <> 'cancelled' AND (?1 IS NULL OR (CASE WHEN ?1 = 'unposted' THEN v.status = 'draft' AND v.posting_revision > 0 \
             WHEN ?1 = 'new_draft' THEN v.status = 'draft' AND v.posting_revision = 0 ELSE v.status = ?1 END)) \
             AND instr(?2, ',' || v.voucher_type || ',') > 0 \
             AND (?3 IS NULL OR v.posting_date >= ?3) AND (?4 IS NULL OR v.posting_date <= ?4) \
             AND (?6 IS NULL OR v.voucher_no LIKE ?6 ESCAPE '\\' OR v.memo LIKE ?6 ESCAPE '\\') \
             ",
            purpose_sql!("?8"),
            " ORDER BY v.posting_date DESC, v.voucher_no DESC LIMIT ?5 OFFSET ?7"
        );
        let rows = sqlx::query(sql)
            .bind(f.status.clone())
            .bind(allowed)
            .bind(f.from.map(d2s))
            .bind(f.to.map(d2s))
            .bind(f.limit.unwrap_or(500).clamp(1, 5000))
            .bind(like_q(f))
            .bind(f.offset.unwrap_or(0).max(0))
            .bind(purpose_of(f)?)
            .fetch_all(&mut *r)
            .await
            .map_err(db)?;
        let mut out = Vec::new();
        for x in &rows {
            let vt: String = col(x, "voucher_type")?;
            let func = Function::for_voucher_type(&VoucherType::new(&vt)?);
            if !actor.has(func, Action::USE) {
                continue;
            }
            out.push(VoucherRow {
                id: get_voucher_id(x, "id")?.to_string(),
                voucher_type: vt,
                voucher_no: col(x, "voucher_no")?,
                voucher_date: col(x, "voucher_date")?,
                posting_date: col(x, "posting_date")?,
                memo: col(x, "memo")?,
                status: VoucherStatus::parse(&col::<String>(x, "status")?)?,
                total: col(x, "total")?,
                unposted: col::<String>(x, "status")? == "draft"
                    && col::<i64>(x, "posting_revision")? > 0,
            });
        }
        Ok(out)
    }

    pub async fn count_vouchers(&self, actor: &Actor, f: &VoucherFilter) -> Result<i64, AppError> {
        let mut r = self.read().await?;
        no_cancelled_filter(f)?;
        let allowed = allowed_types(&mut r, actor, f).await?;
        if allowed.is_empty() {
            return Ok(0);
        }
        let n: (i64,) = sqlx::query_as(concat!(
            "SELECT COUNT(*) FROM voucher v \
             WHERE v.status <> 'cancelled' AND (?1 IS NULL OR (CASE WHEN ?1 = 'unposted' THEN v.status = 'draft' AND v.posting_revision > 0 \
             WHEN ?1 = 'new_draft' THEN v.status = 'draft' AND v.posting_revision = 0 ELSE v.status = ?1 END)) AND instr(?2, ',' || v.voucher_type || ',') > 0 \
             AND (?3 IS NULL OR v.posting_date >= ?3) AND (?4 IS NULL OR v.posting_date <= ?4) \
             AND (?5 IS NULL OR v.voucher_no LIKE ?5 ESCAPE '\\' OR v.memo LIKE ?5 ESCAPE '\\') ",
            purpose_sql!("?6")
        ))
        .bind(f.status.clone())
        .bind(allowed)
        .bind(f.from.map(d2s))
        .bind(f.to.map(d2s))
        .bind(like_q(f))
        .bind(purpose_of(f)?)
        .fetch_one(&mut *r)
        .await
        .map_err(db)?;
        Ok(n.0)
    }

    pub async fn save_voucher(
        &self,
        actor: &Actor,
        id: Option<VoucherId>,
        input: &VoucherInput,
        request_id: Option<&str>,
    ) -> Result<VoucherView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            if let Some(vid) = id {
                let (old, _, _) = load_voucher(c, vid).await?;
                may_edit(&old, actor, Action::EDIT)?;
                if let Some(o) = crate::cancel::voucher_owner(c, vid).await? {
                    return Err(crate::cancel::owned_error(&o));
                }
                if input.version.is_none() {
                    return Err(AppError::new(
                        ErrorKind::VersionRequired,
                        "version_required",
                        "Thiếu phiên bản. Tải lại trang rồi thử lại.",
                    ));
                }
            }
            save_in_tx(c, actor, id, input, request_id).await
        })
    }

    pub async fn save_and_post(
        &self,
        actor: &Actor,
        input: &VoucherInput,
        request_id: Option<&str>,
    ) -> Result<VoucherView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let saved = save_in_tx(c, actor, None, input, request_id).await?;
            if saved.voucher.status == VoucherStatus::Posted {
                return Ok(saved);
            }
            let mut posted = act_in_tx(
                c,
                actor,
                saved.voucher.id,
                WorkflowAction::SelfPost,
                "",
                None,
            )
            .await?;
            let fx = saved
                .warnings
                .into_iter()
                .filter(|w| w.code.starts_with("fx_"));
            posted.warnings.extend(fx);
            Ok::<VoucherView, AppError>(posted)
        })
    }

    pub async fn vouchers_import(
        &self,
        actor: &Actor,
        inputs: &[VoucherInput],
    ) -> Result<Vec<String>, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            crate::pairs::soft::never_confirm(c).await?;
            let mut numbers = Vec::new();
            for v in inputs {
                let label = v.voucher_no.clone().unwrap_or_default();
                let prefix = |mut e: AppError| {
                    e.message_vi = format!("Chứng từ {} {label}: {}", v.voucher_type, e.message_vi);
                    e
                };
                let saved = save_in_tx(c, actor, None, v, None).await.map_err(prefix)?;
                let posted = if saved.voucher.status == VoucherStatus::Posted {
                    saved
                } else {
                    act_in_tx(
                        c,
                        actor,
                        saved.voucher.id,
                        WorkflowAction::SelfPost,
                        "",
                        None,
                    )
                    .await
                    .map_err(prefix)?
                };
                numbers.push(posted.voucher.voucher_no.as_str().to_owned());
            }
            Ok::<Vec<String>, AppError>(numbers)
        })
    }

    pub async fn delete_voucher(&self, actor: &Actor, id: VoucherId) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let (v, _, _) = load_voucher(c, id).await?;
            may_edit(&v, actor, Action::DELETE)?;
            let history: i64 =
                sqlx::query_scalar("SELECT COUNT(*) FROM ledger_entry WHERE voucher_id = ?1")
                    .bind(id.blob())
                    .fetch_one(&mut *c)
                    .await
                    .map_err(db)?;
            if history > 0 {
                return Err(AppError::conflict(
                    "voucher_has_history",
                    "Chứng từ đã từng ghi sổ nên không xóa được: sổ cái giữ lịch sử ghi và bỏ ghi. \
                     Hãy dùng Hủy (chứng từ ra khỏi danh sách, nội dung còn trong nhật ký), hoặc sửa rồi ghi sổ lại.",
                ));
            }
            let snapshot = crate::cancel::snapshot_text(c, &v).await?;
            sqlx::query("DELETE FROM voucher WHERE id = ?1")
                .bind(id.blob())
                .execute(&mut *c)
                .await
                .map_err(db)?;
            crate::cancel::log_with_snapshot(
                c,
                &actor.username,
                "voucher_deleted",
                "delete",
                &v,
                v.voucher_no.as_str(),
                "",
                &snapshot,
            )
            .await?;
            Ok::<(), AppError>(())
        })
    }

    pub async fn voucher_action(
        &self,
        actor: &Actor,
        id: VoucherId,
        action: WorkflowAction,
        reason: &str,
        date: Option<Date>,
    ) -> Result<VoucherView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            if action != WorkflowAction::Return
                && let Some(o) = crate::cancel::voucher_owner(c, id).await?
            {
                return Err(crate::cancel::owned_error(&o));
            }
            act_in_tx(c, actor, id, action, reason, date).await
        })
    }

    pub async fn renumber_voucher(
        &self,
        actor: &Actor,
        id: VoucherId,
        input: &vab_app::input::RenumberInput,
    ) -> Result<VoucherView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            renumber_in_tx(c, actor, id, input).await
        })
    }
}

pub(crate) async fn renumber_in_tx(
    c: &mut SqliteConnection,
    actor: &Actor,
    id: VoucherId,
    input: &vab_app::input::RenumberInput,
) -> Result<VoucherView, AppError> {
    let (old, reversed, rate_reason) = load_voucher(c, id).await?;
    if input.version.is_some_and(|x| x != old.version) {
        return Err(AppError::conflict(
            "version_conflict",
            "Chứng từ đã được người khác sửa. Hãy tải lại.",
        ));
    }
    let no = VoucherNo::new(&input.voucher_no)?;
    if no == old.voucher_no {
        return Err(AppError::bad_request(
            "invalid_input",
            "Số mới giống số hiện tại.",
        ));
    }
    let reason = input.reason.trim();
    match old.status {
        VoucherStatus::Cancelled => {
            return Err(AppError::conflict(
                "voucher_cancelled",
                "Chứng từ đã hủy, không đổi số.",
            ));
        }
        VoucherStatus::Draft => can_edit_draft(&old, actor, Action::EDIT)?,
        _ => {
            if reversed.is_some() {
                return Err(AppError::conflict(
                    "already_reversed",
                    "Chứng từ đã đảo, không đổi số: bút toán đảo đã mang số cũ.",
                ));
            }
            can_unpost(actor, &old)?;
            if reason.is_empty() {
                return Err(AppError::bad_request(
                    "reason_required",
                    "Phải nhập lý do đổi số chứng từ.",
                ));
            }
        }
    }
    if old.status == VoucherStatus::Posted {
        let ctx = context_for(c, old.posting_date, None).await?;
        check_period(&ctx, old.posting_date)?;
    }
    if number_taken(c, old.voucher_type.as_str(), no.as_str(), Some(id)).await? {
        let suggestion = suggest_no(c, old.voucher_type.as_str(), old.voucher_date).await?;
        return Err(AppError::conflict(
            "voucher_no_taken",
            format!("Số chứng từ {no} đã được dùng. Gợi ý: {suggestion}."),
        )
        .with_details(serde_json::json!({ "suggestion": suggestion })));
    }
    let rows = sqlx::query(
        "UPDATE voucher SET voucher_no = ?2, version = version + 1 WHERE id = ?1 AND version = ?3",
    )
    .bind(id.blob())
    .bind(no.as_str())
    .bind(old.version)
    .execute(&mut *c)
    .await
    .map_err(db)?;
    if rows.rows_affected() != 1 {
        return Err(AppError::conflict(
            "version_conflict",
            "Chứng từ đã được người khác sửa. Hãy tải lại.",
        ));
    }
    let detail = if reason.is_empty() {
        format!("{} → {no}", old.voucher_no)
    } else {
        format!("{} → {no}; {reason}", old.voucher_no)
    };
    audit::append(
        c,
        &actor.username,
        "voucher_no_changed",
        no.as_str(),
        &detail,
    )
    .await?;
    let (v, rev, _) = load_voucher(c, id).await?;
    Ok(view(v, rev, rate_reason, actor, Vec::new()))
}

pub(crate) async fn save_in_tx(
    c: &mut SqliteConnection,
    actor: &Actor,
    id: Option<VoucherId>,
    input: &VoucherInput,
    request_id: Option<&str>,
) -> Result<VoucherView, AppError> {
    let vt = VoucherType::new(&input.voucher_type)?;
    let func = Function::for_voucher_type(&vt);
    match id {
        None => {
            need(actor, func, Action::CREATE)?;
            let key = match request_id {
                Some(rid) => match own_request(c, actor, rid).await? {
                    Err(done) => {
                        let (v, rev, reason) = load_voucher(c, done).await?;
                        return Ok(view(v, rev, reason, actor, Vec::new()));
                    }
                    Ok(key) => Some(key),
                },
                None => None,
            };
            let vid = VoucherId::new();
            let (mut v, warnings) = build_voucher(c, input, vid, actor.user_id, None).await?;
            v.request_id = key;
            insert_voucher(c, &v, &input.rate_reason).await?;
            crate::pairs::soft::mark(c, actor, &v).await?;
            crate::invoice_lines::mark_expired(c, actor, &v, &warnings).await?;
            if let Some(item) = &input.cash_item {
                crate::cash_item::pick_in_tx(c, actor, vid, item).await?;
            }
            audit::append(
                c,
                &actor.username,
                "voucher_created",
                v.voucher_no.as_str(),
                &v.voucher_type.to_string(),
            )
            .await?;
            saved_view(c, v, input, actor, warnings).await
        }
        Some(vid) => {
            let (old, _, _) = load_voucher(c, vid).await?;
            can_edit_draft(&old, actor, Action::EDIT)?;
            if input.version.is_some_and(|x| x != old.version) {
                return Err(AppError::conflict(
                    "version_conflict",
                    "Chứng từ đã được người khác sửa. Hãy tải lại.",
                ));
            }
            if input.voucher_type != old.voucher_type.as_str() {
                return Err(AppError::bad_request(
                    "invalid_input",
                    "Không đổi được loại chứng từ.",
                ));
            }
            let (v, warnings) = build_voucher(c, input, vid, actor.user_id, Some(&old)).await?;
            let rows = sqlx::query(
                "UPDATE voucher SET voucher_no=?2, currency=?3, exchange_rate=?4, rate_reason=?5, voucher_date=?6, posting_date=?7, \
                 memo=?8, object_id=?9, version=?10, cash_functional=?12 WHERE id=?1 AND version=?11",
            )
            .bind(vid.blob())
            .bind(v.voucher_no.as_str())
            .bind(v.currency.map(|x| x.to_string()))
            .bind(v.exchange_rate.map(|x| x.to_string()))
            .bind(&input.rate_reason)
            .bind(d2s(v.voucher_date))
            .bind(d2s(v.posting_date))
            .bind(&v.memo)
            .bind(v.object_id.map(|x| x.blob()))
            .bind(v.version)
            .bind(old.version)
            .bind(i64::from(v.cash_functional))
            .execute(&mut *c)
            .await
            .map_err(db)?;
            if rows.rows_affected() != 1 {
                return Err(AppError::conflict(
                    "version_conflict",
                    "Chứng từ đã được người khác sửa. Hãy tải lại.",
                ));
            }
            sqlx::query("DELETE FROM voucher_line WHERE voucher_id = ?1")
                .bind(vid.blob())
                .execute(&mut *c)
                .await
                .map_err(db)?;
            insert_lines(c, &v).await?;
            crate::pairs::soft::mark(c, actor, &v).await?;
            crate::invoice_lines::mark_expired(c, actor, &v, &warnings).await?;
            if let Some(item) = &input.cash_item {
                crate::cash_item::pick_in_tx(c, actor, vid, item).await?;
            }
            if old.voucher_no != v.voucher_no {
                audit::append(
                    c,
                    &actor.username,
                    "voucher_no_changed",
                    v.voucher_no.as_str(),
                    old.voucher_no.as_str(),
                )
                .await?;
            }
            audit::append(
                c,
                &actor.username,
                "voucher_updated",
                v.voucher_no.as_str(),
                "",
            )
            .await?;
            let mut v = v;
            v.request_id = old.request_id.clone();
            saved_view(c, v, input, actor, warnings).await
        }
    }
}

async fn saved_view(
    c: &mut SqliteConnection,
    v: Voucher,
    input: &VoucherInput,
    actor: &Actor,
    warnings: Vec<TaxWarning>,
) -> Result<VoucherView, AppError> {
    let pending = crate::pairs::soft::flag_of(c, v.id).await?;
    let mut out = view(v, None, input.rate_reason.clone(), actor, warnings);
    out.pending_account = pending;
    Ok(out)
}

async fn own_request(
    c: &mut SqliteConnection,
    actor: &Actor,
    rid: &str,
) -> Result<Result<String, VoucherId>, AppError> {
    let mine = format!("{}:{rid}", actor.user_id);
    let found: Vec<(Vec<u8>, Vec<u8>)> =
        sqlx::query_as("SELECT id, created_by FROM voucher WHERE request_id IN (?1, ?2)")
            .bind(rid)
            .bind(&mine)
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
    let me = actor.user_id.blob();
    if let Some((id, _)) = found.iter().find(|x| x.1 == me) {
        return Ok(Err(VoucherId::from_uuid(uuid_of(id)?)));
    }
    Ok(Ok(if found.is_empty() {
        rid.to_owned()
    } else {
        mine
    }))
}

async fn set_status(
    c: &mut SqliteConnection,
    v: &Voucher,
    status: VoucherStatus,
) -> Result<(), AppError> {
    sqlx::query("UPDATE voucher SET status = ?2, version = version + 1 WHERE id = ?1")
        .bind(v.id.blob())
        .bind(status.as_str())
        .execute(&mut *c)
        .await
        .map_err(db)?;
    Ok(())
}

pub(crate) async fn act_in_tx(
    c: &mut SqliteConnection,
    actor: &Actor,
    id: VoucherId,
    action: WorkflowAction,
    reason: &str,
    date: Option<Date>,
) -> Result<VoucherView, AppError> {
    let (v, reversed, rate_reason) = load_voucher(c, id).await?;
    let new_status = transition(&v, action, actor)?;
    let label = v.voucher_no.to_string();
    match action {
        WorkflowAction::Submit | WorkflowAction::Return => {
            set_status(c, &v, new_status).await?;
        }
        WorkflowAction::Approve => {
            sqlx::query("UPDATE voucher SET status = 'approved', approved_by = ?2, version = version + 1 WHERE id = ?1")
                .bind(id.blob())
                .bind(actor.user_id.blob())
                .execute(&mut *c)
                .await
                .map_err(db)?;
        }
        WorkflowAction::Post | WorkflowAction::SelfPost => {
            let mut ctx = context_for(c, v.posting_date, Some(v.voucher_type.as_str())).await?;
            type_accounts(c, &mut ctx, &v).await?;
            let (allow_missing_original, _) =
                crate::policy::mode_of(c, vab_app::policy::FX_ORIGINAL_MISSING).await?;
            let opts = PostingOptions {
                allow_missing_object_role: crate::pairs::previewing(),
                allow_missing_original,
            };
            advance::check(&v, &ctx)?;
            let (draft, gaps) = build_entry_with(
                &v,
                &ctx,
                EntryKind::Normal,
                "voucher",
                &v.source_key(),
                opts,
            )?;
            for g in gaps {
                let who = match (&g.object, g.role) {
                    (Some(o), Some(r)) => format!("đối tượng {o} chưa có vai trò {r}"),
                    (None, Some(r)) => format!("chưa chọn đối tượng ({r})"),
                    _ => "chưa chọn đối tượng".to_owned(),
                };
                crate::pairs::soft::blocked_object(
                    g.line,
                    &format!("TK {} theo dõi theo đối tượng, {who}.", g.account),
                );
            }
            let posted = post_draft(c, &draft, actor.user_id, "").await?;
            sqlx::query(
                "UPDATE voucher SET status = 'posted', posted_by = ?2, posted_at = ?3, entry_id = ?4, \
                 approved_by = COALESCE(approved_by, ?2), version = version + 1 WHERE id = ?1",
            )
            .bind(id.blob())
            .bind(actor.user_id.blob())
            .bind(t2s(now()))
            .bind(posted.id.blob())
            .execute(&mut *c)
            .await
            .map_err(db)?;
            crate::pairs::touch_voucher(c, actor, id).await?;
            relink::restore(c, actor, &v, posted.id).await?;
        }
        WorkflowAction::Unpost => {
            crate::account_move::check_split_undo(c, &v).await?;
            unpost_body(c, actor, &v, reversed, reason).await?;
        }
        WorkflowAction::Cancel => {
            crate::account_move::check_split_undo(c, &v).await?;
            crate::cancel::cancel_core(c, actor, &v, reversed, reason, date).await?;
        }
    }
    if !matches!(action, WorkflowAction::Unpost | WorkflowAction::Cancel) {
        audit::append(
            c,
            &actor.username,
            &format!("voucher_{}", action.as_str()),
            &label,
            "",
        )
        .await?;
    }
    let (v2, rev2, _) = load_voucher(c, id).await?;
    let _ = (new_status, rate_reason);
    let warnings = crate::invoice_lines::saved_warnings(c, id).await?;
    let mut out = view(v2, rev2, String::new(), actor, warnings);
    out.cancel = crate::cancel::cancel_info(c, id).await?;
    out.pending_account = crate::pairs::soft::flag_of(c, id).await?;
    crate::reversal::fill_links(c, &mut out).await?;
    Ok(out)
}

pub(crate) async fn unpost_body(
    c: &mut SqliteConnection,
    actor: &Actor,
    v: &Voucher,
    reversed: Option<LedgerEntryId>,
    reason: &str,
) -> Result<(), AppError> {
    let id = v.id;
    let label = v.voucher_no.to_string();
    if reason.trim().is_empty() {
        return Err(AppError::bad_request(
            "reason_required",
            "Phải nhập lý do bỏ ghi.",
        ));
    }
    if reversed.is_some() {
        return Err(AppError::conflict(
            "already_reversed",
            "Chứng từ đã bị đảo, không thể bỏ ghi.",
        ));
    }
    crate::advance::guard_settled(c, id, &label).await?;
    let entry_id = v
        .entry_id
        .ok_or_else(|| AppError::internal("chứng từ đã ghi sổ nhưng không có bút toán"))?;
    let orig = load_entry(c, entry_id).await?;
    let ctx = context_for(c, orig.draft.posting_date, None).await?;
    check_period(&ctx, orig.draft.posting_date)?;
    crate::cancel::guards::check(c, &orig, &label).await?;
    let rev = build_reversal(
        &orig,
        Some(v.id),
        Some(label.clone()),
        orig.draft.period_id,
        orig.draft.posting_date,
        "unpost",
        &format!("{}:{}", v.id, v.posting_revision),
    );
    let posted = post_draft(c, &rev, actor.user_id, reason).await?;
    void_pair(c, orig.id, posted.id).await?;
    let gone = crate::cancel::release_links(c, &orig).await?;
    sqlx::query(
        "UPDATE voucher SET status = 'draft', entry_id = NULL, posted_by = NULL, posted_at = NULL, \
         posting_revision = posting_revision + 1, version = version + 1 WHERE id = ?1",
    )
    .bind(id.blob())
    .execute(&mut *c)
    .await
    .map_err(db)?;
    let detail = match crate::cancel::released_text(gone) {
        Some(t) => format!("{reason}; đã gỡ {t}"),
        None => reason.to_owned(),
    };
    audit::append(c, &actor.username, "voucher_unposted", &label, &detail).await?;
    Ok(())
}

pub(crate) async fn unpost_for_edit_in_tx(
    c: &mut SqliteConnection,
    actor: &Actor,
    id: VoucherId,
    f: Function,
    reason: &str,
) -> Result<(), AppError> {
    let (v, reversed, _) = load_voucher(c, id).await?;
    if v.status != VoucherStatus::Posted {
        return Err(AppError::conflict(
            "invalid_transition",
            format!("Không thể sửa chứng từ ở trạng thái {}.", v.status.as_str()),
        ));
    }
    let own = v.created_by == actor.user_id || v.posted_by == Some(actor.user_id);
    if !actor.has(f, Action::EDIT) && can_unpost(actor, &v).is_err() {
        return Err(AppError::forbidden());
    }
    if !own && !actor.may_touch_others(f) && can_unpost(actor, &v).is_err() {
        return Err(vab_domain::workflow::WorkflowError::NotOwnVoucher.into());
    }
    relink::keep(c, &v).await?;
    unpost_body(c, actor, &v, reversed, reason).await
}

async fn duplicate_invoices(
    c: &mut SqliteConnection,
    v: &Voucher,
) -> Result<Vec<TaxWarning>, AppError> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for l in &v.lines {
        let Some(t) = &l.tax else { continue };
        let Some(inv) = &t.invoice else { continue };
        if inv.direction != vab_domain::tax::TaxDirection::Input
            || !seen.insert((
                inv.party_tax_code.clone(),
                inv.form_no.clone(),
                inv.series.clone(),
                inv.number.clone(),
            ))
        {
            continue;
        }
        let key = (
            inv.party_tax_code.as_str(),
            inv.form_no.as_str(),
            inv.series.as_str(),
            inv.number.as_str(),
        );
        let other = crate::einvoice_inbox::invoice_booked(c, key, Some(v.id), true).await?;
        if let Some(no) = other {
            out.push(TaxWarning {
                code: "invoice_duplicate",
                message: format!(
                    "Hóa đơn đầu vào {} {} số {} của MST {} đã có trên chứng từ {no}.",
                    inv.form_no, inv.series, inv.number, inv.party_tax_code
                ),
            });
        }
    }
    Ok(out)
}

impl VoucherStore for Db {
    async fn next_voucher_no(
        &self,
        actor: &Actor,
        voucher_type: &str,
        date: Date,
    ) -> Result<String, AppError> {
        Db::next_voucher_no(self, actor, voucher_type, date).await
    }

    async fn get_voucher(&self, actor: &Actor, id: VoucherId) -> Result<VoucherView, AppError> {
        Db::get_voucher(self, actor, id).await
    }

    async fn list_vouchers(
        &self,
        actor: &Actor,
        filter: &VoucherFilter,
    ) -> Result<Vec<VoucherRow>, AppError> {
        Db::list_vouchers(self, actor, filter).await
    }

    async fn save_voucher(
        &self,
        actor: &Actor,
        id: Option<VoucherId>,
        input: &VoucherInput,
        request_id: Option<&str>,
    ) -> Result<VoucherView, AppError> {
        Db::save_voucher(self, actor, id, input, request_id).await
    }

    async fn save_and_post(
        &self,
        actor: &Actor,
        input: &VoucherInput,
        request_id: Option<&str>,
    ) -> Result<VoucherView, AppError> {
        Db::save_and_post(self, actor, input, request_id).await
    }

    async fn delete_voucher(&self, actor: &Actor, id: VoucherId) -> Result<(), AppError> {
        Db::delete_voucher(self, actor, id).await
    }

    async fn voucher_action(
        &self,
        actor: &Actor,
        id: VoucherId,
        action: WorkflowAction,
        reason: &str,
        date: Option<Date>,
    ) -> Result<VoucherView, AppError> {
        Db::voucher_action(self, actor, id, action, reason, date).await
    }
}

async fn allowed_types(
    c: &mut SqliteConnection,
    actor: &Actor,
    f: &VoucherFilter,
) -> Result<String, AppError> {
    let all: Vec<String> = sqlx::query_scalar("SELECT DISTINCT voucher_type FROM voucher")
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
    let keep: Vec<String> = all
        .into_iter()
        .filter(|vt| f.voucher_type.as_deref().is_none_or(|t| t == vt))
        .filter(|vt| f.types.as_ref().is_none_or(|ts| ts.iter().any(|t| t == vt)))
        .filter(|vt| {
            VoucherType::new(vt)
                .map(|t| actor.has(Function::for_voucher_type(&t), Action::USE))
                .unwrap_or(false)
        })
        .collect();
    Ok(if keep.is_empty() {
        String::new()
    } else {
        format!(",{},", keep.join(","))
    })
}

fn purpose_of(f: &VoucherFilter) -> Result<Option<&str>, AppError> {
    match f.purpose.as_deref().filter(|p| !p.is_empty()) {
        None => Ok(None),
        Some(p) if vab_app::ports::PURPOSES.contains(&p) => Ok(Some(p)),
        Some(_) => Err(AppError::bad_request(
            "invalid_input",
            "Loại nghiệp vụ không có trong danh sách.",
        )),
    }
}

fn no_cancelled_filter(f: &VoucherFilter) -> Result<(), AppError> {
    if f.status.as_deref() == Some("cancelled") {
        return Err(AppError::bad_request(
            "invalid_input",
            "Chứng từ đã hủy không còn trong danh sách: xem ở Hệ thống › Nhật ký › Chứng từ đã hủy.",
        ));
    }
    Ok(())
}

fn like_q(f: &VoucherFilter) -> Option<String> {
    let s = f.q.as_deref().map(str::trim).filter(|s| !s.is_empty())?;
    let mut e = String::with_capacity(s.len() + 2);
    e.push('%');
    for ch in s.chars() {
        if matches!(ch, '%' | '_' | '\\') {
            e.push('\\');
        }
        e.push(ch);
    }
    e.push('%');
    Some(e)
}
