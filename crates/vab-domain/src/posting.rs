use crate::account::{Account, AccountingObject, ObjectRole, Side};
use crate::error::DomainError;
use crate::ids::{AccountId, ObjectId, PeriodId, VoucherId};
use crate::ledger::{EntryDraft, EntryKind, LedgerEntry, LedgerFx, LedgerLine};
use crate::money::{Currency, CurrencyCode, ForeignPart, Money, convert};
use crate::period::Period;
use crate::settings::AccountingSettings;
use crate::tax::{TaxRules, validate_voucher_tax};
use crate::voucher::{Voucher, VoucherLine};
use std::collections::HashMap;
use time::Date;

#[derive(Clone, Debug)]
pub struct AccountInfo {
    pub account: Account,
    pub has_active_children: bool,
}

mod balance;
pub use balance::{
    BookBalance, cash_fc, debt_side, fx_object, is_cash, owed_side, price_with_advances,
};

pub type BookKey = (AccountId, CurrencyCode, Option<ObjectId>);

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VoucherTypeRule {
    pub debit_prefixes: Vec<String>,
    pub credit_prefixes: Vec<String>,
}

pub const OBJECT_SPLIT_SOURCE: &str = "object_split";

#[derive(Clone, Debug)]
pub struct PostingContext {
    pub settings: AccountingSettings,
    pub accounts: HashMap<AccountId, AccountInfo>,
    pub objects: HashMap<ObjectId, AccountingObject>,
    pub currencies: HashMap<CurrencyCode, Currency>,
    pub period: Option<Period>,
    pub year_closed: bool,
    pub type_rule: Option<VoucherTypeRule>,
    pub book_balances: HashMap<BookKey, BookBalance>,
    pub plain_balances: HashMap<(AccountId, Option<ObjectId>), i64>,
    pub tax: TaxRules,
    pub fx_gain_account: Option<AccountId>,
    pub fx_loss_account: Option<AccountId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum ObjectCheck {
    Ok,
    MissingAllowed {
        object: Option<String>,
        role: Option<ObjectRole>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObjectRoleWarning {
    pub line: usize,
    pub account: String,
    pub object: Option<String>,
    pub role: Option<&'static str>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct PostingOptions {
    pub allow_missing_object_role: bool,
    pub allow_missing_original: bool,
}

impl PostingContext {
    fn postable(&self, id: AccountId) -> Result<&Account, DomainError> {
        let info = self
            .accounts
            .get(&id)
            .ok_or_else(|| DomainError::AccountNotPostable(format!("{id} (không tồn tại)")))?;
        if !info.account.active || info.has_active_children {
            return Err(DomainError::AccountNotPostable(
                info.account.code.to_string(),
            ));
        }
        Ok(&info.account)
    }

    fn object_ok(
        &self,
        acct: &Account,
        obj: Option<ObjectId>,
        allow_missing_role: bool,
    ) -> Result<ObjectCheck, DomainError> {
        let err = || DomainError::ObjectRequired(acct.code.to_string());
        match (acct.object_kind, obj) {
            (Some(kind), Some(o)) => {
                let info = self.objects.get(&o).ok_or_else(err)?;
                if !info.active {
                    return Err(err());
                }
                if info.satisfies(kind) {
                    return Ok(ObjectCheck::Ok);
                }
                let role = kind.as_role().expect("ObjectKind::Other luôn satisfies");
                if allow_missing_role {
                    Ok(ObjectCheck::MissingAllowed {
                        object: Some(info.code.clone()),
                        role: Some(role),
                    })
                } else {
                    Err(DomainError::ObjectRoleMissing {
                        account: acct.code.to_string(),
                        object: info.code.clone(),
                        role: role.label(),
                    })
                }
            }
            (Some(kind), None) => {
                if allow_missing_role {
                    Ok(ObjectCheck::MissingAllowed {
                        object: None,
                        role: kind.as_role(),
                    })
                } else {
                    Err(err())
                }
            }
            (None, Some(o)) => {
                if self.objects.get(&o).is_some_and(|x| x.active) {
                    Ok(ObjectCheck::Ok)
                } else {
                    Err(err())
                }
            }
            (None, None) => Ok(ObjectCheck::Ok),
        }
    }
}

pub fn check_period(ctx: &PostingContext, date: Date) -> Result<&Period, DomainError> {
    if date < ctx.settings.books_start_date {
        return Err(DomainError::PeriodClosed(format!(
            "ngày hạch toán {date} trước ngày bắt đầu hạch toán {}",
            ctx.settings.books_start_date
        )));
    }
    let p = ctx
        .period
        .as_ref()
        .filter(|p| p.contains(date))
        .ok_or_else(|| {
            DomainError::PeriodClosed(format!("không có kỳ kế toán chứa ngày {date}"))
        })?;
    if ctx.year_closed {
        return Err(DomainError::PeriodClosed(format!(
            "năm tài chính của ngày {date} đã khóa"
        )));
    }
    if p.is_locked_on(date) {
        return Err(DomainError::PeriodClosed(p.locked_message()));
    }
    Ok(p)
}

type PlainBalances = HashMap<(AccountId, Option<ObjectId>), i64>;

fn pays_down_dong(
    plain: &PlainBalances,
    a: &Account,
    object: Option<ObjectId>,
    side: Side,
    amount: i64,
) -> bool {
    let normal = debt_side(a);
    side != normal
        && balance::sign(normal) * plain.get(&(a.id, object)).copied().unwrap_or(0) >= amount
}

fn kept_per_object(balances: &HashMap<BookKey, BookBalance>, account: AccountId) -> bool {
    balances.iter().any(|((a, _, object), b)| {
        *a == account && object.is_some() && (b.fc_net != 0 || b.adv_fc != 0)
    })
}

fn check_fx_line(
    line: &VoucherLine,
    v: &Voucher,
    ctx: &PostingContext,
    d: &Account,
    c: &Account,
    plain: &PlainBalances,
) -> Result<(), DomainError> {
    let fe = DomainError::FxInvalid;
    match &line.amount.foreign {
        Some(f) => {
            if !ctx.settings.foreign_enabled {
                return Err(fe("dữ liệu chưa bật \"Có phát sinh ngoại tệ\"".into()));
            }
            let cur = ctx
                .currencies
                .get(&f.currency)
                .filter(|c| c.active)
                .ok_or_else(|| {
                    fe(format!(
                        "tiền tệ {} không tồn tại hoặc ngừng theo dõi",
                        f.currency
                    ))
                })?;
            if f.currency == ctx.settings.functional_currency {
                return Err(fe("nguyên tệ trùng đồng tiền hạch toán".into()));
            }
            if v.currency != Some(f.currency) {
                return Err(fe("tiền tệ của dòng khác tiền tệ của chứng từ".into()));
            }
            if !f.manual {
                let fn_minor = ctx
                    .currencies
                    .get(&ctx.settings.functional_currency)
                    .map(|c| c.minor_units)
                    .unwrap_or(0);
                let expect = convert(
                    f.original,
                    cur.minor_units,
                    fn_minor,
                    f.rate,
                    cur.conversion,
                )?;
                if expect != line.amount.amount {
                    return Err(fe(format!(
                        "số quy đổi {} không khớp nguyên tệ × tỷ giá ({expect})",
                        line.amount.amount
                    )));
                }
            }
        }
        None => {
            let amount = line.amount.amount.get();
            let needs = |a: &Account, object: Option<ObjectId>, side: Side| {
                a.track_fx
                    && if is_cash(a.code.as_str()) {
                        !v.cash_functional
                    } else {
                        !pays_down_dong(plain, a, object, side, amount)
                    }
            };
            if ctx.settings.foreign_enabled
                && v.currency.is_some()
                && (needs(d, line.debit_object, Side::Debit)
                    || needs(c, line.credit_object, Side::Credit))
            {
                return Err(fe(
                    "dòng vào tài khoản theo dõi nguyên tệ phải có nguyên tệ".into(),
                ));
            }
        }
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissingOriginal {
    pub line: usize,
    pub message: String,
}

fn fc_text(minor: u8, v: i64) -> String {
    let p = 10_i64.pow(u32::from(minor));
    let frac = v.abs() % p;
    if frac == 0 {
        format!("{}", v / p)
    } else {
        let f = format!("{frac:0width$}", width = usize::from(minor));
        format!("{},{}", v / p, f.trim_end_matches('0'))
    }
}

pub fn missing_originals(v: &Voucher, ctx: &PostingContext) -> Vec<MissingOriginal> {
    let mut out = Vec::new();
    if v.source == OBJECT_SPLIT_SOURCE {
        return out;
    }
    let mut plain = ctx.plain_balances.clone();
    for (i, line) in v.lines.iter().enumerate() {
        if line.amount.foreign.is_some() {
            continue;
        }
        let amount = line.amount.amount.get();
        for (id, object, side) in [
            (line.debit_account, line.debit_object, Side::Debit),
            (line.credit_account, line.credit_object, Side::Credit),
        ] {
            let Some(a) = ctx.accounts.get(&id).map(|i| &i.account) else {
                continue;
            };
            if !a.track_fx || is_cash(a.code.as_str()) {
                continue;
            }
            let normal = debt_side(a);
            let k = balance::sign(normal);
            let have = plain.entry((id, object)).or_insert(0);
            let owed = k * *have;
            *have += balance::sign(side) * amount;
            if side == normal || owed >= amount {
                continue;
            }
            let mut left: Vec<String> = ctx
                .book_balances
                .iter()
                .filter(|((acct, _, o), b)| *acct == id && *o == object && k * b.fc_net > 0)
                .map(|((_, cur, _), b)| {
                    let minor = ctx.currencies.get(cur).map_or(0, |c| c.minor_units);
                    format!("{} {cur}", fc_text(minor, k * b.fc_net))
                })
                .collect();
            if left.is_empty() {
                continue;
            }
            left.sort();
            let of = if object.is_some() {
                " của đối tượng này"
            } else {
                ""
            };
            out.push(MissingOriginal {
                line: i + 1,
                message: format!(
                    "TK {}{of} đang còn {}; chọn loại tiền đó cho chứng từ và nhập số nguyên tệ được trừ nợ.",
                    a.code,
                    left.join(", ")
                ),
            });
        }
    }
    out
}

pub fn dong_debts_paid_in_foreign(v: &Voucher, ctx: &PostingContext) -> Vec<MissingOriginal> {
    let mut out = Vec::new();
    if v.source == OBJECT_SPLIT_SOURCE {
        return out;
    }
    let mut used: HashMap<BookKey, i64> = HashMap::new();
    for (i, line) in v.lines.iter().enumerate() {
        let Some(f) = &line.amount.foreign else {
            continue;
        };
        for (id, object, side) in [
            (line.debit_account, line.debit_object, Side::Debit),
            (line.credit_account, line.credit_object, Side::Credit),
        ] {
            let Some(a) = ctx.accounts.get(&id).map(|i| &i.account) else {
                continue;
            };
            let normal = debt_side(a);
            if !a.track_fx || is_cash(a.code.as_str()) || side == normal {
                continue;
            }
            let k = balance::sign(normal);
            let dong: i64 = ctx
                .plain_balances
                .iter()
                .filter(|((acct, o), _)| *acct == id && (object.is_none() || *o == object))
                .map(|(_, v)| (k * *v).max(0))
                .sum();
            if dong == 0 {
                continue;
            }
            let foreign: i64 = ctx
                .book_balances
                .iter()
                .filter(|((acct, cur, o), _)| {
                    *acct == id && *cur == f.currency && (object.is_none() || *o == object)
                })
                .map(|(_, b)| (k * b.fc_net).max(0))
                .sum();
            let paid = used.entry((id, f.currency, object)).or_insert(0);
            *paid = paid.saturating_add(f.original.get());
            if *paid <= foreign {
                continue;
            }
            let of = if object.is_some() {
                " của đối tượng này"
            } else {
                ""
            };
            out.push(MissingOriginal {
                line: i + 1,
                message: format!(
                    "TK {}{of} còn {} đồng ghi bằng đồng, không có nguyên tệ. Trả bằng {} thì số dư đồng và nguyên tệ sẽ lệch nhau: hãy kiểm tra, phần nợ bằng đồng nên trả bằng chứng từ VND.",
                    a.code, dong, f.currency
                ),
            });
        }
    }
    out
}

fn check_cash_functional(v: &Voucher, ctx: &PostingContext) -> Result<(), DomainError> {
    if !v.cash_functional {
        return Ok(());
    }
    let cash = |id: AccountId| {
        ctx.accounts
            .get(&id)
            .is_some_and(|i| is_cash(i.account.code.as_str()))
    };
    if v.currency.is_none()
        || !v
            .lines
            .iter()
            .any(|l| cash(l.debit_account) || cash(l.credit_account))
    {
        return Err(DomainError::FxInvalid(
            "\"Thu, trả bằng tiền đồng\" chỉ dùng cho chứng từ ngoại tệ có tài khoản tiền".into(),
        ));
    }
    Ok(())
}

pub fn build_entry(
    v: &Voucher,
    ctx: &PostingContext,
    kind: EntryKind,
    source: &str,
    source_key: &str,
) -> Result<EntryDraft, DomainError> {
    build_entry_with(v, ctx, kind, source, source_key, PostingOptions::default()).map(|(d, _)| d)
}

pub fn build_entry_with(
    v: &Voucher,
    ctx: &PostingContext,
    kind: EntryKind,
    source: &str,
    source_key: &str,
    opts: PostingOptions,
) -> Result<(EntryDraft, Vec<ObjectRoleWarning>), DomainError> {
    if v.lines.is_empty() {
        return Err(DomainError::InvalidLine(
            "chứng từ phải có ít nhất một dòng".into(),
        ));
    }
    let period = check_period(ctx, v.posting_date)?;
    if kind == EntryKind::Normal {
        validate_voucher_tax(
            v,
            &|id| ctx.accounts.get(&id).map(|i| i.account.code.to_string()),
            &ctx.tax,
        )?;
    }

    check_cash_functional(v, ctx)?;
    if kind == EntryKind::Normal
        && !opts.allow_missing_original
        && let Some(m) = missing_originals(v, ctx).into_iter().next()
    {
        return Err(DomainError::FxOriginalRequired(format!(
            "dòng {}: {}",
            m.line, m.message
        )));
    }

    let mut bal: HashMap<BookKey, BookBalance> = ctx.book_balances.clone();
    let mut plain: PlainBalances = ctx.plain_balances.clone();
    let mut lines: Vec<LedgerLine> = Vec::with_capacity(v.lines.len() * 2);
    let mut warnings: Vec<ObjectRoleWarning> = Vec::new();

    for (i, line) in v.lines.iter().enumerate() {
        let n = i + 1;
        let split = v.source == OBJECT_SPLIT_SOURCE && line.debit_object != line.credit_object;
        if line.debit_account == line.credit_account && !split {
            return Err(DomainError::InvalidLine(format!(
                "dòng {n}: tài khoản Nợ trùng tài khoản Có"
            )));
        }
        let d = ctx.postable(line.debit_account)?;
        let c = ctx.postable(line.credit_account)?;
        if let ObjectCheck::MissingAllowed { object, role } =
            ctx.object_ok(d, line.debit_object, opts.allow_missing_object_role)?
        {
            warnings.push(ObjectRoleWarning {
                line: n,
                account: d.code.to_string(),
                object,
                role: role.map(ObjectRole::label),
            });
        }
        if let ObjectCheck::MissingAllowed { object, role } =
            ctx.object_ok(c, line.credit_object, opts.allow_missing_object_role)?
        {
            warnings.push(ObjectRoleWarning {
                line: n,
                account: c.code.to_string(),
                object,
                role: role.map(ObjectRole::label),
            });
        }
        if kind == EntryKind::Normal
            && let Some(rule) = &ctx.type_rule
        {
            let hit = |prefixes: &[String], code: &str| {
                prefixes.is_empty() || prefixes.iter().any(|p| code.starts_with(p.as_str()))
            };
            if !hit(&rule.debit_prefixes, d.code.as_str())
                || !hit(&rule.credit_prefixes, c.code.as_str())
            {
                return Err(DomainError::VoucherTypeMismatch(format!(
                    "dòng {n}: Nợ {} / Có {} không hợp với loại {}",
                    d.code, c.code, v.voucher_type
                )));
            }
        }
        check_fx_line(line, v, ctx, d, c, &plain)?;

        for (a, object) in [(d, line.debit_object), (c, line.credit_object)] {
            if line.amount.foreign.is_some()
                && a.track_fx
                && object.is_none()
                && owed_side(a).is_some()
                && !opts.allow_missing_object_role
            {
                return Err(DomainError::ObjectRequired(a.code.to_string()));
            }
        }

        for (a, object, side) in [
            (d, line.debit_object, Side::Debit),
            (c, line.credit_object, Side::Credit),
        ] {
            if kind != EntryKind::Normal
                || v.source == OBJECT_SPLIT_SOURCE
                || opts.allow_missing_object_role
                || object.is_some()
                || !a.track_fx
                || is_cash(a.code.as_str())
                || !kept_per_object(&ctx.book_balances, a.id)
            {
                continue;
            }
            let old = match &line.amount.foreign {
                Some(f) => bal
                    .get(&(a.id, f.currency, None))
                    .is_some_and(|b| b.pool(owed_side(a), side).1 >= f.original.get()),
                None => pays_down_dong(&plain, a, None, side, line.amount.amount.get()),
            };
            if !old {
                return Err(DomainError::FxObjectRequired(a.code.to_string()));
            }
        }
        if line.amount.foreign.is_none() {
            for (a, object, side) in [
                (d, line.debit_object, Side::Debit),
                (c, line.credit_object, Side::Credit),
            ] {
                if a.track_fx && !is_cash(a.code.as_str()) {
                    *plain.entry((a.id, object)).or_insert(0) +=
                        balance::sign(side) * line.amount.amount.get();
                }
            }
        }

        let mut totals = [0_i64; 2];
        for (acct, object, side, contra) in [
            (d, line.debit_object, Side::Debit, c.id),
            (c, line.credit_object, Side::Credit, d.id),
        ] {
            let slices = balance::side_slices(
                &mut bal,
                acct,
                object,
                side,
                line,
                ctx.settings.book_rate,
                v.cash_functional,
            )?;
            for (amount, fx) in slices {
                let t = &mut totals[usize::from(side == Side::Credit)];
                *t = t.checked_add(amount.get()).ok_or(DomainError::Overflow)?;
                lines.push(LedgerLine {
                    line_no: 0,
                    account_id: acct.id,
                    side,
                    amount,
                    contra_account_id: Some(contra),
                    object_id: object,
                    memo: line.memo.clone(),
                    fx,
                    dims: line.dims,
                });
            }
        }
        let [d_amt, c_amt] = totals;
        if d_amt != c_amt {
            let (gain, diff) = if d_amt > c_amt {
                (true, d_amt - c_amt)
            } else {
                (false, c_amt - d_amt)
            };
            let (acct, side, contra) = if gain {
                (ctx.fx_gain_account, Side::Credit, d.id)
            } else {
                (ctx.fx_loss_account, Side::Debit, c.id)
            };
            let acct = acct.ok_or_else(|| {
                DomainError::FxInvalid("chưa khai báo tài khoản chênh lệch tỷ giá (515/635); đã mở tài khoản chi tiết thì khai ở Tài khoản ngầm định".into())
            })?;
            lines.push(LedgerLine {
                line_no: 0,
                account_id: acct,
                side,
                amount: Money::line_amount(diff)?,
                contra_account_id: Some(contra),
                object_id: None,
                memo: "Chênh lệch tỷ giá thực hiện".into(),
                fx: None,
                dims: line.dims,
            });
        }
    }
    for (i, l) in lines.iter_mut().enumerate() {
        l.line_no = i32::try_from(i + 1).map_err(|_| DomainError::Overflow)?;
    }
    let draft = EntryDraft {
        kind,
        voucher_id: Some(v.id),
        voucher_no: Some(v.voucher_no.to_string()),
        period_id: period.id,
        posting_date: v.posting_date,
        source: source.to_owned(),
        source_key: source_key.to_owned(),
        reverses: None,
        lines,
    };
    draft.check_balanced()?;
    Ok((draft, warnings))
}

pub fn build_reversal(
    orig: &LedgerEntry,
    voucher_id: Option<VoucherId>,
    voucher_no: Option<String>,
    period_id: PeriodId,
    date: Date,
    source: &str,
    source_key: &str,
) -> EntryDraft {
    let lines = orig
        .draft
        .lines
        .iter()
        .map(|l| LedgerLine {
            side: l.side.opposite(),
            ..l.clone()
        })
        .collect();
    EntryDraft {
        kind: EntryKind::Reversal,
        voucher_id,
        voucher_no,
        period_id,
        posting_date: date,
        source: source.to_owned(),
        source_key: source_key.to_owned(),
        reverses: Some(orig.id),
        lines,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpeningLine {
    pub account_id: AccountId,
    pub side: Side,
    pub amount: Money,
    pub object_id: Option<ObjectId>,
    pub foreign: Option<ForeignPart>,
    pub memo: String,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct OpeningOptions {
    pub allow_missing_object: bool,
}

pub fn build_opening(
    lines: &[OpeningLine],
    ctx: &PostingContext,
    source_key: &str,
) -> Result<EntryDraft, DomainError> {
    build_opening_with(lines, ctx, source_key, OpeningOptions::default())
}

pub fn build_opening_with(
    lines: &[OpeningLine],
    ctx: &PostingContext,
    source_key: &str,
    opts: OpeningOptions,
) -> Result<EntryDraft, DomainError> {
    if lines.is_empty() {
        return Err(DomainError::InvalidLine("chưa có số dư đầu kỳ".into()));
    }
    let date = ctx.settings.books_start_date;
    let period = check_period(ctx, date)?;
    let mut out = Vec::with_capacity(lines.len());
    for (i, l) in lines.iter().enumerate() {
        let a = ctx.postable(l.account_id)?;
        if !(opts.allow_missing_object && l.object_id.is_none()) {
            ctx.object_ok(a, l.object_id, false)?;
        }
        if l.foreign.is_some() && l.object_id.is_none() && a.track_fx && owed_side(a).is_some() {
            return Err(DomainError::ObjectRequired(a.code.to_string()));
        }
        let fx = match (&l.foreign, a.track_fx) {
            (Some(f), true) => {
                if !ctx.settings.foreign_enabled
                    || !ctx.currencies.get(&f.currency).is_some_and(|c| c.active)
                    || f.currency == ctx.settings.functional_currency
                {
                    return Err(DomainError::FxInvalid(format!(
                        "dòng {}: nguyên tệ không hợp lệ",
                        i + 1
                    )));
                }
                Some(LedgerFx {
                    currency: f.currency,
                    original: f.original.get(),
                    rate: Some(f.rate),
                })
            }
            (Some(_), false) => {
                return Err(DomainError::FxInvalid(format!(
                    "dòng {}: tài khoản {} không theo dõi nguyên tệ",
                    i + 1,
                    a.code
                )));
            }
            (None, _) => None,
        };
        out.push(LedgerLine {
            line_no: i32::try_from(i + 1).map_err(|_| DomainError::Overflow)?,
            account_id: a.id,
            side: l.side,
            amount: l.amount,
            contra_account_id: None,
            object_id: l.object_id,
            memo: l.memo.clone(),
            fx,
            dims: crate::dims::Dims::default(),
        });
    }
    let draft = EntryDraft {
        kind: EntryKind::Opening,
        voucher_id: None,
        voucher_no: None,
        period_id: period.id,
        posting_date: date,
        source: "opening".into(),
        source_key: source_key.to_owned(),
        reverses: None,
        lines: out,
    };
    draft.check_balanced()?;
    Ok(draft)
}

#[cfg(test)]
pub(crate) mod tests;
