use crate::assets::account_ok;
use crate::codec::*;
use crate::jobcost_out::{self as out, OutPlan};
use crate::stock::{bad, pks};
use crate::vouchers::{act_in_tx, save_in_tx};
use crate::{Db, audit, db, in_tx};
use rust_decimal::{Decimal, RoundingStrategy};
use sqlx::SqliteConnection;
use std::collections::BTreeMap;
use std::str::FromStr;
use time::Date;
use vab_app::AppError;
use vab_app::input::VoucherLineInput;
use vab_app::jobcost::*;
use vab_app::prodcost::ProdCostLine;
use vab_app::stock::StockCancelInput;
use vab_domain::permission::Actor;
use vab_domain::workflow::WorkflowAction;
use vab_domain::{DimId, Dims, VoucherId, VoucherStatus};

type RunHead = (Vec<u8>, String, String, Option<Vec<u8>>, String);

const COST_FILTER: &str = "(e.voucher_id IS NULL OR e.voucher_id NOT IN (SELECT voucher_id FROM overhead_run)) AND (a.code LIKE '621%' OR a.code LIKE '622%' OR a.code LIKE '623%' OR a.code LIKE '627%')";

fn column(kind: &str) -> Result<&'static str, AppError> {
    match kind {
        "project" => Ok("l.dim_project"),
        "contract" => Ok("l.dim_contract"),
        "cost_object" => Ok("l.dim_cost_object"),
        _ => Err(bad(
            "Loại đối tượng phải là project (công trình/vụ việc), contract (hợp đồng/đơn hàng) hoặc cost_object (đối tượng tập hợp chi phí, lệnh sản xuất).",
        )),
    }
}

fn kind_label(kind: &str) -> &'static str {
    match kind {
        "project" => "công trình/vụ việc",
        "cost_object" => "đối tượng tập hợp chi phí",
        _ => "hợp đồng/đơn hàng",
    }
}

fn dims_of(kind: &str, id: DimId) -> Dims {
    match kind {
        "project" => Dims {
            project: Some(id),
            ..Dims::default()
        },
        "cost_object" => Dims {
            cost_object: Some(id),
            ..Dims::default()
        },
        _ => Dims {
            contract: Some(id),
            ..Dims::default()
        },
    }
}

pub(crate) async fn ensure_cost_not_taken(
    c: &mut SqliteConnection,
    mine: &'static str,
    dim: &[u8],
    to: Date,
    wip: &str,
) -> Result<(), AppError> {
    for other in ["l.dim_project", "l.dim_contract", "l.dim_cost_object"] {
        if other == mine {
            continue;
        }
        let sql = crate::sqlsafe::sql(&[
            "SELECT d.code, t.code FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id \
             JOIN account a ON a.id = l.account_id JOIN dimension_value d ON d.id = ",
            other,
            " JOIN dimension_value t ON t.id = ?1 WHERE e.voided = 0 AND e.kind NOT IN ('opening','closing') \
             AND e.posting_date <= ?2 AND ",
            mine,
            " = ?1 AND (a.code = ?3 OR (",
            COST_FILTER,
            ")) GROUP BY d.id, a.code \
             HAVING SUM(CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END) <> 0 AND MIN(e.posting_date) <= COALESCE(( \
               SELECT MAX(x.to_date) FROM (SELECT to_date FROM jobcost_run WHERE dim_id = d.id AND status = 'posted' \
                 UNION ALL SELECT g.to_date FROM stage_run g JOIN stage_step s ON s.route_id = g.route_id \
                   WHERE s.dim_id = d.id AND g.status = 'posted') x), '') \
             ORDER BY d.code LIMIT 1",
        ]);
        let taken: Option<(String, String)> = sqlx::query_as(sql)
            .bind(dim)
            .bind(d2s(to))
            .bind(wip)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
        if let Some((owner, code)) = taken {
            return Err(AppError::conflict(
                "jobcost_shared_cost",
                format!(
                    "Có chi phí gắn cả {code} và {owner}, mà {owner} đã tính giá thành nên chi phí đó đã được kết chuyển. Hãy bỏ mã {owner} hoặc mã {code} trên chứng từ, hoặc hủy lần tính của {owner} rồi tính lại."
                ),
            ));
        }
    }
    Ok(())
}

struct Target {
    id: Vec<u8>,
    code: String,
    name: String,
}

