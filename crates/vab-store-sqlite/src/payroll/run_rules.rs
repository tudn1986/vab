use super::*;
use std::collections::BTreeSet;
use vab_domain::leave::working_days_in;

pub(super) fn work(
    set: &ParamSet,
    region: u8,
    m: &Master,
    deps: u32,
    pay: &Pay,
    month: Month,
) -> Result<pr::Calc, AppError> {
    let mut k = pr::calc(&set.params, region, &m.person(deps, month)?, pay)
        .map_err(|e| bad(format!("{} ({}): {e}", m.code, m.name)))?;
    if let Some(kind) = m.suspended {
        k.warnings.push(format!("suspended_{kind}"));
    }
    if m.fixed_insurance.is_some() {
        k.warnings.push(INSURANCE_MANUAL.to_owned());
    }
    Ok(k)
}

pub(super) async fn put_line(
    c: &mut SqliteConnection,
    run: i64,
    m: &Master,
    deps: u32,
    pay: &Pay,
    k: &pr::Calc,
) -> Result<(), AppError> {
    sqlx::query(
        "INSERT OR REPLACE INTO payroll_line (run_id, employee_id, group_code, pit_mode, insured, unemployment, \
         union_member, insurance_salary, dependents, salary, taxable_other, exempt_other, gross, base_social, \
         base_unemployment, emp_bhxh, emp_bhyt, emp_bhtn, union_due, pit_income, deduction, taxable, pit, net, \
         er_bhxh, er_tnld, er_bhyt, er_bhtn, er_kpcd, warnings, advance, other_deduction, version) \
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,?25,?26,?27,?28,?29,?30,?31,?32,\
         COALESCE((SELECT version FROM payroll_line WHERE run_id = ?1 AND employee_id = ?2), 1))",
    )
    .bind(run)
    .bind(m.id)
    .bind(&m.group)
    .bind(&m.pit_mode)
    .bind(i64::from(m.insured))
    .bind(i64::from(m.unemployment))
    .bind(i64::from(m.union_member))
    .bind(m.insurance_salary)
    .bind(i64::from(deps))
    .bind(pay.salary)
    .bind(pay.taxable_other)
    .bind(pay.exempt_other)
    .bind(k.gross)
    .bind(k.base_social)
    .bind(k.base_unemployment)
    .bind(k.emp_bhxh)
    .bind(k.emp_bhyt)
    .bind(k.emp_bhtn)
    .bind(k.union_due)
    .bind(k.pit_income)
    .bind(k.deduction)
    .bind(k.taxable)
    .bind(k.pit)
    .bind(k.net)
    .bind(k.er_bhxh)
    .bind(k.er_tnld)
    .bind(k.er_bhyt)
    .bind(k.er_bhtn)
    .bind(k.er_kpcd)
    .bind(k.warnings.join(","))
    .bind(k.advance)
    .bind(k.other_deduction)
    .execute(&mut *c)
    .await
    .map_err(db)?;
    Ok(())
}

pub(super) async fn bump_line(
    c: &mut SqliteConnection,
    run: i64,
    employee: i64,
) -> Result<(), AppError> {
    sqlx::query(
        "UPDATE payroll_line SET version = version + 1 WHERE run_id = ?1 AND employee_id = ?2",
    )
    .bind(run)
    .bind(employee)
    .execute(&mut *c)
    .await
    .map_err(db)?;
    Ok(())
}

async fn last_edits(
    c: &mut SqliteConnection,
    month: Month,
) -> Result<BTreeMap<String, (String, String)>, AppError> {
    let rows: Vec<(String, String, String, String, String)> = sqlx::query_as(
        "SELECT kind, subject, detail, actor, at FROM audit_event \
         WHERE kind IN ('payroll_line_saved', 'payroll_deductions_set', 'payroll_insurance_set') AND (subject = ?1 OR subject LIKE ?1 || ':%') \
           AND seq > COALESCE((SELECT MAX(seq) FROM audit_event WHERE kind = 'payroll_created' AND subject = ?1), 0) \
         ORDER BY seq",
    )
    .bind(month.to_string())
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    Ok(rows
        .into_iter()
        .filter_map(|(kind, subject, detail, actor, at)| {
            let code = if kind == "payroll_line_saved" {
                subject.split_once(':')?.1.to_owned()
            } else {
                detail.rsplit_once(' ')?.0.to_owned()
            };
            Some((code, (actor, at)))
        })
        .collect())
}

