use crate::AppError;
use crate::payroll::*;
use crate::stock::StockCancelInput;
use std::future::Future;
use time::Date;
use vab_domain::permission::{Action, Actor, Function};

#[macro_export]
macro_rules! payroll_ops {
    ($m:ident) => {
        $m! {
            PayrollPort, PayrollService;
            payroll_setting() -> PayrollSetting = Payroll.USE;
            set_payroll_setting(input: &PayrollSetting) -> PayrollSetting = Payroll.EDIT;
            list_payroll_params() -> Vec<ParamSetView> = Payroll.USE;
            add_payroll_param(input: &ParamSetInput) -> Vec<ParamSetView> = Payroll.CREATE;
            list_employees(month: Option<&str>) -> Vec<EmployeeView> = Employees.USE | Payroll.USE;
            get_employee(id: i64) -> EmployeeDetail = Employees.USE | Payroll.USE;
            add_employee(input: &EmployeeInput) -> EmployeeView = Employees.CREATE | Payroll.CREATE;
            employees_import(rows: &[EmployeeInput]) -> usize = Employees.CREATE | Payroll.CREATE;
            update_employee(id: i64, input: &EmployeeInput) -> EmployeeView = Employees.EDIT | Payroll.EDIT;
            add_employee_as(input: &EmployeeEdit) -> EmployeeView = Employees.CREATE | Payroll.CREATE;
            update_employee_as(id: i64, input: &EmployeeEdit) -> EmployeeView = Employees.EDIT | Payroll.EDIT;
            delete_employee(id: i64) -> () = Employees.DELETE | Payroll.DELETE;
            add_dependent(employee: i64, input: &DependentInput) -> EmployeeDetail = Employees.EDIT | Payroll.EDIT;
            dependents_import(rows: &[DependentImportRow]) -> usize = Employees.EDIT | Payroll.EDIT;
            update_dependent(id: i64, input: &DependentInput) -> EmployeeDetail = Employees.EDIT | Payroll.EDIT;
            delete_dependent(id: i64) -> () = Employees.EDIT | Payroll.EDIT;
            list_payroll_runs() -> Vec<PayrollRunRow> = Payroll.USE;
            get_payroll_run(id: i64) -> PayrollRunView = Payroll.USE;
            create_payroll_run(input: &PayrollRunInput) -> PayrollRunView = Payroll.CREATE;
            put_payroll_line(run_id: i64, employee: i64, input: &PayrollLineInput) -> PayrollRunView = Payroll.EDIT;
            put_payroll_line_as(run_id: i64, employee: i64, input: &PayrollLineEdit) -> PayrollRunView = Payroll.EDIT;
            set_payroll_deductions(run_id: i64, employee: i64, input: &PayrollDeductionsInput) -> PayrollRunView = Payroll.EDIT;
            set_payroll_deductions_as(run_id: i64, employee: i64, input: &PayrollDeductionsEdit) -> PayrollRunView = Payroll.EDIT;
            set_line_insurance(run_id: i64, employee: i64, input: &LineInsuranceEdit) -> PayrollRunView = Payroll.EDIT;
            recalc_payroll_run(run_id: i64) -> PayrollRunView = Payroll.EDIT;
            delete_payroll_run(run_id: i64) -> () = Payroll.DELETE;
            post_payroll_run(run_id: i64) -> PayrollRunView = Payroll.POST;
            post_payroll_run_as(run_id: i64, input: &PayrollPostInput) -> PayrollRunView = Payroll.POST;
            cancel_payroll_run(run_id: i64, input: &StockCancelInput) -> PayrollRunView = Payroll.UNPOST;
            pay_payroll_run(run_id: i64, input: &PayrollPayInput) -> PayrollRunView = Payroll.POST;
            cancel_payroll_payment(payment: i64, input: &StockCancelInput) -> PayrollRunView = Payroll.UNPOST;
            payroll_pit_year(year: i32) -> Vec<PitYearRow> = PitReports.USE | Payroll.USE;
            payroll_pit_settlement(year: i32) -> PitSettlementView = PitReports.USE | Payroll.USE;
            payroll_insurance_report(month: &str) -> InsuranceReport = Payroll.USE;
            advance_register(date: Date, overdue_days: i64) -> AdvanceRegister = Payroll.USE;
            give_advance(input: &AdvanceCashInput) -> AdvanceVoucherView = Payroll.POST;
            refund_advance(input: &AdvanceCashInput) -> AdvanceVoucherView = Payroll.POST;
            put_attendance(input: &AttendanceInput) -> AttendanceView = Attendance.EDIT | Payroll.EDIT;
            attendance_import(rows: &[AttendanceImportRow]) -> usize = Attendance.EDIT | Payroll.EDIT;
            list_attendance(month: &str) -> Vec<AttendanceView> = Attendance.USE | Payroll.USE;
            delete_attendance(month: &str, employee: i64) -> () = Attendance.EDIT | Payroll.EDIT;
            apply_attendance(run_id: i64) -> PayrollRunView = Payroll.EDIT;
            insurance_changes(month: &str) -> InsuranceChangeView = Payroll.USE;
            list_leaves(employee: Option<i64>, month: Option<&str>) -> Vec<LeaveView> = Attendance.USE | Payroll.USE;
            add_leave(input: &LeaveInput) -> LeaveView = Attendance.EDIT | Payroll.EDIT;
            leaves_import(rows: &[LeaveImportRow]) -> usize = Attendance.EDIT | Payroll.EDIT;
            delete_leave(id: i64) -> () = Attendance.EDIT | Payroll.EDIT;
            payroll_pit_return_inputs(from: Date, to: Date) -> PitReturnInputs = PitReports.USE | Payroll.USE;
            payroll_qtt_inputs(year: i32) -> QttInputs = PitReports.USE | Payroll.USE;
            pit_authorizations(year: i32) -> PitAuthorizationView = PitReports.USE | Payroll.USE;
            pit_months(year: i32) -> PitMonthsView = PitReports.USE | Payroll.USE;
            set_pit_months(input: &PitMonthsInput) -> PitMonthsView = PitReports.EDIT | Payroll.EDIT;
            set_pit_authorization(input: &PitAuthorizationInput) -> PitAuthorizationView = PitReports.EDIT | Payroll.EDIT;
        }
    };
}

