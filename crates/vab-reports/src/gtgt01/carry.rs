use super::*;
use vab_app::appsettings::period_on;
use vab_app::ledger_read::{SavedVatReturn, VatFilings};

pub(super) struct CarryIn {
    pub value: i64,
    pub ledger: i64,
    pub source: &'static str,
    pub note: Option<String>,
}

pub fn chain_carry(opening: i64, periods: &[(i64, i64)]) -> i64 {
    let mut carry = opening.max(0);
    for (output, input) in periods {
        let x = output - input - carry;
        carry = (-x).max(0);
    }
    carry
}

async fn monthly_vat<R: TaxRead>(
    c: &R,
    from: Date,
    to: Date,
) -> Result<BTreeMap<String, (i64, i64)>, AppError> {
    let mut out: BTreeMap<String, (i64, i64)> = BTreeMap::new();
    for l in c.vat_by_month(from, to).await? {
        let e = out.entry(l.key).or_default();
        if l.kind == "output" {
            e.0 += l.vat;
        } else {
            e.1 += l.vat;
        }
    }
    for l in c.vat_adjust_by_month(from, to).await? {
        let e = out.entry(l.key).or_default();
        if l.kind.starts_with("sale_") {
            e.0 -= l.vat;
        } else {
            e.1 -= l.vat;
        }
    }
    Ok(out)
}

fn latest<'a>(
    returns: impl Iterator<Item = &'a SavedVatReturn>,
) -> Option<(&'a SavedVatReturn, PeriodKind)> {
    returns
        .map(|r| (r, period_kind(r.from, r.to)))
        .filter(|(_, k)| *k != PeriodKind::Custom)
        .max_by_key(|(r, _)| (r.to, r.filed, r.id))
}

fn kind_of(f: &VatFilings, m: Month, year: i32, kind: PeriodKind) -> PeriodKind {
    let same_year = f.returns.iter().filter(|r| r.from.year() == m.year());
    if let Some((_, k)) = latest(same_year) {
        return k;
    }
    if m.year() == year {
        return kind;
    }
    let on = format_date(m.first_day());
    if period_on(&f.initial_period, &f.period_changes, &on) == "quarter" {
        PeriodKind::Quarter
    } else {
        PeriodKind::Month
    }
}

fn group(
    monthly: &BTreeMap<String, (i64, i64)>,
    first: Month,
    before: Month,
    kind_at: impl Fn(Month) -> PeriodKind,
) -> Vec<(i64, i64)> {
    let mut periods: Vec<(i64, i64)> = Vec::new();
    let mut open_quarter: Option<(i32, u8)> = None;
    let mut m = first;
    while m < before {
        let (o, i) = monthly.get(&m.to_string()).copied().unwrap_or((0, 0));
        let quarter = (kind_at(m) == PeriodKind::Quarter).then(|| (m.year(), (m.month() - 1) / 3));
        match periods.last_mut() {
            Some(last) if quarter.is_some() && quarter == open_quarter => {
                last.0 += o;
                last.1 += i;
            }
            _ => periods.push((o, i)),
        }
        open_quarter = quarter;
        m = m.plus(1);
    }
    periods
}

pub(super) async fn carry_in<R: LedgerRead + TaxRead>(
    db_: &R,
    from: Date,
    kind: PeriodKind,
) -> Result<CarryIn, AppError> {
    let ledger = db_
        .prefix_net("133", NetCutoff::OpeningOrBefore(from))
        .await?;
    if kind == PeriodKind::Custom {
        return Ok(CarryIn {
            value: ledger.max(0),
            ledger,
            source: "sổ cái",
            note: None,
        });
    }
    let filings = db_.vat_filings(from).await?;
    let (opening, first, source) = match latest(filings.returns.iter()) {
        Some((r, _)) => {
            let filed = if r.filed { r.carried_out } else { None };
            let out = match filed {
                Some(v) => v,
                None => saved_carry(db_, r).await?,
            };
            let source = if r.filed {
                "tờ khai kỳ trước đã nộp"
            } else {
                "tờ khai kỳ trước đã lưu"
            };
            (out, Month::of(r.to).plus(1), source)
        }
        None => (
            db_.prefix_net("133", NetCutoff::OpeningOnly).await?,
            Month::of(db_.report_settings().await?.books_start_date),
            "kỳ trước",
        ),
    };
    let before = Month::of(from);
    let monthly = if before > first {
        monthly_vat(db_, first.first_day(), before.plus(-1).last_day()).await?
    } else {
        BTreeMap::new()
    };
    let by_year = |m: Month| kind_of(&filings, m, from.year(), kind);
    let value = chain_carry(opening, &group(&monthly, first, before, by_year));
    let same = chain_carry(opening, &group(&monthly, first, before, |_| kind));
    let word = |k: PeriodKind| {
        if k == PeriodKind::Quarter {
            "quý"
        } else {
            "tháng"
        }
    };
    let pending: Vec<String> = filings
        .unsaved
        .iter()
        .filter(|(f, t)| Month::of(*f) >= first && Month::of(*t) < before)
        .map(|(f, t)| format!("{} đến {}", format_date(*f), format_date(*t)))
        .collect();
    let pending = (!pending.is_empty()).then(|| {
        format!(
            "Kỳ {} có số đã sửa nhưng chưa lưu tờ khai, nên [22] chưa tính theo số đó: lưu tờ khai của kỳ đó rồi xem lại.",
            pending.join("; ")
        )
    });
    let note = (value != same).then(|| {
        let mut years: Vec<String> = Vec::new();
        let mut m = first;
        while m < before {
            let k = by_year(m);
            let line = format!("năm {} khai theo {}", m.year(), word(k));
            if k != kind && !years.contains(&line) {
                years.push(line);
            }
            m = m.plus(1);
        }
        format!(
            "[22] là {} vì {}; nếu các kỳ đó khai theo {} thì là {}. Kiểm tra kỳ kê khai GTGT ở Thiết lập, hoặc lưu tờ khai kỳ trước đã nộp để lấy đúng [43] của tờ khai đó.",
            money(value),
            years.join(", "),
            word(kind),
            money(same)
        )
    });
    let note = match (note, pending) {
        (Some(a), Some(b)) => Some(format!("{a} {b}")),
        (a, b) => a.or(b),
    };
    Ok(CarryIn {
        value,
        ledger,
        source,
        note,
    })
}