pub(super) async fn check_line_version(
    c: &mut SqliteConnection,
    run: &RunRow,
    m: &Master,
    expected: Option<i64>,
) -> Result<(), AppError> {
    let now: Option<i64> = sqlx::query_scalar(
        "SELECT version FROM payroll_line WHERE run_id = ?1 AND employee_id = ?2",
    )
    .bind(run.id)
    .bind(m.id)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    let fresh = match (now, expected) {
        (Some(v), Some(e)) => v == e,
        (Some(v), None) => v == 1,
        (None, e) => e.is_none(),
    };
    if fresh {
        return Ok(());
    }
    let who = last_edits(c, run.month).await?.remove(&m.code);
    let by = match &who {
        Some((actor, at)) => format!(" ({actor}, {})", vn_time(at)),
        None => String::new(),
    };
    Err(AppError::conflict(
        "version_conflict",
        format!(
            "Dòng lương của {} vừa được người khác sửa{by}. Tải bản mới rồi sửa tiếp.",
            m.code
        ),
    )
    .with_details(serde_json::json!({
        "version": now, "edited_by": who.as_ref().map(|w| &w.0), "edited_at": who.as_ref().map(|w| &w.1),
    })))
}

fn vn_time(at: &str) -> String {
    match s2t(at) {
        Ok(t) => {
            let t = t.to_offset(time::macros::offset!(+7));
            format!(
                "{:02}:{:02} {:02}/{:02}/{}",
                t.hour(),
                t.minute(),
                t.day(),
                u8::from(t.month()),
                t.year()
            )
        }
        Err(_) => at.to_owned(),
    }
}

pub(super) struct RunRow {
    pub(super) id: i64,
    pub(super) month: Month,
    pub(super) status: String,
    pub(super) param_from: String,
    pub(super) region: u8,
    pub(super) voucher: Option<Vec<u8>>,
    pub(super) note: String,
}

pub(super) async fn run_row(c: &mut SqliteConnection, id: i64) -> Result<RunRow, AppError> {
    let r = sqlx::query(
        "SELECT id, month, status, param_from, region, voucher_id, note FROM payroll_run WHERE id = ?1",
    )
    .bind(id)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?
    .ok_or_else(|| AppError::not_found("bảng lương"))?;
    let region: i64 = col(&r, "region")?;
    Ok(RunRow {
        id: col(&r, "id")?,
        month: month_arg(&col::<String>(&r, "month")?)?,
        status: col(&r, "status")?,
        param_from: col(&r, "param_from")?,
        region: u8::try_from(region).unwrap_or(2),
        voucher: col(&r, "voucher_id")?,
        note: col(&r, "note")?,
    })
}

pub(super) fn must_be_draft(run: &RunRow) -> Result<(), AppError> {
    if run.status != "draft" {
        return Err(AppError::conflict(
            "payroll_not_draft",
            "Bảng lương đã ghi sổ hoặc đã hủy, không sửa được.",
        ));
    }
    Ok(())
}

