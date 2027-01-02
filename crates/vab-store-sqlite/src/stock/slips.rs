use super::*;

const MAX_SLIP_LINES: usize = 300;

fn check_lines(n: usize) -> Result<(), AppError> {
    if n == 0 {
        return Err(bad("Phiếu chưa có dòng hàng nào."));
    }
    if n > MAX_SLIP_LINES {
        return Err(bad(format!(
            "Một phiếu có tối đa {MAX_SLIP_LINES} dòng hàng."
        )));
    }
    Ok(())
}

fn slip_memo(memo: &str, line: &str) -> String {
    if line.trim().is_empty() {
        memo.to_owned()
    } else {
        line.to_owned()
    }
}

pub(crate) async fn receipt_account(
    c: &mut SqliteConnection,
    item: &Item,
    chosen: Option<&str>,
) -> Result<String, AppError> {
    match chosen.map(str::trim).filter(|s| !s.is_empty()) {
        Some(a) if a != item.inventory_account => {
            if item.method == "specific" {
                return Err(bad(format!(
                    "Mặt hàng {} tính giá đích danh chỉ nhập vào TK {}.",
                    item.code, item.inventory_account
                )));
            }
            check_inventory_account(c, a).await?;
            Ok(a.to_owned())
        }
        _ => Ok(item.inventory_account.clone()),
    }
}

pub(crate) async fn object_by_code(
    c: &mut SqliteConnection,
    code: Option<&str>,
) -> Result<Option<ObjectId>, AppError> {
    match code.map(str::trim).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(code) => {
            let id: Option<Vec<u8>> = sqlx::query_scalar(
                "SELECT id FROM accounting_object WHERE code = ?1 AND active = 1",
            )
            .bind(code)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
            let b = id.ok_or_else(|| AppError::not_found("đối tượng"))?;
            Ok(Some(ObjectId::from_uuid(uuid_of(&b)?)))
        }
    }
}

pub(crate) async fn issue_in_tx(
    c: &mut SqliteConnection,
    actor: &Actor,
    input: &StockIssueInput,
    qty: Decimal,
) -> Result<StockMoveView, AppError> {
    let item = item_by_code(c, &input.item).await?;
    let (wh, wh_code) = warehouse_by_code(c, &input.warehouse).await?;
    let (pool, have) = resolve_pool(
        c,
        &item.id,
        &item.code,
        &item.inventory_account,
        &wh,
        input.inventory_account.as_deref(),
    )
    .await?;
    if qty > have {
        return Err(AppError::conflict(
            "insufficient_stock",
            format!(
                "Kho {wh_code} chỉ còn {have} {}, không đủ để xuất {qty}.",
                item.code
            ),
        ));
    }
    ensure_available(
        c, &item.id, &item.code, &wh, &wh_code, &pool, input.date, qty,
    )
    .await?;
    let picks = lot_picks(c, &item, &wh, qty, input).await?;
    let debit = input
        .debit_account
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    if let Some(d) = &debit {
        check_postable(c, d, "Nợ của phiếu xuất").await?;
        if d == &pool {
            return Err(bad(format!(
                "TK Nợ {d} trùng TK kho của hàng xuất; hãy chọn TK chi phí hoặc giá vốn."
            )));
        }
    }
    let id = insert_move(
        c,
        actor,
        NewMove {
            item: &item.id,
            warehouse: &wh,
            date: input.date,
            kind: "issue",
            qty,
            amount: None,
            voucher: None,
            memo: &input.memo,
            account: Some(&pool),
        },
    )
    .await?;
    if let Some(d) = &debit {
        update_move(c, id, MoveChange::Debit(d)).await?;
    }
    for (receipt, q) in picks {
        sqlx::query(
            "INSERT INTO stock_issue_lot (issue_move_id, receipt_move_id, qty) VALUES (?1, ?2, ?3)",
        )
        .bind(id)
        .bind(receipt)
        .bind(q.to_string())
        .execute(&mut *c)
        .await
        .map_err(db)?;
    }
    audit::append(
        c,
        &actor.username,
        "stock_issue",
        &item.code,
        &qty.to_string(),
    )
    .await?;
    Ok(move_by_id(c, id).await?.view())
}

