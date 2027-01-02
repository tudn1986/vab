use super::*;

pub(crate) fn bad(msg: impl Into<String>) -> AppError {
    AppError::bad_request("invalid_input", msg)
}

pub(crate) fn clean_code(s: &str, what: &str) -> Result<String, AppError> {
    let t = s.trim();
    if t.is_empty() || t.chars().count() > 40 || t.chars().any(char::is_whitespace) {
        return Err(bad(format!(
            "Mã {what} không hợp lệ: không được để trống, không chứa khoảng trắng, tối đa 40 ký tự."
        )));
    }
    Ok(t.to_owned())
}

pub(crate) fn parse_qty(s: &str) -> Result<Decimal, AppError> {
    let d = Decimal::from_str(s.trim()).map_err(|_| bad(format!("Số lượng không hợp lệ: {s}")))?;
    if d <= Decimal::ZERO || d.scale() > 4 {
        return Err(bad(
            "Số lượng phải lớn hơn 0 và có tối đa 4 chữ số thập phân.",
        ));
    }
    Ok(d.normalize())
}

pub(crate) struct Item {
    pub(crate) id: Vec<u8>,
    pub(crate) code: String,
    pub(crate) inventory_account: String,
    pub(crate) method: String,
}

pub(crate) async fn item_by_code(c: &mut SqliteConnection, code: &str) -> Result<Item, AppError> {
    find_item(c, code, true).await
}

pub(crate) async fn any_item_by_code(
    c: &mut SqliteConnection,
    code: &str,
) -> Result<Item, AppError> {
    find_item(c, code, false).await
}

async fn find_item(
    c: &mut SqliteConnection,
    code: &str,
    active_only: bool,
) -> Result<Item, AppError> {
    let r = sqlx::query(
        "SELECT id, code, inventory_account, method FROM stock_item WHERE code = ?1 AND (active = 1 OR NOT ?2)",
    )
    .bind(code.trim())
    .bind(active_only)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?
    .ok_or_else(|| AppError::not_found("mặt hàng"))?;
    Ok(Item {
        id: col(&r, "id")?,
        code: col(&r, "code")?,
        inventory_account: col(&r, "inventory_account")?,
        method: col(&r, "method")?,
    })
}

pub(crate) async fn warehouse_by_code(
    c: &mut SqliteConnection,
    code: &str,
) -> Result<(Vec<u8>, String), AppError> {
    find_warehouse(c, code, true).await
}

pub(crate) async fn any_warehouse_by_code(
    c: &mut SqliteConnection,
    code: &str,
) -> Result<(Vec<u8>, String), AppError> {
    find_warehouse(c, code, false).await
}

async fn find_warehouse(
    c: &mut SqliteConnection,
    code: &str,
    active_only: bool,
) -> Result<(Vec<u8>, String), AppError> {
    let r =
        sqlx::query("SELECT id, code FROM warehouse WHERE code = ?1 AND (active = 1 OR NOT ?2)")
            .bind(code.trim())
            .bind(active_only)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?
            .ok_or_else(|| AppError::not_found("kho"))?;
    Ok((col(&r, "id")?, col(&r, "code")?))
}

pub(super) async fn check_postable(
    c: &mut SqliteConnection,
    code: &str,
    what: &str,
) -> Result<(), AppError> {
    let n: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM account a WHERE a.code = ?1 AND a.active = 1 \
         AND NOT EXISTS (SELECT 1 FROM account k WHERE k.parent_id = a.id)",
    )
    .bind(code)
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    if n == 0 {
        return Err(bad(format!(
            "Tài khoản {what} {code} không dùng để hạch toán được (không tồn tại, ngừng theo dõi hoặc còn tài khoản con)."
        )));
    }
    Ok(())
}

pub(crate) struct MoveRow {
    pub(crate) id: i64,
    pub(crate) item: String,
    pub(crate) warehouse: String,
    pub(crate) date: Date,
    pub(crate) kind: String,
    pub(crate) qty: Decimal,
    pub(crate) amount: Option<i64>,
    pub(crate) voucher_id: Option<VoucherId>,
    pub(crate) costed_voucher_id: Option<VoucherId>,
    pub(crate) pair_move_id: Option<i64>,
    pub(crate) debit_account: Option<String>,
    pub(crate) memo: String,
    pub(crate) inventory_account: String,
    pub(crate) dims: String,
    pub(crate) adjust_of: Option<i64>,
    pub(crate) transit_of: Option<i64>,
    pub(crate) returned: bool,
    pub(crate) doc_id: Option<i64>,
    pub(crate) doc_no: Option<String>,
    pub(crate) doc_object: Option<ObjectId>,
}

