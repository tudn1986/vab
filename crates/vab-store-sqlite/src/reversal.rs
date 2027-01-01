use crate::codec::*;
use crate::posting::context_for;
use crate::vouchers::{act_in_tx, load_voucher, save_in_tx};
use crate::{Db, audit, db, in_tx};
use sqlx::{Row, SqliteConnection};
use vab_app::AppError;
use vab_app::cancel::{ReversalInput, VoucherLink};
use vab_app::input::{VoucherInput, VoucherLineInput};
use vab_app::ports::VoucherView;
use vab_domain::permission::Actor;
use vab_domain::workflow::WorkflowAction;
use vab_domain::*;

const REVERSAL_TYPE: &str = "PKT";

fn link_of(r: Option<sqlx::sqlite::SqliteRow>) -> Result<Option<VoucherLink>, AppError> {
    let Some(r) = r else { return Ok(None) };
    let b: Vec<u8> = r.try_get("id").map_err(db)?;
    Ok(Some(VoucherLink {
        id: VoucherId::from_uuid(uuid_of(&b)?).to_string(),
        voucher_no: r.try_get("voucher_no").map_err(db)?,
        voucher_type: r.try_get("voucher_type").map_err(db)?,
        posting_date: r.try_get("posting_date").map_err(db)?,
    }))
}

pub(crate) async fn links(
    c: &mut SqliteConnection,
    id: VoucherId,
) -> Result<(Option<VoucherLink>, Option<VoucherLink>), AppError> {
    let of = sqlx::query(
        "SELECT o.id, COALESCE(o.cancelled_no, o.voucher_no) AS voucher_no, o.voucher_type, o.posting_date \
         FROM voucher v JOIN voucher o ON o.id = v.reversal_of WHERE v.id = ?1",
    )
    .bind(id.blob())
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    let by = sqlx::query(
        "SELECT id, voucher_no, voucher_type, posting_date FROM voucher \
         WHERE reversal_of = ?1 AND status <> 'cancelled' ORDER BY created_at LIMIT 1",
    )
    .bind(id.blob())
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    let (of, by) = (link_of(of)?, link_of(by)?);
    Ok((of, by))
}

pub(crate) async fn fill_links(
    c: &mut SqliteConnection,
    v: &mut VoucherView,
) -> Result<(), AppError> {
    let (of, by) = links(c, v.voucher.id).await?;
    v.reversal_of = of;
    v.reversed_in = by;
    Ok(())
}

