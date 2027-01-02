use crate::codec::*;
use crate::load::tax_rules;
use crate::stock::{item_by_code, parse_qty};
use crate::trade::partner_by_code;
use crate::{Db, audit, db, in_tx};
use rust_decimal::{Decimal, RoundingStrategy};
use sqlx::SqliteConnection;
use sqlx::sqlite::SqliteRow;
use std::collections::BTreeMap;
use time::Date;

mod follow;
pub(crate) use follow::{drop_stale_link, returned};
use vab_app::AppError;
use vab_app::orders::{
    OrderCancelInput, OrderDocView, OrderInput, OrderLineView, OrderLinkInput, OrderView,
};
use vab_domain::VoucherId;
use vab_domain::permission::Actor;

const MAX_LINES: usize = 200;
const MAX_AMOUNT: i64 = 1_000_000_000_000_000;

fn bad(msg: impl Into<String>) -> AppError {
    AppError::bad_request("invalid_input", msg)
}

fn prefix(kind: &str) -> &'static str {
    match kind {
        "quote" => "BG",
        "sales_order" => "DB",
        _ => "DM",
    }
}

fn partner_kind(kind: &str) -> &'static str {
    if kind == "purchase_order" {
        "supplier"
    } else {
        "customer"
    }
}

fn label(kind: &str) -> &'static str {
    match kind {
        "quote" => "báo giá",
        "sales_order" => "đơn bán hàng",
        _ => "đơn mua hàng",
    }
}

fn text(label: &str, s: &str, max: usize, multiline: bool) -> Result<String, AppError> {
    let t = s.trim();
    if t.chars().count() > max
        || t.chars()
            .any(|c| c.is_control() && !(multiline && matches!(c, '\n' | '\r')))
    {
        return Err(bad(format!(
            "{label}: tối đa {max} ký tự, không có ký tự điều khiển."
        )));
    }
    Ok(t.replace("\r\n", "\n"))
}

struct Prepared {
    partner: crate::trade::Partner,
    lines: Vec<PLine>,
    memo: String,
    terms: String,
    net: i64,
    vat: i64,
    rules: vab_domain::tax::TaxRules,
}

struct PLine {
    description: String,
    item_id: Option<Vec<u8>>,
    unit: String,
    qty: Decimal,
    unit_price: i64,
    amount: i64,
    vat_code: String,
    vat: i64,
}

