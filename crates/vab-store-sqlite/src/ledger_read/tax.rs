use super::*;

impl TaxRead for LedgerSnapshot {
    async fn invoice_rows(
        &self,
        direction: &str,
        from: Date,
        to: Date,
    ) -> Result<Vec<InvoiceRecord>, AppError> {
        let mut tx = self.tx.lock().await;
        let rows = sqlx::query(
            "SELECT v.posting_date AS pd, v.voucher_no AS vno, v.id AS vid, MIN(g.invoice_date) AS idate, g.form_no AS form_no, g.series AS series, \
             g.number AS number, g.party_tax_code AS mst, MIN(g.party_name) AS pname, COALESCE(MIN(g.vat_code), '') AS vcode, \
             SUM(g.amount) AS base, \
             (SELECT COALESCE(SUM(x.amount), 0) FROM invoice_line x WHERE x.voucher_id = g.voucher_id AND x.tax_group = g.tax_group AND x.role = 'vat') AS vat \
             FROM invoice_line g JOIN voucher v ON v.id = g.voucher_id \
             WHERE g.role = 'goods' AND g.direction = ?1 AND v.status = 'posted' AND v.reversed_by IS NULL AND v.posting_date BETWEEN ?2 AND ?3 \
             GROUP BY g.voucher_id, g.tax_group, g.form_no, g.series, g.number, g.party_tax_code \
             ORDER BY v.posting_date, v.voucher_no, g.number",
        )
        .bind(direction)
        .bind(format_date(from))
        .bind(format_date(to))
        .fetch_all(&mut **tx)
        .await
        .map_err(db)?;
        let mut out = rows
            .iter()
            .map(|r| {
                Ok(InvoiceRecord {
                    posting_date: col(r, "pd")?,
                    voucher_no: col(r, "vno")?,
                    voucher_id: vid(r)?,
                    invoice_date: col(r, "idate")?,
                    form_no: col(r, "form_no")?,
                    series: col(r, "series")?,
                    number: col(r, "number")?,
                    party_tax_code: col(r, "mst")?,
                    party_name: col(r, "pname")?,
                    vat_code: col(r, "vcode")?,
                    base: col(r, "base")?,
                    vat: col(r, "vat")?,
                })
            })
            .collect::<Result<Vec<_>, AppError>>()?;
        let kinds = if direction == "output" {
            ["sale_return", "sale_discount"]
        } else {
            ["purchase_return", "purchase_discount"]
        };
        let adj = sqlx::query(
            "SELECT v.posting_date AS pd, v.voucher_no AS vno, v.id AS vid, d.doc_date AS idate, d.invoice_no AS number, \
             COALESCE(o.tax_code, '') AS mst, o.name AS pname, t.vat_code AS vcode, -t.base AS base, -t.vat AS vat \
             FROM trade_adjust_tax t JOIN trade_adjust_doc d ON d.voucher_id = t.voucher_id \
             JOIN voucher v ON v.id = d.voucher_id JOIN accounting_object o ON o.id = d.partner_id \
             WHERE d.kind IN (?1, ?2) AND v.status = 'posted' AND v.reversed_by IS NULL \
             AND v.posting_date BETWEEN ?3 AND ?4",
        )
        .bind(kinds[0])
        .bind(kinds[1])
        .bind(format_date(from))
        .bind(format_date(to))
        .fetch_all(&mut **tx)
        .await
        .map_err(db)?;
        for r in &adj {
            let raw: String = col(r, "number")?;
            let parts: Vec<&str> = raw.split_whitespace().collect();
            let (form_no, series, number) = match parts.as_slice() {
                [f, s, n] => ((*f).to_owned(), (*s).to_owned(), (*n).to_owned()),
                [s, n] => (String::new(), (*s).to_owned(), (*n).to_owned()),
                _ => (String::new(), String::new(), raw.trim().to_owned()),
            };
            out.push(InvoiceRecord {
                posting_date: col(r, "pd")?,
                voucher_no: col(r, "vno")?,
                voucher_id: vid(r)?,
                invoice_date: col(r, "idate")?,
                form_no,
                series,
                number,
                party_tax_code: col(r, "mst")?,
                party_name: col(r, "pname")?,
                vat_code: col(r, "vcode")?,
                base: col(r, "base")?,
                vat: col(r, "vat")?,
            });
        }
        if !adj.is_empty() {
            out.sort_by(|a, b| {
                (&a.posting_date, &a.voucher_no, &a.number).cmp(&(
                    &b.posting_date,
                    &b.voucher_no,
                    &b.number,
                ))
            });
        }
        Ok(out)
    }