payroll_ops!(define_service);

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use vab_domain::UserId;

    payroll_ops!(impl_fake);

    fn actor(grants: &[(Function, Action)]) -> Actor {
        let map: HashMap<Function, Action> = grants.iter().copied().collect();
        Actor::new(UserId::new(), "tester", false, false, map)
    }

    async fn code<T>(r: Result<T, AppError>) -> String {
        match r {
            Ok(_) => "ok".into(),
            Err(e) => e.code.to_string(),
        }
    }

    #[test]
    fn every_operation_is_listed_once_and_belongs_to_payroll() {
        let ops = PayrollService::<Fake>::OPS;
        assert_eq!(ops.len(), 53);
        let mut names: Vec<&str> = ops.iter().map(|o| o.0).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), ops.len(), "an operation is listed twice");
        assert!(ops.iter().all(|o| {
            o.1.iter()
                .all(|a| a.0 == Function::Payroll || a.0.parent() == Some(Function::Payroll))
        }));
    }

    #[tokio::test]
    async fn an_actor_without_the_permission_never_reaches_the_adapter() {
        let store = Fake::default();
        let svc = PayrollService::new(&store);
        let nobody = actor(&[]);
        let other = actor(&[(Function::Stock, Action::all())]);
        for a in [&nobody, &other] {
            assert_eq!(code(svc.payroll_setting(a).await).await, "forbidden");
            assert_eq!(code(svc.get_employee(a, 1).await).await, "forbidden");
            assert_eq!(code(svc.recalc_payroll_run(a, 1).await).await, "forbidden");
            assert_eq!(code(svc.delete_employee(a, 1).await).await, "forbidden");
            assert_eq!(code(svc.post_payroll_run(a, 1).await).await, "forbidden");
        }
        assert!(store.calls.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn each_operation_asks_for_exactly_its_own_action() {
        let store = Fake::default();
        let svc = PayrollService::new(&store);
        let reader = actor(&[(Function::Payroll, Action::USE)]);
        assert_eq!(code(svc.get_employee(&reader, 1).await).await, "internal");
        assert_eq!(
            code(svc.delete_employee(&reader, 1).await).await,
            "forbidden"
        );
        assert_eq!(
            code(svc.recalc_payroll_run(&reader, 1).await).await,
            "forbidden"
        );
        assert_eq!(
            code(svc.post_payroll_run(&reader, 1).await).await,
            "forbidden"
        );
        let editor = actor(&[(Function::Payroll, Action::EDIT)]);
        assert_eq!(
            code(svc.recalc_payroll_run(&editor, 1).await).await,
            "internal"
        );
        assert_eq!(code(svc.get_employee(&editor, 1).await).await, "forbidden");
        let admin = Actor::new(UserId::new(), "admin", true, true, HashMap::new());
        assert_eq!(
            code(svc.post_payroll_run(&admin, 1).await).await,
            "internal"
        );
        assert_eq!(
            *store.calls.lock().unwrap(),
            ["get_employee", "recalc_payroll_run", "post_payroll_run"]
        );
    }
}
