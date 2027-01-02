use crate::codec::*;
use crate::stock::*;
use crate::vouchers::{act_in_tx, save_in_tx};
use crate::{Db, audit, db, in_tx};
use rust_decimal::Decimal;
use sqlx::SqliteConnection;
use std::collections::BTreeMap;
use std::str::FromStr;
use time::Date;
use uuid::Uuid;
use vab_app::AppError;
use vab_app::input::VoucherLineInput;
use vab_app::stock::*;
use vab_app::stock_doc::*;
use vab_domain::permission::{Action, Actor, Function};
use vab_domain::workflow::WorkflowAction;
use vab_domain::{ObjectId, VoucherId, VoucherStatus};

vab_app::stock_doc_ops!(impl_port);

impl Db {
    pub fn stock_doc(&self) -> vab_app::service::StockDocService<'_, Db> {
        vab_app::service::StockDocService::new(self)
    }
}

mod analysis;
mod apply;
mod count;
mod docs;
mod links;
mod list;
mod norms;
mod provision;
mod reasons;
mod redo;
mod resolve;
mod transit;
use apply::*;
use count::*;
pub(crate) use links::{
    Src, drop_links_to, ensure_after_edit, issued_nos, issued_of, over_notes, relink,
};
use list::*;
use reasons::*;

fn need_reason(s: &str, what: &str) -> Result<String, AppError> {
    let t = s.trim();
    if t.is_empty() {
        return Err(AppError::bad_request(
            "reason_required",
            format!("Phải nhập lý do {what}."),
        ));
    }
    if t.chars().count() > 500 {
        return Err(bad("Lý do tối đa 500 ký tự."));
    }
    Ok(t.to_owned())
}

fn text(s: &str, what: &str, max: usize) -> Result<String, AppError> {
    let t = s.trim();
    if t.chars().count() > max {
        return Err(bad(format!("{what} tối đa {max} ký tự.")));
    }
    Ok(t.to_owned())
}

fn some(s: Option<&str>) -> Option<&str> {
    s.map(str::trim).filter(|x| !x.is_empty())
}

fn opt_date(s: Option<&str>, what: &str) -> Result<Option<Date>, AppError> {
    match some(s) {
        None => Ok(None),
        Some(x) => s2d(x)
            .map(Some)
            .map_err(|_| bad(format!("{what} không hợp lệ: {x}"))),
    }
}

async fn open_period(c: &mut SqliteConnection, date: Date) -> Result<(), AppError> {
    let ctx = crate::posting::context_for(c, date, None).await?;
    vab_domain::posting::check_period(&ctx, date)?;
    Ok(())
}

fn qty0(s: &str, what: &str) -> Result<Decimal, AppError> {
    let t = s.trim();
    if t.is_empty() {
        return Ok(Decimal::ZERO);
    }
    let d = Decimal::from_str(t).map_err(|_| bad(format!("{what} không hợp lệ: {t}")))?;
    if d < Decimal::ZERO || d.scale() > 4 {
        return Err(bad(format!(
            "{what} phải từ 0 trở lên và có tối đa 4 chữ số thập phân."
        )));
    }
    Ok(d.normalize())
}

fn dec(s: &str) -> Result<Decimal, AppError> {
    Decimal::from_str(s).map_err(AppError::internal)
}

fn share(value: i64, part: Decimal, qty: Decimal) -> i64 {
    use rust_decimal::prelude::ToPrimitive;
    if qty.is_zero() {
        return 0;
    }
    (Decimal::from(value) * part / qty)
        .round_dp_with_strategy(0, rust_decimal::RoundingStrategy::MidpointAwayFromZero)
        .to_i64()
        .unwrap_or(0)
}

async fn next_no(c: &mut SqliteConnection, code: &str, date: Date) -> Result<String, AppError> {
    let rule = crate::vouchers::rule_by_code(c, code).await?;
    let mut seq = crate::vouchers::counter_next(c, &rule, date).await?;
    loop {
        let no = rule
            .format(date, u64::try_from(seq).map_err(AppError::internal)?)?
            .to_string();
        seq += 1;
        if !no_taken(c, code, &no, None).await? {
            crate::vouchers::set_counter(c, &rule, date, seq).await?;
            return Ok(no);
        }
    }
}

async fn no_taken(
    c: &mut SqliteConnection,
    code: &str,
    no: &str,
    except: Option<i64>,
) -> Result<bool, AppError> {
    let n: i64 = if code == "KK" {
        sqlx::query_scalar(
            "SELECT COUNT(*) FROM stock_count WHERE doc_no = ?1 AND status <> 'cancelled' AND id <> ?2",
        )
        .bind(no)
        .bind(except.unwrap_or(0))
        .fetch_one(&mut *c)
        .await
    } else {
        sqlx::query_scalar(
            "SELECT COUNT(*) FROM stock_doc WHERE kind = ?3 AND doc_no = ?1 AND status <> 'cancelled' AND id <> ?2",
        )
        .bind(no)
        .bind(except.unwrap_or(0))
        .bind(match code {
            "NK" => "receipt",
            "XK" => "issue",
            _ => "transfer",
        })
        .fetch_one(&mut *c)
        .await
    }
    .map_err(db)?;
    Ok(n > 0)
}

async fn typed_no(
    c: &mut SqliteConnection,
    code: &str,
    no: &str,
    except: Option<i64>,
) -> Result<String, AppError> {
    let no = vab_domain::numbering::VoucherNo::new(no)?.to_string();
    if no_taken(c, code, &no, except).await? {
        return Err(AppError::conflict(
            "slip_no_taken",
            format!("Số phiếu {no} đã dùng cho một phiếu khác."),
        ));
    }
    Ok(no)
}
