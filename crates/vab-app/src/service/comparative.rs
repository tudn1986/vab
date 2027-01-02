#![allow(unused_imports)]

use crate::AppError;
use crate::advance::ReasonInput;
use crate::comparative::*;
use std::future::Future;
use time::Date;
use vab_domain::permission::{Action, Actor, Function};

#[macro_export]
macro_rules! comparative_ops {
    ($m:ident) => {
        $m! {
            ComparativePort, ComparativeService;
            list_comparatives() -> Vec<ComparativeSetInfo> = FinancialStatements.USE;
            comparative_form(statement: &str, from: Date, to: Date) -> ComparativeForm = FinancialStatements.USE;
            save_comparative(input: &ComparativeInput) -> ComparativeForm = FinancialStatements.CREATE;
            list_retro_adjustments() -> Vec<RetroView> = GeneralJournal.USE;
            create_retro_adjustment(input: &RetroInput) -> RetroView = GeneralJournal.CREATE;
            cancel_retro_adjustment(id: i64, input: &ReasonInput) -> () = GeneralJournal.DELETE;
        }
    };
}

comparative_ops!(define_service);
