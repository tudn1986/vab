#![allow(unused_imports)]

use crate::AppError;
use crate::signers::{PrintHeader, ReportSigners};
use std::future::Future;
use vab_domain::permission::{Action, Actor, Function};

#[macro_export]
macro_rules! signers_ops {
    ($m:ident) => {
        $m! {
            SignersPort, SignersService;
            report_signers() -> ReportSigners = Settings.USE;
            set_report_signers(input: &ReportSigners) -> ReportSigners = Settings.EDIT;
            print_header() -> PrintHeader = Reports.USE;
        }
    };
}

signers_ops!(define_service);
