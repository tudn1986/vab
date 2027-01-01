use crate::assets::account_ok;
use crate::codec::*;
use crate::stock::{bad, clean_code, pks};
use crate::vouchers::{act_in_tx, save_in_tx};
use crate::{Db, audit, db, in_tx};
use sqlx::SqliteConnection;
use sqlx::sqlite::SqliteRow;
use std::collections::BTreeMap;
use time::Date;
use vab_app::AppError;
use vab_app::input::{VoucherInput, VoucherLineInput};
use vab_app::payroll::*;
use vab_app::stock::StockCancelInput;
use vab_domain::amortization::Month;
use vab_domain::payroll::{self as pr, ParamSet, Params, Pay, Person, PitMode};
use vab_domain::permission::Actor;
use vab_domain::workflow::WorkflowAction;
use vab_domain::{ObjectId, VoucherId, VoucherStatus};

vab_app::payroll_ops!(impl_port);

impl Db {
    pub fn payroll(&self) -> vab_app::service::PayrollService<'_, Db> {
        vab_app::service::PayrollService::new(self)
    }
}

mod advances;
mod attendance;
mod insurance;
mod leave;
mod line_insurance;
use line_insurance::month_rules;
mod pitreturn;
mod qtt;

mod common;
use common::*;
mod employee_rules;
use employee_rules::*;
mod run_rules;
use run_rules::*;
mod employees;
pub(crate) use employees::mask_salary_audit;
mod pit;
mod posting;
mod runs;
mod settings;
