use super::docs::{input_date, insert_doc, post_run, posted_after};
use super::*;
use crate::{audit, in_tx};
use vab_app::closing::{FxPreview, FxPreviewLine, FxRun};
use vab_domain::permission::{Action, Actor, Function};

async fn state_at(
    c: &mut SqliteConnection,
    actor: &Actor,
    date: Date,
) -> Result<FxStateView, AppError> {
    let computed = compute(c, date, &[], &[], false).await?;
    let missing = computed.need_rate();
    let (gain, loss) = totals(&computed.lines)?;
    let differing: Vec<&PlanLine> = computed
        .lines
        .iter()
        .filter(|l| l.diff != 0 || l.handling == Handling::NeedRate)
        .collect();
    let open: Vec<(Vec<u8>, String)> = sqlx::query_as(
        "SELECT id, doc_no FROM fx_reval_doc WHERE reval_date = ?1 ORDER BY status = 'posted' DESC, doc_no DESC LIMIT 1",
    )
    .bind(d2s(date))
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let doc = match open.into_iter().next() {
        Some((id, doc_no)) => Some(FxDocRef {
            id: uuid::Uuid::from_slice(&id)
                .map_err(AppError::internal)?
                .to_string(),
            doc_no,
            reval_date: d2s(date),
        }),
        None => None,
    };
    let posted_here: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM ledger_entry WHERE source = 'fx_revalue' AND voided = 0 AND posting_date = ?1",
    )
    .bind(d2s(date))
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    let left: Vec<(Vec<u8>, Option<Vec<u8>>, String)> = sqlx::query_as(
        "SELECT l.account_id, l.object_id, l.currency FROM fx_reval_line l JOIN fx_reval_run r ON r.id = l.run_id \
         JOIN ledger_entry e ON e.id = r.entry_id WHERE e.voided = 0 AND r.reval_date = ?1 AND l.handling = 'skipped'",
    )
    .bind(d2s(date))
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let left: HashSet<(Vec<u8>, Option<Vec<u8>>, String)> = left.into_iter().collect();
    let on_purpose = |l: &PlanLine| {
        left.contains(&(
            l.key.account_id.blob(),
            l.key.object_id.map(|o| o.blob()),
            l.key.currency.to_string(),
        ))
    };
    let has_items = computed.lines.iter().any(|l| l.handling.selectable());
    let later = {
        let keys = computed.selected_keys();
        posted_after(c, date, i64::MAX)
            .await?
            .into_iter()
            .any(|p| p.touches(&keys))
    };
    let closed = load::ensure_period_open(c, date).await.is_err();
    let (state, message) = if !has_items {
        (
            "none",
            "Không có số dư ngoại tệ cần đánh giá lại.".to_owned(),
        )
    } else if !missing.is_empty() {
        ("need_rate", rate_missing(&missing, date).message_vi)
    } else if differing.is_empty() {
        (
            "done",
            format!("Đã đánh giá lại ngoại tệ đến {}.", dmy(date)),
        )
    } else if posted_here > 0 && differing.iter().all(|l| on_purpose(l)) {
        (
            "partial",
            format!(
                "Đã đánh giá lại ngày {}, còn {} khoản người lập không chọn.",
                dmy(date),
                differing.len()
            ),
        )
    } else if posted_here > 0 {
        (
            "changed",
            format!(
                "Số liệu đã đổi sau khi đánh giá lại ngày {}: còn {} khoản lệch.",
                dmy(date),
                differing.len()
            ),
        )
    } else {
        (
            "pending",
            format!(
                "Chưa đánh giá lại ngoại tệ đến {}: còn {} khoản lệch.",
                dmy(date),
                differing.len()
            ),
        )
    };
    let block = if !missing.is_empty() {
        Some("need_rate")
    } else if later {
        Some("not_latest_run")
    } else if closed {
        Some("period_locked")
    } else if !actor.has(Function::FxRevaluation, Action::POST) {
        Some("no_permission")
    } else {
        None
    };
    Ok(FxStateView {
        date: d2s(date),
        state: state.to_owned(),
        message,
        missing_rates: missing,
        pending: i64::try_from(differing.len()).unwrap_or_default(),
        gain,
        loss,
        can_post: block.is_none() && (gain != 0 || loss != 0),
        block_reason: block.map(str::to_owned),
        doc,
    })
}

