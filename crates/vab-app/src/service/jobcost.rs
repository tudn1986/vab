#![allow(unused_imports)]

use crate::AppError;
use crate::jobcost::{JobCostInput, JobCostSummary, JobCostView};
use crate::stock::StockCancelInput;
use std::future::Future;
use time::Date;
use vab_domain::permission::{Action, Actor, Function};

#[macro_export]
macro_rules! jobcost_ops {
    ($m:ident) => {
        $m! {
            JobcostPort, JobcostService;
            jobcost_summary(kind: &str, to: Date) -> JobCostSummary = Reports.USE;
            jobcost_preview(input: &JobCostInput) -> JobCostView = PeriodClosing.USE;
            jobcost_runs(kind: Option<&str>, code: Option<&str>) -> Vec<JobCostView> = PeriodClosing.USE;
            @guarded jobcost_post(input: &JobCostInput) -> JobCostView = PeriodClosing.CREATE , jobcost_post_extra;
            @guarded jobcost_cancel(id: i64, input: &StockCancelInput) -> JobCostView = PeriodClosing.EDIT , jobcost_cancel_extra;
        }
    };
}

jobcost_ops!(define_service);
