#![allow(unused_imports)]

use crate::AppError;
use crate::loans::*;
use std::future::Future;
use time::Date;
use vab_domain::permission::{Action, Actor, Function};

#[macro_export]
macro_rules! loan_ops {
    ($m:ident) => {
        $m! {
            LoanPort, LoanService;
            list_loans(as_of: Date) -> LoanTermView = BankCredit.USE | Reports.USE;
            loan(id: i64, as_of: Date) -> LoanContract = BankCredit.USE | Reports.USE;
            create_loan(input: &LoanInput) -> LoanContract = BankCredit.CREATE;
            update_loan(id: i64, input: &LoanInput) -> LoanContract = BankCredit.EDIT;
            set_loan_status(id: i64, input: &LoanStatusInput) -> LoanContract = BankCredit.EDIT;
            delete_loan(id: i64) -> () = BankCredit.DELETE;
            loan_interest_preview(from: Date, to: Date) -> Vec<LoanInterestLine> = BankCredit.USE;
            post_loan_interest(input: &LoanInterestInput) -> Vec<LoanInterestView> = BankCredit.CREATE;
            cancel_loan_interest(id: i64, input: &LoanCancelInput) -> () = BankCredit.EDIT;
            loan_history(id: i64) -> LoanHistory = BankCredit.USE;
            create_loan_voucher(id: i64, input: &LoanVoucherInput) -> LoanVoucherView = BankCredit.CREATE;
            cancel_loan_voucher(id: i64, input: &LoanCancelInput) -> () = BankCredit.EDIT;
        }
    };
}

loan_ops!(define_service);