pub(super) async fn refresh_all(c: &mut SqliteConnection, run: &RunRow) -> Result<(), AppError> {
    let (set, region, _) = rules_for(c, run.month).await?;
    sqlx::query("UPDATE payroll_run SET param_from = ?1, region = ?2 WHERE id = ?3")
        .bind(d2s(set.effective_from))
        .bind(i64::from(region))
        .bind(run.id)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    let inputs: Vec<(i64, i64, i64, i64, i64, i64)> = sqlx::query_as(
        "SELECT employee_id, salary, taxable_other, exempt_other, advance, other_deduction FROM payroll_line WHERE run_id = ?1",
    )
    .bind(run.id)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    for (emp, salary, taxable_other, exempt_other, advance, other_deduction) in inputs {
        let mut m = master_by_id(c, emp).await?;
        month_rules(c, run.id, run.month, &mut m).await?;
        let deps = dependents_in(c, emp, run.month).await?;
        let pay = Pay {
            salary,
            taxable_other,
            exempt_other,
            advance,
            other_deduction,
        };
        let k = work(&set, region, &m, deps, &pay, run.month)?;
        put_line(c, run.id, &m, deps, &pay, &k).await?;
    }
    Ok(())
}

pub(super) const LINE_SELECT: &str = "SELECT l.*, o.code, o.name, o.tax_code, \
    COALESCE((SELECT SUM(pl.amount) FROM payroll_payment_line pl JOIN payroll_payment p ON p.id = pl.payment_id \
              WHERE p.run_id = l.run_id AND p.active = 1 AND pl.employee_id = l.employee_id), 0) AS paid \
    FROM payroll_line l JOIN employee e ON e.id = l.employee_id JOIN accounting_object o ON o.id = e.object_id";

pub(super) fn line_of(r: &SqliteRow) -> Result<PayrollLineView, AppError> {
    let flag = |n: &str| -> Result<bool, AppError> { Ok(col::<i64>(r, n)? != 0) };
    let warnings: String = col(r, "warnings")?;
    let deps: i64 = col(r, "dependents")?;
    Ok(PayrollLineView {
        employee_id: col(r, "employee_id")?,
        code: col(r, "code")?,
        name: col(r, "name")?,
        tax_code: col(r, "tax_code")?,
        group: col(r, "group_code")?,
        pit_mode: col(r, "pit_mode")?,
        insured: flag("insured")?,
        unemployment: flag("unemployment")?,
        union_member: flag("union_member")?,
        insurance_salary: col(r, "insurance_salary")?,
        dependents: u32::try_from(deps).unwrap_or(0),
        salary: col(r, "salary")?,
        taxable_other: col(r, "taxable_other")?,
        exempt_other: col(r, "exempt_other")?,
        advance: col(r, "advance")?,
        advance_balance: 0,
        other_deduction: col(r, "other_deduction")?,
        deductions: Vec::new(),
        gross: col(r, "gross")?,
        base_social: col(r, "base_social")?,
        base_unemployment: col(r, "base_unemployment")?,
        emp_bhxh: col(r, "emp_bhxh")?,
        emp_bhyt: col(r, "emp_bhyt")?,
        emp_bhtn: col(r, "emp_bhtn")?,
        union_due: col(r, "union_due")?,
        pit_income: col(r, "pit_income")?,
        deduction: col(r, "deduction")?,
        taxable: col(r, "taxable")?,
        pit: col(r, "pit")?,
        net: col(r, "net")?,
        er_bhxh: col(r, "er_bhxh")?,
        er_tnld: col(r, "er_tnld")?,
        er_bhyt: col(r, "er_bhyt")?,
        er_bhtn: col(r, "er_bhtn")?,
        er_kpcd: col(r, "er_kpcd")?,
        warnings: warnings
            .split(',')
            .filter(|w| !w.is_empty())
            .map(str::to_owned)
            .collect(),
        suggested_salary: None,
        paid: col(r, "paid")?,
        version: col(r, "version")?,
        edited_by: None,
        edited_at: None,
    })
}

