#![allow(unused_imports)]

use crate::AppError;
use crate::deferred::*;
use crate::stock::StockCancelInput;
use std::future::Future;
use time::Date;
use vab_domain::permission::{Action, Actor, Function};

#[macro_export]
macro_rules! deferred_ops {
    ($m:ident) => {
        $m! {
            DeferredPort, DeferredService;
            list_deferred_revenues() -> Vec<DeferredRevenue> = Depreciation.USE | Assets.USE;
            deferred_revenue(id: i64) -> DeferredRevenue = Depreciation.USE | Assets.USE;
            create_deferred_revenue(input: &DeferredRevenueInput) -> DeferredRevenue = Assets.CREATE;
            update_deferred_revenue(id: i64, input: &DeferredRevenueInput) -> DeferredRevenue = Assets.EDIT;
            set_deferred_status(id: i64, input: &DeferredStatusInput) -> DeferredRevenue = Assets.EDIT;
            delete_deferred_revenue(id: i64) -> () = Assets.DELETE;
            deferred_run_preview(month: &str) -> DeferredRunView = Depreciation.USE | Assets.USE;
            deferred_run_post(month: &str) -> DeferredRunView = Depreciation.POST | Assets.POST;
            deferred_runs() -> Vec<DeferredRunRecord> = Depreciation.USE | Assets.USE;
            deferred_run_cancel(month: &str, input: &StockCancelInput) -> () = Depreciation.UNPOST | Assets.UNPOST;
            deferred_check(as_of: Date) -> Vec<DeferredCheck> = Assets.USE;
        }
    };
}

deferred_ops!(define_service);
