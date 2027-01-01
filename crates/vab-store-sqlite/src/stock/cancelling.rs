use super::*;

impl Db {
    pub(crate) async fn stock_cancel_issue(
        &self,
        actor: &Actor,
        move_id: i64,
    ) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let m = find_move(c, move_id).await?;
            if m.kind != "issue" {
                return Err(bad("Đây không phải phiếu xuất."));
            }
            ensure_not_doc(&m).await?;
            ensure_not_stocktake(c, move_id).await?;
            ensure_not_assembly(c, move_id).await?;
            if m.voucher_id.is_some() {
                return Err(AppError::conflict(
                    "owned_by_trade",
                    "Phiếu xuất này thuộc một chứng từ bán hàng. Hãy hủy chứng từ bán hàng.",
                ));
            }
            if m.amount.is_some() {
                return Err(AppError::conflict(
                    "issue_costed",
                    "Phiếu xuất đã tính giá vốn. Hãy hủy lần tính giá vốn chứa nó trước.",
                ));
            }
            delete_moves(c, &[move_id]).await?;
            audit::append(
                c,
                &actor.username,
                "stock_issue_cancelled",
                &m.item,
                &m.qty.to_string(),
            )
            .await?;
            Ok::<(), AppError>(())
        })
    }

    pub(crate) async fn stock_cancel_receipt(
        &self,
        actor: &Actor,
        move_id: i64,
        input: &StockCancelInput,
    ) -> Result<(), AppError> {
        if input.reason.trim().is_empty() {
            return Err(AppError::bad_request(
                "reason_required",
                "Phải nhập lý do hủy phiếu nhập.",
            ));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            ensure_not_doc(&find_move(c, move_id).await?).await?;
            ensure_not_owned_move(c, move_id).await?;
            cancel_receipt_in_tx(c, actor, move_id, input).await
        })
    }

    pub(crate) async fn stock_costing_runs(
        &self,
        _actor: &Actor,
    ) -> Result<Vec<CostingRunView>, AppError> {
        let mut r = self.read().await?;
        let rows = sqlx::query(
            "SELECT v.id AS id, v.voucher_no AS no, v.voucher_date AS d, COUNT(*) AS n, COALESCE(SUM(m.amount), 0) AS total \
             FROM stock_move m JOIN voucher v ON v.id = m.costed_voucher_id \
             GROUP BY v.id, v.voucher_no, v.voucher_date ORDER BY v.voucher_date, v.id",
        )
        .fetch_all(&mut *r)
        .await
        .map_err(db)?;
        rows.iter()
            .map(|x| {
                Ok(CostingRunView {
                    voucher_id: get_voucher_id(x, "id")?.to_string(),
                    voucher_no: col(x, "no")?,
                    date: col(x, "d")?,
                    issues: col(x, "n")?,
                    total_cost: col(x, "total")?,
                })
            })
            .collect()
    }

    pub(crate) async fn stock_cancel_costing(
        &self,
        actor: &Actor,
        voucher: VoucherId,
        input: &StockCancelInput,
    ) -> Result<(), AppError> {
        if input.reason.trim().is_empty() {
            return Err(AppError::bad_request(
                "reason_required",
                "Phải nhập lý do hủy tính giá vốn.",
            ));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            costing_cancel_in_tx(c, actor, voucher, input).await
        })
    }
}

pub(crate) async fn costing_cancel_in_tx(
    c: &mut SqliteConnection,
    actor: &Actor,
    voucher: VoucherId,
    input: &StockCancelInput,
) -> Result<(), AppError> {
    let blob = voucher.as_uuid().as_bytes().to_vec();
    let rows: Vec<(i64, String)> =
        sqlx::query_as("SELECT id, move_date FROM stock_move WHERE costed_voucher_id = ?1")
            .bind(&blob)
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
    if rows.is_empty() {
        return Err(AppError::not_found("lần tính giá vốn"));
    }
    let days = rows
        .iter()
        .map(|r| s2d(&r.1))
        .collect::<Result<Vec<_>, _>>()?;
    ensure_days_open(c, days).await?;
    let latest: Vec<u8> = sqlx::query_scalar(
        "SELECT v.id FROM stock_move m JOIN voucher v ON v.id = m.costed_voucher_id \
         ORDER BY v.voucher_date DESC, v.id DESC LIMIT 1",
    )
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    if latest != blob {
        return Err(AppError::conflict(
            "not_latest_costing",
            "Chỉ hủy được lần tính giá vốn gần nhất. Hãy hủy các lần sau nó trước.",
        ));
    }
    let used: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM assembly_line l JOIN assembly a ON a.id = l.assembly_id JOIN stock_move m ON m.id = l.move_id \
         WHERE a.status = 'completed' AND m.costed_voucher_id = ?1",
    )
    .bind(&blob)
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    if used > 0 {
        return Err(AppError::conflict(
            "assembly_completed",
            "Có phiếu lắp ráp/tháo dỡ đã hoàn tất dùng giá vốn của lần tính này. Hãy hủy hoàn tất phiếu đó trước.",
        ));
    }
    act_in_tx(
        c,
        actor,
        voucher,
        WorkflowAction::Cancel,
        &input.reason,
        input.date,
    )
    .await?;
    for (id, _) in &rows {
        update_move(c, *id, MoveChange::Uncost).await?;
    }
    audit::append(
        c,
        &actor.username,
        "stock_costing_cancelled",
        &voucher.to_string(),
        &input.reason,
    )
    .await?;
    Ok(())
}
