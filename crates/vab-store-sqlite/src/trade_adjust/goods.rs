use super::*;
use crate::stock::{Item, MoveChange, ensure_available, lot_picks, pool_closing, update_move};
use vab_app::stock::{IssueLotInput, StockIssueInput};
use vab_domain::VoucherId;

pub(super) struct StockReturn {
    pub(super) issue: bool,
    pub(super) item: Item,
    pub(super) warehouse: Vec<u8>,
    pub(super) warehouse_code: String,
    pub(super) qty: Decimal,
    pub(super) amount: i64,
    pub(super) account: String,
    pub(super) lot: crate::stock::Lot,
    pub(super) lots: Vec<IssueLotInput>,
    pub(super) line: usize,
}

fn end_of_books() -> Result<Date, AppError> {
    Date::from_calendar_date(9999, time::Month::December, 31).map_err(AppError::internal)
}

async fn sound(c: &mut SqliteConnection, s: &StockReturn) -> Result<bool, AppError> {
    let end = end_of_books()?;
    Ok(pool_closing(c, &s.item.id, &s.warehouse, &s.account, end)
        .await
        .is_ok_and(|(_, v)| v >= 0))
}

async fn issue(
    c: &mut SqliteConnection,
    actor: &Actor,
    date: Date,
    vid: VoucherId,
    s: &StockReturn,
) -> Result<i64, AppError> {
    crate::stock::ensure_lot(
        c,
        s.line,
        &s.item.id,
        &s.item.code,
        &s.warehouse,
        &s.lot.no,
        s.qty,
    )
    .await?;
    ensure_available(
        c,
        &s.item.id,
        &s.item.code,
        &s.warehouse,
        &s.warehouse_code,
        &s.account,
        date,
        s.qty,
    )
    .await?;
    let was_sound = sound(c, s).await?;
    let specific = s.item.method == "specific";
    let picks = lot_picks(
        c,
        &s.item,
        &s.warehouse,
        s.qty,
        &StockIssueInput {
            item: s.item.code.clone(),
            warehouse: s.warehouse_code.clone(),
            date,
            qty: s.qty.to_string(),
            memo: String::new(),
            lots: s.lots.clone(),
            inventory_account: Some(s.account.clone()),
            debit_account: None,
        },
    )
    .await?;
    let (qty_left, value_left) =
        pool_closing(c, &s.item.id, &s.warehouse, &s.account, date).await?;
    if !specific && (s.amount > value_left || (s.qty == qty_left && s.amount != value_left)) {
        return Err(AppError::conflict(
            "stock_value_negative",
            format!(
                "Dòng {}: trả lại {} đồng nhưng {} ở kho {} chỉ còn {} đơn vị trị giá {value_left} đồng. VAB chưa ghi được phần chênh lệch {} đồng: trả đúng trị giá còn lại, hoặc hỏi kế toán trưởng cách ghi phần chênh.",
                s.line,
                s.amount,
                s.item.code,
                s.warehouse_code,
                qty_left.normalize(),
                (s.amount - value_left).abs()
            ),
        ));
    }
    let id = insert_move(
        c,
        actor,
        NewMove {
            item: &s.item.id,
            warehouse: &s.warehouse,
            date,
            kind: "issue",
            qty: s.qty,
            amount: (!specific).then_some(s.amount),
            voucher: Some(vid),
            memo: &format!("Xuất kho trả lại người bán {} {}", s.item.code, s.qty),
            account: Some(&s.account),
        },
    )
    .await?;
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
    if specific {
        let (_, value_after) = pool_closing(c, &s.item.id, &s.warehouse, &s.account, date).await?;
        let cost = value_left - value_after;
        if cost != s.amount {
            return Err(AppError::conflict(
                "stock_value_negative",
                format!(
                    "Dòng {}: lô đã chọn của {} có trị giá {cost} đồng, khác số tiền trả lại {} đồng. Ghi đúng trị giá lô, chọn lô khác, hoặc hỏi kế toán trưởng cách ghi phần chênh.",
                    s.line, s.item.code, s.amount
                ),
            ));
        }
        update_move(c, id, MoveChange::Cost(s.amount, None)).await?;
    }
    if was_sound && !sound(c, s).await? {
        return Err(AppError::conflict(
            "stock_value_negative",
            format!(
                "Dòng {}: trả lại vào ngày này làm giá trị {} ở kho {} âm ở một phiếu sau đó. Đổi ngày phiếu trả lại hoặc hủy lần tính giá vốn rồi lập lại.",
                s.line, s.item.code, s.warehouse_code
            ),
        ));
    }
    Ok(id)
}

pub(super) async fn write(
    c: &mut SqliteConnection,
    actor: &Actor,
    date: Date,
    vid: VoucherId,
    moves: &[StockReturn],
) -> Result<(), AppError> {
    for s in moves {
        crate::stock::need_lot(c, s.line, &s.item.code, &s.lot.no).await?;
        let id = if s.issue {
            issue(c, actor, date, vid, s).await?
        } else {
            insert_move(
                c,
                actor,
                NewMove {
                    item: &s.item.id,
                    warehouse: &s.warehouse,
                    date,
                    kind: "receipt",
                    qty: s.qty,
                    amount: Some(s.amount),
                    voucher: Some(vid),
                    memo: &format!("Nhập lại kho hàng bán bị trả lại {} {}", s.item.code, s.qty),
                    account: Some(&s.account),
                },
            )
            .await?
        };
        crate::stock::tag_lot(c, id, &s.lot).await?;
    }
    Ok(())
}