impl Db {
    pub async fn voucher_reversal(
        &self,
        actor: &Actor,
        id: VoucherId,
        input: &ReversalInput,
    ) -> Result<VoucherView, AppError> {
        let reason = input.reason.trim();
        if reason.is_empty() {
            return Err(AppError::bad_request(
                "reason_required",
                "Phải nhập lý do lập chứng từ đảo.",
            ));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let (v, reversed, _) = load_voucher(c, id).await?;
            let no = v.voucher_no.to_string();
            if v.status != VoucherStatus::Posted || reversed.is_some() {
                return Err(AppError::conflict(
                    "invalid_transition",
                    format!(
                        "Chỉ lập chứng từ đảo cho chứng từ đã ghi sổ; {no} đang {}.",
                        status_vi(v.status)
                    ),
                ));
            }
            if let Some(o) = crate::cancel::voucher_owner(c, id).await? {
                return Err(AppError::conflict(
                    "reversal_not_available",
                    format!(
                        "Chứng từ {no} thuộc {}: không lập chứng từ đảo ở đây. Hãy lập chứng từ nghiệp vụ khác để điều chỉnh, hoặc mở khóa kỳ rồi hủy ở màn hình {}.",
                        o.label, o.screen
                    ),
                )
                .with_details(serde_json::json!({ "owner": o })));
            }
            let is_reversal: bool =
                sqlx::query_scalar("SELECT reversal_of IS NOT NULL FROM voucher WHERE id = ?1")
                    .bind(id.blob())
                    .fetch_one(&mut *c)
                    .await
                    .map_err(db)?;
            if is_reversal {
                return Err(AppError::conflict(
                    "reversal_of_reversal",
                    format!("{no} là chứng từ đảo: muốn gỡ nó thì hủy chính nó."),
                ));
            }
            let ctx = context_for(c, v.posting_date, None).await?;
            if vab_domain::posting::check_period(&ctx, v.posting_date).is_ok() {
                return Err(AppError::conflict(
                    "reversal_period_open",
                    format!(
                        "Kỳ của chứng từ {no} (ngày hạch toán {}) còn mở: hãy hủy hoặc bỏ ghi để sửa, không lập chứng từ đảo.",
                        d2s(v.posting_date)
                    ),
                ));
            }
            if let (_, Some(by)) = links(c, id).await? {
                return Err(AppError::conflict(
                    "reversal_exists",
                    format!(
                        "Chứng từ {no} đã có chứng từ đảo {}. Hủy chứng từ đảo đó trước nếu muốn lập lại.",
                        by.voucher_no
                    ),
                ));
            }
            if input.date <= v.posting_date {
                return Err(AppError::bad_request(
                    "invalid_input",
                    format!(
                        "Ngày của chứng từ đảo phải sau ngày hạch toán của {no} ({}).",
                        d2s(v.posting_date)
                    ),
                ));
            }
            let lines = v
                .lines
                .iter()
                .map(|l| {
                    let f = l.amount.foreign.as_ref();
                    VoucherLineInput {
                        debit_account: Some(l.credit_account),
                        credit_account: Some(l.debit_account),
                        amount: Some(l.amount.amount.get()),
                        original: f.map(|f| f.original.get()),
                        rate: f.map(|f| f.rate.to_string()),
                        debit_object: l.credit_object,
                        credit_object: l.debit_object,
                        memo: l.memo.clone(),
                        tax: None,
                        dims: l.dims,
                        ..VoucherLineInput::default()
                    }
                })
                .collect();
            let vin = VoucherInput {
                memo: format!("Đảo chứng từ {no} ngày {}: {reason}", dmy(v.posting_date)),
                object_id: v.object_id,
                currency: v.currency.map(|x| x.to_string()),
                exchange_rate: v.exchange_rate.map(|x| x.to_string()),
                rate_reason: if v.currency.is_some() {
                    format!("Tỷ giá của chứng từ gốc {no}")
                } else {
                    String::new()
                },
                ..VoucherInput::new(REVERSAL_TYPE.to_owned(), input.date, input.date, lines)
            };
            let saved = save_in_tx(c, actor, None, &vin, None).await?;
            let nid = saved.voucher.id;
            sqlx::query("UPDATE voucher SET reversal_of = ?2 WHERE id = ?1")
                .bind(nid.blob())
                .bind(id.blob())
                .execute(&mut *c)
                .await
                .map_err(db)?;
            let mut out = act_in_tx(c, actor, nid, WorkflowAction::SelfPost, "", None).await?;
            audit::append(
                c,
                &actor.username,
                "voucher_reversal",
                out.voucher.voucher_no.as_str(),
                &format!("Đảo chứng từ {no}: {reason}"),
            )
            .await?;
            fill_links(c, &mut out).await?;
            Ok(out)
        })
    }
}

fn status_vi(s: VoucherStatus) -> &'static str {
    match s {
        VoucherStatus::Draft => "là nháp",
        VoucherStatus::Submitted => "chờ duyệt",
        VoucherStatus::Approved => "đã duyệt, chưa ghi sổ",
        VoucherStatus::Posted => "đã bị đảo theo cách cũ",
        VoucherStatus::Cancelled => "đã hủy",
    }
}

fn dmy(d: time::Date) -> String {
    format!("{:02}/{:02}/{}", d.day(), u8::from(d.month()), d.year())
}
