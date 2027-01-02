use super::*;
use rust_decimal::prelude::ToPrimitive;

fn shortfall(cost: i64, nrv_unit: Option<i64>, qty: Decimal) -> i64 {
    let Some(unit) = nrv_unit else { return 0 };
    let nrv = (Decimal::from(unit) * qty)
        .round_dp_with_strategy(0, rust_decimal::RoundingStrategy::MidpointAwayFromZero)
        .to_i64()
        .unwrap_or(i64::MAX);
    (cost - nrv).max(0)
}

async fn default_account(
    c: &mut SqliteConnection,
    given: Option<&str>,
    fallback: &str,
    what: &str,
) -> Result<String, AppError> {
    let a = match some(given) {
        Some(a) => a.to_owned(),
        None if crate::package::has_account(c, fallback).await? => {
            crate::leafpick::pick(c, fallback, None, None, &format!("tài khoản {what}")).await?
        }
        None => {
            return Err(bad(format!(
                "Hệ thống tài khoản không có TK {fallback}: hãy chọn tài khoản {what}."
            )));
        }
    };
    let n: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM account a WHERE a.code = ?1 AND a.active = 1 AND NOT EXISTS (SELECT 1 FROM account k WHERE k.parent_id = a.id)",
    )
    .bind(&a)
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    if n == 0 {
        return Err(bad(format!(
            "Tài khoản {what} {a} không dùng để hạch toán được."
        )));
    }
    Ok(a)
}

async fn balance(c: &mut SqliteConnection, account: &str, as_of: Date) -> Result<i64, AppError> {
    sqlx::query_scalar(
        "SELECT COALESCE(SUM(CASE l.side WHEN 'C' THEN l.amount ELSE -l.amount END), 0) FROM ledger_line l \
         JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
         WHERE e.voided = 0 AND e.posting_date <= ?2 AND a.code = ?1",
    )
    .bind(account)
    .bind(d2s(as_of))
    .fetch_one(&mut *c)
    .await
    .map_err(db)
}

async fn stock_lines(
    c: &mut SqliteConnection,
    as_of: Date,
) -> Result<(Vec<ProvisionLineView>, Option<AppError>), AppError> {
    type Row = (Vec<u8>, Vec<u8>, String, String, String, String);
    let pools: Vec<Row> = sqlx::query_as(
        "SELECT DISTINCT m.item_id, m.warehouse_id, i.code, i.name, i.unit, COALESCE(m.inventory_account, i.inventory_account) \
         FROM stock_move m JOIN stock_item i ON i.id = m.item_id WHERE m.move_date <= ?1 ORDER BY i.code",
    )
    .bind(d2s(as_of))
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let keys: Vec<Pool> = pools
        .iter()
        .map(|p| (p.0.clone(), p.1.clone(), p.5.clone()))
        .collect();
    let closing = pools_closing(c, &keys, as_of).await?;
    let mut per: BTreeMap<String, (Vec<u8>, String, String, Decimal, i64)> = BTreeMap::new();
    let mut broken: BTreeMap<String, AppError> = BTreeMap::new();
    for ((item, _, code, name, unit, _), (q, v)) in pools.into_iter().zip(closing) {
        let v = v.unwrap_or_else(|e| {
            broken.entry(code.clone()).or_insert(e);
            0
        });
        let e = per
            .entry(code)
            .or_insert((item, name, unit, Decimal::ZERO, 0));
        e.3 += q;
        e.4 += v;
    }
    let mut out = Vec::new();
    let mut first = None;
    for (code, (id, item_name, unit, qty, cost)) in per {
        if qty <= Decimal::ZERO {
            continue;
        }
        let bad = broken.remove(&code);
        let error = bad
            .as_ref()
            .map_or_else(String::new, |e| e.message_vi.clone());
        first = first.or(bad);
        let last: Option<(Option<i64>, String)> = sqlx::query_as(
            "SELECT l.nrv_unit, l.note FROM stock_provision_line l JOIN stock_provision p ON p.id = l.provision_id \
             WHERE l.item_id = ?1 AND p.as_of <= ?2 ORDER BY p.as_of DESC, p.id DESC LIMIT 1",
        )
        .bind(&id)
        .bind(d2s(as_of))
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?;
        let (nrv_unit, note) = last.unwrap_or_default();
        out.push(ProvisionLineView {
            item: code,
            item_name,
            unit,
            qty: qty.normalize().to_string(),
            cost,
            nrv_unit,
            required: if error.is_empty() {
                shortfall(cost, nrv_unit, qty)
            } else {
                0
            },
            note,
            error,
        });
    }
    Ok((out, first))
}

