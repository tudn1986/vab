use super::small::{at_line, import_vat_account, import_vat_into, is_foreign, or_default, scale};
use super::*;
use crate::pairs::soft;

mod costs;
mod fx;
mod split;
use costs::costs_into;

pub(super) struct Plan {
    pub(super) settle: String,
    pub(super) lines: Vec<VoucherLineInput>,
    pub(super) net: i64,
    pub(super) vat: i64,
    pub(super) import_bases: Vec<(usize, i64)>,
    pub(super) goods: Vec<(usize, usize)>,
    pub(super) expired: Vec<String>,
}

pub(super) struct StockLine {
    pub(super) item: String,
    pub(super) warehouse: String,
    pub(super) qty: rust_decimal::Decimal,
    pub(super) amount: i64,
    pub(super) value: i64,
    pub(super) account: Option<String>,
    pub(super) cogs: Option<String>,
    pub(super) lot: crate::stock::Lot,
    pub(super) line: usize,
}

pub(crate) fn stock_line_numbers(input: &TradeInput) -> Vec<usize> {
    input
        .lines
        .iter()
        .enumerate()
        .filter(|(_, l)| {
            l.item.as_deref().is_some_and(|s| !s.trim().is_empty())
                && l.mode.as_deref().map(str::trim) != Some("direct")
        })
        .map(|(i, _)| i + 1)
        .collect()
}

