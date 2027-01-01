use super::*;
use crate::posting::context_for;
use vab_domain::CurrencyCode;
use vab_domain::posting::{fx_object, owed_side};

pub(super) type Priced = Vec<(usize, i64)>;

pub(super) async fn leave_to_engine(
    c: &mut SqliteConnection,
    kind: Kind,
    date: Date,
    currency: &str,
    partner: ObjectId,
    settle: &str,
    lines: &mut [VoucherLineInput],
) -> Result<Priced, AppError> {
    let mut out = Priced::new();
    let ctx = context_for(c, date, Some("PKT")).await?;
    let code = |c: &str| {
        ctx.accounts
            .values()
            .find(|a| a.account.code.to_string() == c)
    };
    let Some(acct) = code(settle).map(|i| &i.account) else {
        return Ok(out);
    };
    let Some(owed) = owed_side(acct).filter(|_| acct.track_fx) else {
        return Ok(out);
    };
    let cur = CurrencyCode::new(currency)?;
    let mut left = ctx
        .book_balances
        .get(&(acct.id, cur, fx_object(acct, Some(partner))))
        .map_or(0, |b| b.pool(Some(owed), owed).1);
    for (idx, l) in lines.iter_mut().enumerate() {
        if left <= 0 {
            break;
        }
        let (mine, other) = match kind {
            Kind::Sale => (&l.debit_code, &l.credit_code),
            Kind::Purchase => (&l.credit_code, &l.debit_code),
        };
        if mine.as_deref() != Some(settle) {
            continue;
        }
        let Some(other) = other.as_deref() else {
            continue;
        };
        if other.starts_with("133")
            || other.starts_with("333")
            || code(other).is_some_and(|a| a.account.track_fx)
        {
            continue;
        }
        let take = l.original.unwrap_or(0).min(left);
        left -= take;
        if l.tax.as_ref().is_some_and(|t| t.role == TaxRole::Vat) {
            continue;
        }
        if take > 0
            && let Some(vnd) = l.amount.take()
        {
            out.push((idx, vnd));
        }
    }
    let groups: Vec<String> = out
        .iter()
        .filter_map(|(i, _)| lines[*i].tax.as_ref().map(|t| t.group.clone()))
        .collect();
    for t in lines.iter_mut().filter_map(|l| l.tax.as_mut()) {
        if t.role == TaxRole::Vat && groups.contains(&t.group) {
            t.manual = true;
        }
    }
    Ok(out)
}
