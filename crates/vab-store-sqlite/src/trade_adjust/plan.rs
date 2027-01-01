use super::foreign::Foreign;
use super::goods::StockReturn;
use super::*;

pub(super) struct Plan {
    pub(super) settle: String,
    pub(super) lines: Vec<VoucherLineInput>,
    pub(super) net: i64,
    pub(super) vat: i64,
    pub(super) by_rate: BTreeMap<String, (i64, i64)>,
    pub(super) vat_manual: bool,
    pub(super) original: Option<i64>,
    pub(super) expired: Vec<String>,
    pub(super) stock: Vec<StockReturn>,
    pub(super) discounts: Vec<(crate::stock::MoveRow, i64)>,
}

async fn average_cost(
    c: &mut SqliteConnection,
    item_id: &[u8],
    warehouse: &[u8],
    qty: Decimal,
) -> Result<Option<i64>, AppError> {
    for whole in [false, true] {
        let rows: Vec<(String, i64)> = sqlx::query_as(
            "SELECT qty, amount FROM stock_move WHERE item_id = ?1 AND (?3 OR warehouse_id = ?2) \
             AND kind IN ('opening', 'receipt', 'transfer_in') AND amount IS NOT NULL",
        )
        .bind(item_id)
        .bind(warehouse)
        .bind(whole)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        let mut q = Decimal::ZERO;
        let mut a = Decimal::ZERO;
        for (qs, am) in rows {
            q += Decimal::from_str(&qs).map_err(AppError::internal)?;
            a += Decimal::from(am);
        }
        if q > Decimal::ZERO {
            let v = (a / q * qty).round();
            return Ok(Some(i64::try_from(v).map_err(AppError::internal)?));
        }
    }
    Ok(None)
}

