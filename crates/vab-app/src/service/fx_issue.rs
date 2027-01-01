#![allow(unused_imports)]

use crate::AppError;
use crate::fx_issue::*;
use std::future::Future;
use vab_domain::permission::{Action, Actor, Function};

#[macro_export]
macro_rules! fx_issue_ops {
    ($m:ident) => {
        $m! {
            FxIssuePort, FxIssueService;
            fx_issue_preview(input: &FxIssueRange) -> FxIssueView = PeriodClosing.USE;
            fx_issue_post(input: &FxIssueRange) -> FxIssueView = PeriodClosing.CREATE;
            fx_issue_sources(line: &str) -> FxIssueSourceView = PeriodClosing.USE;
            set_fx_issue_picks(input: &FxPickInput) -> FxIssueSourceView = PeriodClosing.EDIT;
            set_fx_issue_method(input: &FxMethodInput) -> FxMethodView = Settings.EDIT;
        }
    };
}

fx_issue_ops!(define_service);
