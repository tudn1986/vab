use super::*;
use vab_domain::{Currency, ExchangeRate, Money, convert};

pub(super) fn share(a: i64, b: i64, c: i64) -> i64 {
    if c == 0 {
        return 0;
    }
    let v = (i128::from(a) * i128::from(b) + i128::from(c) / 2) / i128::from(c);
    i64::try_from(v).unwrap_or(a)
}

pub(super) struct Fx {
    pub(super) currency: Currency,
    functional_minor: u8,
}

impl Fx {
    pub(super) async fn load(c: &mut SqliteConnection, code: &str) -> Result<Self, AppError> {
        let ctx = crate::posting::context_for(c, vab_domain::dates::business_today(), Some("PKT"))
            .await?;
        let cur = vab_domain::CurrencyCode::new(code)?;
        let currency = ctx
            .currencies
            .get(&cur)
            .filter(|x| x.active && cur != ctx.settings.functional_currency)
            .cloned()
            .ok_or_else(|| bad(format!("Không dùng được loại tiền {code}.")))?;
        let functional_minor = ctx
            .currencies
            .get(&ctx.settings.functional_currency)
            .map_or(0, |x| x.minor_units);
        Ok(Self {
            currency,
            functional_minor,
        })
    }

    pub(super) async fn rate(
        &self,
        c: &mut SqliteConnection,
        typed: &str,
        date: Date,
    ) -> Result<Option<ExchangeRate>, AppError> {
        let typed = typed.trim();
        if !typed.is_empty() {
            return Ok(Some(ExchangeRate::parse(typed)?));
        }
        let table: Option<String> = sqlx::query_scalar(
            "SELECT rate FROM exchange_rate WHERE currency = ?1 AND rate_date <= ?2 ORDER BY rate_date DESC LIMIT 1",
        )
        .bind(self.currency.code.to_string())
        .bind(d2s(date))
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?;
        Ok(table.map(|r| ExchangeRate::parse(&r)).transpose()?)
    }

    pub(super) fn dong(&self, original: i64, rate: ExchangeRate) -> Result<i64, AppError> {
        if original == 0 {
            return Ok(0);
        }
        Ok(convert(
            Money::line_amount(original)?,
            self.currency.minor_units,
            self.functional_minor,
            rate,
            self.currency.conversion,
        )?
        .get())
    }
}
