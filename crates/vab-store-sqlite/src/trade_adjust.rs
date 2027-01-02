mod foreign;
mod goods;
mod plan;
mod source;
pub(crate) use source::live_returns_of;
pub(crate) use source::refers_to;

use crate::codec::*;
use crate::pairs::soft;
use crate::stock::{
    NewMove, bad, delete_moves, ensure_receipt_removable, find_move, insert_move, item_by_code,
    parse_qty, pks, warehouse_by_code,
};
use crate::trade::{Kind, Partner, partner_by_code, settle_pick};
use crate::vouchers::{act_in_tx, save_in_tx};
use crate::{Db, audit, db, in_tx};
use plan::plan;
use rust_decimal::Decimal;
use sqlx::SqliteConnection;
use std::collections::BTreeMap;
use std::str::FromStr;
use time::Date;
use vab_app::AppError;
use vab_app::input::{VoucherInput, VoucherLineInput};
use vab_app::stock::StockCancelInput;
use vab_app::trade::*;
use vab_domain::permission::{Action, Actor, Function};
use vab_domain::tax::{TaxWarning, VAT_RATE_EXPIRED};
use vab_domain::workflow::WorkflowAction;
use vab_domain::{VoucherId, VoucherStatus};

#[derive(Clone, Copy, PartialEq, Eq)]
enum AdjustKind {
    SaleReturn,
    SaleDiscount,
    PurchaseReturn,
    PurchaseDiscount,
}

impl AdjustKind {
    fn parse(s: &str) -> Result<Self, AppError> {
        match s.trim() {
            "sale_return" => Ok(Self::SaleReturn),
            "sale_discount" => Ok(Self::SaleDiscount),
            "purchase_return" => Ok(Self::PurchaseReturn),
            "purchase_discount" => Ok(Self::PurchaseDiscount),
            other => Err(bad(format!(
                "Loại chứng từ không hợp lệ: {other} (sale_return, sale_discount, purchase_return, purchase_discount)."
            ))),
        }
    }
    fn as_str(self) -> &'static str {
        match self {
            Self::SaleReturn => "sale_return",
            Self::SaleDiscount => "sale_discount",
            Self::PurchaseReturn => "purchase_return",
            Self::PurchaseDiscount => "purchase_discount",
        }
    }
    fn function(self) -> Function {
        match self.base() {
            Kind::Sale => Function::Sale,
            Kind::Purchase => Function::Purchase,
        }
    }
    fn is_return(self) -> bool {
        matches!(self, Self::SaleReturn | Self::PurchaseReturn)
    }
    fn base(self) -> Kind {
        match self {
            Self::SaleReturn | Self::SaleDiscount => Kind::Sale,
            Self::PurchaseReturn | Self::PurchaseDiscount => Kind::Purchase,
        }
    }
    fn default_account(self) -> Option<&'static str> {
        match self {
            Self::SaleReturn | Self::SaleDiscount => Some("521"),
            Self::PurchaseReturn | Self::PurchaseDiscount => None,
        }
    }
    fn verb(self) -> &'static str {
        match self {
            Self::SaleReturn => "Hàng bán bị trả lại -",
            Self::SaleDiscount => "Giảm giá hàng bán -",
            Self::PurchaseReturn => "Hàng mua trả lại -",
            Self::PurchaseDiscount => "Giảm giá hàng mua -",
        }
    }
}

async fn replayed(
    c: &mut SqliteConnection,
    actor: &Actor,
    request_id: &str,
) -> Result<Option<VoucherId>, AppError> {
    let id: Option<Vec<u8>> = sqlx::query_scalar(
        "SELECT v.id FROM voucher v JOIN trade_adjust_doc t ON t.voucher_id = v.id \
         WHERE v.request_id IN (?1, ?2) AND v.created_by = ?3",
    )
    .bind(request_id)
    .bind(format!("{}:{request_id}", actor.user_id))
    .bind(actor.user_id.as_uuid().as_bytes().to_vec())
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    Ok(match id {
        Some(id) => Some(VoucherId::from_uuid(uuid_of(&id)?)),
        None => None,
    })
}

