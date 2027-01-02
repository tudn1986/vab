use crate::codec::*;
use crate::stock::bad;
use crate::{Db, audit, db, in_tx};
use sqlx::SqliteConnection;
use sqlx::sqlite::SqliteRow;
use time::{Date, Duration};
use vab_app::AppError;
use vab_app::cash_forecast::*;
use vab_domain::aging::open_by_due;
use vab_domain::amortization::Month;
use vab_domain::permission::Actor;

vab_app::cash_forecast_ops!(impl_port);

impl Db {
    pub fn cash_forecasts(&self) -> vab_app::service::CashForecastService<'_, Db> {
        vab_app::service::CashForecastService::new(self)
    }
}

fn ranges(as_of: Date, step: &str, count: u32) -> Result<Vec<(Date, Date)>, AppError> {
    let over = || bad("Khoảng dự báo quá dài.");
    let mut from = as_of.next_day().ok_or_else(over)?;
    let mut out = Vec::new();
    for _ in 0..count {
        let to = if step == "week" {
            let left = 7 - i64::from(from.weekday().number_from_monday());
            from.checked_add(Duration::days(left)).ok_or_else(over)?
        } else {
            Month::of(from).last_day()
        };
        out.push((from, to));
        from = to.next_day().ok_or_else(over)?;
    }
    Ok(out)
}

const PLAN: &str = "SELECT id, plan_date, direction, amount, memo, repeat, until FROM cash_plan";

fn plan_row(r: &SqliteRow) -> Result<CashPlanView, AppError> {
    Ok(CashPlanView {
        id: col(r, "id")?,
        date: col(r, "plan_date")?,
        direction: col(r, "direction")?,
        amount: col(r, "amount")?,
        memo: col(r, "memo")?,
        repeat: col(r, "repeat")?,
        until: col(r, "until")?,
    })
}

async fn plans(c: &mut SqliteConnection) -> Result<Vec<CashPlanView>, AppError> {
    sqlx::query(crate::sqlsafe::sql(&[PLAN, " ORDER BY plan_date, id"]))
        .fetch_all(&mut *c)
        .await
        .map_err(db)?
        .iter()
        .map(plan_row)
        .collect()
}

async fn plan(c: &mut SqliteConnection, id: i64) -> Result<CashPlanView, AppError> {
    let r = sqlx::query(crate::sqlsafe::sql(&[PLAN, " WHERE id = ?1"]))
        .bind(id)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?
        .ok_or_else(|| AppError::not_found("khoản thu, chi dự kiến"))?;
    plan_row(&r)
}

fn nth_date(first: Date, months: i64) -> Date {
    let last = Month::of(first).plus(months).last_day();
    last.replace_day(first.day().min(last.day()))
        .unwrap_or(last)
}

struct CheckedPlan {
    date: Date,
    memo: String,
    repeat: &'static str,
    until: String,
}

fn check_plan(i: &CashPlanInput) -> Result<CheckedPlan, AppError> {
    let date = s2d(i.date.trim()).map_err(|_| bad("Chọn ngày dự kiến."))?;
    if !matches!(i.direction.as_str(), "in" | "out") {
        return Err(bad("Chọn thu hoặc chi."));
    }
    if i.amount <= 0 {
        return Err(bad("Số tiền phải lớn hơn 0."));
    }
    let memo = i.memo.trim().to_owned();
    if memo.is_empty() || memo.chars().count() > 200 {
        return Err(bad("Nhập nội dung, tối đa 200 ký tự."));
    }
    let repeat = match i.repeat.trim() {
        "" | "none" => "none",
        "month" => "month",
        "quarter" => "quarter",
        _ => return Err(bad("Lặp lại phải là không, hằng tháng hoặc hằng quý.")),
    };
    let until = match i.until.trim() {
        "" => String::new(),
        _ if repeat == "none" => String::new(),
        d => {
            let d = s2d(d).map_err(|_| bad("Ngày kết thúc không hợp lệ."))?;
            if d < date {
                return Err(bad("Ngày kết thúc phải từ ngày dự kiến trở đi."));
            }
            d2s(d)
        }
    };
    Ok(CheckedPlan {
        date,
        memo,
        repeat,
        until,
    })
}

