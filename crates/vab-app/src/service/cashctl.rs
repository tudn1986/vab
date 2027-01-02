#![allow(unused_imports)]

use crate::cash_control::CashControl;
use crate::{AppError, ErrorKind};
use std::future::Future;
use vab_domain::ledger::{EntryDraft, EntryKind};
use vab_domain::permission::{Action, Actor, Function};

#[macro_export]
macro_rules! cashctl_ops {
    ($m:ident) => {
        $m! {
            CashctlPort, CashctlService;
            cash_control() -> CashControl = Settings.USE;
            set_cash_control(input: &CashControl) -> CashControl = Settings.EDIT;
        }
    };
}

cashctl_ops!(define_service);
