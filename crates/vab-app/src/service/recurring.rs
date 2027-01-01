#![allow(unused_imports)]

use crate::AppError;
use crate::input::{VoucherInput, VoucherLineInput};
use crate::recurring::*;
use std::future::Future;
use time::Date;
use vab_domain::amortization::Month;
use vab_domain::permission::{Action, Actor, Function};
use vab_domain::workflow::WorkflowAction;
use vab_domain::{ObjectId, VoucherId};

#[macro_export]
macro_rules! recurring_ops {
    ($m:ident) => {
        $m! {
            RecurringPort, RecurringService;
            list_recurring() -> Vec<RecurringView> = GeneralJournal.USE;
            recurring_due(month: &str) -> Vec<RecurringDueView> = GeneralJournal.USE;
            create_recurring(input: &RecurringInput) -> RecurringView = GeneralJournal.CREATE;
            update_recurring(id: i64, input: &RecurringInput) -> RecurringView = GeneralJournal.EDIT;
            create_recurring_from_voucher(input: &RecurringFromVoucher) -> RecurringView = GeneralJournal.CREATE;
            delete_recurring(id: i64) -> () = GeneralJournal.DELETE;
            recurring_run(input: &RecurringRunInput) -> RecurringRunView = GeneralJournal.USE;
            recurring_add_invoice(id: i64, input: &RecurringInvoiceInput) -> RecurringRunItem = GeneralJournal.EDIT;
        }
    };
}

recurring_ops!(define_service);