impl Db {
    pub(crate) async fn cash_forecast(
        &self,
        _actor: &Actor,
        as_of: Date,
        step: &str,
        count: u32,
        with_overdue: bool,
    ) -> Result<CashForecast, AppError> {
        let step = match step.trim() {
            "" | "week" => "week",
            "month" => "month",
            _ => return Err(bad("Kỳ dự báo phải là tuần hoặc tháng.")),
        };
        if count == 0 || count > if step == "week" { 53 } else { 24 } {
            return Err(bad("Số kỳ dự báo từ 1 đến 53 tuần hoặc 24 tháng."));
        }
        let ranges = ranges(as_of, step, count)?;
        let end = ranges.last().map_or(as_of, |r| r.1);
        let mut r = self.read().await?;
        let c = &mut *r;
        let accounts: Vec<(String, String, i64)> = sqlx::query_as(
            "SELECT a.code, a.name, SUM(CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END) AS bal \
             FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
             WHERE e.voided = 0 AND e.posting_date <= ?1 AND (a.code LIKE '111%' OR a.code LIKE '112%' OR a.code LIKE '113%') \
             GROUP BY a.code, a.name HAVING bal <> 0 ORDER BY a.code",
        )
        .bind(d2s(as_of))
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        let mut items: Vec<CashFlowItem> = Vec::new();
        for (account, side, source, sign, memo) in [
            ("131%", "debit", "receivable", 1, "Thu nợ khách hàng"),
            ("331%", "credit", "payable", -1, "Trả nợ nhà cung cấp"),
        ] {
            for (code, name, moves) in crate::partners::due_items(c, account, side, as_of).await? {
                for (due, amount) in open_by_due(&moves).0 {
                    if due <= end {
                        items.push(CashFlowItem {
                            date: d2s(due),
                            bucket: -1,
                            source: source.to_owned(),
                            amount: sign * amount,
                            code: code.clone(),
                            name: name.clone(),
                            memo: memo.to_owned(),
                            plan_id: None,
                        });
                    }
                }
            }
        }
        for f in crate::loans::future_flows(c, as_of, end).await? {
            items.push(CashFlowItem {
                date: d2s(f.date),
                bucket: -1,
                source: if f.principal { "loan" } else { "interest" }.to_owned(),
                amount: if f.money_in { f.amount } else { -f.amount },
                memo: match (f.money_in, f.principal) {
                    (false, true) => "Trả gốc vay",
                    (false, false) => "Lãi vay ước tính",
                    (true, true) => "Thu gốc cho vay",
                    (true, false) => "Lãi cho vay ước tính",
                }
                .to_owned(),
                code: f.code,
                name: f.name,
                plan_id: None,
            });
        }
        for (date, code, name, amount) in crate::recurring::cash_flows(c, as_of, end).await? {
            items.push(CashFlowItem {
                date: d2s(date),
                bucket: -1,
                source: "recurring".into(),
                amount,
                code,
                name,
                memo: "Chứng từ định kỳ".into(),
                plan_id: None,
            });
        }
        for p in plans(c).await? {
            let first = s2d(&p.date)?;
            let until = if p.until.is_empty() {
                end
            } else {
                s2d(&p.until)?.min(end)
            };
            let every = match p.repeat.as_str() {
                "month" => 1,
                "quarter" => 3,
                _ => 0,
            };
            let mut n = 0i64;
            loop {
                let d = nth_date(first, n * every);
                if d > until {
                    break;
                }
                if d > as_of {
                    items.push(CashFlowItem {
                        date: d2s(d),
                        bucket: -1,
                        source: "plan".into(),
                        amount: if p.direction == "in" {
                            p.amount
                        } else {
                            -p.amount
                        },
                        code: String::new(),
                        name: String::new(),
                        memo: p.memo.clone(),
                        plan_id: Some(p.id),
                    });
                }
                if every == 0 {
                    break;
                }
                n += 1;
            }
        }
        items.sort_by(|a, b| (&a.date, &a.source, &a.code).cmp(&(&b.date, &b.source, &b.code)));
        let opening: i64 = accounts.iter().map(|a| a.2).sum();
        let text: Vec<(String, String)> = ranges.iter().map(|(a, b)| (d2s(*a), d2s(*b))).collect();
        let buckets = build(opening, &text, &mut items, with_overdue);
        let overdue = |out: bool| -> i64 {
            items
                .iter()
                .filter(|i| i.bucket < 0 && (i.amount < 0) == out)
                .map(|i| i.amount.abs())
                .sum()
        };
        let low = buckets.iter().min_by_key(|b| b.closing);
        Ok(CashForecast {
            as_of: d2s(as_of),
            step: step.to_owned(),
            with_overdue,
            opening,
            accounts: accounts
                .into_iter()
                .map(|(account, name, balance)| CashAccountBalance {
                    account,
                    name,
                    balance,
                })
                .collect(),
            overdue_in: overdue(false),
            overdue_out: overdue(true),
            lowest: low.map_or(opening, |b| b.closing),
            lowest_on: low.map(|b| b.to.clone()).unwrap_or_default(),
            buckets,
            items,
        })
    }

