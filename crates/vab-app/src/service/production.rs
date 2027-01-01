#![allow(unused_imports)]

use crate::AppError;
use crate::production::*;
use std::future::Future;
use vab_domain::permission::{Action, Actor, Function};

#[macro_export]
macro_rules! production_ops {
    ($m:ident) => {
        $m! {
            ProductionPort, ProductionService;
            list_production_orders(status: Option<&str>) -> Vec<ProductionOrder> = Stock.USE;
            production_order(id: i64) -> ProductionOrder = Stock.USE;
            create_production_order(input: &ProductionOrderInput) -> ProductionOrder = Stock.CREATE;
            update_production_order(id: i64, input: &ProductionOrderInput) -> ProductionOrder = Stock.EDIT;
            set_production_status(id: i64, input: &ProductionStatusInput) -> ProductionOrder = Stock.EDIT;
            opening_wip() -> OpeningWip = OpeningBalance.USE;
            set_opening_wip(input: &OpeningWipInput) -> OpeningWip = OpeningBalance.EDIT;
            set_opening_wip_checked(input: &OpeningWipInput, reason: Option<&str>) -> OpeningWip = OpeningBalance.EDIT;
        }
    };
}

production_ops!(define_service);
