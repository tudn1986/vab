use super::*;

struct CountHead {
    doc_no: String,
    date: Date,
    warehouse: String,
    status: String,
    version: i64,
}

async fn count_head(c: &mut SqliteConnection, id: i64) -> Result<CountHead, AppError> {
    let r = sqlx::query(
        "SELECT k.doc_no, k.count_date, w.code AS wh, k.status, k.version FROM stock_count k JOIN warehouse w ON w.id = k.warehouse_id WHERE k.id = ?1",
    )
    .bind(id)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?
    .ok_or_else(|| AppError::not_found("biên bản kiểm kê"))?;
    Ok(CountHead {
        doc_no: col(&r, "doc_no")?,
        date: s2d(&col::<String>(&r, "count_date")?)?,
        warehouse: col(&r, "wh")?,
        status: col(&r, "status")?,
        version: col(&r, "version")?,
    })
}

fn need_draft(h: &CountHead) -> Result<(), AppError> {
    if h.status == "draft" {
        return Ok(());
    }
    Err(AppError::conflict(
        "count_not_draft",
        format!(
            "Biên bản {} {}. Hãy mở lại biên bản trước khi sửa.",
            h.doc_no,
            if h.status == "cancelled" {
                "đã hủy"
            } else {
                "đã xử lý chênh lệch"
            }
        ),
    ))
}

async fn store_lines(
    c: &mut SqliteConnection,
    id: i64,
    input: &StockCountInput,
) -> Result<(), AppError> {
    if input.lines.is_empty() {
        return Err(bad("Biên bản kiểm kê chưa có dòng nào."));
    }
    if input.lines.len() > 2000 {
        return Err(bad("Một biên bản kiểm kê tối đa 2000 dòng."));
    }
    sqlx::query("DELETE FROM stock_count_line WHERE count_id = ?1")
        .bind(id)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    let (wh, _) = any_warehouse_by_code(c, &input.warehouse).await?;
    let mut seen = std::collections::BTreeSet::new();
    for (i, l) in input.lines.iter().enumerate() {
        let n = i + 1;
        let at = |mut e: AppError| {
            e.message_vi = format!("Dòng {n} ({}): {}", l.item.trim(), e.message_vi);
            e
        };
        let item = any_item_by_code(c, &l.item).await.map_err(at)?;
        let account = match some(l.inventory_account.as_deref()) {
            Some(a) => {
                if a != item.inventory_account {
                    check_inventory_account(c, a).await.map_err(at)?;
                }
                a.to_owned()
            }
            None => item.inventory_account.clone(),
        };
        if !seen.insert((item.code.clone(), account.clone())) {
            return Err(bad(format!(
                "Mặt hàng {} có hai dòng cùng tài khoản kho trong biên bản.",
                item.code
            )));
        }
        let counted = qty0(&l.counted_qty, "Số lượng kiểm kê").map_err(at)?;
        let poor = qty0(&l.poor_qty, "Số lượng kém phẩm chất").map_err(at)?;
        let lost = qty0(&l.lost_qty, "Số lượng mất phẩm chất").map_err(at)?;
        if poor + lost > counted {
            return Err(at(bad(
                "số lượng kém và mất phẩm chất cộng lại nhiều hơn số đếm được.",
            )));
        }
        if l.gain_amount.is_some_and(|v| v < 0) {
            return Err(at(bad("giá trị phần thừa không được âm.")));
        }
        let (book, value) = pool_closing(c, &item.id, &wh, &account, input.date)
            .await
            .map_err(at)?;
        sqlx::query(
            "INSERT INTO stock_count_line (count_id, line_no, item_id, inventory_account, book_qty, book_amount, counted_qty, poor_qty, lost_qty, gain_amount, note) \
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
        )
        .bind(id)
        .bind(n as i64)
        .bind(&item.id)
        .bind(&account)
        .bind(book.normalize().to_string())
        .bind(value)
        .bind(counted.to_string())
        .bind(poor.to_string())
        .bind(lost.to_string())
        .bind(l.gain_amount.filter(|v| *v > 0))
        .bind(text(&l.note, "Ghi chú", 300)?)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    }
    Ok(())
}

