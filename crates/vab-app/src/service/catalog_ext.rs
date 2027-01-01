#![allow(unused_imports)]

use crate::AppError;
use crate::catalog_ext::{
    CatalogListInput, CatalogListRow, CatalogListUpdate, CompanyInput, CompanyView, DataRev,
    ExtInput, ExtRow, NumberRuleView, OpeningInvoiceRow, OpeningInvoicesInput,
    UpdateStockItemInput, UpdateWarehouseInput,
};
use crate::stock::{StockItemView, WarehouseView};
use std::future::Future;
use vab_domain::permission::{Action, Actor, Function};

#[macro_export]
macro_rules! catalog_ext_ops {
    ($m:ident) => {
        $m! {
            CatalogExtPort, CatalogExtService;
            list_catalog(list: &str) -> Vec<CatalogListRow> = Objects.USE | Stock.USE | Assets.USE | Trade.USE | Payroll.USE | Reports.USE;
            add_catalog(list: &str, input: &CatalogListInput) -> CatalogListRow = Objects.CREATE;
            update_catalog(list: &str, code: &str, input: &CatalogListUpdate) -> CatalogListRow = Objects.EDIT;
            delete_catalog(list: &str, code: &str) -> () = Objects.DELETE;
            list_ext(kind: &str) -> Vec<ExtRow> = Objects.USE | Stock.USE | Trade.USE | Reports.USE | Accounts.USE | Assets.USE;
            put_object_ext(key: &str, input: &ExtInput) -> ExtRow = Objects.EDIT;
            put_account_ext(key: &str, input: &ExtInput) -> ExtRow = Accounts.EDIT;
            put_stock_ext(kind: &str, key: &str, input: &ExtInput) -> ExtRow = Stock.EDIT;
            put_asset_ext(key: &str, input: &ExtInput) -> ExtRow = Assets.EDIT;
            get_company() -> CompanyView = Settings.USE | Reports.USE | Reports.PRINT;
            data_rev() -> DataRev = Settings.USE | Reports.USE | Reports.PRINT;
            update_company(input: &CompanyInput) -> CompanyView = Settings.EDIT;
            list_number_rules() -> Vec<NumberRuleView> = NumberRules.USE;
            update_stock_item(code: &str, input: &UpdateStockItemInput) -> StockItemView = Stock.EDIT;
            update_warehouse(code: &str, input: &UpdateWarehouseInput) -> WarehouseView = Stock.EDIT;
            list_opening_invoices() -> Vec<OpeningInvoiceRow> = OpeningBalance.USE | Reports.USE;
            save_opening_invoices(input: &OpeningInvoicesInput) -> Vec<OpeningInvoiceRow> = OpeningBalance.EDIT;
        }
    };
}

catalog_ext_ops!(define_service);
