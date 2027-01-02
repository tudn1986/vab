#![allow(unused_imports)]

use crate::AppError;
use crate::input::{VoucherInput, VoucherLineInput};
use crate::stock::StockCancelInput;
use crate::trade::*;
use std::collections::BTreeMap;
use std::future::Future;
use vab_domain::permission::{Action, Actor, Function};
use vab_domain::workflow::WorkflowAction;
use vab_domain::{VoucherId, VoucherStatus};

#[macro_export]
macro_rules! trade_adjust_ops {
    ($m:ident) => {
        $m! {
            TradeAdjustPort, TradeAdjustService;
            list_trade_adjusts(kind: Option<&str>, from: time::Date, to: time::Date) -> Vec<AdjustView> = Trade.USE;
            @guarded post_trade_adjust(input: &AdjustInput, request_id: Option<&str>) -> AdjustView = Trade.CREATE, post_trade_adjust_needs;
            @guarded get_trade_adjust(id: VoucherId) -> AdjustView = Trade.USE, get_trade_adjust_needs;
            @guarded cancel_trade_adjust(id: VoucherId, input: &StockCancelInput) -> () = Trade.UNPOST, cancel_trade_adjust_needs;
        }
    };
}

trade_adjust_ops!(define_service);
