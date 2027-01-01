use crate::assets::{account_ok, account_ok_soft};
use crate::codec::*;
use crate::stock::{
    Affected, MoveChange, NewMove, bad, delete_moves, ensure_available, ensure_receipt_editable,
    find_move, insert_move, item_by_code, parse_qty, pks, receipt_needed, resolve_pool,
    update_move, warehouse_by_code,
};
use crate::vouchers::{act_in_tx, save_in_tx};
use crate::{Db, audit, db, in_tx};
use rust_decimal::Decimal;
use sqlx::SqliteConnection;
use std::str::FromStr;
use time::Date;
use vab_app::AppError;
use vab_app::assembly::*;
use vab_app::input::VoucherLineInput;
use vab_app::stock::StockCancelInput;
use vab_domain::ObjectId;
use vab_domain::VoucherStatus;
use vab_domain::permission::Actor;
use vab_domain::prodcost as rules;
use vab_domain::workflow::WorkflowAction;

const MAX_LINES: usize = 60;

fn label(kind: &str) -> &'static str {
    if kind == "assemble" {
        "lắp ráp"
    } else {
        "tháo dỡ"
    }
}

struct Head {
    kind: String,
    doc_no: String,
    doc_date: Date,
    status: String,
    transit: String,
    extra_cost: i64,
    extra_account: String,
    extra_object: String,
    memo: String,
    total_cost: Option<i64>,
    completed_date: Option<String>,
    voucher: Option<Vec<u8>>,
    cancel_reason: String,
}

async fn head(c: &mut SqliteConnection, id: i64) -> Result<Head, AppError> {
    let r = sqlx::query(
        "SELECT kind, doc_no, doc_date, status, transit_account, extra_cost, extra_account, extra_object, memo, total_cost, \
         completed_date, completion_voucher_id, cancel_reason FROM assembly WHERE id = ?1",
    )
    .bind(id)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?
    .ok_or_else(|| AppError::not_found("phiếu lắp ráp/tháo dỡ"))?;
    let date: String = col(&r, "doc_date")?;
    Ok(Head {
        kind: col(&r, "kind")?,
        doc_no: col(&r, "doc_no")?,
        doc_date: s2d(&date)?,
        status: col(&r, "status")?,
        transit: col(&r, "transit_account")?,
        extra_cost: col(&r, "extra_cost")?,
        extra_account: col(&r, "extra_account")?,
        extra_object: col(&r, "extra_object")?,
        memo: col(&r, "memo")?,
        total_cost: col(&r, "total_cost")?,
        completed_date: col(&r, "completed_date")?,
        voucher: col(&r, "completion_voucher_id")?,
        cancel_reason: col(&r, "cancel_reason")?,
    })
}

struct LineRow {
    line_no: i64,
    role: String,
    item_id: Vec<u8>,
    item: String,
    item_name: String,
    unit: String,
    wh_id: Vec<u8>,
    warehouse: String,
    qty: Decimal,
    weight: String,
    amount: Option<i64>,
    move_id: Option<i64>,
    move_amount: Option<i64>,
}

async fn lines(c: &mut SqliteConnection, id: i64) -> Result<Vec<LineRow>, AppError> {
    let rows = sqlx::query(
        "SELECT l.line_no, l.role, l.item_id, i.code AS icode, i.name AS iname, i.unit AS iunit, l.warehouse_id, w.code AS wcode, \
         l.qty, l.weight, l.amount, l.move_id, (SELECT m.amount FROM stock_move m WHERE m.id = l.move_id) AS move_amount \
         FROM assembly_line l JOIN stock_item i ON i.id = l.item_id JOIN warehouse w ON w.id = l.warehouse_id \
         WHERE l.assembly_id = ?1 ORDER BY l.line_no",
    )
    .bind(id)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    rows.iter()
        .map(|r| {
            let qty: String = col(r, "qty")?;
            Ok(LineRow {
                line_no: col(r, "line_no")?,
                role: col(r, "role")?,
                item_id: col(r, "item_id")?,
                item: col(r, "icode")?,
                item_name: col(r, "iname")?,
                unit: col(r, "iunit")?,
                wh_id: col(r, "warehouse_id")?,
                warehouse: col(r, "wcode")?,
                qty: Decimal::from_str(&qty).map_err(AppError::internal)?,
                weight: col(r, "weight")?,
                amount: col(r, "amount")?,
                move_id: col(r, "move_id")?,
                move_amount: col(r, "move_amount")?,
            })
        })
        .collect()
}

