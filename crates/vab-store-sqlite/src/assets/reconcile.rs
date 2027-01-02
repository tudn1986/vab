use super::*;

impl Db {
    pub(crate) async fn assets_reconciliation(
        &self,
        _actor: &Actor,
        as_of: Date,
    ) -> Result<Vec<AssetReconciliationRow>, AppError> {
        let mut r = self.read().await?;
        let rows = sqlx::query(crate::sqlsafe::sql(&[SELECT, " ORDER BY code"]))
            .fetch_all(&mut *r)
            .await
            .map_err(db)?;
        let runs: Vec<(i64, String, i64)> =
            sqlx::query_as("SELECT r.asset_id, v.posting_date, r.amount FROM asset_run r JOIN voucher v ON v.id = r.voucher_id")
                .fetch_all(&mut *r)
                .await
                .map_err(db)?;
        let mut booked: HashMap<i64, i64> = HashMap::new();
        for (id, m, a) in runs {
            if s2d(&m)? <= as_of {
                *booked.entry(id).or_default() += a;
            }
        }
        let mut cards: BTreeMap<String, (i64, bool, bool)> = BTreeMap::new();
        let later: HashMap<i64, i64> = sqlx::query_as::<_, (i64, i64)>(
            "SELECT asset_id, SUM(added_cost) FROM asset_upgrade WHERE upgrade_date > ?1 GROUP BY asset_id",
        )
        .bind(d2s(as_of))
        .fetch_all(&mut *r)
        .await
        .map_err(db)?
        .into_iter()
        .collect();
        let later_reval: HashMap<i64, (i64, i64)> = sqlx::query_as::<_, (i64, i64, i64)>(
            "SELECT asset_id, SUM(new_cost - old_cost), SUM(new_accumulated - old_accumulated) FROM asset_revalue \
             WHERE revalue_date > ?1 GROUP BY asset_id",
        )
        .bind(d2s(as_of))
        .fetch_all(&mut *r)
        .await
        .map_err(db)?
        .into_iter()
        .map(|(id, dc, da)| (id, (dc, da)))
        .collect();
        let increased: HashMap<i64, String> =
            sqlx::query_as::<_, (i64, String)>("SELECT asset_id, date FROM asset_increase")
                .fetch_all(&mut *r)
                .await
                .map_err(db)?
                .into_iter()
                .collect();
        for row in &rows {
            let card = card_of(row)?;
            if increased.get(&card.id).unwrap_or(&card.in_service) > &d2s(as_of) {
                continue;
            }
            if card
                .disposed_on
                .as_deref()
                .is_some_and(|d| d <= d2s(as_of).as_str())
            {
                continue;
            }
            let (later_cost, later_acc) = later_reval.get(&card.id).copied().unwrap_or((0, 0));
            let acc = card.before + booked.get(&card.id).copied().unwrap_or(0) - later_acc;
            let e = cards.entry(card.cost_account.clone()).or_default();
            e.0 += card.cost - later.get(&card.id).copied().unwrap_or(0) - later_cost;
            e.1 = true;
            let e = cards.entry(card.credit_account.clone()).or_default();
            e.0 -= acc;
            e.2 = true;
        }
        let mut out = Vec::new();
        for (account, (signed, is_cost, is_credit)) in cards {
            let ledger: i64 = sqlx::query_scalar(
                "SELECT COALESCE(SUM(CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END), 0) \
                 FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
                 WHERE e.voided = 0 AND e.posting_date <= ?2 AND a.code = ?1",
            )
            .bind(&account)
            .bind(d2s(as_of))
            .fetch_one(&mut *r)
            .await
            .map_err(db)?;
            let (role, sign) = match (is_cost, is_credit) {
                (true, false) => ("cost", 1),
                (false, true) => ("accumulated", -1),
                _ => ("remaining", 1),
            };
            out.push(AssetReconciliationRow {
                account,
                role: role.into(),
                ledger: ledger * sign,
                cards: signed * sign,
                difference: (ledger - signed) * sign,
            });
        }
        Ok(out)
    }
}