async fn saved_view(c: &mut SqliteConnection, id: i64) -> Result<ProvisionView, AppError> {
    let r = sqlx::query(
        "SELECT p.*, v.voucher_no FROM stock_provision p LEFT JOIN voucher v ON v.id = p.voucher_id WHERE p.id = ?1",
    )
    .bind(id)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?
    .ok_or_else(|| AppError::not_found("bảng dự phòng"))?;
    let rows = sqlx::query(
        "SELECT i.code, i.name, i.unit, l.qty, l.cost, l.nrv_unit, l.required, l.note FROM stock_provision_line l \
         JOIN stock_item i ON i.id = l.item_id WHERE l.provision_id = ?1 ORDER BY i.code",
    )
    .bind(id)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let lines = rows
        .iter()
        .map(|x| {
            Ok(ProvisionLineView {
                item: col(x, "code")?,
                item_name: col(x, "name")?,
                unit: col(x, "unit")?,
                qty: col(x, "qty")?,
                cost: col(x, "cost")?,
                nrv_unit: col(x, "nrv_unit")?,
                required: col(x, "required")?,
                note: col(x, "note")?,
                error: String::new(),
            })
        })
        .collect::<Result<Vec<_>, AppError>>()?;
    let required: i64 = col(&r, "required")?;
    let previous: i64 = col(&r, "previous")?;
    Ok(ProvisionView {
        id: Some(id),
        as_of: col(&r, "as_of")?,
        account: col(&r, "account")?,
        expense: col(&r, "expense")?,
        lines,
        required,
        previous,
        difference: required - previous,
        voucher_id: opt_blob_id(&r, "voucher_id", VoucherId::from_uuid)?.map(|v| v.to_string()),
        voucher_no: col::<Option<String>>(&r, "voucher_no")?.unwrap_or_default(),
        memo: col(&r, "memo")?,
    })
}

impl Db {
    pub(crate) async fn stock_provision_sheet(
        &self,
        _actor: &Actor,
        as_of: Date,
        account: Option<&str>,
    ) -> Result<ProvisionView, AppError> {
        let mut c = self.read().await?;
        let account = default_account(&mut c, account, "2294", "dự phòng").await?;
        let expense = default_account(&mut c, None, "632", "chi phí").await?;
        let (lines, _) = stock_lines(&mut c, as_of).await?;
        let previous = balance(&mut c, &account, as_of).await?;
        let required = lines.iter().map(|l| l.required).sum::<i64>();
        Ok(ProvisionView {
            id: None,
            as_of: d2s(as_of),
            account,
            expense,
            lines,
            required,
            previous,
            difference: required - previous,
            voucher_id: None,
            voucher_no: String::new(),
            memo: String::new(),
        })
    }

