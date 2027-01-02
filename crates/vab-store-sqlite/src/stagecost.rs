use crate::assets::account_ok;
use crate::codec::*;
use crate::jobcost_out::cancel_costing_receipt;
use crate::stock::{bad, pks, receipt_in_tx_split};
use crate::vouchers::{act_in_tx, save_in_tx};
use crate::{Db, audit, db, in_tx};
use rust_decimal::{Decimal, RoundingStrategy};
use sqlx::SqliteConnection;
use std::collections::BTreeMap;
use std::str::FromStr;
use time::Date;
use vab_app::AppError;
use vab_app::input::VoucherLineInput;
use vab_app::prodcost::ProdCostLine;
use vab_app::stagecost::*;
use vab_app::stock::{StockCancelInput, StockReceiptInput};
use vab_domain::permission::{Action, Actor, Function};
use vab_domain::stagecost::{CellKey, StageCalc, StageCell, compute};
use vab_domain::workflow::WorkflowAction;
use vab_domain::{DimId, Dims, VoucherId, VoucherStatus};

mod routes;
mod view;

pub(super) struct Step {
    pub(super) id: i64,
    pub(super) seq: i64,
    pub(super) name: String,
    pub(super) dim: Vec<u8>,
    pub(super) cost_object: String,
    pub(super) cost_object_name: String,
    pub(super) item: String,
    pub(super) along: bool,
}

type StepRow = (i64, i64, String, Vec<u8>, String, String, String, String);

pub(super) async fn steps_of(c: &mut SqliteConnection, route: i64) -> Result<Vec<Step>, AppError> {
    let rows: Vec<StepRow> = sqlx::query_as(
        "SELECT s.id, s.seq, s.name, s.dim_id, d.code, d.name, s.item, s.material_at FROM stage_step s \
         JOIN dimension_value d ON d.id = s.dim_id WHERE s.route_id = ?1 ORDER BY s.seq",
    )
    .bind(route)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    Ok(rows
        .into_iter()
        .map(
            |(id, seq, name, dim, cost_object, cost_object_name, item, at)| Step {
                id,
                seq,
                name,
                dim,
                cost_object,
                cost_object_name,
                item,
                along: at == "along",
            },
        )
        .collect())
}

pub(super) async fn last_run(
    c: &mut SqliteConnection,
    route: i64,
) -> Result<Option<(i64, String)>, AppError> {
    sqlx::query_as(
        "SELECT id, month FROM stage_run WHERE route_id = ?1 AND status = 'posted' ORDER BY month DESC LIMIT 1",
    )
    .bind(route)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)
}

fn element_of(account: &str) -> usize {
    match account.get(..3) {
        Some("621") => 0,
        Some("622") => 1,
        Some("623") => 2,
        _ => 3,
    }
}

fn qty(s: &str, n: usize, what: &str) -> Result<Decimal, AppError> {
    let s = s.trim();
    if s.is_empty() {
        return Ok(Decimal::ZERO);
    }
    let d = Decimal::from_str(s)
        .map_err(|_| bad(format!("Công đoạn {n}: {what} không hợp lệ: {s}")))?;
    if d < Decimal::ZERO || d.scale() > 4 {
        return Err(bad(format!(
            "Công đoạn {n}: {what} không được âm, tối đa 4 chữ số lẻ."
        )));
    }
    Ok(d.normalize())
}

struct Own {
    lines: Vec<(String, i64)>,
    direct: i64,
    by_element: [i64; 4],
}

struct Plan {
    route: (i64, String, String),
    month: String,
    to: Date,
    wip: String,
    finished: String,
    memo: String,
    steps: Vec<Step>,
    calc: Vec<StageCalc>,
    own: Vec<Own>,
    cells: Vec<Vec<StageCell>>,
    open_qty: Vec<String>,
    received: Vec<Decimal>,
    warehouses: Vec<String>,
    warnings: Vec<String>,
}

type Opening = (Vec<BTreeMap<CellKey, i64>>, Vec<String>);

