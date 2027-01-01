use super::*;
use vab_domain::leave::{KINDS, kind_label, suspends, working_days_in};

struct Rec {
    kind: String,
    from: Date,
    to: Date,
}

async fn recs_of(c: &mut SqliteConnection, employee: i64) -> Result<Vec<Rec>, AppError> {
    let rows: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT kind, from_date, to_date FROM employee_leave WHERE employee_id = ?1 ORDER BY from_date, id",
    )
    .bind(employee)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    rows.into_iter()
        .map(|(kind, f, t)| {
            Ok(Rec {
                kind,
                from: s2d(&f)?,
                to: s2d(&t)?,
            })
        })
        .collect()
}

fn per_kind(recs: &[Rec], month: Month) -> Vec<(&'static str, u32)> {
    KINDS
        .iter()
        .map(|k| {
            (
                *k,
                recs.iter()
                    .filter(|r| r.kind == *k)
                    .map(|r| working_days_in(r.from, r.to, month))
                    .sum(),
            )
        })
        .collect()
}

pub(super) async fn suspension(
    c: &mut SqliteConnection,
    employee: i64,
    month: Month,
) -> Result<Option<&'static str>, AppError> {
    let by = per_kind(&recs_of(c, employee).await?, month);
    let total: u32 = by.iter().map(|x| x.1).sum();
    if !suspends(total) {
        return Ok(None);
    }
    let mut top = by[0];
    for x in &by[1..] {
        if x.1 > top.1 {
            top = *x;
        }
    }
    Ok(Some(top.0))
}

pub(super) async fn apply(
    c: &mut SqliteConnection,
    month: Month,
    m: &mut Master,
) -> Result<(), AppError> {
    if !m.insured {
        return Ok(());
    }
    if let Some(kind) = suspension(c, m.id, month).await? {
        m.insured = false;
        m.unemployment = false;
        m.suspended = Some(kind);
    }
    Ok(())
}

type Raw = (
    i64,
    i64,
    String,
    String,
    String,
    String,
    String,
    String,
    String,
    i64,
);

const SELECT: &str = "SELECT g.id, g.employee_id, o.code, o.name, g.kind, g.from_date, g.to_date, g.note, g.created_by, \
    e.insured FROM employee_leave g JOIN employee e ON e.id = g.employee_id \
    JOIN accounting_object o ON o.id = e.object_id";

async fn view_of(c: &mut SqliteConnection, raw: Raw) -> Result<LeaveView, AppError> {
    let (id, employee_id, code, name, kind, from, to, note, created_by, insured) = raw;
    let (from_d, to_d) = (s2d(&from)?, s2d(&to)?);
    let recs = recs_of(c, employee_id).await?;
    let mut months = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let (first, last) = (Month::of(from_d), Month::of(to_d));
    let mut month = first;
    loop {
        let own = working_days_in(from_d, to_d, month);
        let total: u32 = per_kind(&recs, month).iter().map(|x| x.1).sum();
        let suspended = suspends(total);
        let line: Option<(String, Option<i64>, Option<String>)> = sqlx::query_as(
            "SELECT r.status, l.insured, l.warnings FROM payroll_run r \
             LEFT JOIN payroll_line l ON l.run_id = r.id AND l.employee_id = ?2 \
             WHERE r.month = ?1 AND r.status <> 'cancelled'",
        )
        .bind(month.to_string())
        .bind(employee_id)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?;
        let decided = line.as_ref().is_some_and(|(_, _, w)| {
            w.as_deref()
                .is_some_and(|w| w.split(',').any(|x| x == INSURANCE_MANUAL))
        });
        let applied = line.as_ref().and_then(|(_, i, w)| {
            i.map(|i| i == 0 && w.as_deref().is_some_and(|w| w.contains("suspended_")))
        });
        if let (Some(a), Some((status, _, _))) = (applied, &line)
            && !decided
            && a != (suspended && insured != 0)
        {
            let w = if status == "draft" {
                "run_out_of_date"
            } else {
                "posted_run_differs"
            };
            if !warnings.iter().any(|x| x == w) {
                warnings.push(w.to_owned());
            }
        }
        months.push(LeaveMonthView {
            month: month.to_string(),
            working_days: own,
            total_days: total,
            suspended,
            run_status: line.map(|l| l.0),
            applied,
        });
        if month == last {
            break;
        }
        month = month.plus(1);
    }
    Ok(LeaveView {
        id,
        employee_id,
        code,
        name,
        kind_label: kind_label(&kind).to_owned(),
        kind,
        from_date: from,
        to_date: to,
        note,
        created_by,
        months,
        warnings,
    })
}

async fn raw_by_id(c: &mut SqliteConnection, id: i64) -> Result<Raw, AppError> {
    sqlx::query_as(crate::sqlsafe::sql(&[SELECT, " WHERE g.id = ?1"]))
        .bind(id)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?
        .ok_or_else(|| AppError::not_found("đợt nghỉ"))
}