pub(super) fn totals_of(lines: &[PayrollLineView]) -> PayrollTotals {
    let mut t = PayrollTotals {
        employees: u32::try_from(lines.len()).unwrap_or(0),
        ..PayrollTotals::default()
    };
    for l in lines {
        t.gross += l.gross;
        t.emp_bhxh += l.emp_bhxh;
        t.emp_bhyt += l.emp_bhyt;
        t.emp_bhtn += l.emp_bhtn;
        t.union_due += l.union_due;
        t.pit += l.pit;
        t.advance += l.advance;
        t.other_deduction += l.other_deduction;
        t.net += l.net;
        t.er_bhxh += l.er_bhxh;
        t.er_tnld += l.er_tnld;
        t.er_bhyt += l.er_bhyt;
        t.er_bhtn += l.er_bhtn;
        t.er_kpcd += l.er_kpcd;
        t.paid += l.paid;
    }
    t.cost = t.gross + t.er_bhxh + t.er_tnld + t.er_bhyt + t.er_bhtn + t.er_kpcd;
    t
}

pub(super) async fn payments_of(
    c: &mut SqliteConnection,
    run: i64,
) -> Result<Vec<PaymentView>, AppError> {
    let rows: Vec<(i64, String, String, i64, String, i64, i64)> = sqlx::query_as(
        "SELECT p.id, p.pay_date, p.account, p.total, v.voucher_no, p.active, \
                (SELECT COUNT(*) FROM payroll_payment_line pl WHERE pl.payment_id = p.id) \
         FROM payroll_payment p JOIN voucher v ON v.id = p.voucher_id WHERE p.run_id = ?1 ORDER BY p.id",
    )
    .bind(run)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    Ok(rows
        .into_iter()
        .map(
            |(id, date, account, total, voucher_no, active, n)| PaymentView {
                id,
                date,
                account,
                total,
                voucher_no,
                active: active != 0,
                employees: u32::try_from(n).unwrap_or(0),
            },
        )
        .collect())
}

pub(super) async fn advance_balances(
    c: &mut SqliteConnection,
    date: Date,
) -> Result<std::collections::HashMap<i64, i64>, AppError> {
    let rows: Vec<(i64, String, i64)> = sqlx::query_as(
        "SELECT em.id, en.posting_date, SUM(CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END) \
         FROM ledger_line l JOIN ledger_entry en ON en.id = l.entry_id JOIN account a ON a.id = l.account_id \
         JOIN employee em ON em.object_id = l.object_id \
         WHERE a.code LIKE '141%' AND en.voided = 0 GROUP BY em.id, en.posting_date ORDER BY em.id, en.posting_date",
    )
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let day = d2s(date);
    let mut run: std::collections::HashMap<i64, (i64, i64)> = std::collections::HashMap::new();
    for (id, posted, change) in rows {
        let (balance, least) = run.entry(id).or_default();
        *balance += change;
        *least = if posted <= day {
            *balance
        } else {
            (*least).min(*balance)
        };
    }
    Ok(run
        .into_iter()
        .map(|(id, (_, least))| (id, least))
        .collect())
}

