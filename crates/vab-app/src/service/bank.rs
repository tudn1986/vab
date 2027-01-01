#![allow(unused_imports)]

use crate::AppError;
use crate::bank::*;
use std::future::Future;
use time::Date;
use vab_domain::permission::{Action, Actor, Function};

#[macro_export]
macro_rules! bank_ops {
    ($m:ident) => {
        $m! {
            BankPort, BankService;
            bank_import(input: &BankImportInput) -> BankImportResult = GeneralJournal.CREATE;
            bank_view(account: &str, currency: &str, from: Date, to: Date) -> BankRecView = CashBooks.USE | Reports.USE;
            bank_set_balance(input: &BankStmtBalanceInput) -> () = GeneralJournal.CREATE;
            bank_auto_match(input: &BankAutoInput) -> usize = GeneralJournal.CREATE;
            bank_match(input: &BankMatchInput) -> () = GeneralJournal.CREATE;
            bank_match_group(input: &BankGroupInput) -> () = GeneralJournal.CREATE;
            bank_unmatch(stmt_id: i64) -> () = GeneralJournal.CREATE;
            bank_delete(stmt_id: i64) -> () = GeneralJournal.CREATE;
            bank_voucher(input: &BankVoucherInput) -> BankVoucherResult = GeneralJournal.CREATE;
            bank_voucher_batch(input: &BankBatchInput) -> BankBatchResult = GeneralJournal.CREATE;
            list_bank_rules() -> Vec<BankRuleView> = CashBooks.USE;
            create_bank_rule(input: &BankRuleInput) -> BankRuleView = GeneralJournal.CREATE;
            update_bank_rule(id: i64, input: &BankRuleInput) -> BankRuleView = GeneralJournal.CREATE;
            delete_bank_rule(id: i64) -> () = GeneralJournal.CREATE;
        }
    };
}

bank_ops!(define_service);
