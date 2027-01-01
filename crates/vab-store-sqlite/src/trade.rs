use crate::codec::*;
use crate::load::tax_rules;
use crate::stock::{
    MoveChange, MoveRow, NewMove, bad, check_inventory_account, ensure_receipt_editable, find_move,
    insert_move, item_by_code, parse_qty, pks, resolve_pool, update_move, warehouse_by_code,
};
use crate::stock_doc::Src;
use crate::vouchers::{act_in_tx, save_in_tx};
use crate::{Db, audit, db, in_tx};
use sqlx::SqliteConnection;
use std::collections::BTreeMap;
use time::Date;
use vab_app::AppError;
use vab_app::input::{VoucherInput, VoucherLineInput};
use vab_app::stock::StockCancelInput;
use vab_app::trade::*;
use vab_domain::permission::Actor;
use vab_domain::tax::{InvoiceInfo, LineTax, TaxDirection, TaxRole};
use vab_domain::workflow::WorkflowAction;
use vab_domain::{DimKind, ObjectId, VoucherId, VoucherStatus};

mod advance;
mod amis;
mod duplicate;
mod offset;
mod partner;
mod plan;
mod removal;
mod settle;
mod small;
mod status;
#[allow(unused_imports)]
pub(crate) use duplicate::{Duplicate, find_duplicate_invoice};
use duplicate::{carry_acceptance, check_duplicates};
pub(crate) use partner::partner_by_code;
use plan::plan;
pub(crate) use plan::stock_line_numbers;
use removal::{
    drop_moves, ensure_removable, explain, keep_order, pools_of_voucher, removable, remove_moves,
};
pub(crate) use settle::{settle_account, settle_pick};
use small::is_foreign;
pub(crate) use small::scale;
pub(crate) use status::{cancel_trade_in_tx, repost_trade_in_tx, unpost_trade_in_tx};
use status::{ensure_no_live_returns, ensure_not_disposal};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Sale,
    Purchase,
}

impl Kind {
    fn as_str(self) -> &'static str {
        match self {
            Kind::Sale => "sale",
            Kind::Purchase => "purchase",
        }
    }
    pub(crate) fn partner_kind(self) -> &'static str {
        match self {
            Kind::Sale => "customer",
            Kind::Purchase => "supplier",
        }
    }
    pub(crate) fn partner_account(self) -> &'static str {
        match self {
            Kind::Sale => "131",
            Kind::Purchase => "331",
        }
    }
    pub(crate) fn direction(self) -> TaxDirection {
        match self {
            Kind::Sale => TaxDirection::Output,
            Kind::Purchase => TaxDirection::Input,
        }
    }
}

pub(crate) struct Partner {
    pub(crate) id: ObjectId,
    pub(crate) name: String,
    pub(crate) tax_code: String,
    pub(crate) address: String,
}

