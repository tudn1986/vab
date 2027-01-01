#![allow(unused_imports)]

use crate::AppError;
use crate::purchase::*;
use crate::stock::StockCancelInput;
use crate::trade::TradeView;
use std::future::Future;
use time::Date;
use vab_domain::VoucherId;
use vab_domain::permission::{Action, Actor, Function};

#[macro_export]
macro_rules! purchase_ops {
    ($m:ident) => {
        $m! {
            PurchasePort, PurchaseService;
            post_invoice_receipt(input: &InvoiceReceiptInput, request_id: Option<&str>) -> InvoiceReceiptView = Purchase.CREATE;
            post_transit_arrival(input: &TransitArrivalInput, request_id: Option<&str>) -> TransitArrivalView = Purchase.CREATE;
            preview_purchase_cost(input: &PurchaseCostInput) -> PurchaseCostView = Purchase.CREATE;
            post_purchase_cost(input: &PurchaseCostInput, request_id: Option<&str>) -> PurchaseCostView = Purchase.CREATE;
            report_purchase_detail(from: Date, to: Date, partner: Option<&str>, item: Option<&str>, buyer: Option<&str>) -> Vec<PurchaseDetailRow> = Reports.USE;
            report_purchase_by_buyer(from: Date, to: Date, buyer: Option<&str>) -> Vec<PurchaseByBuyerRow> = Reports.USE;
            report_payable_invoices(as_of: Date, partner: Option<&str>) -> Vec<PayableInvoiceRow> = Reports.USE;
            report_order_progress(from: Date, to: Date, partner: Option<&str>) -> Vec<OrderProgressRow> = Reports.USE;
            report_transit(as_of: Date, partner: Option<&str>) -> Vec<TransitOpenRow> = Reports.USE;
            report_purchase_cost_recon(from: Date, to: Date) -> Vec<PurchaseCostReconRow> = Reports.USE;
            @guarded invoice_receipt_candidates(partner: Option<&str>, from: Date, to: Date) -> Vec<InvoiceCandidate> = Trade.USE, invoice_receipt_candidates_needs;
            @guarded list_invoice_receipts(partner: Option<&str>, from: Date, to: Date) -> Vec<InvoiceReceiptView> = Trade.USE, list_invoice_receipts_needs;
            @guarded get_invoice_receipt(id: VoucherId) -> InvoiceReceiptView = Trade.USE, get_invoice_receipt_needs;
            @guarded cancel_invoice_receipt(id: VoucherId, input: &StockCancelInput) -> () = Trade.UNPOST, cancel_invoice_receipt_needs;
            @guarded transit_open(as_of: Date, partner: Option<&str>) -> Vec<TransitOpenRow> = Trade.USE, transit_open_needs;
            @guarded list_transit_arrivals(from: Date, to: Date) -> Vec<TransitArrivalView> = Trade.USE, list_transit_arrivals_needs;
            @guarded get_transit_arrival(id: VoucherId) -> TransitArrivalView = Trade.USE, get_transit_arrival_needs;
            @guarded cancel_transit_arrival(id: VoucherId, input: &StockCancelInput) -> () = Trade.UNPOST, cancel_transit_arrival_needs;
            @guarded list_purchase_costs(from: Date, to: Date) -> Vec<PurchaseCostView> = Trade.USE, list_purchase_costs_needs;
            @guarded get_purchase_cost(id: VoucherId) -> PurchaseCostView = Trade.USE, get_purchase_cost_needs;
            @guarded cancel_purchase_cost(id: VoucherId, input: &StockCancelInput) -> () = Trade.UNPOST, cancel_purchase_cost_needs;
            @guarded list_trades_by_buyer(kind: Option<&str>, from: Date, to: Date, buyer: &str) -> Vec<TradeView> = Trade.USE, list_trades_by_buyer_needs;
        }
    };
}

purchase_ops!(define_service);
