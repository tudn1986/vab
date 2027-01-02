use crate::assets::account_ok;
use crate::codec::*;
use crate::jobcost_out::cancel_costing_receipt;
use crate::stock::{bad, parse_qty, pks, receipt_in_tx};
use crate::vouchers::{act_in_tx, save_in_tx};
use crate::{Db, audit, db, in_tx};
use rust_decimal::Decimal;
use sqlx::SqliteConnection;
use std::str::FromStr;
use time::{Date, Month};
use vab_app::AppError;
use vab_app::input::VoucherLineInput;
use vab_app::prodcost::*;
use vab_app::stock::{StockCancelInput, StockReceiptInput};
use vab_domain::permission::{Action, Actor, Function};
use vab_domain::prodcost as rules;
use vab_domain::workflow::WorkflowAction;
use vab_domain::{VoucherId, VoucherStatus};

pub(crate) fn month_range(month: &str) -> Result<(Date, Date), AppError> {
    let err = || bad("Tháng phải có dạng YYYY-MM.");
    let (y, m) = month.split_once('-').ok_or_else(err)?;
    let y: i32 = y.parse().map_err(|_| err())?;
    let m: u8 = m.parse().map_err(|_| err())?;
    let m = Month::try_from(m).map_err(|_| err())?;
    let from = Date::from_calendar_date(y, m, 1).map_err(|_| err())?;
    let to = Date::from_calendar_date(y, m, m.length(y)).map_err(|_| err())?;
    Ok((from, to))
}

fn dec(s: &str, what: &str) -> Result<Decimal, AppError> {
    Decimal::from_str(s.trim()).map_err(|_| bad(format!("{what} không hợp lệ: {s}")))
}

struct Plan {
    month: String,
    from: Date,
    to: Date,
    acct_wip: String,
    acct_finished: String,
    wip_balance: i64,
    lines: Vec<(String, i64)>,
    pool: i64,
    wip_close: i64,
    finished: i64,
    outputs: Vec<(String, String, String, i64, i64)>,
    warehouses: Vec<Option<String>>,
    later: Option<String>,
}

fn month_label(month: &str) -> String {
    month
        .split_once('-')
        .map_or_else(|| month.to_owned(), |(y, m)| format!("{m}/{y}"))
}

fn later_month_message(later: &str, month: &str) -> String {
    format!(
        "Tháng {} đã tính giá thành. Hãy hủy lần tính đó trước khi tính tháng {}.",
        month_label(later),
        month_label(month)
    )
}

impl Plan {
    fn view(&self, id: i64, voucher_no: Option<String>, status: &str) -> ProdCostView {
        ProdCostView {
            id,
            month: self.month.clone(),
            acct_wip: self.acct_wip.clone(),
            acct_finished: self.acct_finished.clone(),
            wip_balance: self.wip_balance,
            lines: self
                .lines
                .iter()
                .map(|(a, n)| ProdCostLine {
                    account: a.clone(),
                    amount: *n,
                })
                .collect(),
            pool: self.pool,
            total_cost: self.wip_balance + self.pool,
            wip_close: self.wip_close,
            finished: self.finished,
            outputs: self
                .outputs
                .iter()
                .enumerate()
                .map(|(i, (code, qty, coef, total, unit))| ProdOutputView {
                    code: code.clone(),
                    qty: qty.clone(),
                    coef: coef.clone(),
                    total: *total,
                    unit: *unit,
                    warehouse: self.warehouses.get(i).cloned().flatten(),
                    receipt_move_id: None,
                })
                .collect(),
            voucher_no,
            status: status.to_owned(),
            warnings: self
                .later
                .iter()
                .map(|m| later_month_message(m, &self.month))
                .collect(),
        }
    }
}

