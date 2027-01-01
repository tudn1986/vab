use super::*;
use rust_decimal::Decimal;
use std::str::FromStr;
use vab_domain::attendance::{Attendance, OtRates, attendance_pay};
use vab_domain::permission::{Action, Function};

fn dec(s: &str, what: &str) -> Result<Decimal, AppError> {
    let t = s.trim().replace(',', ".");
    if t.is_empty() {
        return Ok(Decimal::ZERO);
    }
    let d = Decimal::from_str(&t).map_err(|_| bad(format!("{what} không hợp lệ: {s}")))?;
    if d.is_sign_negative() || d.scale() > 2 {
        return Err(bad(format!(
            "{what} không được âm và có tối đa 2 chữ số thập phân."
        )));
    }
    Ok(d.normalize())
}

struct Row {
    std_days: Decimal,
    worked_days: Decimal,
    paid_leave_days: Decimal,
    ot_weekday_hours: Decimal,
    ot_rest_hours: Decimal,
    ot_holiday_hours: Decimal,
    night_hours: Decimal,
    extra_taxable: i64,
    extra_exempt: i64,
    note: String,
}

const ROW_SELECT: &str = "SELECT std_days, worked_days, paid_leave_days, ot_weekday_hours, ot_rest_hours, \
    ot_holiday_hours, night_hours, extra_taxable, extra_exempt, note FROM attendance";

fn row_of(r: &SqliteRow) -> Result<Row, AppError> {
    let d = |n: &str| -> Result<Decimal, AppError> {
        Decimal::from_str(&col::<String>(r, n)?).map_err(AppError::internal)
    };
    Ok(Row {
        std_days: d("std_days")?,
        worked_days: d("worked_days")?,
        paid_leave_days: d("paid_leave_days")?,
        ot_weekday_hours: d("ot_weekday_hours")?,
        ot_rest_hours: d("ot_rest_hours")?,
        ot_holiday_hours: d("ot_holiday_hours")?,
        night_hours: d("night_hours")?,
        extra_taxable: col(r, "extra_taxable")?,
        extra_exempt: col(r, "extra_exempt")?,
        note: col(r, "note")?,
    })
}

impl Row {
    fn domain(&self) -> Attendance {
        Attendance {
            std_days: self.std_days,
            worked_days: self.worked_days,
            paid_leave_days: self.paid_leave_days,
            ot_weekday_hours: self.ot_weekday_hours,
            ot_rest_hours: self.ot_rest_hours,
            ot_holiday_hours: self.ot_holiday_hours,
            night_hours: self.night_hours,
        }
    }
}

fn sees_pay(actor: &Actor) -> bool {
    actor.has(Function::Payroll, Action::USE)
}

fn view(actor: &Actor, month: Month, m: &Master, r: &Row) -> Result<AttendanceView, AppError> {
    let p = attendance_pay(m.base_salary, &r.domain(), &OtRates::default())
        .map_err(|e| bad(format!("{} ({}): {e}", m.code, m.name)))?;
    let s = |d: Decimal| d.to_string();
    Ok(AttendanceView {
        month: month.to_string(),
        employee_id: m.id,
        code: m.code.clone(),
        name: m.name.clone(),
        std_days: s(r.std_days),
        worked_days: s(r.worked_days),
        paid_leave_days: s(r.paid_leave_days),
        ot_weekday_hours: s(r.ot_weekday_hours),
        ot_rest_hours: s(r.ot_rest_hours),
        ot_holiday_hours: s(r.ot_holiday_hours),
        night_hours: s(r.night_hours),
        note: r.note.clone(),
        warnings: p.warnings,
        pay: sees_pay(actor).then_some(AttendancePay {
            base_salary: m.base_salary,
            extra_taxable: r.extra_taxable,
            extra_exempt: r.extra_exempt,
            salary: p.salary,
            ot_taxable: p.ot_taxable,
            ot_exempt: p.ot_exempt,
            hourly: p.hourly,
        }),
    })
}

async fn row_for(
    c: &mut SqliteConnection,
    month: Month,
    employee: i64,
) -> Result<Option<Row>, AppError> {
    let r = sqlx::query(crate::sqlsafe::sql(&[
        ROW_SELECT,
        " WHERE month = ?1 AND employee_id = ?2",
    ]))
    .bind(month.to_string())
    .bind(employee)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    r.as_ref().map(row_of).transpose()
}

