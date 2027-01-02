use crate::codec::*;
use crate::db;
use std::collections::HashMap;
use time::{Date, Duration};
use vab_app::AppError;
use vab_domain::aging::DueItem;

pub(crate) struct Terms {
    object: HashMap<String, i64>,
}

impl Terms {
    pub(crate) fn days(&self, code: &str) -> i64 {
        self.object.get(code).copied().unwrap_or(0)
    }
}

fn num(v: Option<&serde_json::Value>) -> Option<i64> {
    match v? {
        serde_json::Value::Number(n) => n.as_i64(),
        serde_json::Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
    .filter(|d| (0..=3650).contains(d))
}

fn parse(data: &str) -> serde_json::Map<String, serde_json::Value> {
    serde_json::from_str(data).unwrap_or_default()
}

pub(crate) async fn terms(r: &mut sqlx::SqliteConnection) -> Result<Terms, AppError> {
    let lists = sqlx::query(
        "SELECT code, data FROM catalog_list WHERE list = 'payment_term' AND active = 1",
    )
    .fetch_all(&mut *r)
    .await
    .map_err(db)?;
    let mut term_days: HashMap<String, i64> = HashMap::new();
    for x in &lists {
        let code: String = col(x, "code")?;
        let data: String = col(x, "data")?;
        if let Some(d) = num(parse(&data).get("days")) {
            term_days.insert(code.to_lowercase(), d);
        }
    }
    let ext = sqlx::query("SELECT key, data FROM catalog_ext WHERE kind = 'object'")
        .fetch_all(&mut *r)
        .await
        .map_err(db)?;
    let mut object = HashMap::new();
    for x in &ext {
        let key: String = col(x, "key")?;
        let data: String = col(x, "data")?;
        let m = parse(&data);
        let days = num(m.get("due_days")).or_else(|| {
            m.get("payment_term")
                .and_then(|v| v.as_str())
                .and_then(|t| term_days.get(&t.trim().to_lowercase()).copied())
        });
        if let Some(d) = days {
            object.insert(key, d);
        }
    }
    Ok(Terms { object })
}

pub(crate) async fn term_days_of(
    r: &mut sqlx::SqliteConnection,
    code: &str,
) -> Result<i64, AppError> {
    Ok(terms(r).await?.days(code))
}

pub(super) type OpeningInvoice = (Date, Option<Date>, i64);

pub(super) async fn opening_invoices(
    r: &mut sqlx::SqliteConnection,
    pattern: &str,
) -> Result<HashMap<String, Vec<OpeningInvoice>>, AppError> {
    let rows = sqlx::query(
        "SELECT object_code, invoice_date, due_date, amount FROM opening_invoice WHERE account LIKE ?1 ORDER BY invoice_date, id",
    )
    .bind(pattern)
    .fetch_all(&mut *r)
    .await
    .map_err(db)?;
    let mut out: HashMap<String, Vec<OpeningInvoice>> = HashMap::new();
    for x in &rows {
        let code: String = col(x, "object_code")?;
        let d: String = col(x, "invoice_date")?;
        let due: String = col(x, "due_date")?;
        let amount: i64 = col(x, "amount")?;
        let due = if due.trim().is_empty() {
            None
        } else {
            Some(s2d(&due)?)
        };
        out.entry(code).or_default().push((s2d(&d)?, due, amount));
    }
    Ok(out)
}

pub(super) fn items(
    moves: &[(Date, bool, i64, Option<Date>)],
    invoices: Option<&[OpeningInvoice]>,
    days: i64,
) -> Vec<DueItem> {
    let plus = |d: Date| d.checked_add(Duration::days(days)).unwrap_or(d);
    let mut out: Vec<DueItem> = Vec::new();
    match invoices.filter(|v| !v.is_empty()) {
        Some(inv) => {
            let opening: i64 = moves.iter().filter(|m| m.1).map(|m| m.2).sum();
            let first = moves.iter().find(|m| m.1).map(|m| m.0);
            for (d, due, amount) in inv {
                out.push(DueItem {
                    date: *d,
                    due: due.unwrap_or_else(|| plus(*d)),
                    amount: *amount,
                });
            }
            let rest = opening - inv.iter().map(|i| i.2).sum::<i64>();
            if rest != 0 {
                let d = first.unwrap_or_else(|| inv[0].0);
                out.push(DueItem {
                    date: d,
                    due: plus(d),
                    amount: rest,
                });
            }
            out.extend(moves.iter().filter(|m| !m.1).map(|m| DueItem {
                date: m.0,
                due: m.3.unwrap_or_else(|| plus(m.0)),
                amount: m.2,
            }));
        }
        None => out.extend(moves.iter().map(|m| DueItem {
            date: m.0,
            due: m.3.unwrap_or_else(|| plus(m.0)),
            amount: m.2,
        })),
    }
    out.sort_by_key(|i| i.date);
    out
}
