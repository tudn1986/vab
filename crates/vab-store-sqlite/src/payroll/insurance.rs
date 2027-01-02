use super::*;
use std::collections::BTreeMap;
use vab_domain::leave::{KINDS, kind_label};

#[derive(Clone, Copy)]
struct Part {
    insured: bool,
    unemployment: bool,
    salary: i64,
    base: i64,
    suspended: Option<&'static str>,
}

type Lines = BTreeMap<i64, Part>;

async fn live_run(
    c: &mut SqliteConnection,
    month: Month,
) -> Result<Option<(i64, String)>, AppError> {
    sqlx::query_as("SELECT id, status FROM payroll_run WHERE month = ?1 AND status <> 'cancelled'")
        .bind(month.to_string())
        .fetch_optional(&mut *c)
        .await
        .map_err(db)
}

async fn lines_of(c: &mut SqliteConnection, run: i64) -> Result<Lines, AppError> {
    let rows: Vec<(i64, i64, i64, i64, i64, String)> = sqlx::query_as(
        "SELECT employee_id, insured, unemployment, insurance_salary, base_social, warnings FROM payroll_line \
         WHERE run_id = ?1",
    )
    .bind(run)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    Ok(rows
        .into_iter()
        .map(|(e, i, u, s, b, w)| {
            (
                e,
                Part {
                    insured: i != 0,
                    unemployment: u != 0,
                    salary: s,
                    base: b,
                    suspended: KINDS
                        .iter()
                        .copied()
                        .find(|k| w.split(',').any(|x| x == format!("suspended_{k}"))),
                },
            )
        })
        .collect())
}

pub(super) async fn changes(
    c: &mut SqliteConnection,
    month: Month,
) -> Result<InsuranceChangeView, AppError> {
    let previous = month.plus(-1);
    let Some((cur_id, cur_status)) = live_run(c, month).await? else {
        return Err(AppError::conflict(
            "no_payroll_run",
            format!("Chưa có bảng lương tháng {}.", vn_month(month)),
        ));
    };
    let prev = live_run(c, previous).await?;
    let now_lines = lines_of(c, cur_id).await?;
    let before_lines = match &prev {
        Some((id, _)) => lines_of(c, *id).await?,
        None => Lines::new(),
    };
    let people: Vec<(i64, String, String, String, String, Option<String>)> = sqlx::query_as(
        "SELECT e.id, o.code, o.name, e.bhxh_no, e.id_number, e.end_date FROM employee e \
         JOIN accounting_object o ON o.id = e.object_id",
    )
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let last_day = d2s(month.last_day());
    let mut rows = Vec::new();
    for (id, code, name, bhxh_no, id_number, end) in people {
        let was = before_lines.get(&id).copied().filter(|p| p.insured);
        let is = now_lines.get(&id).copied().filter(|p| p.insured);
        let (kind, reason) = match (was, is) {
            (None, Some(_)) => {
                let why = match before_lines.get(&id).and_then(|p| p.suspended) {
                    Some(k) => format!("Đi làm lại sau {}", kind_label(k).to_lowercase()),
                    None => "Mới tham gia".to_owned(),
                };
                ("increase", why)
            }
            (Some(_), None) => {
                let leave = now_lines.get(&id).and_then(|p| p.suspended);
                let why = if end.as_deref().is_some_and(|e| e <= last_day.as_str()) {
                    "Nghỉ việc".to_owned()
                } else if let Some(k) = leave {
                    format!(
                        "{} từ {} ngày làm việc trở lên trong tháng",
                        kind_label(k),
                        vab_domain::leave::SUSPEND_DAYS
                    )
                } else if !now_lines.contains_key(&id) {
                    "Không có trong bảng lương tháng này".to_owned()
                } else {
                    "Thôi đóng bảo hiểm".to_owned()
                };
                ("decrease", why)
            }
            (Some(a), Some(b)) => {
                let mut why = Vec::new();
                if a.salary != b.salary {
                    why.push("Đổi mức lương đóng");
                }
                if a.unemployment != b.unemployment {
                    why.push("Đổi diện đóng BHTN");
                }
                if why.is_empty() {
                    continue;
                }
                ("adjust", why.join(", "))
            }
            (None, None) => continue,
        };
        let from = was.unwrap_or(Part {
            insured: false,
            unemployment: false,
            salary: 0,
            base: 0,
            suspended: None,
        });
        let to = is.unwrap_or(from);
        rows.push(InsuranceChangeRow {
            employee_id: id,
            code,
            name,
            warnings: if bhxh_no.is_empty() {
                vec!["missing_bhxh_no".to_owned()]
            } else {
                vec![]
            },
            bhxh_no,
            id_number,
            kind: kind.to_owned(),
            from_salary: if was.is_some() { from.salary } else { 0 },
            to_salary: if is.is_some() { to.salary } else { 0 },
            from_unemployment: was.is_some() && from.unemployment,
            to_unemployment: is.is_some() && to.unemployment,
            reason,
        });
    }
    let rank = |k: &str| match k {
        "increase" => 0,
        "adjust" => 1,
        _ => 2,
    };
    rows.sort_by(|a, b| {
        rank(&a.kind)
            .cmp(&rank(&b.kind))
            .then_with(|| a.code.cmp(&b.code))
    });
    let count = |k: &str| u32::try_from(rows.iter().filter(|r| r.kind == k).count()).unwrap_or(0);
    let fund = |l: &Lines| -> (u32, i64) {
        let v: Vec<&Part> = l.values().filter(|p| p.insured).collect();
        (
            u32::try_from(v.len()).unwrap_or(0),
            v.iter().map(|p| p.base).sum(),
        )
    };
    let (insured_before, fund_before) = fund(&before_lines);
    let (insured_after, fund_after) = fund(&now_lines);
    Ok(InsuranceChangeView {
        month: month.to_string(),
        previous_month: previous.to_string(),
        run_status: cur_status,
        previous_status: prev.map(|p| p.1),
        warnings: if before_lines.is_empty() {
            vec!["no_previous_run".to_owned()]
        } else {
            vec![]
        },
        summary: InsuranceChangeSummary {
            increase: count("increase"),
            decrease: count("decrease"),
            adjust: count("adjust"),
            insured_before,
            insured_after,
            fund_before,
            fund_after,
        },
        rows,
    })
}

impl Db {
    pub(crate) async fn insurance_changes(
        &self,
        _actor: &Actor,
        month: &str,
    ) -> Result<InsuranceChangeView, AppError> {
        let month = month_arg(month)?;
        let mut r = self.read().await?;
        changes(&mut r, month).await
    }
}
