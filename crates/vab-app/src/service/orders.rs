#![allow(unused_imports)]

use crate::AppError;
use crate::orders::{OrderCancelInput, OrderInput, OrderLinkInput, OrderView};
use std::future::Future;
use time::Date;
use vab_domain::permission::{Action, Actor, Function};

#[macro_export]
macro_rules! orders_ops {
    ($m:ident) => {
        $m! {
            OrdersPort, OrdersService;
            list_orders(kind: Option<&str>, status: Option<&str>, from: Option<Date>, to: Option<Date>) -> Vec<OrderView> = Trade.USE;
            get_order(id: i64) -> OrderView = Trade.USE;
            add_order(input: &OrderInput) -> OrderView = Trade.CREATE;
            update_order(id: i64, input: &OrderInput) -> OrderView = Trade.EDIT;
            update_order_checked(id: i64, input: &OrderInput, expected_version: Option<i64>) -> OrderView = Trade.EDIT;
            delete_order(id: i64) -> () = Trade.DELETE;
            confirm_order(id: i64) -> OrderView = Trade.EDIT;
            close_order(id: i64) -> OrderView = Trade.EDIT;
            cancel_order(id: i64, input: &OrderCancelInput) -> OrderView = Trade.EDIT;
            convert_quote(id: i64) -> OrderView = Trade.CREATE;
            link_order_document(id: i64, input: &OrderLinkInput) -> OrderView = Trade.EDIT;
            unlink_order_document(id: i64, voucher_id: &str) -> OrderView = Trade.EDIT;
        }
    };
}

orders_ops!(define_service);
