#![allow(unused_imports)]
use crate::closing::*;

use crate::AppError;
use crate::input::{OpeningLineInput, OpeningSaveInput};
use std::collections::HashMap;
use std::future::Future;
use time::Date;
use vab_domain::closing::*;
use vab_domain::permission::{Action, Actor, Function};
use vab_domain::posting::{OpeningLine, build_opening, build_reversal, check_period};
use vab_domain::*;

#[macro_export]
macro_rules! closing_ops_ops {
    ($m:ident) => {
        $m! {
            ClosingOpsPort, ClosingOpsService;
            set_opening(lines: &[OpeningLineInput]) -> OpeningResult = OpeningBalance.CREATE;
            save_opening(lines: &[OpeningLineInput], save: &OpeningSaveInput) -> OpeningResult = OpeningBalance.CREATE;
            save_opening_checked(lines: &[OpeningLineInput], save: &OpeningSaveInput, expected_version: Option<i64>) -> OpeningResult = OpeningBalance.CREATE;
            get_opening() -> OpeningView = OpeningBalance.USE;
            fx_revaluation_preview(date: Date) -> FxPreview = PeriodClosing.USE;
            fx_revaluation_post(date: Date) -> FxPreview = PeriodClosing.CREATE;
            fx_revaluation_post_413(date: Date) -> FxPreview = PeriodClosing.CREATE;
            fx_revaluation_cancel(entry_no: i64, reason: &str) -> FxCancelOut = PeriodClosing.CREATE;
            closing_preview(from: Date, to: Date) -> ClosingPreview = PeriodClosing.USE;
            closing_post(from: Date, to: Date) -> ClosingPreview = PeriodClosing.CREATE;
            closing_cancel(entry_no: i64, reason: &str) -> ClosingCancelOut = PeriodClosing.CREATE;
            close_year(year: FiscalYearId) -> YearCloseResult = PeriodLock.CREATE;
            list_years() -> Vec<FiscalYear> = Reports.USE;
        }
    };
}

closing_ops_ops!(define_service);
