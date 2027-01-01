use super::{BookKey, PostingContext};
use crate::account::{Account, AccountKind, BalanceNature, Side};
use crate::error::DomainError;
use crate::ids::ObjectId;
use crate::ledger::LedgerFx;
use crate::money::{CurrencyCode, ForeignPart, Money, convert, mul_div_round};
use crate::settings::BookRateMethod;
use crate::voucher::VoucherLine;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BookBalance {
    pub conv_net: i64,
    pub fc_net: i64,
    pub adv_conv: i64,
    pub adv_fc: i64,
}

pub fn is_cash(code: &str) -> bool {
    ["111", "112", "113"].iter().any(|p| code.starts_with(p))
}

pub fn fx_object(a: &Account, o: Option<ObjectId>) -> Option<ObjectId> {
    if is_cash(a.code.as_str()) { None } else { o }
}

pub fn owed_side(a: &Account) -> Option<Side> {
    (a.nature == BalanceNature::Both).then(|| debt_side(a))
}

pub fn debt_side(a: &Account) -> Side {
    if a.kind == AccountKind::Asset {
        Side::Debit
    } else {
        Side::Credit
    }
}

pub(super) fn sign(s: Side) -> i64 {
    match s {
        Side::Debit => 1,
        Side::Credit => -1,
    }
}

fn add(a: i64, b: i64) -> Result<i64, DomainError> {
    a.checked_add(b).ok_or(DomainError::Overflow)
}

impl BookBalance {
    pub fn apply(
        &mut self,
        owed: Option<Side>,
        opening: bool,
        side: Side,
        conv: i64,
        fc: i64,
    ) -> Result<(), DomainError> {
        let k = sign(side);
        let Some(os) = owed else {
            self.conv_net = add(self.conv_net, k * conv)?;
            self.fc_net = add(self.fc_net, k * fc)?;
            return Ok(());
        };
        if fc == 0 {
            self.conv_net = add(self.conv_net, k * conv)?;
            return Ok(());
        }
        let s = sign(os);
        let (adv, debt) = if opening {
            if side == os {
                ((0, 0), (conv, fc))
            } else {
                ((conv, fc), (0, 0))
            }
        } else {
            let increasing = side == os;
            let available = if increasing {
                (-s * self.adv_fc).max(0)
            } else {
                (s * self.fc_net).max(0)
            };
            let take = fc.min(available);
            let part = if take == fc {
                conv
            } else {
                mul_div_round(conv, take, fc)?
            };
            let (first, rest) = ((part, take), (conv - part, fc - take));
            if increasing {
                (first, rest)
            } else {
                (rest, first)
            }
        };
        self.adv_conv = add(self.adv_conv, k * adv.0)?;
        self.adv_fc = add(self.adv_fc, k * adv.1)?;
        self.conv_net = add(self.conv_net, k * debt.0)?;
        self.fc_net = add(self.fc_net, k * debt.1)?;
        if self.adv_fc == 0 && self.adv_conv != 0 {
            self.conv_net = add(self.conv_net, self.adv_conv)?;
            self.adv_conv = 0;
        }
        Ok(())
    }

    pub fn pool(&self, owed: Option<Side>, side: Side) -> (i64, i64) {
        let (conv, fc) = match owed {
            Some(os) if side == os => (self.adv_conv, self.adv_fc),
            _ => (self.conv_net, self.fc_net),
        };
        (conv, (-sign(side) * fc).max(0))
    }
}

pub(super) type Slice = (Money, Option<LedgerFx>);