pub(crate) async fn transfer_in_tx(
    c: &mut SqliteConnection,
    actor: &Actor,
    input: &StockTransferInput,
    qty: Decimal,
) -> Result<StockTransferView, AppError> {
    let item = item_by_code(c, &input.item).await?;
    refuse_specific(&item, "chuyển kho")?;
    let (from_wh, from_code) = warehouse_by_code(c, &input.from_warehouse).await?;
    let (to_wh, to_code) = warehouse_by_code(c, &input.to_warehouse).await?;
    let (pool, have) = resolve_pool(
        c,
        &item.id,
        &item.code,
        &item.inventory_account,
        &from_wh,
        input.inventory_account.as_deref(),
    )
    .await?;
    if qty > have {
        return Err(AppError::conflict(
            "insufficient_stock",
            format!(
                "Kho {from_code} chỉ còn {have} {}, không đủ để chuyển {qty}.",
                item.code
            ),
        ));
    }
    ensure_available(
        c, &item.id, &item.code, &from_wh, &from_code, &pool, input.date, qty,
    )
    .await?;
    let memo = if input.memo.trim().is_empty() {
        format!("Chuyển kho {from_code} → {to_code} — {} {qty}", item.code)
    } else {
        input.memo.clone()
    };
    let mut ids = [0i64; 2];
    for (i, (wh, kind)) in [(&from_wh, "transfer_out"), (&to_wh, "transfer_in")]
        .into_iter()
        .enumerate()
    {
        ids[i] = insert_move(
            c,
            actor,
            NewMove {
                item: &item.id,
                warehouse: wh,
                date: input.date,
                kind,
                qty,
                amount: None,
                voucher: None,
                memo: &memo,
                account: Some(&pool),
            },
        )
        .await?;
    }
    let [out_id, in_id] = ids;
    link_pair(c, out_id, in_id).await?;
    audit::append(
        c,
        &actor.username,
        "stock_transfer",
        &item.code,
        &format!("{from_code}->{to_code} {qty}"),
    )
    .await?;
    Ok(StockTransferView {
        out_move_id: out_id,
        in_move_id: in_id,
        item: item.code,
        from_warehouse: from_code,
        to_warehouse: to_code,
        date: d2s(input.date),
        qty: qty.to_string(),
        amount: None,
        memo,
    })
}

async fn receipt_slip_in_tx(
    c: &mut SqliteConnection,
    actor: &Actor,
    input: &StockReceiptSlipInput,
    request_id: Option<&str>,
) -> Result<StockSlipView, AppError> {
    let (wh, wh_code) = warehouse_by_code(c, &input.warehouse).await?;
    let object = object_by_code(c, input.object_code.as_deref()).await?;
    let mut prepared = Vec::with_capacity(input.lines.len());
    let mut vlines = Vec::with_capacity(input.lines.len());
    for (i, l) in input.lines.iter().enumerate() {
        let qty = parse_qty(&l.qty)?;
        let amount = l.amount.unwrap_or(0);
        if amount <= 0 {
            return Err(bad(format!("Dòng {}: giá trị nhập phải lớn hơn 0.", i + 1)));
        }
        let item = item_by_code(c, &l.item).await?;
        let inv = receipt_account(c, &item, l.inventory_account.as_deref()).await?;
        let memo = if l.memo.trim().is_empty() {
            format!("Nhập kho {} — {} {}", wh_code, item.code, qty)
        } else {
            l.memo.clone()
        };
        vlines.push(VoucherLineInput {
            debit_code: Some(inv.clone()),
            credit_code: Some(input.counter_account.clone()),
            amount: Some(amount),
            credit_object: object,
            memo: memo.clone(),
            ..Default::default()
        });
        prepared.push((item, qty, amount, inv, memo));
    }
    let memo = if input.memo.trim().is_empty() {
        format!("Nhập kho {} — {} mặt hàng", wh_code, prepared.len())
    } else {
        input.memo.clone()
    };
    let saved = save_in_tx(c, actor, None, &pks(input.date, memo, vlines), request_id).await?;
    let vid = saved.voucher.id;
    let again: Vec<i64> =
        sqlx::query_scalar("SELECT id FROM stock_move WHERE voucher_id = ?1 ORDER BY id")
            .bind(vid.as_uuid().as_bytes().to_vec())
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
    let mut moves = Vec::with_capacity(prepared.len());
    if !again.is_empty() {
        for id in again {
            moves.push(move_by_id(c, id).await?.view());
        }
        return Ok(StockSlipView {
            voucher_id: Some(vid.to_string()),
            moves,
            transfers: vec![],
        });
    }
    if saved.voucher.status != VoucherStatus::Posted {
        act_in_tx(c, actor, vid, WorkflowAction::SelfPost, "", None).await?;
    }
    for (item, qty, amount, inv, memo) in &prepared {
        let id = insert_move(
            c,
            actor,
            NewMove {
                item: &item.id,
                warehouse: &wh,
                date: input.date,
                kind: "receipt",
                qty: *qty,
                amount: Some(*amount),
                voucher: Some(vid),
                memo,
                account: Some(inv),
            },
        )
        .await?;
        audit::append(
            c,
            &actor.username,
            "stock_receipt",
            &item.code,
            &qty.to_string(),
        )
        .await?;
        moves.push(move_by_id(c, id).await?.view());
    }
    Ok(StockSlipView {
        voucher_id: Some(vid.to_string()),
        moves,
        transfers: vec![],
    })
}

