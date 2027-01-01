use crate::codec::*;
use crate::stock::bad;
use crate::{audit, db};
use sqlx::SqliteConnection;
use vab_app::AppError;
use vab_app::advance::LineInvoice;
use vab_app::input::VoucherLineInput;
use vab_domain::Dims;
use vab_domain::permission::Actor;
use vab_domain::tax::{
    InvoiceInfo, LineTax, TaxDirection, TaxRole, TaxRules, TaxWarning, VAT_RATE_EXPIRED,
    compute_vat,
};
use vab_domain::{ObjectId, Voucher, VoucherId};

pub(crate) const VAT_TOLERANCE: i64 = 1_000;

pub(crate) struct TaxedLine<'a> {
    pub(crate) no: usize,
    pub(crate) debit: &'a str,
    pub(crate) credit: &'a str,
    pub(crate) debit_object: Option<ObjectId>,
    pub(crate) credit_object: Option<ObjectId>,
    pub(crate) amount: i64,
    pub(crate) memo: &'a str,
    pub(crate) dims: Dims,
    pub(crate) vat_code: Option<&'a str>,
    pub(crate) vat_amount: Option<i64>,
    pub(crate) vat_account: &'a str,
    pub(crate) non_deductible: bool,
    pub(crate) invoice: Option<&'a LineInvoice>,
}

fn text(s: &str, default: &str) -> String {
    let t = s.trim();
    if t.is_empty() {
        default.to_owned()
    } else {
        t.to_owned()
    }
}

pub(crate) fn invoice_info(
    i: &LineInvoice,
    direction: TaxDirection,
    no: usize,
) -> Result<InvoiceInfo, AppError> {
    let date =
        s2d(i.date.trim()).map_err(|_| bad(format!("Dòng {no}: ngày hóa đơn không hợp lệ.")))?;
    for (v, what) in [
        (&i.series, "ký hiệu"),
        (&i.number, "số"),
        (&i.party_name, "tên người bán hoặc người mua trên"),
    ] {
        if v.trim().is_empty() {
            return Err(bad(format!("Dòng {no}: thiếu {what} hóa đơn.")));
        }
    }
    Ok(InvoiceInfo {
        direction,
        kind: text(&i.kind, "gtgt"),
        form_no: text(&i.form_no, "1"),
        series: i.series.trim().to_owned(),
        number: i.number.trim().to_owned(),
        date,
        authority_code: None,
        party_tax_code: i.party_tax_code.trim().to_owned(),
        party_name: i.party_name.trim().to_owned(),
        party_address: i.party_address.trim().to_owned(),
    })
}

struct Group {
    invoice: InvoiceInfo,
    code: String,
    account: String,
    side: (String, Option<ObjectId>),
    vat: i64,
    manual: bool,
    memo: String,
    dims: Dims,
}