    async fn vat_ledger_net(&self, prefix: &str, from: Date, to: Date) -> Result<i64, AppError> {
        let mut tx = self.tx.lock().await;
        let sql = crate::sqlsafe::sql(&[
            "SELECT COALESCE(SUM(",
            SIGNED,
            "), 0) FROM ledger_line l \
             JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
             LEFT JOIN account ca ON ca.id = l.contra_account_id \
             WHERE a.code LIKE ?1 AND e.voided = 0 AND e.kind IN ('normal', 'reversal') AND e.posting_date BETWEEN ?2 AND ?3 \
             AND NOT (a.code LIKE '133%' AND COALESCE(ca.code, '') LIKE '33311%') \
             AND NOT (a.code LIKE '33311%' AND COALESCE(ca.code, '') LIKE '133%') \
             AND a.code NOT LIKE '33312%'",
        ]);
        sqlx::query_scalar(sql)
            .bind(like(prefix))
            .bind(format_date(from))
            .bind(format_date(to))
            .fetch_one(&mut **tx)
            .await
            .map_err(db)
    }

    async fn s61_opening(&self, from: Date, to: Date) -> Result<i64, AppError> {
        let mut tx = self.tx.lock().await;
        sqlx::query_scalar(
            "SELECT COALESCE(SUM(CASE l.side WHEN 'C' THEN l.amount ELSE -l.amount END), 0) FROM ledger_line l \
             JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
             WHERE a.code LIKE '3331%' AND e.voided = 0 AND (e.kind = 'opening' OR e.posting_date < ?1) AND e.posting_date <= ?2",
        )
        .bind(format_date(from))
        .bind(format_date(to))
        .fetch_one(&mut **tx)
        .await
        .map_err(db)
    }

    async fn s61_payments(&self, from: Date, to: Date) -> Result<Vec<VatPayment>, AppError> {
        let mut tx = self.tx.lock().await;
        let rows = sqlx::query(
            "SELECT e.posting_date AS d, COALESCE(v.voucher_no, e.voucher_no, '') AS vno, e.voucher_id AS vid, v.voucher_type AS vtype, l.memo AS memo, l.amount AS amount FROM ledger_line l \
             JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id LEFT JOIN account ca ON ca.id = l.contra_account_id \
             LEFT JOIN voucher v ON v.id = e.voucher_id \
             WHERE a.code LIKE '3331%' AND l.side = 'D' AND (ca.code LIKE '111%' OR ca.code LIKE '112%') AND e.voided = 0 \
             AND e.kind IN ('normal','reversal') AND e.posting_date BETWEEN ?1 AND ?2 ORDER BY e.posting_date, e.entry_no",
        )
        .bind(format_date(from))
        .bind(format_date(to))
        .fetch_all(&mut **tx)
        .await
        .map_err(db)?;
        rows.iter()
            .map(|p| {
                Ok(VatPayment {
                    date: col(p, "d")?,
                    voucher_no: col(p, "vno")?,
                    voucher_id: vid(p)?,
                    voucher_type: col(p, "vtype")?,
                    memo: col(p, "memo")?,
                    amount: col(p, "amount")?,
                })
            })
            .collect()
    }

    async fn vat_by_rate(&self, from: Date, to: Date) -> Result<Vec<VatLine>, AppError> {
        let mut tx = self.tx.lock().await;
        let rows: Vec<(String, String, i64, i64)> = sqlx::query_as(
            "SELECT t.direction, t.code, SUM(t.base), SUM(t.vat) FROM ( \
               SELECT g.direction AS direction, COALESCE(MIN(g.vat_code), '') AS code, SUM(g.amount) AS base, \
                 (SELECT COALESCE(SUM(x.amount), 0) FROM invoice_line x WHERE x.voucher_id = g.voucher_id AND x.tax_group = g.tax_group AND x.role = 'vat') AS vat \
               FROM invoice_line g JOIN voucher v ON v.id = g.voucher_id \
               WHERE g.role = 'goods' AND v.status = 'posted' AND v.reversed_by IS NULL AND v.posting_date BETWEEN ?1 AND ?2 \
               GROUP BY g.voucher_id, g.tax_group, g.direction \
             ) t GROUP BY t.direction, t.code ORDER BY t.code, t.direction",
        )
        .bind(format_date(from))
        .bind(format_date(to))
        .fetch_all(&mut **tx)
        .await
        .map_err(db)?;
        Ok(vat_lines(rows))
    }

