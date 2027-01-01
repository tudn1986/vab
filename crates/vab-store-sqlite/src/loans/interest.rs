use super::*;
use crate::stock::pks;
use crate::vouchers::{act_in_tx, save_in_tx};
use vab_app::input::VoucherLineInput;
use vab_domain::VoucherId;
use vab_domain::workflow::WorkflowAction;

const MAX_DAYS: i64 = 1_100;

async fn daily(
    c: &mut SqliteConnection,
    items: &[Item],
    it: &Item,
    from: Date,
    to: Date,
) -> Result<Vec<(Date, i64, String)>, AppError> {
    let rows: Vec<(String, i64)> = sqlx::query_as(
        "SELECT e.posting_date, SUM((CASE l.side WHEN 'D' THEN 1 ELSE -1 END) * (CASE WHEN ?5 THEN COALESCE(l.fc_original, 0) ELSE l.amount END)) \
         FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
         JOIN accounting_object o ON o.id = l.object_id \
         WHERE e.voided = 0 AND e.posting_date <= ?3 AND a.code = ?1 AND o.code = ?2 AND (?4 IS NULL OR COALESCE(l.fc_currency, '') = ?4) \
         GROUP BY e.posting_date ORDER BY e.posting_date",
    )
    .bind(&it.account)
    .bind(&it.lender_code)
    .bind(d2s(to))
    .bind(cur_filter(items, it))
    .bind(it.foreign())
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut moves: Vec<(Date, i64)> = Vec::with_capacity(rows.len());
    for (d, n) in rows {
        moves.push((s2d(&d)?, if it.lend { n } else { -n }));
    }
    let peers: Vec<&Item> = items
        .iter()
        .filter(|x| {
            (x.active() || x.id == it.id)
                && x.account == it.account
                && x.lender_code == it.lender_code
                && x.currency == it.currency
        })
        .collect();
    let mut out = Vec::new();
    let (mut next, mut pair) = (0usize, 0i64);
    let mut day = from;
    let lag = it.day_rule == "last";
    while day <= to {
        while next < moves.len() && (moves[next].0 < day || (!lag && moves[next].0 == day)) {
            pair += moves[next].1;
            next += 1;
        }
        let live: Vec<&Item> = peers.iter().copied().filter(|x| x.start <= day).collect();
        let plans: Vec<LoanPlan> = live.iter().map(|x| x.plan()).collect();
        let part = allocate(pair, &plans);
        let balance = live
            .iter()
            .zip(&part)
            .find(|(x, _)| x.id == it.id)
            .map_or(0, |(_, p)| *p);
        out.push((day, balance, it.rate_on(day).to_owned()));
        match day.next_day() {
            Some(d) => day = d,
            None => break,
        }
    }
    Ok(out)
}

async fn last_to(c: &mut SqliteConnection, id: i64) -> Result<Option<Date>, AppError> {
    let d: Option<String> =
        sqlx::query_scalar("SELECT MAX(to_date) FROM loan_interest WHERE contract_id = ?1")
            .bind(id)
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
    d.map(|s| s2d(&s)).transpose()
}

struct Gap {
    from: Date,
    to: Date,
    interest: i64,
}

impl Gap {
    fn text(&self) -> String {
        format!(
            "Từ {} đến {} có dư nợ chưa tính lãi (khoảng {} đồng).",
            vn(self.from),
            vn(self.to),
            self.interest
        )
    }
}

async fn gap_before(
    c: &mut SqliteConnection,
    items: &[Item],
    it: &Item,
    start: Date,
) -> Result<Option<Gap>, AppError> {
    let due = match last_to(c, it.id).await? {
        Some(done) => done.next_day().unwrap_or(done),
        None => it
            .start
            .max(crate::load::settings(c).await?.books_start_date),
    };
    let Some(until) = start.previous_day().filter(|d| *d >= due) else {
        return Ok(None);
    };
    let days = daily(c, items, it, due, until).await?;
    let missed = interest_segments(&days, it.day_basis);
    let (Some(first), Some(last)) = (missed.first(), missed.last()) else {
        return Ok(None);
    };
    Ok(Some(Gap {
        from: s2d(&first.from)?,
        to: s2d(&last.to)?,
        interest: missed.iter().map(|s| s.interest).sum(),
    }))
}

