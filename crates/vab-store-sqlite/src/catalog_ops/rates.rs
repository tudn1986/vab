use super::*;

impl Db {
    pub(crate) async fn list_currencies(&self, _actor: &Actor) -> Result<Vec<Currency>, AppError> {
        let mut r = self.read().await?;
        let rows = sqlx::query("SELECT * FROM currency ORDER BY code")
            .fetch_all(&mut *r)
            .await
            .map_err(db)?;
        rows.iter().map(row_currency).collect()
    }

    pub(crate) async fn set_exchange_rate(
        &self,
        actor: &Actor,
        currency: &str,
        date: time::Date,
        rate: &str,
    ) -> Result<(), AppError> {
        let rate = ExchangeRate::parse(rate)?;
        in_tx!(self, |tx| {
            let c = tx.c();
            let known: Option<(i64,)> =
                sqlx::query_as("SELECT 1 FROM currency WHERE code = ?1 AND active = 1")
                    .bind(currency)
                    .fetch_optional(&mut *c)
                    .await
                    .map_err(db)?;
            if known.is_none() {
                return Err(AppError::bad_request(
                    "invalid_input",
                    "Tiền tệ không tồn tại hoặc ngừng theo dõi.",
                ));
            }
            sqlx::query(
                "INSERT INTO exchange_rate (currency, rate_date, rate) VALUES (?1,?2,?3) \
                 ON CONFLICT (currency, rate_date) DO UPDATE SET rate = excluded.rate",
            )
            .bind(currency)
            .bind(d2s(date))
            .bind(rate.to_string())
            .execute(&mut *c)
            .await
            .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "rate_set",
                currency,
                &format!("{} {}", d2s(date), rate),
            )
            .await?;
            Ok::<(), AppError>(())
        })
    }

    pub(crate) async fn set_exchange_rates(
        &self,
        actor: &Actor,
        rates: &[(String, time::Date, String)],
    ) -> Result<usize, AppError> {
        let mut parsed = Vec::with_capacity(rates.len());
        for (i, (currency, date, rate)) in rates.iter().enumerate() {
            let rate = ExchangeRate::parse(rate).map_err(|e| {
                let e = AppError::from(e);
                AppError::new(e.kind, e.code, format!("Dòng {}: {}", i + 1, e.message_vi))
            })?;
            parsed.push((currency.as_str(), d2s(*date), rate.to_string()));
        }
        if parsed.is_empty() {
            return Ok(0);
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let known: Vec<String> =
                sqlx::query_scalar("SELECT code FROM currency WHERE active = 1")
                    .fetch_all(&mut *c)
                    .await
                    .map_err(db)?;
            for (i, (currency, date, rate)) in parsed.iter().enumerate() {
                if !known.iter().any(|k| k == currency) {
                    return Err(AppError::bad_request(
                        "invalid_input",
                        format!(
                            "Dòng {}: tiền tệ {currency} không tồn tại hoặc ngừng theo dõi.",
                            i + 1
                        ),
                    ));
                }
                sqlx::query(
                    "INSERT INTO exchange_rate (currency, rate_date, rate) VALUES (?1,?2,?3) \
                     ON CONFLICT (currency, rate_date) DO UPDATE SET rate = excluded.rate",
                )
                .bind(*currency)
                .bind(date)
                .bind(rate)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            }
            audit::append(
                c,
                &actor.username,
                "rates_imported",
                "exchange_rate",
                &format!("{} dòng tỷ giá", parsed.len()),
            )
            .await?;
            Ok::<usize, AppError>(parsed.len())
        })
    }

    pub(crate) async fn list_rates(
        &self,
        _actor: &Actor,
        currency: Option<&str>,
    ) -> Result<Vec<ExchangeRateRow>, AppError> {
        let mut r = self.read().await?;
        let rows = sqlx::query("SELECT * FROM exchange_rate WHERE (?1 IS NULL OR currency = ?1) ORDER BY currency, rate_date DESC")
            .bind(currency)
            .fetch_all(&mut *r)
            .await
            .map_err(db)?;
        rows.iter()
            .map(|x| {
                Ok(ExchangeRateRow {
                    currency: col(x, "currency")?,
                    date: col(x, "rate_date")?,
                    rate: col(x, "rate")?,
                })
            })
            .collect()
    }
}
