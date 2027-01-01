use super::*;

type CostKey = (String, String, String, Option<ObjectId>, bool);

impl Db {
    pub(crate) async fn stock_costing_preview(
        &self,
        _actor: &Actor,
        to: Date,
    ) -> Result<CostingRun, AppError> {
        let mut r = self.read().await?;
        let plan = plan_costing(&mut r, to, &[]).await?.visible()?;
        Ok(run_of(&plan, to, None))
    }

    pub(crate) async fn stock_costing_post(
        &self,
        actor: &Actor,
        to: Date,
    ) -> Result<CostingRun, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            costing_post_in_tx(c, actor, to, &[]).await
        })
    }
}

pub(crate) async fn costing_post_in_tx(
    c: &mut SqliteConnection,
    actor: &Actor,
    to: Date,
    items: &[String],
) -> Result<CostingRun, AppError> {
    let done = plan_costing(c, to, items).await?.whole()?;
    let plan = &done.lines;
    if plan.is_empty() {
        return Ok::<CostingRun, AppError>(run_of(&done, to, None));
    }
    for p in plan {
        crate::load::ensure_period_open(c, p.date)
            .await
            .map_err(|mut e| {
                e.message_vi = format!(
                    "{} Mặt hàng {} còn {} ngày {} chưa tính giá: mở khóa đến trước ngày đó, tính giá xong rồi khóa lại.",
                    e.message_vi,
                    p.item,
                    if p.is_transfer { "phiếu chuyển kho" } else { "phiếu xuất" },
                    d2s(p.date)
                );
                e
            })?;
    }
    let mut per_day: BTreeMap<Date, BTreeMap<CostKey, i64>> = BTreeMap::new();
    for p in plan
        .iter()
        .filter(|p| p.cogs_account != p.inventory_account)
    {
        *per_day
            .entry(p.date)
            .or_default()
            .entry((
                p.cogs_account.clone(),
                p.inventory_account.clone(),
                p.dims.clone(),
                p.object,
                p.is_transfer,
            ))
            .or_default() += p.cost;
    }
    let mut by_day: BTreeMap<Date, VoucherId> = BTreeMap::new();
    for (day, pairs) in per_day {
        let mut lines: Vec<VoucherLineInput> = Vec::new();
        for ((cogs, inv, dims, object, transfer), v) in pairs {
            if v <= 0 {
                continue;
            }
            let dims: vab_domain::Dims = if dims.is_empty() {
                vab_domain::Dims::default()
            } else {
                serde_json::from_str(&dims).map_err(AppError::internal)?
            };
            lines.push(VoucherLineInput {
                debit_code: Some(cogs),
                credit_code: Some(inv),
                amount: Some(v),
                debit_object: object,
                memo: if transfer {
                    "Giá trị hàng chuyển kho gửi bán".into()
                } else {
                    "Giá vốn hàng xuất kho".into()
                },
                dims,
                ..Default::default()
            });
        }
        if lines.is_empty() {
            continue;
        }
        let saved = save_in_tx(
            c,
            actor,
            None,
            &pks(
                day,
                format!(
                    "Giá vốn hàng xuất kho ngày {} (tính giá đến {})",
                    d2s(day),
                    d2s(to)
                ),
                lines,
            ),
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
        by_day.insert(day, saved.voucher.id);
    }
    let voucher_for = |p: &Planned| -> Option<VoucherId> {
        by_day
            .get(&p.date)
            .or_else(|| by_day.range(p.date..).next().map(|(_, v)| v))
            .or_else(|| by_day.values().next_back())
            .copied()
    };
    let voucher: Option<VoucherId> = by_day.values().next_back().copied();
    for p in plan {
        let voucher_blob = if p.cost > 0 {
            voucher_for(p).map(|v| v.as_uuid().as_bytes().to_vec())
        } else {
            None
        };
        update_move(c, p.move_id, MoveChange::Cost(p.cost, voucher_blob.clone())).await?;
        if let Some(in_id) = p.pair_move_id {
            update_move(c, in_id, MoveChange::Cost(p.cost, voucher_blob)).await?;
        }
    }
    audit::append(
        c,
        &actor.username,
        "stock_costing",
        &d2s(to),
        &plan.len().to_string(),
    )
    .await?;
    Ok(run_of(&done, to, voucher))
}