pub(crate) fn expand(
    lines: &[TaxedLine<'_>],
    direction: TaxDirection,
    rules: &TaxRules,
) -> Result<Vec<VoucherLineInput>, AppError> {
    let mut out: Vec<VoucherLineInput> = Vec::with_capacity(lines.len() * 2);
    let mut groups: Vec<Group> = Vec::new();
    for l in lines {
        let no = l.no;
        if l.amount <= 0 {
            return Err(bad(format!("Dòng {no}: số tiền phải lớn hơn 0.")));
        }
        let base = VoucherLineInput {
            debit_code: Some(l.debit.to_owned()),
            credit_code: Some(l.credit.to_owned()),
            debit_object: l.debit_object,
            credit_object: l.credit_object,
            amount: Some(l.amount),
            memo: l.memo.to_owned(),
            dims: l.dims,
            ..VoucherLineInput::default()
        };
        let Some(inv) = l.invoice else {
            if l.vat_amount.unwrap_or(0) != 0 || l.vat_code.is_some_and(|c| !c.trim().is_empty()) {
                return Err(bad(format!(
                    "Dòng {no}: có thuế GTGT nên phải nhập hóa đơn."
                )));
            }
            out.push(base);
            continue;
        };
        let info = invoice_info(inv, direction, no)?;
        let code = l
            .vat_code
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| bad(format!("Dòng {no}: hóa đơn chưa chọn thuế suất GTGT.")))?;
        let rate = rules
            .rate_or_expired(code, info.date)
            .ok_or_else(|| {
                bad(format!(
                    "Dòng {no}: mã thuế suất {code} không có trong danh mục. Chọn lại thuế suất."
                ))
            })?
            .rate;
        let computed = compute_vat(l.amount, rate.percent)?;
        let vat = l.vat_amount.unwrap_or(computed);
        if vat < 0 || (vat - computed).abs() > VAT_TOLERANCE || (computed > 0 && vat == 0) {
            return Err(bad(format!(
                "Dòng {no}: thuế GTGT {vat} lệch quá {VAT_TOLERANCE} đồng so với số tính theo thuế suất {code} ({computed}). Kiểm tra lại tiền hàng, thuế suất."
            )));
        }
        if l.non_deductible {
            let total = l
                .amount
                .checked_add(vat)
                .ok_or_else(|| bad(format!("Dòng {no}: số tiền quá lớn.")))?;
            out.push(VoucherLineInput {
                amount: Some(total),
                ..base
            });
            continue;
        }
        let side = match direction {
            TaxDirection::Input => (l.credit.to_owned(), l.credit_object),
            TaxDirection::Output => (l.debit.to_owned(), l.debit_object),
        };
        let pos = groups.iter().position(|g| {
            g.invoice == info && g.code == code && g.account == l.vat_account && g.side == side
        });
        let pos = match pos {
            Some(p) => p,
            None => {
                groups.push(Group {
                    invoice: info.clone(),
                    code: code.to_owned(),
                    account: l.vat_account.to_owned(),
                    side,
                    vat: 0,
                    manual: false,
                    memo: format!("Thuế GTGT hóa đơn {}", info.number),
                    dims: l.dims,
                });
                groups.len() - 1
            }
        };
        groups[pos].vat += vat;
        groups[pos].manual |= vat != computed;
        out.push(VoucherLineInput {
            tax: Some(LineTax {
                role: TaxRole::Goods,
                group: format!("hd{}", pos + 1),
                vat_code: Some(code.to_owned()),
                manual: false,
                invoice: Some(info),
            }),
            ..base
        });
    }
    for (i, g) in groups.into_iter().enumerate() {
        if g.vat == 0 {
            continue;
        }
        let (debit, credit, debit_object, credit_object) = match direction {
            TaxDirection::Input => (g.account, g.side.0, None, g.side.1),
            TaxDirection::Output => (g.side.0, g.account, g.side.1, None),
        };
        out.push(VoucherLineInput {
            debit_code: Some(debit),
            credit_code: Some(credit),
            debit_object,
            credit_object,
            amount: Some(g.vat),
            memo: g.memo,
            dims: g.dims,
            tax: Some(LineTax {
                role: TaxRole::Vat,
                group: format!("hd{}", i + 1),
                vat_code: None,
                manual: g.manual,
                invoice: None,
            }),
            ..VoucherLineInput::default()
        });
    }
    Ok(out)
}

pub(crate) async fn mark_expired(
    c: &mut SqliteConnection,
    actor: &Actor,
    v: &Voucher,
    warnings: &[TaxWarning],
) -> Result<(), AppError> {
    let found: Vec<&str> = warnings
        .iter()
        .filter(|w| w.code == VAT_RATE_EXPIRED)
        .map(|w| w.message.as_str())
        .collect();
    let detail = (!found.is_empty()).then(|| found.join(" "));
    audit::flag_voucher(
        c,
        &actor.username,
        &v.id.blob(),
        v.voucher_no.as_str(),
        VAT_RATE_EXPIRED,
        detail.as_deref(),
    )
    .await
}

pub(crate) async fn saved_warnings(
    c: &mut SqliteConnection,
    id: VoucherId,
) -> Result<Vec<TaxWarning>, AppError> {
    let detail: Option<String> =
        sqlx::query_scalar("SELECT detail FROM voucher_flag WHERE voucher_id = ?1 AND kind = ?2")
            .bind(id.blob())
            .bind(VAT_RATE_EXPIRED)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
    Ok(detail
        .map(|message| TaxWarning {
            code: VAT_RATE_EXPIRED,
            message,
        })
        .into_iter()
        .collect())
}

pub(crate) fn over_cash_threshold(
    lines: &[VoucherLineInput],
    threshold: i64,
) -> Vec<(String, i64)> {
    if threshold <= 0 {
        return Vec::new();
    }
    let mut sums: Vec<((String, String, String), i64)> = Vec::new();
    let key_of = |i: &InvoiceInfo| (i.party_tax_code.clone(), i.series.clone(), i.number.clone());
    let mut of_group: std::collections::BTreeMap<&str, (String, String, String)> =
        std::collections::BTreeMap::new();
    for l in lines {
        let Some(t) = &l.tax else { continue };
        if let Some(i) = &t.invoice
            && i.direction == TaxDirection::Input
        {
            of_group.insert(t.group.as_str(), key_of(i));
        }
    }
    for l in lines {
        let Some(k) = l.tax.as_ref().and_then(|t| of_group.get(t.group.as_str())) else {
            continue;
        };
        let a = l.amount.unwrap_or(0);
        match sums.iter_mut().find(|(x, _)| x == k) {
            Some((_, s)) => *s += a,
            None => sums.push((k.clone(), a)),
        }
    }
    sums.into_iter()
        .filter(|(_, s)| *s >= threshold)
        .map(|((_, _, n), s)| (n, s))
        .collect()
}