pub(crate) async fn cancel_receipt_slip_in_tx(
    c: &mut SqliteConnection,
    actor: &Actor,
    vid: VoucherId,
    input: &StockCancelInput,
    rewriting: bool,
) -> Result<(), AppError> {
    let ids: Vec<i64> =
        sqlx::query_scalar("SELECT id FROM stock_move WHERE voucher_id = ?1 ORDER BY id")
            .bind(vid.as_uuid().as_bytes().to_vec())
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
    let mut rows = Vec::with_capacity(ids.len());
    for id in &ids {
        let m = find_move(c, *id).await?;
        if m.kind != "receipt" {
            return Err(bad(
                "Chỉ hủy được phiếu nhập do kho tạo (có chứng từ kế toán).",
            ));
        }
        ensure_not_stocktake(c, *id).await?;
        ensure_not_assembly(c, *id).await?;
        if rewriting {
            ensure_receipt_unused(c, &m).await?;
        } else {
            ensure_receipt_editable(c, &m).await?;
        }
        rows.push(m);
    }
    if rows.is_empty() {
        return Err(bad("Phiếu nhập không còn dòng nào."));
    }
    act_in_tx(
        c,
        actor,
        vid,
        WorkflowAction::Cancel,
        &input.reason,
        input.date,
    )
    .await?;
    let left = Affected::of(c, &ids).await?;
    delete_moves(c, &ids).await?;
    if !rewriting {
        left.ensure_not_short(c, receipt_needed).await?;
    }
    for m in &rows {
        audit::append(
            c,
            &actor.username,
            "stock_receipt_cancelled",
            &m.item,
            &input.reason,
        )
        .await?;
    }
    Ok(())
}

fn request_key(request_id: Option<&str>) -> Result<Option<&str>, AppError> {
    match request_id.map(str::trim).filter(|s| !s.is_empty()) {
        Some(k) if k.chars().count() > 100 => {
            Err(bad("Khóa chống gửi trùng dài tối đa 100 ký tự."))
        }
        k => Ok(k),
    }
}

async fn slip_replay(
    c: &mut SqliteConnection,
    actor: &Actor,
    kind: &str,
    request_id: Option<&str>,
) -> Result<Option<StockSlipView>, AppError> {
    let Some(key) = request_key(request_id)? else {
        return Ok(None);
    };
    let found: Option<String> = sqlx::query_scalar(
        "SELECT move_ids FROM slip_request WHERE username = ?1 AND kind = ?2 AND request_id = ?3",
    )
    .bind(&actor.username)
    .bind(kind)
    .bind(key)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    let Some(raw) = found else {
        return Ok(None);
    };
    let ids: Vec<i64> =
        serde_json::from_str(&raw).map_err(|e| AppError::internal(e.to_string()))?;
    let gone = || {
        AppError::conflict(
            "request_already_used",
            "Khóa chống gửi trùng này đã dùng cho một phiếu nay đã hủy. Hãy lập phiếu mới.",
        )
    };
    let mut view = StockSlipView {
        voucher_id: None,
        moves: vec![],
        transfers: vec![],
    };
    for id in ids {
        let m = move_by_id(c, id).await.map_err(|_| gone())?;
        if kind == "issue" {
            view.moves.push(m.view());
            continue;
        }
        let pair = m.pair_move_id.ok_or_else(gone)?;
        let inn = move_by_id(c, pair).await.map_err(|_| gone())?;
        view.transfers.push(StockTransferView {
            out_move_id: m.id,
            in_move_id: inn.id,
            item: m.item.clone(),
            from_warehouse: m.warehouse.clone(),
            to_warehouse: inn.warehouse.clone(),
            date: d2s(m.date),
            qty: m.qty.to_string(),
            amount: inn.amount,
            memo: m.memo.clone(),
        });
    }
    Ok(Some(view))
}

