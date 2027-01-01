#![allow(unused_imports)]

use crate::AppError;
use crate::input::{VoucherInput, VoucherLineInput};
use crate::stock::*;
use std::collections::BTreeMap;
use std::future::Future;
use std::str::FromStr;
use time::Date;
use vab_domain::costing::{
    CostMethod, DatedMovement, Flow, Movement, SpecificMove, cost_history, cost_specific,
};
use vab_domain::permission::{Action, Actor, Function};
use vab_domain::workflow::WorkflowAction;
use vab_domain::{ObjectId, VoucherId, VoucherStatus};

#[macro_export]
macro_rules! stock_ops {
    ($m:ident) => {
        $m! {
            StockPort, StockService;
            add_warehouse(input: &NewWarehouseInput) -> WarehouseView = Stock.CREATE;
            list_warehouses() -> Vec<WarehouseView> = Stock.USE;
            add_stock_item(input: &NewStockItemInput) -> StockItemView = Stock.CREATE;
            stock_items_import(items: &[NewStockItemInput]) -> usize = Stock.CREATE;
            stock_openings_import(rows: &[StockOpeningInput]) -> usize = Stock.CREATE;
            set_warehouse_active(code: &str, active: bool) -> () = Stock.EDIT;
            set_stock_item_active(code: &str, active: bool) -> () = Stock.EDIT;
            list_stock_items() -> Vec<StockItemView> = Stock.USE;
            stock_opening(input: &StockOpeningInput) -> StockMoveView = Stock.CREATE;
            stock_receipt(input: &StockReceiptInput, request_id: Option<&str>) -> StockMoveView = Stock.CREATE;
            stock_issue(input: &StockIssueInput) -> StockMoveView = Stock.CREATE;
            stock_transfer(input: &StockTransferInput) -> StockTransferView = Stock.CREATE;
            stock_receipt_slip(input: &StockReceiptSlipInput, request_id: Option<&str>) -> StockSlipView = Stock.CREATE;
            stock_issue_slip(input: &StockIssueSlipInput, request_id: Option<&str>) -> StockSlipView = Stock.CREATE;
            stock_transfer_slip(input: &StockTransferSlipInput, request_id: Option<&str>) -> StockSlipView = Stock.CREATE;
            stock_cancel_transfer(move_id: i64) -> () = Stock.DELETE;
            stock_cancel_opening(move_id: i64) -> () = Stock.DELETE;
            stock_lots(item: &str, warehouse: &str) -> Vec<StockLotView> = Stock.USE;
            stock_stocktake(input: &StocktakeInput) -> StocktakeView = Stock.CREATE;
            stock_stocktake_batch(input: &StocktakeBatchInput) -> Vec<StocktakeView> = Stock.CREATE;
            stock_stocktakes() -> Vec<StocktakeView> = Stock.USE;
            stock_costing_preview(to: Date) -> CostingRun = StockCosting.USE | Stock.USE;
            stock_costing_post(to: Date) -> CostingRun = StockCosting.POST | Stock.POST;
            stock_card(item: &str, warehouse: Option<&str>) -> Vec<StockCardLine> = Stock.USE;
            stock_reconciliation(as_of: Date) -> Vec<StockReconciliationRow> = Stock.USE;
            stock_cancel_issue(move_id: i64) -> () = Stock.DELETE;
            stock_cancel_receipt(move_id: i64, input: &StockCancelInput) -> () = Stock.UNPOST;
            stock_costing_runs() -> Vec<CostingRunView> = StockCosting.USE | Stock.USE;
            stock_cancel_costing(voucher: VoucherId, input: &StockCancelInput) -> () = StockCosting.UNPOST | Stock.UNPOST;
            stock_summary(from: Date, to: Date, item: Option<&str>, warehouse: Option<&str>) -> Vec<StockSummaryRow> = Stock.USE;
            @guarded stock_cancel_stocktake(id: i64, input: &StockCancelInput) -> () = Stock.DELETE , stock_cancel_stocktake_extra;
        }
    };
}

stock_ops!(define_service);
