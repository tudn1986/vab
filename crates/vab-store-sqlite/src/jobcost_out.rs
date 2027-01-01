use crate::stock::{bad, cancel_receipt_in_tx, receipt_in_tx_dims};
use crate::{Db, audit, db};
use rust_decimal::Decimal;
use sqlx::SqliteConnection;
use std::str::FromStr;
use time::Date;
use vab_app::AppError;
use vab_app::jobcost::JobCostInput;
use vab_app::prodcost::{ProdOutputInput, ProdOutputView};
use vab_app::stock::{StockCancelInput, StockReceiptInput};
use vab_domain::Dims;
use vab_domain::permission::{Action, Actor, Function};
use vab_domain::prodcost as rules;

pub(crate) struct OutPlan {
    pub(crate) code: String,
    pub(crate) qty: String,
    pub(crate) coef: String,
    pub(crate) total: i64,
    pub(crate) unit: i64,
    pub(crate) warehouse: Option<String>,
}

fn dec(s: &str, what: &str, n: usize) -> Result<Decimal, AppError> {
    let d = Decimal::from_str(s.trim())
        .map_err(|_| bad(format!("Thành phẩm dòng {n}: {what} không hợp lệ: {s}")))?;
    if d <= Decimal::ZERO || d.scale() > 4 {
        return Err(bad(format!(
            "Thành phẩm dòng {n}: {what} phải lớn hơn 0, tối đa 4 chữ số lẻ."
        )));
    }
    Ok(d)
}

pub(crate) fn plan_outputs(
    outs: &[ProdOutputInput],
    finished: i64,
) -> Result<Vec<OutPlan>, AppError> {
    if outs.is_empty() {
        return Ok(Vec::new());
    }
    if outs.len() > 200 {
        return Err(bad("Tối đa 200 thành phẩm trong một lần tính giá thành."));
    }
    let mut meta = Vec::with_capacity(outs.len());
    let mut rows = Vec::with_capacity(outs.len());
    for (i, o) in outs.iter().enumerate() {
        let n = i + 1;
        let code = o.code.trim();
        if code.is_empty() {
            return Err(bad(format!("Thành phẩm dòng {n}: chưa có mã.")));
        }
        if meta
            .iter()
            .any(|(c, _, _, _): &(String, String, String, Option<String>)| {
                c.eq_ignore_ascii_case(code)
            })
        {
            return Err(bad(format!("Thành phẩm {code} khai hai lần.")));
        }
        let qty = dec(&o.qty, "số lượng", n)?;
        let coef = match o.coef.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(s) => dec(s, "hệ số", n)?,
            None => Decimal::ONE,
        };
        let wh = o
            .warehouse
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        meta.push((
            code.to_owned(),
            qty.normalize().to_string(),
            coef.normalize().to_string(),
            wh,
        ));
        rows.push(rules::Output {
            code: code.to_owned(),
            qty,
            coef,
        });
    }
    let costs = rules::allocate(finished, &rows).map_err(|e| bad(e.to_string()))?;
    Ok(meta
        .into_iter()
        .zip(costs)
        .map(|((code, qty, coef, warehouse), oc)| OutPlan {
            code,
            qty,
            coef,
            total: oc.total,
            unit: oc.unit,
            warehouse,
        })
        .collect())
}

pub(crate) fn stocked(p: &[OutPlan]) -> i64 {
    p.iter()
        .filter(|o| o.warehouse.is_some())
        .map(|o| o.total)
        .sum()
}

