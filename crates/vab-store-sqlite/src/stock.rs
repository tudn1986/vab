use crate::account_move::code_at;
use crate::codec::*;
use crate::vouchers::{act_in_tx, save_in_tx};
use crate::{Db, audit, db, in_tx};
use rust_decimal::Decimal;
use sqlx::SqliteConnection;
use std::collections::{BTreeMap, BTreeSet};
use std::str::FromStr;
use time::Date;
use uuid::Uuid;
use vab_app::AppError;
use vab_app::input::{VoucherInput, VoucherLineInput};
use vab_app::stock::*;
use vab_domain::costing::{
    CostMethod, DatedMovement, Flow, Movement, SpecificMove, cost_history_booked, cost_specific,
};
use vab_domain::permission::{Action, Actor, Function};
use vab_domain::workflow::WorkflowAction;
use vab_domain::{ObjectId, VoucherId, VoucherStatus};

vab_app::stock_ops!(impl_port);

impl Db {
    pub fn stock(&self) -> vab_app::service::StockService<'_, Db> {
        vab_app::service::StockService::new(self)
    }
}

mod base;
pub(crate) use base::*;
mod costing_plan;
pub(crate) use costing_plan::*;
mod moves_tx;
pub(crate) use moves_tx::*;
mod cancelling;
pub(crate) use cancelling::*;
mod costing;
pub(crate) use costing::*;
mod lots;
pub(crate) use lots::*;
mod master;
mod movements;
mod slips;
pub(crate) use slips::*;
mod reports;
pub(crate) use reports::reconcile_on;
mod stocktake;
pub(crate) use stocktake::*;
mod settle;
pub(crate) use settle::*;
mod summary;