fn missing_old(computed: &Computed) -> Result<(), AppError> {
    let need = computed.need_rate();
    match need.first() {
        Some(cur) => Err(AppError::new(
            ErrorKind::Invariant,
            "fx_invalid",
            format!("Thiếu tỷ giá {cur} đến ngày {}.", d2s(computed.book.date)),
        )),
        None => Ok(()),
    }
}

fn old_preview(computed: &Computed, entry_no: Option<i64>) -> FxPreview {
    let lines: Vec<FxPreviewLine> = computed
        .view_lines()
        .into_iter()
        .filter(|l| l.diff != 0)
        .map(|l| FxPreviewLine {
            account_code: l.account_code,
            currency: l.currency,
            object: l.object_code,
            rate: l.rate.unwrap_or_default(),
            rate_date: l.rate_date.unwrap_or_default(),
            diff: l.diff,
            object_name: l.object_name,
            fc_net: l.fc_net,
            conv_before: l.conv_before,
            conv_after: l.conv_after,
            minor_units: l.minor_units,
        })
        .collect();
    FxPreview {
        date: d2s(computed.book.date),
        gain: lines.iter().filter(|l| l.diff > 0).map(|l| l.diff).sum(),
        loss: lines.iter().filter(|l| l.diff < 0).map(|l| -l.diff).sum(),
        lines,
        entry_no,
        last_run: None,
    }
}

pub(crate) async fn preview_all(
    c: &mut SqliteConnection,
    date: Date,
) -> Result<FxPreview, AppError> {
    let computed = compute(c, date, &[], &[], true).await?;
    missing_old(&computed)?;
    Ok(old_preview(&computed, None))
}

pub(crate) async fn post_all(
    c: &mut SqliteConnection,
    actor: &Actor,
    date: Date,
    via: bool,
) -> Result<FxPreview, AppError> {
    let computed = compute(c, date, &[], &[], true).await?;
    missing_old(&computed)?;
    if computed.adjustments().is_empty() {
        return Err(AppError::conflict(
            "nothing_to_do",
            "Không có chênh lệch tỷ giá cần điều chỉnh.",
        ));
    }
    let (doc, doc_no) = insert_doc(c, actor, &computed, "Đánh giá lại ngoại tệ", "").await?;
    let mode = if via { "net" } else { "direct" };
    let entry_no = post_run(c, actor, &doc, &doc_no, &computed, mode, via).await?;
    audit::append(
        c,
        &actor.username,
        if via {
            "fx_revalued_413"
        } else {
            "fx_revalued"
        },
        &d2s(date),
        &format!("entry {entry_no}"),
    )
    .await?;
    Ok(FxPreview {
        last_run: Some(FxRun {
            date: d2s(date),
            entry_no,
        }),
        ..old_preview(&computed, Some(entry_no))
    })
}

pub struct FxSkipped {
    pub doc_no: String,
    pub account_code: String,
    pub object_code: Option<String>,
    pub currency: String,
    pub reason: String,
}

