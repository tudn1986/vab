use super::*;

pub(super) struct Head {
    pub(super) id: i64,
    pub(super) kind: String,
    pub(super) doc_no: String,
    pub(super) date: Date,
    pub(super) status: String,
    pub(super) input: StockDocInput,
    pub(super) voucher: Option<VoucherId>,
    pub(super) voucher_no: String,
    pub(super) version: i64,
}

pub(super) async fn head(c: &mut SqliteConnection, id: i64) -> Result<Head, AppError> {
    let r = sqlx::query("SELECT * FROM stock_doc WHERE id = ?1")
        .bind(id)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?
        .ok_or_else(|| AppError::not_found("phiếu kho"))?;
    let mut input: StockDocInput =
        serde_json::from_str(&col::<String>(&r, "input")?).map_err(AppError::internal)?;
    super::links::attach(c, id, &mut input).await?;
    Ok(Head {
        id,
        kind: col(&r, "kind")?,
        doc_no: col(&r, "doc_no")?,
        date: s2d(&col::<String>(&r, "doc_date")?)?,
        status: col(&r, "status")?,
        input,
        voucher: opt_blob_id(&r, "voucher_id", VoucherId::from_uuid)?,
        voucher_no: col(&r, "voucher_no")?,
        version: col(&r, "version")?,
    })
}

async fn need_object(
    c: &mut SqliteConnection,
    account: &str,
    object: Option<ObjectId>,
) -> Result<(), AppError> {
    if object.is_none() && tracks_object(c, account).await? {
        if crate::pairs::previewing() {
            crate::pairs::soft::blocked_object(
                0,
                &format!(
                    "Tài khoản {account} theo dõi theo đối tượng: hãy chọn đối tượng của phiếu."
                ),
            );
            return Ok(());
        }
        return Err(AppError::bad_request(
            "object_required",
            format!("Tài khoản {account} theo dõi theo đối tượng: hãy chọn đối tượng của phiếu."),
        ));
    }
    Ok(())
}

pub(super) fn merge_dims(base: vab_domain::Dims, line: vab_domain::Dims) -> vab_domain::Dims {
    vab_domain::Dims {
        department: line.department.or(base.department),
        expense_item: line.expense_item.or(base.expense_item),
        project: line.project.or(base.project),
        contract: line.contract.or(base.contract),
        cost_object: line.cost_object.or(base.cost_object),
        statistic: line.statistic.or(base.statistic),
    }
}

async fn source_line(
    c: &mut SqliteConnection,
    l: &StockDocLineInput,
) -> Result<Option<super::links::RecvLine>, AppError> {
    let Some(s) = l.source.as_ref() else {
        return Ok(None);
    };
    let src = super::links::Src::parse(&s.key)?;
    let info = super::links::load_src(c, &src).await?;
    Ok(info.lines.into_iter().find(|r| r.line == s.line))
}

fn lots_of(
    item: &crate::stock::Item,
    l: &StockDocLineInput,
    from: Option<&super::links::RecvLine>,
) -> Vec<vab_app::stock::IssueLotInput> {
    match from {
        Some(r) if item.method == "specific" && l.lots.is_empty() => {
            vec![vab_app::stock::IssueLotInput {
                receipt_move_id: r.move_id,
                qty: l.qty.clone(),
            }]
        }
        _ => l.lots.clone(),
    }
}

fn line_memo(input: &StockDocInput, l: &StockDocLineInput) -> String {
    let m = if l.memo.trim().is_empty() {
        input.memo.trim()
    } else {
        l.memo.trim()
    };
    m.to_owned()
}

async fn stamp(
    c: &mut SqliteConnection,
    move_id: i64,
    doc: i64,
    ord: Option<i64>,
    l: &StockDocLineInput,
) -> Result<(), AppError> {
    let expiry = opt_date(l.expiry.as_deref(), "Hạn dùng")?.map(d2s);
    update_move(c, move_id, MoveChange::Doc(doc)).await?;
    update_move(c, move_id, MoveChange::Order(ord)).await?;
    let lot = MoveChange::Lot(l.lot_no.trim(), expiry.as_deref());
    update_move(c, move_id, lot).await
}

