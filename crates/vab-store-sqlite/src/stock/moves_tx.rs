use super::*;

pub(crate) fn pks(date: Date, memo: String, lines: Vec<VoucherLineInput>) -> VoucherInput {
    VoucherInput {
        memo,
        ..VoucherInput::new("PKT".into(), date, date, lines)
    }
}

pub(crate) fn new_id() -> Vec<u8> {
    Uuid::now_v7().as_bytes().to_vec()
}

pub(crate) struct NewMove<'a> {
    pub(crate) item: &'a [u8],
    pub(crate) warehouse: &'a [u8],
    pub(crate) date: Date,
    pub(crate) kind: &'a str,
    pub(crate) qty: Decimal,
    pub(crate) amount: Option<i64>,
    pub(crate) voucher: Option<VoucherId>,
    pub(crate) memo: &'a str,
    pub(crate) account: Option<&'a str>,
}

pub(crate) async fn insert_move(
    c: &mut SqliteConnection,
    actor: &Actor,
    m: NewMove<'_>,
) -> Result<i64, AppError> {
    insert_row(c, actor, m, None, None).await
}

pub(crate) enum MoveLink {
    AdjustOf(i64),
    TransitOf(i64),
}

pub(crate) async fn insert_linked_move(
    c: &mut SqliteConnection,
    actor: &Actor,
    m: NewMove<'_>,
    link: MoveLink,
) -> Result<i64, AppError> {
    let (adjust_of, transit_of) = match link {
        MoveLink::AdjustOf(id) => (Some(id), None),
        MoveLink::TransitOf(id) => (None, Some(id)),
    };
    insert_row(c, actor, m, adjust_of, transit_of).await
}

async fn insert_row(
    c: &mut SqliteConnection,
    actor: &Actor,
    m: NewMove<'_>,
    adjust_of: Option<i64>,
    transit_of: Option<i64>,
) -> Result<i64, AppError> {
    crate::load::ensure_period_open(c, m.date).await?;
    let r = sqlx::query(
        "INSERT INTO stock_move (item_id, warehouse_id, move_date, kind, qty, amount, voucher_id, memo, created_by, created_at, \
         inventory_account, adjust_of, transit_of) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, COALESCE(?11, (SELECT inventory_account FROM stock_item WHERE id = ?1)), ?12, ?13)",
    )
    .bind(m.item)
    .bind(m.warehouse)
    .bind(d2s(m.date))
    .bind(m.kind)
    .bind(m.qty.to_string())
    .bind(m.amount)
    .bind(m.voucher.map(|v| v.as_uuid().as_bytes().to_vec()))
    .bind(m.memo)
    .bind(actor.user_id.as_uuid().as_bytes().to_vec())
    .bind(t2s(now()))
    .bind(m.account)
    .bind(adjust_of)
    .bind(transit_of)
    .execute(&mut *c)
    .await
    .map_err(db)?;
    let id = r.last_insert_rowid();
    if m.kind == "issue" && m.amount.is_none() {
        crate::pairs::touch_move(c, id).await?;
    }
    Ok(id)
}

pub(super) fn id_list(ids: &[i64]) -> Result<String, AppError> {
    serde_json::to_string(ids).map_err(AppError::internal)
}

pub(crate) async fn ensure_days_open(
    c: &mut SqliteConnection,
    dates: impl IntoIterator<Item = Date>,
) -> Result<(), AppError> {
    let days: std::collections::BTreeSet<Date> = dates.into_iter().collect();
    for d in days {
        crate::load::ensure_period_open(c, d).await?;
    }
    Ok(())
}

async fn ensure_moves_open(c: &mut SqliteConnection, ids: &[i64]) -> Result<(), AppError> {
    let days: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT move_date FROM stock_move WHERE id IN (SELECT value FROM json_each(?1))",
    )
    .bind(id_list(ids)?)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let days = days.iter().map(|d| s2d(d)).collect::<Result<Vec<_>, _>>()?;
    ensure_days_open(c, days).await
}

pub(crate) async fn delete_moves(c: &mut SqliteConnection, ids: &[i64]) -> Result<(), AppError> {
    ensure_moves_open(c, ids).await?;
    let list = id_list(ids)?;
    for sql in [
        "DELETE FROM stock_issue_lot WHERE issue_move_id IN (SELECT value FROM json_each(?1))",
        "DELETE FROM stock_move WHERE id IN (SELECT value FROM json_each(?1))",
    ] {
        sqlx::query(sql)
            .bind(&list)
            .execute(&mut *c)
            .await
            .map_err(db)?;
    }
    Ok(())
}

