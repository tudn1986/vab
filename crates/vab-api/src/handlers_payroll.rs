use crate::handlers_taxreturn::{kk05_form, qtt05_form};
use crate::{ApiJson, ApiResult, Ctx};
use axum::Json;
use axum::extract::{Path, Query};
use std::collections::HashMap;
use vab_app::AppError;
use vab_app::payroll::{
    AdvanceCashInput, AttendanceInput, DependentInput, EmployeeEdit, LeaveInput, LineInsuranceEdit,
    ParamSetInput, PayrollDeductionsEdit, PayrollLineEdit, PayrollPayInput, PayrollRunInput,
    PayrollSetting, PitAuthorizationInput, PitMonthsInput,
};
use vab_app::stock::StockCancelInput;

type Cx = axum::Extension<Ctx>;
type Q = Query<HashMap<String, String>>;

fn num(s: &str) -> Result<i64, AppError> {
    s.parse()
        .map_err(|_| AppError::bad_request("invalid_input", "Mã không hợp lệ."))
}

pub(crate) async fn get_setting(
    axum::Extension(cx): Cx,
) -> ApiResult<Json<vab_app::payroll::PayrollSetting>> {
    Ok(Json(
        cx.db.payroll().payroll_setting(&cx.session.actor).await?,
    ))
}

pub(crate) async fn put_setting(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<PayrollSetting>,
) -> ApiResult<Json<vab_app::payroll::PayrollSetting>> {
    Ok(Json(
        cx.db
            .payroll()
            .set_payroll_setting(&cx.session.actor, &b)
            .await?,
    ))
}

pub(crate) async fn params(
    axum::Extension(cx): Cx,
) -> ApiResult<Json<Vec<vab_app::payroll::ParamSetView>>> {
    Ok(Json(
        cx.db
            .payroll()
            .list_payroll_params(&cx.session.actor)
            .await?,
    ))
}

pub(crate) async fn add_param(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<ParamSetInput>,
) -> ApiResult<Json<Vec<vab_app::payroll::ParamSetView>>> {
    Ok(Json(
        cx.db
            .payroll()
            .add_payroll_param(&cx.session.actor, &b)
            .await?,
    ))
}