pub(crate) fn views(p: &[OutPlan]) -> Vec<ProdOutputView> {
    p.iter()
        .map(|o| ProdOutputView {
            code: o.code.clone(),
            qty: o.qty.clone(),
            coef: o.coef.clone(),
            total: o.total,
            unit: o.unit,
            warehouse: o.warehouse.clone(),
            receipt_move_id: None,
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn post_outputs(
    c: &mut SqliteConnection,
    actor: &Actor,
    run_id: i64,
    outs: &[OutPlan],
    date: Date,
    acct_wip: &str,
    dims: Dims,
    object: &str,
) -> Result<(), AppError> {
    for (i, o) in outs.iter().enumerate() {
        let mut move_id: Option<i64> = None;
        if let Some(w) = &o.warehouse {
            if o.total <= 0 {
                return Err(bad(format!(
                    "Giá thành thành phẩm {} bằng 0, không thể lập phiếu nhập kho.",
                    o.code
                )));
            }
            let q = Decimal::from_str(&o.qty).map_err(AppError::internal)?;
            let m = receipt_in_tx_dims(
                c,
                actor,
                &StockReceiptInput {
                    item: o.code.clone(),
                    warehouse: w.clone(),
                    date,
                    qty: o.qty.clone(),
                    amount: o.total,
                    counter_account: acct_wip.to_owned(),
                    object_code: None,
                    memo: format!("Nhập kho thành phẩm {} theo giá thành {object}", o.code),
                    inventory_account: None,
                },
                None,
                q,
                dims,
            )
            .await?;
            move_id = Some(m.id);
        }
        sqlx::query(
            "INSERT INTO jobcost_output (run_id, line_no, code, qty, coef, total, unit, warehouse, receipt_move_id) \
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
        )
        .bind(run_id)
        .bind(i as i64 + 1)
        .bind(&o.code)
        .bind(&o.qty)
        .bind(&o.coef)
        .bind(o.total)
        .bind(o.unit)
        .bind(&o.warehouse)
        .bind(move_id)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    }
    Ok(())
}

pub(crate) async fn read_outputs(
    c: &mut SqliteConnection,
    run_id: i64,
) -> Result<Vec<ProdOutputView>, AppError> {
    type Row = (
        String,
        String,
        String,
        i64,
        Option<i64>,
        Option<String>,
        Option<i64>,
    );
    let rows: Vec<Row> =
        sqlx::query_as(
            "SELECT code, qty, coef, total, unit, warehouse, receipt_move_id FROM jobcost_output WHERE run_id = ?1 ORDER BY line_no",
        )
        .bind(run_id)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
    Ok(rows
        .into_iter()
        .map(
            |(code, qty, coef, total, unit, warehouse, receipt_move_id)| ProdOutputView {
                code,
                qty,
                coef,
                total,
                unit: unit.unwrap_or(0),
                warehouse,
                receipt_move_id,
            },
        )
        .collect())
}

pub(crate) async fn cancel_costing_receipt(
    c: &mut SqliteConnection,
    actor: &Actor,
    move_id: i64,
    input: &StockCancelInput,
    run: &str,
) -> Result<(), AppError> {
    let found: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM stock_move WHERE id = ?1")
        .bind(move_id)
        .fetch_one(&mut *c)
        .await
        .map_err(db)?;
    if found == 0 {
        audit::append(
            c,
            &actor.username,
            "costing_receipt_missing",
            run,
            &format!(
                "Phiếu nhập số {move_id} không còn trong sổ kho; hủy lần tính mà không hủy phiếu."
            ),
        )
        .await?;
        return Ok(());
    }
    cancel_receipt_in_tx(c, actor, move_id, input).await
}

pub(crate) async fn cancel_outputs(
    c: &mut SqliteConnection,
    actor: &Actor,
    run_id: i64,
    reason: &str,
) -> Result<(), AppError> {
    let receipts: Vec<i64> = sqlx::query_scalar(
        "SELECT receipt_move_id FROM jobcost_output WHERE run_id = ?1 AND receipt_move_id IS NOT NULL ORDER BY line_no",
    )
    .bind(run_id)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let on_receipt_date = StockCancelInput {
        reason: reason.to_owned(),
        date: None,
    };
    for m in receipts {
        let run = format!("lần tính theo đối tượng số {run_id}");
        cancel_costing_receipt(c, actor, m, &on_receipt_date, &run).await?;
    }
    Ok(())
}

impl Db {
    pub(crate) async fn jobcost_post_extra(
        &self,
        _actor: &Actor,
        input: &JobCostInput,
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

    pub(crate) async fn jobcost_cancel_extra(
        &self,
        _actor: &Actor,
        id: i64,
        _input: &StockCancelInput,
    ) -> Result<Vec<(Function, Action)>, AppError> {
        let mut r = self.read().await?;
        let n: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM jobcost_output WHERE run_id = ?1 AND receipt_move_id IS NOT NULL",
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
}
