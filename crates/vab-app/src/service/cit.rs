#![allow(unused_imports)]

use crate::AppError;
use crate::cit::*;
use crate::input::VoucherLineInput;
use crate::stock::StockCancelInput;
use std::future::Future;
use time::{Date, Month};
use vab_domain::cit as rules;
use vab_domain::permission::{Action, Actor, Function};
use vab_domain::workflow::WorkflowAction;
use vab_domain::{VoucherId, VoucherStatus};

#[macro_export]
macro_rules! cit_ops {
    ($m:ident) => {
        $m! {
            CitPort, CitService;
            cit_setting() -> CitSetting = PeriodClosing.USE;
            set_cit_setting(input: &CitSetting) -> CitSetting = Settings.EDIT;
            add_cit_adjustment(input: &CitAdjustmentInput) -> CitAdjustmentView = PeriodClosing.CREATE;
            cit_adjustments(year: i32) -> Vec<CitAdjustmentView> = PeriodClosing.USE;
            delete_cit_adjustment(id: i64) -> () = PeriodClosing.EDIT;
            cit_return_inputs(year: i32) -> CitReturnInputs = PeriodClosing.USE;
            cit_preview(input: &CitRunInput) -> CitRunView = PeriodClosing.USE;
            cit_runs(year: i32) -> Vec<CitRunView> = PeriodClosing.USE;
            cit_post(input: &CitRunInput) -> CitRunView = PeriodClosing.CREATE;
            cit_cancel(id: i64, input: &StockCancelInput) -> CitRunView = PeriodClosing.EDIT;
        }
    };
}

cit_ops!(define_service);