async fn prepare(
    c: &mut SqliteConnection,
    kind: &str,
    input: &OrderInput,
) -> Result<Prepared, AppError> {
    if input.lines.is_empty() || input.lines.len() > MAX_LINES {
        return Err(bad(format!("Phải có từ 1 đến {MAX_LINES} dòng hàng.")));
    }
    if let Some(due) = input.due_date
        && due < input.date
    {
        return Err(bad(
            "Ngày giao hoặc hạn hiệu lực không được trước ngày lập.",
        ));
    }
    let partner = partner_by_code(c, &input.partner, partner_kind(kind)).await?;
    let rules = tax_rules(c).await?;
    let mut lines = Vec::new();
    let (mut net, mut vat) = (0i64, 0i64);
    for (i, l) in input.lines.iter().enumerate() {
        let n = i + 1;
        let description = text(&format!("Dòng {n}, diễn giải"), &l.description, 200, false)?;
        let qty =
            parse_qty(&l.qty).map_err(|_| bad(format!("Dòng {n}: số lượng không hợp lệ.")))?;
        if l.unit_price < 0 || l.unit_price > MAX_AMOUNT {
            return Err(bad(format!("Dòng {n}: đơn giá không hợp lệ.")));
        }
        let (item_id, unit, desc) = match l.item.as_deref().map(str::trim).filter(|s| !s.is_empty())
        {
            Some(code) => {
                let it = item_by_code(c, code).await?;
                let r: (String, String) =
                    sqlx::query_as("SELECT unit, name FROM stock_item WHERE id = ?1")
                        .bind(&it.id)
                        .fetch_one(&mut *c)
                        .await
                        .map_err(db)?;
                let d = if description.is_empty() {
                    r.1
                } else {
                    description
                };
                (Some(it.id), r.0, d)
            }
            None => {
                if description.is_empty() {
                    return Err(bad(format!("Dòng {n}: nhập diễn giải hoặc chọn mặt hàng.")));
                }
                (None, String::new(), description)
            }
        };
        let amount = i64::try_from(
            (qty * Decimal::from(l.unit_price))
                .round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero),
        )
        .map_err(|_| bad(format!("Dòng {n}: thành tiền quá lớn.")))?;
        if amount > MAX_AMOUNT {
            return Err(bad(format!("Dòng {n}: thành tiền quá lớn.")));
        }
        let vat_code = l
            .vat_code
            .as_deref()
            .map(str::trim)
            .unwrap_or("")
            .to_owned();
        let line_vat =
            if vat_code.is_empty() {
                0
            } else {
                let dated = rules.rate_or_expired(&vat_code, input.date).ok_or_else(|| {
                bad(format!(
                    "Dòng {n}: mã thuế suất {vat_code} không có trong danh mục thuế suất GTGT."
                ))
            })?;
                vab_domain::tax::compute_vat(amount, dated.rate.percent)?
            };
        net = net
            .checked_add(amount)
            .filter(|v| *v <= MAX_AMOUNT)
            .ok_or_else(|| bad("Tổng tiền quá lớn."))?;
        vat += line_vat;
        lines.push(PLine {
            description: desc,
            item_id,
            unit,
            qty,
            unit_price: l.unit_price,
            amount,
            vat_code,
            vat: line_vat,
        });
    }
    Ok(Prepared {
        partner,
        lines,
        memo: text("Ghi chú", &input.memo, 500, true)?,
        terms: text("Điều khoản", &input.terms, 2000, true)?,
        net,
        vat,
        rules,
    })
}

async fn save_lines(c: &mut SqliteConnection, id: i64, p: &Prepared) -> Result<(), AppError> {
    sqlx::query("DELETE FROM order_line WHERE order_id = ?1")
        .bind(id)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    for (i, l) in p.lines.iter().enumerate() {
        sqlx::query(
            "INSERT INTO order_line (order_id, line_no, description, item_id, unit, qty, unit_price, amount, vat_code, vat_amount) \
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
        )
        .bind(id)
        .bind(i64::try_from(i + 1).unwrap_or(i64::MAX))
        .bind(&l.description)
        .bind(&l.item_id)
        .bind(&l.unit)
        .bind(l.qty.to_string())
        .bind(l.unit_price)
        .bind(l.amount)
        .bind(&l.vat_code)
        .bind(l.vat)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    }
    Ok(())
}

async fn next_seq(c: &mut SqliteConnection, kind: &str, year: i32) -> Result<i64, AppError> {
    sqlx::query_scalar(
        "SELECT COALESCE(MAX(seq), 0) + 1 FROM order_doc WHERE kind = ?1 AND year = ?2",
    )
    .bind(kind)
    .bind(i64::from(year))
    .fetch_one(&mut *c)
    .await
    .map_err(db)
}

async fn insert_order(
    c: &mut SqliteConnection,
    actor: &Actor,
    kind: &str,
    date: Date,
    due: Option<Date>,
    p: &Prepared,
    source: Option<i64>,
) -> Result<i64, AppError> {
    let year = date.year();
    let seq = next_seq(c, kind, year).await?;
    let no = format!("{}{year}-{seq:04}", prefix(kind));
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO order_doc (kind, year, seq, doc_no, doc_date, due_date, partner_id, status, memo, terms, net_amount, vat_amount, \
         source_id, created_by, created_at) VALUES (?1,?2,?3,?4,?5,?6,?7,'draft',?8,?9,?10,?11,?12,?13,?14) RETURNING id",
    )
    .bind(kind)
    .bind(i64::from(year))
    .bind(seq)
    .bind(&no)
    .bind(d2s(date))
    .bind(due.map(d2s))
    .bind(p.partner.id.as_uuid().as_bytes().to_vec())
    .bind(&p.memo)
    .bind(&p.terms)
    .bind(p.net)
    .bind(p.vat)
    .bind(source)
    .bind(&actor.username)
    .bind(t2s(now()))
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    save_lines(c, id, p).await?;
    audit::append(
        c,
        &actor.username,
        "order_added",
        &no,
        &format!("{} dòng, {} đồng", p.lines.len(), p.net),
    )
    .await?;
    follow::note_expired(c, actor, &no, &p.rules, kind, date, &p.lines).await?;
    Ok(id)
}

