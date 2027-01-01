use super::*;

impl ClosingRead for Db {
    async fn verify_books(&self) -> Result<VerifyReport, AppError> {
        self.verify().await
    }
    async fn fx_pending(&self, date: Date) -> Result<(usize, i64, i64), AppError> {
        self.fx_lines_pending(date).await
    }
    async fn fx_skipped_notes(&self, date: Date) -> Result<Vec<String>, AppError> {
        Ok(self
            .fx_skipped_on(date)
            .await?
            .into_iter()
            .map(|s| {
                let object = s.object_code.map_or_else(String::new, |o| format!(" {o}"));
                format!(
                    "{}{object} ({}): không đánh giá lại theo phiếu {}, lý do: {}",
                    s.account_code, s.currency, s.doc_no, s.reason
                )
            })
            .collect())
    }
    async fn closing_pending(&self, from: Date, to: Date) -> Result<usize, AppError> {
        self.closing_lines_pending(from, to).await
    }
    async fn close_facts(&self, from: Date, to: Date) -> Result<CloseFacts, AppError> {
        let me = Actor::new(
            vab_domain::UserId::from_uuid(uuid::Uuid::nil()),
            "",
            false,
            false,
            std::collections::HashMap::new(),
        );
        let mut out = CloseFacts::default();
        let day = format_date(to);
        let first = format_date(from);
        let month = first.get(..7).unwrap_or_default().to_owned();
        out.uses_stock = {
            let mut r = self.read().await?;
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM stock_move)")
                .fetch_one(&mut *r)
                .await
                .map_err(db)?
        };
        if out.uses_stock {
            out.stock_gaps = self
                .stock_reconciliation(&me, to)
                .await?
                .into_iter()
                .filter(|r| r.difference != 0)
                .map(|r| StockGap {
                    account: r.account,
                    stock: r.sub_ledger,
                    ledger: r.ledger,
                })
                .collect();
        }
        out.undepreciated = self
            .assets_run_preview(&me, &month)
            .await?
            .lines
            .into_iter()
            .map(|l| (l.code, l.amount))
            .collect();
        let mut r = self.read().await?;
        let c = &mut *r;
        out.uncosted = sqlx::query_as::<_, (String, String, String, String)>(
            "SELECT COALESCE(v.voucher_no, ''), m.move_date, i.code, m.kind FROM stock_move m \
             JOIN stock_item i ON i.id = m.item_id LEFT JOIN voucher v ON v.id = m.voucher_id \
             WHERE m.kind IN ('issue', 'transfer_out') AND m.amount IS NULL AND m.move_date <= ?1 \
             ORDER BY m.move_date, m.id",
        )
        .bind(&day)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?
        .into_iter()
        .map(|(voucher_no, date, item, kind)| UncostedMove {
            voucher_no,
            date,
            item,
            kind,
        })
        .collect();
        out.fx_rate_days = sqlx::query_as(
            "SELECT x.cur, COALESCE((SELECT c.rate_date FROM fx_closing_rate c WHERE c.currency = x.cur AND c.rate_date = ?1 LIMIT 1), \
                    (SELECT MAX(q.rate_date) FROM exchange_rate q WHERE q.currency = x.cur AND q.rate_date <= ?1)) \
             FROM (SELECT l.fc_currency AS cur, l.account_id, SUM(CASE l.side WHEN 'D' THEN l.fc_original ELSE -l.fc_original END) AS n \
                   FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id \
                   WHERE e.voided = 0 AND e.posting_date <= ?1 AND l.fc_currency IS NOT NULL \
                   GROUP BY l.fc_currency, l.account_id HAVING n <> 0) x GROUP BY x.cur ORDER BY x.cur",
        )
        .bind(&day)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        out.on_suspense = sqlx::query_as(
            "SELECT v.voucher_no, v.posting_date, f.detail FROM voucher_flag f JOIN voucher v ON v.id = f.voucher_id \
             WHERE f.kind = 'pending_account' AND v.status = 'posted' AND v.posting_date <= ?1 \
             ORDER BY v.posting_date, v.voucher_no",
        )
        .bind(&day)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        out.opening_gap = sqlx::query_scalar(
            "SELECT COALESCE(SUM(l.amount), 0) FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id \
             WHERE e.kind = 'opening' AND e.voided = 0 AND l.memo = ?1",
        )
        .bind(crate::closing_ops::BALANCING_MEMO)
        .fetch_one(&mut *c)
        .await
        .map_err(db)?;
        (out.unpaid_staff, out.payroll_draft) = sqlx::query_as(
            "SELECT (SELECT COUNT(*) FROM employee WHERE base_salary > 0 AND start_date <= ?1 \
                     AND (end_date IS NULL OR end_date >= ?2) \
                     AND NOT EXISTS (SELECT 1 FROM payroll_run WHERE month = ?3 AND status = 'posted')), \
                    EXISTS (SELECT 1 FROM payroll_run WHERE month = ?3 AND status = 'draft')",
        )
        .bind(&day)
        .bind(&first)
        .bind(&month)
        .fetch_one(&mut *c)
        .await
        .map_err(db)?;
        drop(r);
        for p in self.periods_unchecked().await? {
            if p.end < from && !p.locked {
                out.open_before.push(format_date(p.start));
            } else if p.start > to && p.locked {
                out.locked_after.push(format_date(p.start));
            }
        }
        Ok(out)
    }
    async fn period_and_year(&self, period: PeriodId) -> Result<(Period, FiscalYear), AppError> {
        let p = self
            .periods_unchecked()
            .await?
            .into_iter()
            .find(|p| p.id == period)
            .ok_or_else(|| AppError::not_found("kỳ kế toán"))?;
        let fy = self
            .years_unchecked()
            .await?
            .into_iter()
            .find(|y| y.id == p.fiscal_year_id)
            .ok_or_else(|| AppError::not_found("năm tài chính"))?;
        Ok((p, fy))
    }
}