async fn opening_of(
    c: &mut SqliteConnection,
    steps: &[Step],
    last: Option<i64>,
    wip: &str,
) -> Result<Opening, AppError> {
    let mut cells = vec![BTreeMap::new(); steps.len()];
    let mut qtys = vec![String::new(); steps.len()];
    let at = |id: i64| steps.iter().position(|s| s.id == id);
    let Some(run) = last else {
        for (i, s) in steps.iter().enumerate() {
            let o: Option<(i64, i64, i64, i64)> = sqlx::query_as(
                "SELECT material, labor, machine, overhead FROM opening_wip WHERE dim_id = ?1 AND account = ?2",
            )
            .bind(&s.dim)
            .bind(wip)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
            if let Some((a, b, m, o)) = o {
                for (e, v) in [a, b, m, o].into_iter().enumerate() {
                    if v != 0 {
                        cells[i].insert((i, e), v);
                    }
                }
            }
        }
        return Ok((cells, qtys));
    };
    let rows: Vec<(i64, i64, String, i64)> = sqlx::query_as(
        "SELECT step_id, origin_id, element, wip FROM stage_run_cost WHERE run_id = ?1 AND wip <> 0",
    )
    .bind(run)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    for (step, origin, element, v) in rows {
        let e = ELEMENTS.iter().position(|x| *x == element);
        if let (Some(i), Some(o), Some(e)) = (at(step), at(origin), e) {
            cells[i].insert((o, e), v);
        }
    }
    let rows: Vec<(i64, String)> =
        sqlx::query_as("SELECT step_id, wip_qty FROM stage_run_step WHERE run_id = ?1")
            .bind(run)
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
    for (step, q) in rows {
        if let Some(i) = at(step) {
            qtys[i] = q;
        }
    }
    Ok((cells, qtys))
}

async fn own_costs(
    c: &mut SqliteConnection,
    s: &Step,
    to: Date,
    wip: &str,
    in_wip: i64,
) -> Result<Own, AppError> {
    let lines: Vec<(String, i64)> = sqlx::query_as(
        "SELECT a.code, COALESCE(SUM(CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END), 0) AS net \
         FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
         WHERE e.voided = 0 AND e.kind NOT IN ('opening','closing') AND e.posting_date <= ?2 AND l.dim_cost_object = ?1 \
         AND (a.code LIKE '621%' OR a.code LIKE '622%' OR a.code LIKE '623%' OR a.code LIKE '627%') \
         AND (e.voucher_id IS NULL OR e.voucher_id NOT IN (SELECT voucher_id FROM overhead_run)) \
         GROUP BY a.code HAVING net <> 0 ORDER BY a.code",
    )
    .bind(&s.dim)
    .bind(d2s(to))
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let ledger: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END), 0) \
         FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
         WHERE e.voided = 0 AND e.kind NOT IN ('opening','closing') AND e.posting_date <= ?2 AND l.dim_cost_object = ?1 AND a.code = ?3",
    )
    .bind(&s.dim)
    .bind(d2s(to))
    .bind(wip)
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    let opening: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(material + labor + machine + overhead), 0) FROM opening_wip WHERE dim_id = ?1 AND account = ?2",
    )
    .bind(&s.dim)
    .bind(wip)
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    let direct = ledger + opening - in_wip;
    let mut by_element = [0i64; 4];
    for (a, n) in &lines {
        by_element[element_of(a)] += n;
    }
    by_element[3] += direct;
    Ok(Own {
        lines,
        direct,
        by_element,
    })
}

