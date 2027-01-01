use crate::assets::account_ok;
use crate::codec::*;
use crate::stock::{bad, pks};
use crate::vouchers::{act_in_tx, save_in_tx};
use crate::{Db, audit, db, in_tx};
use sqlx::SqliteConnection;
use time::Date;
use vab_app::AppError;
use vab_app::cit::*;
use vab_app::input::VoucherLineInput;
use vab_app::stock::StockCancelInput;
use vab_domain::cit as rules;
use vab_domain::period::fiscal_year_ranges;
use vab_domain::permission::Actor;
use vab_domain::workflow::WorkflowAction;
use vab_domain::{VoucherId, VoucherStatus};

const PERIODS: [&str; 5] = ["Q1", "Q2", "Q3", "Q4", "Y"];

fn rank(period: &str) -> Result<usize, AppError> {
    PERIODS
        .iter()
        .position(|p| *p == period)
        .map(|i| i + 1)
        .ok_or_else(|| bad("Kỳ phải là Q1, Q2, Q3, Q4 hoặc Y (quyết toán năm)."))
}

fn range(year: i32, period: &str, start_month: u8) -> Result<(Date, Date), AppError> {
    let months = fiscal_year_ranges(year, start_month).map_err(|_| bad("Năm không hợp lệ."))?;
    let last = match period {
        "Q1" => 2,
        "Q2" => 5,
        "Q3" => 8,
        _ => 11,
    };
    Ok((months[0].0, months[last].1))
}

async fn fy_start(c: &mut SqliteConnection) -> Result<u8, AppError> {
    let m: i64 = sqlx::query_scalar("SELECT fy_start_month FROM accounting_settings WHERE id = 1")
        .fetch_one(&mut *c)
        .await
        .map_err(db)?;
    u8::try_from(m).map_err(AppError::internal)
}

fn span(from: Date, to: Date) -> String {
    if from.month() == time::Month::January {
        return String::new();
    }
    let d = |x: Date| format!("{:02}/{:02}/{:04}", x.day(), u8::from(x.month()), x.year());
    format!(" ({} - {})", d(from), d(to))
}

async fn setting(c: &mut SqliteConnection) -> Result<CitSetting, AppError> {
    let r: (i64, String, String) =
        sqlx::query_as("SELECT rate_bp, acct_expense, acct_payable FROM cit_setting WHERE id = 1")
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
    Ok(CitSetting {
        rate_bp: r.0,
        acct_expense: r.1,
        acct_payable: r.2,
    })
}

async fn profit(c: &mut SqliteConnection, from: Date, to: Date) -> Result<i64, AppError> {
    sqlx::query_scalar(crate::sqlsafe::sql(&[
        "SELECT COALESCE(SUM(CASE l.side WHEN 'C' THEN l.amount ELSE -l.amount END), 0) \
         FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
         WHERE e.voided = 0 AND e.posting_date BETWEEN ?1 AND ?2 \
         AND substr(a.code, 1, 1) IN ('5','6','7','8') \
         AND a.code NOT LIKE '821%' AND a.code NOT LIKE '621%' AND a.code NOT LIKE '622%' \
         AND a.code NOT LIKE '623%' AND a.code NOT LIKE '627%' AND ",
        crate::ledger_read::TURNOVER_ONLY,
    ]))
    .bind(d2s(from))
    .bind(d2s(to))
    .fetch_one(&mut *c)
    .await
    .map_err(db)
}

struct Plan {
    year: i32,
    period: String,
    from: Date,
    to: Date,
    profit: i64,
    add: i64,
    sub: i64,
    loss_used: i64,
    uses: Vec<(i32, i64)>,
    taxable: i64,
    rate_bp: i64,
    tax_ytd: i64,
    paid_before: i64,
    due: i64,
}

impl Plan {
    fn view(&self, id: i64, voucher_no: Option<String>, status: &str) -> CitRunView {
        CitRunView {
            id,
            year: self.year,
            period: self.period.clone(),
            from: d2s(self.from),
            to: d2s(self.to),
            accounting_profit: self.profit,
            add_total: self.add,
            sub_total: self.sub,
            loss_used: self.loss_used,
            taxable_income: self.taxable,
            rate_bp: self.rate_bp,
            tax_ytd: self.tax_ytd,
            paid_before: self.paid_before,
            due: self.due,
            voucher_no,
            status: status.to_owned(),
            losses: self
                .uses
                .iter()
                .map(|(y, a)| CitLossUse {
                    year: *y,
                    amount: *a,
                })
                .collect(),
            loss_carried: if self.period == "Y" && self.taxable < 0 {
                -self.taxable
            } else {
                0
            },
        }
    }
}

