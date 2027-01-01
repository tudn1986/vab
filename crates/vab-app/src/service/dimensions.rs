#![allow(unused_imports)]

use crate::AppError;
use crate::dimensions::{DimensionValue, NewDimensionInput, UpdateDimensionInput};
use std::future::Future;
use vab_domain::permission::{Action, Actor, Function};
use vab_domain::{DimId, DimKind};

#[macro_export]
macro_rules! dimensions_ops {
    ($m:ident) => {
        $m! {
            DimensionsPort, DimensionsService;
            list_dimensions(kind: Option<DimKind>) -> Vec<DimensionValue> = Objects.USE;
            add_dimension(input: &NewDimensionInput) -> DimensionValue = Objects.CREATE;
            update_dimension(id: DimId, input: &UpdateDimensionInput) -> DimensionValue = Objects.EDIT;
            set_dimension_active(id: DimId, active: bool) -> () = Objects.EDIT;
        }
    };
}

dimensions_ops!(define_service);