pub(crate) enum MoveChange<'a> {
    Cost(i64, Option<Vec<u8>>),
    Uncost,
    Debit(&'a str),
    Account(&'a str),
    Dims(&'a str),
    Pair(i64),
    Doc(i64),
    Order(Option<i64>),
    Lot(&'a str, Option<&'a str>),
}

pub(crate) async fn relabel_moves(
    c: &mut SqliteConnection,
    parent: &str,
    child: &str,
    until: Option<Date>,
) -> Result<u64, AppError> {
    let mut n = sqlx::query(
        "UPDATE stock_move SET inventory_account_was = CASE WHEN amount IS NOT NULL AND (?3 = '' OR move_date <= ?3) \
           THEN COALESCE(inventory_account_was, ?1) ELSE inventory_account_was END, inventory_account = ?2 \
         WHERE COALESCE(inventory_account, (SELECT i.inventory_account FROM stock_item i WHERE i.id = stock_move.item_id)) = ?1",
    )
    .bind(parent)
    .bind(child)
    .bind(until.map_or_else(String::new, d2s))
    .execute(&mut *c)
    .await
    .map_err(db)?
    .rows_affected();
    n += sqlx::query(
        "UPDATE stock_move SET debit_account = ?2 WHERE debit_account = ?1 AND amount IS NULL",
    )
    .bind(parent)
    .bind(child)
    .execute(&mut *c)
    .await
    .map_err(db)?
    .rows_affected();
    Ok(n)
}

pub(crate) async fn update_move(
    c: &mut SqliteConnection,
    id: i64,
    change: MoveChange<'_>,
) -> Result<(), AppError> {
    use MoveChange::*;
    if !matches!(change, Order(_) | Lot(..)) {
        ensure_moves_open(c, &[id]).await?;
    }
    let q = match change {
        Cost(amount, voucher) => sqlx::query(
            "UPDATE stock_move SET amount = ?2, costed_voucher_id = ?3 WHERE id = ?1 AND amount IS NULL",
        )
        .bind(id)
        .bind(amount)
        .bind(voucher),
        Uncost => sqlx::query(
            "UPDATE stock_move SET amount = NULL, costed_voucher_id = NULL WHERE id = ?1",
        )
        .bind(id),
        Debit(a) => sqlx::query("UPDATE stock_move SET debit_account = ?2 WHERE id = ?1")
            .bind(id)
            .bind(a.to_owned()),
        Account(a) => sqlx::query("UPDATE stock_move SET inventory_account = ?2 WHERE id = ?1")
            .bind(id)
            .bind(a.to_owned()),
        Dims(d) => sqlx::query("UPDATE stock_move SET dims = ?2 WHERE id = ?1")
            .bind(id)
            .bind(d.to_owned()),
        Pair(other) => sqlx::query("UPDATE stock_move SET pair_move_id = ?2 WHERE id = ?1")
            .bind(id)
            .bind(other),
        Doc(doc) => sqlx::query("UPDATE stock_move SET doc_id = ?2 WHERE id = ?1")
            .bind(id)
            .bind(doc),
        Order(ord) => sqlx::query("UPDATE stock_move SET ord = ?2 WHERE id = ?1")
            .bind(id)
            .bind(ord),
        Lot(no, expiry) => {
            sqlx::query("UPDATE stock_move SET lot_no = ?2, expiry = ?3 WHERE id = ?1")
                .bind(id)
                .bind(no.to_owned())
                .bind(expiry.map(str::to_owned))
        }
    };
    q.execute(&mut *c).await.map_err(db)?;
    Ok(())
}

pub(crate) async fn link_pair(
    c: &mut SqliteConnection,
    out_id: i64,
    in_id: i64,
) -> Result<(), AppError> {
    update_move(c, out_id, MoveChange::Pair(in_id)).await?;
    update_move(c, in_id, MoveChange::Pair(out_id)).await
}

pub(crate) async fn ensure_receipt_editable(
    c: &mut SqliteConnection,
    m: &MoveRow,
) -> Result<(), AppError> {
    ensure_receipt_unused(c, m).await?;
    ensure_lot_removable(c, m.id).await
}

pub(crate) async fn ensure_receipt_removable(
    c: &mut SqliteConnection,
    m: &MoveRow,
) -> Result<(), AppError> {
    ensure_receipt_editable(c, m).await?;
    let (item_id, wh_id, _) = pair_of(c, m.id).await?;
    if goes_negative(c, &item_id, &wh_id, &m.inventory_account, Some(m.id)).await? {
        return Err(AppError::conflict(
            "would_go_negative",
            receipt_needed(&m.item, &m.warehouse),
        ));
    }
    Ok(())
}

pub(crate) async fn goes_negative(
    c: &mut SqliteConnection,
    item: &[u8],
    warehouse: &[u8],
    account: &str,
    without: Option<i64>,
) -> Result<bool, AppError> {
    let rows: Vec<(i64, String, String)> = sqlx::query_as(
        "SELECT id, kind, qty FROM stock_move WHERE item_id = ?1 AND warehouse_id = ?2 AND inventory_account = ?3 ORDER BY move_date, COALESCE(ord, id), id",
    )
    .bind(item)
    .bind(warehouse)
    .bind(account)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut run = Decimal::ZERO;
    for (id, kind, qty) in rows {
        if Some(id) == without {
            continue;
        }
        let q = Decimal::from_str(&qty).map_err(AppError::internal)?;
        if is_outflow(&kind) {
            run -= q;
        } else {
            run += q;
        }
        if run < Decimal::ZERO {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(crate) async fn ensure_receipt_unused(
    c: &mut SqliteConnection,
    m: &MoveRow,
) -> Result<(), AppError> {
    let move_id = m.id;
    crate::purchase::ensure_no_dependents(c, move_id).await?;
    let lots: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM stock_issue_lot WHERE receipt_move_id = ?1")
            .bind(move_id)
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
    if lots > 0 {
        return Err(AppError::conflict(
            "receipt_in_use",
            "Có phiếu xuất đích danh đã lấy từ lô này. Hãy hủy phiếu xuất đó trước.",
        ));
    }
    let (item_id, wh_id, method) = pair_of(c, move_id).await?;
    let from = if method == CostMethod::PeriodAverage {
        Date::from_calendar_date(m.date.year(), m.date.month(), 1).expect("first day")
    } else {
        m.date
    };
    let costed_after: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM stock_move WHERE item_id = ?1 AND warehouse_id = ?2 \
                 AND kind IN ('issue','transfer_out') AND amount IS NOT NULL AND move_date >= ?3 AND inventory_account = ?4",
    )
    .bind(&item_id)
    .bind(&wh_id)
    .bind(d2s(from))
    .bind(&m.inventory_account)
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    if costed_after > 0 {
        return Err(AppError::conflict(
            "receipt_in_use",
            "Có phiếu xuất đã tính giá vốn từ ngày của phiếu nhập này. Hãy hủy lần tính giá vốn đó trước.",
        ));
    }
    Ok(())
}

pub(crate) async fn stocktake_by_id(
    c: &mut SqliteConnection,
    id: i64,
) -> Result<StocktakeView, AppError> {
    let r = sqlx::query(
        "SELECT t.id, t.stocktake_date, i.code AS item, w.code AS warehouse, t.book_qty, t.counted_qty, t.diff_qty, \
                t.move_id, t.memo, m.amount AS amount \
         FROM stocktake t JOIN stock_item i ON i.id = t.item_id JOIN warehouse w ON w.id = t.warehouse_id \
         LEFT JOIN stock_move m ON m.id = t.move_id WHERE t.id = ?1",
    )
    .bind(id)
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    Ok(StocktakeView {
        id: col(&r, "id")?,
        date: col(&r, "stocktake_date")?,
        item: col(&r, "item")?,
        warehouse: col(&r, "warehouse")?,
        book_qty: col(&r, "book_qty")?,
        counted_qty: col(&r, "counted_qty")?,
        diff_qty: col(&r, "diff_qty")?,
        move_id: col(&r, "move_id")?,
        amount: col(&r, "amount")?,
        memo: col(&r, "memo")?,
    })
}

pub(super) async fn lot_remaining(
    c: &mut SqliteConnection,
    receipt: i64,
    qty: Decimal,
) -> Result<Decimal, AppError> {
    let taken: Vec<String> =
        sqlx::query_scalar("SELECT qty FROM stock_issue_lot WHERE receipt_move_id = ?1")
            .bind(receipt)
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
    let mut rem = qty;
    for t in taken {
        rem -= Decimal::from_str(&t).map_err(AppError::internal)?;
    }
    Ok(rem)
}

pub(crate) async fn lot_picks(
    c: &mut SqliteConnection,
    item: &Item,
    wh: &[u8],
    qty: Decimal,
    input: &StockIssueInput,
) -> Result<Vec<(i64, Decimal)>, AppError> {
    if item.method != "specific" {
        if !input.lots.is_empty() {
            return Err(bad(format!(
                "Mặt hàng {} không tính giá đích danh nên không chọn lô khi xuất.",
                item.code
            )));
        }
        return Ok(Vec::new());
    }
    if input.lots.is_empty() {
        return Err(bad(format!(
            "Mặt hàng {} tính giá đích danh: phải chỉ rõ xuất từ lô nào (lots).",
            item.code
        )));
    }
    let mut picks: Vec<(i64, Decimal)> = Vec::new();
    let mut sum = Decimal::ZERO;
    for l in &input.lots {
        let q = parse_qty(&l.qty)?;
        if picks.iter().any(|(id, _)| *id == l.receipt_move_id) {
            return Err(bad(format!("Lô {} bị chọn hai lần.", l.receipt_move_id)));
        }
        let m = find_move(c, l.receipt_move_id).await?;
        let same: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM stock_move WHERE id = ?1 AND item_id = ?2 AND warehouse_id = ?3 AND kind IN ('opening','receipt') AND adjust_of IS NULL",
        )
        .bind(l.receipt_move_id)
        .bind(&item.id)
        .bind(wh)
        .fetch_one(&mut *c)
        .await
        .map_err(db)?;
        if same == 0 {
            return Err(bad(format!(
                "Lô {} không phải phiếu nhập/tồn đầu của mặt hàng {} ở kho này.",
                l.receipt_move_id, item.code
            )));
        }
        if m.date > input.date {
            return Err(bad(format!(
                "Lô {} nhập ngày {} sau ngày xuất {}.",
                l.receipt_move_id,
                d2s(m.date),
                d2s(input.date)
            )));
        }
        let rem = lot_remaining(c, l.receipt_move_id, m.qty).await?;
        if q > rem {
            return Err(AppError::conflict(
                "insufficient_lot",
                format!(
                    "Lô {} chỉ còn {rem}, không đủ để xuất {q}.",
                    l.receipt_move_id
                ),
            ));
        }
        sum += q;
        picks.push((l.receipt_move_id, q));
    }
    if sum != qty {
        return Err(bad(format!(
            "Tổng số lượng các lô ({sum}) phải bằng số lượng xuất ({qty})."
        )));
    }
    Ok(picks)
}

pub(crate) fn refuse_specific(item: &Item, what: &str) -> Result<(), AppError> {
    if item.method == "specific" {
        return Err(bad(format!(
            "Mặt hàng {} tính giá đích danh: chưa hỗ trợ {what} (không chọn được lô). Dùng phiếu xuất chỉ rõ lô.",
            item.code
        )));
    }
    Ok(())
}

pub(super) async fn ensure_not_stocktake(
    c: &mut SqliteConnection,
    move_id: i64,
) -> Result<(), AppError> {
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM stocktake WHERE move_id = ?1")
        .bind(move_id)
        .fetch_one(&mut *c)
        .await
        .map_err(db)?;
    if n > 0 {
        return Err(AppError::conflict(
            "owned_by_stocktake",
            "Phiếu này do một biên bản kiểm kê tạo ra. Hãy hủy biên bản kiểm kê.",
        ));
    }
    Ok(())
}

pub(super) async fn ensure_not_assembly(
    c: &mut SqliteConnection,
    move_id: i64,
) -> Result<(), AppError> {
    crate::purchase::ensure_not_purchase_move(c, move_id).await?;
    let staged: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM stage_run_step WHERE receipt_move_id = ?1")
            .bind(move_id)
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
    if staged > 0 {
        return Err(AppError::conflict(
            "owned_by_stagecost",
            "Phiếu nhập này do lần tính giá thành nhiều công đoạn lập. Hãy hủy lần tính đó ở màn Giá thành.",
        ));
    }
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM assembly_line WHERE move_id = ?1")
        .bind(move_id)
        .fetch_one(&mut *c)
        .await
        .map_err(db)?;
    if n > 0 {
        return Err(AppError::conflict(
            "owned_by_assembly",
            "Phiếu này do một phiếu lắp ráp/tháo dỡ tạo ra. Hãy hủy hoàn tất hoặc hủy phiếu lắp ráp/tháo dỡ.",
        ));
    }
    Ok(())
}

pub(crate) async fn ensure_not_owned_move(
    c: &mut SqliteConnection,
    move_id: i64,
) -> Result<(), AppError> {
    let run: Option<String> = sqlx::query_scalar(
        "SELECT 'tháng ' || SUBSTR(r.month, 6, 2) || '/' || SUBSTR(r.month, 1, 4) FROM prodcost_output o \
         JOIN prodcost_run r ON r.id = o.run_id WHERE o.receipt_move_id = ?1 AND r.status = 'posted' \
         UNION ALL \
         SELECT 'của ' || COALESCE(d.code, '') || ' đến ngày ' || STRFTIME('%d/%m/%Y', r.to_date) FROM jobcost_output o \
         JOIN jobcost_run r ON r.id = o.run_id LEFT JOIN dimension_value d ON d.id = r.dim_id \
         WHERE o.receipt_move_id = ?1 AND r.status = 'posted' LIMIT 1",
    )
    .bind(move_id)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    match run {
        None => Ok(()),
        Some(run) => Err(AppError::conflict(
            "owned_by_prodcost",
            format!(
                "Phiếu nhập này do lần tính giá thành {run} lập. Hãy hủy lần tính đó ở màn Giá thành."
            ),
        )),
    }
}

pub(crate) async fn ensure_not_doc(m: &MoveRow) -> Result<(), AppError> {
    match (&m.doc_id, &m.doc_no) {
        (Some(id), no) => Err(AppError::conflict(
            "owned_by_slip",
            format!(
                "Dòng này thuộc phiếu {}. Hãy mở phiếu đó để sửa, bỏ ghi hoặc hủy.",
                no.as_deref().unwrap_or("kho")
            ),
        )
        .with_details(serde_json::json!({ "doc_id": id }))),
        _ => Ok(()),
    }
}

pub(super) type PairRow = (
    Vec<u8>,
    Vec<u8>,
    String,
    String,
    String,
    String,
    String,
    String,
);

pub(crate) async fn find_move(c: &mut SqliteConnection, id: i64) -> Result<MoveRow, AppError> {
    let sql = crate::sqlsafe::sql(&[MOVE_SELECT, " WHERE m.id = ?1"]);
    let r = sqlx::query(sql)
        .bind(id)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?
        .ok_or_else(|| AppError::not_found("phiếu kho"))?;
    read_move(&r)
}

pub(crate) async fn pair_of(
    c: &mut SqliteConnection,
    move_id: i64,
) -> Result<(Vec<u8>, Vec<u8>, CostMethod), AppError> {
    let (i, w, m): (Vec<u8>, Vec<u8>, String) = sqlx::query_as(
        "SELECT m.item_id, m.warehouse_id, i.method FROM stock_move m JOIN stock_item i ON i.id = m.item_id WHERE m.id = ?1",
    )
    .bind(move_id)
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    Ok((i, w, CostMethod::parse(&m)?))
}

pub(crate) async fn add_item_in_tx(
    c: &mut SqliteConnection,
    actor: &Actor,
    input: &NewStockItemInput,
) -> Result<StockItemView, AppError> {
    let code = clean_code(&input.code, "mặt hàng")?;
    let name = input.name.trim().to_owned();
    let unit = input.unit.trim().to_owned();
    if name.is_empty() || unit.is_empty() {
        return Err(bad("Tên và đơn vị tính của mặt hàng không được để trống."));
    }
    let method = CostMethod::parse(&input.method)?;
    check_inventory_account(c, &input.inventory_account).await?;
    check_postable(c, &input.cogs_account, "giá vốn").await?;
    let dup: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM stock_item WHERE code = ?1")
        .bind(&code)
        .fetch_one(&mut *c)
        .await
        .map_err(db)?;
    if dup > 0 {
        return Err(AppError::conflict(
            "code_exists",
            format!("Mã mặt hàng {code} đã có."),
        ));
    }
    sqlx::query(
        "INSERT INTO stock_item (id, code, name, unit, method, inventory_account, cogs_account) VALUES (?1,?2,?3,?4,?5,?6,?7)",
    )
    .bind(new_id())
    .bind(&code)
    .bind(&name)
    .bind(&unit)
    .bind(method.as_str())
    .bind(&input.inventory_account)
    .bind(&input.cogs_account)
    .execute(&mut *c)
    .await
    .map_err(db)?;
    audit::append(
        c,
        &actor.username,
        "stock_item_added",
        &code,
        method.as_str(),
    )
    .await?;
    Ok(StockItemView {
        code,
        name,
        unit,
        method: method.as_str().into(),
        inventory_account: input.inventory_account.clone(),
        last_receipt_account: None,
        has_moves: false,
        cogs_account: input.cogs_account.clone(),
        active: true,
    })
}

pub(crate) async fn opening_in_tx(
    c: &mut SqliteConnection,
    actor: &Actor,
    input: &StockOpeningInput,
) -> Result<StockMoveView, AppError> {
    let qty = parse_qty(&input.qty)?;
    if input.amount < 0 {
        return Err(bad("Giá trị tồn đầu kỳ không được âm."));
    }
    let item = item_by_code(c, &input.item).await?;
    let (wh, wh_code) = warehouse_by_code(c, &input.warehouse).await?;
    let settings = crate::load::settings(c).await?;
    if input.date != settings.books_start_date {
        return Err(AppError::bad_request(
            "stock_opening_date",
            format!(
                "Tồn kho đầu kỳ phải ghi vào ngày bắt đầu sổ ({}).",
                d2s(settings.books_start_date)
            ),
        ));
    }
    let ctx = crate::posting::context_for(c, input.date, None).await?;
    vab_domain::posting::check_period(&ctx, input.date)?;
    let existing: Vec<i64> = sqlx::query_scalar(
        "SELECT id FROM stock_move WHERE item_id = ?1 AND warehouse_id = ?2 AND kind = 'opening' ORDER BY id",
    )
    .bind(&item.id)
    .bind(&wh)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    if !existing.is_empty() {
        if input.replace {
            opening_removable(c, &item.id, &wh).await?;
            delete_moves(c, &existing).await?;
            audit::append(
                c,
                &actor.username,
                "stock_opening_replaced",
                &item.code,
                &format!("{wh_code}: {} dòng cũ", existing.len()),
            )
            .await?;
        } else if item.method != "specific" {
            return Err(AppError::conflict(
                "stock_opening_exists",
                format!(
                    "Mặt hàng {} ở kho {} đã có tồn đầu kỳ. Hãy hủy dòng cũ hoặc chọn ghi đè.",
                    item.code, wh_code
                ),
            ));
        }
    }
    let id = insert_move(
        c,
        actor,
        NewMove {
            item: &item.id,
            warehouse: &wh,
            date: input.date,
            kind: "opening",
            qty,
            amount: Some(input.amount),
            voucher: None,
            memo: &input.memo,
            account: None,
        },
    )
    .await?;
    audit::append(
        c,
        &actor.username,
        "stock_opening",
        &item.code,
        &qty.to_string(),
    )
    .await?;
    Ok(move_by_id(c, id).await?.view())
}

pub(crate) async fn opening_removable(
    c: &mut SqliteConnection,
    item_id: &[u8],
    warehouse_id: &[u8],
) -> Result<(), AppError> {
    let n: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM stock_move WHERE item_id = ?1 AND warehouse_id = ?2 AND kind <> 'opening'",
    )
    .bind(item_id)
    .bind(warehouse_id)
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    if n > 0 {
        return Err(AppError::conflict(
            "stock_opening_in_use",
            "Mặt hàng này ở kho này đã có phiếu nhập, xuất, chuyển hoặc kiểm kê sau tồn đầu kỳ, nên không hủy hay ghi đè tồn đầu kỳ được nữa.",
        ));
    }
    Ok(())
}

pub(crate) async fn receipt_in_tx(
    c: &mut SqliteConnection,
    actor: &Actor,
    input: &StockReceiptInput,
    request_id: Option<&str>,
    qty: Decimal,
) -> Result<StockMoveView, AppError> {
    receipt_in_tx_dims(
        c,
        actor,
        input,
        request_id,
        qty,
        vab_domain::Dims::default(),
    )
    .await
}

pub(crate) async fn receipt_in_tx_dims(
    c: &mut SqliteConnection,
    actor: &Actor,
    input: &StockReceiptInput,
    request_id: Option<&str>,
    qty: Decimal,
    dims: vab_domain::Dims,
) -> Result<StockMoveView, AppError> {
    receipt_in_tx_split(c, actor, input, request_id, qty, &[(dims, input.amount)]).await
}

pub(crate) async fn receipt_in_tx_split(
    c: &mut SqliteConnection,
    actor: &Actor,
    input: &StockReceiptInput,
    request_id: Option<&str>,
    qty: Decimal,
    parts: &[(vab_domain::Dims, i64)],
) -> Result<StockMoveView, AppError> {
    let item = item_by_code(c, &input.item).await?;
    let (wh, wh_code) = warehouse_by_code(c, &input.warehouse).await?;
    let inv_account = receipt_account(c, &item, input.inventory_account.as_deref()).await?;
    let object = object_by_code(c, input.object_code.as_deref()).await?;
    let memo = if input.memo.trim().is_empty() {
        format!("Nhập kho {} — {} {}", wh_code, item.code, qty)
    } else {
        input.memo.clone()
    };
    let lines = parts
        .iter()
        .map(|(dims, amount)| VoucherLineInput {
            debit_code: Some(inv_account.clone()),
            credit_code: Some(input.counter_account.clone()),
            amount: Some(*amount),
            credit_object: object,
            memo: memo.clone(),
            dims: *dims,
            ..Default::default()
        })
        .collect();
    let saved = save_in_tx(
        c,
        actor,
        None,
        &pks(input.date, memo.clone(), lines),
        request_id,
    )
    .await?;
    let vid = saved.voucher.id;
    let again: Option<i64> = sqlx::query_scalar("SELECT id FROM stock_move WHERE voucher_id = ?1")
        .bind(vid.as_uuid().as_bytes().to_vec())
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?;
    if let Some(id) = again {
        return Ok(move_by_id(c, id).await?.view());
    }
    if saved.voucher.status != VoucherStatus::Posted {
        act_in_tx(c, actor, vid, WorkflowAction::SelfPost, "", None).await?;
    }
    let id = insert_move(
        c,
        actor,
        NewMove {
            item: &item.id,
            warehouse: &wh,
            date: input.date,
            kind: "receipt",
            qty,
            amount: Some(input.amount),
            voucher: Some(vid),
            memo: &memo,
            account: Some(&inv_account),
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
    Ok(move_by_id(c, id).await?.view())
}

pub(crate) async fn cancel_receipt_in_tx(
    c: &mut SqliteConnection,
    actor: &Actor,
    move_id: i64,
    input: &StockCancelInput,
) -> Result<(), AppError> {
    let m = find_move(c, move_id).await?;
    let vid = match (m.kind.as_str(), m.voucher_id) {
        ("receipt", Some(v)) => v,
        _ => {
            return Err(bad(
                "Chỉ hủy được phiếu nhập do kho tạo (có chứng từ kế toán).",
            ));
        }
    };
    let shared: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM stock_move WHERE voucher_id = ?1")
        .bind(vid.as_uuid().as_bytes().to_vec())
        .fetch_one(&mut *c)
        .await
        .map_err(db)?;
    if shared > 1 {
        let in_trade: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM trade_doc WHERE voucher_id = ?1")
                .bind(vid.as_uuid().as_bytes().to_vec())
                .fetch_one(&mut *c)
                .await
                .map_err(db)?;
        if in_trade == 0 {
            return cancel_receipt_slip_in_tx(c, actor, vid, input, false).await;
        }
        return Err(AppError::conflict(
            "owned_by_trade",
            "Phiếu nhập này thuộc một chứng từ mua hàng có nhiều dòng kho. Hãy hủy cả chứng từ mua hàng.",
        ));
    }
    ensure_not_stocktake(c, move_id).await?;
    ensure_not_assembly(c, move_id).await?;
    ensure_receipt_removable(c, &m).await?;
    act_in_tx(
        c,
        actor,
        vid,
        WorkflowAction::Cancel,
        &input.reason,
        input.date,
    )
    .await?;
    delete_moves(c, &[move_id]).await?;
    audit::append(
        c,
        &actor.username,
        "stock_receipt_cancelled",
        &m.item,
        &input.reason,
    )
    .await?;
    Ok(())
}
