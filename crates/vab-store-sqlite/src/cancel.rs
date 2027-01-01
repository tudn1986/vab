use crate::codec::*;
use crate::posting::{context_for, load_entry, post_draft, void_pair};
use crate::vouchers::load_voucher;
use crate::{Db, audit, db, in_tx};
use sha2::{Digest, Sha256};
use sqlx::{Row, SqliteConnection};
use time::Date;
use vab_app::AppError;
use vab_app::cancel::{
    CancelBlock, CancelCheck, CancelEffect, CancelInfo, CancelledFilter, CancelledRow,
    ConvertDelta, ConvertItem, ConvertReport, VoucherOwner,
};
use vab_domain::ledger::LedgerEntry;
use vab_domain::permission::{Action, Actor, Function};
use vab_domain::posting::{build_reversal, check_period};
use vab_domain::workflow::{WorkflowAction, transition};
use vab_domain::*;

pub(crate) mod guards;

const OWNERS: &[(&str, &str, &str, &str, bool)] = &[
    (
        "SELECT COUNT(*) FROM trade_doc WHERE voucher_id = ?1",
        "trade",
        "chứng từ mua bán",
        "Mua hàng, Bán hàng",
        false,
    ),
    (
        "SELECT COUNT(*) FROM trade_adjust_doc WHERE voucher_id = ?1",
        "trade_adjust",
        "chứng từ trả lại, giảm giá",
        "Mua hàng, Bán hàng › Trả lại, giảm giá",
        false,
    ),
    (
        "SELECT COUNT(*) FROM invoice_receipt WHERE voucher_id = ?1",
        "invoice_receipt",
        "nhận hóa đơn",
        "Mua hàng › Nhận hóa đơn",
        false,
    ),
    (
        "SELECT COUNT(*) FROM transit_arrival WHERE voucher_id = ?1",
        "transit",
        "hàng đi đường về",
        "Mua hàng › Hàng đi đường",
        false,
    ),
    (
        "SELECT COUNT(*) FROM purchase_cost WHERE voucher_id = ?1",
        "purchase_cost",
        "chi phí mua hàng",
        "Mua hàng › Chi phí mua hàng",
        false,
    ),
    (
        "SELECT COUNT(*) FROM assembly WHERE completion_voucher_id = ?1",
        "assembly",
        "lệnh lắp ráp, tháo dỡ",
        "Kho › Lắp ráp, tháo dỡ",
        false,
    ),
    (
        "SELECT (SELECT COUNT(*) FROM stage_run WHERE voucher_id = ?1) + (SELECT COUNT(*) FROM stage_run_step s JOIN stock_move m ON m.id = s.receipt_move_id WHERE m.voucher_id = ?1)",
        "stagecost",
        "lần tính giá thành nhiều công đoạn",
        "Giá thành › Nhiều công đoạn",
        true,
    ),
    (
        "SELECT COUNT(*) FROM prodcost_output o JOIN prodcost_run r ON r.id = o.run_id JOIN stock_move m ON m.id = o.receipt_move_id WHERE r.status = 'posted' AND m.voucher_id = ?1",
        "prodcost",
        "lần tính giá thành sản xuất",
        "Giá thành",
        true,
    ),
    (
        "SELECT COUNT(*) FROM jobcost_output o JOIN jobcost_run r ON r.id = o.run_id JOIN stock_move m ON m.id = o.receipt_move_id WHERE r.status = 'posted' AND m.voucher_id = ?1",
        "jobcost",
        "lần tính giá thành công trình, đơn hàng",
        "Giá thành",
        true,
    ),
    (
        "SELECT COUNT(*) FROM stock_move WHERE costed_voucher_id = ?1",
        "stock_costing",
        "lần tính giá vốn",
        "Kho › Tính giá xuất kho",
        true,
    ),
    (
        "SELECT COUNT(*) FROM stock_move WHERE voucher_id = ?1",
        "stock",
        "phiếu kho, kiểm kê kho",
        "Kho",
        false,
    ),
    (
        "SELECT COUNT(*) FROM stock_count_resolution WHERE voucher_id = ?1",
        "stock_count",
        "xử lý chênh lệch kiểm kê kho",
        "Kho › Kiểm kê",
        false,
    ),
    (
        "SELECT COUNT(*) FROM stock_provision WHERE voucher_id = ?1",
        "stock_provision",
        "dự phòng giảm giá hàng tồn kho",
        "Kho › Dự phòng giảm giá",
        true,
    ),
    (
        "SELECT COUNT(*) FROM asset_run WHERE voucher_id = ?1",
        "asset_run",
        "tháng khấu hao, phân bổ",
        "Tài sản › Khấu hao, phân bổ",
        true,
    ),
    (
        "SELECT COUNT(*) FROM asset_increase WHERE voucher_id = ?1",
        "asset_increase",
        "ghi tăng tài sản",
        "Tài sản",
        false,
    ),
    (
        "SELECT (SELECT COUNT(*) FROM asset WHERE disposal_voucher_id = ?1) + (SELECT COUNT(*) FROM asset_disposal_doc WHERE voucher_id = ?1) + (SELECT COUNT(*) FROM asset_disposal_voucher WHERE voucher_id = ?1)",
        "asset_disposal",
        "thanh lý tài sản",
        "Tài sản",
        false,
    ),
    (
        "SELECT COUNT(*) FROM asset_upgrade WHERE voucher_id = ?1",
        "asset_upgrade",
        "nâng cấp tài sản",
        "Tài sản",
        false,
    ),
    (
        "SELECT COUNT(*) FROM asset_revalue WHERE voucher_id = ?1",
        "asset_revalue",
        "đánh giá lại tài sản",
        "Tài sản",
        false,
    ),
    (
        "SELECT COUNT(*) FROM jobcost_run WHERE voucher_id = ?1",
        "jobcost",
        "lần tính giá thành công trình, đơn hàng",
        "Giá thành",
        true,
    ),
    (
        "SELECT COUNT(*) FROM prodcost_run WHERE voucher_id = ?1",
        "prodcost",
        "lần tính giá thành sản xuất",
        "Giá thành",
        true,
    ),
    (
        "SELECT COUNT(*) FROM overhead_run WHERE voucher_id = ?1",
        "overhead",
        "phân bổ chi phí chung",
        "Giá thành › Phân bổ chi phí chung",
        true,
    ),
    (
        "SELECT COUNT(*) FROM cit_run WHERE voucher_id = ?1",
        "cit",
        "lần tính thuế TNDN tạm tính",
        "Thuế › Thuế TNDN",
        true,
    ),
    (
        "SELECT COUNT(*) FROM deferred_revenue_run WHERE voucher_id = ?1",
        "deferred",
        "phân bổ doanh thu chưa thực hiện",
        "Doanh thu chưa thực hiện",
        true,
    ),
    (
        "SELECT COUNT(*) FROM vat_offset WHERE voucher_id = ?1",
        "vat_offset",
        "khấu trừ thuế GTGT",
        "Thuế › Khấu trừ thuế GTGT",
        true,
    ),
    (
        "SELECT COUNT(*) FROM payroll_run WHERE voucher_id = ?1",
        "payroll_run",
        "bảng lương",
        "Tiền lương",
        true,
    ),
    (
        "SELECT COUNT(*) FROM payroll_payment WHERE voucher_id = ?1",
        "payroll_payment",
        "lần trả lương",
        "Tiền lương",
        false,
    ),
    (
        "SELECT COUNT(*) FROM advance_settlement WHERE voucher_id = ?1 OR diff_voucher_id = ?1",
        "advance",
        "quyết toán tạm ứng",
        "Tổng hợp › Quyết toán tạm ứng",
        false,
    ),
    (
        "SELECT COUNT(*) FROM retro_adjustment WHERE voucher_id = ?1",
        "retro",
        "điều chỉnh hồi tố",
        "Tổng hợp › Số so sánh, hồi tố",
        false,
    ),
    (
        "SELECT COUNT(*) FROM loan_interest WHERE voucher_id = ?1",
        "loan_interest",
        "tính lãi khế ước",
        "Tiền gửi › Khế ước vay, cho vay",
        true,
    ),
    (
        "SELECT COUNT(*) FROM loan_voucher WHERE voucher_id = ?1",
        "loan_voucher",
        "nhận nợ, trả nợ của khế ước",
        "Tiền gửi › Khế ước vay, cho vay",
        false,
    ),
    (
        "SELECT COUNT(*) FROM cash_count WHERE voucher_id = ?1",
        "cash_count",
        "biên bản kiểm kê quỹ",
        "Quỹ › Kiểm kê quỹ",
        false,
    ),
];

