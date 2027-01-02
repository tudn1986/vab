#![allow(unused_imports)]

use crate::AppError;
use crate::contracts::*;
use std::future::Future;
use time::Date;
use vab_domain::DimId;
use vab_domain::permission::{Action, Actor, Function};

#[macro_export]
macro_rules! contract_ops {
    ($m:ident) => {
        $m! {
            ContractPort, ContractService;
            sale_contracts(as_of: Date) -> ContractListView = Sale.USE;
            sale_contract(id: DimId, as_of: Date) -> Contract = Sale.USE;
            create_sale_contract(input: &ContractInput) -> Contract = Sale.CREATE;
            update_sale_contract(id: DimId, input: &ContractInput) -> Contract = Sale.EDIT;
            set_sale_contract_status(id: DimId, input: &ContractStatusInput) -> Contract = Sale.EDIT;
            delete_sale_contract(id: DimId) -> () = Sale.DELETE;
            purchase_contracts(as_of: Date) -> ContractListView = Purchase.USE;
            purchase_contract(id: DimId, as_of: Date) -> Contract = Purchase.USE;
            create_purchase_contract(input: &ContractInput) -> Contract = Purchase.CREATE;
            update_purchase_contract(id: DimId, input: &ContractInput) -> Contract = Purchase.EDIT;
            set_purchase_contract_status(id: DimId, input: &ContractStatusInput) -> Contract = Purchase.EDIT;
            delete_purchase_contract(id: DimId) -> () = Purchase.DELETE;
        }
    };
}

contract_ops!(define_service);
