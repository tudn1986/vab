#![allow(unused_imports)]

use crate::AppError;
use crate::assembly::{AssemblyCompleteInput, AssemblyInput, AssemblyView};
use crate::stock::StockCancelInput;
use std::future::Future;
use time::Date;
use vab_domain::permission::{Action, Actor, Function};

#[macro_export]
macro_rules! assembly_ops {
    ($m:ident) => {
        $m! {
            AssemblyPort, AssemblyService;
            list_assemblies(kind: Option<&str>, status: Option<&str>, from: Option<Date>, to: Option<Date>) -> Vec<AssemblyView> = Stock.USE;
            get_assembly(id: i64) -> AssemblyView = Stock.USE;
            add_assembly(input: &AssemblyInput) -> AssemblyView = Stock.CREATE;
            complete_assembly(id: i64, input: &AssemblyCompleteInput) -> AssemblyView = Stock.POST;
            reopen_assembly(id: i64, input: &StockCancelInput) -> AssemblyView = Stock.UNPOST;
            cancel_assembly(id: i64, input: &StockCancelInput) -> AssemblyView = Stock.DELETE;
        }
    };
}

assembly_ops!(define_service);
