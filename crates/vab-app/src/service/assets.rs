#![allow(unused_imports)]

use crate::AppError;
use crate::assets::*;
use crate::input::VoucherLineInput;
use crate::stock::StockCancelInput;
use crate::trade::{TradeInput, TradeLine};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::future::Future;
use time::Date;
use vab_domain::amortization::{
    self, Month, Seg, StartRule, amount_at, seg_amount, seg_due_before, seg_horizon,
};
use vab_domain::permission::{Action, Actor, Function};
use vab_domain::workflow::WorkflowAction;
use vab_domain::{VoucherId, VoucherStatus};

#[macro_export]
macro_rules! assets_ops {
    ($m:ident) => {
        $m! {
            AssetsPort, AssetsService;
            add_asset(input: &NewAssetInput) -> AssetView = Assets.CREATE;
            assets_import(rows: &[NewAssetInput]) -> usize = Assets.CREATE;
            list_assets(kind: Option<&str>, active_only: bool) -> Vec<AssetView> = Assets.USE;
            get_asset(id: i64) -> AssetDetail = Assets.USE;
            update_asset(id: i64, input: &NewAssetInput) -> AssetView = Assets.EDIT;
            update_asset_checked(id: i64, input: &NewAssetInput, expected_version: Option<i64>) -> AssetView = Assets.EDIT;
            delete_asset(id: i64) -> () = Assets.DELETE;
            assets_run_preview(month: &str) -> AssetRunView = Depreciation.USE | Assets.USE;
            assets_run_post(month: &str) -> AssetRunView = Depreciation.POST | Assets.POST;
            assets_catch_up_preview(month: &str) -> AssetRunView = Depreciation.USE | Assets.USE;
            assets_catch_up_post(month: &str) -> AssetRunView = Depreciation.POST | Assets.POST;
            assets_runs() -> Vec<AssetRunRecord> = Depreciation.USE | Assets.USE;
            assets_run_cancel(month: &str, input: &StockCancelInput) -> () = Depreciation.UNPOST | Assets.UNPOST;
            upgrade_asset(id: i64, input: &AssetUpgradeInput) -> AssetView = Assets.POST;
            cancel_asset_upgrade(id: i64, input: &StockCancelInput) -> AssetView = Assets.UNPOST;
            list_asset_output(id: i64) -> Vec<AssetOutput> = Assets.USE;
            set_asset_output(id: i64, input: &AssetOutputInput) -> Vec<AssetOutput> = Assets.EDIT;
            revalue_asset(id: i64, input: &AssetRevalueInput) -> AssetView = Assets.POST;
            cancel_asset_revalue(id: i64, input: &StockCancelInput) -> AssetView = Assets.UNPOST;
            increase_asset(id: i64, input: &AssetIncreaseInput) -> AssetDetail = Assets.POST;
            cancel_asset_increase(id: i64, input: &StockCancelInput) -> AssetDetail = Assets.UNPOST;
            list_asset_counts() -> Vec<AssetCountSummary> = Assets.USE;
            get_asset_count(id: i64) -> AssetCountView = Assets.USE;
            start_asset_count(input: &AssetCountInput) -> AssetCountView = Assets.CREATE;
            set_asset_count_line(id: i64, input: &AssetCountLineInput) -> AssetCountView = Assets.EDIT;
            add_asset_count_extra(id: i64, input: &AssetCountExtraInput) -> AssetCountView = Assets.EDIT;
            remove_asset_count_extra(id: i64, extra_id: i64) -> AssetCountView = Assets.EDIT;
            close_asset_count(id: i64) -> AssetCountView = Assets.POST;
            reopen_asset_count(id: i64) -> AssetCountView = Assets.UNPOST;
            delete_asset_count(id: i64) -> () = Assets.DELETE;
            assets_reconciliation(as_of: Date) -> Vec<AssetReconciliationRow> = Assets.USE;
            @guarded dispose_asset(id: i64, input: &AssetDisposeInput) -> AssetView = Assets.POST , dispose_asset_extra;
            @guarded undispose_asset(id: i64, input: &StockCancelInput) -> AssetView = Assets.UNPOST , undispose_asset_extra;
        }
    };
}

assets_ops!(define_service);

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use vab_domain::UserId;

    assets_ops!(impl_fake);

    fn actor(grants: &[(Function, Action)]) -> Actor {
        let map: HashMap<Function, Action> = grants.iter().copied().collect();
        Actor::new(UserId::new(), "tester", false, false, map)
    }

    fn code<T>(r: Result<T, AppError>) -> String {
        match r {
            Ok(_) => "ok".into(),
            Err(e) => e.code.to_string(),
        }
    }

    #[test]
    fn guarded_operations_are_in_the_table_and_name_their_port_query() {
        assert_eq!(
            AssetsService::<Fake>::GUARDED,
            [
                ("dispose_asset", "dispose_asset_extra"),
                ("undispose_asset", "undispose_asset_extra")
            ]
        );
        assert!(
            AssetsService::<Fake>::OPS
                .contains(&("dispose_asset", &[(Function::Assets, Action::POST)][..]))
        );
    }

    #[tokio::test]
    async fn the_extra_permission_is_required_before_the_adapter_runs() {
        let store = Fake::default();
        let svc = AssetsService::new(&store);
        let input = &StockCancelInput {
            reason: "sai".into(),
            date: None,
        };
        *store.extra.lock().unwrap() = vec![(Function::Trade, Action::UNPOST)];
        let only_assets = actor(&[(Function::Assets, Action::UNPOST)]);
        assert_eq!(
            code(svc.undispose_asset(&only_assets, 1, input).await),
            "forbidden"
        );
        assert!(store.calls.lock().unwrap().is_empty());
        let both = actor(&[
            (Function::Assets, Action::UNPOST),
            (Function::Trade, Action::UNPOST),
        ]);
        assert_eq!(code(svc.undispose_asset(&both, 1, input).await), "internal");
        store.extra.lock().unwrap().clear();
        assert_eq!(
            code(svc.undispose_asset(&only_assets, 1, input).await),
            "internal"
        );
        let trade_only = actor(&[(Function::Trade, Action::UNPOST)]);
        assert_eq!(
            code(svc.undispose_asset(&trade_only, 1, input).await),
            "forbidden"
        );
        assert_eq!(
            *store.calls.lock().unwrap(),
            ["undispose_asset", "undispose_asset"]
        );
    }
}
