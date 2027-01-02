use crate::AppError;
use crate::appsettings::VatPeriodChange;
use crate::notetext::{NoteFacts, NoteTextRow};
use std::collections::BTreeMap;
use std::future::Future;
use time::Date;
use vab_domain::period::{FiscalYear, Period};
use vab_domain::permission::Actor;
use vab_domain::{AccountId, DimId, DimKind, ObjectId, PeriodId};

#[derive(Clone, Debug)]
pub struct AccountNode {
    pub id: AccountId,
    pub code: String,
    pub name: String,
    pub level: u8,
    pub parent: Option<AccountId>,
    pub both_object: bool,
}

#[derive(Clone, Debug)]
pub struct AccountMovement {
    pub account: AccountId,
    pub open_net: i64,
    pub debit: i64,
    pub credit: i64,
}

#[derive(Clone, Debug)]
pub struct JournalLine {
    pub entry_no: i64,
    pub posting_date: String,
    pub voucher_no: Option<String>,
    pub voucher_id: Option<String>,
    pub voucher_type: Option<String>,
    pub voucher_date: Option<String>,
    pub memo: String,
    pub account_code: String,
    pub debit_side: bool,
    pub amount: i64,
    pub kind: String,
}

#[derive(Clone, Debug)]
pub struct LedgerLine {
    pub entry_no: i64,
    pub posting_date: String,
    pub voucher_no: Option<String>,
    pub voucher_id: Option<String>,
    pub voucher_type: Option<String>,
    pub memo: String,
    pub account_code: String,
    pub contra_code: Option<String>,
    pub debit_side: bool,
    pub amount: i64,
}

#[derive(Clone, Debug)]
pub struct ObjectLine {
    pub object_code: String,
    pub object_name: String,
    pub entry_no: i64,
    pub posting_date: String,
    pub voucher_date: Option<String>,
    pub voucher_no: Option<String>,
    pub voucher_id: Option<String>,
    pub voucher_type: Option<String>,
    pub entry_kind: String,
    pub memo: String,
    pub account_code: String,
    pub contra_code: Option<String>,
    pub debit_side: bool,
    pub amount: i64,
    pub fc_currency: Option<String>,
    pub fc_amount: i64,
    pub fc_rate: Option<String>,
}

#[derive(Clone, Debug)]
pub struct CodeBalance {
    pub code: String,
    pub object: Option<ObjectId>,
    pub net: i64,
}

#[derive(Clone, Debug)]
pub struct CodeTurnover {
    pub code: String,
    pub contra: Option<String>,
    pub debit: i64,
    pub credit: i64,
}

#[derive(Clone, Debug)]
pub struct DimensionTurnover {
    pub dim: Option<DimId>,
    pub dim_code: String,
    pub dim_name: String,
    pub account_code: String,
    pub debit: i64,
    pub credit: i64,
}

#[derive(Clone, Debug)]
pub struct DimensionCross {
    pub row_code: String,
    pub row_name: String,
    pub col_code: String,
    pub col_name: String,
    pub debit: i64,
    pub credit: i64,
}

#[derive(Clone, Debug)]
pub struct NoteMovement {
    pub code: String,
    pub open_net: i64,
    pub debit: i64,
    pub credit: i64,
    pub debit_without_closing: i64,
    pub credit_without_closing: i64,
}

#[derive(Clone, Debug)]
pub struct ObjectBalance {
    pub account: String,
    pub object_code: String,
    pub object_name: String,
    pub open: i64,
    pub close: i64,
}

#[derive(Clone, Debug)]
pub struct ReportSettings {
    pub fy_start_month: u8,
    pub books_start_date: Date,
    pub vat_method: String,
    pub foreign_enabled: bool,
    pub non_cash_threshold: i64,
}

