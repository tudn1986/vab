#![allow(unused_imports)]

use crate::AppError;
use crate::listing::{
    GridPage, GridQuery, ViewDefaultInput, ViewTemplateInput, ViewTemplateVersion, ViewTemplateView,
};
use std::future::Future;
use vab_domain::permission::{Action, Actor, Function};

#[macro_export]
macro_rules! listing_ops {
    ($m:ident) => {
        $m! {
            ListingPort, ListingService;
            voucher_grid(q: &GridQuery) -> GridPage = CashReceipt.USE | CashPayment.USE | BankCredit.USE | BankDebit.USE | GeneralJournal.USE | Trade.USE;
            list_view_templates(screen: &str) -> Vec<ViewTemplateView> = Reports.USE | CashReceipt.USE | CashPayment.USE | BankCredit.USE | BankDebit.USE | GeneralJournal.USE | Trade.USE | Stock.USE | ViewTemplates.USE;
            view_default(screen: &str) -> ViewDefaultInput = Reports.USE | CashReceipt.USE | CashPayment.USE | BankCredit.USE | BankDebit.USE | GeneralJournal.USE | Trade.USE | Stock.USE | ViewTemplates.USE;
            set_view_default(input: &ViewDefaultInput) -> ViewDefaultInput = Reports.USE | CashReceipt.USE | CashPayment.USE | BankCredit.USE | BankDebit.USE | GeneralJournal.USE | Trade.USE | Stock.USE | ViewTemplates.USE;
            view_template_history(id: i64) -> Vec<ViewTemplateVersion> = Reports.USE | CashReceipt.USE | CashPayment.USE | BankCredit.USE | BankDebit.USE | GeneralJournal.USE | Trade.USE | Stock.USE | ViewTemplates.USE;
            @guarded trade_grid(kind: &str, q: &GridQuery) -> GridPage = Trade.USE | Purchase.USE | Sale.USE, trade_grid_needs;
            @guarded create_view_template(input: &ViewTemplateInput) -> ViewTemplateView = Reports.USE | CashReceipt.USE | CashPayment.USE | BankCredit.USE | BankDebit.USE | GeneralJournal.USE | Trade.USE | Stock.USE | ViewTemplates.USE , create_view_template_extra;
            @guarded update_view_template(id: i64, input: &ViewTemplateInput) -> ViewTemplateView = Reports.USE | CashReceipt.USE | CashPayment.USE | BankCredit.USE | BankDebit.USE | GeneralJournal.USE | Trade.USE | Stock.USE | ViewTemplates.USE , update_view_template_extra;
            @guarded delete_view_template(id: i64) -> ViewTemplateView = Reports.USE | CashReceipt.USE | CashPayment.USE | BankCredit.USE | BankDebit.USE | GeneralJournal.USE | Trade.USE | Stock.USE | ViewTemplates.USE , delete_view_template_extra;
            @guarded restore_view_template(id: i64, version: i64) -> ViewTemplateView = Reports.USE | CashReceipt.USE | CashPayment.USE | BankCredit.USE | BankDebit.USE | GeneralJournal.USE | Trade.USE | Stock.USE | ViewTemplates.USE , restore_view_template_extra;
        }
    };
}

listing_ops!(define_service);
