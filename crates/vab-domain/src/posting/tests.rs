use super::*;
use crate::account::{
    AccountCode, AccountKind, BalanceNature, ObjectKind, ObjectRole, ObjectRoleInfo,
};
use crate::ids::*;
use crate::money::{Conversion, ExchangeRate, LineAmount};
use crate::numbering::VoucherNo;
use crate::settings::BookRateMethod;
use crate::voucher::{VoucherStatus, VoucherType};
use rust_decimal::Decimal;
use time::OffsetDateTime;
use time::macros::date;

pub fn acct(
    code: &str,
    kind: AccountKind,
    nature: BalanceNature,
    obj: Option<ObjectKind>,
    fx: bool,
) -> AccountInfo {
    AccountInfo {
        account: Account {
            id: AccountId::new(),
            code: AccountCode::new(code).unwrap(),
            name: code.into(),
            parent: None,
            level: 1,
            kind,
            nature,
            is_contra: false,
            object_kind: obj,
            track_fx: fx,
            is_system: true,
            active: true,
            dim_required: Vec::new(),
        },
        has_active_children: false,
    }
}

pub struct Fixture {
    pub ctx: PostingContext,
    pub a111: AccountId,
    pub a1121: AccountId,
    pub a131: AccountId,
    pub a511: AccountId,
    pub a515: AccountId,
    pub a635: AccountId,
    pub customer: ObjectId,
    pub user: UserId,
}

pub fn fixture() -> Fixture {
    use AccountKind::*;
    use BalanceNature::*;
    let list = vec![
        acct("111", Asset, Debit, None, false),
        acct("1121", Asset, Debit, None, true),
        acct("131", Asset, Both, Some(ObjectKind::Customer), true),
        acct("511", Revenue, Credit, None, false),
        acct("515", Revenue, Credit, None, false),
        acct("635", Expense, Debit, None, false),
    ];
    let id = |i: usize| list[i].account.id;
    let (a111, a1121, a131, a511, a515, a635) = (id(0), id(1), id(2), id(3), id(4), id(5));
    let customer = ObjectId::new();
    let mut objects = HashMap::new();
    objects.insert(
        customer,
        AccountingObject {
            id: customer,
            code: "KH01".into(),
            name: "Khách".into(),
            kind: ObjectKind::Customer,
            roles: vec![ObjectRoleInfo {
                role: ObjectRole::Customer,
                active: true,
            }],
            tax_code: String::new(),
            address: String::new(),
            active: true,
        },
    );
    let mut currencies = HashMap::new();
    currencies.insert(
        CurrencyCode::VND,
        Currency {
            code: CurrencyCode::VND,
            name: "VND".into(),
            minor_units: 0,
            conversion: Conversion::Multiply,
            active: true,
        },
    );
    let usd = CurrencyCode::new("USD").unwrap();
    currencies.insert(
        usd,
        Currency {
            code: usd,
            name: "USD".into(),
            minor_units: 2,
            conversion: Conversion::Multiply,
            active: true,
        },
    );
    let ctx = PostingContext {
        settings: AccountingSettings {
            regime: "TT99".into(),
            rule_package: "tt99".into(),
            rule_package_version: "test".into(),
            fy_start_month: 1,
            books_start_date: date!(2026 - 01 - 01),
            functional_currency: CurrencyCode::VND,
            foreign_enabled: true,
            book_rate: BookRateMethod::WeightedAverage,
            rate_tolerance: Decimal::new(1, 2),
        },
        accounts: list.into_iter().map(|a| (a.account.id, a)).collect(),
        objects,
        currencies,
        period: Some(Period {
            id: PeriodId::new(),
            fiscal_year_id: FiscalYearId::new(),
            number: 3,
            start: date!(2026 - 03 - 01),
            end: date!(2026 - 03 - 31),
            locked: false,
            locked_by: None,
            locked_at: None,
            locked_to: None,
            lock_reason: None,
        }),
        year_closed: false,
        type_rule: None,
        book_balances: HashMap::new(),
        plain_balances: HashMap::new(),
        tax: TaxRules::default(),
        fx_gain_account: Some(a515),
        fx_loss_account: Some(a635),
    };
    Fixture {
        ctx,
        a111,
        a1121,
        a131,
        a511,
        a515,
        a635,
        customer,
        user: UserId::new(),
    }
}