pub(super) async fn apply(
    c: &mut SqliteConnection,
    actor: &Actor,
    h: &Head,
    ords: &[i64],
) -> Result<(), AppError> {
    let input = &h.input;
    open_period(c, input.date).await?;
    let object = object_by_code(c, input.object_code.as_deref()).await?;
    crate::dimensions::check_dims(c, &input.dims, 1).await?;
    for (i, l) in input.lines.iter().enumerate() {
        crate::dimensions::check_dims(c, &l.dims, i + 1).await?;
    }
    let ord = |i: usize| -> Option<i64> { ords.get(i).or_else(|| ords.last()).copied() };
    let common = some(input.account.as_deref());
    for (i, l) in input.lines.iter().enumerate() {
        crate::stock::need_lot(c, i + 1, l.item.trim(), &l.lot_no).await?;
    }
    match h.kind.as_str() {
        "receipt" => apply_receipt(c, actor, h, object, &ord).await?,
        "issue" => {
            for (i, l) in input.lines.iter().enumerate() {
                let n = i + 1;
                let qty = parse_qty(&l.qty).map_err(|e| at_line(n, e))?;
                let item = item_by_code(c, &l.item).await.map_err(|e| at_line(n, e))?;
                let (wh, _) = warehouse_by_code(c, &input.warehouse).await?;
                crate::stock::ensure_lot(c, n, &item.id, &item.code, &wh, &l.lot_no, qty).await?;
                let debit = some(l.account.as_deref()).or(common);
                if let Some(a) = debit {
                    need_object(c, a, object).await?;
                }
                let from = source_line(c, l).await?;
                let one = StockIssueInput {
                    item: l.item.clone(),
                    warehouse: input.warehouse.clone(),
                    date: input.date,
                    qty: l.qty.clone(),
                    memo: line_memo(input, l),
                    lots: lots_of(&item, l, from.as_ref()),
                    inventory_account: l
                        .inventory_account
                        .clone()
                        .or_else(|| from.as_ref().map(|r| r.account.clone())),
                    debit_account: debit.map(str::to_owned),
                };
                let m = issue_in_tx(c, actor, &one, qty)
                    .await
                    .map_err(|e| at_line(n, e))?;
                stamp(c, m.id, h.id, ord(i), l).await?;
                let dims = merge_dims(input.dims, l.dims);
                if !dims.is_empty() {
                    let json = serde_json::to_string(&dims).map_err(AppError::internal)?;
                    update_move(c, m.id, MoveChange::Dims(&json)).await?;
                }
            }
        }
        _ => {
            let to = some(input.to_warehouse.as_deref()).unwrap_or_default();
            if to.is_empty() || to == input.warehouse.trim() {
                return Err(bad("Chọn kho nhận khác kho xuất."));
            }
            for (i, l) in input.lines.iter().enumerate() {
                let n = i + 1;
                let qty = parse_qty(&l.qty).map_err(|e| at_line(n, e))?;
                let item = item_by_code(c, &l.item).await.map_err(|e| at_line(n, e))?;
                let (wh, _) = warehouse_by_code(c, &input.warehouse).await?;
                crate::stock::ensure_lot(c, n, &item.id, &item.code, &wh, &l.lot_no, qty).await?;
                let one = StockTransferInput {
                    item: l.item.clone(),
                    from_warehouse: input.warehouse.clone(),
                    to_warehouse: to.to_owned(),
                    date: input.date,
                    qty: l.qty.clone(),
                    memo: line_memo(input, l),
                    inventory_account: l.inventory_account.clone(),
                };
                let t = transfer_in_tx(c, actor, &one, qty)
                    .await
                    .map_err(|e| at_line(n, e))?;
                for id in [t.out_move_id, t.in_move_id] {
                    stamp(c, id, h.id, ord(i), l).await?;
                }
                let target = match (some(l.account.as_deref()).or(common), input.reason.as_str()) {
                    (Some(a), _) => Some(a.to_owned()),
                    (None, "CK_VE") => Some(item.inventory_account.clone()),
                    _ => None,
                };
                if let Some(a) = target {
                    check_inventory_account(c, &a).await?;
                    need_object(c, &a, object).await?;
                    update_move(c, t.in_move_id, MoveChange::Account(&a)).await?;
                }
            }
        }
    }
    sqlx::query("UPDATE stock_doc SET status = 'posted' WHERE id = ?1")
        .bind(h.id)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    Ok(())
}

fn at_line(n: usize, mut e: AppError) -> AppError {
    e.message_vi = format!("Dòng {n}: {}", e.message_vi);
    e
}

