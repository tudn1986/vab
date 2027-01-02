use super::*;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Lot {
    pub(crate) no: String,
    pub(crate) expiry: Option<String>,
}

pub(crate) fn clean_lot(n: usize, no: &str, expiry: Option<&str>) -> Result<Lot, AppError> {
    let no = no.trim();
    if no.chars().count() > 60 {
        return Err(bad(format!("Dòng {n}: số lô tối đa 60 ký tự.")));
    }
    let expiry = match expiry.map(str::trim).filter(|s| !s.is_empty()) {
        None => None,
        Some(d) => {
            Some(d2s(s2d(d).map_err(|_| {
                bad(format!("Dòng {n}: hạn dùng không hợp lệ: {d}"))
            })?))
        }
    };
    if no.is_empty() && expiry.is_some() {
        return Err(bad(format!(
            "Dòng {n}: có hạn dùng thì phải có số lô đi kèm."
        )));
    }
    Ok(Lot {
        no: no.to_owned(),
        expiry,
    })
}

pub(crate) async fn lot_required(c: &mut SqliteConnection, code: &str) -> Result<bool, AppError> {
    let v: Option<String> = sqlx::query_scalar(
        "SELECT CAST(json_extract(data, '$.lot_tracked') AS TEXT) FROM catalog_ext WHERE kind = 'item' AND key = ?1",
    )
    .bind(code)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?
    .flatten();
    Ok(v.as_deref() == Some("1"))
}

pub(crate) async fn need_lot(
    c: &mut SqliteConnection,
    n: usize,
    code: &str,
    lot: &str,
) -> Result<(), AppError> {
    if lot.trim().is_empty() && lot_required(c, code).await? {
        return Err(AppError::bad_request(
            "lot_required",
            format!("Dòng {n}: mặt hàng {code} theo dõi theo số lô, hãy nhập số lô."),
        ));
    }
    Ok(())
}

pub(crate) async fn lot_left(
    c: &mut SqliteConnection,
    item: &[u8],
    warehouse: &[u8],
    lot: &str,
    without: Option<i64>,
) -> Result<Decimal, AppError> {
    let rows: Vec<(i64, String, String)> = sqlx::query_as(
        "SELECT id, kind, qty FROM stock_move WHERE item_id = ?1 AND warehouse_id = ?2 AND lot_no = ?3",
    )
    .bind(item)
    .bind(warehouse)
    .bind(lot)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut have = Decimal::ZERO;
    for (id, kind, q) in rows {
        if Some(id) == without {
            continue;
        }
        let q = Decimal::from_str(&q).map_err(AppError::internal)?;
        if is_outflow(&kind) {
            have -= q;
        } else {
            have += q;
        }
    }
    Ok(have)
}

pub(crate) async fn ensure_lot(
    c: &mut SqliteConnection,
    n: usize,
    item: &[u8],
    code: &str,
    warehouse: &[u8],
    lot: &str,
    qty: Decimal,
) -> Result<(), AppError> {
    let lot = lot.trim();
    if lot.is_empty() {
        return Ok(());
    }
    let have = lot_left(c, item, warehouse, lot, None).await?;
    if qty > have {
        return Err(AppError::conflict(
            "insufficient_lot",
            format!(
                "Dòng {n}: lô {lot} của {code} chỉ còn {}, không đủ để xuất {qty}.",
                have.normalize()
            ),
        ));
    }
    Ok(())
}

pub(crate) async fn tag_lot(
    c: &mut SqliteConnection,
    move_id: i64,
    lot: &Lot,
) -> Result<(), AppError> {
    if lot.no.is_empty() {
        return Ok(());
    }
    update_move(c, move_id, MoveChange::Lot(&lot.no, lot.expiry.as_deref())).await
}

pub(crate) async fn copy_lot(c: &mut SqliteConnection, from: i64, to: i64) -> Result<(), AppError> {
    let (no, expiry): (String, Option<String>) =
        sqlx::query_as("SELECT lot_no, expiry FROM stock_move WHERE id = ?1")
            .bind(from)
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
    update_move(c, to, MoveChange::Lot(&no, expiry.as_deref())).await
}

pub(super) fn lot_in_use(lot: &str, code: &str) -> AppError {
    AppError::conflict(
        "lot_in_use",
        format!("Lô {lot} của {code} đã được xuất. Hãy hủy phiếu xuất lô đó trước."),
    )
}

pub(crate) async fn ensure_lot_removable(
    c: &mut SqliteConnection,
    move_id: i64,
) -> Result<(), AppError> {
    let (item, wh, lot, code): (Vec<u8>, Vec<u8>, String, String) = sqlx::query_as(
        "SELECT m.item_id, m.warehouse_id, m.lot_no, i.code FROM stock_move m JOIN stock_item i ON i.id = m.item_id WHERE m.id = ?1",
    )
    .bind(move_id)
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    if !lot.is_empty() && lot_left(c, &item, &wh, &lot, Some(move_id)).await? < Decimal::ZERO {
        return Err(lot_in_use(&lot, &code));
    }
    Ok(())
}