pub trait LedgerRead: Sync {
    fn accounts(&self) -> impl Future<Output = Result<Vec<AccountNode>, AppError>> + Send;
    fn account_movements(
        &self,
        from: Date,
        to: Date,
        include_voided: bool,
    ) -> impl Future<Output = Result<Vec<AccountMovement>, AppError>> + Send;
    fn object_movements(
        &self,
        from: Date,
        to: Date,
        include_voided: bool,
    ) -> impl Future<Output = Result<Vec<AccountMovement>, AppError>> + Send;
    fn journal_lines(
        &self,
        from: Date,
        to: Date,
        include_voided: bool,
    ) -> impl Future<Output = Result<Vec<JournalLine>, AppError>> + Send;
    fn opening_net(
        &self,
        prefix: &str,
        from: Date,
        to: Date,
        include_voided: bool,
    ) -> impl Future<Output = Result<i64, AppError>> + Send;
    fn ledger_lines(
        &self,
        prefix: &str,
        from: Date,
        to: Date,
        include_voided: bool,
    ) -> impl Future<Output = Result<Vec<LedgerLine>, AppError>> + Send;
    fn object_lines(
        &self,
        prefix: &str,
        object_code: Option<&str>,
        to: Date,
        include_voided: bool,
    ) -> impl Future<Output = Result<Vec<ObjectLine>, AppError>> + Send;
    fn long_term_objects(&self) -> impl Future<Output = Result<Vec<ObjectId>, AppError>> + Send {
        async { Ok(Vec::new()) }
    }
    fn account_term_classes(
        &self,
    ) -> impl Future<Output = Result<Vec<(String, String)>, AppError>> + Send {
        async { Ok(Vec::new()) }
    }
    fn loan_plans(
        &self,
        _asof: Date,
    ) -> impl Future<Output = Result<Vec<crate::loans::LoanPair>, AppError>> + Send {
        async { Ok(Vec::new()) }
    }
    fn fx_turnover(
        &self,
        from: Date,
        to: Date,
    ) -> impl Future<Output = Result<Vec<CodeTurnover>, AppError>> + Send {
        let _ = (from, to);
        async { Ok(Vec::new()) }
    }
    fn cash_item_turnover(
        &self,
        from: Date,
        to: Date,
    ) -> impl Future<Output = Result<Vec<crate::cash_item::CashItemTurnover>, AppError>> + Send
    {
        let _ = (from, to);
        async { Ok(Vec::new()) }
    }
    fn disposal_turnover(
        &self,
        from: Date,
        to: Date,
    ) -> impl Future<Output = Result<Vec<CodeTurnover>, AppError>> + Send {
        let _ = (from, to);
        async { Ok(Vec::new()) }
    }
    fn retro_effects(
        &self,
    ) -> impl Future<Output = Result<Vec<crate::comparative::RetroEffect>, AppError>> + Send {
        async { Ok(Vec::new()) }
    }
    fn comparative_figures(
        &self,
        statement: &str,
        from: Date,
        to: Date,
    ) -> impl Future<Output = Result<Vec<crate::comparative::ComparativeFigure>, AppError>> + Send
    {
        let _ = (statement, from, to);
        async { Ok(Vec::new()) }
    }
    fn code_balances(
        &self,
        asof: Date,
    ) -> impl Future<Output = Result<Vec<CodeBalance>, AppError>> + Send;
    fn opening_code_balances(
        &self,
        from: Date,
        to: Date,
    ) -> impl Future<Output = Result<Vec<CodeBalance>, AppError>> + Send;
    fn code_turnover(
        &self,
        from: Date,
        to: Date,
    ) -> impl Future<Output = Result<Vec<CodeTurnover>, AppError>> + Send;
    fn dimension_turnover(
        &self,
        kind: DimKind,
        prefix: &str,
        from: Date,
        to: Date,
    ) -> impl Future<Output = Result<Vec<DimensionTurnover>, AppError>> + Send;
    fn dimension_cross(
        &self,
        row: DimKind,
        col: DimKind,
        prefix: &str,
        from: Date,
        to: Date,
    ) -> impl Future<Output = Result<Vec<DimensionCross>, AppError>> + Send;
    fn account_names(&self)
    -> impl Future<Output = Result<Vec<(String, String)>, AppError>> + Send;
    fn note_movements(
        &self,
        from: Date,
        to: Date,
    ) -> impl Future<Output = Result<Vec<NoteMovement>, AppError>> + Send;
    fn partner_balances(
        &self,
        from: Date,
        to: Date,
    ) -> impl Future<Output = Result<Vec<ObjectBalance>, AppError>> + Send;
    fn report_settings(&self) -> impl Future<Output = Result<ReportSettings, AppError>> + Send;
}

