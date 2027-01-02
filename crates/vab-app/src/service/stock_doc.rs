#![allow(unused_imports)]

use crate::AppError;
use crate::stock::CostingRun;
use crate::stock_doc::*;
use std::future::Future;
use time::Date;
use vab_domain::permission::{Action, Actor, Function};

#[macro_export]
macro_rules! stock_doc_ops {
    ($m:ident) => {
        $m! {
            StockDocPort, StockDocService;
            stock_reasons() -> Vec<StockReasonView> = Stock.USE;
            set_stock_reason(code: &str, input: &StockReasonInput) -> StockReasonView = Stock.EDIT;
            stock_docs(from: Date, to: Date, kind: Option<&str>) -> Vec<StockDocRow> = Stock.USE;
            stock_doc_get(key: &str) -> StockDocView = Stock.USE;
            stock_doc_lines(from: Date, to: Date, kind: Option<&str>) -> Vec<StockDocLineView> = Stock.USE;
            stock_issue_sources(q: &IssueSourceQuery) -> Vec<IssueSourceRow> = Stock.USE;
            stock_doc_create(input: &StockDocInput, request_id: Option<&str>) -> StockDocView = Stock.CREATE;
            stock_doc_post(id: i64) -> StockDocView = Stock.CREATE;
            stock_doc_unpost(id: i64, input: &StockDocAction) -> StockDocView = Stock.UNPOST;
            stock_doc_reorder(input: &StockOrderInput) -> () = Stock.EDIT;
            stock_on_hand(date: Date, warehouse: Option<&str>) -> Vec<StockOnHandRow> = Stock.USE;
            stock_costing_lines(to: Date, items: &[String]) -> Vec<CostingLine> = StockCosting.USE | Stock.USE;
            stock_costing_post_items(to: Date, items: &[String]) -> CostingRun = StockCosting.POST | Stock.POST;
            stock_aging(as_of: Date, warehouse: Option<&str>) -> Vec<StockAgingRow> = Stock.USE;
            stock_lot_balance(as_of: Date, warehouse: Option<&str>) -> Vec<StockLotBalance> = Stock.USE;
            stock_counts() -> Vec<StockCountView> = Stock.USE;
            stock_count_get(id: i64) -> StockCountView = Stock.USE;
            stock_count_sheet(date: Date, warehouse: &str) -> Vec<StockCountLineView> = Stock.USE;
            stock_count_create(input: &StockCountInput) -> StockCountView = Stock.CREATE;
            stock_count_update(id: i64, input: &StockCountInput) -> StockCountView = Stock.EDIT;
            stock_count_process(id: i64) -> StockCountView = Stock.POST;
            stock_count_reopen(id: i64, input: &StockDocAction) -> StockCountView = Stock.UNPOST;
            stock_count_cancel(id: i64, input: &StockDocAction) -> () = Stock.DELETE;
            stock_count_resolve(id: i64, input: &CountResolutionInput) -> StockCountView = Stock.POST;
            stock_count_unresolve(id: i64, resolution: i64, input: &StockDocAction) -> StockCountView = Stock.UNPOST;
            stock_provision_sheet(as_of: Date, account: Option<&str>) -> ProvisionView = Stock.USE;
            stock_provisions() -> Vec<ProvisionView> = Stock.USE;
            stock_provision_post(input: &ProvisionInput) -> ProvisionView = Stock.POST;
            stock_provision_cancel(id: i64, input: &StockDocAction) -> () = Stock.UNPOST;
            stock_transits(as_of: Date, all: bool) -> Vec<StockTransitView> = Stock.USE;
            stock_transit_receive(id: i64, input: &StockTransitReceiveInput, request_id: Option<&str>) -> StockTransitView = Stock.CREATE;
            item_norms() -> Vec<NormView> = Stock.USE;
            set_item_norm(product: &str, input: &NormInput) -> NormView = Stock.EDIT;
            @guarded stock_doc_update(id: i64, input: &StockDocInput) -> StockDocView = Stock.EDIT , stock_doc_update_extra;
            @guarded stock_doc_cancel(id: i64, input: &StockDocAction) -> () = Stock.DELETE , stock_doc_cancel_extra;
            @guarded stock_costing_redo(input: &CostingRedoInput) -> CostingRedoView = StockCosting.UNPOST | Stock.UNPOST , stock_costing_redo_extra;
        }
    };
}

stock_doc_ops!(define_service);