fn stage_calc(
    n: usize,
    count: usize,
    s: &Step,
    q: Option<&StageQtyInput>,
    warnings: &mut Vec<String>,
) -> Result<(StageCalc, String), AppError> {
    let blank = StageQtyInput::default();
    let q = q.unwrap_or(&blank);
    let completed = qty(&q.completed, n, "số lượng hoàn thành")?;
    let wip_qty = qty(&q.wip_qty, n, "số lượng dở dang")?;
    let method = match q.wip_method.trim() {
        "" => "equivalent",
        m @ ("equivalent" | "material" | "manual" | "none") => m,
        m => {
            return Err(bad(format!(
                "Công đoạn {n}: cách đánh giá dở dang không hợp lệ: {m}"
            )));
        }
    };
    let percent = qty(&q.wip_percent, n, "mức độ hoàn thành")?;
    if percent > Decimal::ONE_HUNDRED {
        return Err(bad(format!(
            "Công đoạn {n}: mức độ hoàn thành tối đa 100 %."
        )));
    }
    let warehouse = q.warehouse.trim().to_owned();
    let mut stocked = qty(&q.stocked_qty, n, "số lượng nhập kho")?;
    if n == count {
        stocked = if warehouse.is_empty() {
            Decimal::ZERO
        } else {
            completed
        };
    }
    if stocked > completed {
        return Err(bad(format!(
            "Công đoạn {n}: số lượng nhập kho lớn hơn số lượng hoàn thành."
        )));
    }
    if stocked > Decimal::ZERO {
        if warehouse.is_empty() {
            return Err(bad(format!("Công đoạn {n}: chọn kho nhập bán thành phẩm.")));
        }
        if s.item.is_empty() {
            return Err(bad(format!(
                "Công đoạn {n}: quy trình chưa khai mã hàng của công đoạn nên không nhập kho được."
            )));
        }
    }
    if method == "equivalent" && !wip_qty.is_zero() && percent.is_zero() {
        warnings.push(format!(
            "Công đoạn {n}: sản phẩm dở dang chưa có mức độ hoàn thành, chi phí chế biến tính hết cho sản phẩm hoàn thành."
        ));
    }
    Ok((
        StageCalc {
            completed,
            wip_qty,
            percent,
            method: method.to_owned(),
            manual: q.wip_amount,
            stocked,
            material_along: s.along,
            ..StageCalc::default()
        },
        if stocked.is_zero() {
            String::new()
        } else {
            warehouse
        },
    ))
}

async fn plan(c: &mut SqliteConnection, i: &StageRunInput) -> Result<Plan, AppError> {
    let (_, to) = crate::prodcost::month_range(&i.month)?;
    let route: (i64, String, String) =
        sqlx::query_as("SELECT id, code, name FROM stage_route WHERE id = ?1")
            .bind(i.route_id)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?
            .ok_or_else(|| AppError::not_found("quy trình sản xuất"))?;
    let steps = steps_of(c, route.0).await?;
    if let Some(q) = i
        .steps
        .iter()
        .find(|q| !steps.iter().any(|s| s.id == q.step_id))
    {
        return Err(bad(format!("Quy trình không có công đoạn {}.", q.step_id)));
    }
    let last = last_run(c, route.0).await?;
    if let Some((_, m)) = &last
        && *m >= i.month
    {
        return Err(AppError::conflict(
            "stage_month_posted",
            format!(
                "Quy trình đã tính giá thành tháng {m}. Hãy hủy lần tính đó trước khi tính lại."
            ),
        ));
    }
    let (wip, finished) = (
        crate::leafpick::given_or(c, Some(&i.acct_wip), "154", "tài khoản chi phí dở dang").await?,
        crate::leafpick::given_or(c, Some(&i.acct_finished), "155", "tài khoản thành phẩm").await?,
    );
    if wip == finished {
        return Err(bad("TK dở dang và TK nhận thành phẩm phải khác nhau."));
    }
    account_ok(c, &wip, "chi phí dở dang", &["asset"]).await?;
    account_ok(c, &finished, "thành phẩm", &["asset", "expense"]).await?;
    let memo = i.memo.split_whitespace().collect::<Vec<_>>().join(" ");
    if memo.chars().count() > 300 {
        return Err(bad("Diễn giải tối đa 300 ký tự."));
    }
    let (opening, open_qty) = opening_of(c, &steps, last.map(|l| l.0), &wip).await?;
    let mut warnings = Vec::new();
    let (mut calc, mut own, mut warehouses, mut received) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut incoming = Decimal::ZERO;
    for (k, s) in steps.iter().enumerate() {
        let n = k + 1;
        let q = i.steps.iter().find(|q| q.step_id == s.id);
        let (mut x, wh) = stage_calc(n, steps.len(), s, q, &mut warnings)?;
        let in_wip: i64 = opening
            .iter()
            .flat_map(|cells| cells.iter())
            .filter(|((origin, _), _)| *origin == k)
            .map(|(_, v)| *v)
            .sum();
        crate::jobcost::ensure_cost_not_taken(c, "l.dim_cost_object", &s.dim, to, &wip).await?;
        let costs = own_costs(c, s, to, &wip, in_wip).await?;
        x.opening = opening[k].clone();
        x.own = costs.by_element;
        let open = Decimal::from_str(&open_qty[k]).unwrap_or(Decimal::ZERO);
        let gap = open + incoming - x.completed - x.wip_qty;
        if k > 0 && !gap.is_zero() {
            warnings.push(format!(
                "Công đoạn {n}: số lượng vào {} khác số lượng hoàn thành cộng dở dang {}. Kiểm tra hao hụt hoặc bán thành phẩm xuất từ kho.",
                (open + incoming).normalize(),
                (x.completed + x.wip_qty).normalize()
            ));
        }
        received.push(incoming);
        incoming = x.completed - x.stocked;
        calc.push(x);
        own.push(costs);
        warehouses.push(wh);
    }
    let cells = compute(&calc)?;
    Ok(Plan {
        route,
        month: i.month.clone(),
        to,
        wip,
        finished,
        memo,
        steps,
        calc,
        own,
        cells,
        open_qty,
        received,
        warehouses,
        warnings,
    })
}