pub trait NoteSource: Sync {
    fn note_facts(&self, actor: &Actor)
    -> impl Future<Output = Result<NoteFacts, AppError>> + Send;
    fn list_note_texts(
        &self,
        actor: &Actor,
        year: i32,
    ) -> impl Future<Output = Result<Vec<NoteTextRow>, AppError>> + Send;
    fn list_interim_note_texts(
        &self,
        actor: &Actor,
        to: &str,
    ) -> impl Future<Output = Result<Vec<NoteTextRow>, AppError>> + Send;
}

#[derive(Clone, Debug)]
pub struct UncostedMove {
    pub voucher_no: String,
    pub date: String,
    pub item: String,
    pub kind: String,
}

#[derive(Clone, Debug)]
pub struct StockGap {
    pub account: String,
    pub stock: i64,
    pub ledger: i64,
}

#[derive(Clone, Debug, Default)]
pub struct CloseFacts {
    pub uses_stock: bool,
    pub uncosted: Vec<UncostedMove>,
    pub stock_gaps: Vec<StockGap>,
    pub fx_rate_days: Vec<(String, Option<String>)>,
    pub open_before: Vec<String>,
    pub locked_after: Vec<String>,
    pub on_suspense: Vec<(String, String, String)>,
    pub opening_gap: i64,
    pub undepreciated: Vec<(String, i64)>,
    pub unpaid_staff: i64,
    pub payroll_draft: bool,
}

pub trait ClosingRead: Sync {
    fn verify_books(
        &self,
    ) -> impl Future<Output = Result<crate::admin::VerifyReport, AppError>> + Send;
    fn fx_pending(
        &self,
        date: Date,
    ) -> impl Future<Output = Result<(usize, i64, i64), AppError>> + Send;
    fn fx_skipped_notes(
        &self,
        date: Date,
    ) -> impl Future<Output = Result<Vec<String>, AppError>> + Send {
        let _ = date;
        async { Ok(Vec::new()) }
    }
    fn closing_pending(
        &self,
        from: Date,
        to: Date,
    ) -> impl Future<Output = Result<usize, AppError>> + Send;
    fn close_facts(
        &self,
        from: Date,
        to: Date,
    ) -> impl Future<Output = Result<CloseFacts, AppError>> + Send;
    fn period_and_year(
        &self,
        period: PeriodId,
    ) -> impl Future<Output = Result<(Period, FiscalYear), AppError>> + Send;
}

#[derive(Clone, Debug)]
pub struct InvoiceRecord {
    pub posting_date: String,
    pub voucher_no: String,
    pub voucher_id: Option<String>,
    pub invoice_date: String,
    pub form_no: String,
    pub series: String,
    pub number: String,
    pub party_tax_code: String,
    pub party_name: String,
    pub vat_code: String,
    pub base: i64,
    pub vat: i64,
}

#[derive(Clone, Debug)]
pub struct VatLine {
    pub kind: String,
    pub key: String,
    pub base: i64,
    pub vat: i64,
}

#[derive(Clone, Debug)]
pub struct VatPayment {
    pub date: String,
    pub voucher_no: String,
    pub voucher_id: Option<String>,
    pub voucher_type: Option<String>,
    pub memo: String,
    pub amount: i64,
}

#[derive(Clone, Copy, Debug)]
pub enum NetCutoff {
    Before(Date),
    UpTo(Date),
    OpeningOrBefore(Date),
    OpeningOnly,
}

