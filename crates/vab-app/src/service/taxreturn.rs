#![allow(unused_imports)]

use crate::AppError;
use crate::taxreturn::*;
use std::collections::BTreeMap;
use std::future::Future;
use time::Date;
use vab_domain::permission::{Action, Actor, Function};

#[macro_export]
macro_rules! taxreturn_ops {
    ($m:ident) => {
        $m! {
            TaxreturnPort, TaxreturnService;
            list_tax_returns(kind: Option<&str>, from: Option<Date>, to: Option<Date>, year: Option<i32>) -> Vec<TaxReturnMeta> = TaxReturns.USE | PeriodClosing.USE;
            get_tax_return(id: i64) -> (TaxReturnMeta, String) = TaxReturns.USE | PeriodClosing.USE;
            save_tax_return(rec: &TaxReturnRecord) -> TaxReturnMeta = TaxReturns.CREATE | PeriodClosing.CREATE;
            file_tax_return(id: i64, input: &TaxReturnFile, snap: &TaxReturnSnapshot) -> TaxReturnMeta = TaxReturns.EDIT | PeriodClosing.EDIT;
            delete_tax_return(id: i64) -> () = TaxReturns.EDIT | PeriodClosing.EDIT;
            tax_edits(kind: &str, from: Date, to: Date) -> TaxEdits = TaxReturns.USE | TaxReturns.EDIT | TaxReturns.CREATE | PeriodClosing.USE | PeriodClosing.EDIT | PeriodClosing.CREATE | TaxReports.USE | TaxReports.PRINT | Reports.USE | Reports.PRINT | PitReports.USE | PitReports.PRINT | Payroll.USE;
            @guarded list_tax_overrides(kind: &str, from: Date, to: Date) -> TaxEdits = TaxReturns.USE | PeriodClosing.USE, list_tax_overrides_rights;
            @guarded save_tax_overrides(kind: &str, from: Date, to: Date, changes: &[TaxOverrideChange]) -> () = TaxReturns.EDIT | PeriodClosing.EDIT, save_tax_overrides_rights;
        }
    };
}

taxreturn_ops!(define_service);
