#![allow(unused_imports)]

use crate::AppError;
use crate::branch::*;
use std::future::Future;
use vab_domain::permission::{Action, Actor, Function};

#[macro_export]
macro_rules! branch_ops {
    ($m:ident) => {
        $m! {
            BranchPort, BranchService;
            save_branch(input: &BranchInput) -> BranchView = Settings.EDIT;
            delete_branch(code: &str) -> () = Settings.EDIT;
            @guarded voucher_branch(id: vab_domain::VoucherId) -> VoucherBranchView = GeneralJournal.USE | CashReceipt.USE | CashPayment.USE | BankCredit.USE | BankDebit.USE | PeriodClosing.USE , voucher_branch_extra;
            @guarded set_voucher_branch(id: vab_domain::VoucherId, input: &BranchPick) -> VoucherBranchView = GeneralJournal.USE | CashReceipt.USE | CashPayment.USE | BankCredit.USE | BankDebit.USE | PeriodClosing.USE , set_voucher_branch_extra;
        }
    };
}

branch_ops!(define_service);
