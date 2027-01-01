use super::foreign::{Fx, fx_of, post_voucher_fx, split, split_original};
use super::*;
use crate::trade::{Partner, partner_by_code};
use crate::{audit, in_tx};
use std::collections::BTreeSet;
use vab_app::stock::StockCancelInput;
use vab_domain::tax::{InvoiceInfo, LineTax, TaxDirection, TaxRole};

struct Target {
    vid: VoucherId,
    no: String,
    mv: MoveRow,
    value: i64,
    dims: TradeDims,
    amount: i64,
}

struct CostPlan {
    partner: Partner,
    settle: String,
    vat: i64,
    nd: bool,
    allocated: i64,
    targets: Vec<Target>,
    tax: Option<(InvoiceInfo, String, bool)>,
    allocate: String,
    invoice_no: String,
    amount: i64,
    fx: Option<Fx>,
    expired: Option<String>,
}

#[allow(clippy::too_many_lines)]
async fn plan(
    c: &mut SqliteConnection,
    input: &PurchaseCostInput,
    fixed: Option<&[i64]>,
) -> Result<CostPlan, AppError> {
    let fx = fx_of(
        c,
        input.currency.as_deref(),
        input.exchange_rate.as_deref(),
        &input.rate_reason,
        input.date,
    )
    .await?;
    let total = match (&fx, input.original) {
        (Some(x), Some(o)) if o > 0 => x.vnd(o)?,
        (Some(x), _) => {
            return Err(bad(format!(
                "Nhập số tiền chi phí bằng {} lớn hơn 0.",
                x.code
            )));
        }
        (None, _) => input.amount,
    };
    if total <= 0 {
        return Err(bad("Số tiền chi phí phải lớn hơn 0."));
    }
    if fx.is_some() && (input.invoice.is_some() || input.vat_code.is_some()) {
        return Err(bad(
            "Chi phí ngoại tệ không kèm hóa đơn GTGT ở đây. Có hóa đơn GTGT thì ghi số đồng theo tỷ giá trên hóa đơn.",
        ));
    }
    let partner = partner_by_code(c, &input.partner, "supplier").await?;
    let settle = settle_of(c, &input.settlement, input.settlement_account.as_deref()).await?;
    let allocate = match input.allocate.trim() {
        "" | "value" => "value",
        "qty" => "qty",
        "manual" => "manual",
        o => {
            return Err(bad(format!(
                "Tiêu thức phân bổ {o} không hợp lệ (value, qty hoặc manual)."
            )));
        }
    };
    if input.targets.is_empty() {
        return Err(bad("Chọn ít nhất một chứng từ mua để phân bổ chi phí."));
    }
    let vcode = input
        .vat_code
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let nd = input.non_deductible == Some(true);
    let mut expired = None;
    let (vat, tax, invoice_no) = match (input.invoice.as_ref(), vcode) {
        (Some(inv), Some(code)) => {
            for (v, what) in [
                (&inv.form_no, "ký hiệu mẫu số"),
                (&inv.series, "ký hiệu hóa đơn"),
                (&inv.number, "số hóa đơn"),
            ] {
                if v.trim().is_empty() {
                    return Err(bad(format!("Thiếu {what} của hóa đơn chi phí.")));
                }
            }
            if partner.tax_code.trim().is_empty() && !nd {
                return Err(bad(format!(
                    "Nhà cung cấp {} chưa có mã số thuế: hóa đơn đầu vào phải có mã số thuế người bán.",
                    input.partner.trim()
                )));
            }
            let rules = crate::load::tax_rules(c).await?;
            let (rate, warning) =
                crate::vat_expired::rate(&rules, code, inv.date, "Chi phí mua hàng", &inv.number)?;
            expired = warning;
            let calc = vab_domain::tax::compute_vat(total, rate.percent)?;
            let v = match input.vat_amount {
                None => calc,
                Some(t) if t < 0 => return Err(bad("Tiền thuế không được âm.")),
                Some(t) => t,
            };
            let gap = v - calc;
            let reason = input
                .vat_reason
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty());
            if gap.abs() > 10 && reason.is_none() {
                return Err(bad(format!(
                    "Thuế GTGT nhập {v}, tính theo thuế suất {calc}, lệch {gap:+} đồng. Nhập lý do sửa thuế."
                )));
            }
            if v == 0 && calc != 0 {
                return Err(bad(format!(
                    "Thuế suất {code} có tiền thuế bằng 0: nhập tiền thuế hoặc dùng thuế suất KCT, KKKNT, 0."
                )));
            }
            let info = InvoiceInfo {
                direction: TaxDirection::Input,
                kind: if inv.kind.trim().is_empty() {
                    "gtgt".into()
                } else {
                    inv.kind.trim().to_owned()
                },
                form_no: inv.form_no.trim().to_owned(),
                series: inv.series.trim().to_owned(),
                number: inv.number.trim().to_owned(),
                date: inv.date,
                authority_code: None,
                party_tax_code: partner.tax_code.clone(),
                party_name: partner.name.clone(),
                party_address: partner.address.clone(),
            };
            let no = format!(
                "{} {} {}",
                inv.form_no.trim(),
                inv.series.trim(),
                inv.number.trim()
            );
            (v, Some((info, code.to_owned(), nd)), no)
        }
        (Some(_), None) => return Err(bad("Có hóa đơn thì cần mã thuế suất GTGT.")),
        (None, Some(_)) => return Err(bad("Không có hóa đơn thì không ghi thuế GTGT.")),
        (None, None) => {
            if input.vat_amount.is_some() || nd {
                return Err(bad(
                    "Không có hóa đơn thì không ghi tiền thuế GTGT hay thuế không khấu trừ.",
                ));
            }
            (0, None, String::new())
        }
    };
    let allocated = total + if nd { vat } else { 0 };
    let mut seen = BTreeSet::new();
    let mut groups: Vec<(Vec<Target>, Option<i64>)> = Vec::new();
    for t in &input.targets {
        let vid = parse_vid(&t.voucher_id)?;
        if !seen.insert(vid.to_string()) {
            return Err(bad(format!("Chứng từ {} được chọn hai lần.", t.voucher_id)));
        }
        let r: Option<(String, String)> =
            sqlx::query_as("SELECT kind, doc_date FROM trade_doc WHERE voucher_id = ?1")
                .bind(vid_bytes(vid))
                .fetch_optional(&mut *c)
                .await
                .map_err(db)?;
        let (kind, d) = r.ok_or_else(|| AppError::not_found("chứng từ mua hàng"))?;
        let (no, active) = voucher_state(c, vid).await?;
        if kind != "purchase" {
            return Err(bad(format!("Chứng từ {no} không phải chứng từ mua hàng.")));
        }
        if !active {
            return Err(conflict(
                "already_reversed",
                format!("Chứng từ {no} đã bị hủy hoặc bỏ ghi."),
            ));
        }
        if s2d(&d)? > input.date {
            return Err(bad(format!(
                "Chứng từ {no} ngày {d} sau ngày chứng từ chi phí {}.",
                d2s(input.date)
            )));
        }
        let lines = source_lines(c, vid, &no).await?;
        let mut ts = Vec::new();
        for l in lines {
            let Some(mid) = l.move_id else { continue };
            let mv = target_move(c, mid).await?;
            ts.push(Target {
                vid,
                no: no.clone(),
                value: mv.amount.unwrap_or(0),
                mv,
                dims: l.dims.clone(),
                amount: 0,
            });
        }
        if ts.is_empty() {
            return Err(bad(format!(
                "Chứng từ {no} không có dòng nhập kho hoặc hàng đi đường: dòng không qua kho không nhận phân bổ chi phí."
            )));
        }
        match (allocate, t.amount) {
            ("manual", None) => {
                return Err(bad(format!(
                    "Phân bổ nhập tay: nhập số chi phí cho chứng từ {no}."
                )));
            }
            ("manual", Some(a)) if a < 0 => {
                return Err(bad(format!("Số phân bổ cho chứng từ {no} không được âm.")));
            }
            ("manual", a) => groups.push((ts, a)),
            (_, _) => groups.push((ts, None)),
        }
    }
    let value_w = |t: &Target| Decimal::from(t.value.max(0));
    if allocate == "manual" {
        let sum: i64 = groups.iter().map(|g| g.1.unwrap_or(0)).sum();
        if sum != total {
            return Err(bad(format!(
                "Tổng số phân bổ nhập tay {sum} khác số tiền chi phí {}.",
                total
            )));
        }
        let per = split(
            allocated,
            &groups
                .iter()
                .map(|g| Decimal::from(g.1.unwrap_or(0)))
                .collect::<Vec<_>>(),
        )?;
        for (g, total) in groups.iter_mut().zip(per) {
            if total == 0 {
                continue;
            }
            let pieces = split(total, &g.0.iter().map(value_w).collect::<Vec<_>>())?;
            for (t, p) in g.0.iter_mut().zip(pieces) {
                t.amount = p;
            }
        }
    } else {
        let all: Vec<&Target> = groups.iter().flat_map(|g| g.0.iter()).collect();
        let weights: Vec<Decimal> = all
            .iter()
            .map(|t| {
                if allocate == "qty" {
                    t.mv.qty
                } else {
                    value_w(t)
                }
            })
            .collect();
        let pieces = split(allocated, &weights)?;
        let mut it = pieces.into_iter();
        for g in &mut groups {
            for t in &mut g.0 {
                t.amount = it.next().unwrap_or(0);
            }
        }
    }
    let mut targets: Vec<Target> = groups.into_iter().flat_map(|g| g.0).collect();
    if let Some(f) = fixed {
        if f.len() != targets.len() || f.iter().sum::<i64>() != allocated {
            return Err(AppError::internal(
                "phần chia phí trước thông quan không khớp dòng hàng",
            ));
        }
        for (t, a) in targets.iter_mut().zip(f) {
            t.amount = *a;
        }
    }
    for t in &targets {
        if t.amount != 0 {
            check_adjust(c, &t.mv, input.date, t.amount).await?;
        }
    }
    Ok(CostPlan {
        partner,
        settle,
        vat,
        nd,
        allocated,
        targets,
        tax,
        allocate: allocate.to_owned(),
        invoice_no,
        amount: total,
        fx,
        expired,
    })
}