async fn slip_remember(
    c: &mut SqliteConnection,
    actor: &Actor,
    kind: &str,
    request_id: Option<&str>,
    ids: &[i64],
) -> Result<(), AppError> {
    let Some(key) = request_key(request_id)? else {
        return Ok(());
    };
    sqlx::query(
        "INSERT INTO slip_request (username, kind, request_id, move_ids, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
    )
    .bind(&actor.username)
    .bind(kind)
    .bind(key)
    .bind(serde_json::to_string(ids).map_err(|e| AppError::internal(e.to_string()))?)
    .bind(t2s(now()))
    .execute(&mut *c)
    .await
    .map_err(db)?;
    Ok(())
}

impl Db {
    pub(crate) async fn stock_receipt_slip(
        &self,
        actor: &Actor,
        input: &StockReceiptSlipInput,
        request_id: Option<&str>,
    ) -> Result<StockSlipView, AppError> {
        check_lines(input.lines.len())?;
        in_tx!(self, |tx| {
            let c = tx.c();
            receipt_slip_in_tx(c, actor, input, request_id).await
        })
    }

    pub(crate) async fn stock_issue_slip(
        &self,
        actor: &Actor,
        input: &StockIssueSlipInput,
        request_id: Option<&str>,
    ) -> Result<StockSlipView, AppError> {
        check_lines(input.lines.len())?;
        let mut qtys = Vec::with_capacity(input.lines.len());
        for l in &input.lines {
            qtys.push(parse_qty(&l.qty)?);
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            if let Some(v) = slip_replay(c, actor, "issue", request_id).await? {
                return Ok(v);
            }
            crate::dimensions::check_dims(c, &input.dims, 1).await?;
            let mut moves = Vec::with_capacity(qtys.len());
            for (l, qty) in input.lines.iter().zip(&qtys) {
                let one = StockIssueInput {
                    item: l.item.clone(),
                    warehouse: input.warehouse.clone(),
                    date: input.date,
                    qty: l.qty.clone(),
                    memo: slip_memo(&input.memo, &l.memo),
                    lots: l.lots.clone(),
                    inventory_account: l.inventory_account.clone(),
                    debit_account: l
                        .debit_account
                        .clone()
                        .filter(|s| !s.trim().is_empty())
                        .or_else(|| input.debit_account.clone()),
                };
                moves.push(issue_in_tx(c, actor, &one, *qty).await?);
            }
            let ids: Vec<i64> = moves.iter().map(|m| m.id).collect();
            if !input.dims.is_empty() {
                let json = serde_json::to_string(&input.dims).map_err(AppError::internal)?;
                for id in &ids {
                    update_move(c, *id, MoveChange::Dims(&json)).await?;
                }
            }
            slip_remember(c, actor, "issue", request_id, &ids).await?;
            Ok::<StockSlipView, AppError>(StockSlipView {
                voucher_id: None,
                moves,
                transfers: vec![],
            })
        })
    }

    pub(crate) async fn stock_transfer_slip(
        &self,
        actor: &Actor,
        input: &StockTransferSlipInput,
        request_id: Option<&str>,
    ) -> Result<StockSlipView, AppError> {
        check_lines(input.lines.len())?;
        if input.from_warehouse.trim() == input.to_warehouse.trim() {
            return Err(bad("Kho nguồn và kho đích phải khác nhau."));
        }
        let mut qtys = Vec::with_capacity(input.lines.len());
        for l in &input.lines {
            qtys.push(parse_qty(&l.qty)?);
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            if let Some(v) = slip_replay(c, actor, "transfer", request_id).await? {
                return Ok(v);
            }
            let mut transfers = Vec::with_capacity(qtys.len());
            for (l, qty) in input.lines.iter().zip(&qtys) {
                let one = StockTransferInput {
                    item: l.item.clone(),
                    from_warehouse: input.from_warehouse.clone(),
                    to_warehouse: input.to_warehouse.clone(),
                    date: input.date,
                    qty: l.qty.clone(),
                    memo: slip_memo(&input.memo, &l.memo),
                    inventory_account: l.inventory_account.clone(),
                };
                transfers.push(transfer_in_tx(c, actor, &one, *qty).await?);
            }
            let ids: Vec<i64> = transfers.iter().map(|t| t.out_move_id).collect();
            slip_remember(c, actor, "transfer", request_id, &ids).await?;
            Ok::<StockSlipView, AppError>(StockSlipView {
                voucher_id: None,
                moves: vec![],
                transfers,
            })
        })
    }
}
