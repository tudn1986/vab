use super::*;

pub(super) async fn ensure_no_live_returns(
    c: &mut SqliteConnection,
    id: VoucherId,
    voucher_no: &str,
    what: &str,
) -> Result<(), AppError> {
    let returns = crate::trade_adjust::live_returns_of(c, id).await?;
    if returns.is_empty() {
        return Ok(());
    }
    let nos = returns.join(", ");
    Err(AppError::conflict(
        "has_dependents",
        format!(
            "Chứng từ {voucher_no} còn phiếu trả lại, giảm giá {nos}: hủy phiếu đó trước khi {what} chứng từ này."
        ),
    ))
}

pub(super) async fn ensure_not_disposal(
    c: &mut SqliteConnection,
    id: VoucherId,
) -> Result<(), AppError> {
    let found: Option<(String, String)> = sqlx::query_as(
        "SELECT v.voucher_no, a.code FROM asset_disposal_doc d JOIN asset a ON a.id = d.asset_id \
         JOIN voucher v ON v.id = d.voucher_id WHERE d.voucher_id = ?1",
    )
    .bind(id.as_uuid().as_bytes().to_vec())
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    if let Some((no, asset)) = found {
        return Err(AppError::conflict(
            "owned_by_module",
            format!(
                "Chứng từ {no} thuộc lần thanh lý tài sản {asset}: mở màn Tài sản và hủy thanh lý ở đó."
            ),
        ));
    }
    Ok(())
}

pub(crate) async fn unpost_trade_in_tx(
    c: &mut SqliteConnection,
    actor: &Actor,
    id: VoucherId,
    reason: &str,
) -> Result<TradeView, AppError> {
    let t = view_of(c, id).await?;
    if !t.active {
        return Err(AppError::conflict(
            "invalid_transition",
            format!(
                "Chứng từ {} không ở trạng thái đã ghi sổ, không bỏ ghi được.",
                t.voucher_no
            ),
        ));
    }
    if reason.trim().is_empty() {
        return Err(AppError::bad_request(
            "reason_required",
            "Phải nhập lý do bỏ ghi.",
        ));
    }
    load_input(c, id).await?;
    ensure_no_live_returns(c, id, &t.voucher_no, "bỏ ghi").await?;
    crate::purchase::drop_linked(c, actor, id, reason).await?;
    ensure_removable(c, &t, "bỏ ghi").await?;
    let f = if t.kind == "sale" {
        vab_domain::permission::Function::Sale
    } else {
        vab_domain::permission::Function::Purchase
    };
    crate::vouchers::unpost_for_edit_in_tx(c, actor, id, f, reason.trim()).await?;
    remove_moves(c, id).await?;
    crate::stock_doc::drop_links_to(c, &Src::Voucher(id.as_uuid())).await?;
    view_of(c, id).await
}

pub(crate) async fn repost_trade_in_tx(
    c: &mut SqliteConnection,
    actor: &Actor,
    id: VoucherId,
) -> Result<TradeView, AppError> {
    let t = view_of(c, id).await?;
    if t.status != "draft" {
        return Err(AppError::conflict(
            "invalid_transition",
            format!(
                "Chứng từ {} không đang bỏ ghi, không ghi lại được.",
                t.voucher_no
            ),
        ));
    }
    let input = load_input(c, id).await?;
    let kind = if t.kind == "sale" {
        Kind::Sale
    } else {
        Kind::Purchase
    };
    let (v, _) = repost_core(c, actor, id, kind, &input).await?;
    Ok(v)
}

pub(crate) async fn cancel_trade_in_tx(
    c: &mut SqliteConnection,
    actor: &Actor,
    id: VoucherId,
    input: &StockCancelInput,
) -> Result<(), AppError> {
    let t = view_of(c, id).await?;
    if t.status == "draft" {
        act_in_tx(c, actor, id, WorkflowAction::Cancel, &input.reason, None).await?;
        return Ok(());
    }
    if !t.active {
        return Err(AppError::conflict(
            "already_reversed",
            "Chứng từ đã được hủy hoặc bỏ ghi.",
        ));
    }
    crate::purchase::ensure_no_invoice_receipt(c, id).await?;
    ensure_no_live_returns(c, id, &t.voucher_no, "hủy").await?;
    crate::purchase::drop_linked(c, actor, id, &input.reason).await?;
    for mid in &t.stock_moves {
        let m = find_move(c, *mid).await?;
        if m.kind == "issue" {
            if m.amount.is_some() {
                return Err(AppError::conflict(
                    "issue_costed",
                    "Có dòng xuất kho đã tính giá vốn. Hãy hủy lần tính giá vốn chứa nó trước.",
                ));
            }
        } else {
            removable(c, &m, id).await?;
        }
    }
    act_in_tx(
        c,
        actor,
        id,
        WorkflowAction::Cancel,
        &input.reason,
        input.date,
    )
    .await?;
    remove_moves(c, id).await?;
    crate::stock_doc::drop_links_to(c, &Src::Voucher(id.as_uuid())).await?;
    Ok(())
}