async fn alloc_rows(
    c: &mut SqliteConnection,
    p: &CostPlan,
    moves: &[Option<i64>],
) -> Result<Vec<PurchaseCostAllocRow>, AppError> {
    let mut out = Vec::new();
    for (t, m) in p.targets.iter().zip(moves) {
        let (_, _, code, _, wh) = move_keys(c, t.mv.id).await?;
        out.push(PurchaseCostAllocRow {
            target_voucher_id: t.vid.to_string(),
            target_voucher_no: t.no.clone(),
            target_move_id: t.mv.id,
            item: code,
            warehouse: wh,
            account: t.mv.inventory_account.clone(),
            qty: t.mv.qty.normalize().to_string(),
            value: t.value,
            amount: t.amount,
            adjust_move_id: *m,
        });
    }
    Ok(out)
}

#[allow(clippy::too_many_lines, clippy::collapsible_if)]
pub(super) async fn post_in_tx(
    c: &mut SqliteConnection,
    actor: &Actor,
    input: &PurchaseCostInput,
    request_id: Option<&str>,
    origin: Option<(VoucherId, &[i64])>,
) -> Result<PurchaseCostView, AppError> {
    if let Some(rid) = request_id.filter(|s| !s.is_empty()) {
        let again: Option<Vec<u8>> = sqlx::query_scalar(
            "SELECT p.voucher_id FROM purchase_cost p JOIN voucher v ON v.id = p.voucher_id \
             WHERE v.request_id IN (?1, ?2) AND v.created_by = ?3",
        )
        .bind(rid)
        .bind(format!("{}:{rid}", actor.user_id))
        .bind(actor.user_id.blob())
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?;
        if let Some(b) = again {
            return view_of(c, VoucherId::from_uuid(uuid_of(&b)?)).await;
        }
    }
    let p = plan(c, input, origin.map(|o| o.1)).await?;
    let originals = match (&p.fx, input.original) {
        (Some(_), Some(o)) => {
            split_original(o, &p.targets.iter().map(|t| t.amount).collect::<Vec<_>>())?
        }
        _ => Vec::new(),
    };
    let obj = p.settle.starts_with("331").then_some(p.partner.id);
    let what = if input.description.trim().is_empty() {
        "Chi phí mua hàng".to_owned()
    } else {
        format!("Chi phí mua hàng: {}", input.description.trim())
    };
    let group = p
        .tax
        .as_ref()
        .map(|(inf, code, _)| format!("CPMH-{}-{code}", inf.number));
    let rules = crate::load::tax_rules(c).await?;
    let mut lines = Vec::new();
    let mut expected = 0i64;
    for (i, t) in p.targets.iter().enumerate() {
        if t.amount == 0 {
            continue;
        }
        let goods_tax = match (&p.tax, &group) {
            (Some((inf, code, false)), Some(g)) => {
                let (rate, _) = crate::vat_expired::rate(
                    &rules,
                    code,
                    inf.date,
                    "Chi phí mua hàng",
                    &inf.number,
                )?;
                expected += vab_domain::tax::compute_vat(t.amount, rate.percent)?;
                Some(LineTax {
                    role: TaxRole::Goods,
                    group: g.clone(),
                    vat_code: Some(code.clone()),
                    manual: false,
                    invoice: Some(inf.clone()),
                })
            }
            _ => None,
        };
        let (_, _, code, _, _) = move_keys(c, t.mv.id).await?;
        lines.push(VoucherLineInput {
            debit_code: Some(t.mv.inventory_account.clone()),
            credit_code: Some(p.settle.clone()),
            amount: Some(t.amount),
            original: originals.get(i).copied(),
            credit_object: obj,
            memo: format!("{what} ({code}, {})", t.no),
            tax: goods_tax,
            dims: dims_of_line(c, &t.dims).await?,
            ..Default::default()
        });
    }
    if let (Some((_, code, false)), Some(g)) = (&p.tax, &group) {
        if p.vat > 0 {
            lines.push(VoucherLineInput {
                debit_code: Some(crate::leafpick::input_vat_account(c, 0, None, "").await?),
                credit_code: Some(p.settle.clone()),
                amount: Some(p.vat),
                credit_object: obj,
                memo: format!("Thuế GTGT {code} của chi phí mua hàng"),
                tax: Some(LineTax {
                    role: TaxRole::Vat,
                    group: g.clone(),
                    vat_code: None,
                    manual: p.vat != expected,
                    invoice: None,
                }),
                ..Default::default()
            });
        }
    }
    let memo = if input.memo.trim().is_empty() {
        format!("{what} của {}", p.partner.name)
    } else {
        input.memo.trim().to_owned()
    };
    let (vid, no, again) = post_voucher_fx(
        c,
        actor,
        input.date,
        memo.clone(),
        Some(p.partner.id),
        lines,
        request_id,
        p.fx.as_ref(),
    )
    .await?;
    if again {
        return view_of(c, vid).await;
    }
    if p.nd {
        let more: Vec<String> = p.expired.iter().cloned().collect();
        crate::vat_expired::add_flag(c, &actor.username, vid, &no, &more).await?;
    }
    for (i, t) in p.targets.iter().enumerate() {
        let adj = if t.amount == 0 {
            None
        } else {
            Some(insert_adjust_move(c, actor, &t.mv, input.date, t.amount, vid, &what).await?)
        };
        sqlx::query(
            "INSERT INTO purchase_cost_alloc (voucher_id, line_no, target_voucher_id, target_move_id, adjust_move_id, amount) \
             VALUES (?1,?2,?3,?4,?5,?6)",
        )
        .bind(vid_bytes(vid))
        .bind(i64::try_from(i + 1).unwrap_or(0))
        .bind(vid_bytes(t.vid))
        .bind(t.mv.id)
        .bind(adj)
        .bind(t.amount)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    }
    let j = serde_json::to_string(input).map_err(AppError::internal)?;
    sqlx::query(
        "INSERT INTO purchase_cost (voucher_id, partner_id, doc_date, description, amount, vat_amount, non_deductible, allocate, \
         invoice_no, settlement, input, currency, original, origin_id) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)",
    )
    .bind(vid_bytes(vid))
    .bind(p.partner.id.as_uuid().as_bytes().to_vec())
    .bind(d2s(input.date))
    .bind(input.description.trim())
    .bind(p.amount)
    .bind(p.vat)
    .bind(i64::from(p.nd))
    .bind(&p.allocate)
    .bind(&p.invoice_no)
    .bind(if input.settlement.trim().is_empty() {
        "credit"
    } else {
        input.settlement.trim()
    })
    .bind(j)
    .bind(p.fx.as_ref().map_or("", |f| f.code.as_str()))
    .bind(p.fx.as_ref().and(input.original))
    .bind(origin.map(|o| vid_bytes(o.0)))
    .execute(&mut *c)
    .await
    .map_err(db)?;
    let v = view_of(c, vid).await?;
    audit::append(
        c,
        &actor.username,
        "purchase_cost",
        &v.voucher_no,
        &p.allocated.to_string(),
    )
    .await?;
    Ok(v)
}