pub(crate) async fn voucher_owner(
    c: &mut SqliteConnection,
    id: VoucherId,
) -> Result<Option<VoucherOwner>, AppError> {
    for (sql, module, label, screen, run) in OWNERS {
        let n: i64 = sqlx::query_scalar(crate::sqlsafe::sql(&[sql]))
            .bind(id.blob())
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
        if n > 0 {
            return Ok(Some(VoucherOwner {
                module: (*module).to_owned(),
                label: (*label).to_owned(),
                screen: (*screen).to_owned(),
                run: *run,
            }));
        }
    }
    Ok(None)
}

pub(crate) fn owned_error(o: &VoucherOwner) -> AppError {
    AppError::conflict(
        "owned_by_module",
        format!(
            "Chứng từ này do phân hệ lập ({}). Hãy sửa, ghi sổ, bỏ ghi hoặc hủy ở màn hình {}.",
            o.label, o.screen
        ),
    )
    .with_details(serde_json::json!({ "owner": o, "old_code": "owned_by_stock" }))
}

fn need_reason(reason: &str) -> Result<(), AppError> {
    if reason.trim().is_empty() {
        return Err(AppError::bad_request(
            "reason_required",
            "Phải nhập lý do hủy chứng từ.",
        ));
    }
    if reason.chars().count() > 500 {
        return Err(AppError::bad_request(
            "invalid_input",
            "Lý do hủy tối đa 500 ký tự.",
        ));
    }
    Ok(())
}