fn allocate(total: i64, outs: &[&LineRow]) -> Result<Vec<i64>, AppError> {
    if outs.len() == 1 {
        return Ok(vec![total]);
    }
    let mut v = Vec::new();
    for o in outs {
        let w = Decimal::from_str(o.weight.trim()).map_err(|_| {
            bad(format!(
                "Thành phần {} chưa có tỷ trọng phân bổ hợp lệ.",
                o.item
            ))
        })?;
        v.push(rules::Output {
            code: o.item.clone(),
            qty: w,
            coef: Decimal::ONE,
        });
    }
    Ok(rules::allocate(total, &v)
        .map_err(|e| bad(e.to_string()))?
        .into_iter()
        .map(|c| c.total)
        .collect())
}

async fn load(c: &mut SqliteConnection, id: i64) -> Result<AssemblyView, AppError> {
    let h = head(c, id).await?;
    let ls = lines(c, id).await?;
    let ins: Vec<&LineRow> = ls.iter().filter(|l| l.role == "input").collect();
    let outs: Vec<&LineRow> = ls.iter().filter(|l| l.role == "output").collect();
    let costed =
        h.status != "cancelled" && !ins.is_empty() && ins.iter().all(|l| l.move_amount.is_some());
    let input_cost = costed.then(|| ins.iter().map(|l| l.move_amount.unwrap_or(0)).sum::<i64>());
    let projected: Option<Vec<i64>> = match (h.status.as_str(), input_cost) {
        ("open", Some(ic)) => allocate(ic + h.extra_cost, &outs).ok(),
        _ => None,
    };
    let voucher_no: Option<String> = match &h.voucher {
        Some(v) => sqlx::query_scalar(
            "SELECT COALESCE(vv.voucher_no, e.voucher_no) FROM ledger_entry e LEFT JOIN voucher vv ON vv.id = e.voucher_id WHERE e.voucher_id = ?1 AND e.kind <> 'reversal' LIMIT 1",
        )
        .bind(v)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?,
        None => None,
    };
    let view = |l: &LineRow, amount: Option<i64>| AssemblyLineView {
        line_no: l.line_no,
        role: l.role.clone(),
        item: l.item.clone(),
        item_name: l.item_name.clone(),
        unit: l.unit.clone(),
        warehouse: l.warehouse.clone(),
        qty: l.qty.normalize().to_string(),
        weight: l.weight.clone(),
        amount,
        move_id: l.move_id,
    };
    let inputs = ins.iter().map(|l| view(l, l.move_amount)).collect();
    let outputs = outs
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let amount = l.amount.or_else(|| projected.as_ref().map(|p| p[i]));
            view(l, amount)
        })
        .collect();
    Ok(AssemblyView {
        id,
        kind: h.kind,
        doc_no: h.doc_no,
        date: d2s(h.doc_date),
        status: h.status,
        transit_account: h.transit,
        extra_cost: h.extra_cost,
        extra_account: h.extra_account,
        extra_object: h.extra_object,
        memo: h.memo,
        total_cost: h.total_cost,
        costed,
        input_cost,
        completed_date: h.completed_date,
        voucher_no,
        cancel_reason: h.cancel_reason,
        inputs,
        outputs,
    })
}

