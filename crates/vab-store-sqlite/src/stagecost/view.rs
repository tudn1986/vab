use super::*;

fn cell(x: &StageCell) -> StageCostCell {
    StageCostCell {
        origin: i64::try_from(x.origin + 1).unwrap_or(0),
        element: ELEMENTS[x.element].to_owned(),
        opening: x.opening,
        added: x.added,
        wip: x.wip,
        stocked: x.stocked,
        moved: x.moved,
    }
}

fn totals(s: &mut StageRunStep, completed: Decimal) {
    let sum = |f: fn(&StageCostCell) -> i64| s.cells.iter().map(f).sum::<i64>();
    let (opening, added, wip) = (sum(|x| x.opening), sum(|x| x.added), sum(|x| x.wip));
    let received = s
        .cells
        .iter()
        .filter(|x| x.origin < s.seq)
        .map(|x| x.added)
        .sum();
    let lines: i64 = s.lines.iter().map(|l| l.amount).sum();
    s.opening = opening;
    s.added = added;
    s.received = received;
    s.direct_wip = added - received - lines;
    s.wip = wip;
    s.finished = opening + added - wip;
    s.unit_cost = unit_cost(s.finished, completed);
}

pub(super) fn of_plan(p: &Plan) -> StageRunView {
    let steps = p
        .steps
        .iter()
        .enumerate()
        .map(|(k, s)| {
            let x = &p.calc[k];
            let mut out = StageRunStep {
                step_id: s.id,
                seq: s.seq,
                name: s.name.clone(),
                cost_object: s.cost_object.clone(),
                item: s.item.clone(),
                wip_open_qty: p.open_qty[k].clone(),
                received_qty: p.received[k].normalize().to_string(),
                completed: x.completed.to_string(),
                wip_qty: x.wip_qty.to_string(),
                wip_percent: x.percent.to_string(),
                wip_method: x.method.clone(),
                stocked_qty: x.stocked.to_string(),
                warehouse: p.warehouses[k].clone(),
                receipt_move_id: None,
                lines: p.own[k]
                    .lines
                    .iter()
                    .map(|(account, amount)| ProdCostLine {
                        account: account.clone(),
                        amount: *amount,
                    })
                    .collect(),
                direct_wip: p.own[k].direct,
                cells: p.cells[k].iter().map(cell).collect(),
                opening: 0,
                added: 0,
                received: 0,
                wip: 0,
                finished: 0,
                unit_cost: None,
            };
            totals(&mut out, x.completed);
            out
        })
        .collect();
    StageRunView {
        id: 0,
        route_id: p.route.0,
        route_code: p.route.1.clone(),
        route_name: p.route.2.clone(),
        month: p.month.clone(),
        acct_wip: p.wip.clone(),
        acct_finished: p.finished.clone(),
        memo: p.memo.clone(),
        steps,
        voucher_id: None,
        voucher_no: None,
        status: "preview".to_owned(),
        cancel_reason: String::new(),
        warnings: p.warnings.clone(),
    }
}

