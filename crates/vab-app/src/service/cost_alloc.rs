#![allow(unused_imports)]

use crate::AppError;
use crate::cost_alloc::*;
use std::future::Future;
use time::Date;
use vab_domain::DimKind;
use vab_domain::permission::{Action, Actor, Function};

#[macro_export]
macro_rules! cost_alloc_ops {
    ($m:ident) => {
        $m! {
            CostAllocPort, CostAllocService;
            cost_alloc_sources(kind: DimKind, from: Date, to: Date, exclude: Option<i64>) -> Vec<AllocSource> = GeneralJournal.USE;
            cost_alloc_basis(kind: DimKind, from: Date, to: Date, basis: &str) -> Vec<AllocBasisRow> = GeneralJournal.USE;
            list_cost_allocs() -> Vec<CostAllocView> = GeneralJournal.USE;
            create_cost_alloc(input: &CostAllocInput) -> CostAllocView = GeneralJournal.CREATE;
            update_cost_alloc(id: i64, input: &CostAllocInput) -> CostAllocView = GeneralJournal.EDIT;
            update_cost_alloc_checked(id: i64, input: &CostAllocInput, expected_version: Option<i64>) -> CostAllocView = GeneralJournal.EDIT;
            delete_cost_alloc(id: i64) -> () = GeneralJournal.DELETE;
            cost_alloc_report(kind: DimKind, from: Date, to: Date) -> AllocReport = Reports.USE;
        }
    };
}

cost_alloc_ops!(define_service);
