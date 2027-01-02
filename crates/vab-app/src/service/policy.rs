#![allow(unused_imports)]

use crate::policy::{PolicyInput, PolicyView};
use crate::{AppError, ErrorKind};
use std::future::Future;
use vab_domain::permission::{Action, Actor, Function};

#[macro_export]
macro_rules! policy_ops {
    ($m:ident) => {
        $m! {
            PolicyPort, PolicyService;
            list_policies() -> Vec<PolicyView> = Settings.USE;
            set_policy(key: &str, input: &PolicyInput) -> PolicyView = Settings.EDIT;
        }
    };
}

policy_ops!(define_service);