pub(super) async fn pay_for(
    c: &mut SqliteConnection,
    month: Month,
    m: &Master,
) -> Result<Option<Pay>, AppError> {
    let Some(r) = row_for(c, month, m.id).await? else {
        return Ok(None);
    };
    let p = attendance_pay(m.base_salary, &r.domain(), &OtRates::default())
        .map_err(|e| bad(format!("{} ({}): {e}", m.code, m.name)))?;
    Ok(Some(Pay {
        salary: p.salary,
        taxable_other: p.ot_taxable + r.extra_taxable,
        exempt_other: p.ot_exempt + r.extra_exempt,
        advance: 0,
        other_deduction: 0,
    }))
}

async fn ensure_not_posted(c: &mut SqliteConnection, month: Month) -> Result<(), AppError> {
    let posted: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM payroll_run WHERE month = ?1 AND status = 'posted' LIMIT 1",
    )
    .bind(month.to_string())
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    if posted.is_some() {
        return Err(AppError::conflict(
            "payroll_posted",
            format!(
                "Bảng lương tháng {} đã ghi sổ, không sửa bảng công được. Hãy hủy ghi sổ bảng lương trước.",
                vn_month(month)
            ),
        ));
    }
    Ok(())
}

async fn put_attendance_in_tx(
    c: &mut SqliteConnection,
    actor: &Actor,
    input: &AttendanceInput,
) -> Result<AttendanceView, AppError> {
    let month = month_arg(&input.month)?;
    let mut row = Row {
        std_days: dec(&input.std_days, "Ngày công chuẩn")?,
        worked_days: dec(&input.worked_days, "Ngày đi làm")?,
        paid_leave_days: dec(&input.paid_leave_days, "Ngày nghỉ hưởng lương")?,
        ot_weekday_hours: dec(&input.ot_weekday_hours, "Giờ làm thêm ngày thường")?,
        ot_rest_hours: dec(&input.ot_rest_hours, "Giờ làm thêm ngày nghỉ")?,
        ot_holiday_hours: dec(&input.ot_holiday_hours, "Giờ làm thêm ngày lễ")?,
        night_hours: dec(&input.night_hours, "Giờ làm đêm")?,
        extra_taxable: input.extra_taxable,
        extra_exempt: input.extra_exempt,
        note: input.note.trim().to_owned(),
    };
    if row.extra_taxable < 0 || row.extra_exempt < 0 {
        return Err(bad("Thu nhập khác không được âm."));
    }
    let m = master_by_id(c, input.employee_id).await?;
    if m.start > d2s(month.last_day())
        || m.end
            .as_deref()
            .is_some_and(|e| e < d2s(month.first_day()).as_str())
    {
        return Err(bad(format!(
            "{} ({}) không làm việc trong tháng {}.",
            m.code,
            m.name,
            vn_month(month)
        )));
    }
    ensure_not_posted(c, month).await?;
    if !sees_pay(actor) {
        let (taxable, exempt) = row_for(c, month, m.id)
            .await?
            .map_or((0, 0), |r| (r.extra_taxable, r.extra_exempt));
        if ![(0, 0), (taxable, exempt)].contains(&(row.extra_taxable, row.extra_exempt)) {
            return Err(AppError::new(
                vab_app::ErrorKind::Forbidden,
                "payroll_restricted",
                "Bạn cần quyền Tiền lương để nhập phụ cấp. Để trống phụ cấp rồi cất lại, hoặc nhờ người có quyền Tiền lương nhập.",
            ));
        }
        (row.extra_taxable, row.extra_exempt) = (taxable, exempt);
    }
    let v = view(actor, month, &m, &row)?;
    let s = |d: Decimal| d.to_string();
    sqlx::query(
        "INSERT OR REPLACE INTO attendance (month, employee_id, std_days, worked_days, paid_leave_days, \
         ot_weekday_hours, ot_rest_hours, ot_holiday_hours, night_hours, extra_taxable, extra_exempt, note, \
         updated_by, updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)",
    )
    .bind(month.to_string())
    .bind(m.id)
    .bind(s(row.std_days))
    .bind(s(row.worked_days))
    .bind(s(row.paid_leave_days))
    .bind(s(row.ot_weekday_hours))
    .bind(s(row.ot_rest_hours))
    .bind(s(row.ot_holiday_hours))
    .bind(s(row.night_hours))
    .bind(row.extra_taxable)
    .bind(row.extra_exempt)
    .bind(&row.note)
    .bind(&actor.username)
    .bind(t2s(now()))
    .execute(&mut *c)
    .await
    .map_err(db)?;
    audit::append(
        c,
        &actor.username,
        "attendance_saved",
        &format!("{}:{}", month, m.code),
        "",
    )
    .await?;
    Ok(v)
}