pub(crate) async fn view_of(
    c: &mut SqliteConnection,
    vid: VoucherId,
) -> Result<TradeView, AppError> {
    let r = sqlx::query(
        "SELECT t.kind, t.doc_date, t.invoice_no, t.net_amount, t.vat_amount, t.settlement, t.settle_account, t.currency, o.code AS pcode, \
         v.voucher_no, v.status, v.reversed_by, t.deliverer, t.attachments, t.reference, \
         COALESCE(b.code, '') AS bcode, COALESCE(b.name, '') AS bname, \
         COALESCE(json_extract(ti.input, '$.doc_type'), '') AS doc_type, \
         COALESCE(json_extract(ti.input, '$.invoice_mode'), '') AS invoice_mode, \
         COALESCE(json_extract(ti.input, '$.payment_method'), '') AS payment_method, \
         (SELECT COALESCE(SUM(tl.unseen), 0) FROM trade_line tl WHERE tl.voucher_id = t.voucher_id AND tl.unseen > 0) AS unseen_cells \
         FROM trade_doc t JOIN voucher v ON v.id = t.voucher_id JOIN accounting_object o ON o.id = t.partner_id \
         LEFT JOIN accounting_object b ON b.id = t.buyer_id \
         LEFT JOIN trade_input ti ON ti.voucher_id = t.voucher_id \
         WHERE t.voucher_id = ?1",
    )
    .bind(vid.as_uuid().as_bytes().to_vec())
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?
    .ok_or_else(|| AppError::not_found("chứng từ mua bán"))?;
    let moves: Vec<i64> =
        sqlx::query_scalar("SELECT id FROM stock_move WHERE voucher_id = ?1 ORDER BY id")
            .bind(vid.as_uuid().as_bytes().to_vec())
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
    let net: i64 = col(&r, "net_amount")?;
    let vat: i64 = col(&r, "vat_amount")?;
    let status: String = col(&r, "status")?;
    let reversed: Option<Vec<u8>> = col(&r, "reversed_by")?;
    let late = crate::purchase::received_invoice_of(c, vid).await?;
    let allocated_costs = crate::purchase::allocated_costs_of(c, vid).await?;
    let stored_invoice: String = col(&r, "invoice_no")?;
    let (invoice_no, invoice_late, invoice_receipt_no) = match late {
        Some((inv, no)) if stored_invoice.is_empty() => (inv, true, no),
        _ => (stored_invoice, false, String::new()),
    };
    Ok(TradeView {
        voucher_id: vid.to_string(),
        voucher_no: col(&r, "voucher_no")?,
        kind: col(&r, "kind")?,
        date: col(&r, "doc_date")?,
        partner: col(&r, "pcode")?,
        invoice_no,
        net_amount: net,
        vat_amount: vat,
        gross_amount: net + vat,
        settlement: col(&r, "settlement")?,
        settlement_account: col(&r, "settle_account")?,
        stock_moves: moves,
        active: status == "posted" && reversed.is_none(),
        status: if status == "posted" && reversed.is_some() {
            "cancelled".to_owned()
        } else {
            status.clone()
        },
        currency: col(&r, "currency")?,
        deliverer: col(&r, "deliverer")?,
        buyer: col(&r, "bcode")?,
        buyer_name: col(&r, "bname")?,
        attachments: col(&r, "attachments")?,
        reference: col(&r, "reference")?,
        invoice_late,
        invoice_receipt_no,
        allocated_costs,
        doc_type: col(&r, "doc_type")?,
        invoice_mode: col(&r, "invoice_mode")?,
        payment_method: col(&r, "payment_method")?,
        issued: crate::stock_doc::issued_of(c, &crate::stock_doc::Src::Voucher(vid.as_uuid()))
            .await?,
        link_notes: Vec::new(),
        unseen_cells: col(&r, "unseen_cells")?,
        warnings: crate::vat_expired::warnings(c, vid).await?,
    })
}

pub(crate) async fn post_trade_in_tx(
    c: &mut SqliteConnection,
    actor: &Actor,
    kind: Kind,
    input: &TradeInput,
    request_id: Option<&str>,
) -> Result<(TradeView, VoucherId), AppError> {
    let (v, vid, _) = post_core(c, actor, kind, input, request_id, None).await?;
    Ok((v, vid))
}

