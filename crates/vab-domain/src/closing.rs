use crate::account::{AccountCode, AccountKind, BalanceNature, Side};
use crate::error::DomainError;
use crate::ids::{AccountId, ObjectId, PeriodId};
use crate::ledger::{EntryDraft, EntryKind, LedgerFx, LedgerLine};
use crate::money::{Currency, CurrencyCode, ExchangeRate, Money, convert};
use crate::posting::{PostingContext, check_period};
use std::collections::{BTreeMap, HashMap};
use time::Date;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PnlBalance {
    pub account_id: AccountId,
    pub code: AccountCode,
    pub net_debit: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClosingLine {
    pub debit: AccountId,
    pub credit: AccountId,
    pub amount: Money,
    pub memo: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClosingPlan {
    pub lines: Vec<ClosingLine>,
    pub profit: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransferRule {
    pub from: Vec<String>,
    pub to: String,
    pub memo: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClosingRules {
    pub transfers: Vec<TransferRule>,
    pub result: String,
    pub retained: String,
}

pub fn plan_closing(
    pnl: &[PnlBalance],
    rules: &ClosingRules,
    ids: &HashMap<String, AccountId>,
) -> Result<ClosingPlan, DomainError> {
    let id_of = |code: &str| {
        ids.get(code).copied().ok_or_else(|| {
            DomainError::ClosingInvalid(format!("không có tài khoản {code} để kết chuyển"))
        })
    };
    let mut nets: BTreeMap<String, (AccountId, i64)> = BTreeMap::new();
    for p in pnl {
        if !matches!(p.code.class(), 5..=8) {
            return Err(DomainError::InvalidLine(format!(
                "tài khoản {} không phải loại 5–8 nên không kết chuyển",
                p.code
            )));
        }
        let e = nets.entry(p.code.to_string()).or_insert((p.account_id, 0));
        e.1 = e.1.checked_add(p.net_debit).ok_or(DomainError::Overflow)?;
    }
    let mut lines = Vec::new();
    let line = |debit, credit, amount: i64, memo: String| -> Result<ClosingLine, DomainError> {
        Ok(ClosingLine {
            debit,
            credit,
            amount: Money::line_amount(amount)?,
            memo,
        })
    };

    for rule in &rules.transfers {
        let target = id_of(&rule.to)?;
        let to_pnl = rule.to.starts_with(['5', '6', '7', '8']);
        let codes: Vec<String> = nets
            .iter()
            .filter(|(c, (_, n))| {
                *n != 0 && *c != &rule.to && rule.from.iter().any(|p| c.starts_with(p.as_str()))
            })
            .map(|(c, _)| c.clone())
            .collect();
        for code in codes {
            let (id, net) = nets[&code];
            let memo = format!("{} {}", rule.memo, code);
            if net > 0 {
                lines.push(line(target, id, net, memo)?);
            } else {
                lines.push(line(id, target, -net, memo)?);
            }
            nets.get_mut(&code).expect("code from nets").1 = 0;
            let t = if to_pnl {
                Some(nets.entry(rule.to.clone()).or_insert((target, 0)))
            } else {
                nets.get_mut(&rule.to)
            };
            if let Some(t) = t {
                t.1 = t.1.checked_add(net).ok_or(DomainError::Overflow)?;
            }
        }
    }

    let result = id_of(&rules.result)?;
    let retained = id_of(&rules.retained)?;
    let mut profit: i64 = 0;
    for (code, (id, net)) in &nets {
        if *net == 0 {
            continue;
        }
        let memo = format!("Kết chuyển {code}");
        if *net > 0 {
            lines.push(line(result, *id, *net, memo)?);
        } else {
            lines.push(line(*id, result, -*net, memo)?);
        }
        profit = profit.checked_sub(*net).ok_or(DomainError::Overflow)?;
    }

    if profit > 0 {
        lines.push(line(result, retained, profit, "Kết chuyển lãi".into())?);
    } else if profit < 0 {
        lines.push(line(retained, result, -profit, "Kết chuyển lỗ".into())?);
    }
    Ok(ClosingPlan { lines, profit })
}

pub fn build_pair_entry(
    kind: EntryKind,
    source: &str,
    lines_in: &[ClosingLine],
    ctx: &PostingContext,
    date: Date,
    source_key: &str,
) -> Result<EntryDraft, DomainError> {
    if lines_in.is_empty() {
        return Err(DomainError::ClosingInvalid(
            "không có số liệu để kết chuyển".into(),
        ));
    }
    let period = check_period(ctx, date)?;
    let mut lines = Vec::with_capacity(lines_in.len() * 2);
    for l in lines_in {
        for id in [l.debit, l.credit] {
            let info = ctx
                .accounts
                .get(&id)
                .ok_or_else(|| DomainError::AccountNotPostable(id.to_string()))?;
            if !info.account.active || info.has_active_children {
                return Err(DomainError::AccountNotPostable(
                    info.account.code.to_string(),
                ));
            }
        }
        for (side, acct, contra) in [
            (Side::Debit, l.debit, l.credit),
            (Side::Credit, l.credit, l.debit),
        ] {
            lines.push(LedgerLine {
                line_no: 0,
                account_id: acct,
                side,
                amount: l.amount,
                contra_account_id: Some(contra),
                object_id: None,
                memo: l.memo.clone(),
                fx: None,
                dims: crate::dims::Dims::default(),
            });
        }
    }
    for (i, l) in lines.iter_mut().enumerate() {
        l.line_no = i32::try_from(i + 1).map_err(|_| DomainError::Overflow)?;
    }
    let d = EntryDraft {
        kind,
        voucher_id: None,
        voucher_no: None,
        period_id: period.id,
        posting_date: date,
        source: source.to_owned(),
        source_key: source_key.to_owned(),
        reverses: None,
        lines,
    };
    d.check_balanced()?;
    Ok(d)
}

pub fn build_closing(
    plan: &ClosingPlan,
    ctx: &PostingContext,
    date: Date,
    source_key: &str,
) -> Result<EntryDraft, DomainError> {
    build_pair_entry(
        EntryKind::Closing,
        "closing",
        &plan.lines,
        ctx,
        date,
        source_key,
    )
}

pub fn plan_year_carry(
    credit_balance: i64,
    from_4212: AccountId,
    to_4211: AccountId,
) -> Result<Vec<ClosingLine>, DomainError> {
    if credit_balance == 0 {
        return Ok(Vec::new());
    }
    let (debit, credit, amount) = if credit_balance > 0 {
        (from_4212, to_4211, credit_balance)
    } else {
        (to_4211, from_4212, -credit_balance)
    };
    Ok(vec![ClosingLine {
        debit,
        credit,
        amount: Money::line_amount(amount)?,
        memo: "Chuyển lợi nhuận chưa phân phối năm trước".into(),
    }])
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FxBalance {
    pub account_id: AccountId,
    pub currency: CurrencyCode,
    pub object_id: Option<ObjectId>,
    pub conv_net: i64,
    pub fc_net: i64,
    pub kind: AccountKind,
    pub nature: BalanceNature,
}

pub fn is_monetary(b: &FxBalance) -> bool {
    if b.object_id.is_none() || b.nature != BalanceNature::Both {
        return true;
    }
    match b.kind {
        AccountKind::Asset => b.fc_net >= 0,
        AccountKind::Liability => b.fc_net <= 0,
        _ => true,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FxAdjustment {
    pub account_id: AccountId,
    pub currency: CurrencyCode,
    pub object_id: Option<ObjectId>,
    pub rate: Option<ExchangeRate>,
    pub diff: i64,
}

pub fn plan_fx_revaluation(
    balances: &[FxBalance],
    rates: &HashMap<CurrencyCode, (Currency, ExchangeRate)>,
    functional_minor: u8,
) -> Result<Vec<FxAdjustment>, DomainError> {
    let mut out = Vec::new();
    for b in balances.iter().filter(|b| is_monetary(b)) {
        let (cur, rate) = rates.get(&b.currency).ok_or_else(|| {
            DomainError::FxInvalid(format!("thiếu tỷ giá cuối kỳ của {}", b.currency))
        })?;
        let target = if b.fc_net == 0 {
            0
        } else {
            let abs = Money::line_amount(b.fc_net.abs())?;
            let v = convert(
                abs,
                cur.minor_units,
                functional_minor,
                *rate,
                cur.conversion,
            )?
            .get();
            if b.fc_net < 0 { -v } else { v }
        };
        let diff = target
            .checked_sub(b.conv_net)
            .ok_or(DomainError::Overflow)?;
        if diff != 0 {
            out.push(FxAdjustment {
                account_id: b.account_id,
                currency: b.currency,
                object_id: b.object_id,
                rate: Some(*rate),
                diff,
            });
        }
    }
    out.sort_by_key(|a| (a.account_id, a.currency, a.object_id));
    Ok(out)
}

pub fn build_fx_adjust(
    adjs: &[FxAdjustment],
    gain_account: AccountId,
    loss_account: AccountId,
    ctx: &PostingContext,
    date: Date,
    period_id: PeriodId,
    source_key: &str,
) -> Result<EntryDraft, DomainError> {
    if adjs.is_empty() {
        return Err(DomainError::InvalidLine(
            "không có chênh lệch tỷ giá cần điều chỉnh".into(),
        ));
    }
    check_period(ctx, date)?;
    let mut lines = Vec::new();
    for a in adjs {
        let info = ctx
            .accounts
            .get(&a.account_id)
            .ok_or_else(|| DomainError::AccountNotPostable(a.account_id.to_string()))?;
        if !info.account.active {
            return Err(DomainError::AccountNotPostable(
                info.account.code.to_string(),
            ));
        }
        let amount = Money::line_amount(a.diff.abs())?;
        let fx = Some(LedgerFx {
            currency: a.currency,
            original: 0,
            rate: a.rate,
        });
        let (acct_side, other, memo) = if a.diff > 0 {
            (
                Side::Debit,
                gain_account,
                "Đánh giá lại ngoại tệ: lãi chênh lệch tỷ giá",
            )
        } else {
            (
                Side::Credit,
                loss_account,
                "Đánh giá lại ngoại tệ: lỗ chênh lệch tỷ giá",
            )
        };
        lines.push(LedgerLine {
            line_no: 0,
            account_id: a.account_id,
            side: acct_side,
            amount,
            contra_account_id: Some(other),
            object_id: a.object_id,
            memo: memo.into(),
            fx,
            dims: crate::dims::Dims::default(),
        });
        lines.push(LedgerLine {
            line_no: 0,
            account_id: other,
            side: acct_side.opposite(),
            amount,
            contra_account_id: Some(a.account_id),
            object_id: None,
            memo: memo.into(),
            fx: None,
            dims: crate::dims::Dims::default(),
        });
    }
    for (i, l) in lines.iter_mut().enumerate() {
        l.line_no = i32::try_from(i + 1).map_err(|_| DomainError::Overflow)?;
    }
    let d = EntryDraft {
        kind: EntryKind::FxAdjust,
        voucher_id: None,
        voucher_no: None,
        period_id,
        posting_date: date,
        source: "fx_revalue".into(),
        source_key: source_key.to_owned(),
        reverses: None,
        lines,
    };
    d.check_balanced()?;
    Ok(d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::money::Conversion;

    fn p(code: &str, net: i64) -> PnlBalance {
        PnlBalance {
            account_id: AccountId::new(),
            code: AccountCode::new(code).unwrap(),
            net_debit: net,
        }
    }

    struct Fx {
        rules: ClosingRules,
        ids: HashMap<String, AccountId>,
    }

    fn rules_fixture(pnl: &[PnlBalance]) -> Fx {
        let mut ids: HashMap<String, AccountId> = HashMap::new();
        for b in pnl {
            ids.insert(b.code.to_string(), b.account_id);
        }
        for c in ["511", "154", "911", "4212"] {
            ids.entry(c.into()).or_default();
        }
        Fx {
            rules: ClosingRules {
                transfers: vec![
                    TransferRule {
                        from: vec!["521".into()],
                        to: "511".into(),
                        memo: "Kết chuyển giảm trừ doanh thu".into(),
                    },
                    TransferRule {
                        from: vec!["621".into(), "622".into(), "623".into(), "627".into()],
                        to: "154".into(),
                        memo: "Kết chuyển chi phí sản xuất".into(),
                    },
                ],
                result: "911".into(),
                retained: "4212".into(),
            },
            ids,
        }
    }

    fn apply(plan: &ClosingPlan, start: &HashMap<AccountId, i64>) -> HashMap<AccountId, i64> {
        let mut m = start.clone();
        for l in &plan.lines {
            *m.entry(l.debit).or_default() += l.amount.get();
            *m.entry(l.credit).or_default() -= l.amount.get();
        }
        m
    }

    #[test]
    fn closing_profit_ends_at_zero() {
        let pnl = [p("511", -1_000), p("632", 600), p("642", 150), p("515", 0)];
        let f = rules_fixture(&pnl);
        let plan = plan_closing(&pnl, &f.rules, &f.ids).unwrap();
        assert_eq!(plan.profit, 250);
        let last = plan.lines.last().unwrap();
        assert_eq!(
            (last.debit, last.credit, last.amount.get()),
            (f.ids["911"], f.ids["4212"], 250)
        );
        let start: HashMap<_, _> = pnl.iter().map(|b| (b.account_id, b.net_debit)).collect();
        let after = apply(&plan, &start);
        for b in &pnl {
            assert_eq!(
                after.get(&b.account_id).copied().unwrap_or(0),
                0,
                "{}",
                b.code
            );
        }
        assert_eq!(after[&f.ids["911"]], 0);
        assert_eq!(after[&f.ids["4212"]], -250);
    }

    #[test]
    fn ac3_521_goes_to_511_first() {
        let pnl = [p("511", -1_000), p("521", 100), p("632", 600)];
        let f = rules_fixture(&pnl);
        let plan = plan_closing(&pnl, &f.rules, &f.ids).unwrap();
        let first = &plan.lines[0];
        assert_eq!(
            (first.debit, first.credit, first.amount.get()),
            (f.ids["511"], f.ids["521"], 100)
        );
        let rev = plan
            .lines
            .iter()
            .find(|l| l.debit == f.ids["511"] && l.credit == f.ids["911"])
            .unwrap();
        assert_eq!(rev.amount.get(), 900);
        assert!(
            !plan
                .lines
                .iter()
                .any(|l| l.credit == f.ids["521"] && l.debit == f.ids["911"])
        );
        assert_eq!(plan.profit, 300);
    }

    #[test]
    fn a_target_without_movement_still_passes_the_transfer_on() {
        let pnl = [p("521", 100)];
        let f = rules_fixture(&pnl);
        let plan = plan_closing(&pnl, &f.rules, &f.ids).unwrap();
        assert_eq!(plan.profit, -100);
        let after = apply(&plan, &HashMap::from([(f.ids["521"], 100)]));
        for code in ["511", "521", "911"] {
            assert_eq!(
                after.get(&f.ids[code]).copied().unwrap_or(0),
                0,
                "{code} ends at zero"
            );
        }
        assert_eq!(after[&f.ids["4212"]], 100);
    }

    #[test]
    fn manufacturing_costs_go_to_154_and_not_to_911() {
        let pnl = [
            p("511", -2_000),
            p("621", 300),
            p("622", 200),
            p("627", 100),
            p("632", 900),
        ];
        let f = rules_fixture(&pnl);
        let plan = plan_closing(&pnl, &f.rules, &f.ids).unwrap();
        for code in ["621", "622", "627"] {
            let l = plan.lines.iter().find(|l| l.credit == f.ids[code]).unwrap();
            assert_eq!(l.debit, f.ids["154"], "{code} → 154");
        }
        assert!(!plan.lines.iter().any(|l| l.debit == f.ids["911"]
            && [f.ids["621"], f.ids["622"], f.ids["627"]].contains(&l.credit)));
        assert_eq!(plan.profit, 2_000 - 900);
    }

    #[test]
    fn closing_loss_and_empty() {
        let pnl = [p("511", -100), p("632", 300)];
        let f = rules_fixture(&pnl);
        let plan = plan_closing(&pnl, &f.rules, &f.ids).unwrap();
        assert_eq!(plan.profit, -200);
        let last = plan.lines.last().unwrap();
        assert_eq!((last.debit, last.credit), (f.ids["4212"], f.ids["911"]));
        assert!(
            plan_closing(&[], &f.rules, &f.ids)
                .unwrap()
                .lines
                .is_empty()
        );
        assert!(plan_closing(&[p("111", 5)], &f.rules, &f.ids).is_err());
    }

    #[test]
    fn missing_target_account_is_an_error() {
        let pnl = [p("511", -100)];
        let mut f = rules_fixture(&pnl);
        f.ids.remove("911");
        assert!(plan_closing(&pnl, &f.rules, &f.ids).is_err());
    }

    #[test]
    fn year_carry_direction() {
        let (a, b) = (AccountId::new(), AccountId::new());
        let profit = plan_year_carry(500, a, b).unwrap();
        assert_eq!((profit[0].debit, profit[0].credit), (a, b));
        let loss = plan_year_carry(-500, a, b).unwrap();
        assert_eq!((loss[0].debit, loss[0].credit), (b, a));
        assert!(plan_year_carry(0, a, b).unwrap().is_empty());
    }

    fn usd() -> (
        CurrencyCode,
        HashMap<CurrencyCode, (Currency, ExchangeRate)>,
    ) {
        let usd = CurrencyCode::new("USD").unwrap();
        let cur = Currency {
            code: usd,
            name: "USD".into(),
            minor_units: 2,
            conversion: Conversion::Multiply,
            active: true,
        };
        let mut rates = HashMap::new();
        rates.insert(usd, (cur, ExchangeRate::parse("25500").unwrap()));
        (usd, rates)
    }

    fn fxb(
        account_id: AccountId,
        kind: AccountKind,
        usd: CurrencyCode,
        object_id: Option<ObjectId>,
        conv_net: i64,
        fc_net: i64,
    ) -> FxBalance {
        FxBalance {
            account_id,
            currency: usd,
            object_id,
            conv_net,
            fc_net,
            kind,
            nature: BalanceNature::Both,
        }
    }

    #[test]
    fn revaluation_signed_idempotent_and_per_object() {
        use AccountKind::{Asset, Liability};
        let (usd, rates) = usd();
        let (a, b) = (AccountId::new(), AccountId::new());
        let (o1, o2) = (ObjectId::new(), ObjectId::new());
        let bal = vec![
            fxb(a, Asset, usd, Some(o1), 2_500_000, 10_000),
            fxb(b, Liability, usd, Some(o2), -5_000_000, -20_000),
            fxb(a, Asset, usd, Some(o2), 2_550_000, 10_000),
        ];
        let adj = plan_fx_revaluation(&bal, &rates, 0).unwrap();
        assert_eq!(
            adj.len(),
            2,
            "o2's 131 balance is already at the closing rate"
        );
        assert_eq!(adj.iter().find(|x| x.account_id == a).unwrap().diff, 50_000);
        assert_eq!(
            adj.iter().find(|x| x.account_id == b).unwrap().diff,
            -100_000
        );
        assert_eq!(
            adj.iter().find(|x| x.account_id == a).unwrap().object_id,
            Some(o1)
        );
        let after = vec![
            fxb(a, Asset, usd, Some(o1), 2_550_000, 10_000),
            fxb(b, Liability, usd, Some(o2), -5_100_000, -20_000),
        ];
        assert!(plan_fx_revaluation(&after, &rates, 0).unwrap().is_empty());
        assert!(plan_fx_revaluation(&bal, &HashMap::new(), 0).is_err());
    }

    #[test]
    fn advances_are_not_revalued() {
        use AccountKind::{Asset, Liability};
        let (usd, rates) = usd();
        let (r131, p331) = (AccountId::new(), AccountId::new());
        let (kh, ncc) = (ObjectId::new(), ObjectId::new());
        let advances = vec![
            fxb(r131, Asset, usd, Some(kh), -2_400_000, -10_000),
            fxb(p331, Liability, usd, Some(ncc), 2_400_000, 10_000),
        ];
        assert!(
            plan_fx_revaluation(&advances, &rates, 0)
                .unwrap()
                .is_empty()
        );
        let real = vec![
            fxb(r131, Asset, usd, Some(kh), 2_400_000, 10_000),
            fxb(p331, Liability, usd, Some(ncc), -2_400_000, -10_000),
        ];
        let adj = plan_fx_revaluation(&real, &rates, 0).unwrap();
        assert_eq!(adj.len(), 2);
        let residue = vec![fxb(r131, Asset, usd, Some(kh), 1_000, 0)];
        assert_eq!(
            plan_fx_revaluation(&residue, &rates, 0).unwrap()[0].diff,
            -1_000
        );
        let bank = FxBalance {
            account_id: AccountId::new(),
            currency: usd,
            object_id: None,
            conv_net: 2_400_000,
            fc_net: 10_000,
            kind: Asset,
            nature: BalanceNature::Debit,
        };
        assert!(is_monetary(&bank));
    }
}
