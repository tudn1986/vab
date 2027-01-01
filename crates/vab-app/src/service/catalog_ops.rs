#![allow(unused_imports)]
use crate::admin::{AuditPage, AuditQuery, AuditRow, ExchangeRateRow};
use crate::closing::{LockDateResult, LockDateView, LockResult};

use crate::AppError;
use crate::input::{
    NewAccountInput, NewObjectInput, ObjectRolesInput, ObjectSplitInput, ObjectSplitView,
    UpdateAccountInput, UpdateObjectInput,
};
use std::future::Future;
use std::str::FromStr;
use vab_domain::permission::{Action, Actor, Function};
use vab_domain::*;

#[macro_export]
macro_rules! catalog_ops_ops {
    ($m:ident) => {
        $m! {
            CatalogOpsPort, CatalogOpsService;
            list_accounts() -> Vec<Account> = Accounts.USE;
            add_account(input: &NewAccountInput) -> Account = Accounts.CREATE;
            update_account(id: AccountId, input: &UpdateAccountInput) -> Account = Accounts.EDIT;
            object_split(id: AccountId, object_kind: &str) -> ObjectSplitView = Accounts.USE;
            apply_object_split(id: AccountId, input: &ObjectSplitInput) -> Account = Accounts.EDIT;
            set_account_active(id: AccountId, active: bool) -> () = Accounts.EDIT;
            list_objects() -> Vec<AccountingObject> = Objects.USE;
            add_object(input: &NewObjectInput) -> AccountingObject = Objects.CREATE;
            update_object(id: ObjectId, input: &UpdateObjectInput) -> AccountingObject = Objects.EDIT;
            set_object_active(id: ObjectId, active: bool) -> () = Objects.EDIT;
            set_object_roles(id: ObjectId, input: &ObjectRolesInput) -> AccountingObject = Objects.EDIT;
            list_currencies() -> Vec<Currency> = Currencies.USE;
            set_exchange_rate(currency: &str, date: time::Date, rate: &str) -> () = Currencies.EDIT;
            set_exchange_rates(rates: &[(String, time::Date, String)]) -> usize = Currencies.EDIT;
            delete_exchange_rate(currency: &str, date: time::Date) -> () = Currencies.EDIT;
            list_rates(currency: Option<&str>) -> Vec<ExchangeRateRow> = Currencies.USE;
            list_periods() -> Vec<Period> = PeriodLock.USE | Reports.USE;
            lock_period(id: PeriodId) -> LockResult = PeriodLock.CREATE;
            lock_period_with_note(id: PeriodId, note: &str) -> LockResult = PeriodLock.CREATE;
            unlock_period(id: PeriodId, reason: &str) -> Period = PeriodUnlock.CREATE;
            lock_date() -> LockDateView = PeriodLock.USE | Reports.USE;
            lock_to_date(date: time::Date, note: &str) -> LockDateResult = PeriodLock.CREATE;
            unlock_to_date(date: time::Date, reason: &str) -> LockDateResult = PeriodUnlock.CREATE;
            list_audit(limit: i64) -> Vec<AuditRow> = AuditLog.USE;
            search_audit(q: &AuditQuery) -> AuditPage = AuditLog.USE;
            update_number_rule(code: &str, pattern: &str, reset: &str) -> () = NumberRules.EDIT;
        }
    };
}

catalog_ops_ops!(define_service);
