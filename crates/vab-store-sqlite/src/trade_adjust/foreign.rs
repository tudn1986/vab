use super::source::Source;
use super::*;
use vab_domain::money::{LineAmount, Money};
use vab_domain::{CurrencyCode, ExchangeRate};

pub(super) struct Foreign {
    pub(super) code: String,
    pub(super) rate: Option<String>,
    pub(super) rate_reason: String,
}

fn same_rate(a: &str, b: &str) -> bool {
    match (Decimal::from_str(a.trim()), Decimal::from_str(b.trim())) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

pub(super) async fn resolve(
    c: &mut SqliteConnection,
    input: &AdjustInput,
    source: &Source,
) -> Result<Option<Foreign>, AppError> {
    let ctx = crate::posting::context_for(c, input.date, Some("PKT")).await?;
    let functional = ctx.settings.functional_currency;
    let code = input
        .currency
        .as_deref()
        .map(|s| s.trim().to_uppercase())
        .filter(|s| !s.is_empty() && *s != functional.to_string())
        .unwrap_or_default();
    if let Some(d) = source.docs.iter().find(|d| d.currency != code) {
        return Err(bad(if d.currency.is_empty() {
            format!(
                "Chứng từ gốc {} ghi bằng đồng. Bỏ loại tiền {code} trên phiếu này.",
                d.voucher_no
            )
        } else {
            format!(
                "Chứng từ gốc {} ghi bằng {}. Chọn loại tiền {} và nhập số nguyên tệ được trả lại, giảm giá.",
                d.voucher_no, d.currency, d.currency
            )
        }));
    }
    if code.is_empty() {
        if input.lines.iter().any(|l| l.original.is_some()) {
            return Err(bad("Đã nhập số nguyên tệ: chọn loại tiền của phiếu."));
        }
        return Ok(None);
    }
    for (i, l) in input.lines.iter().enumerate() {
        if l.original.is_none_or(|o| o <= 0) {
            return Err(bad(format!(
                "Dòng {}: phiếu ghi bằng {code} cần số nguyên tệ lớn hơn 0.",
                i + 1
            )));
        }
    }
    let typed = input
        .exchange_rate
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let mut rates: Vec<&str> = source
        .docs
        .iter()
        .filter_map(|d| d.rate.as_deref())
        .collect();
    rates.dedup_by(|a, b| same_rate(a, b));
    let rate = match rates.as_slice() {
        [one] => {
            if typed.is_some_and(|t| !same_rate(t, one)) {
                return Err(bad(format!(
                    "Trả lại, giảm giá ghi theo tỷ giá {one} của chứng từ gốc {}. Để trống ô tỷ giá hoặc nhập đúng tỷ giá đó.",
                    source.numbers()
                )));
            }
            Some((*one).to_owned())
        }
        [] => typed.map(str::to_owned),
        _ => {
            if typed.is_none() {
                return Err(bad(format!(
                    "Các chứng từ gốc {} có tỷ giá khác nhau: nhập tỷ giá của hóa đơn được trả lại.",
                    source.numbers()
                )));
            }
            typed.map(str::to_owned)
        }
    };
    if let Some(rate) = &rate {
        let cur = CurrencyCode::new(&code)?;
        let parsed = ExchangeRate::parse(rate)?;
        let minor = ctx.currencies.get(&functional).map_or(0, |c| c.minor_units);
        if let Some(currency) = ctx.currencies.get(&cur) {
            for (i, l) in input.lines.iter().enumerate() {
                let original = Money::line_amount(l.original.unwrap_or(0))?;
                let want = LineAmount::from_foreign(original, currency, minor, parsed)?
                    .amount
                    .get();
                if (want - l.amount).abs() > 10 {
                    return Err(bad(format!(
                        "Dòng {}: số tiền {} đồng không khớp nguyên tệ × tỷ giá {rate} ({want} đồng).",
                        i + 1,
                        l.amount
                    )));
                }
            }
        }
    }
    let rate_reason = if input.rate_reason.trim().is_empty() && !source.docs.is_empty() {
        format!("Theo tỷ giá của chứng từ gốc {}", source.numbers())
    } else {
        input.rate_reason.clone()
    };
    Ok(Some(Foreign {
        code,
        rate,
        rate_reason,
    }))
}