pub(crate) fn cancelled_number(id: VoucherId) -> String {
    let hex = id.as_uuid().simple().to_string().to_uppercase();
    format!("HUY-{}", &hex[hex.len() - 12..])
}

pub(crate) async fn snapshot_text(
    c: &mut SqliteConnection,
    v: &Voucher,
) -> Result<String, AppError> {
    let names = sqlx::query(
        "SELECT (SELECT code || ' ' || name FROM accounting_object WHERE id = v.object_id) AS obj, \
         (SELECT display_name FROM app_user WHERE id = v.created_by) AS creator FROM voucher v WHERE v.id = ?1",
    )
    .bind(v.id.blob())
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    let lines = sqlx::query(
        "SELECT l.line_no, da.code AS dr, ca.code AS cr, l.amount, l.memo FROM voucher_line l \
         JOIN account da ON da.id = l.debit_account JOIN account ca ON ca.id = l.credit_account \
         WHERE l.voucher_id = ?1 ORDER BY l.line_no",
    )
    .bind(v.id.blob())
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut out = Vec::with_capacity(lines.len());
    for l in &lines {
        out.push(serde_json::json!({
            "line_no": col::<i64>(l, "line_no")?,
            "debit_account": col::<String>(l, "dr")?,
            "credit_account": col::<String>(l, "cr")?,
            "amount": col::<i64>(l, "amount")?,
            "memo": col::<String>(l, "memo")?,
        }));
    }
    let doc = serde_json::json!({
        "voucher": v,
        "object": col::<Option<String>>(&names, "obj")?,
        "created_by_name": col::<Option<String>>(&names, "creator")?,
        "lines_text": out,
    });
    serde_json::to_string(&doc).map_err(AppError::internal)
}