async fn target(c: &mut SqliteConnection, kind: &str, code: &str) -> Result<Target, AppError> {
    column(kind)?;
    let r = sqlx::query(
        "SELECT id, code, name FROM dimension_value WHERE kind = ?1 AND LOWER(code) = LOWER(?2)",
    )
    .bind(kind)
    .bind(code.trim())
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?
    .ok_or_else(|| AppError::not_found(kind_label(kind)))?;
    Ok(Target {
        id: col(&r, "id")?,
        code: col(&r, "code")?,
        name: col(&r, "name")?,
    })
}

struct Plan {
    t: Target,
    kind: String,
    date: Date,
    acct_wip: String,
    acct_finished: String,
    wip_balance: i64,
    lines: Vec<(String, i64)>,
    pool: i64,
    wip_close: i64,
    finished: i64,
    qty: String,
    unit_cost: Option<i64>,
    memo: String,
    outputs: Vec<OutPlan>,
}

impl Plan {
    fn view(&self, id: i64, voucher_no: Option<String>, status: &str) -> JobCostView {
        JobCostView {
            id,
            kind: self.kind.clone(),
            code: self.t.code.clone(),
            name: self.t.name.clone(),
            date: d2s(self.date),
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
            qty: self.qty.clone(),
            unit_cost: self.unit_cost,
            memo: self.memo.clone(),
            voucher_no,
            status: status.to_owned(),
            cancel_reason: String::new(),
            outputs: out::views(&self.outputs),
        }
    }
}

async fn plan(c: &mut SqliteConnection, input: &JobCostInput) -> Result<Plan, AppError> {
    let kind = input.kind.trim().to_owned();
    let colname = column(&kind)?;
    let t = target(c, &kind, &input.code).await?;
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
        "632",
        "tài khoản giá vốn",
    )
    .await?;
    if wip == fin {
        return Err(bad("TK dở dang và TK nhận giá thành phải khác nhau."));
    }
    account_ok(c, &wip, "chi phí dở dang", &["asset"]).await?;
    account_ok(c, &fin, "giá thành hoàn thành", &["asset", "expense"]).await?;
    if input.wip_close < 0 {
        return Err(bad("Chi phí dở dang cuối kỳ không được âm."));
    }
    let staged: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM stage_step WHERE dim_id = ?1")
        .bind(&t.id)
        .fetch_one(&mut *c)
        .await
        .map_err(db)?;
    if staged > 0 {
        return Err(AppError::conflict(
            "jobcost_is_stage",
            format!(
                "{} là một công đoạn của quy trình sản xuất; hãy tính giá thành ở màn Giá thành nhiều công đoạn.",
                t.code
            ),
        ));
    }
    let last: Option<String> = sqlx::query_scalar(
        "SELECT MAX(to_date) FROM jobcost_run WHERE dim_id = ?1 AND status = 'posted'",
    )
    .bind(&t.id)
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    if let Some(last) = last
        && d2s(input.date) < last
    {
        return Err(AppError::conflict(
            "jobcost_date_before_last",
            format!(
                "Đã có lần tính giá thành {} {} đến ngày {last}; ngày chốt mới không được trước ngày đó.",
                kind_label(&kind),
                t.code
            ),
        ));
    }
    ensure_cost_not_taken(c, colname, &t.id, input.date, &wip).await?;
    let wip_sql = crate::sqlsafe::sql(&[
        "SELECT COALESCE(SUM(CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END), 0) \
         FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
         WHERE e.voided = 0 AND e.kind NOT IN ('opening','closing') AND a.code = ?3 AND e.posting_date <= ?2 AND ",
        colname,
        " = ?1",
    ]);
    let ledger_wip: i64 = sqlx::query_scalar(wip_sql)
        .bind(&t.id)
        .bind(d2s(input.date))
        .bind(&wip)
        .fetch_one(&mut *c)
        .await
        .map_err(db)?;
    let opening: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(material + labor + machine + overhead), 0) FROM opening_wip WHERE dim_id = ?1 AND account = ?2",
    )
    .bind(&t.id)
    .bind(&wip)
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    let wip_balance = ledger_wip + opening;
    let cost_sql = crate::sqlsafe::sql(&[
        "SELECT a.code, COALESCE(SUM(CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END), 0) AS net \
         FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
         WHERE e.voided = 0 AND e.kind NOT IN ('opening','closing') AND e.posting_date <= ?2 AND ",
        colname,
        " = ?1 AND ",
        COST_FILTER,
        " GROUP BY a.code HAVING net <> 0 ORDER BY a.code",
    ]);
    let lines: Vec<(String, i64)> = sqlx::query_as(cost_sql)
        .bind(&t.id)
        .bind(d2s(input.date))
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
    let pool: i64 = lines.iter().map(|(_, n)| n).sum();
    let total = wip_balance + pool;
    if total < 0 {
        return Err(bad(
            "Tổng chi phí của đối tượng âm; hãy kiểm tra số dư TK dở dang và chi phí.",
        ));
    }
    if input.wip_close > total {
        return Err(AppError::conflict(
            "jobcost_wip_over",
            "Chi phí dở dang cuối kỳ lớn hơn tổng chi phí của đối tượng.",
        ));
    }
    let finished = total - input.wip_close;
    let outputs = out::plan_outputs(&input.outputs, finished)?;
    let (qty, unit_cost) = match input
        .qty
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        None => (String::new(), None),
        Some(s) => {
            let q = Decimal::from_str(s).map_err(|_| bad(format!("Số lượng không hợp lệ: {s}")))?;
            if q <= Decimal::ZERO || q.scale() > 4 {
                return Err(bad(
                    "Số lượng hoàn thành phải lớn hơn 0, tối đa 4 chữ số lẻ.",
                ));
            }
            let unit = (Decimal::from(finished) / q)
                .round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero);
            (
                q.normalize().to_string(),
                Some(i64::try_from(unit).map_err(|_| bad("Giá thành đơn vị quá lớn."))?),
            )
        }
    };
    let memo = input.memo.split_whitespace().collect::<Vec<_>>().join(" ");
    if memo.chars().count() > 300 || memo.chars().any(char::is_control) {
        return Err(bad("Ghi chú: tối đa 300 ký tự, không có ký tự điều khiển."));
    }
    Ok(Plan {
        t,
        kind,
        date: input.date,
        acct_wip: wip,
        acct_finished: fin,
        wip_balance,
        lines,
        pool,
        wip_close: input.wip_close,
        finished,
        qty,
        unit_cost,
        memo,
        outputs,
    })
}

