#![allow(unused_imports)]

use crate::AppError;
use crate::cash_forecast::*;
use std::future::Future;
use time::Date;
use vab_domain::permission::{Action, Actor, Function};

#[macro_export]
macro_rules! cash_forecast_ops {
    ($m:ident) => {
        $m! {
            CashForecastPort, CashForecastService;
            cash_forecast(as_of: Date, step: &str, count: u32, with_overdue: bool) -> CashForecast = CashBooks.USE;
            list_cash_plans() -> Vec<CashPlanView> = CashBooks.USE;
            create_cash_plan(input: &CashPlanInput) -> CashPlanView = GeneralJournal.CREATE;
            update_cash_plan(id: i64, input: &CashPlanInput) -> CashPlanView = GeneralJournal.CREATE;
            delete_cash_plan(id: i64) -> () = GeneralJournal.CREATE;
        }
    };
}

cash_forecast_ops!(define_service);