async fn post_core(
    c: &mut SqliteConnection,
    actor: &Actor,
    kind: Kind,
    input: &TradeInput,
    request_id: Option<&str>,
    existing: Option<VoucherId>,
) -> Result<(TradeView, VoucherId, bool), AppError> {
    if existing.is_none()
        && let Some(rid) = request_id.filter(|r| !r.is_empty())
        && let Some(vid) = duplicate::replayed(c, actor, rid).await?
    {
        return Ok((view_of(c, vid).await?, vid, true));
    }
    let partner = partner_by_code(c, &input.partner, kind.partner_kind()).await?;
    let buyer = crate::purchase::employee_by_code(c, input.buyer.as_deref()).await?;
    for (v, what, max) in [
        (&input.deliverer, "Người giao hàng", 200usize),
        (&input.attachments, "Số chứng từ gốc kèm theo", 100),
        (&input.reference, "Số chứng từ tham chiếu", 200),
    ] {
        if v.chars().count() > max {
            return Err(bad(format!("{what} dài quá {max} ký tự.")));
        }
    }
    let (mut p, mut stock_lines) = plan(c, kind, input, &partner).await?;
    let (warnings, accepted) = check_duplicates(c, kind, input, &partner, existing).await?;
    let verb = match kind {
        Kind::Sale => "Bán hàng cho",
        Kind::Purchase => "Mua hàng của",
    };
    let memo = if input.memo.trim().is_empty() {
        format!("{verb} {}", partner.name)
    } else {
        input.memo.clone()
    };
    let mut vinput: VoucherInput = pks(input.date, memo, p.lines);
    vinput.object_id = Some(partner.id);
    vinput.voucher_no = input
        .voucher_no
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(str::to_owned);
    let currency = doc_currency(input);
    let priced = if currency.is_empty() || !p.settle.starts_with(kind.partner_account()) {
        advance::Priced::new()
    } else {
        advance::leave_to_engine(
            c,
            kind,
            input.date,
            &currency,
            partner.id,
            &p.settle,
            &mut vinput.lines,
        )
        .await?
    };
    if !currency.is_empty() {
        vinput.currency = Some(currency.clone());
        vinput.exchange_rate = input.exchange_rate.clone();
        vinput.rate_reason = input.rate_reason.clone();
        vinput.cash_functional = input.cash_functional;
    }
    let saved = save_in_tx(c, actor, existing, &vinput, request_id).await?;
    let vid = saved.voucher.id;
    act_in_tx(c, actor, vid, WorkflowAction::SelfPost, "", None).await?;
    let numbers = stock_line_numbers(input);
    for (idx, invoiced) in &priced {
        if kind == Kind::Purchase
            && let Some(line) = saved.voucher.lines.get(*idx)
        {
            let goods = p.goods.iter().find(|g| g.0 == *idx).map(|g| g.1);
            if let Some(s) = stock_lines
                .iter_mut()
                .find(|s| Some(s.line) == goods && numbers.contains(&s.line))
            {
                s.amount += line.amount.amount.get() - invoiced;
            }
        }
        if !p.import_bases.iter().any(|b| b.0 == *idx) {
            p.import_bases.push((*idx, *invoiced));
        }
    }
    for (idx, base) in &p.import_bases {
        sqlx::query(
            "UPDATE invoice_line SET amount = ?3 WHERE voucher_id = ?1 AND line_no = ?2 AND role = 'goods'",
        )
        .bind(vid.as_uuid().as_bytes().to_vec())
        .bind(i64::try_from(*idx + 1).unwrap_or(0))
        .bind(*base)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    }
    let mut moves_made = 0usize;
    for s in &stock_lines {
        let it = item_by_code(c, &s.item).await?;
        if it.method == "specific" && kind == Kind::Sale {
            return Err(bad(format!(
                "Mặt hàng {} tính giá đích danh: lập phiếu xuất kho chỉ rõ lô, không xuất qua hóa đơn bán hàng.",
                it.code
            )));
        }
        let (wh, wh_code) = warehouse_by_code(c, &s.warehouse).await?;
        let id = match kind {
            Kind::Sale => {
                let (pool, have) = resolve_pool(
                    c,
                    &it.id,
                    &it.code,
                    &it.inventory_account,
                    &wh,
                    s.account.as_deref(),
                )
                .await?;
                if s.qty > have {
                    return Err(AppError::conflict(
                        "insufficient_stock",
                        format!(
                            "Kho {wh_code} chỉ còn {have} {}, không đủ để bán {}.",
                            it.code, s.qty
                        ),
                    ));
                }
                crate::stock::ensure_available(
                    c, &it.id, &it.code, &wh, &wh_code, &pool, input.date, s.qty,
                )
                .await?;
                crate::stock::ensure_lot(c, s.line, &it.id, &it.code, &wh, &s.lot.no, s.qty)
                    .await?;
                let mid = insert_move(
                    c,
                    actor,
                    NewMove {
                        item: &it.id,
                        warehouse: &wh,
                        date: input.date,
                        kind: "issue",
                        qty: s.qty,
                        amount: None,
                        voucher: Some(vid),
                        memo: &vinput.memo,
                        account: Some(&pool),
                    },
                )
                .await?;
                if let Some(a) = &s.cogs {
                    update_move(c, mid, MoveChange::Debit(a)).await?;
                }
                mid
            }
            Kind::Purchase => {
                insert_move(
                    c,
                    actor,
                    NewMove {
                        item: &it.id,
                        warehouse: &wh,
                        date: input.date,
                        kind: "receipt",
                        qty: s.qty,
                        amount: Some(s.amount),
                        voucher: Some(vid),
                        memo: &vinput.memo,
                        account: s.account.as_deref(),
                    },
                )
                .await?
            }
        };
        crate::stock::tag_lot(c, id, &s.lot).await?;
        moves_made += 1;
    }
    let invoice_no = input
        .invoice
        .as_ref()
        .map(|i| {
            format!(
                "{} {} {}",
                i.form_no.trim(),
                i.series.trim(),
                i.number.trim()
            )
        })
        .unwrap_or_default();
    sqlx::query(
        "INSERT INTO trade_doc (voucher_id, kind, partner_id, doc_date, invoice_no, net_amount, vat_amount, settlement, currency, \
         deliverer, buyer_id, attachments, reference, settle_account) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)",
    )
    .bind(vid.as_uuid().as_bytes().to_vec())
    .bind(kind.as_str())
    .bind(partner.id.as_uuid().as_bytes().to_vec())
    .bind(d2s(input.date))
    .bind(&invoice_no)
    .bind(p.net)
    .bind(p.vat)
    .bind(if input.settlement.trim().is_empty() {
        "credit"
    } else {
        input.settlement.trim()
    })
    .bind(&currency)
    .bind(input.deliverer.trim())
    .bind(buyer.map(|b| b.as_uuid().as_bytes().to_vec()))
    .bind(input.attachments.trim())
    .bind(input.reference.trim())
    .bind(&p.settle)
    .execute(&mut *c)
    .await
    .map_err(db)?;
    crate::trade_lines::insert_lines(c, vid, input).await?;
    let no = saved.voucher.voucher_no.as_str();
    crate::vat_expired::add_flag(c, &actor.username, vid, no, &p.expired).await?;
    audit::append(
        c,
        &actor.username,
        &format!("trade_{}", kind.as_str()),
        saved.voucher.voucher_no.as_str(),
        [
            format!("{moves_made} dòng kho"),
            vab_app::suggest::fill_summary(input),
            accepted,
        ]
        .join(". ")
        .trim_end_matches(". "),
    )
    .await?;
    let mut v = view_of(c, vid).await?;
    v.warnings.extend(warnings);
    Ok((v, vid, false))
}

