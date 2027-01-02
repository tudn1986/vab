use super::*;
use rust_decimal::prelude::ToPrimitive;
use vab_domain::money::{Currency, CurrencyCode, ExchangeRate, Money, convert};

#[derive(Clone)]
pub(crate) struct Fx {
    pub(crate) code: String,
    pub(crate) rate: ExchangeRate,
    pub(crate) reason: String,
    cur: Currency,
    functional_minor: u8,
}

impl Fx {
    pub(crate) fn vnd(&self, original: i64) -> Result<i64, AppError> {
        if original == 0 {
            return Ok(0);
        }
        Ok(convert(
            Money::line_amount(original)?,
            self.cur.minor_units,
            self.functional_minor,
            self.rate,
            self.cur.conversion,
        )?
        .get())
    }

    pub(crate) fn rate_text(&self) -> String {
        self.rate.get().normalize().to_string()
    }
}

pub(crate) async fn fx_of(
    c: &mut SqliteConnection,
    currency: Option<&str>,
    rate: Option<&str>,
    reason: &str,
    date: Date,
) -> Result<Option<Fx>, AppError> {
    let code = currency.map(str::trim).unwrap_or("").to_uppercase();
    if code.is_empty() || code == "VND" {
        return Ok(None);
    }
    let settings = crate::load::settings(c).await?;
    if !settings.foreign_enabled {
        return Err(AppError::bad_request(
            "foreign_off",
            "Dữ liệu chưa bật \"Có phát sinh ngoại tệ\".",
        ));
    }
    let curs = crate::load::currencies(c).await?;
    let cur = curs
        .get(&CurrencyCode::new(&code)?)
        .filter(|x| x.active)
        .cloned()
        .ok_or_else(|| bad(format!("Loại tiền {code} không có hoặc ngừng theo dõi.")))?;
    let functional_minor = curs
        .get(&settings.functional_currency)
        .map_or(0, |x| x.minor_units);
    let rate = match rate.map(str::trim).filter(|s| !s.is_empty()) {
        Some(r) => ExchangeRate::parse(r)?,
        None => crate::load::table_rate(c, &code, date)
            .await?
            .ok_or_else(|| {
                bad(format!(
                    "Chưa có tỷ giá {code} tại ngày {}: nhập tỷ giá.",
                    d2s(date)
                ))
            })?,
    };
    Ok(Some(Fx {
        code,
        rate,
        reason: reason.trim().to_owned(),
        cur,
        functional_minor,
    }))
}

pub(crate) fn split(total: i64, weights: &[Decimal]) -> Result<Vec<i64>, AppError> {
    let sum: Decimal = weights.iter().copied().sum();
    if sum <= Decimal::ZERO {
        return Err(bad("Không có gì để phân bổ: tổng tiêu thức bằng 0."));
    }
    let mut out: Vec<i64> = weights
        .iter()
        .map(|w| {
            (Decimal::from(total) * *w / sum)
                .round()
                .to_i64()
                .unwrap_or(0)
        })
        .collect();
    let left = total - out.iter().sum::<i64>();
    if left != 0 {
        let big = weights
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(&a.0)))
            .map_or(0, |(i, _)| i);
        out[big] += left;
    }
    Ok(out)
}

pub(crate) fn split_original(original: i64, vnd: &[i64]) -> Result<Vec<i64>, AppError> {
    let mut o = split(
        original,
        &vnd.iter().map(|v| Decimal::from(*v)).collect::<Vec<_>>(),
    )?;
    for i in 0..o.len() {
        if vnd[i] > 0 && o[i] <= 0 {
            let big = (0..o.len()).max_by_key(|k| o[*k]).unwrap_or(0);
            if o[big] <= 1 {
                return Err(bad("Số nguyên tệ quá nhỏ để chia cho các dòng hàng."));
            }
            o[big] -= 1 - o[i];
            o[i] = 1;
        }
    }
    Ok(o)
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn post_voucher_fx(
    c: &mut SqliteConnection,
    actor: &Actor,
    date: Date,
    memo: String,
    object: Option<ObjectId>,
    lines: Vec<VoucherLineInput>,
    request_id: Option<&str>,
    fx: Option<&Fx>,
) -> Result<(VoucherId, String, bool), AppError> {
    let mut v = crate::stock::pks(date, memo, lines);
    v.object_id = object;
    if let Some(f) = fx {
        v.currency = Some(f.code.clone());
        v.exchange_rate = Some(f.rate_text());
        v.rate_reason = f.reason.clone();
    }
    let saved = save_in_tx(c, actor, None, &v, request_id).await?;
    let vid = saved.voucher.id;
    let no = saved.voucher.voucher_no.as_str().to_owned();
    if saved.voucher.status == VoucherStatus::Posted {
        return Ok((vid, no, true));
    }
    act_in_tx(c, actor, vid, WorkflowAction::SelfPost, "", None).await?;
    Ok((vid, no, false))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_original_follows_the_dong_and_keeps_its_total() {
        assert_eq!(
            split_original(10_000, &[2_500_000, 7_500_000]).unwrap(),
            [2_500, 7_500]
        );
        assert_eq!(split_original(100, &[1, 9_999_999]).unwrap(), [1, 99]);
        assert!(split_original(1, &[5, 5]).is_err());
        assert_eq!(
            split(100, &[1, 1, 1].map(Decimal::from)).unwrap(),
            [34, 33, 33]
        );
    }
}
