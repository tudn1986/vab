use super::*;

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub(super) async fn costs_into(
    c: &mut SqliteConnection,
    kind: Kind,
    input: &TradeInput,
    partner: &Partner,
    settle: &str,
    fc: bool,
    (sum_orig, sum_vnd): (i128, i128),
    stock: &mut [StockLine],
    out: &mut Vec<VoucherLineInput>,
    rules: &vab_domain::tax::TaxRules,
) -> Result<(), AppError> {
    use rust_decimal::Decimal;
    use rust_decimal::prelude::ToPrimitive;
    if input.costs.is_empty() {
        return Ok(());
    }
    if kind != Kind::Purchase {
        return Err(bad("Chi phí mua hàng phân bổ chỉ có ở chứng từ mua."));
    }
    if stock.is_empty() {
        return Err(bad(
            "Chi phí mua hàng chỉ phân bổ được khi chứng từ có dòng nhập kho.",
        ));
    }
    let o_doc = |v: i64| -> Option<i64> {
        (fc && sum_vnd > 0).then(|| {
            i64::try_from((2 * i128::from(v) * sum_orig + sum_vnd) / (2 * sum_vnd))
                .unwrap_or(i64::MAX)
                .max(1)
        })
    };
    let reason = input
        .vat_reason
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    for (k, cst) in input.costs.iter().enumerate() {
        let m = k + 1;
        if cst.amount <= 0 {
            return Err(bad(format!("Chi phí {m}: số tiền phải lớn hơn 0.")));
        }
        let cp_code = cst
            .partner
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let counter_given = cst
            .counter_account
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if fc && (cp_code.is_some() || counter_given.is_some()) {
            return Err(bad(format!(
                "Chi phí {m}: chứng từ ngoại tệ chỉ phân bổ chi phí do chính nhà cung cấp này tính cùng loại tiền. \
                 Chi phí trả bằng đồng cho bên khác: lập chứng từ mua hàng riêng."
            )));
        }
        let owned;
        let cp: &Partner = match cp_code {
            Some(code) => {
                owned = partner_by_code(c, code, "supplier").await?;
                &owned
            }
            None => partner,
        };
        let counter: String = match counter_given {
            Some(a) => {
                crate::cashcount::leaf_account(c, a, "TK Có của chi phí").await?;
                a.to_owned()
            }
            None if settle.starts_with("331") => settle.to_owned(),
            None => {
                let a = crate::leafpick::pick(
                    c,
                    "331",
                    Some("payable"),
                    None,
                    "tài khoản phải trả của chi phí mua hàng",
                )
                .await?;
                soft::locate(0, "cost");
                a
            }
        };
        let cobj = counter.starts_with("331").then_some(cp.id);
        let by_qty = match cst.allocate.as_deref().map(str::trim).unwrap_or("") {
            "" | "value" => false,
            "qty" => true,
            o => {
                return Err(bad(format!(
                    "Chi phí {m}: tiêu thức phân bổ {o} không hợp lệ (value hoặc qty)."
                )));
            }
        };
        let weights: Vec<Decimal> = stock
            .iter()
            .map(|s| {
                if by_qty {
                    s.qty
                } else {
                    Decimal::from(s.value)
                }
            })
            .collect();
        let total: Decimal = weights.iter().copied().sum();
        if total <= Decimal::ZERO {
            return Err(bad(format!("Chi phí {m}: không có gì để phân bổ.")));
        }
        let mut left = cst.amount;
        let mut pieces = vec![0i64; stock.len()];
        for (i, w) in weights.iter().enumerate() {
            let p = if i + 1 == stock.len() {
                left
            } else {
                (Decimal::from(cst.amount) * *w / total)
                    .round()
                    .to_i64()
                    .unwrap_or(0)
            };
            if p < 0 {
                return Err(bad(format!("Chi phí {m}: số tiền quá nhỏ để phân bổ.")));
            }
            pieces[i] = p;
            left -= p;
        }
        let vcode = cst
            .vat_code
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let (goods_tax, vat) = match (cst.invoice.as_ref(), vcode) {
            (Some(inv), Some(code)) => {
                for (v, what) in [
                    (&inv.form_no, "ký hiệu mẫu số"),
                    (&inv.series, "ký hiệu hóa đơn"),
                    (&inv.number, "số hóa đơn"),
                ] {
                    if v.trim().is_empty() {
                        return Err(bad(format!("Chi phí {m}: thiếu {what} của hóa đơn.")));
                    }
                }
                let inf = InvoiceInfo {
                    direction: TaxDirection::Input,
                    kind: or_default(&inv.kind, "gtgt"),
                    form_no: inv.form_no.trim().to_owned(),
                    series: inv.series.trim().to_owned(),
                    number: inv.number.trim().to_owned(),
                    date: inv.date,
                    authority_code: None,
                    party_tax_code: cp.tax_code.clone(),
                    party_name: cp.name.clone(),
                    party_address: cp.address.clone(),
                };
                let (rate, _) = crate::vat_expired::rate(
                    rules,
                    code,
                    inv.date,
                    &format!("Chi phí {m}"),
                    &inv.number,
                )?;
                let calc = vab_domain::tax::compute_vat(cst.amount, rate.percent)?;
                let v = match cst.vat_amount {
                    None => calc,
                    Some(t) if t < 0 => {
                        return Err(bad(format!("Chi phí {m}: tiền thuế không được âm.")));
                    }
                    Some(t) => t,
                };
                let gap = v - calc;
                if gap.abs() > 10 && reason.is_none() {
                    return Err(bad(format!(
                        "Chi phí {m}: thuế GTGT nhập {v}, tính theo thuế suất {calc}, lệch {gap:+} đồng. Nhập lý do sửa thuế."
                    )));
                }
                if v == 0 && calc != 0 {
                    return Err(bad(format!(
                        "Chi phí {m}: thuế suất {code} có tiền thuế bằng 0: nhập tiền thuế hoặc dùng thuế suất KCT, KKKNT, 0."
                    )));
                }
                let group = format!("CP{m}-{}-{code}", inf.number);
                (
                    Some(LineTax {
                        role: TaxRole::Goods,
                        group: group.clone(),
                        vat_code: Some(code.to_owned()),
                        manual: false,
                        invoice: Some(inf),
                    }),
                    (v > 0).then_some((
                        group,
                        v,
                        v != expected_of(&pieces, rate.percent)?,
                        code.to_owned(),
                    )),
                )
            }
            (Some(_), None) => {
                return Err(bad(format!(
                    "Chi phí {m}: có hóa đơn thì cần mã thuế suất GTGT."
                )));
            }
            (None, Some(_)) => {
                return Err(bad(format!(
                    "Chi phí {m}: không có hóa đơn thì không ghi thuế GTGT."
                )));
            }
            (None, None) => {
                if cst.vat_amount.is_some() {
                    return Err(bad(format!(
                        "Chi phí {m}: không có hóa đơn thì không ghi thuế GTGT."
                    )));
                }
                (None, None)
            }
        };
        let what = if cst.description.trim().is_empty() {
            "Chi phí mua hàng".to_owned()
        } else {
            format!("Chi phí mua hàng: {}", cst.description.trim())
        };
        for (s, p) in stock.iter_mut().zip(&pieces) {
            if *p == 0 {
                continue;
            }
            s.amount += *p;
            out.push(VoucherLineInput {
                debit_code: s.account.clone(),
                credit_code: Some(counter.clone()),
                amount: Some(*p),
                original: o_doc(*p),
                credit_object: cobj,
                memo: format!("{what} ({})", s.item),
                tax: goods_tax.clone(),
                ..Default::default()
            });
        }
        if let Some((group, v, manual, code)) = vat {
            out.push(VoucherLineInput {
                debit_code: Some(crate::leafpick::input_vat_account(c, 0, None, "").await?),
                credit_code: Some(counter.clone()),
                amount: Some(v),
                original: o_doc(v),
                credit_object: cobj,
                memo: format!("Thuế GTGT {code} của chi phí mua hàng"),
                tax: Some(LineTax {
                    role: TaxRole::Vat,
                    group,
                    vat_code: None,
                    manual,
                    invoice: None,
                }),
                ..Default::default()
            });
        }
    }
    Ok(())
}

fn expected_of(pieces: &[i64], percent: rust_decimal::Decimal) -> Result<i64, AppError> {
    let mut sum = 0i64;
    for p in pieces {
        sum = sum.saturating_add(vab_domain::tax::compute_vat(*p, percent)?);
    }
    Ok(sum)
}