    pub(crate) async fn list_cash_plans(
        &self,
        _actor: &Actor,
    ) -> Result<Vec<CashPlanView>, AppError> {
        let mut r = self.read().await?;
        plans(&mut r).await
    }

    pub(crate) async fn create_cash_plan(
        &self,
        actor: &Actor,
        input: &CashPlanInput,
    ) -> Result<CashPlanView, AppError> {
        let k = check_plan(input)?;
        in_tx!(self, |tx| {
            let c = tx.c();
            let id = sqlx::query(
                "INSERT INTO cash_plan (plan_date, direction, amount, memo, repeat, until, created_by, created_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
            )
            .bind(d2s(k.date))
            .bind(&input.direction)
            .bind(input.amount)
            .bind(&k.memo)
            .bind(k.repeat)
            .bind(&k.until)
            .bind(&actor.username)
            .bind(t2s(now()))
            .execute(&mut *c)
            .await
            .map_err(db)?
            .last_insert_rowid();
            audit::append(
                c,
                &actor.username,
                "cash_plan_created",
                &k.memo,
                &input.amount.to_string(),
            )
            .await?;
            plan(c, id).await
        })
    }

    pub(crate) async fn update_cash_plan(
        &self,
        actor: &Actor,
        id: i64,
        input: &CashPlanInput,
    ) -> Result<CashPlanView, AppError> {
        let k = check_plan(input)?;
        in_tx!(self, |tx| {
            let c = tx.c();
            plan(c, id).await?;
            sqlx::query(
                "UPDATE cash_plan SET plan_date = ?2, direction = ?3, amount = ?4, memo = ?5, repeat = ?6, until = ?7 WHERE id = ?1",
            )
            .bind(id)
            .bind(d2s(k.date))
            .bind(&input.direction)
            .bind(input.amount)
            .bind(&k.memo)
            .bind(k.repeat)
            .bind(&k.until)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "cash_plan_updated",
                &k.memo,
                &input.amount.to_string(),
            )
            .await?;
            plan(c, id).await
        })
    }

    pub(crate) async fn delete_cash_plan(&self, actor: &Actor, id: i64) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let old = plan(c, id).await?;
            sqlx::query("DELETE FROM cash_plan WHERE id = ?1")
                .bind(id)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            audit::append(c, &actor.username, "cash_plan_deleted", &old.memo, "").await?;
            Ok::<(), AppError>(())
        })
    }
}