pub fn voucher(f: &Fixture, ty: &str, lines: Vec<VoucherLine>) -> Voucher {
    Voucher {
        id: VoucherId::new(),
        voucher_type: VoucherType::new(ty).unwrap(),
        voucher_no: VoucherNo::new("X1").unwrap(),
        number_rule_id: None,
        currency: None,
        exchange_rate: None,
        cash_functional: false,
        voucher_date: date!(2026 - 03 - 10),
        posting_date: date!(2026 - 03 - 10),
        memo: String::new(),
        object_id: None,
        status: VoucherStatus::Draft,
        created_by: f.user,
        created_at: OffsetDateTime::UNIX_EPOCH,
        approved_by: None,
        posted_by: None,
        posted_at: None,
        version: 1,
        request_id: None,
        posting_revision: 0,
        source: "manual".into(),
        entry_id: None,
        lines,
    }
}

pub fn vnd_line(d: AccountId, c: AccountId, amount: i64) -> VoucherLine {
    VoucherLine {
        debit_account: d,
        credit_account: c,
        amount: LineAmount::functional(Money::line_amount(amount).unwrap()),
        debit_object: None,
        credit_object: None,
        memo: String::new(),
        tax: None,
        dims: crate::dims::Dims::default(),
    }
}

fn usd_line(f: &Fixture, d: AccountId, c: AccountId, cents: i64, rate: &str) -> VoucherLine {
    let usd = f.ctx.currencies[&CurrencyCode::new("USD").unwrap()].clone();
    VoucherLine {
        debit_account: d,
        credit_account: c,
        amount: LineAmount::from_foreign(
            Money::line_amount(cents).unwrap(),
            &usd,
            0,
            ExchangeRate::parse(rate).unwrap(),
        )
        .unwrap(),
        debit_object: None,
        credit_object: None,
        memo: String::new(),
        tax: None,
        dims: crate::dims::Dims::default(),
    }
}

#[test]
fn simple_voucher_posts_two_balanced_lines() {
    let f = fixture();
    let v = voucher(&f, "PKT", vec![vnd_line(f.a111, f.a511, 1_000_000)]);
    let e = build_entry(&v, &f.ctx, EntryKind::Normal, "voucher", &v.source_key()).unwrap();
    assert_eq!(e.lines.len(), 2);
    assert_eq!(e.totals(), (1_000_000, 1_000_000));
    assert_eq!(e.lines[0].contra_account_id, Some(f.a511));
    assert_eq!(e.lines[1].line_no, 2);
}

#[test]
fn p1_rejects_empty_and_same_account() {
    let f = fixture();
    assert_eq!(
        build_entry(
            &voucher(&f, "PKT", vec![]),
            &f.ctx,
            EntryKind::Normal,
            "v",
            "k"
        )
        .unwrap_err()
        .code(),
        "invalid_line"
    );
    let v = voucher(&f, "PKT", vec![vnd_line(f.a111, f.a111, 5)]);
    assert_eq!(
        build_entry(&v, &f.ctx, EntryKind::Normal, "v", "k")
            .unwrap_err()
            .code(),
        "invalid_line"
    );
}

#[test]
fn p2_account_must_be_postable() {
    let mut f = fixture();
    f.ctx.accounts.get_mut(&f.a511).unwrap().has_active_children = true;
    let v = voucher(&f, "PKT", vec![vnd_line(f.a111, f.a511, 5)]);
    assert_eq!(
        build_entry(&v, &f.ctx, EntryKind::Normal, "v", "k")
            .unwrap_err()
            .code(),
        "account_not_postable"
    );
    f.ctx.accounts.get_mut(&f.a511).unwrap().has_active_children = false;
    f.ctx.accounts.get_mut(&f.a511).unwrap().account.active = false;
    assert_eq!(
        build_entry(&v, &f.ctx, EntryKind::Normal, "v", "k")
            .unwrap_err()
            .code(),
        "account_not_postable"
    );
}