impl MoveRow {
    pub(crate) fn label(&self) -> String {
        let what = match self.kind.as_str() {
            "issue" => "phiếu xuất",
            "transfer_out" | "transfer_in" => "phiếu chuyển kho",
            "opening" => "tồn đầu kỳ",
            _ => "phiếu nhập",
        };
        match &self.doc_no {
            Some(no) => format!("{what} {no} ngày {}", d2s(self.date)),
            None => format!("{what} ngày {}", d2s(self.date)),
        }
    }

    pub(crate) fn view(&self) -> StockMoveView {
        StockMoveView {
            id: self.id,
            item: self.item.clone(),
            warehouse: self.warehouse.clone(),
            date: d2s(self.date),
            kind: self.kind.clone(),
            qty: self.qty.to_string(),
            amount: self.amount,
            voucher_id: self.voucher_id.map(|v| v.to_string()),
            costed_voucher_id: self.costed_voucher_id.map(|v| v.to_string()),
            memo: self.memo.clone(),
            inventory_account: self.inventory_account.clone(),
            adjust_of: self.adjust_of,
            transit_of: self.transit_of,
        }
    }

    pub(crate) fn flow(&self, resolved: Option<i64>) -> Flow {
        if let Some(lot) = self.adjust_of {
            return Flow::Adjust {
                amount: self.amount.unwrap_or(0),
                lot: Some(lot as u64),
            };
        }
        if let (true, Some(amount)) = (self.fixed_cost() && is_outflow(&self.kind), self.amount) {
            return Flow::FixedIssue {
                qty: self.qty,
                amount,
                lot: self.transit_of.map(|lot| lot as u64),
            };
        }
        if is_outflow(&self.kind) {
            Flow::Issue { qty: self.qty }
        } else {
            Flow::Receipt {
                qty: self.qty,
                amount: self.amount.or(resolved).unwrap_or(0),
            }
        }
    }

    pub(crate) fn fixed_cost(&self) -> bool {
        self.transit_of.is_some() || self.returned
    }
}

pub(super) const MOVE_SELECT: &str = "SELECT m.id, i.code AS item, w.code AS warehouse, m.move_date, m.kind, m.qty, m.amount, \
     m.voucher_id, m.costed_voucher_id, m.pair_move_id, m.debit_account, m.memo, m.dims, m.adjust_of, m.transit_of, \
     COALESCE(m.inventory_account, i.inventory_account) AS inv_account, m.doc_id, \
     (SELECT d.doc_no FROM stock_doc d WHERE d.id = m.doc_id) AS doc_no, \
     (SELECT d.object_id FROM stock_doc d WHERE d.id = m.doc_id) AS doc_object, \
     EXISTS (SELECT 1 FROM trade_adjust_doc t WHERE t.voucher_id = m.voucher_id) AS returned \
     FROM stock_move m JOIN stock_item i ON i.id = m.item_id JOIN warehouse w ON w.id = m.warehouse_id";

pub(super) fn read_move(r: &sqlx::sqlite::SqliteRow) -> Result<MoveRow, AppError> {
    let qty: String = col(r, "qty")?;
    let date: String = col(r, "move_date")?;
    Ok(MoveRow {
        id: col(r, "id")?,
        item: col(r, "item")?,
        warehouse: col(r, "warehouse")?,
        date: s2d(&date)?,
        kind: col(r, "kind")?,
        qty: Decimal::from_str(&qty).map_err(AppError::internal)?,
        amount: col(r, "amount")?,
        voucher_id: opt_blob_id(r, "voucher_id", VoucherId::from_uuid)?,
        costed_voucher_id: opt_blob_id(r, "costed_voucher_id", VoucherId::from_uuid)?,
        pair_move_id: col(r, "pair_move_id")?,
        debit_account: col(r, "debit_account")?,
        memo: col(r, "memo")?,
        inventory_account: col(r, "inv_account")?,
        dims: col(r, "dims")?,
        adjust_of: col(r, "adjust_of")?,
        transit_of: col(r, "transit_of")?,
        returned: col::<i64>(r, "returned")? != 0,
        doc_id: col(r, "doc_id")?,
        doc_no: col(r, "doc_no")?,
        doc_object: opt_blob_id(r, "doc_object", ObjectId::from_uuid)?,
    })
}