async fn exclusions(c: &mut SqliteConnection) -> Result<Vec<FxExclusionView>, AppError> {
    let rows = sqlx::query(
        "SELECT x.id AS id, a.code AS account, o.code AS object, x.currency AS currency, x.fc_excluded AS fc, \
         x.conv_kept AS conv, x.from_date AS from_date, x.to_date AS to_date, x.reason AS reason, x.created_by AS created_by \
         FROM fx_reval_exclusion x JOIN account a ON a.id = x.account_id LEFT JOIN accounting_object o ON o.id = x.object_id \
         ORDER BY x.from_date DESC, x.id DESC",
    )
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    rows.iter()
        .map(|r| {
            Ok(FxExclusionView {
                id: col(r, "id")?,
                account_code: col(r, "account")?,
                object_code: col(r, "object")?,
                currency: col(r, "currency")?,
                fc_excluded: col(r, "fc")?,
                conv_kept: col(r, "conv")?,
                from_date: col(r, "from_date")?,
                to_date: col(r, "to_date")?,
                reason: col(r, "reason")?,
                created_by: col(r, "created_by")?,
            })
        })
        .collect()
}

fn invalid(msg: &str) -> AppError {
    AppError::new(ErrorKind::Invariant, "fx_exclusion_invalid", msg)
}

impl crate::Db {
    pub(crate) async fn state(&self, actor: &Actor, date: Date) -> Result<FxStateView, AppError> {
        let mut r = self.read().await?;
        state_at(&mut r, actor, date).await
    }

    pub async fn fx_skipped_on(&self, date: Date) -> Result<Vec<FxSkipped>, AppError> {
        let mut r = self.read().await?;
        let rows = sqlx::query(
            "SELECT d.doc_no AS doc_no, d.skip_reason AS reason, a.code AS account, o.code AS object, l.currency AS currency \
             FROM fx_reval_line l JOIN fx_reval_run r ON r.id = l.run_id JOIN ledger_entry e ON e.id = r.entry_id \
             JOIN fx_reval_doc d ON d.id = r.doc_id JOIN account a ON a.id = l.account_id \
             LEFT JOIN accounting_object o ON o.id = l.object_id \
             WHERE e.voided = 0 AND r.reval_date = ?1 AND l.handling = 'skipped' ORDER BY d.doc_no, l.line_no",
        )
        .bind(d2s(date))
        .fetch_all(&mut *r)
        .await
        .map_err(db)?;
        rows.iter()
            .map(|x| {
                Ok(FxSkipped {
                    doc_no: col(x, "doc_no")?,
                    account_code: col(x, "account")?,
                    object_code: col(x, "object")?,
                    currency: col(x, "currency")?,
                    reason: col(x, "reason")?,
                })
            })
            .collect()
    }

    pub(crate) async fn list_exclusions(
        &self,
        _actor: &Actor,
    ) -> Result<Vec<FxExclusionView>, AppError> {
        let mut r = self.read().await?;
        exclusions(&mut r).await
    }