fn saved_carry<'a, R: LedgerRead + TaxRead>(
    db_: &'a R,
    r: &'a SavedVatReturn,
) -> std::pin::Pin<Box<dyn Future<Output = Result<i64, AppError>> + Send + 'a>> {
    Box::pin(async move {
        let edits: Vec<Edit> = r.edits.iter().filter_map(Edit::from_override).collect();
        let mut given = r.manual.clone();
        for e in edits.iter().filter(|e| e.sheet.is_empty()) {
            if let Ok(v) = e.value.trim().parse() {
                given.insert(e.code.clone(), v);
            }
        }
        let all = !edits.is_empty();
        Ok(make(db_, r.from, r.to, &given, &edits, all)
            .await?
            .amount("43")
            .unwrap_or(0))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u8, day: u8) -> Date {
        Date::from_calendar_date(y, time::Month::try_from(m).unwrap(), day).unwrap()
    }

    fn saved(id: i64, from: Date, to: Date, filed: bool) -> SavedVatReturn {
        SavedVatReturn {
            id,
            from,
            to,
            filed,
            manual: BTreeMap::new(),
            edits: Vec::new(),
            carried_out: Some(id),
        }
    }

    #[test]
    fn chain_carry_follows_each_period() {
        assert_eq!(chain_carry(100, &[(50, 0)]), 50);
        assert_eq!(chain_carry(100, &[(50, 0), (20, 30)]), 60);
        assert_eq!(chain_carry(10, &[(50, 0)]), 0);
        assert_eq!(chain_carry(0, &[]), 0);
        assert_eq!(chain_carry(-5, &[(0, 20)]), 20);
    }

    #[test]
    fn rep_016_the_latest_filed_return_wins_over_a_draft_of_the_same_end() {
        let list = [
            saved(1, d(2026, 11, 1), d(2026, 11, 30), true),
            saved(2, d(2026, 12, 1), d(2026, 12, 31), true),
            saved(3, d(2026, 12, 1), d(2026, 12, 31), true),
            saved(4, d(2026, 12, 1), d(2026, 12, 31), false),
            saved(5, d(2026, 12, 5), d(2026, 12, 31), true),
        ];
        assert_eq!(latest(list.iter()).unwrap().0.id, 3);
    }

    #[test]
    fn rep_016_months_group_by_the_period_of_their_year() {
        let mut f = VatFilings {
            initial_period: "month".into(),
            ..VatFilings::default()
        };
        let m = |y, mo| Month::of(d(y, mo, 1));
        let at = |f: &VatFilings, y, mo| kind_of(f, m(y, mo), 2027, PeriodKind::Quarter);
        assert_eq!(at(&f, 2026, 12), PeriodKind::Month);
        assert_eq!(at(&f, 2027, 1), PeriodKind::Quarter);
        f.returns = vec![saved(1, d(2026, 7, 1), d(2026, 9, 30), true)];
        assert_eq!(at(&f, 2026, 12), PeriodKind::Quarter);
        let monthly: BTreeMap<String, (i64, i64)> = [
            ("2026-10", (0, 100)),
            ("2026-11", (150, 0)),
            ("2026-12", (0, 80)),
        ]
        .map(|(k, v)| (k.to_owned(), v))
        .into();
        let g = |k: PeriodKind| group(&monthly, m(2026, 10), m(2027, 1), |_| k);
        assert_eq!(g(PeriodKind::Month), [(0, 100), (150, 0), (0, 80)]);
        assert_eq!(g(PeriodKind::Quarter), [(150, 180)]);
        assert_eq!(chain_carry(0, &g(PeriodKind::Month)), 80);
        assert_eq!(chain_carry(0, &g(PeriodKind::Quarter)), 30);
    }
}
