#![allow(unused_imports)]

use crate::AppError;
use crate::overhead::{OverheadInput, OverheadSource, OverheadView};
use crate::stock::StockCancelInput;
use std::future::Future;
use time::Date;
use vab_domain::permission::{Action, Actor, Function};

#[macro_export]
macro_rules! overhead_ops {
    ($m:ident) => {
        $m! {
            OverheadPort, OverheadService;
            overhead_sources(from: Date, to: Date) -> Vec<OverheadSource> = PeriodClosing.USE;
            overhead_preview(input: &OverheadInput) -> OverheadView = PeriodClosing.USE;
            overhead_runs(year: i32) -> Vec<OverheadView> = PeriodClosing.USE;
            overhead_post(input: &OverheadInput) -> OverheadView = PeriodClosing.CREATE;
            overhead_cancel(id: i64, input: &StockCancelInput) -> OverheadView = PeriodClosing.EDIT;
        }
    };
}

overhead_ops!(define_service);
