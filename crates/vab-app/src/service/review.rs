#![allow(unused_imports)]

use crate::AppError;
use crate::review::*;
use std::future::Future;
use vab_domain::permission::{Action, Actor, Function};

#[macro_export]
macro_rules! review_ops {
    ($m:ident) => {
        $m! {
            ReviewPort, ReviewService;
            list_review_items(defs: &[ReviewDef]) -> Vec<ReviewItem> = Reports.USE;
            sign_review_item(code: &str, input: &ReviewSignInput) -> ReviewItem = FinancialStatements.APPROVE;
            unsign_review_item(code: &str, input: &ReviewSignInput) -> ReviewItem = FinancialStatements.APPROVE;
            review_text(code: &str, draft: &str) -> String = Reports.USE | FinancialStatements.USE | Payroll.USE | PeriodClosing.USE;
        }
    };
}

review_ops!(define_service);