async fn post_trade(
    db_: &Db,
    actor: &Actor,
    kind: Kind,
    input: &TradeInput,
    request_id: Option<&str>,
) -> Result<TradeView, AppError> {
    let input = &vab_app::suggest::tidy(input)?;
    in_tx!(db_, |tx| {
        let c = tx.c();
        let (v, vid, replayed) = post_core(c, actor, kind, input, request_id, None).await?;
        if replayed {
            return Ok(v);
        }
        save_input(c, vid, input).await?;
        crate::purchase::post_linked(c, actor, vid, input).await?;
        let v = if input.doc_type.is_some()
            || input.invoice_mode.is_some()
            || input.payment_method.is_some()
        {
            let mut fresh = view_of(c, vid).await?;
            fresh.warnings = v.warnings;
            fresh
        } else {
            v
        };
        Ok(v)
    })
}

fn doc_currency(input: &TradeInput) -> String {
    if is_foreign(input) {
        input
            .currency
            .as_deref()
            .unwrap_or("")
            .trim()
            .to_uppercase()
    } else {
        String::new()
    }
}

async fn save_input(
    c: &mut SqliteConnection,
    vid: VoucherId,
    input: &TradeInput,
) -> Result<(), AppError> {
    let j = serde_json::to_string(input).map_err(AppError::internal)?;
    sqlx::query("INSERT OR REPLACE INTO trade_input (voucher_id, input) VALUES (?1, ?2)")
        .bind(vid.as_uuid().as_bytes().to_vec())
        .bind(j)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    Ok(())
}

