#![allow(unused_imports)]

use crate::AppError;
use crate::input::VoucherLineInput;
use crate::prodcost::*;
use crate::stock::{StockCancelInput, StockReceiptInput};
use std::future::Future;
use std::str::FromStr;
use time::{Date, Month};
use vab_domain::permission::{Action, Actor, Function};
use vab_domain::prodcost as rules;
use vab_domain::workflow::WorkflowAction;
use vab_domain::{VoucherId, VoucherStatus};

#[macro_export]
macro_rules! prodcost_ops {
    ($m:ident) => {
        $m! {
            ProdcostPort, ProdcostService;
            prodcost_preview(input: &ProdCostInput) -> ProdCostView = PeriodClosing.USE;
            prodcost_runs(year: i32) -> Vec<ProdCostView> = PeriodClosing.USE;
            @guarded prodcost_post(input: &ProdCostInput) -> ProdCostView = PeriodClosing.CREATE , prodcost_post_extra;
            @guarded prodcost_cancel(id: i64, input: &StockCancelInput) -> ProdCostView = PeriodClosing.EDIT , prodcost_cancel_extra;
        }
    };
}

prodcost_ops!(define_service);