async fn plan(c: &mut SqliteConnection, year: i32, period: &str) -> Result<Plan, AppError> {
    let r = rank(period)?;
    let (from, to) = range(year, period, fy_start(c).await?)?;
    let s = setting(c).await?;
    let profit = profit(c, from, to).await?;
    let adj = |dir: &'static str| {
        sqlx::query_scalar::<_, i64>(
            "SELECT COALESCE(SUM(amount), 0) FROM cit_adjustment WHERE direction = ?1 AND adj_date BETWEEN ?2 AND ?3",
        )
        .bind(dir)
        .bind(d2s(from))
        .bind(d2s(to))
    };
    let add = adj("add").fetch_one(&mut *c).await.map_err(db)?;
    let sub = adj("sub").fetch_one(&mut *c).await.map_err(db)?;
    let before_loss = profit + add - sub;
    let (loss_used, uses) = if period == "Y" {
        let losses: Vec<(i32, i64)> = sqlx::query_as::<_, (i64, i64)>(
            "SELECT l.year, l.amount - COALESCE((SELECT SUM(u.amount) FROM cit_loss_use u \
             JOIN cit_run r ON r.id = u.run_id AND r.status = 'posted' WHERE u.loss_year = l.year), 0) \
             FROM cit_loss l ORDER BY l.year",
        )
        .fetch_all(&mut *c)
        .await
        .map_err(db)?
        .into_iter()
        .filter_map(|(y, left)| i32::try_from(y).ok().map(|y| (y, left)))
        .collect();
        rules::use_losses(before_loss, year, &losses)
    } else {
        (0, Vec::new())
    };
    let taxable = before_loss - loss_used;
    let tax_ytd = rules::tax(taxable, s.rate_bp);
    let (paid_before, later): (i64, i64) = sqlx::query_as(
        "SELECT COALESCE(SUM(due), 0), COALESCE(SUM(CASE WHEN period IN ('Q1','Q2','Q3','Q4','Y') AND \
         (CASE period WHEN 'Q1' THEN 1 WHEN 'Q2' THEN 2 WHEN 'Q3' THEN 3 WHEN 'Q4' THEN 4 ELSE 5 END) >= ?2 THEN 1 ELSE 0 END), 0) \
         FROM cit_run WHERE year = ?1 AND status = 'posted'",
    )
    .bind(i64::from(year))
    .bind(i64::try_from(r).unwrap_or(5))
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    if later > 0 {
        return Err(AppError::conflict(
            "cit_period_order",
            "Năm này đã có lần tính thuế cùng kỳ hoặc kỳ sau. Hãy hủy các lần đó trước, hoặc chọn kỳ sau.",
        ));
    }
    let other: Option<(String, String)> = sqlx::query_as(
        "SELECT from_date, to_date FROM cit_run WHERE year = ?1 AND status = 'posted' AND from_date <> ?2 LIMIT 1",
    )
    .bind(i64::from(year))
    .bind(d2s(from))
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    if let Some((a, b)) = other {
        return Err(AppError::conflict(
            "cit_period_order",
            format!(
                "Năm {year} đã ghi sổ thuế TNDN cho khoảng {a} - {b}, không theo năm tài chính bắt đầu {}. Hãy hủy các lần tính đó rồi tính lại.",
                d2s(from)
            ),
        ));
    }
    Ok(Plan {
        year,
        period: period.to_owned(),
        from,
        to,
        profit,
        add,
        sub,
        loss_used,
        uses,
        taxable,
        rate_bp: s.rate_bp,
        tax_ytd,
        paid_before,
        due: tax_ytd - paid_before,
    })
}

const RUN_SELECT: &str = "SELECT r.id, r.year, r.period, r.from_date, r.to_date, r.accounting_profit, r.add_total, \
    r.sub_total, r.loss_used, r.taxable_income, r.rate_bp, r.tax_ytd, r.paid_before, r.due, r.status, \
    (SELECT COALESCE(vv.voucher_no, e.voucher_no) FROM ledger_entry e LEFT JOIN voucher vv ON vv.id = e.voucher_id WHERE e.voucher_id = r.voucher_id AND e.kind <> 'reversal' LIMIT 1) AS vno \
    FROM cit_run r";