async fn plan(c: &mut SqliteConnection, input: &ProdCostInput) -> Result<Plan, AppError> {
    let (from, to) = month_range(&input.month)?;
    let posted: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM prodcost_run WHERE month = ?1 AND status = 'posted'",
    )
    .bind(&input.month)
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    if posted > 0 {
        return Err(AppError::conflict(
            "prodcost_month_posted",
            "Tháng này đã tính giá thành. Hãy hủy lần tính đó trước khi tính lại.",
        ));
    }
    let later: Option<String> = sqlx::query_scalar(
        "SELECT MAX(month) FROM prodcost_run WHERE month > ?1 AND status = 'posted'",
    )
    .bind(&input.month)
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    let wip = crate::leafpick::given_or(
        c,
        input.acct_wip.as_deref(),
        "154",
        "tài khoản chi phí dở dang",
    )
    .await?;
    let fin = crate::leafpick::given_or(
        c,
        input.acct_finished.as_deref(),
        "155",
        "tài khoản thành phẩm",
    )
    .await?;
    if wip == fin {
        return Err(bad("TK dở dang và TK thành phẩm phải khác nhau."));
    }
    account_ok(c, &wip, "chi phí dở dang", &["asset"]).await?;
    account_ok(c, &fin, "thành phẩm", &["asset"]).await?;
    if input.wip_close < 0 {
        return Err(bad("Chi phí dở dang cuối kỳ không được âm."));
    }
    let wip_balance: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END), 0) \
         FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
         WHERE e.voided = 0 AND a.code = ?1 AND e.posting_date <= ?2",
    )
    .bind(&wip)
    .bind(d2s(to))
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    let rows: Vec<(String, i64)> = sqlx::query_as(
        "SELECT a.code, COALESCE(SUM(CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END), 0) AS net \
         FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
         WHERE e.voided = 0 AND e.kind <> 'opening' AND e.posting_date BETWEEN ?1 AND ?2 \
         AND (a.code LIKE '621%' OR a.code LIKE '622%' OR a.code LIKE '623%' OR a.code LIKE '627%') \
         GROUP BY a.code HAVING net <> 0 ORDER BY a.code",
    )
    .bind(d2s(from))
    .bind(d2s(to))
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let pool: i64 = rows.iter().map(|(_, n)| n).sum();
    let total = wip_balance + pool;
    if total < 0 {
        return Err(bad(
            "Tổng chi phí sản xuất của tháng âm; hãy kiểm tra số dư tài khoản dở dang và chi phí.",
        ));
    }
    if input.wip_close > total {
        return Err(AppError::conflict(
            "prodcost_wip_over",
            "Chi phí dở dang cuối kỳ lớn hơn tổng chi phí sản xuất của tháng.",
        ));
    }
    let finished = total - input.wip_close;
    let mut outs = Vec::new();
    let mut meta = Vec::new();
    let mut warehouses = Vec::new();
    for o in &input.outputs {
        warehouses.push(
            o.warehouse
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
        );
        let code = o.code.trim();
        if code.is_empty() {
            return Err(bad("Mã sản phẩm không được để trống."));
        }
        let qty = parse_qty(&o.qty)?;
        let coef = match o.coef.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(s) => dec(s, "Hệ số")?,
            None => Decimal::ONE,
        };
        meta.push((
            code.to_owned(),
            qty.normalize().to_string(),
            coef.normalize().to_string(),
        ));
        outs.push(rules::Output {
            code: code.to_owned(),
            qty,
            coef,
        });
    }
    let costs = rules::allocate(finished, &outs).map_err(|e| bad(e.to_string()))?;
    let outputs = meta
        .into_iter()
        .zip(costs)
        .map(|((code, qty, coef), oc)| (code, qty, coef, oc.total, oc.unit))
        .collect();
    Ok(Plan {
        month: input.month.clone(),
        from,
        to,
        acct_wip: wip,
        acct_finished: fin,
        wip_balance,
        lines: rows,
        pool,
        wip_close: input.wip_close,
        finished,
        outputs,
        warehouses,
        later,
    })
}

const RUN_SELECT: &str = "SELECT r.id, r.month, r.acct_wip, r.acct_finished, r.wip_balance, r.pool, r.wip_close, r.finished, r.status, \
    (SELECT COALESCE(vv.voucher_no, e.voucher_no) FROM ledger_entry e LEFT JOIN voucher vv ON vv.id = e.voucher_id WHERE e.voucher_id = r.voucher_id AND e.kind <> 'reversal' LIMIT 1) AS vno \
    FROM prodcost_run r";

async fn run_view(c: &mut SqliteConnection, id: i64) -> Result<ProdCostView, AppError> {
    let r = sqlx::query(crate::sqlsafe::sql(&[RUN_SELECT, " WHERE r.id = ?1"]))
        .bind(id)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?
        .ok_or_else(|| AppError::not_found("lần tính giá thành"))?;
    let lines: Vec<(String, i64)> = sqlx::query_as(
        "SELECT account, amount FROM prodcost_line WHERE run_id = ?1 ORDER BY account",
    )
    .bind(id)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    type OutRow = (
        String,
        String,
        String,
        i64,
        i64,
        Option<String>,
        Option<i64>,
    );
    let outs: Vec<OutRow> = sqlx::query_as(
        "SELECT code, qty, coef, total, unit, warehouse, receipt_move_id FROM prodcost_output WHERE run_id = ?1 ORDER BY rowid",
    )
    .bind(id)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let wip_balance: i64 = col(&r, "wip_balance")?;
    let pool: i64 = col(&r, "pool")?;
    Ok(ProdCostView {
        id,
        month: col(&r, "month")?,
        acct_wip: col(&r, "acct_wip")?,
        acct_finished: col(&r, "acct_finished")?,
        wip_balance,
        lines: lines
            .into_iter()
            .map(|(account, amount)| ProdCostLine { account, amount })
            .collect(),
        pool,
        total_cost: wip_balance + pool,
        wip_close: col(&r, "wip_close")?,
        finished: col(&r, "finished")?,
        outputs: outs
            .into_iter()
            .map(
                |(code, qty, coef, total, unit, warehouse, receipt_move_id)| ProdOutputView {
                    code,
                    qty,
                    coef,
                    total,
                    unit,
                    warehouse,
                    receipt_move_id,
                },
            )
            .collect(),
        voucher_no: col(&r, "vno")?,
        status: col(&r, "status")?,
        warnings: Vec::new(),
    })
}