fn sha_hex(s: &str) -> String {
    hex::encode(Sha256::digest(s.as_bytes()))
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn log_with_snapshot(
    c: &mut SqliteConnection,
    actor: &str,
    kind: &str,
    snap_kind: &str,
    v: &Voucher,
    label: &str,
    reason: &str,
    snapshot: &str,
) -> Result<(), AppError> {
    let detail = format!("{} | sha256:{}", reason.trim(), sha_hex(snapshot));
    let seq = audit::append(c, actor, kind, label, &detail).await?;
    sqlx::query(
        "INSERT INTO voucher_snapshot (seq, voucher_id, kind, content) VALUES (?1,?2,?3,?4)",
    )
    .bind(seq)
    .bind(v.id.blob())
    .bind(snap_kind)
    .bind(snapshot)
    .execute(&mut *c)
    .await
    .map_err(db)?;
    Ok(())
}

pub(crate) async fn release_links(
    c: &mut SqliteConnection,
    entry: &LedgerEntry,
) -> Result<(u64, u64, u64), AppError> {
    let bank = crate::bank::release_entry(c, entry.entry_no).await?;
    let pat = format!("e:{}:%", hex::encode(entry.id.as_uuid().as_bytes()));
    let off = sqlx::query("DELETE FROM debt_offset WHERE raise_ref LIKE ?1 OR settle_ref LIKE ?1")
        .bind(&pat)
        .execute(&mut *c)
        .await
        .map_err(db)?
        .rows_affected();
    let picks = sqlx::query("DELETE FROM fx_issue_pick WHERE entry_id = ?1 OR src_entry_id = ?1")
        .bind(entry.id.blob())
        .execute(&mut *c)
        .await
        .map_err(db)?
        .rows_affected();
    Ok((bank, off, picks))
}

pub(crate) fn released_text((bank, off, picks): (u64, u64, u64)) -> Option<String> {
    let list: Vec<String> = [
        (bank, "dòng sao kê ngân hàng đã khớp"),
        (off, "dòng đối trừ công nợ"),
        (picks, "phần chọn đích danh ngoại tệ"),
    ]
    .iter()
    .filter(|x| x.0 > 0)
    .map(|(n, what)| format!("{n} {what}"))
    .collect();
    (!list.is_empty()).then(|| list.join(", "))
}

async fn link_counts(
    c: &mut SqliteConnection,
    entry: &LedgerEntry,
) -> Result<(i64, i64), AppError> {
    let bank = crate::bank::matched_count(c, entry.entry_no).await?;
    let pat = format!("e:{}:%", hex::encode(entry.id.as_uuid().as_bytes()));
    let off: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM debt_offset WHERE raise_ref LIKE ?1 OR settle_ref LIKE ?1",
    )
    .bind(&pat)
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    Ok((bank, off))
}

pub(crate) async fn cancel_core(
    c: &mut SqliteConnection,
    actor: &Actor,
    v: &Voucher,
    reversed: Option<LedgerEntryId>,
    reason: &str,
    date: Option<Date>,
) -> Result<(), AppError> {
    need_reason(reason)?;
    if reversed.is_some() {
        return Err(AppError::conflict(
            "already_reversed",
            "Chứng từ đã được đảo theo cách cũ. Kế toán trưởng chạy lệnh chuyển chứng từ đã đảo để đưa nó vào nhật ký.",
        ));
    }
    let label = v.voucher_no.to_string();
    crate::advance::guard_settled(c, v.id, &label).await?;
    let snapshot = snapshot_text(c, v).await?;
    let posted = v.status == VoucherStatus::Posted;
    let mut gone = None;
    if posted {
        let entry_id = v
            .entry_id
            .ok_or_else(|| AppError::internal("chứng từ đã ghi sổ nhưng không có bút toán"))?;
        let orig = load_entry(c, entry_id).await?;
        if let Some(d) = date.filter(|d| *d != orig.draft.posting_date && *d != v.voucher_date) {
            return Err(AppError::conflict(
                "cancel_date_fixed",
                format!(
                    "Hủy chứng từ {label} luôn gỡ đúng ngày hạch toán {} (không phải {}). Nếu kỳ đó đã khóa, hãy mở khóa kỳ hoặc lập chứng từ điều chỉnh ở kỳ đang mở.",
                    d2s(orig.draft.posting_date),
                    d2s(d)
                ),
            ));
        }
        let ctx = context_for(c, orig.draft.posting_date, None).await?;
        check_period(&ctx, orig.draft.posting_date)?;
        guards::check(c, &orig, &label).await?;
        let mirror = build_reversal(
            &orig,
            Some(v.id),
            Some(label.clone()),
            orig.draft.period_id,
            orig.draft.posting_date,
            "cancel",
            &format!("{}:{}", v.id, v.posting_revision),
        );
        let p = post_draft(c, &mirror, actor.user_id, reason).await?;
        void_pair(c, orig.id, p.id).await?;
        gone = released_text(release_links(c, &orig).await?);
    }
    let rows = sqlx::query(
        "UPDATE voucher SET status = 'cancelled', cancelled_no = voucher_no, voucher_no = ?2, cancelled_at = ?3, \
         cancelled_by = ?4, cancel_reason = ?5, entry_id = NULL, \
         posting_revision = posting_revision + ?6, version = version + 1 WHERE id = ?1 AND version = ?7",
    )
    .bind(v.id.blob())
    .bind(cancelled_number(v.id))
    .bind(t2s(now()))
    .bind(actor.user_id.blob())
    .bind(reason.trim())
    .bind(i64::from(posted))
    .bind(v.version)
    .execute(&mut *c)
    .await
    .map_err(db)?;
    if rows.rows_affected() != 1 {
        return Err(AppError::conflict(
            "version_conflict",
            "Chứng từ đã được người khác sửa. Hãy tải lại.",
        ));
    }
    log_with_snapshot(
        c,
        &actor.username,
        "voucher_cancelled",
        "cancel",
        v,
        &label,
        &gone.map_or_else(
            || reason.to_owned(),
            |t| format!("{}; đã gỡ {t}", reason.trim()),
        ),
        &snapshot,
    )
    .await
}