async fn run_view(c: &mut SqliteConnection, id: i64) -> Result<CitRunView, AppError> {
    let r = sqlx::query(crate::sqlsafe::sql(&[RUN_SELECT, " WHERE r.id = ?1"]))
        .bind(id)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?
        .ok_or_else(|| AppError::not_found("lần tính thuế TNDN"))?;
    let uses: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT loss_year, amount FROM cit_loss_use WHERE run_id = ?1 ORDER BY loss_year",
    )
    .bind(id)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let taxable: i64 = col(&r, "taxable_income")?;
    let period: String = col(&r, "period")?;
    Ok(CitRunView {
        id,
        year: i32::try_from(col::<i64>(&r, "year")?).unwrap_or(0),
        loss_carried: if period == "Y" && taxable < 0 {
            -taxable
        } else {
            0
        },
        period,
        from: col(&r, "from_date")?,
        to: col(&r, "to_date")?,
        accounting_profit: col(&r, "accounting_profit")?,
        add_total: col(&r, "add_total")?,
        sub_total: col(&r, "sub_total")?,
        loss_used: col(&r, "loss_used")?,
        taxable_income: taxable,
        rate_bp: col(&r, "rate_bp")?,
        tax_ytd: col(&r, "tax_ytd")?,
        paid_before: col(&r, "paid_before")?,
        due: col(&r, "due")?,
        voucher_no: col(&r, "vno")?,
        status: col(&r, "status")?,
        losses: uses
            .into_iter()
            .map(|(y, a)| CitLossUse {
                year: i32::try_from(y).unwrap_or(0),
                amount: a,
            })
            .collect(),
    })
}

async fn adjustments_of(
    c: &mut SqliteConnection,
    year: i32,
) -> Result<Vec<CitAdjustmentView>, AppError> {
    let (from, to) = range(year, "Y", fy_start(c).await?)?;
    let rows: Vec<(i64, String, String, i64, String, String)> = sqlx::query_as(
        "SELECT id, adj_date, direction, amount, reason, category FROM cit_adjustment WHERE adj_date BETWEEN ?1 AND ?2 ORDER BY adj_date, id",
    )
    .bind(d2s(from))
    .bind(d2s(to))
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    Ok(rows
        .into_iter()
        .map(
            |(id, date, direction, amount, reason, category)| CitAdjustmentView {
                id,
                date,
                direction,
                amount,
                reason,
                category,
            },
        )
        .collect())
}

async fn ensure_adjustable(c: &mut SqliteConnection, date: Date) -> Result<(), AppError> {
    let closed: Option<String> = sqlx::query_scalar(
        "SELECT MAX(to_date) FROM cit_run WHERE status = 'posted' AND from_date <= ?1 AND to_date >= ?1",
    )
    .bind(d2s(date))
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    if closed.is_some() {
        return Err(AppError::conflict(
            "cit_period_posted",
            "Ngày này thuộc kỳ tính thuế TNDN đã ghi sổ. Hãy hủy lần tính đó trước khi sửa điều chỉnh.",
        ));
    }
    Ok(())
}

impl Db {
    pub(crate) async fn cit_setting(&self, _actor: &Actor) -> Result<CitSetting, AppError> {
        let mut c = self.write_conn().await?;
        setting(&mut c).await
    }

