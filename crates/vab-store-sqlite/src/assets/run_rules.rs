use super::*;

pub(super) fn id_bytes(v: VoucherId) -> Vec<u8> {
    v.as_uuid().as_bytes().to_vec()
}

pub(super) fn month_arg(s: &str) -> Result<Month, AppError> {
    Month::parse(s).ok_or_else(|| bad("Tháng phải có dạng yyyy-MM."))
}

pub(super) struct Entry {
    pub(super) card: Card,
    pub(super) month: Month,
    pub(super) expense: String,
    pub(super) amount: i64,
}

#[derive(Default)]
pub(super) struct RunPlan {
    pub(super) entries: Vec<Entry>,
    pub(super) warnings: Vec<String>,
    pub(super) late: i64,
}

type Transfers = HashMap<i64, Vec<(Month, String, String)>>;

async fn transfers(c: &mut SqliteConnection) -> Result<Transfers, AppError> {
    let rows: Vec<(i64, String, String, String)> = sqlx::query_as(
        "SELECT asset_id, effective_month, from_account, to_account FROM asset_transfer ORDER BY id",
    )
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut out = Transfers::new();
    for (id, m, from, to) in rows {
        out.entry(id).or_default().push((month_of(&m)?, from, to));
    }
    Ok(out)
}

fn expense_in(all: &Transfers, card: &Card, month: Month) -> String {
    let Some(list) = all.get(&card.id) else {
        return card.expense_account.clone();
    };
    list.iter()
        .rev()
        .find(|t| t.0 <= month)
        .map(|t| t.2.clone())
        .or_else(|| list.first().map(|t| t.1.clone()))
        .unwrap_or_else(|| card.expense_account.clone())
}

pub(super) async fn month_open(c: &mut SqliteConnection, month: Month) -> Result<bool, AppError> {
    let day = month.last_day();
    Ok(match crate::posting::context_for(c, day, None).await {
        Ok(ctx) => vab_domain::posting::check_period(&ctx, day).is_ok(),
        Err(e) if e.kind == vab_app::ErrorKind::Internal => return Err(e),
        Err(_) => false,
    })
}

fn month_list(months: &[Month]) -> String {
    const SHOWN: usize = 6;
    let mut s = months
        .iter()
        .take(SHOWN)
        .map(|m| vn_month(*m))
        .collect::<Vec<_>>()
        .join(", ");
    if months.len() > SHOWN {
        s.push_str(&format!(" và {} tháng nữa", months.len() - SHOWN));
    }
    s
}

