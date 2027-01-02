use crate::codec::*;
use crate::stock::{bad, clean_code, pks};
use crate::trade::{Kind, cancel_trade_in_tx, post_trade_in_tx, view_of as trade_view};
use crate::vouchers::{act_in_tx, save_in_tx};
use crate::{Db, audit, db, in_tx};
use sqlx::SqliteConnection;
use sqlx::sqlite::SqliteRow;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use time::Date;
use vab_app::AppError;
use vab_app::assets::*;
use vab_app::input::VoucherLineInput;
use vab_app::stock::StockCancelInput;
use vab_app::trade::{TradeInput, TradeLine};
use vab_domain::amortization::{
    self, Month, Seg, StartRule, amount_at, seg_amount, seg_due_before, seg_horizon,
};
use vab_domain::permission::{Action, Actor, Function};
use vab_domain::workflow::WorkflowAction;
use vab_domain::{VoucherId, VoucherStatus};

vab_app::assets_ops!(impl_port);

impl Db {
    pub fn assets(&self) -> vab_app::service::AssetsService<'_, Db> {
        vab_app::service::AssetsService::new(self)
    }
}

mod card;
pub(crate) use card::*;
mod linked;
use linked::*;
mod run_rules;
use run_rules::*;
mod create;
pub(crate) use create::*;
mod cards;
mod count;
mod disposal;
mod increase;
mod output;
mod reconcile;
mod revalue;
mod runs;
mod upgrade;
use increase::{guard_no_increase, increase_of};
use revalue::revalues_of;