#[derive(Clone, Debug)]
pub struct PendingVoucher {
    pub voucher_type: String,
    pub voucher_no: String,
    pub status: String,
    pub posting_date: String,
}

#[derive(Clone, Debug)]
pub struct CashDay {
    pub code: String,
    pub date: String,
    pub net: i64,
}

#[derive(Clone, Debug)]
pub struct PayableLine {
    pub object: String,
    pub voucher_no: String,
    pub credit: bool,
    pub amount: i64,
    pub cash: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct ClosingProfit {
    pub entries: i64,
    pub net: i64,
}

#[derive(Clone, Debug)]
pub struct SavedVatReturn {
    pub id: i64,
    pub from: Date,
    pub to: Date,
    pub filed: bool,
    pub manual: BTreeMap<String, i64>,
    pub edits: Vec<crate::taxreturn::TaxOverride>,
    pub carried_out: Option<i64>,
}

#[derive(Clone, Debug, Default)]
pub struct VatFilings {
    pub returns: Vec<SavedVatReturn>,
    pub unsaved: Vec<(Date, Date)>,
    pub initial_period: String,
    pub period_changes: Vec<VatPeriodChange>,
}

pub trait TaxRead: Sync {
    fn invoice_rows(
        &self,
        direction: &str,
        from: Date,
        to: Date,
    ) -> impl Future<Output = Result<Vec<InvoiceRecord>, AppError>> + Send;
    fn vat_ledger_net(
        &self,
        prefix: &str,
        from: Date,
        to: Date,
    ) -> impl Future<Output = Result<i64, AppError>> + Send;
    fn s61_opening(
        &self,
        from: Date,
        to: Date,
    ) -> impl Future<Output = Result<i64, AppError>> + Send;
    fn s61_payments(
        &self,
        from: Date,
        to: Date,
    ) -> impl Future<Output = Result<Vec<VatPayment>, AppError>> + Send;
    fn vat_by_rate(
        &self,
        from: Date,
        to: Date,
    ) -> impl Future<Output = Result<Vec<VatLine>, AppError>> + Send;
    fn vat_adjust_by_rate(
        &self,
        from: Date,
        to: Date,
    ) -> impl Future<Output = Result<Vec<VatLine>, AppError>> + Send;
    fn vat_by_month(
        &self,
        from: Date,
        to: Date,
    ) -> impl Future<Output = Result<Vec<VatLine>, AppError>> + Send;
    fn vat_adjust_by_month(
        &self,
        from: Date,
        to: Date,
    ) -> impl Future<Output = Result<Vec<VatLine>, AppError>> + Send;
    fn prefix_net(
        &self,
        prefix: &str,
        cutoff: NetCutoff,
    ) -> impl Future<Output = Result<i64, AppError>> + Send;
    fn vat_filings(
        &self,
        before: Date,
    ) -> impl Future<Output = Result<VatFilings, AppError>> + Send;
    fn vat_offset_by_end(
        &self,
        from: Date,
        to: Date,
    ) -> impl Future<Output = Result<i64, AppError>> + Send;
    fn vat_offset_by_posting(
        &self,
        from: Date,
        to: Date,
    ) -> impl Future<Output = Result<i64, AppError>> + Send;
    fn pending_vouchers(
        &self,
        from: Date,
        to: Date,
    ) -> impl Future<Output = Result<Vec<PendingVoucher>, AppError>> + Send;
    fn cash_daily(&self, to: Date) -> impl Future<Output = Result<Vec<CashDay>, AppError>> + Send;
    fn payable_lines(
        &self,
        to: Date,
    ) -> impl Future<Output = Result<Vec<PayableLine>, AppError>> + Send;
    fn direct_cash_vouchers(
        &self,
        from: Date,
        to: Date,
    ) -> impl Future<Output = Result<Vec<String>, AppError>> + Send;
    fn closing_profit(
        &self,
        from: Date,
        to: Date,
    ) -> impl Future<Output = Result<ClosingProfit, AppError>> + Send;
}