async fn load_input(c: &mut SqliteConnection, vid: VoucherId) -> Result<TradeInput, AppError> {
    let j: Option<String> =
        sqlx::query_scalar("SELECT input FROM trade_input WHERE voucher_id = ?1")
            .bind(vid.as_uuid().as_bytes().to_vec())
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
    let j = j.ok_or_else(|| {
        AppError::conflict(
            "edit_not_available",
            "Chứng từ này lập trước khi có chức năng sửa, hoặc do phân hệ khác lập (tài sản, đơn hàng): hủy và lập lại.",
        )
    })?;
    let mut input: TradeInput = serde_json::from_str(&j).map_err(AppError::internal)?;
    if input.voucher_no.is_some() {
        let current: Option<String> = sqlx::query_scalar(
            "SELECT voucher_no FROM voucher WHERE id = ?1 AND status <> 'cancelled'",
        )
        .bind(vid.as_uuid().as_bytes().to_vec())
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?;
        if current.is_some() {
            input.voucher_no = current;
        }
    }
    Ok(input)
}

async fn update_in_tx(
    c: &mut SqliteConnection,
    actor: &Actor,
    id: VoucherId,
    input: &TradeInput,
) -> Result<TradeView, AppError> {
    let input = &vab_app::suggest::tidy(input)?;
    let t = view_of(c, id).await?;
    if t.status == "draft" {
        let input = &carry_acceptance(&load_input(c, id).await?, input);
        let kind = if t.kind == "sale" {
            Kind::Sale
        } else {
            Kind::Purchase
        };
        let before = crate::pairs::summary(c, id).await?;
        let (v, vid) = repost_core(c, actor, id, kind, input).await?;
        let what = crate::pairs::change_note(c, vid, &before).await?;
        audit::append(c, &actor.username, "trade_edited", &t.voucher_no, &what).await?;
        return Ok(v);
    }
    if !t.active {
        return Err(AppError::conflict(
            "already_reversed",
            "Chứng từ đã được hủy hoặc bỏ ghi, không sửa được.",
        ));
    }
    let input = &carry_acceptance(&load_input(c, id).await?, input);
    crate::purchase::ensure_no_invoice_receipt(c, id).await?;
    ensure_no_live_returns(c, id, &t.voucher_no, "sửa").await?;
    crate::purchase::drop_linked(c, actor, id, "Sửa chứng từ mua hàng").await?;
    let kind = if t.kind == "sale" {
        Kind::Sale
    } else {
        Kind::Purchase
    };
    for mid in &t.stock_moves {
        let m = find_move(c, *mid).await?;
        if m.kind == "issue" {
            if m.amount.is_some() {
                return Err(AppError::conflict(
                    "issue_costed",
                    "Có dòng xuất kho đã tính giá vốn. Hãy hủy lần tính giá vốn chứa nó trước khi sửa.",
                ));
            }
        } else {
            if let Err(e) = ensure_receipt_editable(c, &m).await {
                return Err(explain(c, id, e).await);
            }
        }
    }
    let f = if t.kind == "sale" {
        vab_domain::permission::Function::Sale
    } else {
        vab_domain::permission::Function::Purchase
    };
    let old_ords: Vec<i64> = sqlx::query_scalar(
        "SELECT COALESCE(ord, id) FROM stock_move WHERE voucher_id = ?1 ORDER BY id",
    )
    .bind(id.as_uuid().as_bytes().to_vec())
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut pools = pools_of_voucher(c, id).await?;
    let before = crate::pairs::summary(c, id).await?;
    crate::vouchers::unpost_for_edit_in_tx(c, actor, id, f, "Sửa chứng từ mua bán").await?;
    drop_moves(c, id).await?;
    for sql in [
        "DELETE FROM trade_line WHERE voucher_id = ?1",
        "DELETE FROM trade_doc WHERE voucher_id = ?1",
    ] {
        sqlx::query(sql)
            .bind(id.as_uuid().as_bytes().to_vec())
            .execute(&mut *c)
            .await
            .map_err(db)?;
    }
    let (posted, vid, _) = post_core(c, actor, kind, input, None, Some(id)).await?;
    save_input(c, vid, input).await?;
    crate::purchase::post_linked(c, actor, vid, input).await?;
    if t.date == d2s(input.date) {
        keep_order(c, vid, &old_ords).await?;
    }
    pools.extend(pools_of_voucher(c, vid).await?);
    let mut notes = Vec::new();
    if kind == Kind::Purchase {
        let src = Src::Voucher(vid.as_uuid());
        crate::stock_doc::ensure_after_edit(c, &src, &pools).await?;
        notes = crate::stock_doc::relink(c, &src).await?;
        notes.extend(crate::stock_doc::over_notes(c, &src).await?);
    }
    notes.extend(crate::vouchers::released_links(c, id).await?);
    notes.extend(crate::orders::drop_stale_link(c, actor, vid).await?);
    let what = crate::pairs::change_note(c, vid, &before).await?;
    let what = if notes.is_empty() {
        what
    } else {
        format!("{what} {}", notes.join(" "))
    };
    audit::append(
        c,
        &actor.username,
        "trade_edited",
        &t.voucher_no,
        what.trim(),
    )
    .await?;
    let mut v = view_of(c, vid).await?;
    v.link_notes = notes;
    v.warnings = posted.warnings;
    Ok(v)
}