fn clean_memo(s: &str) -> Result<String, AppError> {
    let t = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.chars().count() > 300 || t.chars().any(char::is_control) {
        return Err(bad("Ghi chú: tối đa 300 ký tự, không có ký tự điều khiển."));
    }
    Ok(t)
}

fn need_reason(input: &StockCancelInput) -> Result<String, AppError> {
    let r = input.reason.trim();
    if r.is_empty() {
        return Err(AppError::bad_request("reason_required", "Phải nhập lý do."));
    }
    Ok(r.to_owned())
}

impl Db {
    pub(crate) async fn list_assemblies(
        &self,
        _actor: &Actor,
        kind: Option<&str>,
        status: Option<&str>,
        from: Option<Date>,
        to: Option<Date>,
    ) -> Result<Vec<AssemblyView>, AppError> {
        let mut r = self.read().await?;
        let ids: Vec<i64> = sqlx::query_scalar(
            "SELECT id FROM assembly WHERE (?1 IS NULL OR kind = ?1) AND (?2 IS NULL OR status = ?2) \
             AND (?3 IS NULL OR doc_date >= ?3) AND (?4 IS NULL OR doc_date <= ?4) ORDER BY doc_date DESC, id DESC",
        )
        .bind(kind)
        .bind(status)
        .bind(from.map(d2s))
        .bind(to.map(d2s))
        .fetch_all(&mut *r)
        .await
        .map_err(db)?;
        let mut out = Vec::new();
        for id in ids {
            out.push(load(&mut r, id).await?);
        }
        Ok(out)
    }

    pub(crate) async fn get_assembly(
        &self,
        _actor: &Actor,
        id: i64,
    ) -> Result<AssemblyView, AppError> {
        let mut r = self.read().await?;
        load(&mut r, id).await
    }