async fn line_of(
    c: &mut SqliteConnection,
    items: &[Item],
    it: &Item,
    names: &BTreeMap<String, String>,
    from: Date,
    to: Date,
) -> Result<(LoanInterestLine, Option<Gap>), AppError> {
    let mut start = from.max(it.start);
    let mut note = String::new();
    if let Some(done) = last_to(c, it.id).await? {
        let after = done.next_day().unwrap_or(done);
        if after > start {
            start = after;
            note = format!("Đã tính lãi đến hết ngày {}.", vn(done));
        }
    }
    let (interest, accrual) =
        interest_accounts(c, it.lend, &it.interest_account, &it.accrual_account).await?;
    let mut gap = None;
    let segments = if start > to {
        if it.start > to {
            note = format!("Khế ước bắt đầu từ {}, sau kỳ tính.", vn(it.start));
        }
        Vec::new()
    } else {
        let days = daily(c, items, it, start, to).await?;
        let s = interest_segments(&days, it.day_basis);
        if s.is_empty() {
            note = if it.rate.trim().is_empty() && it.rates.is_empty() {
                "Khế ước chưa khai lãi suất.".into()
            } else {
                "Không có dư nợ trong kỳ.".into()
            };
        } else if to > it.maturity {
            note = "Kỳ tính có ngày sau ngày đáo hạn: VAB vẫn dùng lãi suất trong hạn, hãy đối chiếu lãi quá hạn của ngân hàng.".into();
        }
        gap = gap_before(c, items, it, start).await?;
        if let Some(g) = &gap {
            let hint =
                "Hãy tính khoảng này trước, hoặc ghi lý do nếu lãi đã ghi bằng chứng từ khác.";
            note = format!("{} {hint} {note}", g.text()).trim_end().to_owned();
        }
        s
    };
    let units: i64 = segments.iter().map(|s| s.interest).sum();
    let (mut computed, mut computed_fc, mut rate_fx) = (units, None, String::new());
    if it.foreign() {
        let money = fx::Fx::load(c, &it.currency).await?;
        computed_fc = Some(units);
        computed = 0;
        if let Some(rate) = money.rate(c, "", to).await? {
            computed = money.dong(units, rate)?;
            rate_fx = rate.to_string();
        }
    }
    let line = LoanInterestLine {
        currency: it.currency.clone(),
        computed_fc,
        rate_fx,
        contract_id: it.id,
        code: it.code.clone(),
        name: it.name.clone(),
        side: side_of(it.lend).to_owned(),
        lender_code: it.lender_code.clone(),
        lender_name: names.get(&it.lender_code).cloned().unwrap_or_default(),
        from: d2s(start.min(to)),
        to: d2s(to),
        computed,
        segments,
        interest_account: interest,
        accrual_account: accrual,
        note,
    };
    Ok((line, gap))
}

pub(super) fn vn(d: Date) -> String {
    format!("{:02}/{:02}/{}", d.day(), d.month() as u8, d.year())
}

fn check_range(from: Date, to: Date) -> Result<(), AppError> {
    if from > to {
        return Err(bad("Từ ngày phải trước hoặc bằng đến ngày."));
    }
    if (to - from).whole_days() > MAX_DAYS {
        return Err(bad("Mỗi lần tính lãi tối đa ba năm."));
    }
    Ok(())
}

pub(super) async fn object_id(c: &mut SqliteConnection, code: &str) -> Result<ObjectId, AppError> {
    let id: Vec<u8> = sqlx::query_scalar("SELECT id FROM accounting_object WHERE code = ?1")
        .bind(code)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?
        .ok_or_else(|| bad(format!("Không còn đối tượng {code} trong danh mục.")))?;
    Ok(ObjectId::from_uuid(uuid_of(&id)?))
}

const VIEW: &str = "SELECT i.id, i.contract_id, k.code, i.from_date, i.to_date, i.computed, i.amount, i.note, i.segments, i.voucher_id, v.voucher_no, i.amount_fc, i.rate_fx \
    FROM loan_interest i JOIN loan_contract k ON k.id = i.contract_id JOIN voucher v ON v.id = i.voucher_id";