pub(super) fn side_slices(
    bal: &mut HashMap<BookKey, BookBalance>,
    acct: &Account,
    object: Option<ObjectId>,
    side: Side,
    line: &VoucherLine,
    method: BookRateMethod,
    cash_functional: bool,
) -> Result<Vec<Slice>, DomainError> {
    let amount = line.amount.amount;
    let cash = is_cash(acct.code.as_str());
    let Some(f) = line
        .amount
        .foreign
        .as_ref()
        .filter(|_| acct.track_fx && !(cash_functional && cash))
    else {
        return Ok(vec![(amount, None)]);
    };
    let owed = owed_side(acct);
    let b = bal
        .entry((acct.id, f.currency, fx_object(acct, object)))
        .or_default();
    let orig = f.original.get();
    let (pool_conv, available) = b.pool(owed, side);
    let take = if !cash {
        orig.min(available)
    } else if orig <= available && method == BookRateMethod::WeightedAverage {
        orig
    } else {
        0
    };
    let fx = |original: i64| {
        Some(LedgerFx {
            currency: f.currency,
            original,
            rate: Some(f.rate),
        })
    };
    let mut slices = Vec::with_capacity(2);
    if take > 0 {
        let book = mul_div_round(pool_conv.abs(), take, available)?;
        if let Ok(book) = Money::line_amount(book) {
            if take == orig {
                slices.push((book, fx(orig)));
            } else {
                let rest = if f.advance {
                    amount.get() - book.get()
                } else {
                    mul_div_round(amount.get(), orig - take, orig)?
                };
                if let Ok(rest) = Money::line_amount(rest) {
                    slices.push((book, fx(take)));
                    slices.push((rest, fx(orig - take)));
                }
            }
        }
    }
    if slices.is_empty() {
        slices.push((amount, fx(orig)));
    }
    for (m, part) in &slices {
        b.apply(
            owed,
            false,
            side,
            m.get(),
            part.as_ref().map_or(0, |p| p.original),
        )?;
    }
    Ok(slices)
}

fn advance_priced(d: &Account, c: &Account) -> Option<Side> {
    let other_ok = |a: &Account| {
        !a.track_fx && !a.code.as_str().starts_with("133") && !a.code.as_str().starts_with("333")
    };
    if owed_side(d) == Some(Side::Debit) && d.track_fx && other_ok(c) {
        Some(Side::Debit)
    } else if owed_side(c) == Some(Side::Credit) && c.track_fx && other_ok(d) {
        Some(Side::Credit)
    } else {
        None
    }
}

pub fn price_with_advances(
    lines: &mut [VoucherLine],
    auto: &[bool],
    cash_functional: bool,
    ctx: &PostingContext,
) -> Result<(), DomainError> {
    let mut bal = ctx.book_balances.clone();
    let functional_minor = ctx
        .currencies
        .get(&ctx.settings.functional_currency)
        .map_or(0, |c| c.minor_units);
    for (i, line) in lines.iter_mut().enumerate() {
        let (Some(d), Some(c)) = (
            ctx.accounts.get(&line.debit_account),
            ctx.accounts.get(&line.credit_account),
        ) else {
            continue;
        };
        let (d, c) = (&d.account, &c.account);
        if auto.get(i).copied().unwrap_or(false)
            && let Some(side) = advance_priced(d, c)
            && let Some(f) = line.amount.foreign.clone()
            && let Some(cur) = ctx.currencies.get(&f.currency)
        {
            let (acct, object) = if side == Side::Debit {
                (d, line.debit_object)
            } else {
                (c, line.credit_object)
            };
            let balance = bal
                .get(&(acct.id, f.currency, fx_object(acct, object)))
                .copied()
                .unwrap_or_default();
            let (pool_conv, available) = balance.pool(owed_side(acct), side);
            let take = f.original.get().min(available);
            let at_rate = |original: i64| -> Result<i64, DomainError> {
                if original == 0 {
                    return Ok(0);
                }
                Ok(convert(
                    Money::line_amount(original)?,
                    cur.minor_units,
                    functional_minor,
                    f.rate,
                    cur.conversion,
                )?
                .get())
            };
            let book = if take > 0 {
                mul_div_round(pool_conv.abs(), take, available)?
            } else {
                0
            };
            let amount = Money::line_amount(add(book, at_rate(f.original.get() - take)?)?)?;
            let plain = at_rate(f.original.get())?;
            line.amount.amount = amount;
            line.amount.foreign = Some(ForeignPart {
                manual: amount.get() != plain,
                advance: true,
                ..f
            });
        }
        for (acct, object, side) in [
            (d, line.debit_object, Side::Debit),
            (c, line.credit_object, Side::Credit),
        ] {
            side_slices(
                &mut bal,
                acct,
                object,
                side,
                line,
                ctx.settings.book_rate,
                cash_functional,
            )?;
        }
    }
    Ok(())
}

pub fn cash_fc(
    ctx: &PostingContext,
    account: crate::ids::AccountId,
    currency: CurrencyCode,
) -> i64 {
    ctx.book_balances
        .get(&(account, currency, None))
        .map_or(0, |b| b.fc_net)
}