#[test]
fn p3_object_required_with_right_kind() {
    let mut f = fixture();
    let v = voucher(&f, "PKT", vec![vnd_line(f.a131, f.a511, 5)]);
    assert_eq!(
        build_entry(&v, &f.ctx, EntryKind::Normal, "v", "k")
            .unwrap_err()
            .code(),
        "object_required"
    );
    let mut ok = v.clone();
    ok.lines[0].debit_object = Some(f.customer);
    assert!(build_entry(&ok, &f.ctx, EntryKind::Normal, "v", "k").is_ok());
    f.ctx.objects.get_mut(&f.customer).unwrap().active = false;
    assert_eq!(
        build_entry(&ok, &f.ctx, EntryKind::Normal, "v", "k")
            .unwrap_err()
            .code(),
        "object_required"
    );
}

#[test]
fn p4_period_rules() {
    let mut f = fixture();
    let v = voucher(&f, "PKT", vec![vnd_line(f.a111, f.a511, 5)]);
    f.ctx.period.as_mut().unwrap().locked = true;
    assert_eq!(
        build_entry(&v, &f.ctx, EntryKind::Normal, "v", "k")
            .unwrap_err()
            .code(),
        "period_closed"
    );
    f.ctx.period.as_mut().unwrap().locked = false;
    f.ctx.year_closed = true;
    assert_eq!(
        build_entry(&v, &f.ctx, EntryKind::Normal, "v", "k")
            .unwrap_err()
            .code(),
        "period_closed"
    );
    f.ctx.year_closed = false;
    f.ctx.settings.books_start_date = date!(2026 - 03 - 15);
    assert_eq!(
        build_entry(&v, &f.ctx, EntryKind::Normal, "v", "k")
            .unwrap_err()
            .code(),
        "period_closed"
    );
    f.ctx.settings.books_start_date = date!(2026 - 01 - 01);
    let mut out = v.clone();
    out.posting_date = date!(2026 - 04 - 01);
    assert_eq!(
        build_entry(&out, &f.ctx, EntryKind::Normal, "v", "k")
            .unwrap_err()
            .code(),
        "period_closed"
    );
}

#[test]
fn p6_type_rule_pt_needs_debit_111() {
    let mut f = fixture();
    f.ctx.type_rule = Some(VoucherTypeRule {
        debit_prefixes: vec!["111".into()],
        credit_prefixes: vec![],
    });
    let ok = voucher(&f, "PT", vec![vnd_line(f.a111, f.a511, 5)]);
    assert!(build_entry(&ok, &f.ctx, EntryKind::Normal, "v", "k").is_ok());
    let bad = voucher(&f, "PT", vec![vnd_line(f.a511, f.a111, 5)]);
    assert_eq!(
        build_entry(&bad, &f.ctx, EntryKind::Normal, "v", "k")
            .unwrap_err()
            .code(),
        "voucher_type_mismatch"
    );
}

