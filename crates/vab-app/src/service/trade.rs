#![allow(unused_imports)]

use crate::AppError;
use crate::input::{VoucherInput, VoucherLineInput};
use crate::stock::StockCancelInput;
use crate::trade::*;
use std::collections::BTreeMap;
use std::future::Future;
use time::Date;
use vab_domain::permission::{Action, Actor, Function};
use vab_domain::tax::{InvoiceInfo, LineTax, TaxDirection, TaxRole};
use vab_domain::workflow::WorkflowAction;
use vab_domain::{ObjectId, VoucherId, VoucherStatus};

#[macro_export]
macro_rules! trade_ops {
    ($m:ident) => {
        $m! {
            TradePort, TradeService;
            post_sale(input: &TradeInput, request_id: Option<&str>) -> TradeView = Sale.CREATE;
            post_purchase(input: &TradeInput, request_id: Option<&str>) -> TradeView = Purchase.CREATE;
            partner_offset(input: &OffsetInput, request_id: Option<&str>) -> $crate::ports::VoucherView = Trade.CREATE;
            @guarded get_trade(id: VoucherId) -> TradeView = Trade.USE, get_trade_needs;
            @guarded update_trade(id: VoucherId, input: &TradeInput) -> TradeView = Trade.EDIT, update_trade_needs;
            @guarded update_trade_checked(id: VoucherId, input: &TradeInput, expected_version: Option<i64>) -> TradeView = Trade.EDIT, update_trade_checked_needs;
            @guarded trade_input(id: VoucherId) -> TradeInput = Trade.USE, trade_input_needs;
            @guarded purchase_suggest(q: &$crate::suggest::SuggestQuery) -> $crate::suggest::SuggestAnswer = Trade.CREATE, purchase_suggest_needs;
            @guarded suggest_config() -> $crate::suggest::SuggestConfig = Trade.CREATE, suggest_config_needs;
            @guarded mark_trade_seen(id: VoucherId, input: &$crate::suggest::SeenInput) -> TradeInput = Trade.EDIT, mark_trade_seen_needs;
            @guarded list_trades(kind: Option<&str>, from: Date, to: Date) -> Vec<TradeView> = Trade.USE, list_trades_needs;
            @guarded list_trades_page(kind: Option<&str>, from: Date, to: Date, limit: i64, offset: i64, status: Option<&str>, text: Option<&str>) -> Vec<TradeView> = Trade.USE, list_trades_page_needs;
            @guarded count_trades(kind: Option<&str>, from: Date, to: Date, status: Option<&str>, text: Option<&str>) -> i64 = Trade.USE, count_trades_needs;
            @guarded cancel_trade(id: VoucherId, input: &StockCancelInput) -> () = Trade.UNPOST, cancel_trade_needs;
            @guarded unpost_trade(id: VoucherId, input: &StockCancelInput) -> TradeView = Trade.UNPOST, unpost_trade_needs;
            @guarded repost_trade(id: VoucherId) -> TradeView = Trade.EDIT, repost_trade_needs;
        }
    };
}

trade_ops!(define_service);

pub fn viewable_kind<'a>(
    actor: &Actor,
    kind: Option<&'a str>,
) -> Result<Option<&'a str>, AppError> {
    if let Some(k) = kind.map(str::trim).filter(|k| !k.is_empty()) {
        return Ok(Some(k));
    }
    match (
        actor.has(Function::Sale, Action::USE),
        actor.has(Function::Purchase, Action::USE),
    ) {
        (true, true) => Ok(None),
        (true, false) => Ok(Some("sale")),
        (false, true) => Ok(Some("purchase")),
        (false, false) => Err(AppError::forbidden()),
    }
}