type HeadRow = (
    String,
    String,
    i64,
    i64,
    String,
    String,
    String,
    String,
    String,
    String,
);
type FxRow = (String, Option<i64>, Option<String>);
type AllocRow = (Vec<u8>, String, i64, Option<i64>, i64);

pub(super) async fn view_of(
    c: &mut SqliteConnection,
    vid: VoucherId,
) -> Result<PurchaseCostView, AppError> {
    let r: Option<HeadRow> = sqlx::query_as(
        "SELECT p.doc_date, p.description, p.amount, p.vat_amount, p.allocate, p.invoice_no, p.settlement, o.code, o.name, \
         v.voucher_no FROM purchase_cost p JOIN accounting_object o ON o.id = p.partner_id JOIN voucher v ON v.id = p.voucher_id \
         WHERE p.voucher_id = ?1",
    )
    .bind(vid_bytes(vid))
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    let (date, desc, amount, vat, allocate, invoice_no, settlement, pcode, pname, vno) =
        r.ok_or_else(|| AppError::not_found("chứng từ chi phí mua hàng"))?;
    let (currency, original, origin_no): FxRow = sqlx::query_as(
        "SELECT p.currency, p.original, (SELECT voucher_no FROM voucher WHERE id = p.origin_id) FROM purchase_cost p WHERE p.voucher_id = ?1",
    )
    .bind(vid_bytes(vid))
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    let (_, active) = voucher_state(c, vid).await?;
    let rows: Vec<AllocRow> = sqlx::query_as(
        "SELECT a.target_voucher_id, v.voucher_no, a.target_move_id, a.adjust_move_id, a.amount FROM purchase_cost_alloc a \
         JOIN voucher v ON v.id = a.target_voucher_id WHERE a.voucher_id = ?1 ORDER BY a.line_no",
    )
    .bind(vid_bytes(vid))
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut allocations = Vec::new();
    let mut total = 0i64;
    for (tv, tno, mid, adj, amt) in rows {
        total += amt;
        let m: Option<(String, String, String, String, Option<i64>)> = sqlx::query_as(
            "SELECT i.code, w.code, COALESCE(m.inventory_account, i.inventory_account), m.qty, m.amount FROM stock_move m \
             JOIN stock_item i ON i.id = m.item_id JOIN warehouse w ON w.id = m.warehouse_id WHERE m.id = ?1",
        )
        .bind(mid)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?;
        let (item, wh, acct, qty, value) = m.unwrap_or_default();
        allocations.push(PurchaseCostAllocRow {
            target_voucher_id: VoucherId::from_uuid(uuid_of(&tv)?).to_string(),
            target_voucher_no: tno,
            target_move_id: mid,
            item,
            warehouse: wh,
            account: acct,
            qty,
            value: value.unwrap_or(0),
            amount: amt,
            adjust_move_id: if active { adj } else { None },
        });
    }
    Ok(PurchaseCostView {
        voucher_id: vid.to_string(),
        voucher_no: vno,
        date,
        partner: pcode,
        partner_name: pname,
        description: desc,
        amount,
        vat_amount: vat,
        allocated: total,
        allocate,
        invoice_no,
        settlement,
        allocations,
        active,
        currency,
        original,
        origin_no: origin_no.unwrap_or_default(),
        warnings: crate::vat_expired::warnings(c, vid).await?,
    })
}

