#![allow(unused_imports)]

use crate::AppError;
use crate::cash_item::*;
use std::future::Future;
use time::Date;
use vab_domain::permission::{Action, Actor, Function};

#[macro_export]
macro_rules! cash_item_ops {
    ($m:ident) => {
        $m! {
            CashItemPort, CashItemService;
            save_cash_item(input: &CashItemInput) -> CashItemView = Settings.EDIT;
            delete_cash_item(code: &str) -> () = Settings.EDIT;
            cash_item_summary(from: Date, to: Date) -> Vec<CashItemSummaryRow> = CashBooks.USE | Reports.USE;
            @guarded voucher_cash_item(id: vab_domain::VoucherId) -> VoucherCashItemView = GeneralJournal.USE | CashReceipt.USE | CashPayment.USE | BankCredit.USE | BankDebit.USE , voucher_cash_item_extra;
            @guarded set_voucher_cash_item(id: vab_domain::VoucherId, input: &CashItemPick) -> VoucherCashItemView = GeneralJournal.USE | CashReceipt.USE | CashPayment.USE | BankCredit.USE | BankDebit.USE , set_voucher_cash_item_extra;
        }
    };
}

cash_item_ops!(define_service);