fn by_origin(
    steps: &[Step],
    cells: &[StageCell],
    f: fn(&StageCell) -> i64,
) -> Result<Vec<(Dims, i64)>, AppError> {
    let mut out = Vec::new();
    for (k, s) in steps.iter().enumerate() {
        let n: i64 = cells.iter().filter(|x| x.origin == k).map(f).sum();
        if n != 0 {
            let dims = Dims {
                cost_object: Some(DimId::from_uuid(uuid_of(&s.dim)?)),
                ..Dims::default()
            };
            out.push((dims, n));
        }
    }
    Ok(out)
}

fn entry(debit: &str, credit: &str, amount: i64, dims: Dims, memo: &str) -> VoucherLineInput {
    let (debit, credit) = if amount > 0 {
        (debit, credit)
    } else {
        (credit, debit)
    };
    VoucherLineInput {
        debit_code: Some(debit.to_owned()),
        credit_code: Some(credit.to_owned()),
        amount: Some(amount.abs()),
        memo: memo.to_owned(),
        dims,
        ..Default::default()
    }
}

fn voucher_lines(p: &Plan, memo: &str) -> Result<Vec<VoucherLineInput>, AppError> {
    let mut lines = Vec::new();
    for (s, own) in p.steps.iter().zip(&p.own) {
        let dims = Dims {
            cost_object: Some(DimId::from_uuid(uuid_of(&s.dim)?)),
            ..Dims::default()
        };
        for (account, amount) in &own.lines {
            lines.push(entry(
                &p.wip,
                account,
                *amount,
                dims,
                &format!("{memo}: {}", s.name),
            ));
        }
    }
    if let Some(last) = p.cells.last() {
        for (dims, amount) in by_origin(&p.steps, last, |x| x.moved)? {
            lines.push(entry(
                &p.finished,
                &p.wip,
                amount,
                dims,
                &format!("{memo}: hoàn thành"),
            ));
        }
    }
    Ok(lines)
}

