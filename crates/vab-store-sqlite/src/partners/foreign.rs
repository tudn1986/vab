use super::*;
use vab_app::partners::PartnerFc;
use vab_domain::CurrencyCode;

pub(super) fn currency_code(currency: &str) -> Result<String, AppError> {
    Ok(CurrencyCode::new(currency.trim().to_uppercase().as_str())?.to_string())
}

pub(super) async fn due_items(
    c: &mut sqlx::SqliteConnection,
    pattern: &str,
    side: &'static str,
    as_of: Date,
    currency: &str,
) -> Result<
    (
        Vec<(String, String, Vec<vab_domain::aging::DueItem>)>,
        BTreeMap<String, i64>,
    ),
    AppError,
> {
    let terms = due::terms(c).await?;
    let mut by: BTreeMap<String, Vec<vab_domain::aging::DueItem>> = BTreeMap::new();
    let mut originals: BTreeMap<String, i64> = BTreeMap::new();
    for (raise, d) in offset::docs(c, pattern, "", &d2s(as_of), Some(side)).await? {
        if d.currency.as_deref() != Some(currency) {
            continue;
        }
        let fc = d.open_original.unwrap_or(0);
        if d.open == 0 && fc == 0 {
            continue;
        }
        let date = s2d(&d.date)?;
        let days = terms.days(&d.object_code);
        let due = if d.due_date.is_empty() {
            date.checked_add(time::Duration::days(days)).unwrap_or(date)
        } else {
            s2d(&d.due_date)?
        };
        let sign = if raise { 1 } else { -1 };
        *originals.entry(d.object_code.clone()).or_default() += sign * fc;
        by.entry(d.object_code)
            .or_default()
            .push(vab_domain::aging::DueItem {
                date,
                due,
                amount: sign * d.open,
            });
    }
    let mut out = Vec::with_capacity(by.len());
    for (code, mut items) in by {
        items.sort_by_key(|i| i.date);
        let name: Option<String> =
            sqlx::query_scalar("SELECT name FROM accounting_object WHERE code = ?1")
                .bind(&code)
                .fetch_optional(&mut *c)
                .await
                .map_err(db)?;
        out.push((code, name.unwrap_or_default(), items));
    }
    Ok((out, originals))
}

impl Db {
    pub async fn partner_balances_fc(
        &self,
        actor: &Actor,
        account: &str,
        from: Date,
        to: Date,
        currency: &str,
    ) -> Result<PartnerBalances, AppError> {
        if !actor.has(Function::DebtReports, Action::USE) {
            return Err(AppError::forbidden());
        }
        if from > to {
            return Err(AppError::bad_request(
                "invalid_input",
                "Từ ngày phải trước hoặc bằng đến ngày.",
            ));
        }
        pay_guard(actor, account)?;
        let currency = currency_code(currency)?;
        let pattern = like(account)?;
        let snap = self.ledger_snapshot().await?;
        let mut tx = snap.tx.lock().await;
        let r: &mut sqlx::SqliteConnection = &mut tx;
        let rows = sqlx::query(
            "SELECT COALESCE(o.code, '') AS ocode, COALESCE(o.name, '') AS oname, COALESCE(o.kind, '') AS okind, \
             COALESCE(SUM(CASE WHEN e.kind = 'opening' OR e.posting_date < ?2 THEN CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END ELSE 0 END), 0) AS opening, \
             COALESCE(SUM(CASE WHEN e.kind <> 'opening' AND e.posting_date >= ?2 AND l.side = 'D' THEN l.amount ELSE 0 END), 0) AS debit, \
             COALESCE(SUM(CASE WHEN e.kind <> 'opening' AND e.posting_date >= ?2 AND l.side = 'C' THEN l.amount ELSE 0 END), 0) AS credit, \
             COALESCE(SUM(CASE WHEN e.kind = 'opening' OR e.posting_date < ?2 THEN CASE l.side WHEN 'D' THEN l.fc_original ELSE -l.fc_original END ELSE 0 END), 0) AS opening_fc, \
             COALESCE(SUM(CASE WHEN e.kind <> 'opening' AND e.posting_date >= ?2 AND l.side = 'D' THEN l.fc_original ELSE 0 END), 0) AS debit_fc, \
             COALESCE(SUM(CASE WHEN e.kind <> 'opening' AND e.posting_date >= ?2 AND l.side = 'C' THEN l.fc_original ELSE 0 END), 0) AS credit_fc \
             FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
             LEFT JOIN accounting_object o ON o.id = l.object_id \
             WHERE a.code LIKE ?1 AND e.posting_date <= ?3 AND e.voided = 0 AND l.fc_currency = ?4 \
             GROUP BY o.id, o.code, o.name, o.kind ORDER BY ocode",
        )
        .bind(&pattern)
        .bind(d2s(from))
        .bind(d2s(to))
        .bind(&currency)
        .fetch_all(&mut *r)
        .await
        .map_err(db)?;
        let mut out = Vec::new();
        let mut total = row_of(String::new(), "Cộng".into(), String::new(), 0, 0, 0);
        let (mut open_net, mut close_net) = (0i64, 0i64);
        let mut total_fc = PartnerFc::default();
        for x in &rows {
            let opening: i64 = col(x, "opening")?;
            let debit: i64 = col(x, "debit")?;
            let credit: i64 = col(x, "credit")?;
            let fc = PartnerFc {
                opening: col(x, "opening_fc")?,
                debit: col(x, "debit_fc")?,
                credit: col(x, "credit_fc")?,
                closing: 0,
            };
            let fc = PartnerFc {
                closing: fc.opening + fc.debit - fc.credit,
                ..fc
            };
            open_net += opening;
            close_net += opening + debit - credit;
            total_fc.opening += fc.opening;
            total_fc.debit += fc.debit;
            total_fc.credit += fc.credit;
            total_fc.closing += fc.closing;
            let mut row = row_of(
                col(x, "ocode")?,
                col(x, "oname")?,
                col(x, "okind")?,
                opening,
                debit,
                credit,
            );
            row.fc = Some(fc);
            add_into(&mut total, &row);
            out.push(row);
        }
        (total.opening_debit, total.opening_credit) = split(open_net);
        (total.closing_debit, total.closing_credit) = split(close_net);
        total.fc = Some(total_fc);
        Ok(PartnerBalances {
            account: account.trim().to_owned(),
            from: d2s(from),
            to: d2s(to),
            rows: out,
            total,
            group_by: String::new(),
        })
    }
}

fn row_of(
    object_code: String,
    object_name: String,
    object_kind: String,
    opening: i64,
    debit: i64,
    credit: i64,
) -> PartnerBalanceRow {
    let (opening_debit, opening_credit) = split(opening);
    let (closing_debit, closing_credit) = split(opening + debit - credit);
    PartnerBalanceRow {
        object_code,
        object_name,
        object_kind,
        opening_debit,
        opening_credit,
        debit,
        credit,
        closing_debit,
        closing_credit,
        group_code: String::new(),
        group_name: String::new(),
        fc: None,
    }
}
