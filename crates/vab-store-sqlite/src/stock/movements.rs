use super::*;

impl Db {
    pub(crate) async fn stock_opening(
        &self,
        actor: &Actor,
        input: &StockOpeningInput,
    ) -> Result<StockMoveView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            opening_in_tx(c, actor, input).await
        })
    }

    pub(crate) async fn stock_cancel_opening(
        &self,
        actor: &Actor,
        move_id: i64,
    ) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let m = find_move(c, move_id).await?;
            if m.kind != "opening" {
                return Err(bad("Đây không phải dòng tồn kho đầu kỳ."));
            }
            let ctx = crate::posting::context_for(c, m.date, None).await?;
            vab_domain::posting::check_period(&ctx, m.date)?;
            let (item_id, wh_id, _) = pair_of(c, move_id).await?;
            opening_removable(c, &item_id, &wh_id).await?;
            delete_moves(c, &[move_id]).await?;
            audit::append(
                c,
                &actor.username,
                "stock_opening_cancelled",
                &m.item,
                &format!("{} {} {}", m.warehouse, m.qty, m.amount.unwrap_or(0)),
            )
            .await?;
            Ok::<(), AppError>(())
        })
    }

    pub(crate) async fn stock_receipt(
        &self,
        actor: &Actor,
        input: &StockReceiptInput,
        request_id: Option<&str>,
    ) -> Result<StockMoveView, AppError> {
        let qty = parse_qty(&input.qty)?;
        if input.amount <= 0 {
            return Err(bad("Giá trị phiếu nhập phải lớn hơn 0."));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            receipt_in_tx(c, actor, input, request_id, qty).await
        })
    }

    pub(crate) async fn stock_issue(
        &self,
        actor: &Actor,
        input: &StockIssueInput,
    ) -> Result<StockMoveView, AppError> {
        let qty = parse_qty(&input.qty)?;
        in_tx!(self, |tx| {
            let c = tx.c();
            issue_in_tx(c, actor, input, qty).await
        })
    }

    pub(crate) async fn stock_transfer(
        &self,
        actor: &Actor,
        input: &StockTransferInput,
    ) -> Result<StockTransferView, AppError> {
        let qty = parse_qty(&input.qty)?;
        if input.from_warehouse.trim() == input.to_warehouse.trim() {
            return Err(bad("Kho nguồn và kho đích phải khác nhau."));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            transfer_in_tx(c, actor, input, qty).await
        })
    }

    pub(crate) async fn stock_cancel_transfer(
        &self,
        actor: &Actor,
        move_id: i64,
    ) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let m = find_move(c, move_id).await?;
            if m.kind != "transfer_out" && m.kind != "transfer_in" {
                return Err(bad("Đây không phải phiếu chuyển kho."));
            }
            ensure_not_doc(&m).await?;
            let pair_id = m
                .pair_move_id
                .ok_or_else(|| AppError::internal("phiếu chuyển kho thiếu dòng cặp"))?;
            if m.amount.is_some() || find_move(c, pair_id).await?.amount.is_some() {
                return Err(AppError::conflict(
                    "issue_costed",
                    "Phiếu chuyển kho đã tính giá vốn. Hãy hủy lần tính giá vốn chứa nó trước.",
                ));
            }
            let ids = [move_id, pair_id];
            let left = Affected::of(c, &ids).await?;
            delete_moves(c, &ids).await?;
            left.ensure_not_short(c, |code, kho| {
                format!("Kho {kho} đã xuất hàng {code} của phiếu chuyển này. Hãy hủy phiếu xuất đó trước.")
            })
            .await?;
            audit::append(
                c,
                &actor.username,
                "stock_transfer_cancelled",
                &m.item,
                &m.qty.to_string(),
            )
            .await?;
            Ok::<(), AppError>(())
        })
    }

    pub(crate) async fn stock_lots(
        &self,
        _actor: &Actor,
        item: &str,
        warehouse: &str,
    ) -> Result<Vec<StockLotView>, AppError> {
        let mut r = self.read().await?;
        let it = item_by_code(&mut r, item).await?;
        let (wh, _) = warehouse_by_code(&mut r, warehouse).await?;
        let sql = crate::sqlsafe::sql(&[
            MOVE_SELECT,
            " WHERE m.item_id = ?1 AND m.warehouse_id = ?2 AND m.kind IN ('opening','receipt') ORDER BY m.move_date, m.id",
        ]);
        let rows = sqlx::query(sql)
            .bind(&it.id)
            .bind(&wh)
            .fetch_all(&mut *r)
            .await
            .map_err(db)?;
        let mut out = Vec::new();
        for row in &rows {
            let m = read_move(row)?;
            let rem = lot_remaining(&mut r, m.id, m.qty).await?;
            if rem > Decimal::ZERO {
                out.push(StockLotView {
                    move_id: m.id,
                    date: d2s(m.date),
                    kind: m.kind.clone(),
                    qty: m.qty.normalize().to_string(),
                    remaining_qty: rem.normalize().to_string(),
                    amount: m.amount.unwrap_or(0),
                    memo: m.memo.clone(),
                });
            }
        }
        Ok(out)
    }
}