    async fn vat_adjust_by_rate(&self, from: Date, to: Date) -> Result<Vec<VatLine>, AppError> {
        let mut tx = self.tx.lock().await;
        let rows: Vec<(String, String, i64, i64)> = sqlx::query_as(
            "SELECT d.kind, t.vat_code, SUM(t.base), SUM(t.vat) FROM trade_adjust_tax t \
             JOIN trade_adjust_doc d ON d.voucher_id = t.voucher_id JOIN voucher v ON v.id = d.voucher_id \
             WHERE v.status = 'posted' AND v.reversed_by IS NULL AND d.doc_date BETWEEN ?1 AND ?2 \
             GROUP BY d.kind, t.vat_code ORDER BY t.vat_code, d.kind",
        )
        .bind(format_date(from))
        .bind(format_date(to))
        .fetch_all(&mut **tx)
        .await
        .map_err(db)?;
        Ok(vat_lines(rows))
    }

    async fn vat_by_month(&self, from: Date, to: Date) -> Result<Vec<VatLine>, AppError> {
        let mut tx = self.tx.lock().await;
        let rows: Vec<(String, String, i64)> = sqlx::query_as(
            "SELECT t.direction, t.ym, SUM(t.vat) FROM ( \
               SELECT g.direction AS direction, substr(v.posting_date, 1, 7) AS ym, \
                 (SELECT COALESCE(SUM(x.amount), 0) FROM invoice_line x WHERE x.voucher_id = g.voucher_id AND x.tax_group = g.tax_group AND x.role = 'vat') AS vat \
               FROM invoice_line g JOIN voucher v ON v.id = g.voucher_id \
               WHERE g.role = 'goods' AND v.status = 'posted' AND v.reversed_by IS NULL AND v.posting_date BETWEEN ?1 AND ?2 \
               GROUP BY g.voucher_id, g.tax_group, g.direction \
             ) t GROUP BY t.direction, t.ym",
        )
        .bind(format_date(from))
        .bind(format_date(to))
        .fetch_all(&mut **tx)
        .await
        .map_err(db)?;
        Ok(month_lines(rows))
    }

    async fn vat_adjust_by_month(&self, from: Date, to: Date) -> Result<Vec<VatLine>, AppError> {
        let mut tx = self.tx.lock().await;
        let rows: Vec<(String, String, i64)> = sqlx::query_as(
            "SELECT d.kind, substr(d.doc_date, 1, 7), SUM(t.vat) FROM trade_adjust_tax t \
             JOIN trade_adjust_doc d ON d.voucher_id = t.voucher_id JOIN voucher v ON v.id = d.voucher_id \
             WHERE v.status = 'posted' AND v.reversed_by IS NULL AND d.doc_date BETWEEN ?1 AND ?2 \
             GROUP BY d.kind, substr(d.doc_date, 1, 7)",
        )
        .bind(format_date(from))
        .bind(format_date(to))
        .fetch_all(&mut **tx)
        .await
        .map_err(db)?;
        Ok(month_lines(rows))
    }

    async fn prefix_net(&self, prefix: &str, cutoff: NetCutoff) -> Result<i64, AppError> {
        let mut tx = self.tx.lock().await;
        let (cond, day) = match cutoff {
            NetCutoff::Before(d) => ("e.posting_date < ?2", Some(d)),
            NetCutoff::UpTo(d) => ("e.posting_date <= ?2", Some(d)),
            NetCutoff::OpeningOrBefore(d) => {
                ("(e.kind = 'opening' OR e.posting_date < ?2)", Some(d))
            }
            NetCutoff::OpeningOnly => ("e.kind = 'opening' AND ?2 = ?2", None),
        };
        let sql = crate::sqlsafe::sql(&[
            "SELECT COALESCE(SUM(",
            SIGNED,
            "), 0) FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id \
             JOIN account a ON a.id = l.account_id WHERE a.code LIKE ?1 AND e.voided = 0 AND ",
            cond,
        ]);
        sqlx::query_scalar(sql)
            .bind(like(prefix))
            .bind(day.map_or_else(String::new, format_date))
            .fetch_one(&mut **tx)
            .await
            .map_err(db)
    }