fn check_leave(input: &LeaveInput) -> Result<(&str, &str), AppError> {
    let kind = input.kind.trim();
    if !KINDS.contains(&kind) {
        return Err(bad(
            "Loại nghỉ phải là maternity (thai sản), sick (ốm đau) hoặc unpaid (nghỉ không lương).",
        ));
    }
    if input.to_date < input.from_date {
        return Err(bad("Ngày kết thúc nghỉ không được trước ngày bắt đầu."));
    }
    if (input.to_date - input.from_date).whole_days() > 1100 {
        return Err(bad("Một đợt nghỉ dài tối đa 1100 ngày."));
    }
    let note = input.note.trim();
    if note.chars().count() > 200 {
        return Err(bad("Ghi chú tối đa 200 ký tự."));
    }
    Ok((kind, note))
}

async fn insert_leave(
    c: &mut SqliteConnection,
    actor: &Actor,
    input: &LeaveInput,
    kind: &str,
    note: &str,
) -> Result<i64, AppError> {
    let m = master_by_id(c, input.employee_id).await?;
    if input.from_date < s2d(&m.start)? {
        return Err(bad(format!(
            "{} ({}) vào làm từ {}; không ghi nghỉ trước ngày đó.",
            m.code, m.name, m.start
        )));
    }
    let clash: Option<(String, String)> = sqlx::query_as(
        "SELECT from_date, to_date FROM employee_leave \
         WHERE employee_id = ?1 AND from_date <= ?3 AND to_date >= ?2 LIMIT 1",
    )
    .bind(input.employee_id)
    .bind(d2s(input.from_date))
    .bind(d2s(input.to_date))
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    if let Some((f, t)) = clash {
        return Err(AppError::conflict(
            "leave_overlap",
            format!(
                "{} ({}) đã có đợt nghỉ từ {f} đến {t} trùng thời gian này.",
                m.code, m.name
            ),
        ));
    }
    let id = sqlx::query(
        "INSERT INTO employee_leave (employee_id, kind, from_date, to_date, note, created_by, created_at) \
         VALUES (?1,?2,?3,?4,?5,?6,?7)",
    )
    .bind(input.employee_id)
    .bind(kind)
    .bind(d2s(input.from_date))
    .bind(d2s(input.to_date))
    .bind(note)
    .bind(&actor.username)
    .bind(t2s(now()))
    .execute(&mut *c)
    .await
    .map_err(db)?
    .last_insert_rowid();
    audit::append(
        c,
        &actor.username,
        "leave_added",
        &m.code,
        &format!("{kind} {}..{}", d2s(input.from_date), d2s(input.to_date)),
    )
    .await?;
    Ok(id)
}

impl Db {
    pub(crate) async fn list_leaves(
        &self,
        _actor: &Actor,
        employee: Option<i64>,
        month: Option<&str>,
    ) -> Result<Vec<LeaveView>, AppError> {
        let month = month.map(month_arg).transpose()?;
        let mut r = self.read().await?;
        let raws: Vec<Raw> = sqlx::query_as(crate::sqlsafe::sql(&[SELECT, " WHERE (?1 IS NULL OR g.employee_id = ?1) AND (?2 IS NULL OR (g.from_date <= ?3 AND g.to_date >= ?2)) \
             ORDER BY g.from_date DESC, g.id DESC"]))
        .bind(employee)
        .bind(month.map(|m| d2s(m.first_day())))
        .bind(month.map(|m| d2s(m.last_day())))
        .fetch_all(&mut *r)
        .await
        .map_err(db)?;
        let mut out = Vec::new();
        for raw in raws {
            out.push(view_of(&mut r, raw).await?);
        }
        Ok(out)
    }

    pub(crate) async fn add_leave(
        &self,
        actor: &Actor,
        input: &LeaveInput,
    ) -> Result<LeaveView, AppError> {
        let (kind, note) = check_leave(input)?;
        in_tx!(self, |tx| {
            let c = tx.c();
            let id = insert_leave(c, actor, input, kind, note).await?;
            let raw = raw_by_id(c, id).await?;
            view_of(c, raw).await
        })
    }

    pub(crate) async fn leaves_import(
        &self,
        actor: &Actor,
        rows: &[LeaveImportRow],
    ) -> Result<usize, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            for r in rows {
                let at = |mut e: AppError| {
                    e.message_vi = format!("Dòng {}: {}", r.row, e.message_vi);
                    e
                };
                let m = master_by_code(c, &r.employee_code).await.map_err(at)?;
                let input = LeaveInput {
                    employee_id: m.id,
                    ..r.leave.clone()
                };
                let (kind, note) = check_leave(&input).map_err(at)?;
                insert_leave(c, actor, &input, kind, note)
                    .await
                    .map_err(at)?;
            }
            Ok::<usize, AppError>(rows.len())
        })
    }

    pub(crate) async fn delete_leave(&self, actor: &Actor, id: i64) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let raw = raw_by_id(c, id).await?;
            sqlx::query("DELETE FROM employee_leave WHERE id = ?1")
                .bind(id)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "leave_deleted",
                &raw.2,
                &format!("{} {}..{}", raw.4, raw.5, raw.6),
            )
            .await?;
            Ok::<(), AppError>(())
        })
    }
}