async fn apply_receipt(
    c: &mut SqliteConnection,
    actor: &Actor,
    h: &Head,
    object: Option<ObjectId>,
    ord: &(dyn Fn(usize) -> Option<i64> + Sync),
) -> Result<(), AppError> {
    let input = &h.input;
    let (wh, wh_code) = warehouse_by_code(c, &input.warehouse).await?;
    let mut ready = Vec::with_capacity(input.lines.len());
    let mut lines = Vec::with_capacity(input.lines.len());
    for (i, l) in input.lines.iter().enumerate() {
        let n = i + 1;
        let qty = parse_qty(&l.qty).map_err(|e| at_line(n, e))?;
        let amount = l.amount.unwrap_or(0);
        if amount <= 0 {
            return Err(bad(format!("Dòng {n}: giá trị nhập phải lớn hơn 0.")));
        }
        let item = item_by_code(c, &l.item).await.map_err(|e| at_line(n, e))?;
        let inv = receipt_account(c, &item, l.inventory_account.as_deref())
            .await
            .map_err(|e| at_line(n, e))?;
        let credit = match some(l.account.as_deref()).or_else(|| some(input.account.as_deref())) {
            Some(a) => a.to_owned(),
            None => {
                crate::pairs::soft::missing(
                    c,
                    n,
                    "credit",
                    crate::pairs::soft::Side::Credit,
                    Some(&inv),
                    "tài khoản đối ứng (Có)",
                )
                .await?
            }
        };
        if credit == inv {
            return Err(bad(format!(
                "Dòng {n}: tài khoản đối ứng {credit} trùng tài khoản kho."
            )));
        }
        need_object(c, &credit, object).await?;
        let memo = match line_memo(input, l) {
            m if m.is_empty() => format!("Nhập kho {wh_code}, {} {qty}", item.code),
            m => m,
        };
        lines.push(VoucherLineInput {
            debit_code: Some(inv.clone()),
            credit_code: Some(credit),
            amount: Some(amount),
            credit_object: object,
            memo: memo.clone(),
            dims: merge_dims(input.dims, l.dims),
            ..Default::default()
        });
        ready.push((item, qty, amount, inv, memo, l));
    }
    let memo = if input.memo.trim().is_empty() {
        format!("Nhập kho {wh_code} theo phiếu {}", h.doc_no)
    } else {
        input.memo.trim().to_owned()
    };
    let mut v = pks(input.date, memo, lines);
    v.object_id = object;
    if !h.voucher_no.is_empty() && h.date.year() == input.date.year() {
        v.voucher_no = Some(h.voucher_no.clone());
    }
    let saved = match save_in_tx(c, actor, None, &v, None).await {
        Err(e) if v.voucher_no.is_some() && e.code != "forbidden" => {
            v.voucher_no = None;
            save_in_tx(c, actor, None, &v, None).await.map_err(|_| e)?
        }
        r => r?,
    };
    let vid = saved.voucher.id;
    if saved.voucher.status != VoucherStatus::Posted {
        act_in_tx(c, actor, vid, WorkflowAction::SelfPost, "", None).await?;
    }
    for (i, (item, qty, amount, inv, memo, l)) in ready.iter().enumerate() {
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
        stamp(c, id, h.id, ord(i), l).await?;
        audit::append(
            c,
            &actor.username,
            "stock_receipt",
            &item.code,
            &qty.to_string(),
        )
        .await?;
    }
    sqlx::query("UPDATE stock_doc SET voucher_id = ?2, voucher_no = ?3 WHERE id = ?1")
        .bind(h.id)
        .bind(vid.blob())
        .bind(saved.voucher.voucher_no.as_str())
        .execute(&mut *c)
        .await
        .map_err(db)?;
    Ok(())
}

pub(super) async fn pools_of(
    c: &mut SqliteConnection,
    doc: i64,
) -> Result<Vec<(Vec<u8>, Vec<u8>, String)>, AppError> {
    sqlx::query_as(
        "SELECT DISTINCT m.item_id, m.warehouse_id, COALESCE(m.inventory_account, i.inventory_account) \
         FROM stock_move m JOIN stock_item i ON i.id = m.item_id WHERE m.doc_id = ?1",
    )
    .bind(doc)
    .fetch_all(&mut *c)
    .await
    .map_err(db)
}

pub(super) async fn unapply(
    c: &mut SqliteConnection,
    actor: &Actor,
    h: &Head,
    reason: &str,
    rewriting: bool,
) -> Result<Vec<i64>, AppError> {
    open_period(c, h.date).await?;
    type Row = (i64, i64, String, Option<i64>, Option<Vec<u8>>);
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT m.id, COALESCE(m.ord, m.id), m.kind, m.amount, m.costed_voucher_id FROM stock_move m \
         WHERE m.doc_id = ?1 ORDER BY m.id",
    )
    .bind(h.id)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let ords: Vec<i64> = rows
        .iter()
        .filter(|r| r.2 != "transfer_in")
        .map(|r| r.1)
        .collect();
    if h.kind == "receipt" {
        let vid = h
            .voucher
            .ok_or_else(|| AppError::internal("phiếu nhập thiếu chứng từ"))?;
        cancel_receipt_slip_in_tx(
            c,
            actor,
            vid,
            &StockCancelInput {
                reason: reason.to_owned(),
                date: None,
            },
            rewriting,
        )
        .await?;
    } else {
        if rows.iter().any(|r| r.3.is_some()) {
            return Err(AppError::conflict(
                "issue_costed",
                format!(
                    "Phiếu {} đã tính giá xuất. Vào Tính giá xuất kho, bấm Bỏ tính giá từ ngày {}, sửa phiếu rồi tính lại.",
                    h.doc_no,
                    d2s(h.date)
                ),
            ));
        }
        let ids: Vec<i64> = rows.iter().map(|r| r.0).collect();
        let left = Affected::of(c, &ids).await?;
        delete_moves(c, &ids).await?;
        if !rewriting {
            left.ensure_not_short(c, |code, kho| {
                format!(
                    "Hàng {code} của phiếu {} đã được xuất tiếp ở kho {kho}. Hãy bỏ ghi phiếu xuất đó trước.",
                    h.doc_no
                )
            })
            .await?;
        }
    }
    sqlx::query("UPDATE stock_doc SET status = 'draft', voucher_id = NULL WHERE id = ?1")
        .bind(h.id)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    Ok(ords)
}
