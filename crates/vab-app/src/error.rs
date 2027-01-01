use serde::Serialize;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use thiserror::Error;
use vab_domain::DomainError;
use vab_domain::workflow::WorkflowError;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorKind {
    BadRequest,
    Unauthorized,
    Forbidden,
    NotFound,
    Conflict,
    Invariant,
    VersionRequired,
    Busy,
    Internal,
}

impl ErrorKind {
    pub fn http_status(self) -> u16 {
        match self {
            Self::BadRequest => 400,
            Self::Unauthorized => 401,
            Self::Forbidden => 403,
            Self::NotFound => 404,
            Self::Conflict => 409,
            Self::Invariant => 422,
            Self::VersionRequired => 428,
            Self::Internal => 500,
            Self::Busy => 503,
        }
    }
}

#[derive(Clone, Debug, Error, Serialize)]
#[error("{code}: {message_vi}")]
pub struct AppError {
    #[serde(skip)]
    pub kind: ErrorKind,
    pub code: &'static str,
    pub message_vi: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<serde_json::Value>,
    #[serde(skip)]
    pub cause: Option<Box<str>>,
}

impl AppError {
    pub fn new(kind: ErrorKind, code: &'static str, message_vi: impl Into<String>) -> Self {
        Self {
            kind,
            code,
            message_vi: message_vi.into(),
            details: None,
            cause: None,
        }
    }
    pub fn with_details(mut self, d: serde_json::Value) -> Self {
        self.details = Some(d);
        self
    }
    pub fn bad_request(code: &'static str, msg: impl Into<String>) -> Self {
        Self::new(ErrorKind::BadRequest, code, msg)
    }
    pub fn not_found(what: &str) -> Self {
        Self::new(
            ErrorKind::NotFound,
            "not_found",
            format!("Không tìm thấy {what}."),
        )
    }
    pub fn conflict(code: &'static str, msg: impl Into<String>) -> Self {
        Self::new(ErrorKind::Conflict, code, msg)
    }
    pub fn unauthorized() -> Self {
        Self::new(
            ErrorKind::Unauthorized,
            "unauthorized",
            "Bạn cần đăng nhập.",
        )
    }
    pub fn forbidden() -> Self {
        Self::new(
            ErrorKind::Forbidden,
            "forbidden",
            "Bạn không có quyền thực hiện thao tác này.",
        )
    }
    pub fn internal(e: impl std::fmt::Display) -> Self {
        let incident = incident_code();
        let mut err = Self::new(
            ErrorKind::Internal,
            "internal",
            format!(
                "Lỗi hệ thống (mã tra cứu {incident}). Vui lòng thử lại hoặc liên hệ quản trị."
            ),
        )
        .with_details(serde_json::json!({ "incident": incident }));
        err.cause = Some(e.to_string().into_boxed_str());
        err
    }
    pub fn busy() -> Self {
        Self::new(
            ErrorKind::Busy,
            "database_busy",
            "VAB đang bận ghi, thử lại sau vài giây.",
        )
    }
    pub fn incident(&self) -> Option<&str> {
        self.details.as_ref()?.get("incident")?.as_str()
    }
    pub fn http_status(&self) -> u16 {
        self.kind.http_status()
    }
}

fn incident_code() -> String {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    format!("{:06X}-{:03X}", ms & 0x00FF_FFFF, n & 0x0FFF)
}

impl From<DomainError> for AppError {
    fn from(e: DomainError) -> Self {
        let kind = match e {
            DomainError::InvalidInput(_)
            | DomainError::InvalidAccountCode(_)
            | DomainError::InvalidVoucherNo(_)
            | DomainError::InvalidNumberRule(_)
            | DomainError::InvalidRate(_) => ErrorKind::BadRequest,
            _ => ErrorKind::Invariant,
        };
        AppError::new(kind, e.code(), e.to_string())
    }
}

impl From<WorkflowError> for AppError {
    fn from(e: WorkflowError) -> Self {
        let kind = match e {
            WorkflowError::Forbidden
            | WorkflowError::NotOwnVoucher
            | WorkflowError::SeparationOfDuties => ErrorKind::Forbidden,
            WorkflowError::InvalidTransition { .. } => ErrorKind::Conflict,
        };
        AppError::new(kind, e.code(), e.to_string())
    }
}