#[allow(clippy::too_many_lines)]
pub(super) async fn plan(
    c: &mut SqliteConnection,
    kind: Kind,
    input: &TradeInput,
    partner: &Partner,
) -> Result<(Plan, Vec<StockLine>), AppError> {
    if input.lines.is_empty() {
        return Err(bad("Chứng từ phải có ít nhất một dòng."));
    }
    super::amis::check_amis(kind, input)?;
    let fc = is_foreign(input);
    let settle_owned = settle_pick(
        c,
        kind,
        input.settlement.trim(),
        input.settlement_account.as_deref(),
        Some(fc),
    )
    .await?;
    let settle: &str = settle_owned.as_str();
    let on_account = settle.starts_with(kind.partner_account());
    let other_object = if on_account || settle.starts_with("11") {
        if input
            .settlement_object
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty())
        {
            return Err(bad(
                "Đối tượng riêng chỉ chọn khi ghi vào tài khoản công nợ khác 131, 331.",
            ));
        }
        None
    } else {
        crate::stock::object_by_code(c, input.settlement_object.as_deref()).await?
    };
    let rules = tax_rules(c).await?;
    let invoice = input.invoice.as_ref();
    if let Some(inv) = invoice {
        for (v, what) in [
            (&inv.form_no, "ký hiệu mẫu số"),
            (&inv.series, "ký hiệu hóa đơn"),
            (&inv.number, "số hóa đơn"),
        ] {
            if v.trim().is_empty() {
                return Err(bad(format!("Thiếu {what} của hóa đơn.")));
            }
        }
    }
    let info = invoice.map(|inv| InvoiceInfo {
        direction: kind.direction(),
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
    });
    let obj = if on_account {
        Some(partner.id)
    } else {
        other_object
    };

    if kind == Kind::Sale && !input.costs.is_empty() {
        return Err(bad("Chi phí mua hàng phân bổ chỉ có ở chứng từ mua."));
    }
    let customs = match input.customs.as_ref() {
        None => None,
        Some(t) => {
            if kind != Kind::Purchase {
                return Err(bad("Tờ khai hải quan chỉ có ở chứng từ mua."));
            }
            if t.number.trim().is_empty() {
                return Err(bad("Thiếu số tờ khai hải quan."));
            }
            Some(InvoiceInfo {
                direction: TaxDirection::Input,
                kind: "nhap_khau".into(),
                form_no: or_default(&t.form_no, "TKHQ"),
                series: or_default(&t.series, "HQ"),
                number: t.number.trim().to_owned(),
                date: t.date,
                authority_code: None,
                party_tax_code: partner.tax_code.clone(),
                party_name: partner.name.clone(),
                party_address: partner.address.clone(),
            })
        }
    };

    let mut out: Vec<VoucherLineInput> = Vec::new();
    let mut stock = Vec::new();
    let mut goods: Vec<(usize, usize)> = Vec::new();
    let mut vat_groups: BTreeMap<String, (String, String, i64, i64, i64, i64)> = BTreeMap::new();
    let mut imp_groups: BTreeMap<String, (String, String, i64, i64, i64, i64)> = BTreeMap::new();
    let mut import_bases: Vec<(usize, i64)> = Vec::new();
    let mut shares: BTreeMap<String, split::Shares> = BTreeMap::new();
    let mut expired: Vec<String> = Vec::new();
    let fx = fx::check_of(c, input).await?;
    let (mut sum_orig, mut sum_vnd) = (0i128, 0i128);
    let mut net = 0i64;
    if kind == Kind::Sale && !input.pre_costs.is_empty() {
        return Err(bad("Phí trước thông quan chỉ có ở chứng từ mua."));
    }
    let pre = crate::purchase::line_shares(c, input).await?;
    for (i, l) in input.lines.iter().enumerate() {
        let n = i + 1;
        let mut cost_extra = 0i64;
        let mut outside: Vec<(String, bool, i64)> = Vec::new();
        let mode = l.mode.as_deref().map(str::trim).filter(|s| !s.is_empty());
        if let Some(m) = mode {
            if m != "stock" && m != "direct" && m != "transit" {
                return Err(bad(format!(
                    "Dòng {n}: cách ghi {m} không hợp lệ (stock, direct hoặc transit)."
                )));
            }
            if kind != Kind::Purchase {
                return Err(bad(format!(
                    "Dòng {n}: cách ghi chỉ dùng cho chứng từ mua."
                )));
            }
        }
        let direct = mode == Some("direct");
        let transit = mode == Some("transit");
        if l.amount <= 0 {
            return Err(bad(format!("Dòng {n}: số tiền phải lớn hơn 0.")));
        }
        let disc = l.discount.unwrap_or(0);
        if disc < 0 || disc >= l.amount {
            return Err(bad(format!(
                "Dòng {n}: chiết khấu phải từ 0 và nhỏ hơn số tiền của dòng."
            )));
        }
        let base = l.amount - disc;
        match (fc, l.original) {
            (true, Some(o)) if o > 0 => {}
            (true, _) => {
                return Err(bad(format!(
                    "Dòng {n}: chứng từ ngoại tệ cần nguyên tệ của dòng, lớn hơn 0."
                )));
            }
            (false, Some(_)) => {
                return Err(bad(format!(
                    "Dòng {n}: chỉ nhập nguyên tệ khi chứng từ có loại tiền."
                )));
            }
            (false, None) => {}
        }
        let fx_note = match (&fx, l.original) {
            (Some(f), Some(o)) => f.line(n, l.amount, o, &input.rate_reason)?,
            _ => None,
        };
        let o_of = |v: i64| l.original.map(|o| scale(v, o, l.amount));
        if let Some(o) = o_of(base) {
            sum_orig += i128::from(o);
            sum_vnd += i128::from(base);
        }
        let cbpg_acct: String = if l.antidumping_duty.unwrap_or(0) == 0 {
            String::new()
        } else {
            match l
                .antidumping_account
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                None => {
                    let a = crate::leafpick::pick(
                        c,
                        "3339",
                        None,
                        None,
                        "tài khoản thuế chống bán phá giá",
                    )
                    .await?;
                    soft::locate(n, "duty");
                    a
                }
                Some(a) => {
                    if !a.starts_with("333") {
                        soft::class(
                            c,
                            n,
                            "duty",
                            soft::Side::Credit,
                            a,
                            format!("TK thuế chống bán phá giá thường thuộc TK 333 (thuế và các khoản phải nộp Nhà nước), đang chọn {a}."),
                        )
                        .await?;
                    }
                    crate::cashcount::leaf_account(c, a, "TK thuế chống bán phá giá").await?;
                    a.to_owned()
                }
            }
        };
        let duties = [
            (l.import_duty, "3333", "Thuế nhập khẩu"),
            (l.excise_duty, "3332", "Thuế tiêu thụ đặc biệt"),
            (l.env_duty, "33381", "Thuế bảo vệ môi trường"),
            (
                l.antidumping_duty,
                cbpg_acct.as_str(),
                "Thuế chống bán phá giá",
            ),
        ];
        let mut duty_total = 0i64;
        for (d, _, what) in duties {
            let x = d.unwrap_or(0);
            if x < 0 {
                return Err(bad(format!("Dòng {n}: {what} không được âm.")));
            }
            if x > 0 && kind != Kind::Purchase {
                return Err(bad(format!("Dòng {n}: {what} chỉ có ở chứng từ mua.")));
            }
            duty_total = duty_total
                .checked_add(x)
                .ok_or_else(|| bad("Tổng tiền quá lớn."))?;
        }
        net = net
            .checked_add(base)
            .ok_or_else(|| bad("Tổng tiền quá lớn."))?;
        let item = match l.item.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(code) => Some(item_by_code(c, code).await?),
            None => None,
        };
        if transit && item.is_none() {
            return Err(bad(format!(
                "Dòng {n}: hàng đi đường phải có mã hàng, kho và số lượng."
            )));
        }
        let account: String = match (&item, kind) {
            (Some(it), Kind::Purchase) if transit => {
                if it.method == "specific" {
                    return Err(AppError::conflict(
                        "transit_unsupported",
                        format!(
                            "Dòng {n}: mặt hàng {} tính giá đích danh, chưa hỗ trợ ghi hàng đi đường (TK 151). Ghi nhập kho khi hàng về.",
                            it.code
                        ),
                    ));
                }
                match l
                    .account
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    Some(a) => {
                        if !a.starts_with("151") {
                            return Err(bad(format!(
                                "Dòng {n}: hàng đi đường ghi vào TK 151 (hoặc TK chi tiết của 151), không phải {a}."
                            )));
                        }
                        check_inventory_account(c, a).await?;
                        a.to_owned()
                    }
                    None => {
                        let a =
                            crate::leafpick::pick(c, "151", None, None, "tài khoản hàng đi đường")
                                .await?;
                        soft::locate(n, "stock");
                        a
                    }
                }
            }
            (Some(it), Kind::Purchase) if !direct => {
                match [&l.stock_account, &l.account]
                    .into_iter()
                    .filter_map(|a| a.as_deref().map(str::trim))
                    .find(|s| !s.is_empty())
                {
                    Some(a) if a != it.inventory_account => {
                        if it.method == "specific" {
                            return Err(bad(format!(
                                "Dòng {n}: mặt hàng {} tính giá đích danh chỉ nhập vào TK {}.",
                                it.code, it.inventory_account
                            )));
                        }
                        check_inventory_account(c, a).await?;
                        a.to_owned()
                    }
                    _ => it.inventory_account.clone(),
                }
            }
            (_, Kind::Sale) => match l
                .account
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                Some(a) => a.to_owned(),
                None => {
                    let a = crate::leafpick::revenue(c, item.as_ref().map(|i| i.code.as_str()))
                        .await
                        .map_err(|e| at_line(n, e))?;
                    soft::locate(n, "credit");
                    a
                }
            },
            (_, Kind::Purchase) => match l
                .account
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                Some(a) => a.to_owned(),
                None => {
                    soft::missing(c, n, "debit", soft::Side::Debit, Some(settle), "TK chi phí")
                        .await?
                }
            },
        };
        if (kind == Kind::Sale || direct || item.is_none())
            && ["11", "131", "133", "331", "3331", "911"]
                .iter()
                .any(|p| account.starts_with(p))
        {
            let (field, side, what) = if kind == Kind::Sale {
                ("credit", soft::Side::Credit, "TK doanh thu")
            } else {
                ("debit", soft::Side::Debit, "TK chi phí")
            };
            let msg =
                format!("{what} ít khi là TK tiền, công nợ, thuế hay 911, đang chọn {account}.");
            soft::class(c, n, field, side, &account, msg).await?;
        }
        if let Some(it) = item.as_ref().filter(|_| !direct) {
            let (Some(wh), Some(q)) = (
                l.warehouse
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty()),
                l.qty.as_deref(),
            ) else {
                return Err(bad(format!("Dòng {n}: mặt hàng phải có kho và số lượng.")));
            };
            let lot = crate::stock::clean_lot(n, &l.lot_no, l.expiry.as_deref())?;
            crate::stock::need_lot(c, n, &it.code, &lot.no).await?;
            stock.push(StockLine {
                lot,
                line: n,
                item: it.code.clone(),
                warehouse: wh.to_owned(),
                qty: parse_qty(q)?,
                amount: base + duty_total,
                value: base,
                account: if kind == Kind::Purchase {
                    Some(account.clone())
                } else {
                    l.stock_account
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned)
                },
                cogs: match l
                    .cogs_account
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    Some(a) if kind == Kind::Sale => {
                        crate::cashcount::leaf_account(c, a, &format!("giá vốn ở dòng {n},"))
                            .await?;
                        if a.starts_with("11")
                            || a.starts_with("133")
                            || a.starts_with("333")
                            || a.starts_with("511")
                        {
                            soft::class(
                                c,
                                n,
                                "cogs",
                                soft::Side::Debit,
                                a,
                                format!("TK {a} ít dùng làm tài khoản giá vốn, thường là 632."),
                            )
                            .await?;
                        }
                        Some(a.to_owned())
                    }
                    Some(_) => {
                        return Err(bad(format!("Dòng {n}: TK giá vốn chỉ có ở chứng từ bán.")));
                    }
                    None => None,
                },
            });
        }
        let vat_code = l
            .vat_code
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let (tax, vat_for_line) = match (&info, vat_code) {
            (Some(inf), Some(code)) => {
                let (rate, warning) = crate::vat_expired::rate(
                    &rules,
                    code,
                    inf.date,
                    &format!("Dòng {n}"),
                    &inf.number,
                )?;
                let calc = vab_domain::tax::compute_vat(base, rate.percent)?;
                let v = match l.vat_amount {
                    None => calc,
                    Some(t) if t < 0 => {
                        return Err(bad(format!("Dòng {n}: tiền thuế không được âm.")));
                    }
                    Some(t) if rate.percent.is_zero() && t != 0 => {
                        return Err(bad(format!(
                            "Dòng {n}: thuế suất {code} không có tiền thuế; bỏ trống hoặc nhập 0."
                        )));
                    }
                    Some(t) => t,
                };
                if l.non_deductible == Some(true) {
                    if kind != Kind::Purchase {
                        return Err(bad(format!(
                            "Dòng {n}: chỉ thuế đầu vào của chứng từ mua mới có thể không được khấu trừ."
                        )));
                    }
                    cost_extra = v;
                    expired.extend(warning);
                    (None, v)
                } else if kind == Kind::Purchase
                    && let Some(a) = l
                        .vat_account
                        .as_deref()
                        .map(str::trim)
                        .filter(|a| !a.is_empty() && !crate::leafpick::deductible(a))
                {
                    outside.push((
                        crate::leafpick::input_vat_account(c, n, Some(a), &account).await?,
                        false,
                        v,
                    ));
                    net = net
                        .checked_add(v)
                        .ok_or_else(|| bad("Tổng tiền quá lớn."))?;
                    expired.extend(warning);
                    (None, v)
                } else {
                    let vat_acct = match kind {
                        Kind::Sale => {
                            let a = crate::leafpick::pick(
                                c,
                                "33311",
                                None,
                                None,
                                "tài khoản thuế GTGT đầu ra",
                            )
                            .await?;
                            soft::locate(n, "vat");
                            a
                        }
                        Kind::Purchase => {
                            crate::leafpick::input_vat_account(
                                c,
                                n,
                                l.vat_account.as_deref(),
                                &account,
                            )
                            .await?
                        }
                    };
                    let group = format!("{}-{}-{}", inf.number, code, vat_acct);
                    let g = vat_groups.entry(group.clone()).or_insert((
                        code.to_owned(),
                        vat_acct.clone(),
                        0,
                        0,
                        0,
                        0,
                    ));
                    g.2 += v;
                    g.3 += calc;
                    g.4 += 1;
                    g.5 += o_of(v).unwrap_or(0);
                    (
                        Some(LineTax {
                            role: TaxRole::Goods,
                            group,
                            vat_code: Some(code.to_owned()),
                            manual: false,
                            invoice: Some(inf.clone()),
                        }),
                        v,
                    )
                }
            }
            (Some(_), None) => {
                return Err(bad(format!(
                    "Dòng {n}: chứng từ có hóa đơn thì mỗi dòng phải có mã thuế suất GTGT."
                )));
            }
            (None, Some(_)) => {
                return Err(bad(format!(
                    "Dòng {n}: không có hóa đơn thì không ghi thuế GTGT. Bỏ mã thuế suất hoặc nhập hóa đơn."
                )));
            }
            (None, None) => {
                if l.vat_amount.is_some() || l.non_deductible == Some(true) {
                    return Err(bad(format!(
                        "Dòng {n}: không có hóa đơn thì không ghi tiền thuế GTGT hay thuế không khấu trừ."
                    )));
                }
                (None, 0)
            }
        };
        let _ = vat_for_line;
        let imp_code = l
            .import_vat_code
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let tax = match imp_code {
            None => {
                if l.import_vat_amount.is_some() {
                    return Err(bad(format!(
                        "Dòng {n}: nhập thuế GTGT nhập khẩu thì cần mã thuế suất."
                    )));
                }
                tax
            }
            Some(code) => {
                if kind != Kind::Purchase {
                    return Err(bad(format!(
                        "Dòng {n}: thuế GTGT nhập khẩu chỉ có ở chứng từ mua."
                    )));
                }
                if tax.is_some() || cost_extra != 0 {
                    return Err(bad(format!(
                        "Dòng {n}: dòng hàng nhập khẩu không ghi thêm thuế GTGT theo hóa đơn người bán."
                    )));
                }
                let inf = customs.as_ref().ok_or_else(|| {
                    bad(format!(
                        "Dòng {n}: thuế GTGT nhập khẩu cần số và ngày tờ khai hải quan."
                    ))
                })?;
                let (rate, warning) = crate::vat_expired::rate(
                    &rules,
                    code,
                    inf.date,
                    &format!("Dòng {n} (tờ khai)"),
                    &inf.number,
                )?;
                let vat_base = base + duty_total + pre[i];
                let calc = vab_domain::tax::compute_vat(vat_base, rate.percent)?;
                let v = match l.import_vat_amount {
                    None => calc,
                    Some(t) if t < 0 => {
                        return Err(bad(format!("Dòng {n}: tiền thuế không được âm.")));
                    }
                    Some(t) => t,
                };
                let vat_acct =
                    crate::leafpick::input_vat_account(c, n, l.vat_account.as_deref(), &account)
                        .await?;
                if crate::leafpick::deductible(&vat_acct) {
                    let group = format!("NK-{}-{}-{}", inf.number, code, vat_acct);
                    let g = imp_groups.entry(group.clone()).or_insert((
                        code.to_owned(),
                        vat_acct,
                        0,
                        0,
                        0,
                        0,
                    ));
                    g.2 += v;
                    g.3 += calc;
                    g.4 += 1;
                    g.5 += o_of(v).unwrap_or(0);
                    import_bases.push((out.len(), vat_base));
                    Some(LineTax {
                        role: TaxRole::Goods,
                        group,
                        vat_code: Some(code.to_owned()),
                        manual: false,
                        invoice: Some(inf.clone()),
                    })
                } else {
                    expired.extend(warning);
                    outside.push((vat_acct, true, v));
                    tax
                }
            }
        };
        if cost_extra != 0 {
            net = net
                .checked_add(cost_extra)
                .ok_or_else(|| bad("Tổng tiền quá lớn."))?;
            if item.is_some()
                && !direct
                && let Some(s) = stock.last_mut()
            {
                s.amount += cost_extra;
            }
        }
        let dims = crate::dimensions::dims_by_codes(
            c,
            &[
                (DimKind::Department, l.dims.department.as_deref()),
                (DimKind::ExpenseItem, l.dims.expense_item.as_deref()),
                (DimKind::Project, l.dims.project.as_deref()),
                (DimKind::Contract, l.dims.contract.as_deref()),
                (DimKind::CostObject, l.dims.cost_object.as_deref()),
                (DimKind::Statistic, l.dims.statistic.as_deref()),
            ],
            n,
        )
        .await?;
        let memo = if l.description.trim().is_empty() {
            input.memo.clone()
        } else {
            l.description.trim().to_owned()
        };
        let memo = match &fx_note {
            Some(note) => format!("{memo} {note}"),
            None => memo,
        };
        if let Some(t) = tax.as_ref().filter(|t| vat_groups.contains_key(&t.group)) {
            shares.entry(t.group.clone()).or_default().add(&dims, base);
        }
        goods.push((out.len(), n));
        out.push(match kind {
            Kind::Sale => VoucherLineInput {
                debit_code: Some(settle.into()),
                credit_code: Some(account.clone()),
                amount: Some(base),
                original: o_of(base),
                debit_object: obj,
                memo: memo.clone(),
                tax,
                dims,
                ..Default::default()
            },
            Kind::Purchase => VoucherLineInput {
                debit_code: Some(account.clone()),
                credit_code: Some(settle.into()),
                amount: Some(base + cost_extra),
                original: o_of(base + cost_extra),
                credit_object: obj,
                memo: memo.clone(),
                tax,
                dims,
                ..Default::default()
            },
        });
        for (acct, import, v) in outside.into_iter().filter(|x| x.2 != 0) {
            let credit = if import {
                import_vat_account(c).await?
            } else {
                settle.to_owned()
            };
            out.push(VoucherLineInput {
                debit_code: Some(acct),
                credit_code: Some(credit),
                amount: Some(v),
                original: o_of(v),
                credit_object: if import { None } else { obj },
                memo: format!("Thuế GTGT không được khấu trừ: {memo}"),
                dims,
                ..Default::default()
            });
        }
        for (d, acct, what) in duties {
            let x = d.unwrap_or(0);
            if x == 0 {
                continue;
            }
            out.push(VoucherLineInput {
                debit_code: Some(account.clone()),
                credit_code: Some(acct.into()),
                amount: Some(x),
                original: o_of(x),
                memo: format!("{what}: {memo}"),
                dims,
                ..Default::default()
            });
        }
    }
    let mut vat_total = 0i64;
    let reason = input
        .vat_reason
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    for (group, (code, acct, amount, calc, count, vorig)) in vat_groups {
        let gap = amount - calc;
        let tolerance = 10i64.max(count);
        if gap.abs() > tolerance && reason.is_none() {
            return Err(bad(format!(
                "Thuế GTGT thuế suất {code}: nhập {amount}, tính theo thuế suất {calc}, lệch {gap:+} đồng, vượt mức làm tròn {tolerance} đồng. Nhập lý do sửa thuế."
            )));
        }
        if amount == 0 {
            if calc != 0 {
                return Err(bad(format!(
                    "Thuế suất {code} có tiền thuế bằng 0: nhập tiền thuế hoặc dùng thuế suất KCT, KKKNT, 0."
                )));
            }
            continue;
        }
        vat_total += amount;
        let memo = match (gap, reason) {
            (0, _) => format!("Thuế GTGT {code}"),
            (g, Some(r)) => format!(
                "Thuế GTGT {code} (theo hóa đơn, lệch {g:+}: {})",
                r.chars().take(120).collect::<String>()
            ),
            (g, None) => format!("Thuế GTGT {code} (theo hóa đơn, lệch {g:+})"),
        };
        let parts = shares.remove(&group).unwrap_or_default();
        for (dims, amount, vorig) in parts.split(amount, vorig) {
            let tax = Some(LineTax {
                role: TaxRole::Vat,
                group: group.clone(),
                vat_code: None,
                manual: gap != 0,
                invoice: None,
            });
            let original = fc.then_some(vorig.max(1));
            out.push(match kind {
                Kind::Sale => VoucherLineInput {
                    debit_code: Some(settle.into()),
                    credit_code: Some(acct.clone()),
                    amount: Some(amount),
                    original,
                    debit_object: obj,
                    memo: memo.clone(),
                    tax,
                    dims,
                    ..Default::default()
                },
                Kind::Purchase => VoucherLineInput {
                    debit_code: Some(acct.clone()),
                    credit_code: Some(settle.into()),
                    amount: Some(amount),
                    original,
                    credit_object: obj,
                    memo: memo.clone(),
                    tax,
                    dims,
                    ..Default::default()
                },
            });
        }
    }
    import_vat_into(
        c,
        imp_groups,
        reason,
        customs.as_ref().map_or("", |x| x.number.as_str()),
        fc,
        &mut out,
    )
    .await?;
    costs_into(
        c,
        kind,
        input,
        partner,
        settle,
        fc,
        (sum_orig, sum_vnd),
        &mut stock,
        &mut out,
        &rules,
    )
    .await?;
    Ok((
        Plan {
            settle: settle_owned.clone(),
            lines: out,
            net,
            vat: vat_total,
            import_bases,
            goods,
            expired,
        },
        stock,
    ))
}