const SELECT: &str = "SELECT o.id, o.kind, o.doc_no, o.doc_date, o.due_date, o.partner_id, o.status, o.memo, o.terms, o.net_amount, \
     o.vat_amount, o.source_id, o.converted_to, o.cancel_reason, o.created_by, o.version FROM order_doc o";

async fn number_of(c: &mut SqliteConnection, id: Option<i64>) -> Result<Option<String>, AppError> {
    match id {
        None => Ok(None),
        Some(i) => sqlx::query_scalar("SELECT doc_no FROM order_doc WHERE id = ?1")
            .bind(i)
            .fetch_optional(&mut *c)
            .await
            .map_err(db),
    }
}

async fn documents(c: &mut SqliteConnection, id: i64) -> Result<Vec<OrderDocView>, AppError> {
    let rows = sqlx::query(
        "SELECT l.voucher_id, v.voucher_no, v.status, v.reversed_by, t.doc_date, t.invoice_no, t.net_amount, t.vat_amount \
         FROM order_link l JOIN trade_doc t ON t.voucher_id = l.voucher_id JOIN voucher v ON v.id = l.voucher_id \
         WHERE l.order_id = ?1 ORDER BY t.doc_date, v.voucher_no",
    )
    .bind(id)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut out = Vec::new();
    for r in &rows {
        let b: Vec<u8> = col(r, "voucher_id")?;
        let status: String = col(r, "status")?;
        let reversed: Option<Vec<u8>> = col(r, "reversed_by")?;
        out.push(OrderDocView {
            voucher_id: VoucherId::from_uuid(uuid_of(&b)?).to_string(),
            voucher_no: col(r, "voucher_no")?,
            date: col(r, "doc_date")?,
            invoice_no: col(r, "invoice_no")?,
            net_amount: col(r, "net_amount")?,
            vat_amount: col(r, "vat_amount")?,
            active: status == "posted" && reversed.is_none(),
        });
    }
    Ok(out)
}

async fn moved_qty(
    c: &mut SqliteConnection,
    id: i64,
    kind: &str,
) -> Result<BTreeMap<Vec<u8>, Decimal>, AppError> {
    let mk = if kind == "purchase_order" {
        "receipt"
    } else {
        "issue"
    };
    let rows = sqlx::query(
        "SELECT m.item_id, m.qty FROM stock_move m JOIN order_link l ON l.voucher_id = m.voucher_id \
         JOIN voucher v ON v.id = m.voucher_id \
         WHERE l.order_id = ?1 AND m.kind = ?2 AND v.status = 'posted' AND v.reversed_by IS NULL",
    )
    .bind(id)
    .bind(mk)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut out: BTreeMap<Vec<u8>, Decimal> = BTreeMap::new();
    for r in &rows {
        let item: Vec<u8> = col(r, "item_id")?;
        let q: String = col(r, "qty")?;
        let q: Decimal = q
            .parse()
            .map_err(|_| AppError::internal("số lượng phiếu kho không đọc được"))?;
        *out.entry(item).or_default() += q;
    }
    Ok(out)
}