    pub(crate) async fn add_assembly(
        &self,
        actor: &Actor,
        input: &AssemblyInput,
    ) -> Result<AssemblyView, AppError> {
        let kind = input.kind.trim();
        let assemble = match kind {
            "assemble" => true,
            "disassemble" => false,
            _ => return Err(bad("Loại phiếu phải là assemble hoặc disassemble.")),
        };
        let shape_ok = if assemble {
            !input.inputs.is_empty() && input.outputs.len() == 1
        } else {
            input.inputs.len() == 1 && !input.outputs.is_empty()
        };
        if !shape_ok {
            return Err(bad(if assemble {
                "Phiếu lắp ráp cần ít nhất một linh kiện và đúng một thành phẩm."
            } else {
                "Phiếu tháo dỡ cần đúng một mặt hàng bị tháo và ít nhất một thành phần."
            }));
        }
        if input.inputs.len() + input.outputs.len() > MAX_LINES {
            return Err(bad(format!("Tối đa {MAX_LINES} dòng.")));
        }
        if input.extra_cost < 0 || input.extra_cost > 1_000_000_000_000_000 {
            return Err(bad("Chi phí thêm không hợp lệ."));
        }
        let memo = clean_memo(&input.memo)?;
        in_tx!(self, |tx| {
            let c = tx.c();
            let transit = crate::leafpick::given_or(
                c,
                input.transit_account.as_deref(),
                "154",
                "tài khoản chi phí dở dang",
            )
            .await?;
            account_ok(c, &transit, "trung gian", &["asset"]).await?;
            let (extra_account, extra_object) = if input.extra_cost > 0 {
                let a = match input
                    .extra_account
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    Some(a) => a.to_owned(),
                    None => {
                        let side = crate::pairs::soft::Side::Credit;
                        crate::pairs::soft::missing(
                            c,
                            0,
                            "credit",
                            side,
                            Some(&transit),
                            "TK ghi Có của chi phí thêm",
                        )
                        .await?
                    }
                };
                if a == transit {
                    return Err(bad("TK ghi Có chi phí thêm phải khác TK trung gian."));
                }
                account_ok_soft(
                    c,
                    0,
                    "credit",
                    crate::pairs::soft::Side::Credit,
                    &a,
                    "chi phí thêm",
                    &["asset", "liability"],
                )
                .await?;
                let o = input
                    .extra_object
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("")
                    .to_owned();
                if !o.is_empty() {
                    let found: Option<Vec<u8>> = sqlx::query_scalar(
                        "SELECT id FROM accounting_object WHERE code = ?1 AND active = 1",
                    )
                    .bind(&o)
                    .fetch_optional(&mut *c)
                    .await
                    .map_err(db)?;
                    if found.is_none() {
                        return Err(AppError::not_found("đối tượng"));
                    }
                }
                (a, o)
            } else {
                (String::new(), String::new())
            };
            struct Res {
                role: &'static str,
                item_id: Vec<u8>,
                item: String,
                wh_id: Vec<u8>,
                wh: String,
                qty: Decimal,
                weight: String,
            }
            let mut res: Vec<Res> = Vec::new();
            for (role, list) in [("input", &input.inputs), ("output", &input.outputs)] {
                for l in list {
                    let item = item_by_code(c, &l.item).await?;
                    let (wh_id, wh) = warehouse_by_code(c, &l.warehouse).await?;
                    if item.inventory_account == transit {
                        return Err(bad(format!(
                            "TK trung gian {transit} trùng TK kho của mặt hàng {}; hãy chọn TK trung gian khác.",
                            item.code
                        )));
                    }
                    if role == "input" && item.method == "specific" {
                        return Err(bad(format!(
                            "Mặt hàng {} tính giá đích danh: chưa dùng được trong phiếu lắp ráp/tháo dỡ.",
                            item.code
                        )));
                    }
                    let qty = parse_qty(&l.qty)?;
                    let weight = if role == "output" && !assemble && input.outputs.len() > 1 {
                        let w = l.weight.as_deref().map(str::trim).unwrap_or("");
                        let d = Decimal::from_str(w).map_err(|_| {
                            bad(format!(
                                "Thành phần {}: phải nhập tỷ trọng phân bổ lớn hơn 0.",
                                item.code
                            ))
                        })?;
                        if d <= Decimal::ZERO || d.scale() > 4 {
                            return Err(bad(format!(
                                "Thành phần {}: tỷ trọng phải lớn hơn 0, tối đa 4 chữ số lẻ.",
                                item.code
                            )));
                        }
                        d.normalize().to_string()
                    } else {
                        String::new()
                    };
                    res.push(Res {
                        role,
                        item_id: item.id,
                        item: item.code,
                        wh_id,
                        wh,
                        qty,
                        weight,
                    });
                }
            }
            for o in res.iter().filter(|r| r.role == "output") {
                if res
                    .iter()
                    .any(|i| i.role == "input" && i.item_id == o.item_id)
                {
                    return Err(bad(format!(
                        "Mặt hàng {} vừa là linh kiện vừa là thành phẩm của cùng một phiếu.",
                        o.item
                    )));
                }
                if res
                    .iter()
                    .filter(|x| x.role == "output" && x.item_id == o.item_id)
                    .count()
                    > 1
                {
                    return Err(bad(format!(
                        "Thành phần {} xuất hiện nhiều lần: gộp thành một dòng.",
                        o.item
                    )));
                }
            }
            let year = input.date.year();
            let seq: i64 = sqlx::query_scalar(
                "SELECT COALESCE(MAX(seq), 0) + 1 FROM assembly WHERE kind = ?1 AND year = ?2",
            )
            .bind(kind)
            .bind(year)
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
            let doc_no = format!("{}{year}-{seq:04}", if assemble { "LR" } else { "TD" });
            let id = sqlx::query(
                "INSERT INTO assembly (kind, year, seq, doc_no, doc_date, status, transit_account, extra_cost, extra_account, \
                 extra_object, memo, created_by, created_at) VALUES (?1,?2,?3,?4,?5,'open',?6,?7,?8,?9,?10,?11,?12)",
            )
            .bind(kind)
            .bind(year)
            .bind(seq)
            .bind(&doc_no)
            .bind(d2s(input.date))
            .bind(&transit)
            .bind(input.extra_cost)
            .bind(&extra_account)
            .bind(&extra_object)
            .bind(&memo)
            .bind(&actor.username)
            .bind(t2s(now()))
            .execute(&mut *c)
            .await
            .map_err(db)?
            .last_insert_rowid();
            for (i, r) in res.iter().enumerate() {
                let mut move_id: Option<i64> = None;
                if r.role == "input" {
                    let default_acct: String = sqlx::query_scalar(
                        "SELECT inventory_account FROM stock_item WHERE id = ?1",
                    )
                    .bind(&r.item_id)
                    .fetch_one(&mut *c)
                    .await
                    .map_err(db)?;
                    let (pool, have) =
                        resolve_pool(c, &r.item_id, &r.item, &default_acct, &r.wh_id, None).await?;
                    if r.qty > have {
                        return Err(AppError::conflict(
                            "insufficient_stock",
                            format!(
                                "Kho {} chỉ còn {} {}, không đủ để xuất {}.",
                                r.wh,
                                have.normalize(),
                                r.item,
                                r.qty
                            ),
                        ));
                    }
                    ensure_available(
                        c, &r.item_id, &r.item, &r.wh_id, &r.wh, &pool, input.date, r.qty,
                    )
                    .await?;
                    let mid = insert_move(
                        c,
                        actor,
                        NewMove {
                            item: &r.item_id,
                            warehouse: &r.wh_id,
                            date: input.date,
                            kind: "issue",
                            qty: r.qty,
                            amount: None,
                            voucher: None,
                            memo: &format!("Xuất {} theo phiếu {doc_no}", label(kind)),
                            account: Some(&pool),
                        },
                    )
                    .await?;
                    update_move(c, mid, MoveChange::Debit(&transit)).await?;
                    move_id = Some(mid);
                }
                sqlx::query(
                    "INSERT INTO assembly_line (assembly_id, line_no, role, item_id, warehouse_id, qty, weight, move_id) \
                     VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
                )
                .bind(id)
                .bind(i as i64 + 1)
                .bind(r.role)
                .bind(&r.item_id)
                .bind(&r.wh_id)
                .bind(r.qty.to_string())
                .bind(&r.weight)
                .bind(move_id)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            }
            audit::append(c, &actor.username, "assembly_added", &doc_no, kind).await?;
            load(c, id).await
        })
    }

    pub(crate) async fn complete_assembly(
        &self,
        actor: &Actor,
        id: i64,
        input: &AssemblyCompleteInput,
    ) -> Result<AssemblyView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let h = head(c, id).await?;
            if h.status != "open" {
                return Err(AppError::conflict(
                    "assembly_not_open",
                    format!("Phiếu {} không còn ở trạng thái mở.", h.doc_no),
                ));
            }
            let ls = lines(c, id).await?;
            let ins: Vec<&LineRow> = ls.iter().filter(|l| l.role == "input").collect();
            let outs: Vec<&LineRow> = ls.iter().filter(|l| l.role == "output").collect();
            if ins.iter().any(|l| l.move_amount.is_none()) {
                return Err(AppError::conflict(
                    "assembly_not_costed",
                    "Linh kiện xuất kho chưa có giá vốn. Hãy chạy Kho ▸ Tính giá vốn đến ngày của phiếu trước, rồi hoàn tất.",
                ));
            }
            let date = input.date.unwrap_or(h.doc_date);
            if date < h.doc_date {
                return Err(bad("Ngày hoàn tất không được trước ngày lập phiếu."));
            }
            let input_cost: i64 = ins.iter().map(|l| l.move_amount.unwrap_or(0)).sum();
            let total = input_cost + h.extra_cost;
            let amounts = allocate(total, &outs)?;
            let memo = format!("Hoàn tất phiếu {} {}", label(&h.kind), h.doc_no);
            let mut vlines: Vec<VoucherLineInput> = Vec::new();
            if h.extra_cost > 0 {
                let object: Option<ObjectId> = if h.extra_object.is_empty() {
                    None
                } else {
                    let b: Option<Vec<u8>> = sqlx::query_scalar(
                        "SELECT id FROM accounting_object WHERE code = ?1 AND active = 1",
                    )
                    .bind(&h.extra_object)
                    .fetch_optional(&mut *c)
                    .await
                    .map_err(db)?;
                    let b = b.ok_or_else(|| AppError::not_found("đối tượng"))?;
                    Some(ObjectId::from_uuid(uuid_of(&b)?))
                };
                vlines.push(VoucherLineInput {
                    debit_code: Some(h.transit.clone()),
                    credit_code: Some(h.extra_account.clone()),
                    amount: Some(h.extra_cost),
                    credit_object: object,
                    memo: format!("Chi phí {} {}", label(&h.kind), h.doc_no),
                    ..Default::default()
                });
            }
            let mut inv_accounts: Vec<String> = Vec::new();
            for o in &outs {
                let inv: String =
                    sqlx::query_scalar("SELECT inventory_account FROM stock_item WHERE id = ?1")
                        .bind(&o.item_id)
                        .fetch_one(&mut *c)
                        .await
                        .map_err(db)?;
                inv_accounts.push(inv);
            }
            for (o, (amount, inv)) in outs.iter().zip(amounts.iter().zip(&inv_accounts)) {
                if *amount > 0 {
                    vlines.push(VoucherLineInput {
                        debit_code: Some(inv.clone()),
                        credit_code: Some(h.transit.clone()),
                        amount: Some(*amount),
                        memo: format!("Nhập kho {} — {}", o.item, h.doc_no),
                        ..Default::default()
                    });
                }
            }
            let mut voucher = None;
            if !vlines.is_empty() {
                let saved =
                    save_in_tx(c, actor, None, &pks(date, memo.clone(), vlines), None).await?;
                if saved.voucher.status != VoucherStatus::Posted {
                    act_in_tx(
                        c,
                        actor,
                        saved.voucher.id,
                        WorkflowAction::SelfPost,
                        "",
                        None,
                    )
                    .await?;
                }
                voucher = Some(saved.voucher.id);
            }
            for (o, amount) in outs.iter().zip(&amounts) {
                let mid = insert_move(
                    c,
                    actor,
                    NewMove {
                        item: &o.item_id,
                        warehouse: &o.wh_id,
                        date,
                        kind: "receipt",
                        qty: o.qty,
                        amount: Some(*amount),
                        voucher: if *amount > 0 { voucher } else { None },
                        memo: &format!("Nhập kho {} theo phiếu {}", label(&h.kind), h.doc_no),
                        account: None,
                    },
                )
                .await?;
                sqlx::query(
                    "UPDATE assembly_line SET move_id = ?3, amount = ?4 WHERE assembly_id = ?1 AND line_no = ?2",
                )
                .bind(id)
                .bind(o.line_no)
                .bind(mid)
                .bind(*amount)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            }
            sqlx::query(
                "UPDATE assembly SET status = 'completed', total_cost = ?2, completed_date = ?3, completion_voucher_id = ?4, \
                 completed_by = ?5, completed_at = ?6 WHERE id = ?1",
            )
            .bind(id)
            .bind(total)
            .bind(d2s(date))
            .bind(voucher.map(|v| v.as_uuid().as_bytes().to_vec()))
            .bind(&actor.username)
            .bind(t2s(now()))
            .execute(&mut *c)
            .await
            .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "assembly_completed",
                &h.doc_no,
                &total.to_string(),
            )
            .await?;
            load(c, id).await
        })
    }

    pub(crate) async fn reopen_assembly(
        &self,
        actor: &Actor,
        id: i64,
        input: &StockCancelInput,
    ) -> Result<AssemblyView, AppError> {
        let reason = need_reason(input)?;
        in_tx!(self, |tx| {
            let c = tx.c();
            let h = head(c, id).await?;
            if h.status != "completed" {
                return Err(AppError::conflict(
                    "assembly_not_completed",
                    format!("Phiếu {} chưa hoàn tất.", h.doc_no),
                ));
            }
            let ls = lines(c, id).await?;
            let outs: Vec<&LineRow> = ls.iter().filter(|l| l.role == "output").collect();
            for o in &outs {
                if let Some(mid) = o.move_id {
                    let m = find_move(c, mid).await?;
                    ensure_receipt_editable(c, &m).await?;
                }
            }
            if let Some(v) = &h.voucher {
                let vid = vab_domain::VoucherId::from_uuid(uuid_of(v)?);
                act_in_tx(c, actor, vid, WorkflowAction::Cancel, &reason, input.date).await?;
            }
            let made: Vec<i64> = outs.iter().filter_map(|o| o.move_id).collect();
            let left = Affected::of(c, &made).await?;
            delete_moves(c, &made).await?;
            left.ensure_not_short(c, receipt_needed).await?;
            sqlx::query("UPDATE assembly_line SET move_id = NULL, amount = NULL WHERE assembly_id = ?1 AND role = 'output'")
                .bind(id)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            sqlx::query(
                "UPDATE assembly SET status = 'open', total_cost = NULL, completed_date = NULL, completion_voucher_id = NULL, \
                 completed_by = NULL, completed_at = NULL WHERE id = ?1",
            )
            .bind(id)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            audit::append(c, &actor.username, "assembly_reopened", &h.doc_no, &reason).await?;
            load(c, id).await
        })
    }

    pub(crate) async fn cancel_assembly(
        &self,
        actor: &Actor,
        id: i64,
        input: &StockCancelInput,
    ) -> Result<AssemblyView, AppError> {
        let reason = need_reason(input)?;
        in_tx!(self, |tx| {
            let c = tx.c();
            let h = head(c, id).await?;
            if h.status != "open" {
                return Err(AppError::conflict(
                    "assembly_not_open",
                    if h.status == "completed" {
                        format!("Phiếu {} đã hoàn tất: hãy hủy hoàn tất trước.", h.doc_no)
                    } else {
                        format!("Phiếu {} đã hủy.", h.doc_no)
                    },
                ));
            }
            let ls = lines(c, id).await?;
            if ls
                .iter()
                .any(|l| l.role == "input" && l.move_amount.is_some())
            {
                return Err(AppError::conflict(
                    "assembly_costed",
                    "Linh kiện đã tính giá vốn. Hãy hủy lần tính giá vốn chứa chúng trước.",
                ));
            }
            crate::load::ensure_period_open(c, h.doc_date).await?;
            let taken: Vec<i64> = ls
                .iter()
                .filter(|l| l.role == "input")
                .filter_map(|l| l.move_id)
                .collect();
            delete_moves(c, &taken).await?;
            sqlx::query("UPDATE assembly_line SET move_id = NULL WHERE assembly_id = ?1")
                .bind(id)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            sqlx::query(
                "UPDATE assembly SET status = 'cancelled', cancel_reason = ?2 WHERE id = ?1",
            )
            .bind(id)
            .bind(&reason)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            audit::append(c, &actor.username, "assembly_cancelled", &h.doc_no, &reason).await?;
            load(c, id).await
        })
    }
}

vab_app::assembly_ops!(impl_port);

impl Db {
    pub fn assembly(&self) -> vab_app::service::AssemblyService<'_, Db> {
        vab_app::service::AssemblyService::new(self)
    }
}