async fn ensure_return_issue_removable(
    c: &mut SqliteConnection,
    m: &crate::stock::MoveRow,
) -> Result<(), AppError> {
    let from = time::Date::from_calendar_date(m.date.year(), m.date.month(), 1)
        .map_err(AppError::internal)?;
    let costed: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM stock_move WHERE item_id = (SELECT item_id FROM stock_move WHERE id = ?1) \
         AND warehouse_id = (SELECT warehouse_id FROM stock_move WHERE id = ?1) AND id <> ?1 \
         AND kind IN ('issue','transfer_out') AND costed_voucher_id IS NOT NULL AND move_date >= ?2",
    )
    .bind(m.id)
    .bind(d2s(from))
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    if costed > 0 {
        return Err(AppError::conflict(
            "receipt_in_use",
            "Đã tính giá vốn xuất kho từ tháng của chứng từ hàng mua trả lại này. Hãy hủy lần tính giá vốn đó trước.",
        ));
    }
    Ok(())
}

async fn view_of(c: &mut SqliteConnection, vid: VoucherId) -> Result<AdjustView, AppError> {
    let r = sqlx::query(
        "SELECT t.kind, t.doc_date, t.original_ref, t.invoice_no, t.net_amount, t.vat_amount, t.settlement, t.settle_account, \
         o.code AS pcode, v.voucher_no, v.status, v.reversed_by, t.currency, t.original_amount, t.source_voucher_id, \
         COALESCE((SELECT u.display_name FROM app_user u WHERE u.id = v.created_by), '') AS author \
         FROM trade_adjust_doc t JOIN voucher v ON v.id = t.voucher_id JOIN accounting_object o ON o.id = t.partner_id \
         WHERE t.voucher_id = ?1",
    )
    .bind(vid.as_uuid().as_bytes().to_vec())
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?
    .ok_or_else(|| AppError::not_found("chứng từ điều chỉnh mua bán"))?;
    let net: i64 = col(&r, "net_amount")?;
    let vat: i64 = col(&r, "vat_amount")?;
    let status: String = col(&r, "status")?;
    let reversed: Option<Vec<u8>> = col(&r, "reversed_by")?;
    let source: Option<Vec<u8>> = col(&r, "source_voucher_id")?;
    let source_voucher_id = match source {
        Some(id) => VoucherId::from_uuid(uuid_of(&id)?).to_string(),
        None => String::new(),
    };
    let warnings = crate::invoice_lines::saved_warnings(c, vid).await?;
    Ok(AdjustView {
        voucher_id: vid.to_string(),
        voucher_no: col(&r, "voucher_no")?,
        kind: col(&r, "kind")?,
        date: col(&r, "doc_date")?,
        partner: col(&r, "pcode")?,
        original_invoice_no: col(&r, "original_ref")?,
        invoice_no: col(&r, "invoice_no")?,
        net_amount: net,
        vat_amount: vat,
        gross_amount: net + vat,
        settlement: col(&r, "settlement")?,
        settlement_account: col(&r, "settle_account")?,
        active: status == "posted" && reversed.is_none(),
        currency: col(&r, "currency")?,
        original_amount: col(&r, "original_amount")?,
        source_voucher_id,
        created_by: col(&r, "author")?,
        warnings,
    })
}