    pub(crate) async fn set_cit_setting(
        &self,
        actor: &Actor,
        input: &CitSetting,
    ) -> Result<CitSetting, AppError> {
        if !(0..=10_000).contains(&input.rate_bp) {
            return Err(bad("Thuế suất phải từ 0 đến 100 %."));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            account_ok(
                c,
                input.acct_expense.trim(),
                "chi phí thuế TNDN",
                &["expense"],
            )
            .await?;
            account_ok(
                c,
                input.acct_payable.trim(),
                "thuế TNDN phải nộp",
                &["liability"],
            )
            .await?;
            sqlx::query("UPDATE cit_setting SET rate_bp = ?1, acct_expense = ?2, acct_payable = ?3 WHERE id = 1")
                .bind(input.rate_bp)
                .bind(input.acct_expense.trim())
                .bind(input.acct_payable.trim())
                .execute(&mut *c)
                .await
                .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "cit_setting",
                &input.rate_bp.to_string(),
                "",
            )
            .await?;
            Ok::<(), AppError>(())
        })?;
        self.cit_setting(actor).await
    }

    pub(crate) async fn add_cit_adjustment(
        &self,
        actor: &Actor,
        input: &CitAdjustmentInput,
    ) -> Result<CitAdjustmentView, AppError> {
        if !matches!(input.direction.as_str(), "add" | "sub") {
            return Err(bad("Loại điều chỉnh phải là add (tăng) hoặc sub (giảm)."));
        }
        if input.amount <= 0 {
            return Err(bad("Số tiền điều chỉnh phải lớn hơn 0."));
        }
        if input.reason.trim().is_empty() {
            return Err(bad("Phải nhập lý do điều chỉnh."));
        }
        let category = if input.category.trim().is_empty() {
            rules::default_category(&input.direction).to_owned()
        } else {
            input.category.trim().to_owned()
        };
        if !rules::category_ok(&input.direction, &category) {
            return Err(bad(
                "Chỉ tiêu tờ khai 03/TNDN không hợp với loại điều chỉnh (tăng: B2..B7; giảm: B9..B12, B12a, C2).",
            ));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            ensure_adjustable(c, input.date).await?;
            let id = sqlx::query(
                "INSERT INTO cit_adjustment (adj_date, direction, amount, reason, category, created_by, created_at) VALUES (?1,?2,?3,?4,?5,?6,?7)",
            )
            .bind(d2s(input.date))
            .bind(&input.direction)
            .bind(input.amount)
            .bind(input.reason.trim())
            .bind(&category)
            .bind(&actor.username)
            .bind(t2s(now()))
            .execute(&mut *c)
            .await
            .map_err(db)?
            .last_insert_rowid();
            audit::append(
                c,
                &actor.username,
                "cit_adjustment_added",
                &d2s(input.date),
                &input.amount.to_string(),
            )
            .await?;
            Ok::<CitAdjustmentView, AppError>(CitAdjustmentView {
                id,
                date: d2s(input.date),
                direction: input.direction.clone(),
                amount: input.amount,
                reason: input.reason.trim().to_owned(),
                category: category.clone(),
            })
        })
    }

    pub(crate) async fn cit_adjustments(
        &self,
        _actor: &Actor,
        year: i32,
    ) -> Result<Vec<CitAdjustmentView>, AppError> {
        let mut r = self.read().await?;
        adjustments_of(&mut r, year).await
    }

    pub(crate) async fn delete_cit_adjustment(
        &self,
        actor: &Actor,
        id: i64,
    ) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let date: Option<String> =
                sqlx::query_scalar("SELECT adj_date FROM cit_adjustment WHERE id = ?1")
                    .bind(id)
                    .fetch_optional(&mut *c)
                    .await
                    .map_err(db)?;
            let Some(date) = date else {
                return Err(AppError::not_found("điều chỉnh thuế TNDN"));
            };
            ensure_adjustable(c, s2d(&date)?).await?;
            sqlx::query("DELETE FROM cit_adjustment WHERE id = ?1")
                .bind(id)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            audit::append(c, &actor.username, "cit_adjustment_deleted", &date, "").await?;
            Ok::<(), AppError>(())
        })
    }

    pub(crate) async fn cit_return_inputs(
        &self,
        _actor: &Actor,
        year: i32,
    ) -> Result<CitReturnInputs, AppError> {
        let mut r = self.read().await?;
        let c: &mut SqliteConnection = &mut r;
        let start = fy_start(c).await?;
        if start != 1 {
            return Err(bad(format!(
                "Tờ khai 03/TNDN chưa hỗ trợ năm tài chính bắt đầu từ tháng {start}. Lấy số ở Thuế ▸ Thuế TNDN (đã tính theo năm tài chính) rồi lập tờ khai trên HTKK."
            )));
        }
        let (from, to) = range(year, "Y", start)?;
        let s = setting(c).await?;
        let profit = profit(c, from, to).await?;
        let adjustments = adjustments_of(c, year).await?;
        let losses: Vec<(i64, i64, i64, i64)> = sqlx::query_as(
            "SELECT l.year, l.amount, \
               COALESCE((SELECT SUM(u.amount) FROM cit_loss_use u JOIN cit_run r ON r.id = u.run_id AND r.status = 'posted' \
                         WHERE u.loss_year = l.year AND r.year < ?1), 0), \
               COALESCE((SELECT SUM(u.amount) FROM cit_loss_use u JOIN cit_run r ON r.id = u.run_id AND r.status = 'posted' \
                         WHERE u.loss_year = l.year AND r.year = ?1), 0) \
             FROM cit_loss l JOIN cit_run lr ON lr.id = l.run_id AND lr.status = 'posted' WHERE l.year < ?1 ORDER BY l.year",
        )
        .bind(i64::from(year))
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        let run_id: Option<i64> = sqlx::query_scalar(
            "SELECT id FROM cit_run WHERE year = ?1 AND period = 'Y' AND status = 'posted'",
        )
        .bind(i64::from(year))
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?;
        let year_run = match run_id {
            Some(id) => Some(run_view(c, id).await?),
            None => None,
        };
        let provisional_recorded: i64 = sqlx::query_scalar(
            "SELECT COALESCE(SUM(due), 0) FROM cit_run WHERE year = ?1 AND status = 'posted' AND period IN ('Q1','Q2','Q3','Q4')",
        )
        .bind(i64::from(year))
        .fetch_one(&mut *c)
        .await
        .map_err(db)?;
        Ok(CitReturnInputs {
            year,
            profit,
            rate_bp: s.rate_bp,
            adjustments,
            losses: losses
                .into_iter()
                .map(|(y, amount, used_before, used_now)| CitLossYear {
                    year: i32::try_from(y).unwrap_or(0),
                    amount,
                    used_before,
                    used_now,
                })
                .collect(),
            year_run,
            provisional_recorded,
        })
    }

    pub(crate) async fn cit_preview(
        &self,
        _actor: &Actor,
        input: &CitRunInput,
    ) -> Result<CitRunView, AppError> {
        let mut c = self.write_conn().await?;
        Ok(plan(&mut c, input.year, &input.period)
            .await?
            .view(0, None, "preview"))
    }

    pub(crate) async fn cit_runs(
        &self,
        _actor: &Actor,
        year: i32,
    ) -> Result<Vec<CitRunView>, AppError> {
        let mut c = self.write_conn().await?;
        let ids: Vec<i64> =
            sqlx::query_scalar("SELECT id FROM cit_run WHERE year = ?1 ORDER BY id DESC")
                .bind(i64::from(year))
                .fetch_all(&mut *c)
                .await
                .map_err(db)?;
        let mut out = Vec::new();
        for id in ids {
            out.push(run_view(&mut c, id).await?);
        }
        Ok(out)
    }

    pub(crate) async fn cit_post(
        &self,
        actor: &Actor,
        input: &CitRunInput,
    ) -> Result<CitRunView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let p = plan(c, input.year, &input.period).await?;
            let s = setting(c).await?;
            let mut voucher: Option<(VoucherId, String)> = None;
            if p.due != 0 {
                account_ok(c, &s.acct_expense, "chi phí thuế TNDN", &["expense"]).await?;
                account_ok(c, &s.acct_payable, "thuế TNDN phải nộp", &["liability"]).await?;
                let label = if p.period == "Y" {
                    format!("quyết toán năm {}", p.year)
                } else {
                    format!("tạm tính {} năm {}", p.period, p.year)
                };
                let memo = format!("Thuế TNDN {label}{}", span(p.from, p.to));
                let (debit, credit) = if p.due > 0 {
                    (s.acct_expense.clone(), s.acct_payable.clone())
                } else {
                    (s.acct_payable.clone(), s.acct_expense.clone())
                };
                let line = VoucherLineInput {
                    debit_code: Some(debit),
                    credit_code: Some(credit),
                    amount: Some(p.due.abs()),
                    memo: memo.clone(),
                    ..Default::default()
                };
                let saved = save_in_tx(c, actor, None, &pks(p.to, memo, vec![line]), None).await?;
                if saved.voucher.status != VoucherStatus::Posted {
                    act_in_tx(
                        c,
                        actor,
                        saved.voucher.id,
                        WorkflowAction::SelfPost,
                        "",
                        None,
                    )
                    .await?;
                }
                voucher = Some((
                    saved.voucher.id,
                    saved.voucher.voucher_no.as_str().to_owned(),
                ));
            }
            let id = sqlx::query(
                "INSERT INTO cit_run (year, period, from_date, to_date, accounting_profit, add_total, sub_total, loss_used, \
                 taxable_income, rate_bp, tax_ytd, paid_before, due, voucher_id, status, created_by, created_at) \
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,'posted',?15,?16)",
            )
            .bind(i64::from(p.year))
            .bind(&p.period)
            .bind(d2s(p.from))
            .bind(d2s(p.to))
            .bind(p.profit)
            .bind(p.add)
            .bind(p.sub)
            .bind(p.loss_used)
            .bind(p.taxable)
            .bind(p.rate_bp)
            .bind(p.tax_ytd)
            .bind(p.paid_before)
            .bind(p.due)
            .bind(voucher.as_ref().map(|(v, _)| v.as_uuid().as_bytes().to_vec()))
            .bind(&actor.username)
            .bind(t2s(now()))
            .execute(&mut *c)
            .await
            .map_err(db)?
            .last_insert_rowid();
            for (y, amount) in &p.uses {
                sqlx::query(
                    "INSERT INTO cit_loss_use (run_id, loss_year, amount) VALUES (?1,?2,?3)",
                )
                .bind(id)
                .bind(i64::from(*y))
                .bind(*amount)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            }
            if p.period == "Y" && p.taxable < 0 {
                sqlx::query(
                    "INSERT OR REPLACE INTO cit_loss (year, amount, run_id) VALUES (?1,?2,?3)",
                )
                .bind(i64::from(p.year))
                .bind(-p.taxable)
                .bind(id)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            }
            audit::append(
                c,
                &actor.username,
                "cit_posted",
                &format!("{}:{}", p.year, p.period),
                &p.due.to_string(),
            )
            .await?;
            run_view(c, id).await
        })
    }

    pub(crate) async fn cit_cancel(
        &self,
        actor: &Actor,
        id: i64,
        input: &StockCancelInput,
    ) -> Result<CitRunView, AppError> {
        if input.reason.trim().is_empty() {
            return Err(AppError::bad_request(
                "reason_required",
                "Phải nhập lý do hủy.",
            ));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let row: Option<(i64, String, Option<Vec<u8>>, String)> = sqlx::query_as(
                "SELECT year, period, voucher_id, status FROM cit_run WHERE id = ?1",
            )
            .bind(id)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
            let Some((year, period, vid, status)) = row else {
                return Err(AppError::not_found("lần tính thuế TNDN"));
            };
            if status != "posted" {
                return Err(AppError::conflict(
                    "already_cancelled",
                    "Lần tính thuế này đã được hủy.",
                ));
            }
            let latest: Option<i64> = sqlx::query_scalar(
                "SELECT id FROM cit_run WHERE year = ?1 AND status = 'posted' \
                 ORDER BY CASE period WHEN 'Q1' THEN 1 WHEN 'Q2' THEN 2 WHEN 'Q3' THEN 3 WHEN 'Q4' THEN 4 ELSE 5 END DESC LIMIT 1",
            )
            .bind(year)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
            if latest != Some(id) {
                return Err(AppError::conflict(
                    "not_latest_cit",
                    "Chỉ hủy được lần tính thuế TNDN gần nhất của năm. Hãy hủy các kỳ sau nó trước.",
                ));
            }
            if period == "Y" {
                let used: i64 = sqlx::query_scalar(
                    "SELECT COUNT(*) FROM cit_loss_use u JOIN cit_run r ON r.id = u.run_id AND r.status = 'posted' \
                     WHERE u.loss_year = ?1",
                )
                .bind(year)
                .fetch_one(&mut *c)
                .await
                .map_err(db)?;
                if used > 0 {
                    return Err(AppError::conflict(
                        "cit_loss_in_use",
                        "Khoản lỗ của năm này đã được bù ở năm sau. Hãy hủy quyết toán năm sau trước.",
                    ));
                }
            }
            if let Some(v) = vid {
                act_in_tx(
                    c,
                    actor,
                    VoucherId::from_uuid(uuid_of(&v)?),
                    WorkflowAction::Cancel,
                    &input.reason,
                    input.date,
                )
                .await?;
            }
            sqlx::query("DELETE FROM cit_loss_use WHERE run_id = ?1")
                .bind(id)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            sqlx::query("DELETE FROM cit_loss WHERE run_id = ?1")
                .bind(id)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            sqlx::query("UPDATE cit_run SET status = 'cancelled' WHERE id = ?1")
                .bind(id)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "cit_cancelled",
                &format!("{year}:{period}"),
                &input.reason,
            )
            .await?;
            run_view(c, id).await
        })
    }
}

vab_app::cit_ops!(impl_port);

impl Db {
    pub fn cit(&self) -> vab_app::service::CitService<'_, Db> {
        vab_app::service::CitService::new(self)
    }
}