    async fn vat_filings(&self, before: Date) -> Result<VatFilings, AppError> {
        let mut tx = self.tx.lock().await;
        let rows: Vec<(i64, String, String, String, String, Option<i64>)> = sqlx::query_as(
            "SELECT t.id, t.period_from, t.period_to, t.status, t.manual, \
             (SELECT json_extract(j.value, '$.tax.amount') FROM json_each(t.snapshot, '$.rows') j \
              WHERE json_extract(j.value, '$.tax.code') = '43' LIMIT 1) \
             FROM tax_return t WHERE t.kind = 'gtgt01' AND t.period_to < ?1 ORDER BY t.period_to, t.id",
        )
        .bind(format_date(before))
        .fetch_all(&mut **tx)
        .await
        .map_err(db)?;
        let mut returns = Vec::with_capacity(rows.len());
        for (id, from, to, status, manual, carried_out) in rows {
            returns.push(SavedVatReturn {
                id,
                from: s2d(&from)?,
                to: s2d(&to)?,
                filed: status == "filed",
                manual: serde_json::from_str(&manual).map_err(AppError::internal)?,
                edits: crate::taxreturn::overrides(&mut tx, "gtgt01", &from, &to).await?,
                carried_out,
            });
        }
        let pending: Vec<(String, String)> = sqlx::query_as(
            "SELECT DISTINCT o.period_from, o.period_to FROM tax_override o \
             WHERE o.kind = 'gtgt01' AND o.period_to < ?1 AND NOT EXISTS (SELECT 1 FROM tax_return t \
               WHERE t.kind = o.kind AND t.period_from = o.period_from AND t.period_to = o.period_to) \
             ORDER BY o.period_to, o.period_from",
        )
        .bind(format_date(before))
        .fetch_all(&mut **tx)
        .await
        .map_err(db)?;
        let unsaved = pending
            .into_iter()
            .map(|(from, to)| Ok((s2d(&from)?, s2d(&to)?)))
            .collect::<Result<Vec<_>, AppError>>()?;
        let initial_period: String =
            sqlx::query_scalar("SELECT vat_period FROM accounting_settings WHERE id = 1")
                .fetch_one(&mut **tx)
                .await
                .map_err(db)?;
        Ok(VatFilings {
            returns,
            unsaved,
            initial_period,
            period_changes: crate::appsettings::changes(&mut tx).await?,
        })
    }

    async fn vat_offset_by_end(&self, from: Date, to: Date) -> Result<i64, AppError> {
        let mut tx = self.tx.lock().await;
        sqlx::query_scalar(
            "SELECT COALESCE(SUM(amount), 0) FROM vat_offset WHERE active = 1 AND to_date BETWEEN ?1 AND ?2",
        )
        .bind(format_date(from))
        .bind(format_date(to))
        .fetch_one(&mut **tx)
        .await
        .map_err(db)
    }

    async fn vat_offset_by_posting(&self, from: Date, to: Date) -> Result<i64, AppError> {
        let mut tx = self.tx.lock().await;
        sqlx::query_scalar(
            "SELECT COALESCE(SUM(o.amount), 0) FROM vat_offset o JOIN voucher v ON v.id = o.voucher_id \
             WHERE o.active = 1 AND v.posting_date BETWEEN ?1 AND ?2",
        )
        .bind(format_date(from))
        .bind(format_date(to))
        .fetch_one(&mut **tx)
        .await
        .map_err(db)
    }

    async fn pending_vouchers(
        &self,
        from: Date,
        to: Date,
    ) -> Result<Vec<PendingVoucher>, AppError> {
        let mut tx = self.tx.lock().await;
        let rows = sqlx::query(
            "SELECT voucher_type, voucher_no, status, posting_date FROM voucher \
             WHERE status IN ('draft','submitted','approved') AND posting_date BETWEEN ?1 AND ?2 \
             ORDER BY posting_date, voucher_no",
        )
        .bind(format_date(from))
        .bind(format_date(to))
        .fetch_all(&mut **tx)
        .await
        .map_err(db)?;
        rows.iter()
            .map(|r| {
                Ok(PendingVoucher {
                    voucher_type: col(r, "voucher_type")?,
                    voucher_no: col(r, "voucher_no")?,
                    status: col(r, "status")?,
                    posting_date: col(r, "posting_date")?,
                })
            })
            .collect()
    }

