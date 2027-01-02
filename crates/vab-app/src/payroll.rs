use crate::stock::serde_date_opt;
use serde::{Deserialize, Serialize};
use time::Date;
use vab_domain::dates::serde_date;
use vab_domain::payroll::Params;

mod line_insurance;
pub use line_insurance::*;

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct PayrollSetting {
    pub region: u8,
    pub acct_direct: String,
    pub acct_production: String,
    pub acct_selling: String,
    pub acct_admin: String,
    pub acct_union_due: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct EmployeeInput {
    pub code: String,
    pub name: String,
    #[serde(default)]
    pub tax_code: String,
    #[serde(default)]
    pub id_number: String,
    #[serde(default)]
    pub bhxh_no: String,
    pub group: String,
    #[serde(default)]
    pub pit_mode: String,
    pub insured: bool,
    pub unemployment: bool,
    #[serde(default)]
    pub union_member: bool,
    #[serde(default)]
    pub base_salary: i64,
    #[serde(default)]
    pub insurance_salary: i64,
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-01-02")]
    pub start_date: Date,
    #[serde(default, with = "serde_date_opt")]
    #[schema(value_type = Option<String>, format = Date)]
    pub end_date: Option<Date>,
    #[serde(default)]
    pub note: String,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct EmployeeEdit {
    #[serde(flatten)]
    pub employee: EmployeeInput,
    #[serde(default)]
    pub deduct_elsewhere_from: Option<String>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct EmployeeView {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub tax_code: String,
    pub id_number: String,
    pub bhxh_no: String,
    pub group: String,
    pub pit_mode: String,
    pub insured: bool,
    pub unemployment: bool,
    pub union_member: bool,
    pub base_salary: i64,
    pub insurance_salary: i64,
    pub start_date: String,
    pub end_date: Option<String>,
    pub active: bool,
    pub note: String,
    pub dependents: u32,
    pub position: String,
    pub department: String,
    pub department_name: String,
    pub catalog_active: bool,
    pub deduct_elsewhere_from: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct DependentInput {
    pub name: String,
    #[serde(default)]
    pub relation: String,
    #[serde(default)]
    pub tax_code: String,
    #[serde(default)]
    pub birth_date: String,
    #[serde(default)]
    pub id_type: String,
    #[serde(default)]
    pub id_number: String,
    pub from_month: String,
    #[serde(default)]
    pub to_month: Option<String>,
}

#[derive(Clone, Debug)]
pub struct DependentImportRow {
    pub employee_code: String,
    pub dependent: DependentInput,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct DependentView {
    pub id: i64,
    pub name: String,
    pub relation: String,
    pub tax_code: String,
    pub birth_date: String,
    pub id_type: String,
    pub id_number: String,
    pub from_month: String,
    pub to_month: Option<String>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct EmployeeDetail {
    pub employee: EmployeeView,
    pub dependents: Vec<DependentView>,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct ParamSetInput {
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2027-01-01")]
    pub effective_from: Date,
    pub params: Params,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct ParamSetView {
    pub effective_from: String,
    pub origin: String,
    pub params: Params,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct PayrollRunInput {
    pub month: String,
    #[serde(default)]
    pub note: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct PayrollLineInput {
    pub salary: i64,
    #[serde(default)]
    pub taxable_other: i64,
    #[serde(default)]
    pub exempt_other: i64,
    #[serde(default)]
    pub advance: i64,
    #[serde(default = "yes")]
    pub include: bool,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct PayrollLineEdit {
    #[serde(flatten)]
    pub line: PayrollLineInput,
    #[serde(default)]
    pub expected_version: Option<i64>,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct DeductionInput {
    pub kind: String,
    pub amount: i64,
    #[serde(default)]
    pub note: String,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct PayrollDeductionsInput {
    pub items: Vec<DeductionInput>,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct PayrollDeductionsEdit {
    #[serde(flatten)]
    pub deductions: PayrollDeductionsInput,
    #[serde(default)]
    pub expected_version: Option<i64>,
}

fn yes() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct PayrollLineView {
    pub employee_id: i64,
    pub code: String,
    pub name: String,
    pub tax_code: String,
    pub group: String,
    pub pit_mode: String,
    pub insured: bool,
    pub unemployment: bool,
    pub union_member: bool,
    pub insurance_salary: i64,
    pub dependents: u32,
    pub salary: i64,
    pub taxable_other: i64,
    pub exempt_other: i64,
    pub advance: i64,
    pub advance_balance: i64,
    pub other_deduction: i64,
    pub deductions: Vec<DeductionInput>,
    pub gross: i64,
    pub base_social: i64,
    pub base_unemployment: i64,
    pub emp_bhxh: i64,
    pub emp_bhyt: i64,
    pub emp_bhtn: i64,
    pub union_due: i64,
    pub pit_income: i64,
    pub deduction: i64,
    pub taxable: i64,
    pub pit: i64,
    pub net: i64,
    pub er_bhxh: i64,
    pub er_tnld: i64,
    pub er_bhyt: i64,
    pub er_bhtn: i64,
    pub er_kpcd: i64,
    pub warnings: Vec<String>,
    pub suggested_salary: Option<i64>,
    pub paid: i64,
    pub version: i64,
    pub edited_by: Option<String>,
    pub edited_at: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, utoipa::ToSchema)]
pub struct PayrollTotals {
    pub employees: u32,
    pub gross: i64,
    pub emp_bhxh: i64,
    pub emp_bhyt: i64,
    pub emp_bhtn: i64,
    pub union_due: i64,
    pub pit: i64,
    pub advance: i64,
    pub other_deduction: i64,
    pub net: i64,
    pub er_bhxh: i64,
    pub er_tnld: i64,
    pub er_bhyt: i64,
    pub er_bhtn: i64,
    pub er_kpcd: i64,
    pub cost: i64,
    pub paid: i64,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct PayrollRunView {
    pub id: i64,
    pub month: String,
    pub status: String,
    pub param_from: String,
    pub region: u8,
    pub voucher_no: Option<String>,
    pub note: String,
    pub lines: Vec<PayrollLineView>,
    pub totals: PayrollTotals,
    pub payments: Vec<PaymentView>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct PayrollRunRow {
    pub id: i64,
    pub month: String,
    pub status: String,
    pub employees: u32,
    pub gross: i64,
    pub net: i64,
    pub paid: i64,
    pub voucher_no: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, utoipa::ToSchema)]
#[serde(default)]
pub struct PayrollPostInput {
    pub acct_direct: String,
    pub acct_production: String,
    pub acct_selling: String,
    pub acct_admin: String,
    pub acknowledge_warnings: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct PayrollPayInput {
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-12-05")]
    pub date: Date,
    pub account: String,
    #[serde(default)]
    pub employees: Vec<i64>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct PaymentView {
    pub id: i64,
    pub date: String,
    pub account: String,
    pub total: i64,
    pub voucher_no: String,
    pub active: bool,
    pub employees: u32,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct PitYearRow {
    pub code: String,
    pub name: String,
    pub tax_code: String,
    pub months: u32,
    pub gross: i64,
    pub pit_income: i64,
    pub deduction: i64,
    pub taxable: i64,
    pub pit: i64,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct AttendanceInput {
    pub month: String,
    pub employee_id: i64,
    pub std_days: String,
    pub worked_days: String,
    #[serde(default)]
    pub paid_leave_days: String,
    #[serde(default)]
    pub ot_weekday_hours: String,
    #[serde(default)]
    pub ot_rest_hours: String,
    #[serde(default)]
    pub ot_holiday_hours: String,
    #[serde(default)]
    pub night_hours: String,
    #[serde(default)]
    pub extra_taxable: i64,
    #[serde(default)]
    pub extra_exempt: i64,
    #[serde(default)]
    pub note: String,
}

#[derive(Clone, Debug)]
pub struct AttendanceImportRow {
    pub employee_code: String,
    pub attendance: AttendanceInput,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct AttendanceView {
    pub month: String,
    pub employee_id: i64,
    pub code: String,
    pub name: String,
    pub std_days: String,
    pub worked_days: String,
    pub paid_leave_days: String,
    pub ot_weekday_hours: String,
    pub ot_rest_hours: String,
    pub ot_holiday_hours: String,
    pub night_hours: String,
    pub note: String,
    pub warnings: Vec<String>,
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    pub pay: Option<AttendancePay>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct AttendancePay {
    pub base_salary: i64,
    pub extra_taxable: i64,
    pub extra_exempt: i64,
    pub salary: i64,
    pub ot_taxable: i64,
    pub ot_exempt: i64,
    pub hourly: i64,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct PitSettlementRow {
    pub code: String,
    pub name: String,
    pub tax_code: String,
    pub months: u32,
    pub income: i64,
    pub exempt: i64,
    pub insurance: i64,
    pub deduction: i64,
    pub own_months: u32,
    pub confirmed: bool,
    pub taxable: i64,
    pub tax_due: i64,
    pub withheld: i64,
    pub balance: i64,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct PitFlatRow {
    pub code: String,
    pub name: String,
    pub tax_code: String,
    pub pit_mode: String,
    pub months: u32,
    pub income: i64,
    pub withheld: i64,
}

#[derive(Clone, Debug, Default, Serialize, utoipa::ToSchema)]
pub struct PitSettlementTotals {
    pub people: u32,
    pub income: i64,
    pub exempt: i64,
    pub insurance: i64,
    pub deduction: i64,
    pub taxable: i64,
    pub tax_due: i64,
    pub withheld: i64,
    pub payable: i64,
    pub overpaid: i64,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct PitSettlementView {
    pub year: i32,
    pub params_from: String,
    pub params_changed: bool,
    pub rows: Vec<PitSettlementRow>,
    pub flat: Vec<PitFlatRow>,
    pub totals: PitSettlementTotals,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct InsuranceRow {
    pub code: String,
    pub name: String,
    pub tax_code: String,
    pub insurance_salary: i64,
    pub base_social: i64,
    pub base_unemployment: i64,
    pub emp_bhxh: i64,
    pub emp_bhyt: i64,
    pub emp_bhtn: i64,
    pub er_bhxh: i64,
    pub er_tnld: i64,
    pub er_bhyt: i64,
    pub er_bhtn: i64,
    pub total: i64,
    pub er_kpcd: i64,
    pub union_due: i64,
}

#[derive(Clone, Debug, Default, Serialize, utoipa::ToSchema)]
pub struct InsuranceTotals {
    pub people: u32,
    pub base_social: i64,
    pub emp_bhxh: i64,
    pub emp_bhyt: i64,
    pub emp_bhtn: i64,
    pub er_bhxh: i64,
    pub er_tnld: i64,
    pub er_bhyt: i64,
    pub er_bhtn: i64,
    pub total: i64,
    pub er_kpcd: i64,
    pub union_due: i64,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct InsuranceReport {
    pub month: String,
    pub run_status: String,
    pub rows: Vec<InsuranceRow>,
    pub totals: InsuranceTotals,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct PitReturnPerson {
    pub code: String,
    pub name: String,
    pub tax_code: String,
    pub pit_mode: String,
    pub months: u32,
    pub income: i64,
    pub exempt: i64,
    pub insurance: i64,
    pub deduction: i64,
    pub taxable: i64,
    pub withheld: i64,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct PitReturnInputs {
    pub from: String,
    pub to: String,
    pub runs: Vec<(String, String)>,
    pub people: Vec<PitReturnPerson>,
}

#[derive(Clone, Debug)]
pub struct QttSum {
    pub employee_id: i64,
    pub code: String,
    pub name: String,
    pub tax_code: String,
    pub id_number: String,
    pub pit_mode: String,
    pub months: u32,
    pub income: i64,
    pub exempt: i64,
    pub insurance: i64,
    pub deduction: i64,
    pub withheld: i64,
}

#[derive(Clone, Debug, Default)]
pub struct QttPerson {
    pub employee_id: i64,
    pub months: Vec<String>,
    pub own_months: u32,
    pub own_deduction: i64,
    pub dependent_months: u32,
    pub confirmed_months: Option<u32>,
    pub months_elsewhere: u32,
    pub income_elsewhere: i64,
    pub tax_elsewhere: i64,
}

#[derive(Clone, Debug)]
pub struct QttDependent {
    pub employee_id: i64,
    pub name: String,
    pub relation: String,
    pub tax_code: String,
    pub birth_date: String,
    pub id_type: String,
    pub id_number: String,
    pub from_month: String,
    pub to_month: Option<String>,
}

#[derive(Clone, Debug)]
pub struct QttInputs {
    pub year: i32,
    pub params_from: String,
    pub params_changed: bool,
    pub brackets: Vec<vab_domain::payroll::Bracket>,
    pub posted_months: Vec<String>,
    pub draft_months: Vec<String>,
    pub authorized: Vec<i64>,
    pub personal_monthly: i64,
    pub people: Vec<QttPerson>,
    pub sums: Vec<QttSum>,
    pub dependents: Vec<QttDependent>,
}

impl QttInputs {
    pub fn deduction_of(&self, s: &QttSum) -> vab_domain::payroll::YearDeduction {
        let p = self.people.iter().find(|p| p.employee_id == s.employee_id);
        vab_domain::payroll::year_deduction(
            s.deduction,
            p.map_or(0, |p| p.own_deduction),
            p.map_or(s.months, |p| p.own_months),
            self.personal_monthly,
            p.and_then(|p| p.confirmed_months),
        )
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct PitAuthorizationInput {
    pub year: i32,
    pub employee_ids: Vec<i64>,
    pub authorized: bool,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct PitAuthorizationView {
    pub year: i32,
    pub employee_ids: Vec<i64>,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct PitMonthsInput {
    pub year: i32,
    pub employee_id: i64,
    #[serde(default)]
    pub months_elsewhere: u32,
    #[serde(default)]
    pub income_elsewhere: i64,
    #[serde(default)]
    pub tax_elsewhere: i64,
    #[serde(default)]
    pub confirmed_months: Option<u32>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct PitMonthsRow {
    pub employee_id: i64,
    pub code: String,
    pub name: String,
    pub authorized: bool,
    pub paid_months: u32,
    pub deducted_months: u32,
    pub months_elsewhere: u32,
    pub income_elsewhere: i64,
    pub tax_elsewhere: i64,
    pub confirmed_months: Option<u32>,
    pub confirmed_by: Option<String>,
    pub confirmed_at: Option<String>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct PitMonthsView {
    pub year: i32,
    pub rows: Vec<PitMonthsRow>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct AdvanceRow {
    pub employee_id: i64,
    pub code: String,
    pub name: String,
    pub balance: i64,
    pub last_date: Option<String>,
    pub oldest_date: Option<String>,
    pub age_days: Option<i64>,
    pub overdue: bool,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct AdvanceRegister {
    pub date: String,
    pub overdue_days: i64,
    pub rows: Vec<AdvanceRow>,
    pub total: i64,
    pub overdue_total: i64,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct AdvanceCashInput {
    pub employee_id: i64,
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-11-05")]
    pub date: Date,
    pub amount: i64,
    pub account: String,
    #[serde(default)]
    pub memo: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct AdvanceVoucherView {
    pub voucher_no: String,
    pub amount: i64,
    pub balance: i64,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct InsuranceChangeView {
    pub month: String,
    pub previous_month: String,
    pub run_status: String,
    pub previous_status: Option<String>,
    pub rows: Vec<InsuranceChangeRow>,
    pub summary: InsuranceChangeSummary,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct InsuranceChangeRow {
    pub employee_id: i64,
    pub code: String,
    pub name: String,
    pub bhxh_no: String,
    pub id_number: String,
    pub kind: String,
    pub from_salary: i64,
    pub to_salary: i64,
    pub from_unemployment: bool,
    pub to_unemployment: bool,
    pub reason: String,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct InsuranceChangeSummary {
    pub increase: u32,
    pub decrease: u32,
    pub adjust: u32,
    pub insured_before: u32,
    pub insured_after: u32,
    pub fund_before: i64,
    pub fund_after: i64,
}

#[derive(Clone, Debug)]
pub struct LeaveImportRow {
    pub row: usize,
    pub employee_code: String,
    pub leave: LeaveInput,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct LeaveInput {
    pub employee_id: i64,
    pub kind: String,
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-09-01")]
    pub from_date: Date,
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-09-30")]
    pub to_date: Date,
    #[serde(default)]
    pub note: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct LeaveMonthView {
    pub month: String,
    pub working_days: u32,
    pub total_days: u32,
    pub suspended: bool,
    pub run_status: Option<String>,
    pub applied: Option<bool>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct LeaveView {
    pub id: i64,
    pub employee_id: i64,
    pub code: String,
    pub name: String,
    pub kind: String,
    pub kind_label: String,
    pub from_date: String,
    pub to_date: String,
    pub note: String,
    pub created_by: String,
    pub months: Vec<LeaveMonthView>,
    pub warnings: Vec<String>,
}
