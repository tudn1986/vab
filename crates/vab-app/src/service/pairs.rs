#![allow(unused_imports)]

use crate::AppError;
use crate::pairs::{PairCheckInput, PairFinding, PairRule, PairRuleInput};
use std::future::Future;
use time::Date;
use vab_domain::permission::{Action, Actor, Function};

#[macro_export]
macro_rules! pairs_ops {
    ($m:ident) => {
        $m! {
            PairsPort, PairsService;
            pair_rules() -> Vec<PairRule> = Accounts.USE | AccountOverride.USE;
            pair_rule_add(input: &PairRuleInput) -> PairRule = AccountOverride.APPROVE;
            pair_rule_update(id: i64, input: &PairRuleInput) -> PairRule = AccountOverride.APPROVE;
            pair_rule_delete(id: i64) -> () = AccountOverride.APPROVE;
            pair_check(input: &PairCheckInput) -> Vec<PairFinding> = Accounts.USE | AccountOverride.USE;
            pair_scan(from: Date, to: Date) -> Vec<PairFinding> = Reports.USE;
        }
    };
}

pairs_ops!(define_service);