pub(crate) async fn cancel_info(
    c: &mut SqliteConnection,
    id: VoucherId,
) -> Result<Option<CancelInfo>, AppError> {
    let r = sqlx::query(
        "SELECT v.cancelled_no, v.cancelled_at, v.cancel_reason, COALESCE(u.display_name, '') AS who FROM voucher v \
         LEFT JOIN app_user u ON u.id = v.cancelled_by WHERE v.id = ?1 AND v.status = 'cancelled'",
    )
    .bind(id.blob())
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    let Some(r) = r else { return Ok(None) };
    Ok(Some(CancelInfo {
        cancelled_no: col::<Option<String>>(&r, "cancelled_no")?.unwrap_or_default(),
        cancelled_at: col::<Option<String>>(&r, "cancelled_at")?.unwrap_or_default(),
        cancelled_by: col(&r, "who")?,
        reason: col::<Option<String>>(&r, "cancel_reason")?.unwrap_or_default(),
    }))
}

fn sees_all(actor: &Actor) -> bool {
    actor.is_data_admin || actor.has(Function::AuditLog, Action::USE)
}

fn may_convert(actor: &Actor) -> bool {
    actor.is_data_admin || actor.has(Function::PeriodUnlock, Action::CREATE)
}

impl Db {
    pub async fn cancel_check(
        &self,
        actor: &Actor,
        id: VoucherId,
    ) -> Result<CancelCheck, AppError> {
        let mut r = self.read().await?;
        let c = &mut *r;
        let (v, reversed, _) = load_voucher(c, id).await?;
        if !actor.has(Function::for_voucher_type(&v.voucher_type), Action::USE) {
            return Err(AppError::forbidden());
        }
        let total: i64 = v.lines.iter().map(|l| l.amount.amount.get()).sum();
        let owner = voucher_owner(c, id).await?;
        let mut blocked = None;
        let mut effects = Vec::new();
        let mut warnings = Vec::new();
        let block = |code: &str, message: String| {
            Some(CancelBlock {
                code: code.to_owned(),
                message,
            })
        };
        if let Err(e) = transition(&v, WorkflowAction::Cancel, actor) {
            let wf = AppError::from(e);
            blocked = block(wf.code, wf.message_vi);
        } else if reversed.is_some() {
            blocked = block(
                "already_reversed",
                "Chứng từ đã được đảo theo cách cũ; kế toán trưởng chạy lệnh chuyển để đưa vào nhật ký.".into(),
            );
        } else if let Some(o) = &owner {
            let e = owned_error(o);
            blocked = block(e.code, e.message_vi);
        } else if let Err(e) = crate::advance::guard_settled(c, id, v.voucher_no.as_str()).await {
            blocked = block(e.code, e.message_vi);
        }
        if v.status == VoucherStatus::Posted
            && let Some(eid) = v.entry_id
        {
            let orig = load_entry(c, eid).await?;
            let ctx = context_for(c, orig.draft.posting_date, None).await?;
            if let Err(e) = check_period(&ctx, orig.draft.posting_date)
                && blocked.is_none()
            {
                let e = AppError::from(e);
                blocked = block(e.code, e.message_vi);
            }
            if blocked.is_none()
                && let Err(e) = guards::check(c, &orig, v.voucher_no.as_str()).await
            {
                blocked = block(e.code, e.message_vi);
            }
            let (bank, off) = link_counts(c, &orig).await?;
            if bank > 0 {
                effects.push(CancelEffect {
                    kind: "bank_line".into(),
                    count: bank,
                    text: format!("{bank} dòng sao kê ngân hàng đã khớp (trở về chưa khớp)"),
                });
            }
            if off > 0 {
                effects.push(CancelEffect {
                    kind: "offset".into(),
                    count: off,
                    text: format!("{off} dòng đối trừ công nợ"),
                });
            }
            let closing: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM ledger_entry WHERE period_id = ?1 AND voided = 0 \
                 AND (kind IN ('closing', 'fx_adjust') OR source = 'vat_offset')",
            )
            .bind(orig.draft.period_id.blob())
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
            if closing > 0 {
                warnings.push(
                    "Kỳ này đã kết chuyển, khấu trừ thuế GTGT hoặc đánh giá lại ngoại tệ: sau khi hủy cần chạy lại các bước đó.".into(),
                );
            }
            let filed: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM tax_return WHERE status = 'filed' AND period_from <= ?1 AND period_to >= ?1",
            )
            .bind(d2s(orig.draft.posting_date))
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
            if filed > 0 {
                warnings.push("Tờ khai thuế của kỳ này đã nộp: có thể phải khai bổ sung.".into());
            }
        }
        Ok(CancelCheck {
            voucher_id: id.to_string(),
            voucher_type: v.voucher_type.to_string(),
            voucher_no: v.voucher_no.to_string(),
            posting_date: d2s(v.posting_date),
            status: v.status.as_str().to_owned(),
            total,
            posted: v.status == VoucherStatus::Posted,
            blocked,
            owner,
            effects,
            warnings,
        })
    }

    pub async fn list_cancelled(
        &self,
        actor: &Actor,
        f: &CancelledFilter,
    ) -> Result<Vec<CancelledRow>, AppError> {
        let mut r = self.read().await?;
        let all = sees_all(actor);
        let q =
            f.q.as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| format!("%{}%", s.to_lowercase()));
        let rows = sqlx::query(
            "SELECT v.id, v.voucher_type, COALESCE(v.cancelled_no, v.voucher_no) AS no, v.voucher_date, v.posting_date, \
             v.memo, COALESCE(o.code, '') AS ocode, COALESCE(o.name, '') AS oname, \
             (SELECT COALESCE(SUM(amount),0) FROM voucher_line l WHERE l.voucher_id = v.id) AS total, \
             COALESCE(v.cancelled_at, '') AS at, COALESCE(cu.display_name, '') AS who, COALESCE(v.cancel_reason, '') AS reason, \
             COALESCE(ou.display_name, '') AS creator, v.created_by, v.cancelled_by, \
             EXISTS (SELECT 1 FROM voucher_snapshot s WHERE s.voucher_id = v.id AND s.kind = 'convert') AS converted \
             FROM voucher v LEFT JOIN accounting_object o ON o.id = v.object_id \
             LEFT JOIN app_user cu ON cu.id = v.cancelled_by LEFT JOIN app_user ou ON ou.id = v.created_by \
             WHERE v.status = 'cancelled' AND (?1 IS NULL OR substr(v.cancelled_at, 1, 10) >= ?1) \
             AND (?2 IS NULL OR substr(v.cancelled_at, 1, 10) <= ?2) AND (?3 IS NULL OR v.voucher_type = ?3) \
             AND (?4 IS NULL OR lower(COALESCE(v.cancelled_no,'') || ' ' || v.memo || ' ' || COALESCE(v.cancel_reason,'') || ' ' || COALESCE(o.code,'') || ' ' || COALESCE(o.name,'')) LIKE ?4) \
             ORDER BY v.cancelled_at DESC LIMIT 5000",
        )
        .bind(f.from.as_deref())
        .bind(f.to.as_deref())
        .bind(f.voucher_type.as_deref())
        .bind(q)
        .fetch_all(&mut *r)
        .await
        .map_err(db)?;
        let me = actor.user_id.blob();
        let mut out = Vec::new();
        for x in &rows {
            let vt: String = col(x, "voucher_type")?;
            if !VoucherType::new(&vt)
                .is_ok_and(|t| actor.has(Function::for_voucher_type(&t), Action::USE))
            {
                continue;
            }
            if !all {
                let creator: Vec<u8> = col(x, "created_by")?;
                let canceller: Option<Vec<u8>> = col(x, "cancelled_by")?;
                if creator != me && canceller.as_deref() != Some(me.as_slice()) {
                    continue;
                }
            }
            out.push(CancelledRow {
                id: get_voucher_id(x, "id")?.to_string(),
                voucher_type: vt,
                voucher_no: col(x, "no")?,
                voucher_date: col(x, "voucher_date")?,
                posting_date: col(x, "posting_date")?,
                memo: col(x, "memo")?,
                object_code: col(x, "ocode")?,
                object_name: col(x, "oname")?,
                total: col(x, "total")?,
                cancelled_at: col(x, "at")?,
                cancelled_by: col(x, "who")?,
                reason: col(x, "reason")?,
                created_by: col(x, "creator")?,
                converted: col::<i64>(x, "converted")? != 0,
            });
        }
        Ok(out)
    }

    pub async fn convert_cancelled(
        &self,
        actor: &Actor,
        apply: bool,
    ) -> Result<ConvertReport, AppError> {
        if !may_convert(actor) {
            return Err(AppError::forbidden());
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            convert_in_tx(c, actor, apply).await
        })
    }

    pub async fn cli_actor(&self, username: &str) -> Result<Actor, AppError> {
        let mut r = self.read().await?;
        let row = sqlx::query("SELECT id, username, is_admin, self_posting FROM app_user WHERE username = ?1 AND active = 1")
            .bind(username)
            .fetch_optional(&mut *r)
            .await
            .map_err(db)?
            .ok_or_else(|| AppError::not_found("người dùng"))?;
        let id = get_user_id(&row, "id")?;
        let grants = crate::users::grants_of(&mut r, id).await?;
        Ok(Actor::new(
            id,
            &col::<String>(&row, "username")?,
            col::<i64>(&row, "is_admin")? != 0,
            col::<i64>(&row, "self_posting")? != 0,
            grants,
        ))
    }
}