pub(crate) async fn move_by_id(c: &mut SqliteConnection, id: i64) -> Result<MoveRow, AppError> {
    let sql = crate::sqlsafe::sql(&[MOVE_SELECT, " WHERE m.id = ?1"]);
    let r = sqlx::query(sql)
        .bind(id)
        .fetch_one(&mut *c)
        .await
        .map_err(db)?;
    read_move(&r)
}

pub(crate) fn is_outflow(kind: &str) -> bool {
    kind == "issue" || kind == "transfer_out"
}

pub(crate) async fn check_inventory_account(
    c: &mut SqliteConnection,
    code: &str,
) -> Result<(), AppError> {
    let ok = ["151", "152", "153", "155", "156", "157", "158"]
        .iter()
        .any(|p| code.starts_with(p));
    if !ok {
        return Err(bad(format!(
            "Tài khoản kho {code} không hợp lệ: chỉ dùng nhóm 151, 152, 153, 155, 156, 157, 158."
        )));
    }
    check_postable(c, code, "kho").await
}

pub(crate) async fn pool_quantities(
    c: &mut SqliteConnection,
    item: &[u8],
    warehouse: &[u8],
) -> Result<BTreeMap<String, Decimal>, AppError> {
    let rows: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT COALESCE(m.inventory_account, i.inventory_account), m.kind, m.qty \
         FROM stock_move m JOIN stock_item i ON i.id = m.item_id \
         WHERE m.item_id = ?1 AND m.warehouse_id = ?2",
    )
    .bind(item)
    .bind(warehouse)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut out: BTreeMap<String, Decimal> = BTreeMap::new();
    for (acct, kind, qty) in rows {
        let q = Decimal::from_str(&qty).map_err(AppError::internal)?;
        let e = out.entry(acct).or_insert(Decimal::ZERO);
        if is_outflow(&kind) {
            *e -= q;
        } else {
            *e += q;
        }
    }
    Ok(out)
}

pub(crate) async fn resolve_pool(
    c: &mut SqliteConnection,
    item_id: &[u8],
    item_code: &str,
    item_default: &str,
    warehouse: &[u8],
    requested: Option<&str>,
) -> Result<(String, Decimal), AppError> {
    let pools = pool_quantities(c, item_id, warehouse).await?;
    let requested = requested.map(str::trim).filter(|s| !s.is_empty());
    if let Some(a) = requested {
        if a != item_default {
            check_inventory_account(c, a).await?;
        }
        let have = pools.get(a).copied().unwrap_or(Decimal::ZERO);
        return Ok((a.to_owned(), have));
    }
    let with_stock: Vec<(&String, &Decimal)> =
        pools.iter().filter(|(_, q)| **q > Decimal::ZERO).collect();
    match with_stock.len() {
        0 => Ok((item_default.to_owned(), Decimal::ZERO)),
        1 => Ok((with_stock[0].0.clone(), *with_stock[0].1)),
        _ => {
            let list = with_stock
                .iter()
                .map(|(a, q)| format!("{a}: {}", q.normalize()))
                .collect::<Vec<_>>()
                .join("; ");
            let refuse = AppError::conflict(
                "choose_inventory_account",
                format!(
                    "Mặt hàng {item_code} đang tồn ở nhiều tài khoản kho ({list}). Hãy chọn tài khoản kho cần lấy hàng."
                ),
            );
            let (a, q) = with_stock
                .iter()
                .find(|(a, _)| a.as_str() == item_default)
                .or_else(|| with_stock.iter().max_by_key(|(_, q)| **q))
                .copied()
                .unwrap_or(with_stock[0]);
            let msg = format!(
                "{item_code} đang tồn ở nhiều tài khoản kho ({list}), đang lấy ở {a}. Chọn tài khoản kho nếu muốn lấy ở tài khoản khác."
            );
            crate::pairs::soft::pool(c, a, msg, refuse).await?;
            Ok((a.clone(), *q))
        }
    }
}

