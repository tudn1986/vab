use super::*;

impl Db {
    pub(crate) async fn stock_card(
        &self,
        _actor: &Actor,
        item: &str,
        warehouse: Option<&str>,
    ) -> Result<Vec<StockCardLine>, AppError> {
        let mut r = self.read().await?;
        let it = any_item_by_code(&mut r, item).await?;
        let wh_id = match warehouse.map(str::trim).filter(|s| !s.is_empty()) {
            Some(code) => Some(any_warehouse_by_code(&mut r, code).await?.0),
            None => None,
        };
        let sql = crate::sqlsafe::sql(&[
            MOVE_SELECT,
            " WHERE m.item_id = ?1 AND (?2 IS NULL OR m.warehouse_id = ?2) ORDER BY m.move_date, m.id",
        ]);
        let rows = sqlx::query(sql)
            .bind(&it.id)
            .bind(wh_id.as_deref())
            .fetch_all(&mut *r)
            .await
            .map_err(db)?;
        let nos = card_voucher_numbers(&mut r, &it.id, wh_id.as_deref()).await?;
        let sides = card_entry_sides(&mut r, &it.id, wh_id.as_deref()).await?;
        let cogs: Option<String> =
            sqlx::query_scalar("SELECT cogs_account FROM stock_item WHERE id = ?1")
                .bind(&it.id)
                .fetch_optional(&mut *r)
                .await
                .map_err(db)?;
        let old: BTreeMap<i64, String> = sqlx::query_as::<_, (i64, String)>(
            "SELECT id, inventory_account_was FROM stock_move WHERE item_id = ?1 AND inventory_account_was IS NOT NULL",
        )
        .bind(&it.id)
        .fetch_all(&mut *r)
        .await
        .map_err(db)?
        .into_iter()
        .collect();
        let mut running: BTreeMap<String, Decimal> = BTreeMap::new();
        let mut out = Vec::new();
        for row in &rows {
            let m = read_move(row)?;
            let q = running.entry(m.warehouse.clone()).or_insert(Decimal::ZERO);
            if is_outflow(&m.kind) {
                *q -= m.qty;
            } else {
                *q += m.qty;
            }
            let outflow = is_outflow(&m.kind);
            let account = old.get(&m.id).unwrap_or(&m.inventory_account);
            let mut movement = m.view();
            movement.inventory_account.clone_from(account);
            out.push(StockCardLine {
                running_qty: q.normalize().to_string(),
                voucher_no: m
                    .voucher_id
                    .and_then(|v| nos.get(&v.as_uuid()))
                    .or_else(|| m.costed_voucher_id.and_then(|v| nos.get(&v.as_uuid())))
                    .cloned(),
                contra_account: contra_of(
                    outflow,
                    account,
                    cogs.as_deref(),
                    m.debit_account.as_deref(),
                    m.voucher_id
                        .filter(|_| !outflow)
                        .or(m.costed_voucher_id.filter(|_| outflow))
                        .and_then(|v| sides.get(&v.as_uuid())),
                ),
                doc_no: m.doc_no.clone().unwrap_or_default(),
                doc_id: m.doc_id,
                movement,
            });
        }
        Ok(out)
    }

    pub(crate) async fn stock_reconciliation(
        &self,
        _actor: &Actor,
        as_of: Date,
    ) -> Result<Vec<StockReconciliationRow>, AppError> {
        let mut r = self.read().await?;
        reconcile_on(&mut r, as_of).await
    }
}

pub(crate) async fn reconcile_on(
    r: &mut SqliteConnection,
    as_of: Date,
) -> Result<Vec<StockReconciliationRow>, AppError> {
    let mut accounts: BTreeSet<String> = sqlx::query_scalar(
            "SELECT inventory_account FROM stock_item UNION SELECT inventory_account FROM stock_move WHERE inventory_account IS NOT NULL ORDER BY 1",
        )
        .fetch_all(&mut *r)
        .await
        .map_err(db)?
        .into_iter()
        .collect();
    let groups: Vec<(String, Option<String>, i64, i64, i64)> = sqlx::query_as(
            "SELECT COALESCE(m.inventory_account, i.inventory_account), m.inventory_account_was, \
                    COALESCE(SUM(CASE WHEN m.kind IN ('opening','receipt','transfer_in') THEN COALESCE(m.amount, 0) ELSE 0 END), 0), \
                    COALESCE(SUM(CASE WHEN m.kind IN ('issue','transfer_out') THEN COALESCE(m.amount, 0) ELSE 0 END), 0), \
                    COALESCE(SUM(CASE WHEN m.kind IN ('issue','transfer_out') AND m.amount IS NULL THEN 1 ELSE 0 END), 0) \
             FROM stock_move m JOIN stock_item i ON i.id = m.item_id WHERE m.move_date <= ?1 GROUP BY 1, 2",
        )
        .bind(d2s(as_of))
        .fetch_all(&mut *r)
        .await
        .map_err(db)?;
    let mut book: BTreeMap<String, (i64, i64)> = BTreeMap::new();
    for (account, was, value_in, cost_out, uncosted) in groups {
        let account = match &was {
            Some(was) => code_at(r, &account, Some(was), as_of).await?,
            None => account,
        };
        accounts.insert(account.clone());
        let e = book.entry(account).or_default();
        e.0 += value_in - cost_out;
        e.1 += uncosted;
    }
    let mut out = Vec::new();
    for account in accounts {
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
        let (sub_ledger, uncosted) = book.get(&account).copied().unwrap_or_default();
        out.push(StockReconciliationRow {
            account,
            ledger,
            sub_ledger,
            difference: ledger - sub_ledger,
            uncosted_issues: uncosted,
        });
    }
    Ok(out)
}