async fn stock_in(
    c: &mut SqliteConnection,
    actor: &Actor,
    p: &Plan,
    k: usize,
    memo: &str,
) -> Result<Option<i64>, AppError> {
    let (s, x) = (&p.steps[k], &p.calc[k]);
    if x.stocked.is_zero() {
        return Ok(None);
    }
    let parts = by_origin(&p.steps, &p.cells[k], |x| x.stocked)?;
    let amount: i64 = parts.iter().map(|(_, n)| n).sum();
    if amount <= 0 || parts.iter().any(|(_, n)| *n < 0) {
        return Err(bad(format!(
            "Công đoạn {}: giá thành nhập kho phải lớn hơn 0 ở mọi công đoạn phát sinh.",
            k + 1
        )));
    }
    let m = receipt_in_tx_split(
        c,
        actor,
        &StockReceiptInput {
            item: s.item.clone(),
            warehouse: p.warehouses[k].clone(),
            date: p.to,
            qty: x.stocked.normalize().to_string(),
            amount,
            counter_account: p.wip.clone(),
            object_code: None,
            memo: format!("Nhập kho {} công đoạn {}: {memo}", s.item, s.name),
            inventory_account: None,
        },
        None,
        x.stocked,
        &parts,
    )
    .await?;
    Ok(Some(m.id))
}

impl Db {
    pub(crate) async fn stage_preview(
        &self,
        _actor: &Actor,
        input: &StageRunInput,
    ) -> Result<StageRunView, AppError> {
        let mut c = self.read().await?;
        Ok(view::of_plan(&plan(&mut c, input).await?))
    }

    pub(crate) async fn stage_post_extra(
        &self,
        _actor: &Actor,
        input: &StageRunInput,
    ) -> Result<Vec<(Function, Action)>, AppError> {
        let stocked = input.steps.iter().any(|s| !s.warehouse.trim().is_empty());
        Ok(if stocked {
            vec![(Function::Stock, Action::CREATE)]
        } else {
            Vec::new()
        })
    }

    pub(crate) async fn stage_cancel_extra(
        &self,
        _actor: &Actor,
        id: i64,
        _input: &StockCancelInput,
    ) -> Result<Vec<(Function, Action)>, AppError> {
        let mut r = self.read().await?;
        let n: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM stage_run_step WHERE run_id = ?1 AND receipt_move_id IS NOT NULL",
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

    pub(crate) async fn stage_post(
        &self,
        actor: &Actor,
        input: &StageRunInput,
    ) -> Result<StageRunView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let p = plan(c, input).await?;
            if p.cells.iter().all(Vec::is_empty) {
                return Err(bad("Các công đoạn chưa có chi phí nào để tính giá thành."));
            }
            let memo = if p.memo.is_empty() {
                format!("Giá thành {} tháng {}", p.route.1, p.month)
            } else {
                p.memo.clone()
            };
            let lines = voucher_lines(&p, &memo)?;
            let mut voucher: Option<Vec<u8>> = None;
            if !lines.is_empty() {
                let saved =
                    save_in_tx(c, actor, None, &pks(p.to, memo.clone(), lines), None).await?;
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
                voucher = Some(saved.voucher.id.blob());
            }
            let id = sqlx::query(
                "INSERT INTO stage_run (route_id, month, to_date, acct_wip, acct_finished, memo, voucher_id, created_by, created_at) \
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            )
            .bind(p.route.0)
            .bind(&p.month)
            .bind(d2s(p.to))
            .bind(&p.wip)
            .bind(&p.finished)
            .bind(&p.memo)
            .bind(voucher)
            .bind(&actor.username)
            .bind(t2s(now()))
            .execute(&mut *c)
            .await
            .map_err(db)?
            .last_insert_rowid();
            for k in 0..p.steps.len() {
                let receipt = stock_in(c, actor, &p, k, &memo).await?;
                save_step(c, id, &p, k, receipt).await?;
            }
            audit::append(c, &actor.username, "stagecost_posted", &p.route.1, &p.month).await?;
            view::run(c, id).await
        })
    }

    pub(crate) async fn stage_cancel(
        &self,
        actor: &Actor,
        id: i64,
        input: &StockCancelInput,
    ) -> Result<StageRunView, AppError> {
        let reason = input.reason.trim().to_owned();
        if reason.is_empty() {
            return Err(AppError::bad_request(
                "reason_required",
                "Phải nhập lý do hủy.",
            ));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let row: Option<(i64, String, String, Option<Vec<u8>>)> = sqlx::query_as(
                "SELECT route_id, month, status, voucher_id FROM stage_run WHERE id = ?1",
            )
            .bind(id)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
            let (route, month, status, voucher) =
                row.ok_or_else(|| AppError::not_found("lần tính giá thành"))?;
            if status != "posted" {
                return Err(AppError::conflict(
                    "already_cancelled",
                    "Lần tính này đã hủy.",
                ));
            }
            if last_run(c, route).await?.is_some_and(|(l, _)| l != id) {
                return Err(AppError::conflict(
                    "not_latest_stagecost",
                    "Chỉ hủy được lần tính của tháng gần nhất. Hãy hủy các tháng sau nó trước.",
                ));
            }
            let receipts: Vec<i64> = sqlx::query_scalar(
                "SELECT s.receipt_move_id FROM stage_run_step s JOIN stage_step t ON t.id = s.step_id \
                 WHERE s.run_id = ?1 AND s.receipt_move_id IS NOT NULL ORDER BY t.seq",
            )
            .bind(id)
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
            sqlx::query("UPDATE stage_run_step SET receipt_move_id = NULL WHERE run_id = ?1")
                .bind(id)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            let same_day = StockCancelInput {
                reason: reason.clone(),
                date: None,
            };
            for m in receipts {
                cancel_costing_receipt(c, actor, m, &same_day, &month).await?;
            }
            if let Some(v) = voucher {
                act_in_tx(
                    c,
                    actor,
                    VoucherId::from_uuid(uuid_of(&v)?),
                    WorkflowAction::Cancel,
                    &reason,
                    input.date,
                )
                .await?;
            }
            sqlx::query(
                "UPDATE stage_run SET status = 'cancelled', cancel_reason = ?2 WHERE id = ?1",
            )
            .bind(id)
            .bind(&reason)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            audit::append(c, &actor.username, "stagecost_cancelled", &month, &reason).await?;
            view::run(c, id).await
        })
    }
}