pub(super) async fn plan(
    c: &mut SqliteConnection,
    kind: AdjustKind,
    input: &AdjustInput,
    partner: &Partner,
    fx: Option<&Foreign>,
) -> Result<Plan, AppError> {
    if input.lines.is_empty() {
        return Err(bad("Chứng từ phải có ít nhất một dòng."));
    }
    let base = kind.base();
    let settle_owned = settle_pick(
        c,
        base,
        input.settlement.trim(),
        input.settlement_account.as_deref(),
        Some(fx.is_some() && !input.cash_functional),
    )
    .await?;
    let settle = settle_owned.as_str();
    let on_account = settle.starts_with(base.partner_account());
    if !on_account && !settle.starts_with("11") {
        let side = if base == Kind::Sale {
            soft::Side::Credit
        } else {
            soft::Side::Debit
        };
        let msg = format!(
            "Trả lại, giảm giá thường ghi vào tài khoản tiền hoặc {}, đang chọn {settle}.",
            base.partner_account()
        );
        soft::class(c, 0, "settle", side, settle, msg).await?;
    }
    let default_acc: Option<String> = match kind.default_account() {
        Some(a) if crate::package::has_account(c, a).await? => {
            if input
                .lines
                .iter()
                .all(|l| l.account.as_deref().is_some_and(|s| !s.trim().is_empty()))
            {
                None
            } else {
                let (key, own) = if kind == AdjustKind::SaleReturn {
                    ("sale_return", "5213")
                } else {
                    ("sale_discount", "5212")
                };
                let what = "tài khoản giảm trừ doanh thu";
                let own = if crate::package::has_account(c, own).await? {
                    own
                } else {
                    a
                };
                match crate::leafpick::default_of(c, key)
                    .await?
                    .filter(|x| x.starts_with(a))
                {
                    Some(x) => Some(x),
                    None => Some(crate::leafpick::pick(c, own, None, None, what).await?),
                }
            }
        }
        Some(_) => Some(crate::leafpick::revenue(c, Some("")).await?),
        None => None,
    };
    let rules = crate::load::tax_rules(c).await?;
    let inv_date = input
        .original_invoice
        .as_ref()
        .map(|i| i.date)
        .unwrap_or(input.date);

    let mut out = Vec::new();
    let mut net = 0i64;
    let mut by_rate: BTreeMap<String, (i64, i64)> = BTreeMap::new();
    let mut stock: Vec<StockReturn> = Vec::new();
    let mut discounts: Vec<(crate::stock::MoveRow, i64)> = Vec::new();
    let mut used: BTreeMap<(Vec<u8>, Vec<u8>, String), Decimal> = BTreeMap::new();
    let mut gaps: BTreeMap<String, (i64, i64, i64)> = BTreeMap::new();
    let mut expired: Vec<String> = Vec::new();
    let mut original_total = 0i64;
    for (i, l) in input.lines.iter().enumerate() {
        let n = i + 1;
        if l.amount <= 0 {
            return Err(bad(format!("Dòng {n}: số tiền phải lớn hơn 0.")));
        }
        net = net
            .checked_add(l.amount)
            .ok_or_else(|| bad("Tổng tiền quá lớn."))?;
        if !l.lots.is_empty() && (kind != AdjustKind::PurchaseReturn || l.item.is_none()) {
            return Err(bad(format!(
                "Dòng {n}: chỉ dòng hàng mua trả lại theo mặt hàng mới chọn lô."
            )));
        }
        let item_code = l.item.as_deref().map(str::trim).filter(|s| !s.is_empty());
        let mut stock_line: Option<(crate::stock::Item, Vec<u8>, String, Decimal)> = None;
        if kind == AdjustKind::PurchaseDiscount {
            let disc_account = l
                .account
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty());
            match item_code {
                None => {
                    if let Some(a) = disc_account.filter(|a| {
                        ["151", "152", "153", "155", "156", "157", "158"]
                            .iter()
                            .any(|p| a.starts_with(p))
                    }) {
                        return Err(bad(format!(
                            "Dòng {n}: giảm giá hàng mua ghi giảm TK kho {a}: chọn mặt hàng và kho để ghi giảm cả sổ kho."
                        )));
                    }
                }
                Some(code) => {
                    let wh_code = l
                        .warehouse
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .ok_or_else(|| {
                            bad(format!("Dòng {n}: phải chọn kho cho mặt hàng {code}."))
                        })?;
                    let it = item_by_code(c, code).await?;
                    let (wh, whc) = warehouse_by_code(c, wh_code).await?;
                    let pool = match disc_account {
                        Some(a) => {
                            crate::stock::check_inventory_account(c, a).await?;
                            a.to_owned()
                        }
                        None => it.inventory_account.clone(),
                    };
                    let number = input
                        .original_invoice
                        .as_ref()
                        .map(|i| i.number.trim().to_owned())
                        .filter(|s| !s.is_empty());
                    let target: Option<i64> = sqlx::query_scalar(
                        "SELECT m.id FROM stock_move m WHERE m.item_id = ?1 AND m.warehouse_id = ?2 AND m.inventory_account = ?3 \
                         AND m.kind IN ('receipt','opening') AND m.adjust_of IS NULL AND m.move_date <= ?4 \
                         ORDER BY (CASE WHEN ?6 IS NOT NULL AND m.voucher_id IN (SELECT t.voucher_id FROM trade_doc t \
                           JOIN accounting_object o ON o.id = t.partner_id WHERE t.kind = 'purchase' AND o.code = ?5 \
                           AND (t.invoice_no LIKE '% ' || ?6 OR t.invoice_no LIKE '% ' || ?7)) THEN 0 ELSE 1 END), \
                         m.move_date DESC, m.id DESC LIMIT 1",
                    )
                    .bind(&it.id)
                    .bind(&wh)
                    .bind(&pool)
                    .bind(d2s(input.date))
                    .bind(input.partner.trim())
                    .bind(number.clone())
                    .bind(number.as_deref().filter(|s| s.chars().all(|ch| ch.is_ascii_digit())).map(|s| format!("{s:0>7}")))
                    .fetch_optional(&mut *c)
                    .await
                    .map_err(db)?;
                    let target = target.ok_or_else(|| {
                        AppError::conflict(
                            "stock_empty",
                            format!(
                                "Dòng {n}: mặt hàng {} chưa có phiếu nhập nào ở kho {whc} (TK {pool}) đến ngày {}: không ghi giảm giá trị được.",
                                it.code,
                                d2s(input.date)
                            ),
                        )
                    })?;
                    let mv = find_move(c, target).await?;
                    crate::purchase::check_adjust(c, &mv, input.date, -l.amount).await?;
                    discounts.push((mv, l.amount));
                }
            }
        }
        if let Some(code) = item_code.filter(|_| kind != AdjustKind::PurchaseDiscount) {
            if kind != AdjustKind::SaleReturn && kind != AdjustKind::PurchaseReturn {
                return Err(bad(format!(
                    "Dòng {n}: chỉ chứng từ hàng bán bị trả lại, hàng mua trả lại hoặc giảm giá hàng mua mới ghi theo mặt hàng."
                )));
            }
            let wh_code = l
                .warehouse
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| bad(format!("Dòng {n}: phải chọn kho cho mặt hàng {code}.")))?;
            let qty = parse_qty(l.qty.as_deref().ok_or_else(|| {
                bad(format!("Dòng {n}: phải nhập số lượng cho mặt hàng {code}."))
            })?)?;
            let it = item_by_code(c, code).await?;
            let (wh, whc) = warehouse_by_code(c, wh_code).await?;
            stock_line = Some((it, wh, whc, qty));
        }
        let mut pool_account: Option<String> = None;
        if kind == AdjustKind::PurchaseReturn
            && let Some((it, wh, whc, qty)) = &stock_line
        {
            let req = l
                .account
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let (pool, have) =
                crate::stock::resolve_pool(c, &it.id, &it.code, &it.inventory_account, wh, req)
                    .await?;
            let taken = used
                .entry((it.id.clone(), wh.clone(), pool.clone()))
                .or_default();
            let have = have - *taken;
            *taken += *qty;
            if it.method == "specific" && l.lots.is_empty() {
                return Err(AppError::conflict(
                    "specific_lot_required",
                    format!(
                        "Dòng {n}: {} tính giá đích danh, chọn lô nhập cần trả lại.",
                        it.code
                    ),
                ));
            }
            if *qty > have {
                return Err(AppError::conflict(
                    "insufficient_stock",
                    format!(
                        "Dòng {n}: kho {whc} chỉ còn {} {} ở TK {pool}, không đủ để trả lại {qty}.",
                        have.normalize(),
                        it.code
                    ),
                ));
            }
            pool_account = Some(pool);
        }
        let disc_pool = discounts
            .last()
            .filter(|_| kind == AdjustKind::PurchaseDiscount && item_code.is_some())
            .map(|(m, _)| m.inventory_account.clone());
        let account = match pool_account
            .as_deref()
            .or(disc_pool.as_deref())
            .or(l
                .account
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty()))
            .or(default_acc.as_deref())
        {
            Some(a) => a.to_owned(),
            None => {
                let side = if base == Kind::Sale {
                    soft::Side::Debit
                } else {
                    soft::Side::Credit
                };
                soft::missing(
                    c,
                    n,
                    "account",
                    side,
                    Some(settle),
                    "tài khoản đã ghi khi mua",
                )
                .await?
            }
        };
        let vat_code = l
            .vat_code
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let mut vat_original = 0i64;
        let mut vat_gap = 0i64;
        let vat = match vat_code {
            Some(code) => {
                let dated = rules.rate_or_expired(code, inv_date).ok_or_else(|| {
                    bad(format!(
                        "Dòng {n}: mã thuế suất {code} không có trong danh mục. Chọn lại thuế suất."
                    ))
                })?;
                if dated.expired {
                    let msg = expired_warning(&dated, input, inv_date);
                    if !expired.contains(&msg) {
                        expired.push(msg);
                    }
                }
                let computed = vab_domain::tax::compute_vat(l.amount, dated.rate.percent)?;
                let v = l.vat_amount.unwrap_or(computed);
                if v < 0 {
                    return Err(bad(format!("Dòng {n}: tiền thuế GTGT không được âm.")));
                }
                vat_gap = v - computed;
                let g = gaps.entry(code.to_owned()).or_insert((0, 0, 0));
                g.0 += v;
                g.1 += computed;
                g.2 += 1;
                if let (Some(_), Some(o)) = (fx, l.original) {
                    vat_original = vab_domain::tax::compute_vat(o, dated.rate.percent)?;
                }
                let e = by_rate.entry(code.to_owned()).or_insert((0, 0));
                e.0 += l.amount;
                e.1 += v;
                v
            }
            None => {
                if l.vat_amount.is_some_and(|v| v != 0) {
                    return Err(bad(format!(
                        "Dòng {n}: nhập tiền thuế GTGT thì chọn thuế suất."
                    )));
                }
                0
            }
        };
        let original = fx.and(l.original);
        original_total += original.unwrap_or(0) + if vat > 0 { vat_original } else { 0 };
        let memo = if l.description.trim().is_empty() {
            format!("{} {}", kind.verb(), partner.name)
        } else {
            l.description.trim().to_owned()
        };
        let vat_acct = if vat == 0 {
            String::new()
        } else if base == Kind::Sale {
            crate::leafpick::pick(c, "33311", None, None, "tài khoản thuế GTGT đầu ra").await?
        } else {
            crate::leafpick::input_vat_account(c, n, l.vat_account.as_deref(), &account).await?
        };
        let (dr_goods, cr_goods, dr_vat, cr_vat): (
            Option<String>,
            Option<String>,
            Option<String>,
            Option<String>,
        ) = match base {
            Kind::Sale => (
                Some(account.clone()),
                Some(settle.into()),
                Some(vat_acct),
                Some(settle.into()),
            ),
            Kind::Purchase => (
                Some(settle.into()),
                Some(account.clone()),
                Some(settle.into()),
                Some(vat_acct),
            ),
        };
        let obj = on_account.then_some(partner.id);
        let (debit_object, credit_object) = match base {
            Kind::Sale => (None, obj),
            Kind::Purchase => (obj, None),
        };
        out.push(VoucherLineInput {
            debit_code: dr_goods,
            credit_code: cr_goods,
            amount: Some(l.amount),
            original,
            debit_object,
            credit_object,
            memo: memo.clone(),
            ..Default::default()
        });
        if vat > 0 {
            out.push(VoucherLineInput {
                debit_code: dr_vat,
                credit_code: cr_vat,
                amount: Some(vat),
                original: fx.map(|_| vat_original.max(1)),
                debit_object,
                credit_object,
                memo: vat_memo(&memo, vat_gap, input.vat_reason.as_deref()),
                ..Default::default()
            });
        }
        if kind == AdjustKind::PurchaseReturn
            && let (Some((it, wh, whc, qty)), Some(pool)) =
                (stock_line.take(), pool_account.clone())
        {
            stock.push(StockReturn {
                issue: true,
                item: it,
                warehouse: wh,
                warehouse_code: whc,
                qty,
                amount: l.amount,
                account: pool,
                lot: crate::stock::clean_lot(n, &l.lot_no, l.expiry.as_deref())?,
                lots: l.lots.clone(),
                line: n,
            });
        } else if let Some((it, wh, whc, qty)) = stock_line {
            {
                let cost = match l.cost {
                    Some(v) if v < 0 => {
                        return Err(bad(format!("Dòng {n}: giá vốn nhập lại không được âm.")));
                    }
                    Some(v) => v,
                    None => average_cost(c, &it.id, &wh, qty).await?.ok_or_else(|| {
                        bad(format!(
                            "Dòng {n}: mặt hàng {} chưa có lần nhập nào có giá; hãy nhập giá vốn của hàng trả lại.",
                            it.code
                        ))
                    })?,
                };
                let given = |x: &Option<String>| {
                    x.as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned)
                };
                let cogs: String = match given(&l.cogs_account) {
                    Some(a) => {
                        crate::cashcount::leaf_account(c, &a, &format!("giá vốn ở dòng {n},"))
                            .await?;
                        a
                    }
                    None => sqlx::query_scalar("SELECT cogs_account FROM stock_item WHERE id = ?1")
                        .bind(&it.id)
                        .fetch_one(&mut *c)
                        .await
                        .map_err(db)?,
                };
                let inv: String = match given(&l.stock_account) {
                    Some(a) if a != it.inventory_account => {
                        if it.method == "specific" {
                            return Err(bad(format!(
                                "Dòng {n}: mặt hàng {} tính giá đích danh chỉ nhập vào TK {}.",
                                it.code, it.inventory_account
                            )));
                        }
                        crate::stock::check_inventory_account(c, &a).await?;
                        a
                    }
                    _ => it.inventory_account.clone(),
                };
                if cost > 0 {
                    out.push(VoucherLineInput {
                        debit_code: Some(inv.clone()),
                        credit_code: Some(cogs),
                        amount: Some(cost),
                        dong_only: fx.is_some(),
                        memo: format!("Nhập lại kho {whc} hàng bán bị trả lại - {} {qty}", it.code),
                        ..Default::default()
                    });
                }
                stock.push(StockReturn {
                    issue: false,
                    item: it,
                    warehouse: wh,
                    warehouse_code: whc,
                    qty,
                    amount: cost,
                    account: inv,
                    lot: crate::stock::clean_lot(n, &l.lot_no, l.expiry.as_deref())?,
                    lots: Vec::new(),
                    line: n,
                });
            }
        }
    }
    let mut vat_manual = false;
    let has_reason = input
        .vat_reason
        .as_deref()
        .is_some_and(|r| !r.trim().is_empty());
    for (code, (amount, calc, count)) in &gaps {
        let gap = amount - calc;
        vat_manual |= gap != 0;
        let tolerance = 10i64.max(*count);
        if gap.abs() > tolerance && !has_reason {
            return Err(bad(format!(
                "Thuế GTGT thuế suất {code}: nhập {amount}, tính theo thuế suất {calc}, lệch {gap:+} đồng, vượt mức làm tròn {tolerance} đồng. Nhập lý do sửa thuế."
            )));
        }
        if *amount == 0 && *calc != 0 {
            return Err(bad(format!(
                "Thuế suất {code} có tiền thuế bằng 0: nhập tiền thuế hoặc dùng thuế suất KCT, KKKNT, 0."
            )));
        }
    }
    let vat_total = by_rate.values().map(|(_, v)| v).sum();
    Ok(Plan {
        settle: settle_owned,
        lines: out,
        net,
        vat: vat_total,
        by_rate,
        vat_manual,
        original: fx.map(|_| original_total),
        expired,
        stock,
        discounts,
    })
}

fn expired_warning(
    rate: &vab_domain::tax::DatedRate<'_>,
    input: &AdjustInput,
    inv_date: Date,
) -> String {
    let dmy = |d: Date| format!("{:02}/{:02}/{:04}", d.day(), u8::from(d.month()), d.year());
    let about = if input.original_invoice.is_some() {
        format!("Hóa đơn gốc ghi ngày {}.", dmy(inv_date))
    } else {
        format!("Phiếu ngày {} chưa ghi hóa đơn gốc.", dmy(input.date))
    };
    format!(
        "{} {about} Người lập kiểm tra căn cứ pháp lý trước khi áp dụng.",
        rate.validity()
    )
}

fn vat_memo(memo: &str, gap: i64, reason: Option<&str>) -> String {
    if gap == 0 {
        return format!("Thuế GTGT - {memo}");
    }
    match reason.map(str::trim).filter(|r| !r.is_empty()) {
        Some(r) => format!(
            "Thuế GTGT (theo hóa đơn, lệch {gap:+}: {}) - {memo}",
            r.chars().take(120).collect::<String>()
        ),
        None => format!("Thuế GTGT (theo hóa đơn, lệch {gap:+}) - {memo}"),
    }
}