async fn repost_core(
    c: &mut SqliteConnection,
    actor: &Actor,
    id: VoucherId,
    kind: Kind,
    input: &TradeInput,
) -> Result<(TradeView, VoucherId), AppError> {
    drop_moves(c, id).await?;
    for sql in [
        "DELETE FROM trade_line WHERE voucher_id = ?1",
        "DELETE FROM trade_doc WHERE voucher_id = ?1",
    ] {
        sqlx::query(sql)
            .bind(id.as_uuid().as_bytes().to_vec())
            .execute(&mut *c)
            .await
            .map_err(db)?;
    }
    let (mut v, vid, _) = post_core(c, actor, kind, input, None, Some(id)).await?;
    save_input(c, vid, input).await?;
    crate::purchase::post_linked(c, actor, vid, input).await?;
    v.link_notes
        .extend(crate::orders::drop_stale_link(c, actor, vid).await?);
    Ok((v, vid))
}

impl Db {
    pub(crate) async fn post_sale(
        &self,
        actor: &Actor,
        input: &TradeInput,
        request_id: Option<&str>,
    ) -> Result<TradeView, AppError> {
        post_trade(self, actor, Kind::Sale, input, request_id).await
    }

    pub(crate) async fn post_purchase(
        &self,
        actor: &Actor,
        input: &TradeInput,
        request_id: Option<&str>,
    ) -> Result<TradeView, AppError> {
        post_trade(self, actor, Kind::Purchase, input, request_id).await
    }

    pub(crate) async fn update_trade(
        &self,
        actor: &Actor,
        id: VoucherId,
        input: &TradeInput,
    ) -> Result<TradeView, AppError> {
        self.update_trade_checked(actor, id, input, None).await
    }