fn members_json(input: &StockCountInput) -> Result<String, AppError> {
    if input.members.len() > 20 {
        return Err(bad("Ban kiểm kê tối đa 20 người."));
    }
    let keep: Vec<&CountMember> = input
        .members
        .iter()
        .filter(|m| !m.name.trim().is_empty())
        .collect();
    serde_json::to_string(&keep).map_err(AppError::internal)
}

async fn count_lines(
    c: &mut SqliteConnection,
    id: i64,
) -> Result<Vec<StockCountLineView>, AppError> {
    let rows = sqlx::query(
        "SELECT l.*, i.code AS item, i.name AS item_name, i.unit AS unit, s.move_id AS move_id, m.amount AS amount, m.kind AS mkind \
         FROM stock_count_line l JOIN stock_item i ON i.id = l.item_id LEFT JOIN stocktake s ON s.id = l.stocktake_id \
         LEFT JOIN stock_move m ON m.id = s.move_id WHERE l.count_id = ?1 ORDER BY l.line_no",
    )
    .bind(id)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut out = Vec::with_capacity(rows.len());
    for r in &rows {
        let book = dec(&col::<String>(r, "book_qty")?)?;
        let counted = dec(&col::<String>(r, "counted_qty")?)?;
        let book_amount: i64 = col(r, "book_amount")?;
        let gain: Option<i64> = col(r, "gain_amount")?;
        let posted: Option<i64> = col(r, "amount")?;
        let kind: Option<String> = col(r, "mkind")?;
        let diff = counted - book;
        let estimate = if diff > Decimal::ZERO {
            gain.unwrap_or_else(|| share(book_amount, diff, book))
        } else {
            -share(book_amount, -diff, book)
        };
        out.push(StockCountLineView {
            line_no: col(r, "line_no")?,
            item: col(r, "item")?,
            item_name: col(r, "item_name")?,
            unit: col(r, "unit")?,
            inventory_account: col(r, "inventory_account")?,
            book_qty: book.normalize().to_string(),
            book_amount,
            counted_qty: counted.normalize().to_string(),
            poor_qty: col(r, "poor_qty")?,
            lost_qty: col(r, "lost_qty")?,
            diff_qty: diff.normalize().to_string(),
            diff_amount: match (posted, kind.as_deref()) {
                (Some(v), Some("issue")) => -v,
                (Some(v), _) => v,
                _ => estimate,
            },
            gain_amount: gain,
            note: col(r, "note")?,
            move_id: col(r, "move_id")?,
            error: String::new(),
        });
    }
    Ok(out)
}

pub(super) async fn count_view(
    c: &mut SqliteConnection,
    id: i64,
) -> Result<StockCountView, AppError> {
    let r = sqlx::query(
        "SELECT k.*, w.code AS wh, w.name AS wname FROM stock_count k JOIN warehouse w ON w.id = k.warehouse_id WHERE k.id = ?1",
    )
    .bind(id)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?
    .ok_or_else(|| AppError::not_found("biên bản kiểm kê"))?;
    let lines = count_lines(c, id).await?;
    let moves: Vec<(String, Option<i64>)> = sqlx::query_as(
        "SELECT m.kind, m.amount FROM stock_count_line l JOIN stocktake s ON s.id = l.stocktake_id JOIN stock_move m ON m.id = s.move_id \
         WHERE l.count_id = ?1",
    )
    .bind(id)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let resolutions = super::resolve::resolutions(c, id).await?;
    let sum = |kind: &str| -> i64 {
        moves
            .iter()
            .filter(|m| m.0 == kind)
            .filter_map(|m| m.1)
            .sum()
    };
    let sign = |l: &StockCountLineView| dec(&l.diff_qty).unwrap_or_default();
    Ok(StockCountView {
        id,
        doc_no: col(&r, "doc_no")?,
        date: col(&r, "count_date")?,
        warehouse: col(&r, "wh")?,
        warehouse_name: col(&r, "wname")?,
        status: col(&r, "status")?,
        purpose: col(&r, "purpose")?,
        conclusion: col(&r, "conclusion")?,
        members: serde_json::from_str(&col::<String>(&r, "members")?)
            .map_err(AppError::internal)?,
        version: col(&r, "version")?,
        surplus_lines: lines.iter().filter(|l| sign(l) > Decimal::ZERO).count(),
        shortage_lines: lines.iter().filter(|l| sign(l) < Decimal::ZERO).count(),
        loss_value: sum("issue"),
        loss_uncosted: moves
            .iter()
            .filter(|m| m.0 == "issue" && m.1.is_none())
            .count(),
        loss_resolved: resolutions.iter().map(|x| x.loss_amount).sum(),
        gain_value: sum("receipt"),
        gain_resolved: resolutions.iter().map(|x| x.gain_amount).sum(),
        resolutions,
        cancel_reason: col(&r, "cancel_reason")?,
        lines,
    })
}