pub(super) async fn cancel_in_tx(
    c: &mut SqliteConnection,
    actor: &Actor,
    id: VoucherId,
    input: &StockCancelInput,
    with_origin: bool,
) -> Result<(), AppError> {
    let v = view_of(c, id).await?;
    if !v.active {
        return Err(conflict(
            "already_reversed",
            "Chứng từ đã được hủy hoặc bỏ ghi.",
        ));
    }
    if !v.origin_no.is_empty() && !with_origin {
        return Err(conflict(
            "linked_to_purchase",
            format!(
                "Chứng từ {} ghi phí trước thông quan của chứng từ mua {}: sửa hoặc bỏ khoản phí ở chứng từ {}.",
                v.voucher_no, v.origin_no, v.origin_no
            ),
        ));
    }
    let moves: Vec<i64> =
        sqlx::query_scalar("SELECT id FROM stock_move WHERE voucher_id = ?1 ORDER BY id")
            .bind(vid_bytes(id))
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
    for m in &moves {
        let mv = find_move(c, *m).await?;
        crate::stock::ensure_receipt_removable(c, &mv).await?;
    }
    reverse_voucher(c, actor, id, s2d(&v.date)?, input, !moves.is_empty()).await?;
    audit::append(
        c,
        &actor.username,
        "purchase_cost_cancelled",
        &v.voucher_no,
        &input.reason,
    )
    .await?;
    Ok(())
}

