#![allow(unused_imports)]

use crate::AppError;
use crate::appsettings::{AppSettingInput, AppSettingView, VatPeriodInput, VatPeriodView};
use std::future::Future;
use vab_domain::permission::{Action, Actor, Function};

#[macro_export]
macro_rules! appsettings_ops {
    ($m:ident) => {
        $m! {
            AppsettingsPort, AppsettingsService;
            get_app_setting(key: &str) -> AppSettingView = Settings.USE | Trade.USE | Reports.USE;
            default_accounts() -> AppSettingView = Trade.USE | Settings.USE;
            set_app_setting(key: &str, input: &AppSettingInput) -> AppSettingView = Settings.EDIT;
            vat_period() -> VatPeriodView = Settings.USE | Reports.USE;
            change_vat_period(input: &VatPeriodInput) -> VatPeriodView = Settings.EDIT;
        }
    };
}

appsettings_ops!(define_service);
