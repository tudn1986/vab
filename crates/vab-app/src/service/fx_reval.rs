#![allow(unused_imports)]
use crate::AppError;
use crate::fx_reval::*;
use std::future::Future;
use time::Date;
use vab_domain::permission::{Action, Actor, Function};

#[macro_export]
macro_rules! fx_reval_ops {
    ($m:ident) => {
        $m! {
            FxRevalPort, FxRevalService;
            list_docs(filter: &FxDocFilter) -> FxDocList = FxRevaluation.USE;
            get_doc(id: &str) -> FxDocView = FxRevaluation.USE;
            plan(input: &FxDocInput) -> FxPlanView = FxRevaluation.USE;
            create_doc(input: &FxDocInput) -> FxDocView = FxRevaluation.CREATE;
            update_doc(id: &str, input: &FxDocInput) -> FxDocView = FxRevaluation.EDIT;
            delete_doc(id: &str) -> () = FxRevaluation.DELETE;
            post_doc(id: &str, input: &FxPostInput) -> FxDocView = FxRevaluation.POST;
            unpost_doc(id: &str, reason: &str) -> FxDocView = FxRevaluation.UNPOST;
            state(date: Date) -> FxStateView = FxRevaluation.USE | FinancialStatements.USE;
            list_exclusions() -> Vec<FxExclusionView> = FxRevaluation.USE;
            add_exclusion(input: &FxExclusionInput) -> FxExclusionView = FxRevaluation.EDIT;
            remove_exclusion(id: i64) -> () = FxRevaluation.EDIT;
            reval_settings() -> FxRevalSettings = FxRevaluation.USE;
            save_reval_settings(input: &FxRevalSettings) -> FxRevalSettings = FxRevaluation.POST;
        }
    };
}

fx_reval_ops!(define_service);