impl Db {
    pub(crate) async fn preview_purchase_cost(
        &self,
        _actor: &Actor,
        input: &PurchaseCostInput,
    ) -> Result<PurchaseCostView, AppError> {
        let mut r = self.read().await?;
        let p = plan(&mut r, input, None).await?;
        let none = vec![None; p.targets.len()];
        let allocations = alloc_rows(&mut r, &p, &none).await?;
        Ok(PurchaseCostView {
            voucher_id: String::new(),
            voucher_no: String::new(),
            date: d2s(input.date),
            partner: input.partner.trim().to_owned(),
            partner_name: p.partner.name.clone(),
            description: input.description.trim().to_owned(),
            amount: p.amount,
            vat_amount: p.vat,
            allocated: p.allocated,
            allocate: p.allocate.clone(),
            invoice_no: p.invoice_no.clone(),
            settlement: if input.settlement.trim().is_empty() {
                "credit".into()
            } else {
                input.settlement.trim().to_owned()
            },
            allocations,
            active: false,
            currency: p.fx.as_ref().map(|f| f.code.clone()).unwrap_or_default(),
            original: p.fx.as_ref().and(input.original),
            origin_no: String::new(),
            warnings: p
                .expired
                .iter()
                .map(|m| vab_domain::tax::TaxWarning {
                    code: vab_domain::tax::VAT_RATE_EXPIRED,
                    message: m.clone(),
                })
                .collect(),
        })
    }