pub(super) async fn review_draft(
    c: &mut SqliteConnection,
    run: &RunRow,
    lines: &mut [PayrollLineView],
) -> Result<Vec<String>, AppError> {
    let mut out = Vec::new();
    if run.status != "draft" {
        return Ok(out);
    }
    let edits = last_edits(c, run.month).await?;
    let new_contract = contract_changes(c, run.month).await?;
    let (mut differs, mut contract, mut partial, mut unpaid, mut insurance) =
        (vec![], vec![], vec![], vec![], vec![]);
    for l in lines.iter_mut() {
        if let Some((by, at)) = edits.get(&l.code) {
            l.edited_by = Some(by.clone());
            l.edited_at = Some(at.clone());
        }
        let m = master_by_id(c, l.employee_id).await?;
        let mut flag = |code: &str, list: &mut Vec<String>| {
            l.warnings.push(code.to_owned());
            list.push(l.code.clone());
        };
        if let Some(p) = attendance::pay_for(c, run.month, &m).await? {
            if (p.salary, p.taxable_other, p.exempt_other)
                != (l.salary, l.taxable_other, l.exempt_other)
            {
                flag("attendance_differs", &mut differs);
            }
            continue;
        }
        if new_contract.contains(&l.code) {
            flag("contract_changed", &mut contract);
        }
        let (total, worked) = worked_days(c, run.month, &m).await?;
        if worked < total {
            let share = i128::from(m.base_salary) * i128::from(worked) / i128::from(total);
            let suggested = i64::try_from(share).map_err(AppError::internal)?;
            if l.salary > suggested {
                if worked == 0 {
                    flag("full_unpaid_leave", &mut unpaid);
                } else {
                    flag("partial_month", &mut partial);
                }
                l.suggested_salary = Some(suggested);
            }
            let decided = l.warnings.iter().any(|w| w == INSURANCE_MANUAL);
            if l.insured && !decided && vab_domain::leave::suspends(total - worked) {
                l.warnings.push("insurance_check".to_owned());
                insurance.push(l.code.clone());
            }
        }
    }
    let missing: Vec<(String, String)> = sqlx::query_as(
        "SELECT o.code, o.name FROM employee e JOIN accounting_object o ON o.id = e.object_id \
         WHERE e.start_date <= ?1 AND (e.end_date IS NULL OR e.end_date >= ?2) \
           AND NOT EXISTS (SELECT 1 FROM payroll_line l WHERE l.run_id = ?3 AND l.employee_id = e.id) ORDER BY o.code",
    )
    .bind(d2s(run.month.last_day()))
    .bind(d2s(run.month.first_day()))
    .bind(run.id)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    if !missing.is_empty() {
        let names: Vec<String> = missing.iter().map(|(c, n)| format!("{c} {n}")).collect();
        out.push(format!(
            "{} đang làm nhưng chưa có trên bảng lương.",
            names.join(", ")
        ));
    }
    for (codes, what) in [
        (
            differs,
            "bảng công khác số trên bảng lương. Bấm Lấy chấm công để cập nhật",
        ),
        (
            contract,
            "lương hợp đồng đã đổi sau khi lấy số vào bảng lương. Kiểm lại cột Lương",
        ),
        (
            partial,
            "làm không đủ tháng, chưa có bảng công. Kiểm lại cột Lương",
        ),
        (
            unpaid,
            "nghỉ không lương cả tháng, chưa có bảng công. Kiểm lại cột Lương",
        ),
        (
            insurance,
            "không làm việc từ 14 ngày làm việc trở lên, đang tính bảo hiểm theo hồ sơ lương. Đối chiếu hồ sơ đã khai với cơ quan BHXH; bấm Bảo hiểm ở dòng để bỏ tính hoặc nhập số",
        ),
    ] {
        if !codes.is_empty() {
            out.push(format!("{}: {what}.", codes.join(", ")));
        }
    }
    Ok(out)
}

async fn contract_changes(
    c: &mut SqliteConnection,
    month: Month,
) -> Result<BTreeSet<String>, AppError> {
    let rows: Vec<(String, i64)> = sqlx::query_as(
        "SELECT subject, MAX(seq) FROM audit_event WHERE kind = 'employee_updated' AND json_valid(detail) \
           AND json_extract(detail, '$.base_salary') IS NOT NULL \
           AND seq > COALESCE((SELECT MAX(seq) FROM audit_event WHERE kind = 'payroll_created' AND subject = ?1), 0) \
         GROUP BY subject",
    )
    .bind(month.to_string())
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    if rows.is_empty() {
        return Ok(BTreeSet::new());
    }
    let taken: BTreeMap<String, i64> = sqlx::query_as::<_, (String, i64)>(
        "SELECT subject, MAX(seq) FROM audit_event WHERE kind = 'payroll_line_saved' AND subject LIKE ?1 || ':%' \
         GROUP BY subject",
    )
    .bind(month.to_string())
    .fetch_all(&mut *c)
    .await
    .map_err(db)?
    .into_iter()
    .filter_map(|(s, seq)| Some((s.split_once(':')?.1.to_owned(), seq)))
    .collect();
    Ok(rows
        .into_iter()
        .filter(|(code, seq)| taken.get(code).is_none_or(|t| seq > t))
        .map(|(code, _)| code)
        .collect())
}

