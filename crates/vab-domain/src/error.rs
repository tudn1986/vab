use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DomainError {
    #[error(
        "Số tiền không hợp lệ: {0}. Số tiền một dòng phải lớn hơn 0 và không vượt quá 999.999.999.999.999."
    )]
    InvalidAmount(i64),
    #[error("Dòng định khoản không hợp lệ: {0}")]
    InvalidLine(String),
    #[error(
        "Tài khoản {0} không được dùng để hạch toán (không tồn tại, ngừng theo dõi hoặc còn tài khoản con)."
    )]
    AccountNotPostable(String),
    #[error("Tài khoản {0} yêu cầu đối tượng đúng loại, đang theo dõi.")]
    ObjectRequired(String),
    #[error("TK {0} đang có số dư ngoại tệ theo từng đối tượng: chọn đối tượng cho dòng này.")]
    FxObjectRequired(String),
    #[error("Đối tượng {object} chưa có vai trò {role} mà tài khoản {account} yêu cầu.")]
    ObjectRoleMissing {
        account: String,
        object: String,
        role: &'static str,
    },
    #[error("Kỳ kế toán không cho phép ghi sổ: {0}")]
    PeriodClosed(String),
    #[error("Bút toán không cân: Nợ {debit} ≠ Có {credit}.")]
    Unbalanced { debit: i64, credit: i64 },
    #[error("Dòng định khoản không hợp với loại chứng từ: {0}")]
    VoucherTypeMismatch(String),
    #[error("Ngoại tệ không hợp lệ: {0}")]
    FxInvalid(String),
    #[error("Thiếu nguyên tệ: {0}")]
    FxOriginalRequired(String),
    #[error("Số hiệu tài khoản không hợp lệ: {0}")]
    InvalidAccountCode(String),
    #[error("Số chứng từ không hợp lệ: {0}")]
    InvalidVoucherNo(String),
    #[error("Quy tắc đánh số không hợp lệ: {0}")]
    InvalidNumberRule(String),
    #[error("Tỷ giá không hợp lệ: {0}")]
    InvalidRate(String),
    #[error("Dữ liệu không hợp lệ: {0}")]
    InvalidInput(String),
    #[error("Dữ liệu thuế không hợp lệ: {0}")]
    TaxInvalid(String),
    #[error("Kết chuyển không hợp lệ: {0}")]
    ClosingInvalid(String),
    #[error("Số tiền vượt giới hạn tính toán.")]
    Overflow,
}

impl DomainError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::InvalidAmount(_) | Self::InvalidLine(_) => "invalid_line",
            Self::AccountNotPostable(_) => "account_not_postable",
            Self::ObjectRequired(_) | Self::FxObjectRequired(_) => "object_required",
            Self::ObjectRoleMissing { .. } => "object_role_missing",
            Self::PeriodClosed(_) => "period_closed",
            Self::Unbalanced { .. } => "unbalanced",
            Self::VoucherTypeMismatch(_) => "voucher_type_mismatch",
            Self::FxInvalid(_) => "fx_invalid",
            Self::FxOriginalRequired(_) => "fx_original_required",
            Self::InvalidAccountCode(_) => "invalid_account_code",
            Self::InvalidVoucherNo(_) => "invalid_voucher_no",
            Self::InvalidNumberRule(_) => "invalid_number_rule",
            Self::InvalidRate(_) => "invalid_rate",
            Self::InvalidInput(_) => "invalid_input",
            Self::TaxInvalid(_) => "tax_invalid",
            Self::ClosingInvalid(_) => "closing_invalid",
            Self::Overflow => "overflow",
        }
    }
}