pub(crate) async fn available_at(
    c: &mut SqliteConnection,
    item: &[u8],
    warehouse: &[u8],
    account: &str,
    date: Date,
) -> Result<(Decimal, Decimal), AppError> {
    let rows: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT m.move_date, m.kind, m.qty FROM stock_move m JOIN stock_item i ON i.id = m.item_id \
         WHERE m.item_id = ?1 AND m.warehouse_id = ?2 AND COALESCE(m.inventory_account, i.inventory_account) = ?3 \
         ORDER BY m.move_date",
    )
    .bind(item)
    .bind(warehouse)
    .bind(account)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let day = d2s(date);
    let mut per_day: BTreeMap<String, Decimal> = BTreeMap::new();
    per_day.insert(day.clone(), Decimal::ZERO);
    for (d, kind, qty) in rows {
        let q = Decimal::from_str(&qty).map_err(AppError::internal)?;
        let e = per_day.entry(d).or_insert(Decimal::ZERO);
        if is_outflow(&kind) {
            *e -= q;
        } else {
            *e += q;
        }
    }
    let (mut run, mut at, mut low) = (Decimal::ZERO, Decimal::ZERO, None::<Decimal>);
    for (d, q) in per_day {
        run += q;
        if d == day {
            at = run;
        }
        if d >= day {
            low = Some(low.map_or(run, |x| x.min(run)));
        }
    }
    Ok((low.unwrap_or(at), at))
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn ensure_available(
    c: &mut SqliteConnection,
    item: &[u8],
    item_code: &str,
    warehouse: &[u8],
    wh_code: &str,
    account: &str,
    date: Date,
    qty: Decimal,
) -> Result<(), AppError> {
    let (free, at) = available_at(c, item, warehouse, account, date).await?;
    if qty <= free {
        return Ok(());
    }
    let msg = if at < qty {
        format!(
            "Đến hết ngày {} kho {wh_code} chỉ có {} {item_code}, không đủ để xuất {qty}. Kiểm tra ngày của phiếu nhập hoặc ngày phiếu này.",
            d2s(date),
            at.normalize()
        )
    } else {
        format!(
            "Xuất {qty} {item_code} ngày {} làm âm kho {wh_code} ở một phiếu xuất sau đó; chỉ xuất thêm được {} vào ngày này.",
            d2s(date),
            free.max(Decimal::ZERO).normalize()
        )
    };
    Err(AppError::conflict("insufficient_stock_at_date", msg))
}

pub(crate) type Pool = (Vec<u8>, Vec<u8>, String);

async fn first_short(
    c: &mut SqliteConnection,
    pools: &[Pool],
) -> Result<Option<(String, String, String)>, AppError> {
    for (item, wh, account) in pools {
        if goes_negative(c, item, wh, account, None).await? {
            let (code, kho): (String, String) = sqlx::query_as(
                "SELECT i.code, w.code FROM stock_item i, warehouse w WHERE i.id = ?1 AND w.id = ?2",
            )
            .bind(item)
            .bind(wh)
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
            return Ok(Some((code, kho, account.clone())));
        }
    }
    Ok(None)
}

pub(crate) async fn ensure_none_negative(
    c: &mut SqliteConnection,
    pools: &[Pool],
) -> Result<(), AppError> {
    match first_short(c, pools).await? {
        None => Ok(()),
        Some((code, kho, account)) => Err(AppError::conflict(
            "would_go_negative",
            format!(
                "Sửa như vậy làm {code} ở kho {kho} (TK {account}) âm ở một phiếu xuất. Hãy sửa phiếu xuất đó trước."
            ),
        )),
    }
}

pub(crate) struct Affected {
    pools: Vec<Pool>,
    lots: Vec<(Vec<u8>, Vec<u8>, String, String)>,
}