pub(super) async fn run(c: &mut SqliteConnection, id: i64) -> Result<StageRunView, AppError> {
    let r = sqlx::query(
        "SELECT r.*, t.code AS route_code, t.name AS route_name, v.voucher_no AS vno FROM stage_run r \
         JOIN stage_route t ON t.id = r.route_id LEFT JOIN voucher v ON v.id = r.voucher_id WHERE r.id = ?1",
    )
    .bind(id)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?
    .ok_or_else(|| AppError::not_found("lần tính giá thành"))?;
    let route: i64 = col(&r, "route_id")?;
    let month: String = col(&r, "month")?;
    let defs = steps_of(c, route).await?;
    let before: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM stage_run WHERE route_id = ?1 AND status = 'posted' AND month < ?2 ORDER BY month DESC LIMIT 1",
    )
    .bind(route)
    .bind(&month)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    let mut steps = Vec::with_capacity(defs.len());
    let mut incoming = Decimal::ZERO;
    for s in &defs {
        let q = sqlx::query("SELECT * FROM stage_run_step WHERE run_id = ?1 AND step_id = ?2")
            .bind(id)
            .bind(s.id)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
        let Some(q) = q else { continue };
        let open_qty: Option<String> = sqlx::query_scalar(
            "SELECT wip_qty FROM stage_run_step WHERE run_id = ?1 AND step_id = ?2",
        )
        .bind(before)
        .bind(s.id)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?;
        let lines: Vec<(String, i64)> = sqlx::query_as(
            "SELECT account, amount FROM stage_run_line WHERE run_id = ?1 AND step_id = ?2 ORDER BY account",
        )
        .bind(id)
        .bind(s.id)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        let cells: Vec<(i64, String, i64, i64, i64, i64, i64)> = sqlx::query_as(
            "SELECT o.seq, x.element, x.opening, x.added, x.wip, x.stocked, x.moved FROM stage_run_cost x \
             JOIN stage_step o ON o.id = x.origin_id WHERE x.run_id = ?1 AND x.step_id = ?2 \
             ORDER BY o.seq, CASE x.element WHEN 'material' THEN 1 WHEN 'labor' THEN 2 WHEN 'machine' THEN 3 ELSE 4 END",
        )
        .bind(id)
        .bind(s.id)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        let completed: String = col(&q, "completed")?;
        let stocked: String = col(&q, "stocked_qty")?;
        let done = Decimal::from_str(&completed).unwrap_or(Decimal::ZERO);
        let mut out = StageRunStep {
            step_id: s.id,
            seq: s.seq,
            name: s.name.clone(),
            cost_object: s.cost_object.clone(),
            item: col(&q, "item")?,
            wip_open_qty: open_qty.unwrap_or_default(),
            received_qty: incoming.normalize().to_string(),
            completed,
            wip_qty: col(&q, "wip_qty")?,
            wip_percent: col(&q, "wip_percent")?,
            wip_method: col(&q, "wip_method")?,
            warehouse: col(&q, "warehouse")?,
            receipt_move_id: col(&q, "receipt_move_id")?,
            lines: lines
                .into_iter()
                .map(|(account, amount)| ProdCostLine { account, amount })
                .collect(),
            direct_wip: 0,
            cells: cells
                .into_iter()
                .map(
                    |(origin, element, opening, added, wip, stocked, moved)| StageCostCell {
                        origin,
                        element,
                        opening,
                        added,
                        wip,
                        stocked,
                        moved,
                    },
                )
                .collect(),
            opening: 0,
            added: 0,
            received: 0,
            wip: 0,
            finished: 0,
            unit_cost: None,
            stocked_qty: stocked.clone(),
        };
        totals(&mut out, done);
        incoming = done - Decimal::from_str(&stocked).unwrap_or(Decimal::ZERO);
        steps.push(out);
    }
    let voucher: Option<Vec<u8>> = col(&r, "voucher_id")?;
    Ok(StageRunView {
        id,
        route_id: route,
        route_code: col(&r, "route_code")?,
        route_name: col(&r, "route_name")?,
        month,
        acct_wip: col(&r, "acct_wip")?,
        acct_finished: col(&r, "acct_finished")?,
        memo: col(&r, "memo")?,
        steps,
        voucher_id: voucher
            .map(|v| uuid_of(&v).map(|u| u.to_string()))
            .transpose()?,
        voucher_no: col(&r, "vno")?,
        status: col(&r, "status")?,
        cancel_reason: col(&r, "cancel_reason")?,
        warnings: Vec::new(),
    })
}

impl Db {
    pub(crate) async fn stage_runs(
        &self,
        _actor: &Actor,
        route: i64,
    ) -> Result<Vec<StageRunView>, AppError> {
        let mut c = self.read().await?;
        let ids: Vec<i64> = sqlx::query_scalar(
            "SELECT id FROM stage_run WHERE route_id = ?1 ORDER BY month DESC, id DESC LIMIT 60",
        )
        .bind(route)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            out.push(run(&mut c, id).await?);
        }
        Ok(out)
    }
}
