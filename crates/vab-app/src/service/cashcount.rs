#![allow(unused_imports)]

use crate::AppError;
use crate::cashcount::{CashBookBalance, CashCancelInput, CashCountInput, CashCountView};
use std::future::Future;
use time::Date;
use vab_domain::permission::{Action, Actor, Function};

#[macro_export]
macro_rules! cashcount_ops {
    ($m:ident) => {
        $m! {
            CashcountPort, CashcountService;
            list_cash_counts(from: Option<Date>, to: Option<Date>) -> Vec<CashCountView> = CashBooks.USE | CashReceipt.USE | CashPayment.USE | Reports.USE | Reports.PRINT;
            get_cash_count(id: i64) -> CashCountView = CashBooks.USE | CashBooks.PRINT | CashReceipt.USE | CashPayment.USE | Reports.USE | Reports.PRINT;
            cash_book_balance(gl_account: &str, date: Date) -> CashBookBalance = CashBooks.USE | CashReceipt.USE | CashPayment.USE | Reports.USE | Reports.PRINT;
            add_cash_count(input: &CashCountInput) -> CashCountView = CashPayment.CREATE;
            update_cash_count(id: i64, input: &CashCountInput) -> CashCountView = CashPayment.EDIT;
            @guarded confirm_cash_count(id: i64) -> CashCountView = CashPayment.POST , confirm_cash_count_extra;
            @guarded cancel_cash_count(id: i64, input: &CashCancelInput) -> CashCountView = CashPayment.EDIT , cancel_cash_count_extra;
        }
    };
}

cashcount_ops!(define_service);