async fn view_of(c: &mut SqliteConnection, r: &SqliteRow) -> Result<OrderView, AppError> {
    let id: i64 = col(r, "id")?;
    let kind: String = col(r, "kind")?;
    let status: String = col(r, "status")?;
    let pid: Vec<u8> = col(r, "partner_id")?;
    let (pcode, pname): (String, String) =
        sqlx::query_as("SELECT code, name FROM accounting_object WHERE id = ?1")
            .bind(&pid)
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
    let docs = documents(c, id).await?;
    let mut pool = moved_qty(c, id, &kind).await?;
    let mut returned_net = 0i64;
    for back in returned(c, Some(id)).await? {
        if !back.is_goods() {
            continue;
        }
        returned_net += back.net;
        for (item, qty, _) in back.moves(c).await? {
            let q: Decimal = qty
                .parse()
                .map_err(|_| AppError::internal("số lượng phiếu kho không đọc được"))?;
            if let Some(have) = pool.get_mut(&item) {
                *have = (*have - q).max(Decimal::ZERO);
            }
        }
    }
    let lrows = sqlx::query(
        "SELECT l.line_no, l.description, l.item_id, l.unit, l.qty, l.unit_price, l.amount, l.vat_code, l.vat_amount, \
         (SELECT code FROM stock_item WHERE id = l.item_id) AS icode FROM order_line l WHERE l.order_id = ?1 ORDER BY l.line_no",
    )
    .bind(id)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut lines: Vec<OrderLineView> = Vec::new();
    let mut last_of_item: BTreeMap<Vec<u8>, usize> = BTreeMap::new();
    let mut item_lines = 0usize;
    let mut item_lines_done = 0usize;
    for lr in &lrows {
        let qty_s: String = col(lr, "qty")?;
        let qty: Decimal = qty_s
            .parse()
            .map_err(|_| AppError::internal("số lượng dòng đơn không đọc được"))?;
        let item: Option<Vec<u8>> = col(lr, "item_id")?;
        let (fulfilled, remaining) = match &item {
            Some(it) => {
                item_lines += 1;
                let have = pool.get_mut(it);
                let got = match have {
                    Some(p) => {
                        let take = (*p).min(qty);
                        *p -= take;
                        take
                    }
                    None => Decimal::ZERO,
                };
                last_of_item.insert(it.clone(), lines.len());
                (Some(got), Some(qty - got))
            }
            None => (None, None),
        };
        lines.push(OrderLineView {
            line_no: col(lr, "line_no")?,
            description: col(lr, "description")?,
            item: col(lr, "icode")?,
            unit: col(lr, "unit")?,
            qty: qty.normalize().to_string(),
            unit_price: col(lr, "unit_price")?,
            amount: col(lr, "amount")?,
            vat_code: col(lr, "vat_code")?,
            vat_amount: col(lr, "vat_amount")?,
            fulfilled_qty: fulfilled.map(|d| d.normalize().to_string()),
            remaining_qty: remaining.map(|d| d.normalize().to_string()),
        });
    }
    for (it, left) in pool {
        if left > Decimal::ZERO
            && let Some(&i) = last_of_item.get(&it)
        {
            let cur: Decimal = lines[i]
                .fulfilled_qty
                .as_deref()
                .and_then(|s| s.parse().ok())
                .unwrap_or_default();
            lines[i].fulfilled_qty = Some((cur + left).normalize().to_string());
        }
    }
    for l in &lines {
        if l.remaining_qty.as_deref().is_some_and(|s| s == "0") {
            item_lines_done += 1;
        }
    }
    let net: i64 = col(r, "net_amount")?;
    let vat: i64 = col(r, "vat_amount")?;
    let gross_done: i64 = docs.iter().filter(|d| d.active).map(|d| d.net_amount).sum();
    let fulfilled_net = gross_done - returned_net;
    let any_active = docs.iter().any(|d| d.active);
    let fulfilment = if kind == "quote" {
        "n/a"
    } else if !any_active {
        "none"
    } else if item_lines > 0 {
        if item_lines_done == item_lines {
            "complete"
        } else {
            "partial"
        }
    } else if fulfilled_net >= net {
        "complete"
    } else {
        "partial"
    };
    let due: Option<String> = col(r, "due_date")?;
    let overdue = status == "confirmed"
        && fulfilment != "complete"
        && fulfilment != "n/a"
        && due
            .as_deref()
            .is_some_and(|d| d < d2s(vab_domain::dates::business_today()).as_str());
    let date: String = col(r, "doc_date")?;
    let warnings = follow::vat_warnings(
        &tax_rules(c).await?,
        &kind,
        s2d(&date)?,
        lines.iter().map(|l| l.vat_code.as_str()),
    );
    Ok(OrderView {
        version: col(r, "version")?,
        warnings,
        returned_net,
        id,
        kind,
        order_no: col(r, "doc_no")?,
        date,
        due_date: due,
        partner: pcode,
        partner_name: pname,
        status,
        memo: col(r, "memo")?,
        terms: col(r, "terms")?,
        net_amount: net,
        vat_amount: vat,
        gross_amount: net + vat,
        source_no: number_of(c, col(r, "source_id")?).await?,
        converted_to: number_of(c, col(r, "converted_to")?).await?,
        cancel_reason: col(r, "cancel_reason")?,
        created_by: col(r, "created_by")?,
        lines,
        documents: docs,
        fulfilled_net,
        fulfilment: fulfilment.into(),
        overdue,
    })
}

