#![allow(unused_imports)]

use crate::AppError;
use crate::advance::*;
use std::future::Future;
use time::Date;
use vab_domain::ObjectId;
use vab_domain::permission::{Action, Actor, Function};

#[macro_export]
macro_rules! advance_ops {
    ($m:ident) => {
        $m! {
            AdvancePort, AdvanceService;
            advance_open(as_of: Date) -> AdvanceOpenView = GeneralJournal.USE;
            list_advance_settlements(from: Option<Date>, to: Option<Date>) -> Vec<AdvanceSettlementView> = GeneralJournal.USE;
            advance_settlement(id: i64) -> AdvanceSettlementView = GeneralJournal.USE;
            create_advance_settlement(input: &AdvanceSettlementInput) -> AdvanceSettlementView = GeneralJournal.CREATE;
            update_advance_settlement(id: i64, input: &AdvanceSettlementInput) -> AdvanceSettlementView = GeneralJournal.EDIT;
            settle_advance_difference(id: i64, input: &AdvanceDifferenceInput) -> AdvanceSettlementView = GeneralJournal.CREATE;
            cancel_advance_difference(id: i64, input: &ReasonInput) -> AdvanceSettlementView = GeneralJournal.USE;
            cancel_advance_settlement(id: i64, input: &ReasonInput) -> () = GeneralJournal.USE;
        }
    };
}

advance_ops!(define_service);