    async fn cash_daily(&self, to: Date) -> Result<Vec<CashDay>, AppError> {
        let mut tx = self.tx.lock().await;
        let sql = crate::sqlsafe::sql(&[
            "SELECT a.code AS code, e.posting_date AS d, SUM(",
            SIGNED,
            ") AS net \
             FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
             WHERE e.voided = 0 AND (a.code LIKE '111%' OR a.code LIKE '112%') AND e.posting_date <= ?1 \
             GROUP BY a.code, e.posting_date ORDER BY a.code, e.posting_date",
        ]);
        let rows = sqlx::query(sql)
            .bind(format_date(to))
            .fetch_all(&mut **tx)
            .await
            .map_err(db)?;
        rows.iter()
            .map(|r| {
                Ok(CashDay {
                    code: col(r, "code")?,
                    date: col(r, "d")?,
                    net: col(r, "net")?,
                })
            })
            .collect()
    }

    async fn payable_lines(&self, to: Date) -> Result<Vec<PayableLine>, AppError> {
        let mut tx = self.tx.lock().await;
        let rows = sqlx::query(
            "SELECT COALESCE(hex(l.object_id), '') AS obj, COALESCE((SELECT vv.voucher_no FROM voucher vv WHERE vv.id = e.voucher_id), e.voucher_no, '') AS vno, l.side AS side, l.amount AS amount, \
             EXISTS (SELECT 1 FROM ledger_line l2 JOIN account a2 ON a2.id = l2.account_id \
                     WHERE l2.entry_id = e.id AND a2.code LIKE '111%' AND l2.side = 'C') AS cash \
             FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
             WHERE a.code LIKE '331%' AND e.voided = 0 AND e.posting_date <= ?1 \
             ORDER BY obj, e.posting_date, e.entry_no, l.line_no",
        )
        .bind(format_date(to))
        .fetch_all(&mut **tx)
        .await
        .map_err(db)?;
        rows.iter()
            .map(|r| {
                Ok(PayableLine {
                    object: col(r, "obj")?,
                    voucher_no: col(r, "vno")?,
                    credit: col::<String>(r, "side")? == "C",
                    amount: col(r, "amount")?,
                    cash: col::<i64>(r, "cash")? != 0,
                })
            })
            .collect()
    }

    async fn direct_cash_vouchers(&self, from: Date, to: Date) -> Result<Vec<String>, AppError> {
        let mut tx = self.tx.lock().await;
        let rows = sqlx::query(
            "SELECT DISTINCT COALESCE((SELECT vv.voucher_no FROM voucher vv WHERE vv.id = e.voucher_id), e.voucher_no, '') AS vno FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id \
             JOIN account a ON a.id = l.account_id \
             WHERE a.code LIKE '111%' AND l.side = 'C' AND e.voided = 0 AND e.posting_date BETWEEN ?1 AND ?2",
        )
        .bind(format_date(from))
        .bind(format_date(to))
        .fetch_all(&mut **tx)
        .await
        .map_err(db)?;
        rows.iter().map(|r| col(r, "vno")).collect()
    }

    async fn closing_profit(&self, from: Date, to: Date) -> Result<ClosingProfit, AppError> {
        let mut tx = self.tx.lock().await;
        let r = sqlx::query(
            "SELECT COUNT(DISTINCT e.id) AS n, \
             COALESCE(SUM(CASE l.side WHEN 'C' THEN l.amount ELSE -l.amount END), 0) AS net \
             FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
             WHERE e.kind = 'closing' AND e.voided = 0 AND a.code = '4212' AND e.posting_date BETWEEN ?1 AND ?2",
        )
        .bind(format_date(from))
        .bind(format_date(to))
        .fetch_one(&mut **tx)
        .await
        .map_err(db)?;
        Ok(ClosingProfit {
            entries: col(&r, "n")?,
            net: col(&r, "net")?,
        })
    }
}