async fn load(c: &mut SqliteConnection, id: i64) -> Result<OrderView, AppError> {
    let r = sqlx::query(crate::sqlsafe::sql(&[SELECT, " WHERE o.id = ?1"]))
        .bind(id)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?
        .ok_or_else(|| AppError::not_found("báo giá/đơn hàng"))?;
    view_of(c, &r).await
}

async fn head(
    c: &mut SqliteConnection,
    id: i64,
) -> Result<(String, String, String, Vec<u8>), AppError> {
    sqlx::query_as("SELECT kind, status, doc_no, partner_id FROM order_doc WHERE id = ?1")
        .bind(id)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?
        .ok_or_else(|| AppError::not_found("báo giá/đơn hàng"))
}

fn conflict(code: &'static str, msg: impl Into<String>) -> AppError {
    AppError::conflict(code, msg)
}

async fn set_status(
    c: &mut SqliteConnection,
    actor: &Actor,
    id: i64,
    status: &str,
) -> Result<(), AppError> {
    sqlx::query("UPDATE order_doc SET status = ?2, updated_by = ?3, updated_at = ?4 WHERE id = ?1")
        .bind(id)
        .bind(status)
        .bind(&actor.username)
        .bind(t2s(now()))
        .execute(&mut *c)
        .await
        .map_err(db)?;
    Ok(())
}

impl Db {
    pub(crate) async fn list_orders(
        &self,
        _actor: &Actor,
        kind: Option<&str>,
        status: Option<&str>,
        from: Option<Date>,
        to: Option<Date>,
    ) -> Result<Vec<OrderView>, AppError> {
        let mut r = self.read().await?;
        let rows = sqlx::query(crate::sqlsafe::sql(&[
            SELECT,
            " WHERE (?1 IS NULL OR o.kind = ?1) AND (?2 IS NULL OR o.status = ?2) AND (?3 IS NULL OR o.doc_date >= ?3) \
             AND (?4 IS NULL OR o.doc_date <= ?4) ORDER BY o.doc_date DESC, o.id DESC",
        ]))
        .bind(kind)
        .bind(status)
        .bind(from.map(d2s))
        .bind(to.map(d2s))
        .fetch_all(&mut *r)
        .await
        .map_err(db)?;
        let mut out = Vec::with_capacity(rows.len());
        for row in &rows {
            out.push(view_of(&mut r, row).await?);
        }
        Ok(out)
    }

    pub(crate) async fn get_order(&self, _actor: &Actor, id: i64) -> Result<OrderView, AppError> {
        let mut r = self.read().await?;
        load(&mut r, id).await
    }