pub(super) async fn runs(
    c: &mut SqliteConnection,
    contract: Option<i64>,
    id: Option<i64>,
) -> Result<Vec<LoanInterestView>, AppError> {
    let rows = sqlx::query(crate::sqlsafe::sql(&[
        VIEW,
        " WHERE (?1 IS NULL OR i.contract_id = ?1) AND (?2 IS NULL OR i.id = ?2) ORDER BY i.to_date DESC, i.id DESC",
    ]))
    .bind(contract)
    .bind(id)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    rows.iter()
        .map(|r| {
            Ok(LoanInterestView {
                id: col(r, "id")?,
                contract_id: col(r, "contract_id")?,
                code: col(r, "code")?,
                from: col(r, "from_date")?,
                to: col(r, "to_date")?,
                computed: col(r, "computed")?,
                amount: col(r, "amount")?,
                note: col(r, "note")?,
                segments: serde_json::from_str(&col::<String>(r, "segments")?)
                    .map_err(AppError::internal)?,
                voucher_id: get_voucher_id(r, "voucher_id")?.to_string(),
                voucher_no: col(r, "voucher_no")?,
                amount_fc: col(r, "amount_fc")?,
                rate_fx: col(r, "rate_fx")?,
            })
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn post(
    c: &mut SqliteConnection,
    actor: &Actor,
    voucher_type: &str,
    voucher_no: Option<String>,
    date: Date,
    memo: String,
    object: ObjectId,
    lines: Vec<VoucherLineInput>,
    foreign: Option<(String, String)>,
) -> Result<(VoucherId, String), AppError> {
    let mut v = pks(date, memo, lines);
    if let Some((currency, rate)) = foreign {
        v.currency = Some(currency);
        v.exchange_rate = Some(rate);
        v.rate_reason = "Tỷ giá ghi nhận lãi khế ước".into();
    }
    v.voucher_type = voucher_type.to_owned();
    v.voucher_no = voucher_no;
    v.object_id = Some(object);
    let saved = save_in_tx(c, actor, None, &v, None).await?;
    act_in_tx(
        c,
        actor,
        saved.voucher.id,
        WorkflowAction::SelfPost,
        "",
        None,
    )
    .await?;
    Ok((
        saved.voucher.id,
        saved.voucher.voucher_no.as_str().to_owned(),
    ))
}

pub(crate) struct LoanFlow {
    pub(crate) date: Date,
    pub(crate) code: String,
    pub(crate) name: String,
    pub(crate) money_in: bool,
    pub(crate) principal: bool,
    pub(crate) amount: i64,
}

pub(crate) async fn future_flows(
    c: &mut SqliteConnection,
    as_of: Date,
    to: Date,
) -> Result<Vec<LoanFlow>, AppError> {
    let items = load(c).await?;
    let s = split(c, &items, as_of).await?;
    let accrued = accruals(c).await?;
    let accrued_fc = accruals_fc(c).await?;
    let mut out = Vec::new();
    for it in items.iter().filter(|x| x.active()) {
        let per = s.per.get(&it.id).copied().unwrap_or_default();
        let balance = per.balance_fc.unwrap_or(per.balance);
        let (open_dong, done) = accrued.get(&it.id).cloned().unwrap_or_default();
        let open = if it.foreign() {
            accrued_fc.get(&it.id).copied().unwrap_or(0)
        } else {
            open_dong
        };
        let mut flow = |date: Date, principal: bool, amount: i64| {
            let amount = if it.foreign() {
                fx::share(per.balance, amount, balance)
            } else {
                amount
            };
            if amount > 0 {
                out.push(LoanFlow {
                    date,
                    code: it.code.clone(),
                    name: it.name.clone(),
                    money_in: it.lend,
                    principal,
                    amount,
                });
            }
        };
        let schedule = remaining_schedule(balance, &it.plan());
        for (d, a) in schedule.iter().filter(|(d, _)| *d <= to) {
            flow(*d, true, *a);
        }
        let first = as_of.next_day().unwrap_or(as_of);
        let mut day = match s2d(&done).ok().and_then(Date::next_day) {
            Some(d) if d > it.start => d,
            _ => it.start,
        };
        let floor = first.replace_day(1).unwrap_or(first);
        if done.is_empty() && day < floor {
            day = floor;
        }
        let mut carry = open.max(0);
        let mut month: Vec<(Date, i64, String)> = Vec::new();
        while day <= to {
            let paid: i64 = schedule
                .iter()
                .filter(|(d, _)| *d > as_of && *d <= day)
                .map(|x| x.1)
                .sum();
            month.push((day, balance - paid, it.rate_on(day).to_owned()));
            let next = day.next_day();
            let month_end = next.is_none_or(|n| n.month() != day.month());
            if day >= first && (month_end || day == it.maturity) {
                let sum: i64 = interest_segments(&month, it.day_basis)
                    .iter()
                    .map(|x| x.interest)
                    .sum();
                flow(day, false, sum + carry);
                carry = 0;
                month.clear();
            }
            match next {
                Some(n) => day = n,
                None => break,
            }
        }
    }
    Ok(out)
}

impl Db {
    pub(crate) async fn loan_interest_preview(
        &self,
        _actor: &Actor,
        from: Date,
        to: Date,
    ) -> Result<Vec<LoanInterestLine>, AppError> {
        check_range(from, to)?;
        let mut r = self.read().await?;
        let items = load(&mut r).await?;
        let names = lender_names(&mut r).await?;
        let mut out = Vec::new();
        for it in items.iter().filter(|x| x.active()) {
            out.push(line_of(&mut r, &items, it, &names, from, to).await?.0);
        }
        Ok(out)
    }

    pub(crate) async fn post_loan_interest(
        &self,
        actor: &Actor,
        input: &LoanInterestInput,
    ) -> Result<Vec<LoanInterestView>, AppError> {
        check_range(input.from, input.to)?;
        if input.contracts.is_empty() {
            return Err(bad("Chọn ít nhất một khế ước để ghi lãi."));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let items = load(c).await?;
            let names = lender_names(c).await?;
            let mut out = Vec::new();
            for p in &input.contracts {
                let it = items
                    .iter()
                    .find(|x| x.id == p.contract_id)
                    .ok_or_else(|| AppError::not_found("khế ước"))?;
                if !it.active() {
                    return Err(bad(format!(
                        "Khế ước {} đã tất toán: mở lại khế ước trước khi tính lãi.",
                        it.code
                    )));
                }
                if it.start > input.to {
                    return Err(bad(format!(
                        "Khế ước {} bắt đầu từ {}, sau kỳ tính.",
                        it.code,
                        vn(it.start)
                    )));
                }
                let (l, gap) = line_of(c, &items, it, &names, input.from, input.to).await?;
                let mut fc = None;
                let mut computed = l.computed;
                let amount = if it.foreign() {
                    let money = fx::Fx::load(c, &it.currency).await?;
                    let original = p.amount_fc.or(l.computed_fc).unwrap_or(0);
                    let rate = money.rate(c, &p.rate, input.to).await?.ok_or_else(|| {
                        bad(format!(
                            "Khế ước {}: chưa có tỷ giá {} tại ngày cuối kỳ, nhập tỷ giá.",
                            it.code, it.currency
                        ))
                    })?;
                    computed = money.dong(l.computed_fc.unwrap_or(0), rate)?;
                    fc = Some((original, rate.to_string()));
                    money.dong(original.max(0), rate)?
                } else {
                    p.amount.unwrap_or(l.computed)
                };
                let start = s2d(&l.from)?;
                if last_to(c, it.id).await?.is_some_and(|d| d >= input.to) || amount <= 0 {
                    return Err(bad(format!(
                        "Khế ước {}: không có lãi để ghi. {}",
                        it.code, l.note
                    )));
                }
                let note = p.note.trim();
                let (typed, expected) = match &fc {
                    Some((original, _)) => (*original, l.computed_fc.unwrap_or(0)),
                    None => (amount, l.computed),
                };
                if typed != expected && note.is_empty() {
                    return Err(bad(format!(
                        "Khế ước {}: số lãi nhập {typed} khác số tính {expected}. Nhập lý do.",
                        it.code
                    )));
                }
                if let Some(g) = gap.as_ref().filter(|_| note.is_empty()) {
                    return Err(AppError::conflict(
                        "run_gap",
                        format!(
                            "Khế ước {}: {} Hãy tính lãi khoảng đó trước, hoặc chọn kỳ tính từ {}. Nếu lãi đã ghi bằng chứng từ khác thì nhập lý do.",
                            it.code,
                            g.text(),
                            vn(g.from)
                        ),
                    ));
                }
                let object = object_id(c, &it.lender_code).await?;
                let memo = format!(
                    "{} khế ước {} từ {} đến {}",
                    if it.lend {
                        "Lãi cho vay phải thu"
                    } else {
                        "Lãi vay phải trả"
                    },
                    it.code,
                    vn(start),
                    vn(input.to)
                );
                let line = if it.lend {
                    VoucherLineInput {
                        debit_code: Some(l.accrual_account.clone()),
                        credit_code: Some(l.interest_account.clone()),
                        debit_object: Some(object),
                        ..VoucherLineInput::default()
                    }
                } else {
                    VoucherLineInput {
                        debit_code: Some(l.interest_account.clone()),
                        credit_code: Some(l.accrual_account.clone()),
                        credit_object: Some(object),
                        ..VoucherLineInput::default()
                    }
                };
                let mut line = VoucherLineInput {
                    amount: Some(amount),
                    memo: memo.clone(),
                    dims: p.dims,
                    ..line
                };
                let foreign = match &fc {
                    Some((original, rate))
                        if super::voucher::tracks_fx(c, &l.accrual_account).await? =>
                    {
                        line.original = Some(*original);
                        Some((it.currency.clone(), rate.clone()))
                    }
                    _ => None,
                };
                let (vid, no) = post(
                    c,
                    actor,
                    "PKT",
                    None,
                    input.to,
                    memo,
                    object,
                    vec![line],
                    foreign,
                )
                .await?;
                let id = sqlx::query(
                    "INSERT INTO loan_interest (contract_id, from_date, to_date, computed, amount, segments, note, voucher_id, created_by, created_at, \
                     amount_fc, rate_fx) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
                )
                .bind(it.id)
                .bind(d2s(start))
                .bind(d2s(input.to))
                .bind(computed)
                .bind(amount)
                .bind(serde_json::to_string(&l.segments).map_err(AppError::internal)?)
                .bind(note)
                .bind(vid.blob())
                .bind(&actor.username)
                .bind(t2s(now()))
                .bind(fc.as_ref().map(|x| x.0))
                .bind(fc.as_ref().map(|x| x.1.clone()))
                .execute(&mut *c)
                .await
                .map_err(db)?
                .last_insert_rowid();
                audit::append(
                    c,
                    &actor.username,
                    "loan_interest",
                    &it.code,
                    &match &gap {
                        Some(g) => format!("{no}: {amount}. {} Lý do: {note}", g.text()),
                        None => format!("{no}: {amount}"),
                    },
                )
                .await?;
                out.extend(runs(c, None, Some(id)).await?);
            }
            Ok::<Vec<LoanInterestView>, AppError>(out)
        })
    }

    pub(crate) async fn cancel_loan_interest(
        &self,
        actor: &Actor,
        id: i64,
        input: &LoanCancelInput,
    ) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let run = runs(c, None, Some(id))
                .await?
                .pop()
                .ok_or_else(|| AppError::not_found("lần tính lãi"))?;
            let all = runs(c, Some(run.contract_id), None).await?;
            if all.first().is_some_and(|x| x.id != id) {
                return Err(AppError::conflict(
                    "loan_interest_not_last",
                    format!(
                        "Chỉ hủy được lần tính lãi gần nhất của khế ước {} (đến ngày {}).",
                        run.code, all[0].to
                    ),
                ));
            }
            let open = accruals(c).await?.get(&run.contract_id).map_or(0, |x| x.0);
            if open < run.amount {
                return Err(AppError::conflict(
                    "loan_interest_paid",
                    "Lãi của lần tính này đã được trả hoặc thu: hủy chứng từ trả nợ, thu nợ trước.",
                ));
            }
            sqlx::query("DELETE FROM loan_interest WHERE id = ?1")
                .bind(id)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            let vid: VoucherId = run.voucher_id.parse().map_err(AppError::from)?;
            act_in_tx(c, actor, vid, WorkflowAction::Cancel, &input.reason, None).await?;
            audit::append(
                c,
                &actor.username,
                "loan_interest_cancelled",
                &run.code,
                &run.voucher_no,
            )
            .await?;
            Ok::<(), AppError>(())
        })
    }

    pub(crate) async fn loan_history(
        &self,
        _actor: &Actor,
        id: i64,
    ) -> Result<LoanHistory, AppError> {
        let mut r = self.read().await?;
        Ok(LoanHistory {
            interest: runs(&mut r, Some(id), None).await?,
            vouchers: voucher::list(&mut r, Some(id), None).await?,
        })
    }
}