async fn convert_in_tx(
    c: &mut SqliteConnection,
    actor: &Actor,
    apply: bool,
) -> Result<ConvertReport, AppError> {
    let ids: Vec<Vec<u8>> = sqlx::query_scalar(
        "SELECT id FROM voucher WHERE status = 'posted' AND reversed_by IS NOT NULL ORDER BY posting_date, voucher_no",
    )
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut items = Vec::new();
    let mut deltas: std::collections::BTreeMap<(String, String), (i64, i64)> = Default::default();
    let mut new_entries = 0;
    for b in &ids {
        let vid = VoucherId::from_uuid(uuid_of(b)?);
        let (v, reversed, _) = load_voucher(c, vid).await?;
        let (Some(eid), Some(rid)) = (v.entry_id, reversed) else {
            continue;
        };
        let orig = load_entry(c, eid).await?;
        let rev = load_entry(c, rid).await?;
        if orig.voided || rev.voided {
            continue;
        }
        let same = orig.draft.posting_date == rev.draft.posting_date;
        let mut locked = false;
        for d in [orig.draft.posting_date, rev.draft.posting_date] {
            let ctx = context_for(c, d, None).await?;
            if check_period(&ctx, d).is_err() {
                locked = true;
            }
        }
        let plan = if locked {
            "locked"
        } else if same {
            "same_day"
        } else {
            "two_dates"
        };
        let total: i64 = v.lines.iter().map(|l| l.amount.amount.get()).sum();
        let reason =
            sqlx::query_scalar::<_, String>("SELECT reason FROM ledger_entry WHERE id = ?1")
                .bind(rid.blob())
                .fetch_one(&mut *c)
                .await
                .map_err(db)?;
        items.push(ConvertItem {
            voucher_id: vid.to_string(),
            voucher_type: v.voucher_type.to_string(),
            voucher_no: v.voucher_no.to_string(),
            posting_date: d2s(orig.draft.posting_date),
            reversal_date: d2s(rev.draft.posting_date),
            plan: plan.to_owned(),
            total,
            reason: reason.clone(),
        });
        if locked {
            continue;
        }
        for e in [&orig, &rev] {
            let month = d2s(e.draft.posting_date)[..7].to_owned();
            for l in &e.draft.lines {
                let code: String = sqlx::query_scalar("SELECT code FROM account WHERE id = ?1")
                    .bind(l.account_id.blob())
                    .fetch_one(&mut *c)
                    .await
                    .map_err(db)?;
                let d = deltas.entry((month.clone(), code)).or_default();
                if l.side == Side::Debit {
                    d.0 -= l.amount.get();
                } else {
                    d.1 -= l.amount.get();
                }
            }
        }
        if !same {
            new_entries += 2;
        }
        if !apply {
            continue;
        }
        let snapshot = snapshot_text(c, &v).await?;
        if same {
            void_pair(c, orig.id, rev.id).await?;
        } else {
            for (e, tag) in [(&orig, "orig"), (&rev, "rev")] {
                let mut m = build_reversal(
                    e,
                    Some(v.id),
                    Some(v.voucher_no.to_string()),
                    e.draft.period_id,
                    e.draft.posting_date,
                    "convert",
                    &format!("{}:{tag}", v.id),
                );
                if tag == "orig" {
                    m.reverses = None;
                }
                let p = post_draft(c, &m, actor.user_id, &reason).await?;
                void_pair(c, e.id, p.id).await?;
            }
        }
        release_links(c, &orig).await?;
        release_links(c, &rev).await?;
        sqlx::query(
            "UPDATE voucher SET status = 'cancelled', cancelled_no = voucher_no, voucher_no = ?2, cancelled_at = ?3, \
             cancelled_by = ?4, cancel_reason = ?5, entry_id = NULL, posting_revision = posting_revision + 1, \
             version = version + 1 WHERE id = ?1",
        )
        .bind(v.id.blob())
        .bind(cancelled_number(v.id))
        .bind(t2s(rev.posted_at))
        .bind(rev.posted_by.blob())
        .bind(&reason)
        .execute(&mut *c)
        .await
        .map_err(db)?;
        let label = v.voucher_no.to_string();
        log_with_snapshot(
            c,
            &actor.username,
            "voucher_converted",
            "convert",
            &v,
            &label,
            &format!(
                "chuyển chứng từ đã đảo ngày {} sang đã hủy; lý do đảo: {reason}",
                d2s(rev.draft.posting_date)
            ),
            &snapshot,
        )
        .await?;
    }
    Ok(ConvertReport {
        items,
        deltas: deltas
            .into_iter()
            .filter(|(_, (d, cr))| *d != 0 || *cr != 0)
            .map(|((month, account), (debit, credit))| ConvertDelta {
                month,
                account,
                debit,
                credit,
            })
            .collect(),
        new_entries,
        applied: apply,
    })
}

pub(crate) async fn verify_snapshots(c: &mut SqliteConnection) -> Result<Vec<String>, AppError> {
    let rows = sqlx::query(
        "SELECT s.seq, s.content, e.detail FROM voucher_snapshot s LEFT JOIN audit_event e ON e.seq = s.seq ORDER BY s.seq",
    )
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut issues = Vec::new();
    for r in &rows {
        let seq: i64 = r.try_get("seq").map_err(AppError::internal)?;
        let content: String = r.try_get("content").map_err(AppError::internal)?;
        let detail: Option<String> = r.try_get("detail").map_err(AppError::internal)?;
        let want = format!("sha256:{}", sha_hex(&content));
        if !detail.is_some_and(|d| d.ends_with(&want)) {
            issues.push(format!(
                "Ảnh chụp chứng từ ở sự kiện nhật ký số {seq} không khớp mã băm."
            ));
        }
    }
    Ok(issues)
}