impl Db {
    pub(crate) async fn prodcost_preview(
        &self,
        _actor: &Actor,
        input: &ProdCostInput,
    ) -> Result<ProdCostView, AppError> {
        let mut c = self.write_conn().await?;
        Ok(plan(&mut c, input).await?.view(0, None, "preview"))
    }

    pub(crate) async fn prodcost_runs(
        &self,
        _actor: &Actor,
        year: i32,
    ) -> Result<Vec<ProdCostView>, AppError> {
        let mut c = self.write_conn().await?;
        let ids: Vec<i64> = sqlx::query_scalar(
            "SELECT id FROM prodcost_run WHERE month LIKE ?1 ORDER BY month DESC, id DESC",
        )
        .bind(format!("{year:04}-%"))
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        let mut out = Vec::new();
        for id in ids {
            out.push(run_view(&mut c, id).await?);
        }
        Ok(out)
    }

    pub(crate) async fn prodcost_post_extra(
        &self,
        _actor: &Actor,
        input: &ProdCostInput,
    ) -> Result<Vec<(Function, Action)>, AppError> {
        let stocked = input
            .outputs
            .iter()
            .any(|o| o.warehouse.as_deref().is_some_and(|w| !w.trim().is_empty()));
        Ok(if stocked {
            vec![(Function::Stock, Action::CREATE)]
        } else {
            Vec::new()
        })
    }

