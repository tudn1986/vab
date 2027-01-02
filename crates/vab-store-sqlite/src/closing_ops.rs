use crate::closing_fx::{ensure_no_later_revaluation, last_revaluation};
use crate::codec::*;
use crate::load;
use crate::posting::{context_for, post_draft};
use crate::{Db, audit, db, in_tx};
use sqlx::{Row, SqliteConnection};
use std::collections::HashMap;
use time::Date;
use vab_app::AppError;
pub use vab_app::closing::{
    ClosingCancelOut, ClosingPreview, ClosingPreviewLine, ClosingRun, FxCancelOut, FxPreview,
    FxPreviewLine, FxRun, OpeningAffected, OpeningCheck, OpeningRemoved, OpeningResult,
    OpeningStockLine, OpeningView, OpeningViewLine, YearCloseResult,
};
use vab_app::input::{OpeningLineInput, OpeningSaveInput};
use vab_domain::closing::*;
use vab_domain::permission::Actor;
use vab_domain::*;

mod opening;
use opening::set_opening_tx;
pub(crate) use opening::{BALANCING_MEMO, has_postings};

fn nothing(msg: &str) -> AppError {
    AppError::conflict("nothing_to_do", msg.to_owned())
}

fn code_map(
    accts: &HashMap<AccountId, vab_domain::posting::AccountInfo>,
) -> HashMap<String, AccountId> {
    accts
        .values()
        .map(|i| (i.account.code.to_string(), i.account.id))
        .collect()
}

async fn count_entries(
    c: &mut SqliteConnection,
    source: &str,
    key_prefix: &str,
) -> Result<i64, AppError> {
    let r: (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM ledger_entry WHERE source = ?1 AND source_key LIKE ?2",
    )
    .bind(source)
    .bind(format!("{key_prefix}%"))
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    Ok(r.0)
}

pub(crate) fn fmt_money(n: i64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push('.');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}

async fn pnl_balances(
    c: &mut SqliteConnection,
    from: Date,
    to: Date,
) -> Result<Vec<PnlBalance>, AppError> {
    let rows = sqlx::query(
        "SELECT l.account_id AS account_id, a.code AS code, SUM(CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END) AS net \
         FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
         WHERE e.voided = 0 AND e.posting_date BETWEEN ?1 AND ?2 AND substr(a.code,1,1) IN ('5','6','7','8') GROUP BY l.account_id, a.code HAVING net <> 0",
    )
    .bind(d2s(from))
    .bind(d2s(to))
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    rows.iter()
        .map(|r| {
            Ok(PnlBalance {
                account_id: get_account_id(r, "account_id")?,
                code: AccountCode::new(&col::<String>(r, "code")?)?,
                net_debit: col(r, "net")?,
            })
        })
        .collect()
}

type Accounts = HashMap<AccountId, vab_domain::posting::AccountInfo>;

async fn closing_plan(
    c: &mut SqliteConnection,
    from: Date,
    to: Date,
) -> Result<(ClosingPlan, Accounts), AppError> {
    let catalog = crate::package::catalog(c).await?;
    let accts = load::accounts(c).await?;
    let pnl = pnl_balances(c, from, to).await?;
    let rules = crate::closing_rules::effective(c, &catalog, &accts, &pnl).await?;
    let plan = plan_closing(&pnl, &rules, &code_map(&accts))?;
    Ok((plan, accts))
}

async fn checked_plan(
    c: &mut SqliteConnection,
    from: Date,
    to: Date,
) -> Result<(ClosingPlan, Accounts, Option<ClosingRun>), AppError> {
    let last = crate::closing_rules::check_ranges(c, from, to).await?;
    let (plan, accts) = closing_plan(c, from, to).await?;
    crate::closing_rules::check_leaves(&plan, &accts)?;
    Ok((plan, accts, last))
}

fn closing_preview(
    plan: &ClosingPlan,
    accts: &Accounts,
    (from, to): (Date, Date),
    entry_no: Option<i64>,
    last_run: Option<ClosingRun>,
) -> ClosingPreview {
    let code = |id: &AccountId| {
        accts
            .get(id)
            .map(|i| i.account.code.to_string())
            .unwrap_or_default()
    };
    ClosingPreview {
        from: d2s(from),
        to: d2s(to),
        profit: plan.profit,
        entry_no,
        last_run,
        lines: plan
            .lines
            .iter()
            .map(|l| ClosingPreviewLine {
                debit_code: code(&l.debit),
                credit_code: code(&l.credit),
                amount: l.amount.get(),
                memo: l.memo.clone(),
            })
            .collect(),
    }
}

impl Db {
    pub(crate) async fn set_opening(
        &self,
        actor: &Actor,
        lines: &[OpeningLineInput],
    ) -> Result<OpeningResult, AppError> {
        let save = OpeningSaveInput {
            replace: Some("all".into()),
            ..OpeningSaveInput::default()
        };
        self.save_opening(actor, lines, &save).await
    }

