use super::*;

impl Db {
    pub(crate) async fn add_asset(
        &self,
        actor: &Actor,
        input: &NewAssetInput,
    ) -> Result<AssetView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            add_asset_in_tx(c, actor, input).await
        })
    }

    pub(crate) async fn assets_import(
        &self,
        actor: &Actor,
        rows: &[NewAssetInput],
    ) -> Result<usize, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            for (i, r) in rows.iter().enumerate() {
                add_asset_in_tx(c, actor, r).await.map_err(|mut e| {
                    e.message_vi = format!("Dòng {}: {}", i + 2, e.message_vi);
                    e
                })?;
            }
            Ok::<usize, AppError>(rows.len())
        })
    }

    pub(crate) async fn list_assets(
        &self,
        _actor: &Actor,
        kind: Option<&str>,
        active_only: bool,
    ) -> Result<Vec<AssetView>, AppError> {
        let mut r = self.read().await?;
        let sums = totals(&mut r).await?;
        let rows = sqlx::query(crate::sqlsafe::sql(&[SELECT, " ORDER BY code"]))
            .fetch_all(&mut *r)
            .await
            .map_err(db)?;
        let mut out = Vec::new();
        for card in cards_of(&mut r, &rows).await? {
            if kind.is_some_and(|k| k != card.kind) || (active_only && card.disposed_on.is_some()) {
                continue;
            }
            let (n, s) = sums.get(&card.id).copied().unwrap_or((0, 0));
            out.push(card.view(n, s));
        }
        Ok(out)
    }

    pub(crate) async fn get_asset(&self, _actor: &Actor, id: i64) -> Result<AssetDetail, AppError> {
        let mut r = self.read().await?;
        let card = card_by_id(&mut r, id).await?;
        let booked: Vec<(String, i64, String)> = sqlx::query_as(
            "SELECT r.month, r.amount, COALESCE(v.voucher_no, '') FROM asset_run r LEFT JOIN voucher v ON v.id = r.voucher_id \
             WHERE r.asset_id = ?1 ORDER BY r.month",
        )
        .bind(id)
        .fetch_all(&mut *r)
        .await
        .map_err(db)?;
        let by_month: BTreeMap<&str, (i64, &str)> = booked
            .iter()
            .map(|(m, a, v)| (m.as_str(), (*a, v.as_str())))
            .collect();
        let stop = card
            .disposed_on
            .as_deref()
            .map(|d| s2d(d).map(Month::of))
            .transpose()?;
        let upgrades = sqlx::query_as::<_, UpgradeRow>(
            "SELECT u.id, u.effective_month, u.upgrade_date, u.added_cost, u.months, u.base, u.source_account, \
             v.voucher_no, u.note, u.created_by, u.created_at FROM asset_upgrade u \
             LEFT JOIN voucher v ON v.id = u.voucher_id WHERE u.asset_id = ?1 ORDER BY u.id",
        )
        .bind(id)
        .fetch_all(&mut *r)
        .await
        .map_err(db)?;
        let upgrades: Vec<AssetUpgrade> = upgrades
            .into_iter()
            .map(
                |(
                    id,
                    effective_month,
                    date,
                    added_cost,
                    months,
                    base,
                    source_account,
                    voucher_no,
                    note,
                    by,
                    at,
                )| {
                    let months = u32::try_from(months).unwrap_or(0);
                    AssetUpgrade {
                        id,
                        effective_month,
                        date,
                        added_cost,
                        months,
                        base,
                        monthly: amount_at(base, months, 0),
                        source_account,
                        voucher_no,
                        note,
                        by,
                        at,
                    }
                },
            )
            .collect();
        let mut acc = card.before;
        let mut schedule = Vec::new();
        if card.method == "units" {
            let outs: Vec<(String, i64)> = sqlx::query_as(
                "SELECT month, units FROM asset_output WHERE asset_id = ?1 ORDER BY month",
            )
            .bind(id)
            .fetch_all(&mut *r)
            .await
            .map_err(db)?;
            for (m, units) in outs {
                if stop.is_some_and(|s| m > s.to_string()) && !by_month.contains_key(m.as_str()) {
                    continue;
                }
                let hit = by_month.get(m.as_str());
                let amount = hit.map_or_else(|| card.units_amount(acc, units), |h| h.0);
                acc += amount;
                schedule.push(ScheduleLine {
                    month: m,
                    amount,
                    accumulated: acc,
                    remaining: card.cost - acc,
                    posted: hit.is_some(),
                    voucher_no: hit.map(|h| h.1.to_owned()),
                });
            }
        }
        let span = if card.method == "units" {
            0
        } else {
            seg_horizon(&card.segs).map_or(0, |h| h.since(card.first))
        };
        for k in 0..span {
            let m = card.first.plus(k);
            if stop.is_some_and(|s| m > s) {
                break;
            }
            let Some(planned) = seg_amount(&card.segs, m) else {
                continue;
            };
            let hit = by_month.get(m.to_string().as_str());
            let amount = hit.map_or(planned, |h| h.0);
            acc += amount;
            let cost = card.cost
                - upgrades
                    .iter()
                    .filter(|u| u.effective_month.as_str() > m.to_string().as_str())
                    .map(|u| u.added_cost)
                    .sum::<i64>();
            schedule.push(ScheduleLine {
                month: m.to_string(),
                amount,
                accumulated: acc,
                remaining: cost - acc,
                posted: hit.is_some(),
                voucher_no: hit.map(|h| h.1.to_owned()),
            });
        }
        let n = u32::try_from(booked.len()).unwrap_or(0);
        let sum: i64 = booked.iter().map(|b| b.1).sum();
        let disposal = disposal_of(&mut r, id, &card, card.cost - (card.before + sum)).await?;
        let transfers = sqlx::query_as::<_, (String, String, String, String, String)>(
            "SELECT effective_month, from_account, to_account, changed_by, changed_at FROM asset_transfer \
             WHERE asset_id = ?1 ORDER BY id",
        )
        .bind(id)
        .fetch_all(&mut *r)
        .await
        .map_err(db)?
        .into_iter()
        .map(|(effective_month, from_account, to_account, by, at)| AssetTransfer {
            effective_month,
            from_account,
            to_account,
            by,
            at,
        })
        .collect();
        Ok(AssetDetail {
            asset: card.view(n, sum),
            schedule,
            disposal,
            transfers,
            upgrades,
            revalues: revalues_of(&mut r, id).await?,
            increase: increase_of(&mut r, id).await?,
        })
    }

    pub(crate) async fn update_asset(
        &self,
        actor: &Actor,
        id: i64,
        input: &NewAssetInput,
    ) -> Result<AssetView, AppError> {
        self.update_asset_checked(actor, id, input, None).await
    }

    pub(crate) async fn update_asset_checked(
        &self,
        actor: &Actor,
        id: i64,
        input: &NewAssetInput,
        expected_version: Option<i64>,
    ) -> Result<AssetView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let card = card_by_id(c, id).await?;
            if expected_version.is_some_and(|v| v != card.version) {
                return Err(AppError::conflict(
                    "version_conflict",
                    "Thẻ này vừa được người khác sửa. Tải bản mới rồi sửa tiếp.",
                ));
            }
            if card.disposed_on.is_some() {
                return Err(AppError::conflict(
                    "asset_disposed",
                    "Thẻ đã thanh lý, không sửa được. Hãy hoàn tác thanh lý trước.",
                ));
            }
            let (runs, last): (i64, Option<String>) =
                sqlx::query_as("SELECT COUNT(*), MAX(month) FROM asset_run WHERE asset_id = ?1")
                    .bind(id)
                    .fetch_one(&mut *c)
                    .await
                    .map_err(db)?;
            if runs == 0 {
                guard_not_upgraded(c, id).await?;
                guard_no_increase(c, id, Some(input)).await?;
                sqlx::query("DELETE FROM asset_transfer WHERE asset_id = ?1")
                    .bind(id)
                    .execute(&mut *c)
                    .await
                    .map_err(db)?;
                sqlx::query("DELETE FROM asset WHERE id = ?1")
                    .bind(id)
                    .execute(&mut *c)
                    .await
                    .map_err(db)?;
                let made = add_asset_in_tx(c, actor, input).await?;
                sqlx::query("UPDATE asset SET id = ?1, version = ?3 WHERE id = ?2")
                    .bind(id)
                    .bind(made.id)
                    .bind(card.version + 1)
                    .execute(&mut *c)
                    .await
                    .map_err(db)?;
                audit::append(c, &actor.username, "asset_updated", &made.code, "").await?;
                let mut out = view_by_id(c, id).await?;
                out.warnings = made.warnings;
                return Ok(out);
            }
            if input.name.trim().is_empty() {
                return Err(bad("Phải nhập tên tài sản."));
            }
            let expense = input.expense_account.trim().to_owned();
            if expense.is_empty() {
                return Err(bad("Phải nhập tài khoản chi phí."));
            }
            let kind = input.kind.trim();
            let (cost_account, credit_account) = card_accounts(input, kind)?;
            let rule = StartRule::parse(&input.start_rule).ok_or_else(|| {
                bad("Cách bắt đầu khấu hao phải là next_month, same_month hoặc by_day.")
            })?;
            let rule = rule.as_str();
            let mut changed: Vec<&str> = Vec::new();
            for (name, differs) in [
                ("mã thẻ", input.code.trim() != card.code),
                ("loại", kind != card.kind),
                ("TK nguyên giá", cost_account != card.cost_account),
                ("TK hao mòn, phân bổ", credit_account != card.credit_account),
                ("nguyên giá", input.cost != card.cost),
                ("giá trị thanh lý", input.salvage != card.salvage),
                ("số tháng", i64::from(input.life_months) != card.life_months),
                (
                    "ngày đưa vào sử dụng",
                    d2s(input.in_service) != card.in_service,
                ),
                ("cách bắt đầu khấu hao", rule != card.start_rule),
                (
                    "phương pháp khấu hao",
                    (if input.method.trim().is_empty() {
                        "straight"
                    } else {
                        input.method.trim()
                    }) != card.method,
                ),
                (
                    "sản lượng theo công suất",
                    input.total_units != card.total_units,
                ),
                (
                    "khấu hao trước khi dùng sổ",
                    input.depreciated_before.is_some_and(|b| b != card.before),
                ),
            ] {
                if differs {
                    changed.push(name);
                }
            }
            if !changed.is_empty() {
                return Err(AppError::conflict(
                    "asset_in_use",
                    format!(
                        "Thẻ đã chạy khấu hao, chỉ sửa được tên, ghi chú và tài khoản chi phí (điều chuyển bộ phận). Không đổi: {}.",
                        changed.join(", ")
                    ),
                ));
            }
            if expense != card.expense_account {
                account_ok(c, &expense, "chi phí", &["expense"]).await?;
                let effective = month_of(last.as_deref().unwrap_or_default())?.plus(1);
                sqlx::query(
                    "INSERT INTO asset_transfer (asset_id, effective_month, from_account, to_account, changed_by, changed_at) \
                     VALUES (?1,?2,?3,?4,?5,?6)",
                )
                .bind(id)
                .bind(effective.to_string())
                .bind(&card.expense_account)
                .bind(&expense)
                .bind(&actor.username)
                .bind(t2s(now()))
                .execute(&mut *c)
                .await
                .map_err(db)?;
            }
            sqlx::query(
                "UPDATE asset SET name = ?1, note = ?2, expense_account = ?3, version = version + 1 WHERE id = ?4",
            )
            .bind(input.name.trim())
            .bind(input.note.trim())
            .bind(&expense)
            .bind(id)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "asset_updated",
                &card.code,
                &format!("{} → {}", card.expense_account, expense),
            )
            .await?;
            view_by_id(c, id).await
        })
    }

    pub(crate) async fn delete_asset(&self, actor: &Actor, id: i64) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let card = card_by_id(c, id).await?;
            let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM asset_run WHERE asset_id = ?1")
                .bind(id)
                .fetch_one(&mut *c)
                .await
                .map_err(db)?;
            if n > 0 || card.disposed_on.is_some() {
                return Err(AppError::conflict(
                    "asset_in_use",
                    "Thẻ đã có tháng khấu hao hoặc đã thanh lý, không xóa được.",
                ));
            }
            guard_not_upgraded(c, id).await?;
            guard_no_increase(c, id, None).await?;
            sqlx::query("DELETE FROM asset WHERE id = ?1")
                .bind(id)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            audit::append(c, &actor.username, "asset_deleted", &card.code, "").await?;
            Ok::<(), AppError>(())
        })
    }
}
