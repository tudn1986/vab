use super::*;
use time::Date;

fn memo_or_default(memo: &str, date: Date) -> String {
    match memo.trim() {
        "" => format!("Đánh giá lại ngoại tệ ngày {}", crate::fx_reval::dmy(date)),
        m => m.to_owned(),
    }
}

impl crate::Db {
    pub(crate) async fn plan(
        &self,
        actor: &Actor,
        input: &FxDocInput,
    ) -> Result<FxPlanView, AppError> {
        let date = input_date(&input.reval_date)?;
        let mut r = self.read().await?;
        let computed = compute(&mut r, date, &input.rates, &input.skips, false).await?;
        plan_view(&mut r, actor, &computed, input.doc_id.as_deref()).await
    }

    pub(crate) async fn get_doc(&self, actor: &Actor, id: &str) -> Result<FxDocView, AppError> {
        let mut r = self.read().await?;
        doc_view(&mut r, actor, id).await
    }

    pub(crate) async fn create_doc(
        &self,
        actor: &Actor,
        input: &FxDocInput,
    ) -> Result<FxDocView, AppError> {
        let date = input_date(&input.reval_date)?;
        let id = in_tx!(self, |tx| {
            let c = tx.c();
            let computed = compute(c, date, &input.rates, &input.skips, false).await?;
            if computed.book.items.is_empty() {
                return Err(nothing("Không có số dư ngoại tệ tại ngày này."));
            }
            let (id, _) = insert_doc(
                c,
                actor,
                &computed,
                &memo_or_default(&input.memo, date),
                input.skip_reason.trim(),
            )
            .await?;
            if actor.has(Function::Currencies, Action::EDIT) {
                write_closing_rates(c, actor, &computed, true).await?;
            }
            Ok::<_, AppError>(
                Uuid::from_slice(&id)
                    .map_err(AppError::internal)?
                    .to_string(),
            )
        })?;
        self.get_doc(actor, &id).await
    }

    pub(crate) async fn update_doc(
        &self,
        actor: &Actor,
        id: &str,
        input: &FxDocInput,
    ) -> Result<FxDocView, AppError> {
        let date = input_date(&input.reval_date)?;
        in_tx!(self, |tx| {
            let c = tx.c();
            let doc = find_doc(c, id).await?;
            let run = live_run(c, &doc.id).await?;
            if doc.status(run.as_ref()) == "posted" {
                return Err(posted_doc());
            }
            check_version(&doc, input.version)?;
            if doc.posted {
                unpost_doc_row(c, actor, &doc.id).await?;
            }
            let computed = compute(c, date, &input.rates, &input.skips, false).await?;
            sqlx::query(
                "UPDATE fx_reval_doc SET reval_date = ?2, memo = ?3, skip_reason = ?4, version = ?5, updated_by = ?6, \
                 updated_at = ?7 WHERE id = ?1",
            )
            .bind(&doc.id)
            .bind(d2s(date))
            .bind(memo_or_default(&input.memo, date))
            .bind(input.skip_reason.trim())
            .bind(doc.version + 1)
            .bind(actor.user_id.blob())
            .bind(t2s(now()))
            .execute(&mut *c)
            .await
            .map_err(db)?;
            write_grid(c, &doc.id, &computed).await?;
            if actor.has(Function::Currencies, Action::EDIT) {
                write_closing_rates(c, actor, &computed, true).await?;
            }
            audit::append(c, &actor.username, "fx_reval_doc_saved", &doc.doc_no, "").await?;
            Ok::<_, AppError>(())
        })?;
        self.get_doc(actor, id).await
    }