    pub(crate) async fn stock_provisions(
        &self,
        _actor: &Actor,
    ) -> Result<Vec<ProvisionView>, AppError> {
        let mut c = self.read().await?;
        let ids: Vec<i64> =
            sqlx::query_scalar("SELECT id FROM stock_provision ORDER BY as_of DESC, id DESC")
                .fetch_all(&mut *c)
                .await
                .map_err(db)?;
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            out.push(saved_view(&mut c, id).await?);
        }
        Ok(out)
    }

    pub(crate) async fn stock_provision_post(
        &self,
        actor: &Actor,
        input: &ProvisionInput,
    ) -> Result<ProvisionView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            open_period(c, input.as_of).await?;
            let account = default_account(c, input.account.as_deref(), "2294", "dự phòng").await?;
            let expense = default_account(c, input.expense.as_deref(), "632", "chi phí").await?;
            let later: Option<String> = sqlx::query_scalar(
                "SELECT STRFTIME('%d/%m/%Y', MAX(as_of)) FROM stock_provision WHERE account = ?1 AND as_of > ?2",
            )
            .bind(&account)
            .bind(d2s(input.as_of))
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
            if let Some(d) = later {
                return Err(AppError::conflict(
                    "not_latest_provision",
                    format!(
                        "Đã có bảng dự phòng TK {account} lập đến ngày {d}, sau ngày này. Hãy hủy các bảng lập sau rồi lập lại lần lượt theo ngày."
                    ),
                ));
            }
            let mut given: BTreeMap<String, &ProvisionLineInput> = BTreeMap::new();
            for l in &input.lines {
                if l.nrv_unit.is_some_and(|v| v < 0) {
                    return Err(bad(format!(
                        "Mặt hàng {}: giá trị thuần không được âm.",
                        l.item
                    )));
                }
                if given.insert(l.item.trim().to_owned(), l).is_some() {
                    return Err(bad(format!("Mặt hàng {} khai hai lần.", l.item)));
                }
            }
            let (mut lines, broken) = stock_lines(c, input.as_of).await?;
            if let Some(e) = broken {
                return Err(e);
            }
            for l in &mut lines {
                let g = given.remove(&l.item);
                l.nrv_unit = g.and_then(|x| x.nrv_unit);
                l.note = text(g.map_or("", |x| x.note.as_str()), "Căn cứ", 300)?;
                l.required = shortfall(l.cost, l.nrv_unit, dec(&l.qty)?);
            }
            if let Some(code) = given.keys().next() {
                return Err(bad(format!(
                    "Mặt hàng {code} không còn tồn đến ngày {}.",
                    d2s(input.as_of)
                )));
            }
            let required: i64 = lines.iter().map(|l| l.required).sum();
            let previous = balance(c, &account, input.as_of).await?;
            let diff = required - previous;
            let memo = if input.memo.trim().is_empty() {
                format!(
                    "{} dự phòng giảm giá hàng tồn kho đến {}",
                    if diff >= 0 {
                        "Trích lập"
                    } else {
                        "Hoàn nhập"
                    },
                    d2s(input.as_of)
                )
            } else {
                text(&input.memo, "Diễn giải", 300)?
            };
            let mut vid = None;
            if diff != 0 {
                let (debit, credit) = if diff > 0 {
                    (&expense, &account)
                } else {
                    (&account, &expense)
                };
                let line = VoucherLineInput {
                    debit_code: Some(debit.clone()),
                    credit_code: Some(credit.clone()),
                    amount: Some(diff.abs()),
                    memo: memo.clone(),
                    ..Default::default()
                };
                let saved = save_in_tx(
                    c,
                    actor,
                    None,
                    &pks(input.as_of, memo.clone(), vec![line]),
                    None,
                )
                .await?;
                if saved.voucher.status != VoucherStatus::Posted {
                    act_in_tx(
                        c,
                        actor,
                        saved.voucher.id,
                        WorkflowAction::SelfPost,
                        "",
                        None,
                    )
                    .await?;
                }
                vid = Some(saved.voucher.id);
            }
            let r = sqlx::query(
                "INSERT INTO stock_provision (as_of, account, expense, required, previous, memo, voucher_id, created_by, created_at) \
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            )
            .bind(d2s(input.as_of))
            .bind(&account)
            .bind(&expense)
            .bind(required)
            .bind(previous)
            .bind(&memo)
            .bind(vid.map(|v| v.blob()))
            .bind(actor.user_id.blob())
            .bind(t2s(now()))
            .execute(&mut *c)
            .await
            .map_err(db)?;
            let id = r.last_insert_rowid();
            for l in lines.iter().filter(|l| l.nrv_unit.is_some()) {
                let it = any_item_by_code(c, &l.item).await?;
                sqlx::query(
                    "INSERT INTO stock_provision_line (provision_id, item_id, qty, cost, nrv_unit, required, note) VALUES (?1,?2,?3,?4,?5,?6,?7)",
                )
                .bind(id)
                .bind(&it.id)
                .bind(&l.qty)
                .bind(l.cost)
                .bind(l.nrv_unit)
                .bind(l.required)
                .bind(&l.note)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            }
            audit::append(
                c,
                &actor.username,
                "stock_provision_posted",
                &d2s(input.as_of),
                &format!("phải lập {required}, đã lập {previous}"),
            )
            .await?;
            saved_view(c, id).await
        })
    }

    pub(crate) async fn stock_provision_cancel(
        &self,
        actor: &Actor,
        id: i64,
        input: &StockDocAction,
    ) -> Result<(), AppError> {
        let reason = need_reason(&input.reason, "hủy bảng dự phòng")?;
        in_tx!(self, |tx| {
            let c = tx.c();
            let v = saved_view(c, id).await?;
            let later: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM stock_provision WHERE account = ?1 AND (as_of > ?2 OR (as_of = ?2 AND id > ?3))",
            )
            .bind(&v.account)
            .bind(&v.as_of)
            .bind(id)
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
            if later > 0 {
                return Err(AppError::conflict(
                    "not_latest_provision",
                    "Chỉ hủy được bảng dự phòng lập gần nhất, vì số trích lần sau dựa trên số dư của lần trước.",
                ));
            }
            for sql in [
                "DELETE FROM stock_provision_line WHERE provision_id = ?1",
                "DELETE FROM stock_provision WHERE id = ?1",
            ] {
                sqlx::query(sql)
                    .bind(id)
                    .execute(&mut *c)
                    .await
                    .map_err(db)?;
            }
            if let Some(vid) = &v.voucher_id {
                let vid = VoucherId::from_uuid(Uuid::parse_str(vid).map_err(AppError::internal)?);
                act_in_tx(c, actor, vid, WorkflowAction::Cancel, &reason, None).await?;
            }
            audit::append(
                c,
                &actor.username,
                "stock_provision_cancelled",
                &v.as_of,
                &reason,
            )
            .await?;
            Ok::<(), AppError>(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_provision_is_the_cost_above_the_net_realisable_value() {
        let q = Decimal::from(10);
        assert_eq!(shortfall(1_000_000, Some(90_000), q), 100_000);
        assert_eq!(shortfall(1_000_000, Some(120_000), q), 0);
        assert_eq!(shortfall(1_000_000, None, q), 0);
    }
}