    pub(crate) async fn update_trade_checked(
        &self,
        actor: &Actor,
        id: VoucherId,
        input: &TradeInput,
        expected_version: Option<i64>,
    ) -> Result<TradeView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            if let Some(want) = expected_version {
                let now: Option<i64> =
                    sqlx::query_scalar("SELECT version FROM voucher WHERE id = ?1")
                        .bind(id.as_uuid().as_bytes().to_vec())
                        .fetch_optional(&mut *c)
                        .await
                        .map_err(db)?;
                match now {
                    None => return Err(AppError::not_found("chứng từ")),
                    Some(v) if v != want => {
                        return Err(AppError::conflict(
                            "version_conflict",
                            "Chứng từ đã được người khác sửa. Hãy tải lại.",
                        ));
                    }
                    Some(_) => {}
                }
            }
            update_in_tx(c, actor, id, input).await
        })
    }

    pub(crate) async fn unpost_trade(
        &self,
        actor: &Actor,
        id: VoucherId,
        input: &StockCancelInput,
    ) -> Result<TradeView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            ensure_not_disposal(c, id).await?;
            unpost_trade_in_tx(c, actor, id, &input.reason).await
        })
    }

    pub(crate) async fn repost_trade(
        &self,
        actor: &Actor,
        id: VoucherId,
    ) -> Result<TradeView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            repost_trade_in_tx(c, actor, id).await
        })
    }

    pub(crate) async fn trade_input(
        &self,
        _actor: &Actor,
        id: VoucherId,
    ) -> Result<TradeInput, AppError> {
        let mut r = self.read().await?;
        load_input(&mut r, id).await
    }

    pub(crate) async fn mark_trade_seen(
        &self,
        actor: &Actor,
        id: VoucherId,
        input: &vab_app::suggest::SeenInput,
    ) -> Result<TradeInput, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let mut t = load_input(c, id).await?;
            let n = vab_app::suggest::mark_seen(&mut t, input);
            if n > 0 {
                save_input(c, id, &t).await?;
                for (i, l) in t.lines.iter().enumerate() {
                    sqlx::query(
                        "UPDATE trade_line SET unseen = ?3 WHERE voucher_id = ?1 AND line_no = ?2",
                    )
                    .bind(id.blob())
                    .bind(i64::try_from(i + 1).unwrap_or(0))
                    .bind(crate::trade_lines::unseen_of(l))
                    .execute(&mut *c)
                    .await
                    .map_err(db)?;
                }
                let no = view_of(c, id).await?.voucher_no;
                audit::append(
                    c,
                    &actor.username,
                    "trade_cells_seen",
                    &no,
                    &format!("Đã xem {n} ô VAB điền"),
                )
                .await?;
            }
            Ok::<_, AppError>(t)
        })
    }

    pub(crate) async fn get_trade(
        &self,
        _actor: &Actor,
        id: VoucherId,
    ) -> Result<TradeView, AppError> {
        let mut r = self.read().await?;
        view_of(&mut r, id).await
    }

    pub(crate) async fn list_trades(
        &self,
        _actor: &Actor,
        kind: Option<&str>,
        from: Date,
        to: Date,
    ) -> Result<Vec<TradeView>, AppError> {
        let mut r = self.read().await?;
        let ids: Vec<Vec<u8>> = sqlx::query_scalar(
            "SELECT voucher_id FROM trade_doc WHERE doc_date BETWEEN ?1 AND ?2 AND (?3 IS NULL OR kind = ?3) \
             ORDER BY doc_date DESC, voucher_id DESC LIMIT 1000",
        )
        .bind(d2s(from))
        .bind(d2s(to))
        .bind(kind.map(str::trim).filter(|s| !s.is_empty()))
        .fetch_all(&mut *r)
        .await
        .map_err(db)?;
        let mut out = Vec::new();
        for b in ids {
            out.push(view_of(&mut r, VoucherId::from_uuid(uuid_of(&b)?)).await?);
        }
        Ok(out)
    }

    pub(crate) async fn cancel_trade(
        &self,
        actor: &Actor,
        id: VoucherId,
        input: &StockCancelInput,
    ) -> Result<(), AppError> {
        if input.reason.trim().is_empty() {
            return Err(AppError::bad_request(
                "reason_required",
                "Phải nhập lý do hủy chứng từ.",
            ));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            ensure_not_disposal(c, id).await?;
            cancel_trade_in_tx(c, actor, id, input).await
        })
    }
}

vab_app::trade_ops!(impl_port);

impl Db {
    pub fn trade(&self) -> vab_app::service::TradeService<'_, Db> {
        vab_app::service::TradeService::new(self)
    }
}
