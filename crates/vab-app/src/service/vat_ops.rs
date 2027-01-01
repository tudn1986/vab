#![allow(unused_imports)]

use crate::AppError;
use crate::input::VoucherLineInput;
use crate::stock::StockCancelInput;
use crate::vat::*;
use std::future::Future;
use time::Date;
use vab_domain::permission::{Action, Actor, Function};
use vab_domain::workflow::WorkflowAction;
use vab_domain::{VoucherId, VoucherStatus};

#[macro_export]
macro_rules! vat_ops_ops {
    ($m:ident) => {
        $m! {
            VatOpsPort, VatOpsService;
            vat_offset_post(input: &VatOffsetInput) -> VatOffsetView = PeriodClosing.CREATE;
            vat_offsets() -> Vec<VatOffsetView> = PeriodClosing.USE;
            vat_offset_cancel(id: i64, input: &StockCancelInput) -> () = PeriodClosing.EDIT;
        }
    };
}

vat_ops_ops!(define_service);