async fn worked_days(
    c: &mut SqliteConnection,
    month: Month,
    m: &Master,
) -> Result<(u32, u32), AppError> {
    let (first, last) = (month.first_day(), month.last_day());
    let from = s2d(&m.start)?.max(first);
    let to = match &m.end {
        Some(e) => s2d(e)?.min(last),
        None => last,
    };
    let leaves: Vec<(String, String)> = sqlx::query_as(
        "SELECT from_date, to_date FROM employee_leave WHERE employee_id = ?1 AND kind = 'unpaid' \
           AND from_date <= ?3 AND to_date >= ?2",
    )
    .bind(m.id)
    .bind(d2s(from))
    .bind(d2s(to))
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut worked = working_days_in(from, to, month);
    for (f, t) in leaves {
        worked =
            worked.saturating_sub(working_days_in(s2d(&f)?.max(from), s2d(&t)?.min(to), month));
    }
    Ok((working_days_in(first, last, month), worked))
}

pub(super) async fn mark_advances(
    c: &mut SqliteConnection,
    run: &RunRow,
    lines: &mut [PayrollLineView],
) -> Result<(), AppError> {
    if run.status != "draft" {
        return Ok(());
    }
    let balances = advance_balances(c, run.month.last_day()).await?;
    for l in lines.iter_mut() {
        l.advance_balance = balances.get(&l.employee_id).copied().unwrap_or(0);
        if l.advance > l.advance_balance && !l.warnings.iter().any(|w| w == "advance_over_balance")
        {
            l.warnings.push("advance_over_balance".to_owned());
        }
    }
    Ok(())
}

pub(super) const DEDUCTION_KINDS: [(&str, &str, &str, bool); 4] = [
    ("compensation", "1388", "Bồi thường vật chất", true),
    ("overpaid", "1388", "Thu hồi lương trả thừa", true),
    ("fine", "711", "Phạt vi phạm kỷ luật lao động", false),
    ("other", "3388", "Khấu trừ khác", true),
];

pub(super) fn deduction_kind(kind: &str) -> Option<(&'static str, &'static str, bool)> {
    DEDUCTION_KINDS
        .iter()
        .find(|k| k.0 == kind)
        .map(|k| (k.1, k.2, k.3))
}

pub(super) async fn deductions_of(
    c: &mut SqliteConnection,
    run: i64,
) -> Result<Vec<(i64, DeductionInput)>, AppError> {
    let rows: Vec<(i64, String, i64, String)> = sqlx::query_as(
        "SELECT employee_id, kind, amount, note FROM payroll_deduction WHERE run_id = ?1 ORDER BY id",
    )
    .bind(run)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    Ok(rows
        .into_iter()
        .map(|(employee, kind, amount, note)| (employee, DeductionInput { kind, amount, note }))
        .collect())
}

pub(super) async fn load_deductions(
    c: &mut SqliteConnection,
    run: i64,
    lines: &mut [PayrollLineView],
) -> Result<(), AppError> {
    for (employee, d) in deductions_of(c, run).await? {
        if let Some(l) = lines.iter_mut().find(|l| l.employee_id == employee) {
            l.deductions.push(d);
        }
    }
    Ok(())
}