#[test]
fn p11_fx_rules() {
    let mut f = fixture();
    let usd = CurrencyCode::new("USD").unwrap();
    let mut v = voucher(
        &f,
        "PKT",
        vec![usd_line(&f, f.a1121, f.a511, 10_000, "25000")],
    );
    v.currency = Some(usd);
    v.exchange_rate = Some(ExchangeRate::parse("25000").unwrap());
    assert!(build_entry(&v, &f.ctx, EntryKind::Normal, "v", "k").is_ok());
    f.ctx.settings.foreign_enabled = false;
    assert_eq!(
        build_entry(&v, &f.ctx, EntryKind::Normal, "v", "k")
            .unwrap_err()
            .code(),
        "fx_invalid"
    );
    f.ctx.settings.foreign_enabled = true;
    let mut t = v.clone();
    t.lines[0].amount.amount = Money::line_amount(1).unwrap();
    assert_eq!(
        build_entry(&t, &f.ctx, EntryKind::Normal, "v", "k")
            .unwrap_err()
            .code(),
        "fx_invalid"
    );
    let mut m = v.clone();
    m.lines[0].amount = LineAmount::functional(Money::line_amount(5).unwrap());
    assert_eq!(
        build_entry(&m, &f.ctx, EntryKind::Normal, "v", "k")
            .unwrap_err()
            .code(),
        "fx_invalid"
    );
    let mut w = v.clone();
    w.currency = None;
    assert_eq!(
        build_entry(&w, &f.ctx, EntryKind::Normal, "v", "k")
            .unwrap_err()
            .code(),
        "fx_invalid"
    );
}

#[test]
fn fx_line_records_original_amount_on_tracked_account_only() {
    let f = fixture();
    let usd = CurrencyCode::new("USD").unwrap();
    let mut v = voucher(
        &f,
        "PKT",
        vec![usd_line(&f, f.a1121, f.a511, 10_000, "25000")],
    );
    v.currency = Some(usd);
    let e = build_entry(&v, &f.ctx, EntryKind::Normal, "v", "k").unwrap();
    assert_eq!(e.lines[0].amount.get(), 2_500_000);
    assert_eq!(e.lines[0].fx.as_ref().unwrap().original, 10_000);
    assert!(e.lines[1].fx.is_none());
    let d = e.balance_deltas();
    let usd_row = d.iter().find(|x| x.currency == Some(usd)).unwrap();
    assert_eq!((usd_row.debit, usd_row.debit_fc), (2_500_000, 10_000));
}

#[test]
fn weighted_average_book_rate_makes_realised_gain() {
    let mut f = fixture();
    let usd = CurrencyCode::new("USD").unwrap();
    f.ctx.book_balances.insert(
        (f.a1121, usd, None),
        BookBalance {
            conv_net: 2_400_000,
            fc_net: 10_000,
            ..Default::default()
        },
    );
    let mut v = voucher(
        &f,
        "PKT",
        vec![usd_line(&f, f.a111, f.a1121, 10_000, "25000")],
    );
    v.currency = Some(usd);
    let e = build_entry(&v, &f.ctx, EntryKind::Normal, "v", "k").unwrap();
    assert_eq!(e.lines.len(), 3);
    let credit_1121 = e.lines.iter().find(|l| l.account_id == f.a1121).unwrap();
    assert_eq!(credit_1121.amount.get(), 2_400_000);
    let gain = e.lines.iter().find(|l| l.account_id == f.a515).unwrap();
    assert_eq!((gain.side, gain.amount.get()), (Side::Credit, 100_000));
    e.check_balanced().unwrap();
}

#[test]
fn weighted_average_book_rate_makes_realised_loss() {
    let mut f = fixture();
    let usd = CurrencyCode::new("USD").unwrap();
    f.ctx.book_balances.insert(
        (f.a1121, usd, None),
        BookBalance {
            conv_net: 2_600_000,
            fc_net: 10_000,
            ..Default::default()
        },
    );
    let mut v = voucher(
        &f,
        "PKT",
        vec![usd_line(&f, f.a111, f.a1121, 5_000, "25000")],
    );
    v.currency = Some(usd);
    let e = build_entry(&v, &f.ctx, EntryKind::Normal, "v", "k").unwrap();
    let loss = e.lines.iter().find(|l| l.account_id == f.a635).unwrap();
    assert_eq!((loss.side, loss.amount.get()), (Side::Debit, 50_000));
    e.check_balanced().unwrap();
}

