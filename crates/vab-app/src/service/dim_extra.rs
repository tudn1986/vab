#![allow(unused_imports)]

use crate::AppError;
use crate::dim_extra::*;
use std::future::Future;
use time::Date;
use vab_domain::permission::{Action, Actor, Function};
use vab_domain::{DimId, DimKind};

#[macro_export]
macro_rules! dim_extra_ops {
    ($m:ident) => {
        $m! {
            DimExtraPort, DimExtraService;
            list_dim_categories(kind: Option<DimKind>) -> Vec<DimCategory> = Objects.USE;
            save_dim_category(input: &DimCategory) -> DimCategory = Objects.EDIT;
            delete_dim_category(kind: DimKind, code: &str) -> () = Objects.EDIT;
            list_dim_details(kind: Option<DimKind>) -> Vec<DimDetail> = Objects.USE;
            dim_detail(id: DimId) -> DimDetail = Objects.USE;
            set_dim_detail(id: DimId, input: &DimDetailInput) -> DimDetail = Objects.EDIT;
            dim_budget(id: DimId) -> DimBudget = Objects.USE;
            set_dim_budget(id: DimId, input: &DimBudgetInput) -> DimBudget = Objects.EDIT;
            dim_budget_report(id: DimId, from: Option<Date>, to: Date) -> BudgetReport = Reports.USE;
        }
    };
}

dim_extra_ops!(define_service);