pub const ERROR_CODES: &[(&str, u16)] = &[
    ("invalid_line", 422),
    ("pair_blocked", 409),
    ("account_override", 403),
    ("rule_exists", 409),
    ("account_ambiguous", 422),
    ("preview_unsupported", 400),
    ("account_not_postable", 422),
    ("object_required", 422),
    ("period_closed", 422),
    ("unbalanced", 422),
    ("voucher_type_mismatch", 422),
    ("fx_invalid", 422),
    ("fx_original_required", 422),
    ("fx_advance_changed", 409),
    ("fx_rate_reason_required", 422),
    ("tax_invalid", 422),
    ("closing_invalid", 422),
    ("overflow", 422),
    ("invalid_account_code", 400),
    ("invalid_voucher_no", 400),
    ("invalid_number_rule", 400),
    ("invalid_rate", 400),
    ("invalid_input", 400),
    ("bad_request", 400),
    ("unauthorized", 401),
    ("invalid_credentials", 401),
    ("account_locked", 401),
    ("forbidden", 403),
    ("not_own_voucher", 403),
    ("separation_of_duties", 403),
    ("not_found", 404),
    ("invalid_transition", 409),
    ("voucher_no_taken", 409),
    ("version_conflict", 409),
    ("already_reversed", 409),
    ("voucher_cancelled", 409),
    ("cancel_date_fixed", 409),
    ("reverse_replaced", 409),
    ("copy_not_available", 409),
    ("copy_run_voucher", 409),
    ("reversal_period_open", 409),
    ("already_posted", 409),
    ("data_exists", 409),
    ("period_not_locked", 409),
    ("year_not_ready", 409),
    ("nothing_to_do", 409),
    ("data_unreadable", 422),
    ("import_invalid", 400),
    ("reason_required", 400),
    ("weak_password", 422),
    ("schema_too_new", 409),
    ("user_exists", 409),
    ("account_exists", 409),
    ("object_exists", 409),
    ("code_exists", 409),
    ("insufficient_stock", 409),
    ("costing_changed", 409),
    ("costing_not_month_end", 400),
    ("issue_costed", 409),
    ("receipt_in_use", 409),
    ("would_go_negative", 409),
    ("not_latest_costing", 409),
    ("owned_by_stock", 409),
    ("owned_by_trade", 409),
    ("offset_exceeds_balance", 409),
    ("run_gap", 409),
    ("run_first", 409),
    ("not_latest_run", 409),
    ("disposal_uses_run", 409),
    ("disposal_date", 409),
    ("already_disposed", 409),
    ("not_disposed", 409),
    ("asset_in_use", 409),
    ("vat_offset_order", 409),
    ("not_latest_offset", 409),
    ("already_cancelled", 409),
    ("employee_in_use", 409),
    ("payroll_exists", 409),
    ("payroll_not_draft", 409),
    ("payroll_not_posted", 409),
    ("payroll_paid", 409),
    ("payroll_overpaid", 409),
    ("payroll_blocked", 409),
    ("payroll_param_missing", 409),
    ("invoice_received", 409),
    ("invoice_duplicate", 409),
    ("has_dependents", 409),
    ("transit_unsupported", 409),
    ("not_latest_arrival", 409),
    ("stock_empty", 409),
    ("stock_value_negative", 409),
    ("lot_issued", 409),
    ("linked_to_purchase", 409),
    ("account_missing", 422),
    ("account_move_stock_mismatch", 409),
    ("backup_dir_not_allowed", 403),
    ("branch_forbidden", 403),
    ("closing_overlaps", 409),
    ("closing_target_not_leaf", 422),
    ("data_file_in_use", 409),
    ("database_busy", 503),
    ("grant_exceeds_own", 403),
    ("idempotency_mismatch", 409),
    ("import_bad_number", 400),
    ("import_too_large", 400),
    ("insufficient_stock_at_date", 409),
    ("json_too_deep", 400),
    ("merge_still_referenced", 409),
    ("not_latest_prodcost", 409),
    ("object_role_missing", 409),
    ("opening_clear_unconfirmed", 409),
    ("opening_unbalanced", 409),
    ("opening_wip_in_use", 409),
    ("overhead_overlaps", 409),
    ("own_role_change", 403),
    ("owned_by_module", 409),
    ("owned_by_prodcost", 409),
    ("payroll_restricted", 403),
    ("pre_close_warnings", 409),
    ("request_already_done", 409),
    ("server_only", 403),
    ("specific_lot_required", 409),
    ("transfer_source_uncosted", 409),
    ("version_required", 428),
    ("internal", 500),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mapping_follows_req_2_8() {
        let e: AppError = DomainError::Unbalanced {
            debit: 1,
            credit: 2,
        }
        .into();
        assert_eq!((e.http_status(), e.code), (422, "unbalanced"));
        let e: AppError = WorkflowError::Forbidden.into();
        assert_eq!(e.http_status(), 403);
        assert_eq!(
            AppError::conflict("voucher_no_taken", "x").http_status(),
            409
        );
        assert_eq!(AppError::not_found("chứng từ").http_status(), 404);
    }

    #[test]
    fn every_domain_code_is_listed() {
        let samples: Vec<DomainError> = vec![
            DomainError::InvalidAmount(0),
            DomainError::InvalidLine(String::new()),
            DomainError::AccountNotPostable(String::new()),
            DomainError::ObjectRequired(String::new()),
            DomainError::PeriodClosed(String::new()),
            DomainError::Unbalanced {
                debit: 0,
                credit: 1,
            },
            DomainError::VoucherTypeMismatch(String::new()),
            DomainError::FxInvalid(String::new()),
            DomainError::FxOriginalRequired(String::new()),
            DomainError::InvalidAccountCode(String::new()),
            DomainError::InvalidVoucherNo(String::new()),
            DomainError::InvalidNumberRule(String::new()),
            DomainError::InvalidRate(String::new()),
            DomainError::InvalidInput(String::new()),
            DomainError::TaxInvalid(String::new()),
            DomainError::ClosingInvalid(String::new()),
            DomainError::Overflow,
        ];
        for s in samples {
            let a: AppError = s.into();
            let listed = ERROR_CODES.iter().find(|(c, _)| *c == a.code);
            assert!(listed.is_some(), "code {} missing from ERROR_CODES", a.code);
            assert_eq!(listed.unwrap().1, a.http_status(), "status of {}", a.code);
        }
    }
}