async fn card_voucher_numbers(
    c: &mut SqliteConnection,
    item: &[u8],
    warehouse: Option<&[u8]>,
) -> Result<BTreeMap<Uuid, String>, AppError> {
    let rows: Vec<(Vec<u8>, String)> = sqlx::query_as(
        "SELECT DISTINCT v.id, v.voucher_no FROM stock_move m \
         JOIN voucher v ON v.id IN (m.voucher_id, m.costed_voucher_id) \
         WHERE m.item_id = ?1 AND (?2 IS NULL OR m.warehouse_id = ?2)",
    )
    .bind(item)
    .bind(warehouse)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    rows.into_iter()
        .map(|(id, no)| Ok((uuid_of(&id)?, no)))
        .collect()
}

async fn card_entry_sides(
    c: &mut SqliteConnection,
    item: &[u8],
    warehouse: Option<&[u8]>,
) -> Result<BTreeMap<Uuid, Vec<(String, String)>>, AppError> {
    let rows: Vec<(Vec<u8>, String, String)> = sqlx::query_as(
        "SELECT DISTINCT e.voucher_id, l.side, a.code FROM stock_move m \
         JOIN ledger_entry e ON e.voucher_id IN (m.voucher_id, m.costed_voucher_id) \
              AND e.voided = 0 AND e.kind IN ('normal', 'opening') \
         JOIN ledger_line l ON l.entry_id = e.id JOIN account a ON a.id = l.account_id \
         WHERE m.item_id = ?1 AND (?2 IS NULL OR m.warehouse_id = ?2) ORDER BY a.code",
    )
    .bind(item)
    .bind(warehouse)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut out: BTreeMap<Uuid, Vec<(String, String)>> = BTreeMap::new();
    for (id, side, code) in rows {
        out.entry(uuid_of(&id)?).or_default().push((side, code));
    }
    Ok(out)
}

fn contra_of(
    outflow: bool,
    inventory_account: &str,
    cogs_account: Option<&str>,
    stocktake_account: Option<&str>,
    lines: Option<&Vec<(String, String)>>,
) -> String {
    if outflow && let Some(a) = stocktake_account.filter(|a| !a.is_empty()) {
        return a.to_owned();
    }
    let want = if outflow { "D" } else { "C" };
    let mut codes: Vec<&str> = lines
        .map(|v| {
            v.iter()
                .filter(|(side, code)| side == want && code != inventory_account)
                .map(|(_, code)| code.as_str())
                .collect()
        })
        .unwrap_or_default();
    codes.sort_unstable();
    codes.dedup();
    if outflow && let Some(cogs) = cogs_account.filter(|a| codes.contains(a)) {
        return cogs.to_owned();
    }
    codes.join(", ")
}

#[cfg(test)]
mod card_tests {
    use super::contra_of;

    fn l(side: &str, code: &str) -> (String, String) {
        (side.to_owned(), code.to_owned())
    }

    #[test]
    fn receipt_takes_the_credit_side_without_the_inventory_account() {
        let lines = vec![l("D", "156"), l("D", "1331"), l("C", "331"), l("C", "111")];
        assert_eq!(
            contra_of(false, "156", None, None, Some(&lines)),
            "111, 331"
        );
    }

    #[test]
    fn issue_prefers_the_cost_of_goods_account_and_the_stocktake_account() {
        let lines = vec![l("D", "632"), l("D", "1381"), l("C", "156")];
        assert_eq!(
            contra_of(true, "156", Some("632"), None, Some(&lines)),
            "632"
        );
        assert_eq!(
            contra_of(true, "156", Some("641"), None, Some(&lines)),
            "1381, 632"
        );
        assert_eq!(
            contra_of(true, "156", Some("632"), Some("1381"), None),
            "1381"
        );
    }

    #[test]
    fn a_movement_without_an_entry_has_no_counter_account() {
        assert_eq!(contra_of(true, "156", Some("632"), None, None), "");
        assert_eq!(contra_of(false, "156", None, None, None), "");
    }
}