const RUN_SELECT: &str = "SELECT r.id, r.dim_kind, d.code AS dcode, d.name AS dname, r.to_date, r.acct_wip, r.acct_finished, r.wip_balance, \
    r.pool, r.wip_close, r.finished, r.qty, r.unit_cost, r.memo, r.status, r.cancel_reason, \
    (SELECT COALESCE(vv.voucher_no, e.voucher_no) FROM ledger_entry e LEFT JOIN voucher vv ON vv.id = e.voucher_id WHERE e.voucher_id = r.voucher_id AND e.kind <> 'reversal' LIMIT 1) AS vno \
    FROM jobcost_run r JOIN dimension_value d ON d.id = r.dim_id";

async fn run_view(c: &mut SqliteConnection, id: i64) -> Result<JobCostView, AppError> {
    let r = sqlx::query(crate::sqlsafe::sql(&[RUN_SELECT, " WHERE r.id = ?1"]))
        .bind(id)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?
        .ok_or_else(|| AppError::not_found("lần tính giá thành"))?;
    let lines: Vec<(String, i64)> = sqlx::query_as(
        "SELECT account, amount FROM jobcost_line WHERE run_id = ?1 ORDER BY account",
    )
    .bind(id)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let outputs = out::read_outputs(c, id).await?;
    row_view(&r, lines, outputs)
}

fn row_view(
    r: &sqlx::sqlite::SqliteRow,
    lines: Vec<(String, i64)>,
    outputs: Vec<vab_app::prodcost::ProdOutputView>,
) -> Result<JobCostView, AppError> {
    let wip_balance: i64 = col(r, "wip_balance")?;
    let pool: i64 = col(r, "pool")?;
    Ok(JobCostView {
        id: col(r, "id")?,
        kind: col(r, "dim_kind")?,
        code: col(r, "dcode")?,
        name: col(r, "dname")?,
        date: col(r, "to_date")?,
        acct_wip: col(r, "acct_wip")?,
        acct_finished: col(r, "acct_finished")?,
        wip_balance,
        lines: lines
            .into_iter()
            .map(|(account, amount)| ProdCostLine { account, amount })
            .collect(),
        pool,
        total_cost: wip_balance + pool,
        wip_close: col(r, "wip_close")?,
        finished: col(r, "finished")?,
        qty: col(r, "qty")?,
        unit_cost: col(r, "unit_cost")?,
        memo: col(r, "memo")?,
        voucher_no: col(r, "vno")?,
        status: col(r, "status")?,
        cancel_reason: col(r, "cancel_reason")?,
        outputs,
    })
}

