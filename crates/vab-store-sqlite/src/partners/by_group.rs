use super::*;

const SUMS: &str = "COALESCE(SUM(CASE WHEN e.kind = 'opening' OR e.posting_date < ?2 THEN CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END ELSE 0 END), 0) AS opening, \
     COALESCE(SUM(CASE WHEN e.kind <> 'opening' AND e.posting_date >= ?2 AND l.side = 'D' THEN l.amount ELSE 0 END), 0) AS debit, \
     COALESCE(SUM(CASE WHEN e.kind <> 'opening' AND e.posting_date >= ?2 AND l.side = 'C' THEN l.amount ELSE 0 END), 0) AS credit ";
const FROM: &str = " FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
     LEFT JOIN accounting_object o ON o.id = l.object_id ";
const WHERE: &str = " WHERE a.code LIKE ?1 AND e.posting_date <= ?3 AND e.voided = 0 \
     GROUP BY o.code, o.name, o.kind, gcode, gname ORDER BY ocode, gcode";
const HEAD: &str = "SELECT COALESCE(o.code, '') AS ocode, COALESCE(o.name, '') AS oname, COALESCE(o.kind, '') AS okind, ";

impl Db {
    pub async fn partner_balances_by(
        &self,
        actor: &Actor,
        account: &str,
        from: Date,
        to: Date,
        group_by: Option<&str>,
    ) -> Result<PartnerBalances, AppError> {
        let g = group_by.map(str::trim).filter(|s| !s.is_empty());
        let Some(g) = g else {
            return self.partner_balances(actor, account, from, to).await;
        };
        if !actor.has(Function::DebtReports, Action::USE) {
            return Err(AppError::forbidden());
        }
        if from > to {
            return Err(AppError::bad_request(
                "invalid_input",
                "Từ ngày phải trước hoặc bằng đến ngày.",
            ));
        }
        let (key, join): (&'static str, &'static str) = match g {
            "order" => (
                "COALESCE(d.doc_no, '') AS gcode, COALESCE(d.memo, '') AS gname, ",
                " LEFT JOIN order_link k ON k.voucher_id = e.voucher_id LEFT JOIN order_doc d ON d.id = k.order_id ",
            ),
            "contract" => (
                "COALESCE(d.code, '') AS gcode, COALESCE(d.name, '') AS gname, ",
                " v ON v.entry_id = l.entry_id AND v.line_no = l.line_no \
                 LEFT JOIN dimension_value d ON d.id = COALESCE(l.dim_contract, v.dim_contract) ",
            ),
            "project" => (
                "COALESCE(d.code, '') AS gcode, COALESCE(d.name, '') AS gname, ",
                " LEFT JOIN dimension_value d ON d.id = l.dim_project ",
            ),
            "buyer" => (
                "COALESCE(d.code, '') AS gcode, COALESCE(d.name, '') AS gname, ",
                " LEFT JOIN trade_doc t ON t.voucher_id = e.voucher_id LEFT JOIN accounting_object d ON d.id = t.buyer_id ",
            ),
            other => {
                return Err(AppError::bad_request(
                    "invalid_input",
                    format!("group_by {other} không hợp lệ (order, contract, project hoặc buyer)."),
                ));
            }
        };
        let pattern = like(account)?;
        let snap = self.ledger_snapshot().await?;
        let mut tx = snap.tx.lock().await;
        let r: &mut sqlx::SqliteConnection = &mut tx;
        let legacy = if g == "contract" {
            [" LEFT JOIN ", crate::contracts::LEGACY_VAT]
        } else {
            ["", ""]
        };
        let sql = crate::sqlsafe::sql(&[HEAD, key, SUMS, FROM, legacy[0], legacy[1], join, WHERE]);
        let rows = sqlx::query(sql)
            .bind(&pattern)
            .bind(d2s(from))
            .bind(d2s(to))
            .fetch_all(&mut *r)
            .await
            .map_err(db)?;
        let mut out = Vec::new();
        let mut total = PartnerBalanceRow {
            object_code: String::new(),
            object_name: "Cộng".into(),
            object_kind: String::new(),
            opening_debit: 0,
            opening_credit: 0,
            debit: 0,
            credit: 0,
            closing_debit: 0,
            closing_credit: 0,
            group_code: String::new(),
            group_name: String::new(),
            fc: None,
        };
        let (mut open_net, mut close_net) = (0i64, 0i64);
        for x in &rows {
            let opening: i64 = col(x, "opening")?;
            let debit: i64 = col(x, "debit")?;
            let credit: i64 = col(x, "credit")?;
            if opening == 0 && debit == 0 && credit == 0 {
                continue;
            }
            let (od, oc) = split(opening);
            let closing = opening + debit - credit;
            let (cd, cc) = split(closing);
            open_net += opening;
            close_net += closing;
            let row = PartnerBalanceRow {
                object_code: col(x, "ocode")?,
                object_name: col(x, "oname")?,
                object_kind: col(x, "okind")?,
                opening_debit: od,
                opening_credit: oc,
                debit,
                credit,
                closing_debit: cd,
                closing_credit: cc,
                group_code: col(x, "gcode")?,
                group_name: col(x, "gname")?,
                fc: None,
            };
            add_into(&mut total, &row);
            out.push(row);
        }
        let (od, oc) = split(open_net);
        let (cd, cc) = split(close_net);
        total.opening_debit = od;
        total.opening_credit = oc;
        total.closing_debit = cd;
        total.closing_credit = cc;
        Ok(PartnerBalances {
            account: account.trim().to_owned(),
            from: d2s(from),
            to: d2s(to),
            rows: out,
            total,
            group_by: g.to_owned(),
        })
    }
}
