use crate::closing_rules::cancel_entry;
use crate::codec::*;
use crate::load;
use crate::{audit, db, in_tx};
use sqlx::SqliteConnection;
use time::Date;
use vab_app::AppError;
use vab_app::closing::{FxCancelOut, FxRun};
use vab_domain::ledger::{EntryDraft, LedgerLine};
use vab_domain::permission::Actor;
use vab_domain::*;

pub(crate) async fn clearing_413(c: &mut SqliteConnection) -> Result<AccountId, AppError> {
    let accts = load::accounts(c).await?;
    for code in ["4131", "413"] {
        let hit = accts
            .iter()
            .find(|(_, v)| v.account.code.as_str() == code && v.account.active);
        if let Some((id, _)) = hit {
            let has_child: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM account k JOIN account p ON k.parent_id = p.id WHERE p.code = ?1 AND k.active = 1",
            )
            .bind(code)
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
            if has_child == 0 {
                return Ok(*id);
            }
        }
    }
    Err(AppError::bad_request(
        "invalid_input",
        "Không có TK 4131 hoặc 413 chi tiết đang theo dõi để ghi chênh lệch tỷ giá đánh giá lại.",
    ))
}

pub(crate) fn route_via_413(
    d: &mut EntryDraft,
    via: AccountId,
    gain: AccountId,
    loss: AccountId,
) -> Result<(), AppError> {
    let mut g = 0i64;
    let mut l = 0i64;
    for line in d.lines.iter_mut() {
        if line.account_id == gain {
            g += line.amount.get();
            line.account_id = via;
        } else if line.account_id == loss {
            l += line.amount.get();
            line.account_id = via;
        } else if line.contra_account_id == Some(gain) || line.contra_account_id == Some(loss) {
            line.contra_account_id = Some(via);
        }
    }
    let net = g - l;
    if net != 0 {
        let amount = vab_domain::money::Money::line_amount(net.abs()).map_err(AppError::from)?;
        let (dr, cr) = if net > 0 { (via, gain) } else { (loss, via) };
        let memo = "Kết chuyển chênh lệch tỷ giá do đánh giá lại (TK 413)";
        let mk = |acct: AccountId, side: Side, other: AccountId| LedgerLine {
            line_no: 0,
            account_id: acct,
            side,
            amount,
            contra_account_id: Some(other),
            object_id: None,
            memo: memo.into(),
            fx: None,
            dims: vab_domain::dims::Dims::default(),
        };
        d.lines.push(mk(dr, Side::Debit, cr));
        d.lines.push(mk(cr, Side::Credit, dr));
    }
    for (i, line) in d.lines.iter_mut().enumerate() {
        line.line_no = i32::try_from(i + 1).map_err(AppError::internal)?;
    }
    d.check_balanced().map_err(AppError::from)?;
    Ok(())
}

pub(crate) async fn ensure_no_later_revaluation(
    c: &mut SqliteConnection,
    date: Date,
) -> Result<(), AppError> {
    let Some((_, run)) = last_revaluation(c).await? else {
        return Ok(());
    };
    if s2d(&run.date)? <= date {
        return Ok(());
    }
    let last = dmy(&run.date)?;
    Err(AppError::conflict(
        "not_latest_run",
        format!(
            "Đã đánh giá lại ngoại tệ đến ngày {last}, chênh lệch của các ngày trước đó đã nằm trong lần này. Hủy lần đánh giá ngày {last} rồi làm lại, hoặc chọn từ ngày {last} trở đi."
        ),
    )
    .with_details(serde_json::json!({ "last": run })))
}

fn dmy(d: &str) -> Result<String, AppError> {
    let d = s2d(d)?;
    Ok(format!(
        "{:02}/{:02}/{}",
        d.day(),
        u8::from(d.month()),
        d.year()
    ))
}

pub(crate) async fn last_revaluation(
    c: &mut SqliteConnection,
) -> Result<Option<(LedgerEntryId, FxRun)>, AppError> {
    let r = sqlx::query(
        "SELECT id, posting_date, entry_no FROM ledger_entry WHERE source = 'fx_revalue' AND voided = 0 \
         ORDER BY posting_date DESC, entry_no DESC LIMIT 1",
    )
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    r.map(|r| {
        Ok((
            get_entry_id(&r, "id")?,
            FxRun {
                date: col(&r, "posting_date")?,
                entry_no: col(&r, "entry_no")?,
            },
        ))
    })
    .transpose()
}

impl crate::Db {
    pub(crate) async fn fx_revaluation_cancel(
        &self,
        actor: &Actor,
        entry_no: i64,
        reason: &str,
    ) -> Result<FxCancelOut, AppError> {
        let reason = reason.trim();
        if reason.is_empty() {
            return Err(AppError::bad_request(
                "reason_required",
                "Hãy nhập lý do hủy lần đánh giá lại ngoại tệ.",
            ));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let known: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM ledger_entry WHERE source = 'fx_revalue' AND voided = 0 AND entry_no = ?1",
            )
            .bind(entry_no)
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
            let last = last_revaluation(c).await?.filter(|_| known > 0);
            let Some((id, run)) = last else {
                return Err(AppError::not_found(
                    "lần đánh giá lại ngoại tệ còn hiệu lực",
                ));
            };
            if run.entry_no != entry_no {
                return Err(AppError::conflict(
                    "not_latest_run",
                    format!(
                        "Chỉ hủy được lần đánh giá lại muộn nhất. Hãy hủy lần đánh giá ngày {} trước.",
                        dmy(&run.date)?
                    ),
                )
                .with_details(serde_json::json!({ "last": run })));
            }
            let names = ("fx_revalue_cancel", "fx-revalue-cancel");
            let reversal_no = cancel_entry(c, actor, id, names, reason).await?;
            let doc: Option<(Vec<u8>,)> =
                sqlx::query_as("SELECT doc_id FROM fx_reval_run WHERE entry_id = ?1")
                    .bind(id.blob())
                    .fetch_optional(&mut *c)
                    .await
                    .map_err(db)?;
            if let Some((doc,)) = doc {
                crate::fx_reval::unpost_doc_row(c, actor, &doc).await?;
            }
            audit::append(
                c,
                &actor.username,
                "fx_revaluation_cancelled",
                &run.date,
                &format!("hủy bút toán {entry_no}, bút toán đảo {reversal_no}; lý do: {reason}"),
            )
            .await?;
            Ok::<FxCancelOut, AppError>(FxCancelOut {
                date: run.date,
                entry_no,
                reversal_no,
            })
        })
    }
}