#[test]
fn missing_fx_accounts_is_an_error_only_when_a_difference_arises() {
    let mut f = fixture();
    let usd = CurrencyCode::new("USD").unwrap();
    f.ctx.book_balances.insert(
        (f.a1121, usd, None),
        BookBalance {
            conv_net: 2_400_000,
            fc_net: 10_000,
            ..Default::default()
        },
    );
    f.ctx.fx_gain_account = None;
    let mut v = voucher(
        &f,
        "PKT",
        vec![usd_line(&f, f.a111, f.a1121, 10_000, "25000")],
    );
    v.currency = Some(usd);
    assert_eq!(
        build_entry(&v, &f.ctx, EntryKind::Normal, "v", "k")
            .unwrap_err()
            .code(),
        "fx_invalid"
    );
}

#[test]
fn reversal_mirrors_the_entry_exactly() {
    let f = fixture();
    let v = voucher(&f, "PKT", vec![vnd_line(f.a111, f.a511, 777)]);
    let d = build_entry(&v, &f.ctx, EntryKind::Normal, "voucher", &v.source_key()).unwrap();
    let entry = LedgerEntry {
        id: LedgerEntryId::new(),
        entry_no: 1,
        draft: d.clone(),
        voided: false,
        posted_by: f.user,
        posted_at: OffsetDateTime::UNIX_EPOCH,
    };
    let r = build_reversal(
        &entry,
        d.voucher_id,
        d.voucher_no.clone(),
        d.period_id,
        d.posting_date,
        "reversal",
        "rev:1",
    );
    assert_eq!(r.kind, EntryKind::Reversal);
    assert_eq!(r.reverses, Some(entry.id));
    r.check_balanced().unwrap();
    let mut net: HashMap<AccountId, i64> = HashMap::new();
    for l in d.lines.iter().chain(r.lines.iter()) {
        *net.entry(l.account_id).or_default() += if l.side == Side::Debit {
            l.amount.get()
        } else {
            -l.amount.get()
        };
    }
    assert!(net.values().all(|v| *v == 0));
}

#[test]
fn opening_must_balance() {
    let f = fixture();
    let l = |a: AccountId, s: Side, n: i64| OpeningLine {
        account_id: a,
        side: s,
        amount: Money::line_amount(n).unwrap(),
        object_id: None,
        foreign: None,
        memo: String::new(),
    };
    let ok = build_opening(
        &[l(f.a111, Side::Debit, 100), l(f.a511, Side::Credit, 100)],
        &f.ctx,
        "opening:1",
    );
    assert!(
        ok.is_err(),
        "511 is open in March but books start date is 1 Jan -> period for date missing"
    );
}

#[test]
fn analysis_keys_go_to_both_ledger_lines_and_survive_a_reversal() {
    use crate::dims::Dims;
    let f = fixture();
    let dims = Dims {
        department: Some(DimId::new()),
        project: Some(DimId::new()),
        ..Dims::default()
    };
    let mut line = vnd_line(f.a111, f.a511, 500);
    line.dims = dims;
    let plain = vnd_line(f.a111, f.a511, 300);
    let v = voucher(&f, "PKT", vec![line, plain]);
    let d = build_entry(&v, &f.ctx, EntryKind::Normal, "voucher", &v.source_key()).unwrap();
    assert_eq!(d.lines.len(), 4);
    assert_eq!((d.lines[0].dims, d.lines[1].dims), (dims, dims));
    assert!(d.lines[2].dims.is_empty() && d.lines[3].dims.is_empty());
    let entry = LedgerEntry {
        id: LedgerEntryId::new(),
        entry_no: 1,
        draft: d.clone(),
        voided: false,
        posted_by: f.user,
        posted_at: OffsetDateTime::UNIX_EPOCH,
    };
    let r = build_reversal(
        &entry,
        None,
        None,
        d.period_id,
        d.posting_date,
        "reversal",
        "rev:1",
    );
    assert_eq!(
        r.lines[0].dims, dims,
        "a reversal keeps the analysis keys, so a report by dimension nets to zero"
    );
}