pub(super) async fn run_view(
    c: &mut SqliteConnection,
    id: i64,
) -> Result<PayrollRunView, AppError> {
    let run = run_row(c, id).await?;
    let rows = sqlx::query(crate::sqlsafe::sql(&[
        LINE_SELECT,
        " WHERE l.run_id = ?1 ORDER BY o.code",
    ]))
    .bind(id)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut lines = rows.iter().map(line_of).collect::<Result<Vec<_>, _>>()?;
    mark_advances(c, &run, &mut lines).await?;
    let warnings = review_draft(c, &run, &mut lines).await?;
    load_deductions(c, run.id, &mut lines).await?;
    let voucher_no: Option<String> = match &run.voucher {
        Some(v) => sqlx::query_scalar("SELECT voucher_no FROM voucher WHERE id = ?1")
            .bind(v)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?,
        None => None,
    };
    Ok(PayrollRunView {
        id: run.id,
        month: run.month.to_string(),
        status: run.status,
        param_from: run.param_from,
        region: run.region,
        voucher_no,
        note: run.note,
        totals: totals_of(&lines),
        lines,
        payments: payments_of(c, id).await?,
        warnings,
    })
}

pub(super) fn object_id(b: &[u8]) -> Result<ObjectId, AppError> {
    Ok(ObjectId::from_uuid(uuid_of(b)?))
}

pub(super) fn pair(
    debit: &str,
    credit: &str,
    amount: i64,
    memo: &str,
    debit_object: Option<ObjectId>,
    credit_object: Option<ObjectId>,
) -> VoucherLineInput {
    VoucherLineInput {
        debit_code: Some(debit.to_owned()),
        credit_code: Some(credit.to_owned()),
        amount: Some(amount),
        memo: memo.to_owned(),
        debit_object,
        credit_object,
        ..Default::default()
    }
}

pub(crate) async fn add_employee_in_tx(
    c: &mut SqliteConnection,
    actor: &Actor,
    input: &EmployeeInput,
) -> Result<EmployeeView, AppError> {
    let code = clean_code(&input.code, "nhân viên")?;
    let f = employee_fields(input)?;
    let found: Option<(Vec<u8>, String)> =
        sqlx::query_as("SELECT id, kind FROM accounting_object WHERE code = ?1")
            .bind(&code)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
    let object = match found {
        Some((id, kind)) => {
            if kind != "employee" {
                return Err(AppError::conflict(
                    "object_exists",
                    format!("Mã {code} đã dùng cho đối tượng không phải nhân viên."),
                ));
            }
            let used: i64 =
                sqlx::query_scalar("SELECT COUNT(*) FROM employee WHERE object_id = ?1")
                    .bind(&id)
                    .fetch_one(&mut *c)
                    .await
                    .map_err(db)?;
            if used > 0 {
                return Err(AppError::conflict(
                    "code_exists",
                    format!("Mã nhân viên {code} đã có."),
                ));
            }
            id
        }
        None => {
            let id = ObjectId::new().blob();
            sqlx::query(
                "INSERT INTO accounting_object (id, code, name, kind, tax_code, address, active) \
                 VALUES (?1,?2,?3,'employee',?4,'',1)",
            )
            .bind(&id)
            .bind(&code)
            .bind(input.name.trim())
            .bind(&input.tax_code)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            sqlx::query(
                "INSERT INTO object_role (object_id, role, active) VALUES (?1,'employee',1)",
            )
            .bind(&id)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            id
        }
    };
    let id = sqlx::query(
        "INSERT INTO employee (object_id, group_code, pit_mode, insured, unemployment, union_member, base_salary, \
         insurance_salary, start_date, end_date, note, created_by, created_at, id_number, bhxh_no) \
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15)",
    )
    .bind(&object)
    .bind(&f.group)
    .bind(&f.pit_mode)
    .bind(i64::from(f.insured))
    .bind(i64::from(f.unemployment))
    .bind(i64::from(f.union_member))
    .bind(f.base_salary)
    .bind(f.insurance_salary)
    .bind(d2s(input.start_date))
    .bind(input.end_date.map(d2s))
    .bind(input.note.trim())
    .bind(&actor.username)
    .bind(t2s(now()))
    .bind(&f.id_number)
    .bind(&f.bhxh_no)
    .execute(&mut *c)
    .await
    .map_err(db)?
    .last_insert_rowid();
    audit::append(c, &actor.username, "employee_added", &code, "").await?;
    let m = master_by_id(c, id).await?;
    m.view(0)
}