impl Affected {
    pub(crate) async fn of(c: &mut SqliteConnection, ids: &[i64]) -> Result<Self, AppError> {
        let list = id_list(ids)?;
        let pools = sqlx::query_as(
            "SELECT DISTINCT m.item_id, m.warehouse_id, COALESCE(m.inventory_account, i.inventory_account) \
             FROM stock_move m JOIN stock_item i ON i.id = m.item_id WHERE m.id IN (SELECT value FROM json_each(?1))",
        )
        .bind(&list)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        let lots = sqlx::query_as(
            "SELECT DISTINCT m.item_id, m.warehouse_id, m.lot_no, i.code FROM stock_move m JOIN stock_item i ON i.id = m.item_id \
             WHERE m.lot_no <> '' AND m.id IN (SELECT value FROM json_each(?1))",
        )
        .bind(&list)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        Ok(Affected { pools, lots })
    }

    pub(crate) async fn ensure_not_short(
        &self,
        c: &mut SqliteConnection,
        say: impl Fn(&str, &str) -> String,
    ) -> Result<(), AppError> {
        if let Some((code, kho, _)) = first_short(c, &self.pools).await? {
            return Err(AppError::conflict("would_go_negative", say(&code, &kho)));
        }
        for (item, wh, lot, code) in &self.lots {
            if lot_left(c, item, wh, lot, None).await? < Decimal::ZERO {
                return Err(lot_in_use(lot, code));
            }
        }
        Ok(())
    }
}

pub(crate) fn receipt_needed(code: &str, kho: &str) -> String {
    format!(
        "Hủy phiếu nhập này làm {code} ở kho {kho} âm ở một phiếu xuất sau đó. Hãy hủy phiếu xuất đó trước."
    )
}

pub(super) async fn history(
    c: &mut SqliteConnection,
    item: &[u8],
    warehouse: &[u8],
    account: &str,
    to: Date,
) -> Result<Vec<MoveRow>, AppError> {
    let sql = crate::sqlsafe::sql(&[
        MOVE_SELECT,
        " WHERE m.item_id = ?1 AND m.warehouse_id = ?2 AND m.move_date <= ?3 AND COALESCE(m.inventory_account, i.inventory_account) = ?4 ORDER BY m.move_date, COALESCE(m.ord, m.id), m.id",
    ]);
    let rows = sqlx::query(sql)
        .bind(item)
        .bind(warehouse)
        .bind(d2s(to))
        .bind(account)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
    rows.iter().map(read_move).collect()
}

pub(super) async fn specific_costs(
    c: &mut SqliteConnection,
    moves: &[MoveRow],
) -> Result<BTreeMap<u64, i64>, AppError> {
    let mut seq: Vec<SpecificMove> = Vec::new();
    for m in moves {
        if is_outflow(&m.kind) {
            let rows: Vec<(i64, String)> = sqlx::query_as(
                "SELECT receipt_move_id, qty FROM stock_issue_lot WHERE issue_move_id = ?1 ORDER BY receipt_move_id",
            )
            .bind(m.id)
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
            let mut takes = Vec::new();
            for (r, q) in rows {
                takes.push((r as u64, Decimal::from_str(&q).map_err(AppError::internal)?));
            }
            if takes.is_empty() {
                return Err(AppError::conflict(
                    "specific_lot_required",
                    format!(
                        "{} tính giá đích danh nhưng {} không chỉ rõ xuất từ lô nhập nào. Hãy hủy phiếu đó rồi lập lại, chọn lô nhập.",
                        m.item,
                        m.label()
                    ),
                ));
            }
            seq.push(SpecificMove::Issue {
                seq: m.id as u64,
                takes,
            });
        } else if let Some(lot) = m.adjust_of {
            seq.push(SpecificMove::Adjust {
                lot: lot as u64,
                amount: m.amount.unwrap_or(0),
            });
        } else {
            seq.push(SpecificMove::Lot {
                seq: m.id as u64,
                qty: m.qty,
                amount: m.amount.unwrap_or(0),
            });
        }
    }
    Ok(cost_specific(&seq)?
        .into_iter()
        .map(|i| (i.seq, i.amount))
        .collect())
}

pub(crate) async fn pool_closing(
    c: &mut SqliteConnection,
    item: &[u8],
    warehouse: &[u8],
    account: &str,
    to: Date,
) -> Result<(Decimal, i64), AppError> {
    let pool = (item.to_vec(), warehouse.to_vec(), account.to_owned());
    let (q, v) = pools_closing(c, &[pool], to).await?.remove(0);
    Ok((q, v?))
}
