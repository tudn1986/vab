use serde::Serialize;
use std::future::Future;
use time::Date;
use vab_domain::permission::Actor;
use vab_domain::tax::TaxWarning;
use vab_domain::voucher::VoucherStatus;
use vab_domain::workflow::WorkflowAction;
use vab_domain::{Voucher, VoucherId};

use crate::AppError;
use crate::input::VoucherInput;

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct VoucherView {
    pub voucher: Voucher,
    pub allowed_actions: Vec<&'static str>,
    pub reversed_by: Option<String>,
    pub rate_reason: String,
    pub warnings: Vec<TaxWarning>,
    pub unposted: bool,
    pub owner: Option<crate::cancel::VoucherOwner>,
    pub cancel: Option<crate::cancel::CancelInfo>,
    pub reversal_of: Option<crate::cancel::VoucherLink>,
    pub reversed_in: Option<crate::cancel::VoucherLink>,
    pub pending_account: Option<String>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct VoucherRow {
    pub id: String,
    pub voucher_type: String,
    pub voucher_no: String,
    pub voucher_date: String,
    pub posting_date: String,
    pub memo: String,
    pub status: VoucherStatus,
    pub total: i64,
    pub unposted: bool,
}

#[derive(Clone, Debug, Default)]
pub struct VoucherFilter {
    pub status: Option<String>,
    pub voucher_type: Option<String>,
    pub from: Option<Date>,
    pub to: Option<Date>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
    pub types: Option<Vec<String>>,
    pub q: Option<String>,
    pub purpose: Option<String>,
}

pub const PURPOSES: &[&str] = &["transfer", "customer_receipt", "supplier_payment"];

pub trait VoucherStore: Send + Sync {
    fn next_voucher_no(
        &self,
        actor: &Actor,
        voucher_type: &str,
        date: Date,
    ) -> impl Future<Output = Result<String, AppError>> + Send;

    fn get_voucher(
        &self,
        actor: &Actor,
        id: VoucherId,
    ) -> impl Future<Output = Result<VoucherView, AppError>> + Send;

    fn list_vouchers(
        &self,
        actor: &Actor,
        filter: &VoucherFilter,
    ) -> impl Future<Output = Result<Vec<VoucherRow>, AppError>> + Send;

    fn save_voucher(
        &self,
        actor: &Actor,
        id: Option<VoucherId>,
        input: &VoucherInput,
        request_id: Option<&str>,
    ) -> impl Future<Output = Result<VoucherView, AppError>> + Send;

    fn save_and_post(
        &self,
        actor: &Actor,
        input: &VoucherInput,
        request_id: Option<&str>,
    ) -> impl Future<Output = Result<VoucherView, AppError>> + Send;

    fn delete_voucher(
        &self,
        actor: &Actor,
        id: VoucherId,
    ) -> impl Future<Output = Result<(), AppError>> + Send;

    fn voucher_action(
        &self,
        actor: &Actor,
        id: VoucherId,
        action: WorkflowAction,
        reason: &str,
        date: Option<Date>,
    ) -> impl Future<Output = Result<VoucherView, AppError>> + Send;
}