async fn save_step(
    c: &mut SqliteConnection,
    run: i64,
    p: &Plan,
    k: usize,
    receipt: Option<i64>,
) -> Result<(), AppError> {
    let (s, x) = (&p.steps[k], &p.calc[k]);
    sqlx::query(
        "INSERT INTO stage_run_step (run_id, step_id, completed, wip_qty, wip_percent, wip_method, stocked_qty, item, warehouse, \
         receipt_move_id) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
    )
    .bind(run)
    .bind(s.id)
    .bind(x.completed.to_string())
    .bind(x.wip_qty.to_string())
    .bind(x.percent.to_string())
    .bind(&x.method)
    .bind(x.stocked.to_string())
    .bind(&s.item)
    .bind(&p.warehouses[k])
    .bind(receipt)
    .execute(&mut *c)
    .await
    .map_err(db)?;
    for x in &p.cells[k] {
        sqlx::query(
            "INSERT INTO stage_run_cost (run_id, step_id, origin_id, element, opening, added, wip, stocked, moved) \
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
        )
        .bind(run)
        .bind(s.id)
        .bind(p.steps[x.origin].id)
        .bind(ELEMENTS[x.element])
        .bind(x.opening)
        .bind(x.added)
        .bind(x.wip)
        .bind(x.stocked)
        .bind(x.moved)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    }
    for (account, amount) in &p.own[k].lines {
        sqlx::query(
            "INSERT INTO stage_run_line (run_id, step_id, account, amount) VALUES (?1,?2,?3,?4)",
        )
        .bind(run)
        .bind(s.id)
        .bind(account)
        .bind(*amount)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    }
    Ok(())
}

pub(super) fn unit_cost(finished: i64, completed: Decimal) -> Option<i64> {
    if completed.is_zero() {
        return None;
    }
    let u = Decimal::from(finished)
        .checked_div(completed)?
        .round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero);
    i64::try_from(u).ok()
}

vab_app::stagecost_ops!(impl_port);

impl Db {
    pub fn stagecosts(&self) -> vab_app::service::StagecostService<'_, Db> {
        vab_app::service::StagecostService::new(self)
    }
}