    pub(crate) async fn post_purchase_cost(
        &self,
        actor: &Actor,
        input: &PurchaseCostInput,
        request_id: Option<&str>,
    ) -> Result<PurchaseCostView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            post_in_tx(c, actor, input, request_id, None).await
        })
    }

    pub(crate) async fn list_purchase_costs(
        &self,
        _actor: &Actor,
        from: Date,
        to: Date,
    ) -> Result<Vec<PurchaseCostView>, AppError> {
        let mut r = self.read().await?;
        let ids: Vec<Vec<u8>> = sqlx::query_scalar(
            "SELECT voucher_id FROM purchase_cost WHERE doc_date BETWEEN ?1 AND ?2 \
             AND NOT EXISTS (SELECT 1 FROM voucher v WHERE v.id = purchase_cost.voucher_id AND v.status = 'cancelled') ORDER BY doc_date DESC, voucher_id DESC LIMIT 1000",
        )
        .bind(d2s(from))
        .bind(d2s(to))
        .fetch_all(&mut *r)
        .await
        .map_err(db)?;
        let mut out = Vec::new();
        for b in ids {
            out.push(view_of(&mut r, VoucherId::from_uuid(uuid_of(&b)?)).await?);
        }
        Ok(out)
    }

    pub(crate) async fn get_purchase_cost(
        &self,
        _actor: &Actor,
        id: VoucherId,
    ) -> Result<PurchaseCostView, AppError> {
        let mut r = self.read().await?;
        view_of(&mut r, id).await
    }

    pub(crate) async fn cancel_purchase_cost(
        &self,
        actor: &Actor,
        id: VoucherId,
        input: &StockCancelInput,
    ) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            cancel_in_tx(c, actor, id, input, false).await
        })
    }
}