pub(crate) async fn employees(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<vab_app::payroll::EmployeeView>>> {
    let month = q.get("month").map(String::as_str);
    Ok(Json(
        cx.db
            .payroll()
            .list_employees(&cx.session.actor, month)
            .await?,
    ))
}

pub(crate) async fn add_employee(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<EmployeeEdit>,
) -> ApiResult<Json<vab_app::payroll::EmployeeView>> {
    Ok(Json(
        cx.db
            .payroll()
            .add_employee_as(&cx.session.actor, &b)
            .await?,
    ))
}

pub(crate) async fn get_employee(
    axum::Extension(cx): Cx,
    Path(id): Path<String>,
) -> ApiResult<Json<vab_app::payroll::EmployeeDetail>> {
    Ok(Json(
        cx.db
            .payroll()
            .get_employee(&cx.session.actor, num(&id)?)
            .await?,
    ))
}

pub(crate) async fn update_employee(
    axum::Extension(cx): Cx,
    Path(id): Path<String>,
    ApiJson(b): ApiJson<EmployeeEdit>,
) -> ApiResult<Json<vab_app::payroll::EmployeeView>> {
    Ok(Json(
        cx.db
            .payroll()
            .update_employee_as(&cx.session.actor, num(&id)?, &b)
            .await?,
    ))
}

pub(crate) async fn delete_employee(
    axum::Extension(cx): Cx,
    Path(id): Path<String>,
) -> ApiResult<Json<crate::OkOut>> {
    cx.db
        .payroll()
        .delete_employee(&cx.session.actor, num(&id)?)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}

pub(crate) async fn add_dependent(
    axum::Extension(cx): Cx,
    Path(id): Path<String>,
    ApiJson(b): ApiJson<DependentInput>,
) -> ApiResult<Json<vab_app::payroll::EmployeeDetail>> {
    Ok(Json(
        cx.db
            .payroll()
            .add_dependent(&cx.session.actor, num(&id)?, &b)
            .await?,
    ))
}

pub(crate) async fn update_dependent(
    axum::Extension(cx): Cx,
    Path(id): Path<String>,
    ApiJson(b): ApiJson<DependentInput>,
) -> ApiResult<Json<vab_app::payroll::EmployeeDetail>> {
    Ok(Json(
        cx.db
            .payroll()
            .update_dependent(&cx.session.actor, num(&id)?, &b)
            .await?,
    ))
}

pub(crate) async fn delete_dependent(
    axum::Extension(cx): Cx,
    Path(id): Path<String>,
) -> ApiResult<Json<crate::OkOut>> {
    cx.db
        .payroll()
        .delete_dependent(&cx.session.actor, num(&id)?)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}

pub(crate) async fn runs(
    axum::Extension(cx): Cx,
) -> ApiResult<Json<Vec<vab_app::payroll::PayrollRunRow>>> {
    Ok(Json(
        cx.db.payroll().list_payroll_runs(&cx.session.actor).await?,
    ))
}

pub(crate) async fn create_run(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<PayrollRunInput>,
) -> ApiResult<Json<vab_app::payroll::PayrollRunView>> {
    Ok(Json(
        cx.db
            .payroll()
            .create_payroll_run(&cx.session.actor, &b)
            .await?,
    ))
}

pub(crate) async fn get_run(
    axum::Extension(cx): Cx,
    Path(id): Path<String>,
) -> ApiResult<Json<vab_app::payroll::PayrollRunView>> {
    Ok(Json(
        cx.db
            .payroll()
            .get_payroll_run(&cx.session.actor, num(&id)?)
            .await?,
    ))
}

pub(crate) async fn delete_run(
    axum::Extension(cx): Cx,
    Path(id): Path<String>,
) -> ApiResult<Json<crate::OkOut>> {
    cx.db
        .payroll()
        .delete_payroll_run(&cx.session.actor, num(&id)?)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}

pub(crate) async fn put_line(
    axum::Extension(cx): Cx,
    Path((id, employee)): Path<(String, String)>,
    ApiJson(b): ApiJson<PayrollLineEdit>,
) -> ApiResult<Json<vab_app::payroll::PayrollRunView>> {
    Ok(Json(
        cx.db
            .payroll()
            .put_payroll_line_as(&cx.session.actor, num(&id)?, num(&employee)?, &b)
            .await?,
    ))
}

pub(crate) async fn put_deductions(
    axum::Extension(cx): Cx,
    Path((id, employee)): Path<(String, String)>,
    ApiJson(b): ApiJson<PayrollDeductionsEdit>,
) -> ApiResult<Json<vab_app::payroll::PayrollRunView>> {
    Ok(Json(
        cx.db
            .payroll()
            .set_payroll_deductions_as(&cx.session.actor, num(&id)?, num(&employee)?, &b)
            .await?,
    ))
}

pub(crate) async fn put_insurance(
    axum::Extension(cx): Cx,
    Path((id, employee)): Path<(String, String)>,
    ApiJson(b): ApiJson<LineInsuranceEdit>,
) -> ApiResult<Json<vab_app::payroll::PayrollRunView>> {
    Ok(Json(
        cx.db
            .payroll()
            .set_line_insurance(&cx.session.actor, num(&id)?, num(&employee)?, &b)
            .await?,
    ))
}

pub(crate) async fn recalc(
    axum::Extension(cx): Cx,
    Path(id): Path<String>,
) -> ApiResult<Json<vab_app::payroll::PayrollRunView>> {
    Ok(Json(
        cx.db
            .payroll()
            .recalc_payroll_run(&cx.session.actor, num(&id)?)
            .await?,
    ))
}

pub(crate) async fn post_run(
    axum::Extension(cx): Cx,
    Path(id): Path<String>,
    body: axum::body::Bytes,
) -> ApiResult<Json<vab_app::payroll::PayrollRunView>> {
    let b: vab_app::payroll::PayrollPostInput = crate::body_or_default(&body)?;
    Ok(Json(
        cx.db
            .payroll()
            .post_payroll_run_as(&cx.session.actor, num(&id)?, &b)
            .await?,
    ))
}

pub(crate) async fn cancel_run(
    axum::Extension(cx): Cx,
    Path(id): Path<String>,
    ApiJson(b): ApiJson<StockCancelInput>,
) -> ApiResult<Json<vab_app::payroll::PayrollRunView>> {
    Ok(Json(
        cx.db
            .payroll()
            .cancel_payroll_run(&cx.session.actor, num(&id)?, &b)
            .await?,
    ))
}

pub(crate) async fn pay(
    axum::Extension(cx): Cx,
    Path(id): Path<String>,
    ApiJson(b): ApiJson<PayrollPayInput>,
) -> ApiResult<Json<vab_app::payroll::PayrollRunView>> {
    Ok(Json(
        cx.db
            .payroll()
            .pay_payroll_run(&cx.session.actor, num(&id)?, &b)
            .await?,
    ))
}

pub(crate) async fn cancel_payment(
    axum::Extension(cx): Cx,
    Path(id): Path<String>,
    ApiJson(b): ApiJson<StockCancelInput>,
) -> ApiResult<Json<vab_app::payroll::PayrollRunView>> {
    Ok(Json(
        cx.db
            .payroll()
            .cancel_payroll_payment(&cx.session.actor, num(&id)?, &b)
            .await?,
    ))
}

pub(crate) async fn pit_year(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<vab_app::payroll::PitYearRow>>> {
    let year: i32 = q
        .get("year")
        .and_then(|y| y.parse().ok())
        .ok_or_else(|| AppError::bad_request("invalid_input", "Phải chọn năm."))?;
    Ok(Json(
        cx.db
            .payroll()
            .payroll_pit_year(&cx.session.actor, year)
            .await?,
    ))
}

pub(crate) async fn put_attendance(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<AttendanceInput>,
) -> ApiResult<Json<vab_app::payroll::AttendanceView>> {
    Ok(Json(
        cx.db
            .payroll()
            .put_attendance(&cx.session.actor, &b)
            .await?,
    ))
}

pub(crate) async fn attendance(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<vab_app::payroll::AttendanceView>>> {
    let month = q
        .get("month")
        .ok_or_else(|| AppError::bad_request("invalid_input", "Phải chọn tháng."))?;
    Ok(Json(
        cx.db
            .payroll()
            .list_attendance(&cx.session.actor, month)
            .await?,
    ))
}

pub(crate) async fn delete_attendance(
    axum::Extension(cx): Cx,
    Path((month, employee)): Path<(String, String)>,
) -> ApiResult<Json<crate::OkOut>> {
    cx.db
        .payroll()
        .delete_attendance(&cx.session.actor, &month, num(&employee)?)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}

pub(crate) async fn apply_attendance(
    axum::Extension(cx): Cx,
    Path(id): Path<String>,
) -> ApiResult<Json<vab_app::payroll::PayrollRunView>> {
    Ok(Json(
        cx.db
            .payroll()
            .apply_attendance(&cx.session.actor, num(&id)?)
            .await?,
    ))
}

pub(crate) async fn pit_settlement(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<vab_app::payroll::PitSettlementView>> {
    let year: i32 = q
        .get("year")
        .and_then(|y| y.parse().ok())
        .ok_or_else(|| AppError::bad_request("invalid_input", "Phải chọn năm."))?;
    Ok(Json(
        cx.db
            .payroll()
            .payroll_pit_settlement(&cx.session.actor, year)
            .await?,
    ))
}

pub(crate) async fn insurance_report(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<vab_app::payroll::InsuranceReport>> {
    let month = q
        .get("month")
        .ok_or_else(|| AppError::bad_request("invalid_input", "Phải chọn tháng."))?;
    Ok(Json(
        cx.db
            .payroll()
            .payroll_insurance_report(&cx.session.actor, month)
            .await?,
    ))
}

pub(crate) async fn pit_return(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<vab_reports::kk05::Kk05Form>> {
    let (from, to) = (
        crate::handlers_core::date_q(&q, "from")?,
        crate::handlers_core::date_q(&q, "to")?,
    );
    vab_reports::kk05::period_of(from, to)?;
    let inp = cx
        .db
        .payroll()
        .payroll_pit_return_inputs(&cx.session.actor, from, to)
        .await?;
    Ok(Json(kk05_form(&cx, &inp, from, to, &q).await?))
}

fn year_q(q: &HashMap<String, String>) -> Result<i32, AppError> {
    q.get("year")
        .and_then(|y| y.trim().parse().ok())
        .ok_or_else(|| AppError::bad_request("invalid_input", "Phải chọn năm."))
}

pub(crate) async fn pit_qtt(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<vab_reports::qtt05::QttForm>> {
    let year = year_q(&q)?;
    vab_reports::qtt05::check_year(year)?;
    let inp = cx
        .db
        .payroll()
        .payroll_qtt_inputs(&cx.session.actor, year)
        .await?;
    Ok(Json(qtt05_form(&cx, &inp, &q).await?))
}

pub(crate) async fn pit_authorizations(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<vab_app::payroll::PitAuthorizationView>> {
    let year = year_q(&q)?;
    Ok(Json(
        cx.db
            .payroll()
            .pit_authorizations(&cx.session.actor, year)
            .await?,
    ))
}

pub(crate) async fn set_pit_authorizations(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<PitAuthorizationInput>,
) -> ApiResult<Json<vab_app::payroll::PitAuthorizationView>> {
    Ok(Json(
        cx.db
            .payroll()
            .set_pit_authorization(&cx.session.actor, &b)
            .await?,
    ))
}

pub(crate) async fn pit_months(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<vab_app::payroll::PitMonthsView>> {
    let year = year_q(&q)?;
    Ok(Json(
        cx.db.payroll().pit_months(&cx.session.actor, year).await?,
    ))
}

pub(crate) async fn set_pit_months(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<PitMonthsInput>,
) -> ApiResult<Json<vab_app::payroll::PitMonthsView>> {
    Ok(Json(
        cx.db
            .payroll()
            .set_pit_months(&cx.session.actor, &b)
            .await?,
    ))
}

pub(crate) async fn export_run(
    axum::Extension(cx): Cx,
    Path(id): Path<String>,
) -> Result<axum::response::Response, crate::ApiError> {
    use axum::http::header;
    use axum::response::IntoResponse;
    let run = cx
        .db
        .payroll()
        .get_payroll_run(&cx.session.actor, num(&id)?)
        .await?;
    let c = cx.db.company().await?;
    let head = vab_reports::export::Header {
        company: c.name,
        address: c.address,
        tax_code: c.tax_code,
        form: "Bảng thanh toán tiền lương (bản nháp, chờ kế toán trưởng)".into(),
        title: "BẢNG THANH TOÁN TIỀN LƯƠNG".into(),
        period: format!("Tháng {}", run.month),
    };
    let bytes = vab_reports::export::payroll_xlsx(&head, &run)?;
    let disp = format!("attachment; filename=\"bang-luong-{}.xlsx\"", run.month);
    Ok((
        [
            (
                header::CONTENT_TYPE,
                "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet".to_owned(),
            ),
            (header::CONTENT_DISPOSITION, disp),
        ],
        bytes,
    )
        .into_response())
}

pub(crate) async fn advances(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<vab_app::payroll::AdvanceRegister>> {
    let (date, days) = advance_q(&q)?;
    Ok(Json(
        cx.db
            .payroll()
            .advance_register(&cx.session.actor, date, days)
            .await?,
    ))
}

fn advance_q(q: &std::collections::HashMap<String, String>) -> Result<(time::Date, i64), AppError> {
    let date = match q.get("date") {
        Some(s) => vab_domain::dates::parse_date(s).map_err(AppError::from)?,
        None => vab_domain::dates::business_today(),
    };
    let days = match q.get("overdue_days") {
        Some(s) => s
            .parse::<i64>()
            .map_err(|_| AppError::bad_request("invalid_input", "Số ngày quá hạn không hợp lệ."))?,
        None => 30,
    };
    Ok((date, days))
}

pub(crate) async fn export_advances(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> Result<axum::response::Response, crate::ApiError> {
    use axum::http::header;
    use axum::response::IntoResponse;
    let (date, days) = advance_q(&q)?;
    let v = cx
        .db
        .payroll()
        .advance_register(&cx.session.actor, date, days)
        .await?;
    let c = cx.db.company().await?;
    let head = vab_reports::export::Header {
        company: c.name,
        address: c.address,
        tax_code: c.tax_code,
        form: "Sổ theo dõi tạm ứng nhân viên, TK 141 (bản nháp, chờ kế toán trưởng)".into(),
        title: "SỔ THEO DÕI TẠM ỨNG".into(),
        period: format!(
            "Đến ngày {:02}/{:02}/{}",
            date.day(),
            u8::from(date.month()),
            date.year()
        ),
    };
    let bytes = vab_reports::export::advances_xlsx(&head, &v)?;
    let disp = format!("attachment; filename=\"so-tam-ung-{}.xlsx\"", v.date);
    Ok((
        [
            (
                header::CONTENT_TYPE,
                "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet".to_owned(),
            ),
            (header::CONTENT_DISPOSITION, disp),
        ],
        bytes,
    )
        .into_response())
}

pub(crate) async fn give_advance(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<AdvanceCashInput>,
) -> ApiResult<Json<vab_app::payroll::AdvanceVoucherView>> {
    Ok(Json(
        cx.db.payroll().give_advance(&cx.session.actor, &b).await?,
    ))
}

pub(crate) async fn refund_advance(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<AdvanceCashInput>,
) -> ApiResult<Json<vab_app::payroll::AdvanceVoucherView>> {
    Ok(Json(
        cx.db
            .payroll()
            .refund_advance(&cx.session.actor, &b)
            .await?,
    ))
}

fn month_q(q: &HashMap<String, String>) -> Result<String, AppError> {
    q.get("month")
        .cloned()
        .ok_or_else(|| AppError::bad_request("invalid_input", "Phải chọn tháng (month=yyyy-MM)."))
}

pub(crate) async fn insurance_changes(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<vab_app::payroll::InsuranceChangeView>> {
    Ok(Json(
        cx.db
            .payroll()
            .insurance_changes(&cx.session.actor, &month_q(&q)?)
            .await?,
    ))
}

pub(crate) async fn export_insurance_changes(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> Result<axum::response::Response, crate::ApiError> {
    use axum::http::header;
    use axum::response::IntoResponse;
    let v = cx
        .db
        .payroll()
        .insurance_changes(&cx.session.actor, &month_q(&q)?)
        .await?;
    let c = cx.db.company().await?;
    let head = vab_reports::export::Header {
        company: c.name,
        address: c.address,
        tax_code: c.tax_code,
        form: "Biến động lao động tham gia BHXH, BHYT, BHTN (bản nháp, chờ kế toán trưởng)".into(),
        title: "BẢNG KÊ BIẾN ĐỘNG LAO ĐỘNG THAM GIA BẢO HIỂM".into(),
        period: format!("Tháng {}", v.month),
    };
    let bytes = vab_reports::export::insurance_changes_xlsx(&head, &v)?;
    let disp = format!("attachment; filename=\"bien-dong-bhxh-{}.xlsx\"", v.month);
    Ok((
        [
            (
                header::CONTENT_TYPE,
                "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet".to_owned(),
            ),
            (header::CONTENT_DISPOSITION, disp),
        ],
        bytes,
    )
        .into_response())
}

pub(crate) async fn leaves(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<vab_app::payroll::LeaveView>>> {
    let employee = q
        .get("employee_id")
        .map(|v| num(v))
        .transpose()
        .map_err(|_| AppError::bad_request("invalid_input", "employee_id không hợp lệ."))?;
    Ok(Json(
        cx.db
            .payroll()
            .list_leaves(
                &cx.session.actor,
                employee,
                q.get("month").map(String::as_str),
            )
            .await?,
    ))
}

pub(crate) async fn export_leaves(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> Result<axum::response::Response, crate::ApiError> {
    use axum::http::header;
    use axum::response::IntoResponse;
    let employee = q
        .get("employee_id")
        .map(|v| num(v))
        .transpose()
        .map_err(|_| AppError::bad_request("invalid_input", "employee_id không hợp lệ."))?;
    let month = q.get("month").map(String::as_str);
    let list = cx
        .db
        .payroll()
        .list_leaves(&cx.session.actor, employee, month)
        .await?;
    let c = cx.db.company().await?;
    let head = vab_reports::export::Header {
        company: c.name,
        address: c.address,
        tax_code: c.tax_code,
        form: "Sổ nghỉ dài ngày (bản nháp, chờ kế toán trưởng)".into(),
        title: "SỔ NGHỈ DÀI NGÀY CỦA NHÂN VIÊN".into(),
        period: month.map_or_else(|| "Tất cả".to_owned(), |m| format!("Tháng {m}")),
    };
    let bytes = vab_reports::export::leaves_xlsx(&head, &list)?;
    let disp = format!(
        "attachment; filename=\"so-nghi-dai-ngay{}.xlsx\"",
        month.map_or_else(String::new, |m| format!("-{m}"))
    );
    Ok((
        [
            (
                header::CONTENT_TYPE,
                "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet".to_owned(),
            ),
            (header::CONTENT_DISPOSITION, disp),
        ],
        bytes,
    )
        .into_response())
}

pub(crate) async fn add_leave(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<LeaveInput>,
) -> ApiResult<Json<vab_app::payroll::LeaveView>> {
    Ok(Json(
        cx.db.payroll().add_leave(&cx.session.actor, &b).await?,
    ))
}

pub(crate) async fn delete_leave(
    axum::Extension(cx): Cx,
    Path(id): Path<String>,
) -> ApiResult<Json<crate::OkOut>> {
    cx.db
        .payroll()
        .delete_leave(&cx.session.actor, num(&id)?)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}
