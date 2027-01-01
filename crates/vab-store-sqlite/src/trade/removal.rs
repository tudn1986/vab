use super::*;
use crate::stock::{Affected, MoveChange, delete_moves, receipt_needed, update_move};

pub(super) async fn pools_of_voucher(
    c: &mut SqliteConnection,
    id: VoucherId,
) -> Result<Vec<(Vec<u8>, Vec<u8>, String)>, AppError> {
    sqlx::query_as(
        "SELECT DISTINCT m.item_id, m.warehouse_id, COALESCE(m.inventory_account, i.inventory_account) \
         FROM stock_move m JOIN stock_item i ON i.id = m.item_id WHERE m.voucher_id = ?1",
    )
    .bind(id.as_uuid().as_bytes().to_vec())
    .fetch_all(&mut *c)
    .await
    .map_err(db)
}

pub(super) async fn keep_order(
    c: &mut SqliteConnection,
    id: VoucherId,
    old: &[i64],
) -> Result<(), AppError> {
    if old.is_empty() {
        return Ok(());
    }
    let ids: Vec<i64> =
        sqlx::query_scalar("SELECT id FROM stock_move WHERE voucher_id = ?1 ORDER BY id")
            .bind(id.as_uuid().as_bytes().to_vec())
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
    for (k, mid) in ids.iter().enumerate() {
        let ord = old.get(k).or_else(|| old.last()).copied();
        update_move(c, *mid, MoveChange::Order(ord)).await?;
    }
    Ok(())
}

pub(super) async fn explain(c: &mut SqliteConnection, id: VoucherId, e: AppError) -> AppError {
    if !matches!(
        e.code,
        "would_go_negative" | "receipt_in_use" | "lot_in_use"
    ) {
        return e;
    }
    let nos = crate::stock_doc::issued_nos(c, &Src::Voucher(id.as_uuid()))
        .await
        .unwrap_or_default();
    if nos.is_empty() {
        e
    } else {
        AppError::conflict(
            e.code,
            format!("{} Phiếu xuất liên kết cần xem: {nos}.", e.message_vi),
        )
    }
}

pub(super) async fn removable(
    c: &mut SqliteConnection,
    m: &MoveRow,
    id: VoucherId,
) -> Result<(), AppError> {
    match ensure_receipt_editable(c, m).await {
        Err(e) => Err(explain(c, id, e).await),
        Ok(()) => Ok(()),
    }
}

pub(super) async fn drop_moves(c: &mut SqliteConnection, id: VoucherId) -> Result<(), AppError> {
    let ids: Vec<i64> = sqlx::query_scalar("SELECT id FROM stock_move WHERE voucher_id = ?1")
        .bind(id.as_uuid().as_bytes().to_vec())
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
    delete_moves(c, &ids).await
}

pub(super) async fn remove_moves(c: &mut SqliteConnection, id: VoucherId) -> Result<(), AppError> {
    let added: Vec<i64> =
        sqlx::query_scalar("SELECT id FROM stock_move WHERE voucher_id = ?1 AND kind <> 'issue'")
            .bind(id.as_uuid().as_bytes().to_vec())
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
    let affected = Affected::of(c, &added).await?;
    drop_moves(c, id).await?;
    match affected.ensure_not_short(c, receipt_needed).await {
        Err(e) => Err(explain(c, id, e).await),
        Ok(()) => Ok(()),
    }
}

pub(super) async fn ensure_removable(
    c: &mut SqliteConnection,
    t: &TradeView,
    what: &str,
) -> Result<(), AppError> {
    let vid: VoucherId = t
        .voucher_id
        .parse()
        .map_err(|_| AppError::internal("mã chứng từ"))?;
    crate::purchase::ensure_no_invoice_receipt(c, vid).await?;
    for mid in &t.stock_moves {
        let m = find_move(c, *mid).await?;
        if m.kind == "issue" {
            if m.amount.is_some() {
                return Err(AppError::conflict(
                    "issue_costed",
                    format!(
                        "Có dòng xuất kho đã tính giá vốn. Hãy hủy lần tính giá vốn chứa nó trước khi {what}."
                    ),
                ));
            }
        } else {
            removable(c, &m, vid).await?;
        }
    }
    Ok(())
}