impl Db {
    pub(crate) async fn post_trade_adjust(
        &self,
        actor: &Actor,
        input: &AdjustInput,
        request_id: Option<&str>,
    ) -> Result<AdjustView, AppError> {
        let kind = AdjustKind::parse(&input.kind)?;
        in_tx!(self, |tx| {
            let c = tx.c();
            if let Some(rid) = request_id
                && let Some(vid) = replayed(c, actor, rid).await?
            {
                return view_of(c, vid).await;
            }
            let partner = partner_by_code(c, &input.partner, kind.base().partner_kind()).await?;
            let src = source::find(c, kind, input, &partner).await?;
            let fx = foreign::resolve(c, input, &src).await?;
            let p = plan(c, kind, input, &partner, fx.as_ref()).await?;
            let returned: Vec<(String, Decimal)> = if kind.is_return() {
                p.stock
                    .iter()
                    .map(|s| (s.item.code.clone(), s.qty))
                    .collect()
            } else {
                Vec::new()
            };
            let partial =
                source::check_limits(c, kind, &partner, &src, p.net, p.vat, p.original, &returned)
                    .await?;
            let memo = if input.memo.trim().is_empty() {
                format!("{} {}", kind.verb(), partner.name)
            } else {
                input.memo.clone()
            };
            let mut vinput: VoucherInput = pks(input.date, memo, p.lines);
            vinput.object_id = Some(partner.id);
            if let Some(f) = &fx {
                vinput.currency = Some(f.code.clone());
                vinput.exchange_rate = f.rate.clone();
                vinput.rate_reason = f.rate_reason.clone();
                vinput.cash_functional = input.cash_functional;
            }
            let saved = save_in_tx(c, actor, None, &vinput, request_id).await?;
            let vid = saved.voucher.id;
            if saved.voucher.status == VoucherStatus::Posted {
                return view_of(c, vid).await;
            }
            act_in_tx(c, actor, vid, WorkflowAction::SelfPost, "", None).await?;
            goods::write(c, actor, input.date, vid, &p.stock).await?;
            for (mv, amt) in &p.discounts {
                crate::purchase::insert_adjust_move(
                    c,
                    actor,
                    mv,
                    input.date,
                    -amt,
                    vid,
                    &format!("Giảm giá hàng mua - {}", partner.name),
                )
                .await?;
            }
            let original_ref = input
                .original_invoice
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
                "INSERT INTO trade_adjust_doc (voucher_id, kind, partner_id, doc_date, original_ref, invoice_no, net_amount, vat_amount, settlement, settle_account, \
                 source_voucher_id, currency, exchange_rate, original_amount, vat_manual) \
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,(SELECT CASE WHEN ?12 = '' THEN NULL ELSE exchange_rate END FROM voucher WHERE id = ?1),?13,?14)",
            )
            .bind(vid.as_uuid().as_bytes().to_vec())
            .bind(kind.as_str())
            .bind(partner.id.as_uuid().as_bytes().to_vec())
            .bind(d2s(input.date))
            .bind(&original_ref)
            .bind(&invoice_no)
            .bind(p.net)
            .bind(p.vat)
            .bind(if input.settlement.trim().is_empty() {
                "credit"
            } else {
                input.settlement.trim()
            })
            .bind(&p.settle)
            .bind(src.single_id().map(<[u8]>::to_vec))
            .bind(fx.as_ref().map_or("", |f| f.code.as_str()))
            .bind(p.original)
            .bind(i64::from(p.vat_manual))
            .execute(&mut *c)
            .await
            .map_err(db)?;
            for (code, (base_amt, vat_amt)) in &p.by_rate {
                sqlx::query(
                    "INSERT INTO trade_adjust_tax (voucher_id, vat_code, base, vat) VALUES (?1,?2,?3,?4)",
                )
                .bind(vid.as_uuid().as_bytes().to_vec())
                .bind(code)
                .bind(base_amt)
                .bind(vat_amt)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            }
            audit::append(
                c,
                &actor.username,
                &format!("trade_adjust_{}", kind.as_str()),
                saved.voucher.voucher_no.as_str(),
                &partner.name,
            )
            .await?;
            if !p.expired.is_empty() {
                audit::flag_voucher(
                    c,
                    &actor.username,
                    &vid.as_uuid().as_bytes()[..],
                    saved.voucher.voucher_no.as_str(),
                    VAT_RATE_EXPIRED,
                    Some(&p.expired.join(" ")),
                )
                .await?;
            }
            let mut view = view_of(c, vid).await?;
            view.warnings
                .extend(
                    src.warning
                        .iter()
                        .chain(partial.iter())
                        .map(|message| TaxWarning {
                            code: "adjust_source_unchecked",
                            message: message.clone(),
                        }),
                );
            Ok(view)
        })
    }

    pub(crate) async fn post_trade_adjust_needs(
        &self,
        _actor: &Actor,
        input: &AdjustInput,
        _request_id: Option<&str>,
    ) -> Result<Vec<(Function, Action)>, AppError> {
        Ok(vec![(
            AdjustKind::parse(&input.kind)?.function(),
            Action::CREATE,
        )])
    }

    async fn adjust_needs(
        &self,
        id: VoucherId,
        action: Action,
    ) -> Result<Vec<(Function, Action)>, AppError> {
        let mut r = self.read().await?;
        let kind: Option<String> =
            sqlx::query_scalar("SELECT kind FROM trade_adjust_doc WHERE voucher_id = ?1")
                .bind(id.as_uuid().as_bytes().to_vec())
                .fetch_optional(&mut *r)
                .await
                .map_err(db)?;
        Ok(match kind {
            Some(k) => vec![(AdjustKind::parse(&k)?.function(), action)],
            None => Vec::new(),
        })
    }

    pub(crate) async fn get_trade_adjust_needs(
        &self,
        _actor: &Actor,
        id: VoucherId,
    ) -> Result<Vec<(Function, Action)>, AppError> {
        self.adjust_needs(id, Action::USE).await
    }

    pub(crate) async fn cancel_trade_adjust_needs(
        &self,
        _actor: &Actor,
        id: VoucherId,
        _input: &StockCancelInput,
    ) -> Result<Vec<(Function, Action)>, AppError> {
        self.adjust_needs(id, Action::UNPOST).await
    }

    pub(crate) async fn get_trade_adjust(
        &self,
        _actor: &Actor,
        id: VoucherId,
    ) -> Result<AdjustView, AppError> {
        let mut r = self.read().await?;
        view_of(&mut r, id).await
    }

    pub(crate) async fn list_trade_adjusts(
        &self,
        actor: &Actor,
        kind: Option<&str>,
        from: time::Date,
        to: time::Date,
    ) -> Result<Vec<AdjustView>, AppError> {
        let sales = actor.has(Function::Sale, Action::USE);
        let purchases = actor.has(Function::Purchase, Action::USE);
        let allowed = match kind.map(str::trim).filter(|s| !s.is_empty()) {
            Some(k) => match AdjustKind::parse(k)?.base() {
                Kind::Sale => sales,
                Kind::Purchase => purchases,
            },
            None => sales || purchases,
        };
        if !allowed {
            return Err(AppError::forbidden());
        }
        let mut r = self.read().await?;
        let ids: Vec<Vec<u8>> = sqlx::query_scalar(
            "SELECT voucher_id FROM trade_adjust_doc WHERE doc_date BETWEEN ?1 AND ?2 AND (?3 IS NULL OR kind = ?3) \
             AND NOT EXISTS (SELECT 1 FROM voucher v WHERE v.id = trade_adjust_doc.voucher_id AND v.status = 'cancelled') \
             AND ((?4 AND kind LIKE 'sale%') OR (?5 AND kind LIKE 'purchase%')) \
             ORDER BY doc_date DESC, voucher_id DESC LIMIT 1000",
        )
        .bind(d2s(from))
        .bind(d2s(to))
        .bind(kind.map(str::trim).filter(|s| !s.is_empty()))
        .bind(sales)
        .bind(purchases)
        .fetch_all(&mut *r)
        .await
        .map_err(db)?;
        let mut out = Vec::new();
        for b in ids {
            out.push(view_of(&mut r, VoucherId::from_uuid(uuid_of(&b)?)).await?);
        }
        Ok(out)
    }

    pub(crate) async fn cancel_trade_adjust(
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
            let t = view_of(c, id).await?;
            if !t.active {
                return Err(AppError::conflict(
                    "already_reversed",
                    "Chứng từ đã được hủy hoặc bỏ ghi.",
                ));
            }
            let moves: Vec<i64> =
                sqlx::query_scalar("SELECT id FROM stock_move WHERE voucher_id = ?1 ORDER BY id")
                    .bind(id.as_uuid().as_bytes().to_vec())
                    .fetch_all(&mut *c)
                    .await
                    .map_err(db)?;
            for mid in &moves {
                let m = find_move(c, *mid).await?;
                if m.kind == "issue" {
                    ensure_return_issue_removable(c, &m).await?;
                } else {
                    ensure_receipt_removable(c, &m).await?;
                }
            }
            if !moves.is_empty() {
                delete_moves(c, &moves).await?;
            }
            act_in_tx(
                c,
                actor,
                id,
                WorkflowAction::Cancel,
                &input.reason,
                input.date,
            )
            .await?;
            Ok::<(), AppError>(())
        })
    }
}

vab_app::trade_adjust_ops!(impl_port);

impl Db {
    pub fn trade_adjust(&self) -> vab_app::service::TradeAdjustService<'_, Db> {
        vab_app::service::TradeAdjustService::new(self)
    }
}