    pub(crate) async fn save_opening(
        &self,
        actor: &Actor,
        lines: &[OpeningLineInput],
        save: &OpeningSaveInput,
    ) -> Result<OpeningResult, AppError> {
        self.save_opening_checked(actor, lines, save, None).await
    }

    pub(crate) async fn save_opening_checked(
        &self,
        actor: &Actor,
        lines: &[OpeningLineInput],
        save: &OpeningSaveInput,
        expected_version: Option<i64>,
    ) -> Result<OpeningResult, AppError> {
        if save.preview {
            let mut r = self.read().await?;
            return set_opening_tx(&mut r, actor, lines, save, expected_version).await;
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            set_opening_tx(c, actor, lines, save, expected_version).await
        })
    }

    pub(crate) async fn get_opening(&self, _actor: &Actor) -> Result<OpeningView, AppError> {
        let mut r = self.read().await?;
        crate::closing_opening_view::opening_view(&mut r).await
    }

    pub(crate) async fn fx_revaluation_preview(
        &self,
        _actor: &Actor,
        date: Date,
    ) -> Result<FxPreview, AppError> {
        let mut r = self.read().await?;
        ensure_no_later_revaluation(&mut r, date).await?;
        let preview = crate::fx_reval::preview_all(&mut r, date).await?;
        let last_run = last_revaluation(&mut r).await?.map(|(_, run)| run);
        Ok(FxPreview {
            last_run,
            ..preview
        })
    }

    pub(crate) async fn fx_revaluation_post(
        &self,
        actor: &Actor,
        date: Date,
    ) -> Result<FxPreview, AppError> {
        self.fx_post(actor, date, false).await
    }

    pub(crate) async fn fx_revaluation_post_413(
        &self,
        actor: &Actor,
        date: Date,
    ) -> Result<FxPreview, AppError> {
        self.fx_post(actor, date, true).await
    }

    async fn fx_post(&self, actor: &Actor, date: Date, via: bool) -> Result<FxPreview, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            ensure_no_later_revaluation(c, date).await?;
            crate::fx_reval::post_all(c, actor, date, via).await
        })
    }

    pub async fn fx_lines_pending(&self, date: Date) -> Result<(usize, i64, i64), AppError> {
        let mut r = self.read().await?;
        let p = crate::fx_reval::preview_all(&mut r, date).await?;
        Ok((p.lines.len(), p.gain, p.loss))
    }

    pub async fn closing_lines_pending(&self, from: Date, to: Date) -> Result<usize, AppError> {
        let mut r = self.read().await?;
        match closing_plan(&mut r, from, to).await {
            Ok((plan, _)) => Ok(plan.lines.len()),
            Err(e) if e.code == "closing_target_not_leaf" => Ok(1),
            Err(e) => Err(e),
        }
    }

    pub(crate) async fn closing_preview(
        &self,
        _actor: &Actor,
        from: Date,
        to: Date,
    ) -> Result<ClosingPreview, AppError> {
        let mut r = self.read().await?;
        let (plan, accts, last) = checked_plan(&mut r, from, to).await?;
        Ok(closing_preview(&plan, &accts, (from, to), None, last))
    }

    pub(crate) async fn closing_post(
        &self,
        actor: &Actor,
        from: Date,
        to: Date,
    ) -> Result<ClosingPreview, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let (plan, accts, _) = checked_plan(c, from, to).await?;
            if plan.lines.is_empty() {
                return Err(nothing("Không có số liệu cần kết chuyển."));
            }
            let ctx = context_for(c, to, None).await?;
            let k = count_entries(c, "closing", &format!("{}:{}:", d2s(from), d2s(to))).await?;
            let draft = build_closing(&plan, &ctx, to, &format!("{}:{}:{k}", d2s(from), d2s(to)))?;
            let posted = post_draft(c, &draft, actor.user_id, "").await?;
            audit::append(
                c,
                &actor.username,
                "closing_posted",
                &format!("{}..{}", d2s(from), d2s(to)),
                &format!("lãi/lỗ {}", plan.profit),
            )
            .await?;
            let run = ClosingRun {
                from: d2s(from),
                to: d2s(to),
                entry_no: posted.entry_no,
            };
            Ok::<ClosingPreview, AppError>(closing_preview(
                &plan,
                &accts,
                (from, to),
                Some(posted.entry_no),
                Some(run),
            ))
        })
    }

    pub(crate) async fn close_year(
        &self,
        actor: &Actor,
        year: FiscalYearId,
    ) -> Result<YearCloseResult, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let y = sqlx::query("SELECT * FROM fiscal_year WHERE id = ?1")
                .bind(year.blob())
                .fetch_optional(&mut *c)
                .await
                .map_err(db)?
                .ok_or_else(|| AppError::not_found("năm tài chính"))?;
            if col::<i64>(&y, "closed")? != 0 {
                return Err(AppError::conflict(
                    "year_not_ready",
                    "Năm tài chính đã khóa.",
                ));
            }
            let code: String = col(&y, "code")?;
            let (start, end) = (
                s2d(&col::<String>(&y, "start_date")?)?,
                s2d(&col::<String>(&y, "end_date")?)?,
            );
            crate::closing_rules::check_opening_balanced(c, &code, start, end).await?;
            let (plan, _) = closing_plan(c, start, end).await?;
            if !plan.lines.is_empty() {
                return Err(AppError::conflict(
                    "year_not_ready",
                    "Chưa kết chuyển hết các tài khoản loại 5-8 của năm.",
                ));
            }
            crate::closing_rules::check_result_accounts_empty(c, &code, end).await?;
            let open: (i64,) = sqlx::query_as(
                "SELECT COUNT(*) FROM period WHERE fiscal_year_id = ?1 AND locked = 0",
            )
            .bind(year.blob())
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
            if open.0 > 0 {
                return Err(AppError::conflict(
                    "year_not_ready",
                    format!("Còn {} kỳ chưa khóa sổ.", open.0),
                ));
            }
            let settings = load::settings(c).await?;
            let next_code = code.parse::<i32>().map_err(AppError::internal)? + 1;
            let exists: Option<(i64,)> =
                sqlx::query_as("SELECT 1 FROM fiscal_year WHERE code = ?1")
                    .bind(next_code.to_string())
                    .fetch_optional(&mut *c)
                    .await
                    .map_err(db)?;
            if exists.is_none() {
                crate::setup::insert_year(c, next_code, settings.fy_start_month).await?;
            }
            let next_start = end.next_day().ok_or_else(|| AppError::internal("ngày"))?;
            let accts = load::accounts(c).await?;
            let ids = code_map(&accts);
            let (a4212, a4211) = (
                *ids.get("4212")
                    .ok_or_else(|| AppError::internal("thiếu TK 4212"))?,
                *ids.get("4211")
                    .ok_or_else(|| AppError::internal("thiếu TK 4211"))?,
            );
            let bal: (i64,) = sqlx::query_as(
                "SELECT COALESCE(SUM(CASE l.side WHEN 'C' THEN l.amount ELSE -l.amount END), 0) FROM ledger_line l \
                 JOIN ledger_entry e ON e.id = l.entry_id WHERE e.voided = 0 AND l.account_id = ?1 AND e.posting_date <= ?2",
            )
            .bind(a4212.blob())
            .bind(d2s(end))
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
            let lines = plan_year_carry(bal.0, a4212, a4211)?;
            let mut entry_no = None;
            if !lines.is_empty() {
                let ctx = context_for(c, next_start, None).await?;
                let draft = build_pair_entry(
                    vab_domain::ledger::EntryKind::Closing,
                    "year_carry",
                    &lines,
                    &ctx,
                    next_start,
                    &format!("year_carry:{code}"),
                )?;
                let posted = post_draft(c, &draft, actor.user_id, "").await?;
                entry_no = Some(posted.entry_no);
                sqlx::query("UPDATE fiscal_year SET closing_entry = ?2 WHERE id = ?1")
                    .bind(year.blob())
                    .bind(posted.id.blob())
                    .execute(&mut *c)
                    .await
                    .map_err(db)?;
            }
            sqlx::query("UPDATE fiscal_year SET closed = 1 WHERE id = ?1")
                .bind(year.blob())
                .execute(&mut *c)
                .await
                .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "year_closed",
                &code,
                &format!("chuyển 4212→4211: {}", bal.0),
            )
            .await?;
            Ok::<YearCloseResult, AppError>(YearCloseResult {
                closed_year: code,
                next_year: next_code.to_string(),
                carried: bal.0,
                entry_no,
            })
        })
    }

    pub(crate) async fn list_years(&self, _actor: &Actor) -> Result<Vec<FiscalYear>, AppError> {
        self.years_unchecked().await
    }

    pub async fn years_unchecked(&self) -> Result<Vec<FiscalYear>, AppError> {
        let mut r = self.read().await?;
        let rows = sqlx::query("SELECT * FROM fiscal_year ORDER BY code")
            .fetch_all(&mut *r)
            .await
            .map_err(db)?;
        rows.iter()
            .map(|y| {
                Ok(FiscalYear {
                    id: get_fiscal_year_id(y, "id")?,
                    code: col(y, "code")?,
                    start: s2d(&col::<String>(y, "start_date")?)?,
                    end: s2d(&col::<String>(y, "end_date")?)?,
                    closed: col::<i64>(y, "closed")? != 0,
                    closing_entry: opt_blob_id(y, "closing_entry", LedgerEntryId::from_uuid)?,
                })
            })
            .collect()
    }
}

#[allow(dead_code)]
fn _row_use(r: &sqlx::sqlite::SqliteRow) {
    let _ = r.try_get::<i64, _>("x");
}

vab_app::closing_ops_ops!(impl_port);

impl Db {
    pub fn closing_ops(&self) -> vab_app::service::ClosingOpsService<'_, Db> {
        vab_app::service::ClosingOpsService::new(self)
    }
}