impl Db {
    pub(crate) async fn put_attendance(
        &self,
        actor: &Actor,
        input: &AttendanceInput,
    ) -> Result<AttendanceView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            put_attendance_in_tx(c, actor, input).await
        })
    }

    pub(crate) async fn attendance_import(
        &self,
        actor: &Actor,
        rows: &[AttendanceImportRow],
    ) -> Result<usize, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            for (i, r) in rows.iter().enumerate() {
                let m = master_by_code(c, &r.employee_code).await.map_err(|mut e| {
                    e.message_vi = format!("Dòng {}: {}", i + 2, e.message_vi);
                    e
                })?;
                let input = AttendanceInput {
                    employee_id: m.id,
                    ..r.attendance.clone()
                };
                put_attendance_in_tx(c, actor, &input)
                    .await
                    .map_err(|mut e| {
                        e.message_vi = format!("Dòng {}: {}", i + 2, e.message_vi);
                        e
                    })?;
            }
            Ok::<usize, AppError>(rows.len())
        })
    }

    pub(crate) async fn list_attendance(
        &self,
        actor: &Actor,
        month: &str,
    ) -> Result<Vec<AttendanceView>, AppError> {
        let month = month_arg(month)?;
        let mut c = self.read().await?;
        let rows = sqlx::query(crate::sqlsafe::sql(&[
            EMP_SELECT,
            " WHERE e.id IN (SELECT employee_id FROM attendance WHERE month = ?1) ORDER BY o.code",
        ]))
        .bind(month.to_string())
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        let mut out = Vec::new();
        for r in &rows {
            let m = master_of(r)?;
            if let Some(row) = row_for(&mut c, month, m.id).await? {
                out.push(view(actor, month, &m, &row)?);
            }
        }
        Ok(out)
    }

    pub(crate) async fn delete_attendance(
        &self,
        actor: &Actor,
        month: &str,
        employee: i64,
    ) -> Result<(), AppError> {
        let month = month_arg(month)?;
        in_tx!(self, |tx| {
            let c = tx.c();
            ensure_not_posted(c, month).await?;
            let n = sqlx::query("DELETE FROM attendance WHERE month = ?1 AND employee_id = ?2")
                .bind(month.to_string())
                .bind(employee)
                .execute(&mut *c)
                .await
                .map_err(db)?
                .rows_affected();
            if n == 0 {
                return Err(AppError::not_found("bảng công"));
            }
            audit::append(
                c,
                &actor.username,
                "attendance_deleted",
                &format!("{month}:{employee}"),
                "",
            )
            .await?;
            Ok::<(), AppError>(())
        })
    }

    pub(crate) async fn apply_attendance(
        &self,
        actor: &Actor,
        run_id: i64,
    ) -> Result<PayrollRunView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let run = run_row(c, run_id).await?;
            must_be_draft(&run)?;
            let (set, region, _) = rules_for(c, run.month).await?;
            let emps: Vec<i64> = sqlx::query_scalar(
                "SELECT l.employee_id FROM payroll_line l JOIN attendance a \
                 ON a.employee_id = l.employee_id AND a.month = ?2 WHERE l.run_id = ?1",
            )
            .bind(run_id)
            .bind(run.month.to_string())
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
            for emp in &emps {
                let mut m = master_by_id(c, *emp).await?;
                month_rules(c, run_id, run.month, &mut m).await?;
                let Some(mut pay) = pay_for(c, run.month, &m).await? else {
                    continue;
                };
                let old: (i64, i64, i64, i64, i64) = sqlx::query_as(
                    "SELECT advance, other_deduction, salary, taxable_other, exempt_other FROM payroll_line \
                     WHERE run_id = ?1 AND employee_id = ?2",
                )
                .bind(run_id)
                .bind(*emp)
                .fetch_one(&mut *c)
                .await
                .map_err(db)?;
                (pay.advance, pay.other_deduction) = (old.0, old.1);
                let deps = dependents_in(c, *emp, run.month).await?;
                let k = work(&set, region, &m, deps, &pay, run.month)?;
                put_line(c, run_id, &m, deps, &pay, &k).await?;
                if (old.2, old.3, old.4) != (pay.salary, pay.taxable_other, pay.exempt_other) {
                    bump_line(c, run_id, *emp).await?;
                }
            }
            audit::append(
                c,
                &actor.username,
                "attendance_applied",
                &run.month.to_string(),
                &emps.len().to_string(),
            )
            .await?;
            run_view(c, run_id).await
        })
    }
}
