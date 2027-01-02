#![allow(unused_imports)]

use crate::AppError;
use crate::bankacct::{BankAccountRow, NewBankAccountInput, UpdateBankAccountInput};
use std::future::Future;
use vab_domain::BankAccountId;
use vab_domain::permission::{Action, Actor, Function};

#[macro_export]
macro_rules! bankacct_ops {
    ($m:ident) => {
        $m! {
            BankacctPort, BankacctService;
            list_bank_accounts() -> Vec<BankAccountRow> = Objects.USE | Reports.USE | Reports.PRINT;
            add_bank_account(input: &NewBankAccountInput) -> BankAccountRow = Objects.CREATE;
            update_bank_account(id: BankAccountId, input: &UpdateBankAccountInput) -> BankAccountRow = Objects.EDIT;
            set_bank_account_active(id: BankAccountId, active: bool) -> () = Objects.EDIT;
        }
    };
}

bankacct_ops!(define_service);