    pub(crate) async fn prodcost_cancel_extra(
        &self,
        _actor: &Actor,
        id: i64,
        _input: &StockCancelInput,
    ) -> Result<Vec<(Function, Action)>, AppError> {
        let mut r = self.read().await?;
        let n: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM prodcost_output WHERE run_id = ?1 AND receipt_move_id IS NOT NULL",
        )
        .bind(id)
        .fetch_one(&mut *r)
        .await
        .map_err(db)?;
        Ok(if n > 0 {
            vec![(Function::Stock, Action::UNPOST)]
        } else {
            Vec::new()
        })
    }

    pub(crate) async fn prodcost_post(
        &self,
        actor: &Actor,
        input: &ProdCostInput,
    ) -> Result<ProdCostView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let p = plan(c, input).await?;
            if let Some(later) = &p.later {
                return Err(AppError::conflict(
                    "not_latest_prodcost",
                    later_month_message(later, &p.month),
                ));
            }
            let stocked: i64 = p
                .outputs
                .iter()
                .zip(&p.warehouses)
                .filter(|(_, w)| w.is_some())
                .map(|((_, _, _, total, _), _)| *total)
                .sum();
            let rest = p.finished - stocked;
            if p.pool == 0 && p.finished == 0 && p.wip_balance == 0 {
                return Err(bad(
                    "Tháng này không có chi phí sản xuất để tính giá thành.",
                ));
            }
            let memo = format!("Giá thành sản phẩm hoàn thành tháng {}", p.month);
            let mut lines = Vec::new();
            for (account, amount) in &p.lines {
                let (debit, credit) = if *amount > 0 {
                    (p.acct_wip.clone(), account.clone())
                } else {
                    (account.clone(), p.acct_wip.clone())
                };
                lines.push(VoucherLineInput {
                    debit_code: Some(debit),
                    credit_code: Some(credit),
                    amount: Some(amount.abs()),
                    memo: memo.clone(),
                    ..Default::default()
                });
            }
            if rest > 0 {
                lines.push(VoucherLineInput {
                    debit_code: Some(p.acct_finished.clone()),
                    credit_code: Some(p.acct_wip.clone()),
                    amount: Some(rest),
                    memo: memo.clone(),
                    ..Default::default()
                });
            }
            let mut voucher: Option<(VoucherId, String)> = None;
            if !lines.is_empty() {
                let saved = save_in_tx(c, actor, None, &pks(p.to, memo, lines), None).await?;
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
                "INSERT INTO prodcost_run (month, from_date, to_date, acct_wip, acct_finished, wip_balance, pool, wip_close, \
                 finished, voucher_id, status, created_by, created_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,'posted',?11,?12)",
            )
            .bind(&p.month)
            .bind(d2s(p.from))
            .bind(d2s(p.to))
            .bind(&p.acct_wip)
            .bind(&p.acct_finished)
            .bind(p.wip_balance)
            .bind(p.pool)
            .bind(p.wip_close)
            .bind(p.finished)
            .bind(voucher.as_ref().map(|(v, _)| v.as_uuid().as_bytes().to_vec()))
            .bind(&actor.username)
            .bind(t2s(now()))
            .execute(&mut *c)
            .await
            .map_err(db)?
            .last_insert_rowid();
            for (account, amount) in &p.lines {
                sqlx::query(
                    "INSERT INTO prodcost_line (run_id, account, amount) VALUES (?1,?2,?3)",
                )
                .bind(id)
                .bind(account)
                .bind(*amount)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            }
            for (i, (code, qty, coef, total, unit)) in p.outputs.iter().enumerate() {
                let wh = p.warehouses.get(i).cloned().flatten();
                let mut move_id: Option<i64> = None;
                if let Some(w) = &wh {
                    if *total <= 0 {
                        return Err(bad(format!(
                            "Giá thành sản phẩm {code} bằng 0, không thể lập phiếu nhập kho."
                        )));
                    }
                    let q = dec(qty, "Số lượng")?;
                    let m = receipt_in_tx(
                        c,
                        actor,
                        &StockReceiptInput {
                            item: code.clone(),
                            warehouse: w.clone(),
                            date: p.to,
                            qty: qty.clone(),
                            amount: *total,
                            counter_account: p.acct_wip.clone(),
                            object_code: None,
                            memo: format!(
                                "Nhập kho thành phẩm {code} — giá thành tháng {}",
                                p.month
                            ),
                            inventory_account: None,
                        },
                        None,
                        q,
                    )
                    .await?;
                    move_id = Some(m.id);
                }
                sqlx::query(
                    "INSERT INTO prodcost_output (run_id, code, qty, coef, total, unit, warehouse, receipt_move_id) \
                     VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
                )
                .bind(id)
                .bind(code)
                .bind(qty)
                .bind(coef)
                .bind(*total)
                .bind(*unit)
                .bind(wh)
                .bind(move_id)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            }
            audit::append(
                c,
                &actor.username,
                "prodcost_posted",
                &p.month,
                &p.finished.to_string(),
            )
            .await?;
            run_view(c, id).await
        })
    }

    pub(crate) async fn prodcost_cancel(
        &self,
        actor: &Actor,
        id: i64,
        input: &StockCancelInput,
    ) -> Result<ProdCostView, AppError> {
        if input.reason.trim().is_empty() {
            return Err(AppError::bad_request(
                "reason_required",
                "Phải nhập lý do hủy.",
            ));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let row: Option<(String, Option<Vec<u8>>, String)> =
                sqlx::query_as("SELECT month, voucher_id, status FROM prodcost_run WHERE id = ?1")
                    .bind(id)
                    .fetch_optional(&mut *c)
                    .await
                    .map_err(db)?;
            let Some((month, vid, status)) = row else {
                return Err(AppError::not_found("lần tính giá thành"));
            };
            if status != "posted" {
                return Err(AppError::conflict(
                    "already_cancelled",
                    "Lần tính giá thành này đã được hủy.",
                ));
            }
            let later: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM prodcost_run WHERE status = 'posted' AND month > ?1",
            )
            .bind(&month)
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
            if later > 0 {
                return Err(AppError::conflict(
                    "not_latest_prodcost",
                    "Chỉ hủy được lần tính giá thành của tháng gần nhất. Hãy hủy các tháng sau nó trước.",
                ));
            }
            let receipts: Vec<i64> = sqlx::query_scalar(
                "SELECT receipt_move_id FROM prodcost_output WHERE run_id = ?1 AND receipt_move_id IS NOT NULL ORDER BY rowid",
            )
            .bind(id)
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
            let on_receipt_date = StockCancelInput {
                reason: input.reason.clone(),
                date: None,
            };
            for m in receipts {
                cancel_costing_receipt(c, actor, m, &on_receipt_date, &month).await?;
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
            sqlx::query("UPDATE prodcost_run SET status = 'cancelled' WHERE id = ?1")
                .bind(id)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "prodcost_cancelled",
                &month,
                &input.reason,
            )
            .await?;
            run_view(c, id).await
        })
    }
}

vab_app::prodcost_ops!(impl_port);

impl Db {
    pub fn prodcost(&self) -> vab_app::service::ProdcostService<'_, Db> {
        vab_app::service::ProdcostService::new(self)
    }
}
