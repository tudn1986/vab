#![allow(unused_imports)]

use crate::AppError;
use crate::stagecost::{StageRouteInput, StageRouteView, StageRunInput, StageRunView};
use crate::stock::StockCancelInput;
use std::future::Future;
use vab_domain::permission::{Action, Actor, Function};

#[macro_export]
macro_rules! stagecost_ops {
    ($m:ident) => {
        $m! {
            StagecostPort, StagecostService;
            list_stage_routes() -> Vec<StageRouteView> = PeriodClosing.USE;
            create_stage_route(input: &StageRouteInput) -> StageRouteView = PeriodClosing.CREATE;
            update_stage_route(id: i64, input: &StageRouteInput) -> StageRouteView = PeriodClosing.EDIT;
            delete_stage_route(id: i64) -> () = PeriodClosing.EDIT;
            stage_runs(route: i64) -> Vec<StageRunView> = PeriodClosing.USE;
            stage_preview(input: &StageRunInput) -> StageRunView = PeriodClosing.USE;
            @guarded stage_post(input: &StageRunInput) -> StageRunView = PeriodClosing.CREATE , stage_post_extra;
            @guarded stage_cancel(id: i64, input: &StockCancelInput) -> StageRunView = PeriodClosing.EDIT , stage_cancel_extra;
        }
    };
}

stagecost_ops!(define_service);