pub(super) async fn plan_run(
    c: &mut SqliteConnection,
    month: Month,
    catch_up: bool,
) -> Result<RunPlan, AppError> {
    let rows = sqlx::query(crate::sqlsafe::sql(&[SELECT, " ORDER BY code"]))
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
    let mut done: HashMap<i64, BTreeSet<Month>> = HashMap::new();
    let mut booked: HashMap<i64, i64> = HashMap::new();
    let mut ever: BTreeSet<Month> = BTreeSet::new();
    for (id, m, amount) in sqlx::query_as::<_, (i64, String, i64)>(
        "SELECT asset_id, month, amount FROM asset_run WHERE month <= ?1",
    )
    .bind(month.to_string())
    .fetch_all(&mut *c)
    .await
    .map_err(db)?
    {
        let m = month_of(&m)?;
        done.entry(id).or_default().insert(m);
        ever.insert(m);
        if m < month {
            *booked.entry(id).or_default() += amount;
        }
    }
    let outputs: HashMap<i64, i64> = sqlx::query_as::<_, (i64, i64)>(
        "SELECT asset_id, units FROM asset_output WHERE month = ?1",
    )
    .bind(month.to_string())
    .fetch_all(&mut *c)
    .await
    .map_err(db)?
    .into_iter()
    .collect();
    let moved = transfers(c).await?;
    let none = BTreeSet::new();
    let mut open: BTreeMap<Month, bool> = BTreeMap::new();
    let mut plan = RunPlan::default();
    let mut skipped: Vec<(String, Vec<Month>)> = Vec::new();
    for card in cards_of(c, &rows).await? {
        if let Some(d) = &card.disposed_on
            && Month::of(s2d(d)?) <= month
        {
            continue;
        }
        let have = done.get(&card.id).unwrap_or(&none);
        if card.method == "units" {
            if month < card.first || have.contains(&month) {
                continue;
            }
            let Some(units) = outputs.get(&card.id) else {
                continue;
            };
            let acc = card.before + booked.get(&card.id).copied().unwrap_or(0);
            let amount = card.units_amount(acc, *units);
            if amount > 0 {
                plan.entries.push(Entry {
                    expense: expense_in(&moved, &card, month),
                    card,
                    month,
                    amount,
                });
            }
            continue;
        }
        let Some(amount) = card.amount_in(month) else {
            continue;
        };
        if amount == 0 || have.contains(&month) {
            continue;
        }
        let before = i64::try_from(have.len()).unwrap_or(i64::MAX);
        let mut missing: Vec<(Month, i64)> = Vec::new();
        if before < card.due_before(month) {
            let mut m = card.first;
            while m < month {
                let due = card.amount_in(m).unwrap_or(0);
                if due != 0 && !have.contains(&m) {
                    missing.push((m, due));
                }
                m = m.plus(1);
            }
        }
        if !missing.is_empty() {
            let mut still_open = Vec::new();
            for (m, _) in &missing {
                let ok = match open.get(m) {
                    Some(x) => *x,
                    None => {
                        let x = month_open(c, *m).await?;
                        open.insert(*m, x);
                        x
                    }
                };
                if ok {
                    still_open.push(*m);
                }
            }
            let months: Vec<Month> = missing.iter().map(|x| x.0).collect();
            let late: i64 = missing.iter().map(|x| x.1).sum();
            if !still_open.is_empty() {
                if still_open.iter().any(|m| !ever.contains(m)) {
                    skipped.push((card.code.clone(), still_open.clone()));
                }
                plan.warnings.push(format!(
                    "Thẻ {} {} còn thiếu tháng {}, chưa chạy trong lần này. Hãy chạy tháng {} trước.",
                    card.code,
                    card.name,
                    month_list(&months),
                    month_list(&still_open)
                ));
                continue;
            }
            plan.late += late;
            if !catch_up {
                plan.warnings.push(format!(
                    "Thẻ {} {} còn thiếu tháng {} thuộc kỳ đã khóa, chưa chạy trong lần này. Chọn ghi bù để đưa {} của các tháng đó vào tháng {}.",
                    card.code,
                    card.name,
                    month_list(&months),
                    money(late),
                    vn_month(month)
                ));
                continue;
            }
            for (m, due) in missing {
                plan.entries.push(Entry {
                    expense: expense_in(&moved, &card, m),
                    card: card.clone(),
                    month: m,
                    amount: due,
                });
            }
        }
        plan.entries.push(Entry {
            expense: expense_in(&moved, &card, month),
            card,
            month,
            amount,
        });
    }
    if let Some((code, months)) = skipped.first() {
        return Err(AppError::conflict(
            "run_gap",
            format!(
                "Tài sản {code} chưa được chạy đủ các tháng trước {}: còn thiếu tháng {}. Hãy chạy theo thứ tự từng tháng.",
                vn_month(month),
                month_list(months)
            ),
        ));
    }
    Ok(plan)
}

pub(super) fn run_view(month: Month, plan: &RunPlan, vouchers: Vec<String>) -> AssetRunView {
    AssetRunView {
        month: month.to_string(),
        date: d2s(month.last_day()),
        total: plan.entries.iter().map(|e| e.amount).sum(),
        lines: plan
            .entries
            .iter()
            .map(|e| AssetRunLine {
                code: e.card.code.clone(),
                name: if e.month == month {
                    e.card.name.clone()
                } else {
                    format!("{} (ghi bù tháng {})", e.card.name, vn_month(e.month))
                },
                kind: e.card.kind.clone(),
                expense_account: e.expense.clone(),
                credit_account: e.card.credit_account.clone(),
                amount: e.amount,
            })
            .collect(),
        vouchers,
        warnings: plan.warnings.clone(),
        catch_up: plan.late,
    }
}
