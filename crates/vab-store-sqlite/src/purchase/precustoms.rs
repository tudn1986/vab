use super::cost::{cancel_in_tx, post_in_tx};
use super::foreign::{Fx, fx_of, split};
use super::*;
use vab_app::trade::PreCustomsCost;

struct Fee {
    fx: Option<Fx>,
    amount: i64,
    shares: Vec<i64>,
}

fn stocked(l: &vab_app::trade::TradeLine) -> bool {
    l.item.as_deref().is_some_and(|s| !s.trim().is_empty())
        && l.mode.as_deref().map(str::trim) != Some("direct")
}

async fn fee(
    c: &mut SqliteConnection,
    n: usize,
    f: &PreCustomsCost,
    input: &TradeInput,
) -> Result<Fee, AppError> {
    let at = |mut e: AppError| {
        e.message_vi = format!("Phí trước thông quan {n}: {}", e.message_vi);
        e
    };
    if f.partner.trim().is_empty() {
        return Err(bad(format!(
            "Phí trước thông quan {n}: chọn nhà cung cấp của khoản phí."
        )));
    }
    let fx = fx_of(
        c,
        f.currency.as_deref(),
        f.exchange_rate.as_deref(),
        &f.rate_reason,
        input.date,
    )
    .await
    .map_err(at)?;
    let amount = match (&fx, f.original) {
        (Some(x), Some(o)) if o > 0 => x.vnd(o).map_err(at)?,
        (Some(x), _) => {
            return Err(bad(format!(
                "Phí trước thông quan {n}: nhập số tiền {} lớn hơn 0.",
                x.code
            )));
        }
        (None, _) if f.amount > 0 => f.amount,
        (None, _) => {
            return Err(bad(format!(
                "Phí trước thông quan {n}: số tiền phải lớn hơn 0."
            )));
        }
    };
    let by_qty = match f.allocate.as_deref().map(str::trim).unwrap_or("") {
        "" | "value" => false,
        "qty" => true,
        o => {
            return Err(bad(format!(
                "Phí trước thông quan {n}: tiêu thức phân bổ {o} không hợp lệ (value hoặc qty)."
            )));
        }
    };
    let mut weights = Vec::with_capacity(input.lines.len());
    for l in &input.lines {
        weights.push(if !stocked(l) {
            Decimal::ZERO
        } else if by_qty {
            crate::stock::parse_qty(l.qty.as_deref().unwrap_or("")).map_err(at)?
        } else {
            Decimal::from(l.amount - l.discount.unwrap_or(0))
        });
    }
    Ok(Fee {
        shares: split(amount, &weights).map_err(at)?,
        fx,
        amount,
    })
}

async fn fees(c: &mut SqliteConnection, input: &TradeInput) -> Result<Vec<Fee>, AppError> {
    if input.pre_costs.is_empty() {
        return Ok(Vec::new());
    }
    if !input.lines.iter().any(stocked) {
        return Err(bad(
            "Phí trước thông quan chỉ phân bổ được khi chứng từ có dòng nhập kho hoặc hàng đi đường.",
        ));
    }
    let mut out = Vec::with_capacity(input.pre_costs.len());
    for (i, f) in input.pre_costs.iter().enumerate() {
        out.push(fee(c, i + 1, f, input).await?);
    }
    Ok(out)
}

pub(crate) async fn line_shares(
    c: &mut SqliteConnection,
    input: &TradeInput,
) -> Result<Vec<i64>, AppError> {
    let mut out = vec![0i64; input.lines.len()];
    for f in fees(c, input).await? {
        for (o, s) in out.iter_mut().zip(f.shares) {
            *o += s;
        }
    }
    Ok(out)
}

async fn linked(c: &mut SqliteConnection, id: VoucherId) -> Result<Vec<VoucherId>, AppError> {
    let sql = crate::sqlsafe::sql(&[
        "SELECT p.voucher_id FROM purchase_cost p JOIN voucher v ON v.id = p.voucher_id WHERE p.origin_id = ?1 AND ",
        LIVE,
        " ORDER BY p.rowid",
    ]);
    let ids: Vec<Vec<u8>> = sqlx::query_scalar(sql)
        .bind(vid_bytes(id))
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
    ids.iter()
        .map(|b| Ok(VoucherId::from_uuid(uuid_of(b)?)))
        .collect()
}

pub(crate) async fn post_linked(
    c: &mut SqliteConnection,
    actor: &Actor,
    id: VoucherId,
    input: &TradeInput,
) -> Result<(), AppError> {
    if input.pre_costs.is_empty() || !linked(c, id).await?.is_empty() {
        return Ok(());
    }
    for (f, p) in fees(c, input).await?.into_iter().zip(&input.pre_costs) {
        let shares: Vec<i64> = f
            .shares
            .iter()
            .zip(&input.lines)
            .filter(|(_, l)| stocked(l))
            .map(|(s, _)| *s)
            .collect();
        let what = p.description.trim();
        let cost = PurchaseCostInput {
            date: input.date,
            partner: p.partner.clone(),
            description: if what.is_empty() {
                "Phí trước thông quan".into()
            } else {
                what.to_owned()
            },
            amount: f.amount,
            invoice: None,
            vat_code: None,
            vat_amount: None,
            non_deductible: None,
            vat_reason: None,
            settlement: "credit".into(),
            settlement_account: None,
            allocate: p.allocate.clone().unwrap_or_default(),
            targets: vec![PurchaseCostTarget {
                voucher_id: id.to_string(),
                amount: None,
            }],
            memo: String::new(),
            currency: f.fx.as_ref().map(|x| x.code.clone()),
            exchange_rate: f.fx.as_ref().map(Fx::rate_text),
            rate_reason: p.rate_reason.clone(),
            original: f.fx.as_ref().and(p.original),
        };
        post_in_tx(c, actor, &cost, None, Some((id, &shares))).await?;
    }
    Ok(())
}

pub(crate) async fn drop_linked(
    c: &mut SqliteConnection,
    actor: &Actor,
    id: VoucherId,
    reason: &str,
) -> Result<(), AppError> {
    for v in linked(c, id).await?.into_iter().rev() {
        let why = StockCancelInput {
            reason: if reason.trim().is_empty() {
                "Theo chứng từ mua hàng".into()
            } else {
                reason.trim().to_owned()
            },
            date: None,
        };
        cancel_in_tx(c, actor, v, &why, true).await?;
    }
    Ok(())
}
