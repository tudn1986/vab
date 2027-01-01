#![allow(unused_imports)]

use crate::AppError;
use crate::ext101h::*;
use std::future::Future;
use time::Date;
use vab_domain::permission::{Action, Actor, Function};

#[macro_export]
macro_rules! ext101h_ops {
    ($m:ident) => {
        $m! {
            Ext101hPort, Ext101hService;
            merge_object(code: &str, input: &MergeInput) -> MergeView = Objects.EDIT;
            merge_item(code: &str, input: &MergeInput) -> MergeView = Stock.EDIT;
            list_merges() -> Vec<MergeView> = Objects.USE | Stock.USE;
            save_currency(input: &CurrencyInput) -> vab_domain::money::Currency = Currencies.CREATE;
            closing_rules() -> ClosingRulesView = PeriodClosing.USE;
            order_profit(from: Option<Date>, to: Option<Date>) -> Vec<OrderProfitRow> = Trade.USE;
            save_closing_rules(input: &ClosingRulesInput) -> ClosingRulesView = PeriodClosing.CREATE;
            @guarded voucher_due(id: vab_domain::VoucherId) -> VoucherDueView = Trade.USE, voucher_due_needs;
            @guarded save_voucher_due(id: vab_domain::VoucherId, input: &VoucherDueInput) -> VoucherDueView = Trade.EDIT, save_voucher_due_needs;
        }
    };
}

ext101h_ops!(define_service);