    pub(crate) async fn add_order(
        &self,
        actor: &Actor,
        input: &OrderInput,
    ) -> Result<OrderView, AppError> {
        let kind = input.kind.trim();
        if !matches!(kind, "quote" | "sales_order" | "purchase_order") {
            return Err(bad(
                "Loại phải là quote (báo giá), sales_order (đơn bán) hoặc purchase_order (đơn mua).",
            ));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let p = prepare(c, kind, input).await?;
            let id = insert_order(c, actor, kind, input.date, input.due_date, &p, None).await?;
            load(c, id).await
        })
    }

    pub(crate) async fn update_order(
        &self,
        actor: &Actor,
        id: i64,
        input: &OrderInput,
    ) -> Result<OrderView, AppError> {
        self.update_order_checked(actor, id, input, None).await
    }

    pub(crate) async fn update_order_checked(
        &self,
        actor: &Actor,
        id: i64,
        input: &OrderInput,
        expected_version: Option<i64>,
    ) -> Result<OrderView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let (kind, status, no, _) = head(c, id).await?;
            if status != "draft" {
                return Err(conflict(
                    "order_not_draft",
                    format!(
                        "{} {no} đã chốt hoặc đã đóng: chỉ sửa được bản nháp.",
                        label(&kind)
                    ),
                ));
            }
            if !input.kind.trim().is_empty() && input.kind.trim() != kind {
                return Err(bad("Không đổi được loại của báo giá/đơn hàng."));
            }
            follow::ensure_version(c, id, &kind, expected_version).await?;
            let p = prepare(c, &kind, input).await?;
            sqlx::query(
                "UPDATE order_doc SET doc_date = ?2, due_date = ?3, partner_id = ?4, memo = ?5, terms = ?6, net_amount = ?7, \
                 vat_amount = ?8, updated_by = ?9, updated_at = ?10, version = version + 1 WHERE id = ?1",
            )
            .bind(id)
            .bind(d2s(input.date))
            .bind(input.due_date.map(d2s))
            .bind(p.partner.id.as_uuid().as_bytes().to_vec())
            .bind(&p.memo)
            .bind(&p.terms)
            .bind(p.net)
            .bind(p.vat)
            .bind(&actor.username)
            .bind(t2s(now()))
            .execute(&mut *c)
            .await
            .map_err(db)?;
            save_lines(c, id, &p).await?;
            audit::append(
                c,
                &actor.username,
                "order_updated",
                &no,
                &format!("{} đồng", p.net),
            )
            .await?;
            follow::note_expired(c, actor, &no, &p.rules, &kind, input.date, &p.lines).await?;
            load(c, id).await
        })
    }

    pub(crate) async fn delete_order(&self, actor: &Actor, id: i64) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let (kind, status, no, _) = head(c, id).await?;
            if status != "draft" {
                return Err(conflict(
                    "order_not_draft",
                    format!(
                        "Chỉ xóa được {} nháp; {no} đã chốt thì hủy kèm lý do.",
                        label(&kind)
                    ),
                ));
            }
            for t in ["order_line", "order_link"] {
                sqlx::query(crate::sqlsafe::sql(&[
                    "DELETE FROM ",
                    t,
                    " WHERE order_id = ?1",
                ]))
                .bind(id)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            }
            sqlx::query("DELETE FROM order_doc WHERE id = ?1")
                .bind(id)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            audit::append(c, &actor.username, "order_deleted", &no, "").await?;
            Ok::<(), AppError>(())
        })
    }

    pub(crate) async fn confirm_order(
        &self,
        actor: &Actor,
        id: i64,
    ) -> Result<OrderView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let (kind, status, no, _) = head(c, id).await?;
            if status != "draft" {
                return Err(conflict(
                    "order_not_draft",
                    format!("{} {no} không còn ở trạng thái nháp.", label(&kind)),
                ));
            }
            set_status(c, actor, id, "confirmed").await?;
            audit::append(c, &actor.username, "order_confirmed", &no, "").await?;
            load(c, id).await
        })
    }

    pub(crate) async fn close_order(&self, actor: &Actor, id: i64) -> Result<OrderView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let (kind, status, no, _) = head(c, id).await?;
            if status != "confirmed" {
                return Err(conflict(
                    "order_not_open",
                    format!("Chỉ đóng được {} đã chốt và còn mở.", label(&kind)),
                ));
            }
            set_status(c, actor, id, "closed").await?;
            audit::append(c, &actor.username, "order_closed", &no, "").await?;
            load(c, id).await
        })
    }

    pub(crate) async fn cancel_order(
        &self,
        actor: &Actor,
        id: i64,
        input: &OrderCancelInput,
    ) -> Result<OrderView, AppError> {
        let reason = text("Lý do hủy", &input.reason, 500, false)?;
        if reason.is_empty() {
            return Err(AppError::bad_request(
                "reason_required",
                "Phải nhập lý do hủy.",
            ));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let (kind, status, no, _) = head(c, id).await?;
            if !matches!(status.as_str(), "draft" | "confirmed") {
                return Err(conflict(
                    "order_not_open",
                    format!("{} {no} đã đóng hoặc đã hủy.", label(&kind)),
                ));
            }
            let active = documents(c, id).await?.iter().filter(|d| d.active).count();
            if active > 0 {
                return Err(conflict(
                    "order_has_documents",
                    format!(
                        "{no} còn {active} chứng từ đang hiệu lực: gỡ chứng từ khỏi đơn hoặc hủy chứng từ trước."
                    ),
                ));
            }
            sqlx::query(
                "UPDATE order_doc SET status = 'cancelled', cancel_reason = ?2, updated_by = ?3, updated_at = ?4 WHERE id = ?1",
            )
            .bind(id)
            .bind(&reason)
            .bind(&actor.username)
            .bind(t2s(now()))
            .execute(&mut *c)
            .await
            .map_err(db)?;
            audit::append(c, &actor.username, "order_cancelled", &no, &reason).await?;
            follow::release_links(c, actor, id, &no).await?;
            load(c, id).await
        })
    }

    pub(crate) async fn convert_quote(
        &self,
        actor: &Actor,
        id: i64,
    ) -> Result<OrderView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let (kind, status, no, _) = head(c, id).await?;
            if kind != "quote" {
                return Err(bad("Chỉ báo giá mới chuyển thành đơn bán hàng."));
            }
            if status != "confirmed" {
                return Err(conflict(
                    "order_not_open",
                    format!(
                        "Báo giá {no} phải ở trạng thái đã chốt (còn mở) mới chuyển thành đơn bán."
                    ),
                ));
            }
            let q = load(c, id).await?;
            if q.converted_to.is_some() {
                return Err(conflict(
                    "quote_converted",
                    format!("Báo giá {no} đã chuyển thành đơn bán."),
                ));
            }
            let input = OrderInput {
                kind: "sales_order".into(),
                date: vab_domain::dates::business_today(),
                due_date: None,
                partner: q.partner.clone(),
                lines: q
                    .lines
                    .iter()
                    .map(|l| vab_app::orders::OrderLineInput {
                        description: l.description.clone(),
                        item: l.item.clone(),
                        qty: l.qty.clone(),
                        unit_price: l.unit_price,
                        vat_code: (!l.vat_code.is_empty()).then(|| l.vat_code.clone()),
                    })
                    .collect(),
                memo: q.memo.clone(),
                terms: q.terms.clone(),
            };
            let p = prepare(c, "sales_order", &input).await?;
            let new_id =
                insert_order(c, actor, "sales_order", input.date, None, &p, Some(id)).await?;
            sqlx::query(
                "UPDATE order_doc SET converted_to = ?2, status = 'closed', updated_by = ?3, updated_at = ?4 WHERE id = ?1",
            )
            .bind(id)
            .bind(new_id)
            .bind(&actor.username)
            .bind(t2s(now()))
            .execute(&mut *c)
            .await
            .map_err(db)?;
            audit::append(c, &actor.username, "quote_converted", &no, "").await?;
            load(c, new_id).await
        })
    }

    pub(crate) async fn link_order_document(
        &self,
        actor: &Actor,
        id: i64,
        input: &OrderLinkInput,
    ) -> Result<OrderView, AppError> {
        let vid: VoucherId = input
            .voucher_id
            .parse()
            .map_err(|_| bad("Mã chứng từ không hợp lệ."))?;
        in_tx!(self, |tx| {
            let c = tx.c();
            let (kind, status, no, partner) = head(c, id).await?;
            let want = match kind.as_str() {
                "sales_order" => "sale",
                "purchase_order" => "purchase",
                _ => return Err(bad("Chỉ đơn bán hàng và đơn mua hàng mới gắn chứng từ.")),
            };
            if status != "confirmed" {
                return Err(conflict(
                    "order_not_open",
                    format!("{no} phải ở trạng thái đã chốt và còn mở mới gắn được chứng từ."),
                ));
            }
            let vb = vid.as_uuid().as_bytes().to_vec();
            let t: (String, Vec<u8>, String, Option<Vec<u8>>) = sqlx::query_as(
                "SELECT t.kind, t.partner_id, v.status, v.reversed_by FROM trade_doc t JOIN voucher v ON v.id = t.voucher_id \
                 WHERE t.voucher_id = ?1",
            )
            .bind(&vb)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?
            .ok_or_else(|| AppError::not_found("chứng từ mua bán"))?;
            if t.0 != want {
                return Err(bad(format!(
                    "{} chỉ gắn chứng từ {}.",
                    label(&kind),
                    if want == "sale" {
                        "bán hàng"
                    } else {
                        "mua hàng"
                    }
                )));
            }
            if t.1 != partner {
                return Err(bad("Chứng từ thuộc đối tượng khác với đối tượng của đơn."));
            }
            if t.2 != "posted" || t.3.is_some() {
                return Err(conflict(
                    "voucher_not_active",
                    "Chứng từ chưa ghi sổ hoặc đã bị hủy.",
                ));
            }
            let other: Option<String> = sqlx::query_scalar(
                "SELECT o.doc_no FROM order_link l JOIN order_doc o ON o.id = l.order_id WHERE l.voucher_id = ?1",
            )
            .bind(&vb)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
            if let Some(o) = other {
                return Err(conflict(
                    "order_doc_linked",
                    format!("Chứng từ này đã gắn vào {o}; gỡ khỏi đơn đó trước."),
                ));
            }
            sqlx::query(
                "INSERT INTO order_link (order_id, voucher_id, linked_by, linked_at) VALUES (?1,?2,?3,?4)",
            )
            .bind(id)
            .bind(&vb)
            .bind(&actor.username)
            .bind(t2s(now()))
            .execute(&mut *c)
            .await
            .map_err(db)?;
            audit::append(c, &actor.username, "order_linked", &no, &vid.to_string()).await?;
            load(c, id).await
        })
    }

    pub(crate) async fn unlink_order_document(
        &self,
        actor: &Actor,
        id: i64,
        voucher_id: &str,
    ) -> Result<OrderView, AppError> {
        let vid: VoucherId = voucher_id
            .parse()
            .map_err(|_| bad("Mã chứng từ không hợp lệ."))?;
        in_tx!(self, |tx| {
            let c = tx.c();
            let (_, status, no, _) = head(c, id).await?;
            if !matches!(status.as_str(), "confirmed" | "cancelled") {
                return Err(conflict(
                    "order_not_open",
                    format!("{no} chưa chốt hoặc đã đóng: không gỡ chứng từ được."),
                ));
            }
            let n = sqlx::query("DELETE FROM order_link WHERE order_id = ?1 AND voucher_id = ?2")
                .bind(id)
                .bind(vid.as_uuid().as_bytes().to_vec())
                .execute(&mut *c)
                .await
                .map_err(db)?
                .rows_affected();
            if n == 0 {
                return Err(AppError::not_found("chứng từ gắn vào đơn"));
            }
            audit::append(c, &actor.username, "order_unlinked", &no, &vid.to_string()).await?;
            load(c, id).await
        })
    }
}

vab_app::orders_ops!(impl_port);

impl Db {
    pub fn orders(&self) -> vab_app::service::OrdersService<'_, Db> {
        vab_app::service::OrdersService::new(self)
    }
}
