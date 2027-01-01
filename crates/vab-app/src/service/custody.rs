#![allow(unused_imports)]

use crate::AppError;
use crate::custody::{CustodyBalance, CustodyDoc, CustodyEntry, CustodyInput};
use crate::stock_doc::StockDocAction;
use std::future::Future;
use time::Date;
use vab_domain::permission::{Action, Actor, Function};

#[macro_export]
macro_rules! custody_ops {
    ($m:ident) => {
        $m! {
            CustodyPort, CustodyService;
            custody_docs(from: Date, to: Date) -> Vec<CustodyDoc> = Stock.USE;
            custody_doc(id: i64) -> CustodyDoc = Stock.USE;
            custody_create(input: &CustodyInput, request_id: Option<&str>) -> CustodyDoc = Stock.CREATE;
            custody_update(id: i64, input: &CustodyInput) -> CustodyDoc = Stock.EDIT;
            custody_cancel(id: i64, input: &StockDocAction) -> CustodyDoc = Stock.DELETE;
            custody_balance(from: Date, to: Date) -> Vec<CustodyBalance> = Stock.USE;
            custody_entries(from: Date, to: Date) -> Vec<CustodyEntry> = Stock.USE;
        }
    };
}

custody_ops!(define_service);
