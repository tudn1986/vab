use super::*;

pub(super) fn direction_of(t: &RecurringInvoiceTemplate) -> TaxDirection {
    if t.direction == "output" {
        TaxDirection::Output
    } else {
        TaxDirection::Input
    }
}

pub(super) fn with_invoice(
    lines: &[VoucherLineInput],
    t: &RecurringInvoiceTemplate,
    d: &RecurringInvoiceData,
    rules: &TaxRules,
) -> Result<Vec<VoucherLineInput>, AppError> {
    if d.number.trim().is_empty() || d.date.trim().is_empty() {
        return Err(bad("Cần số và ngày hóa đơn."));
    }
    let series = [&d.series, &t.series]
        .into_iter()
        .map(|s| s.trim())
        .find(|s| !s.is_empty())
        .ok_or_else(|| bad("Cần ký hiệu hóa đơn."))?;
    let invoice = LineInvoice {
        kind: t.kind.clone(),
        form_no: t.form_no.clone(),
        series: series.to_owned(),
        number: d.number.clone(),
        date: d.date.clone(),
        party_tax_code: t.party_tax_code.clone(),
        party_name: t.party_name.clone(),
        party_address: t.party_address.clone(),
    };
    let code = d
        .vat_code
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&t.vat_code);
    let date = s2d(d.date.trim()).map_err(|_| bad("Ngày hóa đơn không hợp lệ."))?;
    let rate = rules.rate_on(code, date).ok_or_else(|| {
        bad(format!(
            "Thuế suất {code} không có hiệu lực tại ngày hóa đơn {}. Chọn thuế suất khác khi lập.",
            crate::codec::d2s(date)
        ))
    })?;
    let mut amounts: Vec<i64> = lines.iter().map(|l| l.amount.unwrap_or(0)).collect();
    if let Some(a) = d.amount {
        let [one] = amounts.as_mut_slice() else {
            return Err(bad(
                "Mẫu có nhiều dòng: không đổi được số tiền khi lập, hãy sửa trên chứng từ hoặc sửa mẫu.",
            ));
        };
        *one = a;
    }
    let mut vats: Vec<Option<i64>> = vec![None; lines.len()];
    if let Some(total) = d.vat_amount {
        let mut left = total;
        for (v, a) in vats.iter_mut().zip(&amounts) {
            let x = compute_vat(*a, rate.percent)?;
            left -= x;
            *v = Some(x);
        }
        if let Some(Some(last)) = vats.last_mut() {
            *last += left;
        }
    }
    let direction = direction_of(t);
    let account = match t.vat_account.trim() {
        "" if direction == TaxDirection::Input => "1331",
        "" => "33311",
        a => a,
    };
    let taxed: Vec<TaxedLine<'_>> = lines
        .iter()
        .zip(amounts)
        .zip(vats)
        .enumerate()
        .map(|(i, ((l, amount), vat_amount))| TaxedLine {
            no: i + 1,
            debit: l.debit_code.as_deref().unwrap_or(""),
            credit: l.credit_code.as_deref().unwrap_or(""),
            debit_object: l.debit_object,
            credit_object: l.credit_object,
            amount,
            memo: &l.memo,
            dims: l.dims,
            vat_code: Some(code),
            vat_amount,
            vat_account: account,
            non_deductible: t.non_deductible,
            invoice: Some(&invoice),
        })
        .collect();
    expand(&taxed, direction, rules)
}

pub(super) fn clean_invoice(
    i: &RecurringInvoiceTemplate,
    currency: Option<&str>,
) -> Result<RecurringInvoiceTemplate, AppError> {
    if currency.is_some_and(|c| !c.trim().is_empty() && c.trim() != "VND") {
        return Err(bad(
            "Mẫu có hóa đơn GTGT chỉ dùng tiền hạch toán, không dùng ngoại tệ.",
        ));
    }
    let t = |s: &str| s.trim().to_owned();
    let direction = match i.direction.trim() {
        "" | "input" => "input",
        "output" => "output",
        _ => return Err(bad("Hóa đơn của mẫu phải là mua vào hoặc bán ra.")),
    };
    if i.vat_code.trim().is_empty() {
        return Err(bad("Hóa đơn của mẫu chưa chọn thuế suất GTGT."));
    }
    if i.party_name.trim().is_empty() {
        return Err(bad("Hóa đơn của mẫu chưa có tên người bán hoặc người mua."));
    }
    if direction == "input" && i.party_tax_code.trim().is_empty() {
        return Err(bad("Hóa đơn mua vào của mẫu cần mã số thuế người bán."));
    }
    if direction == "output" && i.non_deductible {
        return Err(bad("Thuế không khấu trừ chỉ có ở hóa đơn mua vào."));
    }
    Ok(RecurringInvoiceTemplate {
        direction: direction.to_owned(),
        vat_code: t(&i.vat_code),
        vat_account: t(&i.vat_account),
        kind: t(&i.kind),
        form_no: t(&i.form_no),
        series: t(&i.series),
        party_name: t(&i.party_name),
        party_tax_code: t(&i.party_tax_code),
        party_address: t(&i.party_address),
        non_deductible: i.non_deductible,
    })
}

pub(super) fn invoice_of(
    lines: &[vab_domain::VoucherLine],
) -> Result<Option<(RecurringInvoiceTemplate, Option<vab_domain::AccountId>)>, AppError> {
    if lines.iter().all(|l| l.tax.is_none()) {
        return Ok(None);
    }
    let many = || {
        bad(
            "Chứng từ có nhiều hóa đơn, nhiều thuế suất hoặc có dòng không hóa đơn: mẫu định kỳ chỉ mang một hóa đơn cho mọi dòng. Hãy lập mẫu mới và khai phần Hóa đơn.",
        )
    };
    let mut found: Option<RecurringInvoiceTemplate> = None;
    let mut key = None;
    let mut vat_account = None;
    for l in lines {
        let t = l.tax.as_ref().ok_or_else(many)?;
        if t.role == TaxRole::Vat {
            vat_account = Some((l.debit_account, l.credit_account));
            continue;
        }
        let (Some(i), Some(code)) = (&t.invoice, &t.vat_code) else {
            return Err(many());
        };
        let k = (
            i.series.clone(),
            i.number.clone(),
            i.party_tax_code.clone(),
            code.clone(),
        );
        if key.as_ref().is_some_and(|x| *x != k) {
            return Err(many());
        }
        key = Some(k);
        found = Some(RecurringInvoiceTemplate {
            direction: if i.direction == TaxDirection::Output {
                "output"
            } else {
                "input"
            }
            .into(),
            vat_code: code.clone(),
            vat_account: String::new(),
            kind: i.kind.clone(),
            form_no: i.form_no.clone(),
            series: i.series.clone(),
            party_name: i.party_name.clone(),
            party_tax_code: i.party_tax_code.clone(),
            party_address: i.party_address.clone(),
            non_deductible: false,
        });
    }
    let t = found.ok_or_else(many)?;
    let vat = vat_account.map(|(d, c)| if t.direction == "output" { c } else { d });
    Ok(Some((t, vat)))
}
