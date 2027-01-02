use super::*;
use vab_domain::CurrencyCode;
use vab_domain::money::{Currency, ExchangeRate, Money, convert};

pub(super) struct Check {
    code: String,
    rate: ExchangeRate,
    cur: Currency,
    functional_minor: u8,
}

pub(super) async fn check_of(
    c: &mut SqliteConnection,
    input: &TradeInput,
) -> Result<Option<Check>, AppError> {
    if !is_foreign(input) {
        return Ok(None);
    }
    let code = input
        .currency
        .as_deref()
        .unwrap_or("")
        .trim()
        .to_uppercase();
    let settings = crate::load::settings(c).await?;
    let curs = crate::load::currencies(c).await?;
    let Some(cur) = CurrencyCode::new(&code)
        .ok()
        .and_then(|k| curs.get(&k).cloned())
    else {
        return Ok(None);
    };
    let given = input.exchange_rate.as_deref().map(str::trim);
    let rate = match given.filter(|s| !s.is_empty()) {
        Some(r) => ExchangeRate::parse(r).ok(),
        None => crate::load::table_rate(c, &code, input.date).await?,
    };
    let functional_minor = curs
        .get(&settings.functional_currency)
        .map_or(0, |x| x.minor_units);
    Ok(rate.map(|rate| Check {
        code,
        rate,
        cur,
        functional_minor,
    }))
}

impl Check {
    pub(super) fn line(
        &self,
        n: usize,
        amount: i64,
        original: i64,
        reason: &str,
    ) -> Result<Option<String>, AppError> {
        let want = convert(
            Money::line_amount(original)?,
            self.cur.minor_units,
            self.functional_minor,
            self.rate,
            self.cur.conversion,
        )?
        .get();
        let gap = amount.saturating_sub(want);
        if gap.abs() <= 1 {
            return Ok(None);
        }
        let reason = reason.trim();
        if reason.is_empty() {
            return Err(bad(format!(
                "Dòng {n}: số đồng {amount} không khớp nguyên tệ × tỷ giá {} của {} là {want} (lệch {gap:+} đồng). Sửa thành tiền thành {want}, sửa tỷ giá cho đúng hóa đơn, hoặc nhập lý do tỷ giá.",
                self.rate.get().normalize(),
                self.code
            )));
        }
        Ok(Some(format!(
            "(quy đổi lệch {gap:+} đồng: {})",
            reason.chars().take(120).collect::<String>()
        )))
    }
}