impl Db {
    pub(crate) async fn jobcost_preview(
        &self,
        _actor: &Actor,
        input: &JobCostInput,
    ) -> Result<JobCostView, AppError> {
        let mut c = self.write_conn().await?;
        Ok(plan(&mut c, input).await?.view(0, None, "preview"))
    }

    pub(crate) async fn jobcost_runs(
        &self,
        _actor: &Actor,
        kind: Option<&str>,
        code: Option<&str>,
    ) -> Result<Vec<JobCostView>, AppError> {
        let mut c = self.read().await?;
        let ids: Vec<i64> = sqlx::query_scalar(
            "SELECT r.id FROM jobcost_run r JOIN dimension_value d ON d.id = r.dim_id \
             WHERE (?1 IS NULL OR r.dim_kind = ?1) AND (?2 IS NULL OR LOWER(d.code) = LOWER(?2)) \
             ORDER BY r.to_date DESC, r.id DESC",
        )
        .bind(kind)
        .bind(code)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        let mut out = Vec::new();
        for id in ids {
            out.push(run_view(&mut c, id).await?);
        }
        Ok(out)
    }

    pub(crate) async fn jobcost_post(
        &self,
        actor: &Actor,
        input: &JobCostInput,
    ) -> Result<JobCostView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let p = plan(c, input).await?;
            if p.lines.is_empty() && p.finished == 0 {
                return Err(bad(
                    "Chưa có chi phí mới và không có phần hoàn thành để kết chuyển.",
                ));
            }
            let did = DimId::from_uuid(uuid_of(&p.t.id)?);
            let dims = dims_of(&p.kind, did);
            let memo = if p.memo.is_empty() {
                format!(
                    "Giá thành {} {} đến {}",
                    kind_label(&p.kind),
                    p.t.code,
                    d2s(p.date)
                )
            } else {
                p.memo.clone()
            };
            let mut vlines = Vec::new();
            for (account, amount) in &p.lines {
                let (debit, credit) = if *amount > 0 {
                    (p.acct_wip.clone(), account.clone())
                } else {
                    (account.clone(), p.acct_wip.clone())
                };
                vlines.push(VoucherLineInput {
                    debit_code: Some(debit),
                    credit_code: Some(credit),
                    amount: Some(amount.abs()),
                    memo: memo.clone(),
                    dims,
                    ..Default::default()
                });
            }
            let to_finished = p.finished - out::stocked(&p.outputs);
            if to_finished > 0 {
                vlines.push(VoucherLineInput {
                    debit_code: Some(p.acct_finished.clone()),
                    credit_code: Some(p.acct_wip.clone()),
                    amount: Some(to_finished),
                    memo: memo.clone(),
                    dims,
                    ..Default::default()
                });
            }
            let mut voucher: Option<VoucherId> = None;
            if !vlines.is_empty() {
                let saved =
                    save_in_tx(c, actor, None, &pks(p.date, memo.clone(), vlines), None).await?;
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
                voucher = Some(saved.voucher.id);
            }
            let id = sqlx::query(
                "INSERT INTO jobcost_run (dim_kind, dim_id, to_date, acct_wip, acct_finished, wip_balance, pool, wip_close, finished, \
                 qty, unit_cost, memo, voucher_id, status, created_by, created_at) \
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,'posted',?14,?15)",
            )
            .bind(&p.kind)
            .bind(&p.t.id)
            .bind(d2s(p.date))
            .bind(&p.acct_wip)
            .bind(&p.acct_finished)
            .bind(p.wip_balance)
            .bind(p.pool)
            .bind(p.wip_close)
            .bind(p.finished)
            .bind(&p.qty)
            .bind(p.unit_cost)
            .bind(&p.memo)
            .bind(voucher.map(|v| v.as_uuid().as_bytes().to_vec()))
            .bind(&actor.username)
            .bind(t2s(now()))
            .execute(&mut *c)
            .await
            .map_err(db)?
            .last_insert_rowid();
            for (account, amount) in &p.lines {
                sqlx::query("INSERT INTO jobcost_line (run_id, account, amount) VALUES (?1,?2,?3)")
                    .bind(id)
                    .bind(account)
                    .bind(*amount)
                    .execute(&mut *c)
                    .await
                    .map_err(db)?;
            }
            out::post_outputs(
                c,
                actor,
                id,
                &p.outputs,
                p.date,
                &p.acct_wip,
                dims,
                &p.t.code,
            )
            .await?;
            audit::append(
                c,
                &actor.username,
                "jobcost_posted",
                &p.t.code,
                &p.finished.to_string(),
            )
            .await?;
            run_view(c, id).await
        })
    }

    pub(crate) async fn jobcost_cancel(
        &self,
        actor: &Actor,
        id: i64,
        input: &StockCancelInput,
    ) -> Result<JobCostView, AppError> {
        let reason = input.reason.trim().to_owned();
        if reason.is_empty() {
            return Err(AppError::bad_request(
                "reason_required",
                "Phải nhập lý do hủy.",
            ));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let r: Option<RunHead> = sqlx::query_as(
                "SELECT dim_id, to_date, status, voucher_id, (SELECT code FROM dimension_value WHERE id = dim_id) FROM jobcost_run WHERE id = ?1",
            )
            .bind(id)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
            let (dim, to, status, voucher, code) =
                r.ok_or_else(|| AppError::not_found("lần tính giá thành"))?;
            if status != "posted" {
                return Err(AppError::conflict(
                    "jobcost_not_posted",
                    "Lần tính này đã hủy.",
                ));
            }
            let later: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM jobcost_run WHERE dim_id = ?1 AND status = 'posted' AND (to_date > ?2 OR (to_date = ?2 AND id > ?3))",
            )
            .bind(&dim)
            .bind(&to)
            .bind(id)
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
            if later > 0 {
                return Err(AppError::conflict(
                    "not_latest_jobcost",
                    "Chỉ hủy được lần tính giá thành gần nhất của đối tượng. Hãy hủy các lần sau nó trước.",
                ));
            }
            out::cancel_outputs(c, actor, id, &reason).await?;
            if let Some(v) = voucher {
                let vid = VoucherId::from_uuid(uuid_of(&v)?);
                act_in_tx(c, actor, vid, WorkflowAction::Cancel, &reason, input.date).await?;
            }
            sqlx::query(
                "UPDATE jobcost_run SET status = 'cancelled', cancel_reason = ?2 WHERE id = ?1",
            )
            .bind(id)
            .bind(&reason)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            audit::append(c, &actor.username, "jobcost_cancelled", &code, &reason).await?;
            run_view(c, id).await
        })
    }

    pub(crate) async fn jobcost_summary(
        &self,
        _actor: &Actor,
        kind: &str,
        to: Date,
    ) -> Result<JobCostSummary, AppError> {
        let colname = column(kind)?;
        let snap = self.ledger_snapshot().await?;
        let mut tx = snap.tx.lock().await;
        let c: &mut sqlx::SqliteConnection = &mut tx;
        let sql = crate::sqlsafe::sql(&[
            "SELECT d.id AS did, d.code AS dcode, d.name AS dname, d.active AS dactive, a.code AS acode, \
             COALESCE(SUM(CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END), 0) AS net \
             FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
             JOIN dimension_value d ON d.id = ",
            colname,
            " WHERE e.voided = 0 AND e.kind NOT IN ('opening','closing') AND e.posting_date <= ?1 \
             AND (a.code LIKE '621%' OR a.code LIKE '622%' OR a.code LIKE '623%' OR a.code LIKE '627%' \
             OR a.code LIKE '154%' OR a.code LIKE '511%' OR a.code LIKE '512%') \
             AND d.id NOT IN (SELECT dim_id FROM stage_step) \
             AND (a.code LIKE '154%' OR a.code LIKE '51%' OR e.voucher_id IS NULL OR e.voucher_id NOT IN (SELECT voucher_id FROM overhead_run)) \
             GROUP BY d.id, a.code",
        ]);
        let rows = sqlx::query(sql)
            .bind(d2s(to))
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
        let carried: Vec<(Vec<u8>, String, i64)> = sqlx::query_as(
            "SELECT r.dim_id, l.account, SUM(l.amount) FROM jobcost_run r JOIN jobcost_line l ON l.run_id = r.id \
             WHERE r.status = 'posted' AND r.dim_kind = ?1 AND r.to_date <= ?2 GROUP BY r.dim_id, l.account",
        )
        .bind(kind)
        .bind(d2s(to))
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        let finished: Vec<(Vec<u8>, i64)> = sqlx::query_as(
            "SELECT r.dim_id, SUM(r.finished) FROM jobcost_run r WHERE r.status = 'posted' AND r.dim_kind = ?1 AND r.to_date <= ?2 \
             GROUP BY r.dim_id",
        )
        .bind(kind)
        .bind(d2s(to))
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        let opening: Vec<(Vec<u8>, String, String, i64, i64)> = sqlx::query_as(
            "SELECT d.id, d.code, d.name, d.active, SUM(o.material + o.labor + o.machine + o.overhead) \
             FROM opening_wip o JOIN dimension_value d ON d.id = o.dim_id WHERE d.kind = ?1 \
             AND d.id NOT IN (SELECT dim_id FROM stage_step) GROUP BY d.id",
        )
        .bind(kind)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        let shared: Vec<(Vec<u8>, i64)> = sqlx::query_as(
            "SELECT t.dim_id, SUM(t.amount) FROM overhead_target t JOIN overhead_run r ON r.id = t.run_id \
             WHERE r.status = 'posted' AND r.dim_kind = ?1 AND r.to_date <= ?2 GROUP BY t.dim_id",
        )
        .bind(kind)
        .bind(d2s(to))
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        let orders: Vec<(String, String, i64)> = sqlx::query_as(
            "SELECT UPPER(doc_no), doc_no, net_amount FROM order_doc WHERE kind = 'sales_order' AND status <> 'cancelled'",
        )
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        let order_of: BTreeMap<String, (String, i64)> = orders
            .into_iter()
            .map(|(k, no, amt)| (k, (no, amt)))
            .collect();
        #[derive(Default)]
        struct Acc {
            code: String,
            name: String,
            active: bool,
            material: i64,
            labor: i64,
            machine: i64,
            overhead: i64,
            wip: i64,
            revenue: i64,
            carried: i64,
            finished: i64,
        }
        let mut by: BTreeMap<Vec<u8>, Acc> = BTreeMap::new();
        for r in &rows {
            let did: Vec<u8> = col(r, "did")?;
            let a = by.entry(did).or_default();
            a.code = col(r, "dcode")?;
            a.name = col(r, "dname")?;
            a.active = col::<i64>(r, "dactive")? != 0;
            let acode: String = col(r, "acode")?;
            let net: i64 = col(r, "net")?;
            if acode.starts_with("621") {
                a.material += net;
            } else if acode.starts_with("622") {
                a.labor += net;
            } else if acode.starts_with("623") {
                a.machine += net;
            } else if acode.starts_with("627") {
                a.overhead += net;
            } else if acode.starts_with("154") {
                a.wip += net;
            } else {
                a.revenue -= net;
            }
        }
        for (did, account, amount) in carried {
            let Some(a) = by.get_mut(&did) else { continue };
            a.carried += amount;
            if account.starts_with("621") {
                a.material += amount;
            } else if account.starts_with("622") {
                a.labor += amount;
            } else if account.starts_with("623") {
                a.machine += amount;
            } else {
                a.overhead += amount;
            }
        }
        for (did, code, name, active, amount) in opening {
            let a = by.entry(did).or_default();
            a.code = code;
            a.name = name;
            a.active = active != 0;
            a.wip += amount;
        }
        for (did, amount) in shared {
            if let Some(a) = by.get_mut(&did) {
                a.overhead += amount;
                a.carried += amount;
            }
        }
        for (did, f) in finished {
            if let Some(a) = by.get_mut(&did) {
                a.finished += f;
            }
        }
        let mut out: Vec<JobCostRow> = by
            .into_values()
            .map(|a| {
                let incurred = a.material + a.labor + a.machine + a.overhead;
                let direct_wip = a.wip + a.finished - a.carried;
                let total_cost = incurred + direct_wip;
                let order = order_of.get(&a.code.to_uppercase());
                JobCostRow {
                    order_no: order.map(|o| o.0.clone()),
                    order_amount: order.map(|o| o.1),
                    code: a.code,
                    name: a.name,
                    active: a.active,
                    material: a.material,
                    labor: a.labor,
                    machine: a.machine,
                    overhead: a.overhead,
                    direct_wip,
                    total_cost,
                    wip_balance: a.wip,
                    finished: a.finished,
                    revenue: a.revenue,
                    margin: a.revenue - total_cost,
                }
            })
            .collect();
        out.sort_by(|a, b| a.code.cmp(&b.code));
        Ok(JobCostSummary {
            kind: kind.to_owned(),
            to_date: d2s(to),
            rows: out,
        })
    }
}

vab_app::jobcost_ops!(impl_port);

impl Db {
    pub fn jobcost(&self) -> vab_app::service::JobcostService<'_, Db> {
        vab_app::service::JobcostService::new(self)
    }
}