    pub(crate) async fn add_exclusion(
        &self,
        actor: &Actor,
        input: &FxExclusionInput,
    ) -> Result<FxExclusionView, AppError> {
        let from = input_date(&input.from_date)?;
        let to = match input.to_date.as_deref().filter(|s| !s.is_empty()) {
            Some(s) => Some(input_date(s)?),
            None => None,
        };
        if to.is_some_and(|t| t < from) {
            return Err(invalid("Đến ngày phải từ ngày bắt đầu trở đi."));
        }
        if input.reason.trim().is_empty() {
            return Err(invalid("Hãy ghi lý do không đánh giá lại."));
        }
        if input.fc_excluded <= 0 || input.conv_kept.is_some_and(|v| v < 0) {
            return Err(invalid("Số nguyên tệ không đánh giá lại phải lớn hơn 0."));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let book = load_book(c, from).await?;
            let key = book
                .item_key(&FxItemKey {
                    account_code: input.account_code.trim().to_owned(),
                    object_code: input.object_code.clone(),
                    currency: input.currency.trim().to_uppercase(),
                })
                .ok_or_else(|| invalid("Không nhận ra tài khoản, đối tượng hoặc loại tiền."))?;
            let item = book
                .items
                .iter()
                .find(|i| !i.advance && i.key == key && i.fc_net != 0)
                .ok_or_else(|| {
                    invalid("Khoản này không còn số dư ngoại tệ phải đánh giá tại ngày bắt đầu.")
                })?;
            if item.class != ItemClass::Receivable {
                return Err(invalid(
                    "Chỉ khai phần không đánh giá lại cho khoản phải thu đã trích dự phòng.",
                ));
            }
            let total = item.fc_net.checked_abs().ok_or(DomainError::Overflow)?;
            let used = book.exclusions.get(&key).map_or(0, |x| x.fc);
            if input.fc_excluded > total - used {
                return Err(invalid("Số khai lớn hơn số nguyên tệ còn lại của khoản."));
            }
            let kept = match input.conv_kept {
                Some(v) => v,
                None => {
                    let v = (i128::from(item.conv_net.unsigned_abs())
                        * i128::from(input.fc_excluded)
                        + i128::from(total) / 2)
                        / i128::from(total);
                    i64::try_from(v).map_err(AppError::internal)?
                }
            };
            let id = sqlx::query(
                "INSERT INTO fx_reval_exclusion (account_id, object_id, currency, fc_excluded, conv_kept, from_date, to_date, \
                 reason, created_by, created_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
            )
            .bind(key.account_id.blob())
            .bind(key.object_id.map(|o| o.blob()))
            .bind(key.currency.to_string())
            .bind(input.fc_excluded)
            .bind(kept)
            .bind(d2s(from))
            .bind(to.map(d2s))
            .bind(input.reason.trim())
            .bind(&actor.username)
            .bind(t2s(now()))
            .execute(&mut *c)
            .await
            .map_err(db)?
            .last_insert_rowid();
            audit::append(
                c,
                &actor.username,
                "fx_exclusion_added",
                &input.account_code,
                &format!(
                    "{} {}: giữ {} đồng; {}",
                    input.currency,
                    input.fc_excluded,
                    kept,
                    input.reason.trim()
                ),
            )
            .await?;
            exclusions(c)
                .await?
                .into_iter()
                .find(|x| x.id == id)
                .ok_or_else(|| AppError::internal("vừa thêm mà không thấy"))
        })
    }

    pub(crate) async fn remove_exclusion(&self, actor: &Actor, id: i64) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let row = exclusions(c)
                .await?
                .into_iter()
                .find(|x| x.id == id)
                .ok_or_else(|| AppError::not_found("khai phần không đánh giá lại"))?;
            sqlx::query("DELETE FROM fx_reval_exclusion WHERE id = ?1")
                .bind(id)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "fx_exclusion_removed",
                &row.account_code,
                &format!("{} {}", row.currency, row.fc_excluded),
            )
            .await?;
            Ok::<_, AppError>(())
        })
    }

    pub(crate) async fn reval_settings(&self, _actor: &Actor) -> Result<FxRevalSettings, AppError> {
        let mut r = self.read().await?;
        Ok(FxRevalSettings {
            mode: reval_mode(&mut r).await?,
        })
    }

    pub(crate) async fn save_reval_settings(
        &self,
        actor: &Actor,
        input: &FxRevalSettings,
    ) -> Result<FxRevalSettings, AppError> {
        if !matches!(input.mode.as_str(), "net" | "direct") {
            return Err(AppError::bad_request(
                "invalid_input",
                "Cách ghi phải là bù trừ hoặc ghi gộp.",
            ));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let old = reval_mode(c).await?;
            sqlx::query("UPDATE accounting_settings SET fx_reval_mode = ?1 WHERE id = 1")
                .bind(&input.mode)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            if old != input.mode {
                audit::append(
                    c,
                    &actor.username,
                    "fx_reval_mode_changed",
                    "",
                    &format!("{old} -> {}", input.mode),
                )
                .await?;
            }
            Ok::<_, AppError>(FxRevalSettings {
                mode: input.mode.clone(),
            })
        })
    }
}
