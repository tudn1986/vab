use crate::account::Side;
use crate::ids::*;
use crate::ledger::{EntryDraft, EntryKind, LedgerEntry};
use crate::money::{CurrencyCode, ExchangeRate, LineAmount, Money};
use crate::posting::tests::{Fixture, fixture, vnd_line, voucher};
use crate::posting::{build_entry, build_reversal};
use crate::voucher::VoucherLine;
use proptest::prelude::*;
use std::collections::HashMap;
use time::OffsetDateTime;
use time::macros::date;

fn accounts(f: &Fixture) -> [AccountId; 6] {
    [f.a111, f.a1121, f.a131, f.a511, f.a515, f.a635]
}

fn line_of(f: &Fixture, (i, j, amount): (usize, usize, i64)) -> VoucherLine {
    let accts = accounts(f);
    let (d, c) = (accts[i], accts[(i + 1 + j % 5) % 6]);
    let mut l = vnd_line(d, c, amount);
    if d == f.a131 {
        l.debit_object = Some(f.customer);
    }
    if c == f.a131 {
        l.credit_object = Some(f.customer);
    }
    l
}

fn line_strategy() -> impl Strategy<Value = (usize, usize, i64)> {
    (0usize..6, 0usize..5, 1i64..=1_000_000_000_000)
}

fn sums(d: &EntryDraft) -> (i64, i64) {
    d.totals()
}

fn signed_by_account(drafts: &[&EntryDraft]) -> HashMap<AccountId, i64> {
    let mut m: HashMap<AccountId, i64> = HashMap::new();
    for d in drafts {
        for l in &d.lines {
            *m.entry(l.account_id).or_default() += if l.side == Side::Debit {
                l.amount.get()
            } else {
                -l.amount.get()
            };
        }
    }
    m
}

fn entry_of(f: &Fixture, draft: EntryDraft) -> LedgerEntry {
    LedgerEntry {
        id: LedgerEntryId::new(),
        entry_no: 1,
        draft,
        voided: false,
        posted_by: f.user,
        posted_at: OffsetDateTime::UNIX_EPOCH,
    }
}

proptest! {
    #[test]
    fn valid_vouchers_always_balance(lines in proptest::collection::vec(line_strategy(), 1..8)) {
        let f = fixture();
        let v = voucher(&f, "PKT", lines.iter().map(|x| line_of(&f, *x)).collect());
        let draft = build_entry(&v, &f.ctx, EntryKind::Normal, "voucher", "k").unwrap();
        let (d, c) = sums(&draft);
        prop_assert_eq!(d, c);
        prop_assert!(d > 0);
    }

    #[test]
    fn entry_plus_reversal_is_zero_everywhere(lines in proptest::collection::vec(line_strategy(), 1..8)) {
        let f = fixture();
        let v = voucher(&f, "PKT", lines.iter().map(|x| line_of(&f, *x)).collect());
        let draft = build_entry(&v, &f.ctx, EntryKind::Normal, "voucher", "k").unwrap();
        let e = entry_of(&f, draft.clone());
        let rev = build_reversal(&e, None, None, e.draft.period_id, date!(2026 - 03 - 31), "reverse", "r");
        for (acct, net) in signed_by_account(&[&draft, &rev]) {
            prop_assert_eq!(net, 0, "account {} not zero", acct);
        }
    }

    #[test]
    fn any_sequence_has_equal_debit_and_credit(seq in proptest::collection::vec(proptest::collection::vec(line_strategy(), 1..5), 1..6)) {
        let f = fixture();
        let drafts: Vec<EntryDraft> = seq
            .iter()
            .map(|lines| {
                let v = voucher(&f, "PKT", lines.iter().map(|x| line_of(&f, *x)).collect());
                build_entry(&v, &f.ctx, EntryKind::Normal, "voucher", "k").unwrap()
            })
            .collect();
        let refs: Vec<&EntryDraft> = drafts.iter().collect();
        let net: i64 = signed_by_account(&refs).values().sum();
        prop_assert_eq!(net, 0);
        let (d, c) = drafts.iter().map(sums).fold((0, 0), |a, x| (a.0 + x.0, a.1 + x.1));
        prop_assert_eq!(d, c);
    }

    #[test]
    fn foreign_sequences_keep_original_sums_and_balance(steps in proptest::collection::vec((any::<bool>(), 1i64..=500_000, 20_000u32..30_000), 1..8)) {
        let mut f = fixture();
        let usd = CurrencyCode::new("USD").unwrap();
        let cur = f.ctx.currencies[&usd].clone();
        let mut total_fc_on_131: i64 = 0;
        let mut all_debit = 0i64;
        let mut all_credit = 0i64;
        for (collect, cents, rate) in steps {
            let rate = ExchangeRate::parse(&rate.to_string()).unwrap();
            let amount = LineAmount::from_foreign(Money::line_amount(cents).unwrap(), &cur, 0, rate).unwrap();
            let (d, c) = if collect { (f.a1121, f.a131) } else { (f.a131, f.a511) };
            let mut l = vnd_line(d, c, 1);
            l.amount = amount;
            if d == f.a131 { l.debit_object = Some(f.customer); }
            if c == f.a131 { l.credit_object = Some(f.customer); }
            let mut v = voucher(&f, "PKT", vec![l]);
            v.currency = Some(usd);
            v.exchange_rate = Some(rate);
            let draft = build_entry(&v, &f.ctx, EntryKind::Normal, "voucher", "k").unwrap();
            let (dd, cc) = sums(&draft);
            prop_assert_eq!(dd, cc);
            all_debit += dd;
            all_credit += cc;
            for l in &draft.lines {
                if let Some(fx) = &l.fx {
                    let info = &f.ctx.accounts[&l.account_id].account;
                    let key = (l.account_id, fx.currency, info.object_kind.and(l.object_id));
                    let b = f.ctx.book_balances.entry(key).or_default();
                    let s = if l.side == Side::Debit { 1 } else { -1 };
                    b.conv_net += s * l.amount.get();
                    b.fc_net += s * fx.original;
                    if l.account_id == f.a131 { total_fc_on_131 += s * fx.original; }
                }
            }
        }
        let on_131: i64 = f.ctx.book_balances.iter().filter(|(k, _)| k.0 == f.a131).map(|(_, b)| b.fc_net).sum();
        prop_assert_eq!(on_131, total_fc_on_131);
        prop_assert_eq!(all_debit, all_credit);
    }
}