async fn touch(c: &mut SqliteConnection, id: i64, status: &'static str) -> Result<(), AppError> {
    sqlx::query(
        "UPDATE stock_count SET status = ?2, version = version + 1, processed_at = CASE WHEN ?2 = 'processed' THEN ?3 ELSE NULL END WHERE id = ?1",
    )
    .bind(id)
    .bind(status)
    .bind(t2s(now()))
    .execute(&mut *c)
    .await
    .map_err(db)?;
    Ok(())
}

impl Db {
    pub(crate) async fn stock_counts(
        &self,
        _actor: &Actor,
    ) -> Result<Vec<StockCountView>, AppError> {
        let mut c = self.read().await?;
        let ids: Vec<i64> =
            sqlx::query_scalar("SELECT id FROM stock_count ORDER BY count_date DESC, id DESC")
                .fetch_all(&mut *c)
                .await
                .map_err(db)?;
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            let mut v = count_view(&mut c, id).await?;
            v.lines.clear();
            out.push(v);
        }
        Ok(out)
    }

    pub(crate) async fn stock_count_get(
        &self,
        _actor: &Actor,
        id: i64,
    ) -> Result<StockCountView, AppError> {
        let mut c = self.read().await?;
        count_view(&mut c, id).await
    }

    pub(crate) async fn stock_count_sheet(
        &self,
        _actor: &Actor,
        date: Date,
        warehouse: &str,
    ) -> Result<Vec<StockCountLineView>, AppError> {
        let mut c = self.read().await?;
        let (wh, _) = any_warehouse_by_code(&mut c, warehouse).await?;
        let pools: Vec<(Vec<u8>, String, String, String, String)> = sqlx::query_as(
            "SELECT DISTINCT m.item_id, i.code, i.name, i.unit, COALESCE(m.inventory_account, i.inventory_account) FROM stock_move m \
             JOIN stock_item i ON i.id = m.item_id WHERE m.warehouse_id = ?1 AND m.move_date <= ?2 ORDER BY i.code, 5",
        )
        .bind(&wh)
        .bind(d2s(date))
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        let mut out = Vec::new();
        let keys: Vec<Pool> = pools
            .iter()
            .map(|p| (p.0.clone(), wh.clone(), p.4.clone()))
            .collect();
        let closing = pools_closing(&mut c, &keys, date).await?;
        for ((_, code, name, unit, account), (qty, amount)) in pools.into_iter().zip(closing) {
            let (amount, error) = amount.map_or_else(|e| (0, e.message_vi), |v| (v, String::new()));
            if qty.is_zero() {
                continue;
            }
            let q = qty.normalize().to_string();
            out.push(StockCountLineView {
                line_no: out.len() as i64 + 1,
                item: code,
                item_name: name,
                unit,
                inventory_account: account,
                book_qty: q.clone(),
                book_amount: amount,
                counted_qty: q,
                poor_qty: "0".into(),
                lost_qty: "0".into(),
                diff_qty: "0".into(),
                diff_amount: 0,
                gain_amount: None,
                note: String::new(),
                move_id: None,
                error,
            });
        }
        Ok(out)
    }

    pub(crate) async fn stock_count_create(
        &self,
        actor: &Actor,
        input: &StockCountInput,
    ) -> Result<StockCountView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            open_period(c, input.date).await?;
            let (wh, _) = any_warehouse_by_code(c, &input.warehouse).await?;
            let no = match some(input.doc_no.as_deref()) {
                Some(n) => typed_no(c, "KK", n, None).await?,
                None => next_no(c, "KK", input.date).await?,
            };
            let r = sqlx::query(
                "INSERT INTO stock_count (doc_no, count_date, warehouse_id, status, purpose, members, conclusion, created_by, created_at) \
                 VALUES (?1,?2,?3,'draft',?4,?5,?6,?7,?8)",
            )
            .bind(&no)
            .bind(d2s(input.date))
            .bind(&wh)
            .bind(text(&input.purpose, "Mục đích kiểm kê", 300)?)
            .bind(members_json(input)?)
            .bind(text(&input.conclusion, "Kết luận", 1000)?)
            .bind(actor.user_id.blob())
            .bind(t2s(now()))
            .execute(&mut *c)
            .await
            .map_err(db)?;
            let id = r.last_insert_rowid();
            store_lines(c, id, input).await?;
            audit::append(
                c,
                &actor.username,
                "stock_count_created",
                &no,
                &input.warehouse,
            )
            .await?;
            count_view(c, id).await
        })
    }

    pub(crate) async fn stock_count_update(
        &self,
        actor: &Actor,
        id: i64,
        input: &StockCountInput,
    ) -> Result<StockCountView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let h = count_head(c, id).await?;
            need_draft(&h)?;
            if input.version.is_some_and(|v| v != h.version) {
                return Err(AppError::conflict(
                    "version_conflict",
                    "Biên bản đã được người khác sửa. Hãy tải lại.",
                ));
            }
            open_period(c, input.date).await?;
            let (wh, _) = any_warehouse_by_code(c, &input.warehouse).await?;
            let no = match some(input.doc_no.as_deref()) {
                Some(n) => typed_no(c, "KK", n, Some(id)).await?,
                None => h.doc_no.clone(),
            };
            sqlx::query(
                "UPDATE stock_count SET doc_no = ?2, count_date = ?3, warehouse_id = ?4, purpose = ?5, members = ?6, conclusion = ?7, version = version + 1 WHERE id = ?1",
            )
            .bind(id)
            .bind(&no)
            .bind(d2s(input.date))
            .bind(&wh)
            .bind(text(&input.purpose, "Mục đích kiểm kê", 300)?)
            .bind(members_json(input)?)
            .bind(text(&input.conclusion, "Kết luận", 1000)?)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            store_lines(c, id, input).await?;
            audit::append(
                c,
                &actor.username,
                "stock_count_updated",
                &no,
                &input.warehouse,
            )
            .await?;
            count_view(c, id).await
        })
    }

    pub(crate) async fn stock_count_process(
        &self,
        actor: &Actor,
        id: i64,
    ) -> Result<StockCountView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let h = count_head(c, id).await?;
            need_draft(&h)?;
            open_period(c, h.date).await?;
            let (wh, _) = any_warehouse_by_code(c, &h.warehouse).await?;
            for l in count_lines(c, id).await? {
                let at = |mut e: AppError| {
                    e.message_vi = format!("Dòng {} ({}): {}", l.line_no, l.item, e.message_vi);
                    e
                };
                let item = any_item_by_code(c, &l.item).await.map_err(at)?;
                let (_, book) =
                    available_at(c, &item.id, &wh, &l.inventory_account, h.date).await?;
                if book != dec(&l.book_qty)? {
                    return Err(AppError::conflict(
                        "count_book_changed",
                        format!(
                            "Dòng {} ({}): số sổ sách đã đổi từ {} thành {} vì có phiếu mới đến ngày {}. Mở biên bản, bấm Cất để lấy lại số sổ sách rồi xử lý.",
                            l.line_no,
                            l.item,
                            l.book_qty,
                            book.normalize(),
                            d2s(h.date)
                        ),
                    ));
                }
                let diff = dec(&l.diff_qty)?;
                if diff.is_zero() {
                    continue;
                }
                let gain = (diff > Decimal::ZERO).then(|| l.gain_amount.unwrap_or(l.diff_amount));
                if gain == Some(0) {
                    return Err(at(bad(
                        "thừa nhưng sổ sách không có đơn giá: nhập giá trị của phần thừa.",
                    )));
                }
                let one = StocktakeInput {
                    item: l.item.clone(),
                    warehouse: h.warehouse.clone(),
                    date: h.date,
                    counted_qty: l.counted_qty.clone(),
                    loss_account: None,
                    gain_account: None,
                    gain_amount: gain,
                    memo: format!(
                        "Kiểm kê {} theo biên bản {}",
                        if gain.is_some() { "thừa" } else { "thiếu" },
                        h.doc_no
                    ),
                    inventory_account: Some(l.inventory_account.clone()),
                };
                let v = stocktake_in(c, actor, &one, true).await.map_err(at)?;
                sqlx::query(
                    "UPDATE stock_count_line SET stocktake_id = ?3 WHERE count_id = ?1 AND line_no = ?2",
                )
                .bind(id)
                .bind(l.line_no)
                .bind(v.id)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            }
            touch(c, id, "processed").await?;
            audit::append(c, &actor.username, "stock_count_processed", &h.doc_no, "").await?;
            count_view(c, id).await
        })
    }

    pub(crate) async fn stock_count_reopen(
        &self,
        actor: &Actor,
        id: i64,
        input: &StockDocAction,
    ) -> Result<StockCountView, AppError> {
        let reason = need_reason(&input.reason, "mở lại biên bản kiểm kê")?;
        in_tx!(self, |tx| {
            let c = tx.c();
            let h = count_head(c, id).await?;
            if h.status != "processed" {
                return Err(AppError::conflict(
                    "count_not_processed",
                    format!("Biên bản {} chưa xử lý chênh lệch.", h.doc_no),
                ));
            }
            open_period(c, h.date).await?;
            if !super::resolve::resolutions(c, id).await?.is_empty() {
                return Err(AppError::conflict(
                    "count_resolved",
                    "Biên bản đã có quyết định xử lý 1381, 3381. Hãy hủy quyết định đó trước.",
                ));
            }
            let taken: Vec<i64> = sqlx::query_scalar(
                "SELECT stocktake_id FROM stock_count_line WHERE count_id = ?1 AND stocktake_id IS NOT NULL ORDER BY line_no DESC",
            )
            .bind(id)
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
            sqlx::query("UPDATE stock_count_line SET stocktake_id = NULL WHERE count_id = ?1")
                .bind(id)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            let back = StockCancelInput {
                reason: reason.clone(),
                date: None,
            };
            for t in taken {
                stocktake_cancel_in_tx(c, actor, t, &back).await?;
            }
            touch(c, id, "draft").await?;
            audit::append(
                c,
                &actor.username,
                "stock_count_reopened",
                &h.doc_no,
                &reason,
            )
            .await?;
            count_view(c, id).await
        })
    }

    pub(crate) async fn stock_count_cancel(
        &self,
        actor: &Actor,
        id: i64,
        input: &StockDocAction,
    ) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let h = count_head(c, id).await?;
            need_draft(&h)?;
            let reason = text(&input.reason, "Lý do", 500)?;
            touch(c, id, "cancelled").await?;
            sqlx::query("UPDATE stock_count SET cancel_reason = ?2 WHERE id = ?1")
                .bind(id)
                .bind(&reason)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "stock_count_cancelled",
                &h.doc_no,
                &reason,
            )
            .await?;
            Ok::<(), AppError>(())
        })
    }
}