    pub(crate) async fn delete_doc(&self, actor: &Actor, id: &str) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let doc = find_doc(c, id).await?;
            if doc.posted {
                return Err(posted_doc());
            }
            if doc.ever_posted {
                return Err(AppError::conflict(
                    "fx_doc_used",
                    "Phiếu đã từng ghi sổ nên không xóa được, để giữ số phiếu và lịch sử.",
                ));
            }
            for sql in [
                "DELETE FROM fx_reval_rate WHERE doc_id = ?1",
                "DELETE FROM fx_reval_skip WHERE doc_id = ?1",
                "DELETE FROM fx_reval_doc WHERE id = ?1",
            ] {
                sqlx::query(sql)
                    .bind(&doc.id)
                    .execute(&mut *c)
                    .await
                    .map_err(db)?;
            }
            audit::append(c, &actor.username, "fx_reval_doc_deleted", &doc.doc_no, "").await?;
            Ok::<_, AppError>(())
        })
    }

    pub(crate) async fn post_doc(
        &self,
        actor: &Actor,
        id: &str,
        input: &FxPostInput,
    ) -> Result<FxDocView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let doc = find_doc(c, id).await?;
            let run = live_run(c, &doc.id).await?;
            if doc.status(run.as_ref()) == "posted" {
                return Err(nothing("Phiếu đã ghi sổ rồi."));
            }
            check_version(&doc, Some(input.version))?;
            if doc.posted {
                unpost_doc_row(c, actor, &doc.id).await?;
            }
            let computed = compute_doc(c, &doc).await?;
            if computed.exclusion_invalid() {
                return Err(AppError::new(
                    ErrorKind::Invariant,
                    "fx_exclusion_invalid",
                    "Phần khai không đánh giá lại lớn hơn số còn nợ. Hãy khai lại.",
                ));
            }
            let need = computed.need_rate();
            if !need.is_empty() {
                return Err(rate_missing(&need, doc.date));
            }
            let keys = computed.selected_keys();
            if keys.is_empty() {
                return Err(nothing("Chưa chọn khoản nào."));
            }
            if let Some(d) = blocker(posted_after(c, doc.date, i64::MAX).await?, &keys) {
                return Err(later_error(d, "ghi")?);
            }
            load::ensure_period_open(c, doc.date).await?;
            if computed.hash() != input.plan_hash {
                let plan = plan_view(c, actor, &computed, Some(id)).await?;
                return Err(AppError::conflict(
                    "fx_plan_changed",
                    "Số liệu vừa thay đổi sau khi bạn xem. Hãy kiểm lại bảng rồi ghi.",
                )
                .with_details(serde_json::json!({ "plan": plan })));
            }
            if computed.adjustments().is_empty() {
                return Err(nothing("Không có chênh lệch cần ghi."));
            }
            if computed.totals()?.skipped > 0 && doc.skip_reason.trim().is_empty() {
                return Err(AppError::new(
                    ErrorKind::Invariant,
                    "fx_skip_reason_required",
                    "Có khoản không đánh giá lại: hãy ghi lý do, cất phiếu rồi ghi sổ.",
                ));
            }
            write_closing_rates(c, actor, &computed, false).await?;
            write_grid(c, &doc.id, &computed).await?;
            let mode = computed.book.mode.clone();
            post_run(c, actor, &doc.id, &doc.doc_no, &computed, &mode, false).await?;
            Ok::<_, AppError>(())
        })?;
        self.get_doc(actor, id).await
    }

    pub(crate) async fn unpost_doc(
        &self,
        actor: &Actor,
        id: &str,
        reason: &str,
    ) -> Result<FxDocView, AppError> {
        let reason = reason.trim();
        if reason.is_empty() {
            return Err(AppError::bad_request(
                "reason_required",
                "Hãy nhập lý do bỏ ghi.",
            ));
        }
        let names = ("fx_revalue_cancel", "fx-revalue-cancel");
        if let Some(no) = id.strip_prefix(LEGACY) {
            let mut before = self.get_doc(actor, id).await?;
            in_tx!(self, |tx| {
                let c = tx.c();
                let old = old_entry(c, no).await?;
                let keys = old_keys(c, old.id).await?;
                if let Some(d) = blocker(posted_after(c, old.date, old.entry_no).await?, &keys) {
                    return Err(later_error(d, "bỏ ghi")?);
                }
                let reversal = cancel_entry(c, actor, old.id, names, reason).await?;
                audit::append(
                    c,
                    &actor.username,
                    "fx_revaluation_cancelled",
                    &d2s(old.date),
                    &format!(
                        "hủy bút toán {}, bút toán đảo {reversal}; lý do: {reason}",
                        old.entry_no
                    ),
                )
                .await?;
                Ok::<_, AppError>(())
            })?;
            before.status = "unposted".into();
            before.can_unpost = false;
            return Ok(before);
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let doc = find_doc(c, id).await?;
            let Some(run) = live_run(c, &doc.id).await?.filter(|_| doc.posted) else {
                return Err(nothing("Phiếu chưa ghi sổ."));
            };
            let keys = run_keys(c, &run.id).await?;
            if let Some(d) = blocker(posted_after(c, doc.date, run.entry_no).await?, &keys) {
                return Err(later_error(d, "bỏ ghi")?);
            }
            let reversal = cancel_entry(c, actor, run.entry_id, names, reason).await?;
            unpost_doc_row(c, actor, &doc.id).await?;
            audit::append(
                c,
                &actor.username,
                "fx_reval_doc_unposted",
                &doc.doc_no,
                &format!(
                    "bút toán {}, bút toán đảo {reversal}; lý do: {reason}",
                    run.entry_no
                ),
            )
            .await?;
            Ok::<_, AppError>(())
        })?;
        self.get_doc(actor, id).await
    }

    pub(crate) async fn list_docs(
        &self,
        _actor: &Actor,
        filter: &FxDocFilter,
    ) -> Result<FxDocList, AppError> {
        let day = |s: &Option<String>| -> Result<Option<String>, AppError> {
            match s.as_deref().filter(|s| !s.is_empty()) {
                Some(s) => Ok(Some(d2s(input_date(s)?))),
                None => Ok(None),
            }
        };
        let (from, to) = (day(&filter.from)?, day(&filter.to)?);
        let mut r = self.read().await?;
        let c: &mut SqliteConnection = &mut r;
        let mut rows = Vec::new();
        let ids: Vec<(Vec<u8>,)> = sqlx::query_as(
            "SELECT id FROM fx_reval_doc WHERE (?1 IS NULL OR reval_date >= ?1) AND (?2 IS NULL OR reval_date <= ?2)",
        )
        .bind(&from)
        .bind(&to)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        for (id,) in ids {
            let id = Uuid::from_slice(&id)
                .map_err(AppError::internal)?
                .to_string();
            let doc = find_doc(c, &id).await?;
            let run = live_run(c, &doc.id).await?;
            let status = doc.status(run.as_ref());
            let (lines, totals, entry_no) = match run.as_ref().filter(|_| status == "posted") {
                Some(run) => {
                    let lines = run_lines(c, run, doc.date, &[]).await?;
                    let mut totals = line_totals(&lines);
                    (totals.gain, totals.loss) = (run.gain, run.loss);
                    (lines, totals, Some(run.entry_no))
                }
                None => {
                    let computed = compute_doc(c, &doc).await?;
                    (computed.view_lines(), computed.totals()?, None)
                }
            };
            let mut currencies: Vec<String> = lines
                .iter()
                .filter(|l| l.selected)
                .map(|l| l.currency.clone())
                .collect();
            currencies.sort();
            currencies.dedup();
            rows.push(FxDocRow {
                id,
                doc_no: doc.doc_no,
                reval_date: d2s(doc.date),
                memo: doc.memo,
                status: status.to_owned(),
                currencies,
                selected: totals.selected,
                selectable: totals.selectable,
                gain: totals.gain,
                loss: totals.loss,
                net: totals.gain - totals.loss,
                entry_no,
                version: doc.version,
                legacy: false,
                missing_rate: !totals.need_rate.is_empty(),
            });
        }
        let old: Vec<(i64,)> = sqlx::query_as(
            "SELECT entry_no FROM ledger_entry e WHERE source = 'fx_revalue' AND voided = 0 \
             AND NOT EXISTS (SELECT 1 FROM fx_reval_run r WHERE r.entry_id = e.id) \
             AND (?1 IS NULL OR posting_date >= ?1) AND (?2 IS NULL OR posting_date <= ?2)",
        )
        .bind(&from)
        .bind(&to)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        for (no,) in old {
            let entry = old_entry(c, &no.to_string()).await?;
            let lines = old_lines(c, entry.id).await?;
            let totals = line_totals(&lines);
            let mut currencies: Vec<String> = lines.iter().map(|l| l.currency.clone()).collect();
            currencies.sort();
            currencies.dedup();
            rows.push(FxDocRow {
                id: format!("{LEGACY}{no}"),
                doc_no: format!("Bản cũ {no}"),
                reval_date: d2s(entry.date),
                memo: "Lần đánh giá ghi trước khi có phiếu".into(),
                status: "posted".into(),
                currencies,
                selected: totals.selected,
                selectable: totals.selectable,
                gain: totals.gain,
                loss: totals.loss,
                net: totals.net,
                entry_no: Some(no),
                version: 0,
                legacy: true,
                missing_rate: false,
            });
        }
        if let Some(q) = filter.q.as_deref().map(str::trim).filter(|q| !q.is_empty()) {
            let q = q.to_lowercase();
            rows.retain(|r| {
                [&r.doc_no, &r.memo, &r.currencies.join(" ")]
                    .iter()
                    .any(|s| s.to_lowercase().contains(&q))
            });
        }
        rows.sort_by(|a, b| (&b.reval_date, &b.doc_no).cmp(&(&a.reval_date, &a.doc_no)));
        let count = |s: &str| {
            i64::try_from(rows.iter().filter(|r| r.status == s).count()).unwrap_or_default()
        };
        let mut list = FxDocList {
            all: i64::try_from(rows.len()).unwrap_or_default(),
            draft: count("draft"),
            unposted: count("unposted"),
            posted: count("posted"),
            mode: reval_mode(c).await?,
            foreign_enabled: load::settings(c).await?.foreign_enabled,
            ..FxDocList::default()
        };
        if let Some(s) = filter.status.as_deref().filter(|s| !s.is_empty()) {
            rows.retain(|r| r.status == s);
        }
        for r in rows.iter().filter(|r| r.status == "posted") {
            list.posted_gain += r.gain;
            list.posted_loss += r.loss;
        }
        list.rows = rows;
        Ok(list)
    }
}
