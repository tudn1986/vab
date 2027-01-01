use crate::codec::*;
use crate::db;
use rust_decimal::Decimal;
use sqlx::SqliteConnection;
use sqlx::sqlite::SqliteRow;
use std::collections::HashMap;
use std::str::FromStr;
use time::Date;
use vab_app::AppError;
use vab_domain::posting::{AccountInfo, BookBalance, BookKey, PostingContext, VoucherTypeRule};
use vab_domain::tax::{TaxRules, VatRate};
use vab_domain::*;

pub(crate) fn row_account(r: &SqliteRow) -> Result<Account, AppError> {
    let kind: String = col(r, "kind")?;
    let nature: String = col(r, "nature")?;
    let object_kind: Option<String> = col(r, "object_kind")?;
    let code: String = col(r, "code")?;
    Ok(Account {
        id: get_account_id(r, "id")?,
        code: AccountCode::new(&code)?,
        name: col(r, "name")?,
        parent: opt_blob_id(r, "parent_id", AccountId::from_uuid)?,
        level: u8::try_from(col::<i64>(r, "level")?).map_err(AppError::internal)?,
        kind: AccountKind::parse(&kind)?,
        nature: BalanceNature::parse(&nature)?,
        is_contra: col::<i64>(r, "is_contra")? != 0,
        object_kind: object_kind.as_deref().map(ObjectKind::parse).transpose()?,
        track_fx: col::<i64>(r, "track_fx")? != 0,
        is_system: col::<i64>(r, "is_system")? != 0,
        active: col::<i64>(r, "active")? != 0,
        dim_required: parse_dim_list(&col::<String>(r, "dim_required")?)?,
    })
}

pub(crate) fn parse_dim_list(s: &str) -> Result<Vec<vab_domain::dims::DimKind>, AppError> {
    s.split(',')
        .map(str::trim)
        .filter(|x| !x.is_empty())
        .map(|x| vab_domain::dims::DimKind::parse(x).map_err(AppError::from))
        .collect()
}

pub(crate) fn row_object(
    r: &SqliteRow,
    roles: Vec<ObjectRoleInfo>,
) -> Result<AccountingObject, AppError> {
    let kind: String = col(r, "kind")?;
    Ok(AccountingObject {
        id: get_object_id(r, "id")?,
        code: col(r, "code")?,
        name: col(r, "name")?,
        kind: ObjectKind::parse(&kind)?,
        roles,
        tax_code: col(r, "tax_code")?,
        address: col(r, "address")?,
        active: col::<i64>(r, "active")? != 0,
    })
}

pub(crate) async fn object_roles_map(
    c: &mut SqliteConnection,
) -> Result<HashMap<ObjectId, Vec<ObjectRoleInfo>>, AppError> {
    let rows = sqlx::query("SELECT object_id, role, active FROM object_role")
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
    let mut m: HashMap<ObjectId, Vec<ObjectRoleInfo>> = HashMap::new();
    for r in &rows {
        let id = get_object_id(r, "object_id")?;
        let role: String = col(r, "role")?;
        let active = col::<i64>(r, "active")? != 0;
        m.entry(id).or_default().push(ObjectRoleInfo {
            role: ObjectRole::parse(&role)?,
            active,
        });
    }
    Ok(m)
}

pub(crate) async fn object_roles_of(
    c: &mut SqliteConnection,
    id: ObjectId,
) -> Result<Vec<ObjectRoleInfo>, AppError> {
    let rows = sqlx::query("SELECT role, active FROM object_role WHERE object_id = ?1")
        .bind(id.blob())
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
    rows.iter()
        .map(|r| {
            let role: String = col(r, "role")?;
            Ok(ObjectRoleInfo {
                role: ObjectRole::parse(&role)?,
                active: col::<i64>(r, "active")? != 0,
            })
        })
        .collect()
}

pub(crate) fn row_currency(r: &SqliteRow) -> Result<Currency, AppError> {
    let code: String = col(r, "code")?;
    let conv: String = col(r, "conversion")?;
    Ok(Currency {
        code: CurrencyCode::new(&code)?,
        name: col(r, "name")?,
        minor_units: u8::try_from(col::<i64>(r, "minor_units")?).map_err(AppError::internal)?,
        conversion: Conversion::from_char(conv.chars().next().unwrap_or('?'))?,
        active: col::<i64>(r, "active")? != 0,
    })
}

pub(crate) fn row_period(r: &SqliteRow) -> Result<Period, AppError> {
    let start: String = col(r, "start_date")?;
    let end: String = col(r, "end_date")?;
    let locked_at: Option<String> = col(r, "locked_at")?;
    Ok(Period {
        id: get_period_id(r, "id")?,
        fiscal_year_id: get_fiscal_year_id(r, "fiscal_year_id")?,
        number: u8::try_from(col::<i64>(r, "number")?).map_err(AppError::internal)?,
        start: s2d(&start)?,
        end: s2d(&end)?,
        locked: col::<i64>(r, "locked")? != 0,
        locked_by: opt_blob_id(r, "locked_by", UserId::from_uuid)?,
        locked_at: locked_at.as_deref().map(s2t).transpose()?,
        lock_reason: col(r, "lock_reason")?,
        locked_to: None,
    })
}

pub(crate) async fn settings(c: &mut SqliteConnection) -> Result<AccountingSettings, AppError> {
    let r = sqlx::query("SELECT * FROM accounting_settings WHERE id = 1")
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?
        .ok_or_else(|| AppError::not_found("thiết lập kế toán"))?;
    let start: String = col(&r, "books_start_date")?;
    let cur: String = col(&r, "functional_currency")?;
    let tol: String = col(&r, "rate_tolerance")?;
    let method: String = col(&r, "book_rate")?;
    Ok(AccountingSettings {
        regime: col(&r, "regime")?,
        rule_package: col(&r, "rule_package")?,
        rule_package_version: col(&r, "rule_package_version")?,
        fy_start_month: u8::try_from(col::<i64>(&r, "fy_start_month")?)
            .map_err(AppError::internal)?,
        books_start_date: s2d(&start)?,
        functional_currency: CurrencyCode::new(&cur)?,
        foreign_enabled: col::<i64>(&r, "foreign_enabled")? != 0,
        book_rate: BookRateMethod::parse(&method)?,
        rate_tolerance: Decimal::from_str(&tol).map_err(AppError::internal)?,
    })
}

pub(crate) async fn accounts(
    c: &mut SqliteConnection,
) -> Result<HashMap<AccountId, AccountInfo>, AppError> {
    let rows = sqlx::query("SELECT * FROM account")
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
    let mut list = Vec::with_capacity(rows.len());
    for r in &rows {
        list.push(row_account(r)?);
    }
    let parents: std::collections::HashSet<AccountId> = list
        .iter()
        .filter(|a| a.active)
        .filter_map(|a| a.parent)
        .collect();
    Ok(list
        .into_iter()
        .map(|a| {
            let has = parents.contains(&a.id);
            (
                a.id,
                AccountInfo {
                    account: a,
                    has_active_children: has,
                },
            )
        })
        .collect())
}

pub(crate) async fn objects(
    c: &mut SqliteConnection,
) -> Result<HashMap<ObjectId, AccountingObject>, AppError> {
    let rows = sqlx::query("SELECT * FROM accounting_object")
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
    let mut roles_map = object_roles_map(&mut *c).await?;
    let mut m = HashMap::new();
    for r in &rows {
        let id = get_object_id(r, "id")?;
        let roles = roles_map.remove(&id).unwrap_or_default();
        let o = row_object(r, roles)?;
        m.insert(o.id, o);
    }
    Ok(m)
}

pub(crate) async fn currencies(
    c: &mut SqliteConnection,
) -> Result<HashMap<CurrencyCode, Currency>, AppError> {
    let rows = sqlx::query("SELECT * FROM currency")
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
    let mut m = HashMap::new();
    for r in &rows {
        let cur = row_currency(r)?;
        m.insert(cur.code, cur);
    }
    Ok(m)
}

pub(crate) async fn period_for(
    c: &mut SqliteConnection,
    date: Date,
) -> Result<Option<(Period, bool)>, AppError> {
    let d = d2s(date);
    let sql = "SELECT p.*, y.closed AS year_closed FROM period p JOIN fiscal_year y ON y.id = p.fiscal_year_id \
         WHERE p.start_date <= ?1 AND ?1 <= p.end_date";
    let mut r = sqlx::query(sql)
        .bind(&d)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?;
    if r.is_none() && open_next_year(c, date).await? {
        r = sqlx::query(sql)
            .bind(&d)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
    }
    let Some(r) = r else {
        return Ok(None);
    };
    let mut p = row_period(&r)?;
    p.locked_to = locked_inside(c, &p).await?;
    Ok(Some((p, col::<i64>(&r, "year_closed")? != 0)))
}

pub(crate) async fn mid_period_lock(c: &mut SqliteConnection) -> Result<Option<Date>, AppError> {
    let d: Option<String> = sqlx::query_scalar(
        "SELECT json_extract(data, '$.date') FROM catalog_ext WHERE kind = 'company' AND key = 'lock_date'",
    )
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    d.map(|d| s2d(&d)).transpose()
}

pub(crate) async fn locked_inside(
    c: &mut SqliteConnection,
    p: &Period,
) -> Result<Option<Date>, AppError> {
    if p.locked {
        return Ok(None);
    }
    Ok(mid_period_lock(c).await?.filter(|d| p.contains(*d)))
}

pub(crate) async fn ensure_period_open(
    c: &mut SqliteConnection,
    date: Date,
) -> Result<(), AppError> {
    let why = match period_for(c, date).await? {
        None => format!("không có kỳ kế toán chứa ngày {date}"),
        Some((_, true)) => format!("năm tài chính của ngày {date} đã khóa"),
        Some((p, false)) if p.is_locked_on(date) => p.locked_message(),
        Some(_) => return Ok(()),
    };
    Err(AppError::from(vab_domain::DomainError::PeriodClosed(why)))
}

async fn open_next_year(c: &mut SqliteConnection, date: Date) -> Result<bool, AppError> {
    let last: Option<(String, String)> =
        sqlx::query_as("SELECT code, end_date FROM fiscal_year ORDER BY end_date DESC LIMIT 1")
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
    let Some((code, end)) = last else {
        return Ok(false);
    };
    if date <= s2d(&end)? {
        return Ok(false);
    }
    let Ok(year) = code.parse::<i32>() else {
        return Ok(false);
    };
    let next = year + 1;
    let start_month = settings(c).await?.fy_start_month;
    let ranges = vab_domain::period::fiscal_year_ranges(next, start_month)?;
    let inside =
        ranges.first().is_some_and(|f| f.0 <= date) && ranges.last().is_some_and(|l| date <= l.1);
    if !inside {
        return Ok(false);
    }
    if crate::setup::insert_year(c, next, start_month)
        .await
        .is_err()
    {
        return Ok(false);
    }
    crate::audit::append(
        c,
        "system",
        "year_opened",
        &next.to_string(),
        &format!("mở năm {next} cho chứng từ ngày {}", d2s(date)),
    )
    .await?;
    Ok(true)
}

pub(crate) async fn period_by_id(
    c: &mut SqliteConnection,
    id: PeriodId,
) -> Result<Period, AppError> {
    let r = sqlx::query("SELECT * FROM period WHERE id = ?1")
        .bind(id.blob())
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?
        .ok_or_else(|| AppError::not_found("kỳ kế toán"))?;
    row_period(&r)
}

pub(crate) async fn tax_rules(c: &mut SqliteConnection) -> Result<TaxRules, AppError> {
    let rows = sqlx::query("SELECT * FROM vat_rate ORDER BY code, valid_from")
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
    let mut rates = Vec::new();
    for r in &rows {
        let from: String = col(r, "valid_from")?;
        let to: Option<String> = col(r, "valid_to")?;
        let pct: String = col(r, "percent")?;
        rates.push(VatRate {
            code: col(r, "code")?,
            name: col(r, "name")?,
            percent: Decimal::from_str(&pct).map_err(AppError::internal)?,
            valid_from: s2d(&from)?,
            valid_to: to.as_deref().map(s2d).transpose()?,
        });
    }
    let thr: (i64,) =
        sqlx::query_as("SELECT non_cash_threshold FROM accounting_settings WHERE id = 1")
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
    Ok(TaxRules {
        rates,
        non_cash_threshold: thr.0,
        input_vat_prefixes: vec!["133".into()],
        output_vat_prefixes: vec!["3331".into()],
    })
}

pub(crate) async fn type_rule(
    c: &mut SqliteConnection,
    vt: &str,
) -> Result<Option<VoucherTypeRule>, AppError> {
    let r: Option<(String, String)> =
        sqlx::query_as("SELECT debit_prefixes, credit_prefixes FROM voucher_type_numbering WHERE voucher_type = ?1")
            .bind(vt)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
    let split = |s: &str| {
        s.split(',')
            .filter(|x| !x.is_empty())
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    Ok(r.map(|(d, cr)| VoucherTypeRule {
        debit_prefixes: split(&d),
        credit_prefixes: split(&cr),
    })
    .filter(|r| !(r.debit_prefixes.is_empty() && r.credit_prefixes.is_empty())))
}

pub(crate) async fn book_balances(
    c: &mut SqliteConnection,
    date: Date,
) -> Result<HashMap<BookKey, BookBalance>, AppError> {
    let rows = sqlx::query(
        "SELECT l.account_id AS account_id, l.fc_currency AS cur, \
         CASE WHEN substr(a.code, 1, 3) NOT IN ('111','112','113') THEN l.object_id END AS obj, \
         SUM(CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END) AS conv, \
         SUM(CASE l.side WHEN 'D' THEN COALESCE(l.fc_original, 0) ELSE -COALESCE(l.fc_original, 0) END) AS fc \
         FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
         WHERE e.voided = 0 AND e.posting_date <= ?1 AND a.nature <> 'both' AND l.fc_currency IS NOT NULL \
         AND l.fc_currency <> '' GROUP BY 1, 2, 3",
    )
    .bind(d2s(date))
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut m: HashMap<BookKey, BookBalance> = HashMap::new();
    let key = |r: &SqliteRow| -> Result<BookKey, AppError> {
        Ok((
            get_account_id(r, "account_id")?,
            CurrencyCode::new(&col::<String>(r, "cur")?)?,
            opt_blob_id(r, "obj", ObjectId::from_uuid)?,
        ))
    };
    for r in &rows {
        m.insert(
            key(r)?,
            BookBalance {
                conv_net: col(r, "conv")?,
                fc_net: col(r, "fc")?,
                ..Default::default()
            },
        );
    }
    let rows = sqlx::query(
        "SELECT l.account_id AS account_id, l.fc_currency AS cur, l.object_id AS obj, a.kind AS akind, \
         group_concat(CASE e.kind WHEN 'opening' THEN 'O' ELSE 'N' END || l.side || l.amount || ':' || COALESCE(l.fc_original, 0), \
           ';' ORDER BY e.posting_date, e.kind <> 'opening', e.entry_no, l.line_no) AS moves \
         FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
         WHERE e.voided = 0 AND e.posting_date <= ?1 AND a.nature = 'both' AND l.fc_currency IS NOT NULL \
         AND l.fc_currency <> '' GROUP BY 1, 2, 3",
    )
    .bind(d2s(date))
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let bad = || AppError::internal("dòng sổ ngoại tệ không đọc được");
    for r in &rows {
        let owed = if col::<String>(r, "akind")? == "asset" {
            Side::Debit
        } else {
            Side::Credit
        };
        let balance = m.entry(key(r)?).or_default();
        for part in col::<String>(r, "moves")?.split(';') {
            let (opening, side, amounts) = match part.as_bytes() {
                [k, s, ..] => (
                    *k == b'O',
                    if *s == b'D' {
                        Side::Debit
                    } else {
                        Side::Credit
                    },
                    &part[2..],
                ),
                _ => return Err(bad()),
            };
            let (conv, fc) = amounts.split_once(':').ok_or_else(bad)?;
            balance.apply(
                Some(owed),
                opening,
                side,
                conv.parse().map_err(|_| bad())?,
                fc.parse().map_err(|_| bad())?,
            )?;
        }
    }
    Ok(m)
}

pub(crate) async fn plain_balances(
    c: &mut SqliteConnection,
    date: Date,
) -> Result<HashMap<(AccountId, Option<ObjectId>), i64>, AppError> {
    let rows = sqlx::query(
        "SELECT l.account_id AS account_id, l.object_id AS obj, \
         SUM(CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END) AS conv \
         FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
         WHERE e.voided = 0 AND e.posting_date <= ?1 AND a.track_fx = 1 AND substr(a.code, 1, 3) NOT IN ('111','112','113') \
         AND (l.fc_currency IS NULL OR l.fc_currency = '') GROUP BY 1, 2",
    )
    .bind(d2s(date))
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut m = HashMap::new();
    for r in &rows {
        m.insert(
            (
                get_account_id(r, "account_id")?,
                opt_blob_id(r, "obj", ObjectId::from_uuid)?,
            ),
            col(r, "conv")?,
        );
    }
    Ok(m)
}

pub(crate) async fn posting_context(
    c: &mut SqliteConnection,
    date: Date,
    voucher_type: Option<&str>,
) -> Result<PostingContext, AppError> {
    let settings = settings(c).await?;
    let accounts = accounts(c).await?;
    let objects = objects(c).await?;
    let currencies = currencies(c).await?;
    let (period, year_closed) = match period_for(c, date).await? {
        Some((p, y)) => (Some(p), y),
        None => (None, false),
    };
    let type_rule = match voucher_type {
        Some(vt) => type_rule(c, vt).await?,
        None => None,
    };
    let book_balances = book_balances(c, date).await?;
    let plain_balances = plain_balances(c, date).await?;
    let gain = fx_leaf(c, &accounts, "515", "fx_gain").await?;
    let loss = fx_leaf(c, &accounts, "635", "fx_loss").await?;
    let (fx_gain_account, fx_loss_account) = (gain, loss);
    let tax = tax_rules(c).await?;
    Ok(PostingContext {
        settings,
        accounts,
        objects,
        currencies,
        period,
        year_closed,
        type_rule,
        book_balances,
        plain_balances,
        fx_gain_account,
        fx_loss_account,
        tax,
    })
}

async fn fx_leaf(
    c: &mut SqliteConnection,
    accounts: &HashMap<AccountId, AccountInfo>,
    base: &str,
    key: &str,
) -> Result<Option<AccountId>, AppError> {
    let find = |code: &str| accounts.values().find(|i| i.account.code.as_str() == code);
    match find(base) {
        Some(i) if !i.has_active_children => Ok(Some(i.account.id)),
        _ => Ok(crate::leafpick::fx_account(c, base, key)
            .await?
            .and_then(|a| find(&a).map(|i| i.account.id))),
    }
}

pub(crate) async fn table_rate(
    c: &mut SqliteConnection,
    currency: &str,
    date: Date,
) -> Result<Option<ExchangeRate>, AppError> {
    let r: Option<(String,)> = sqlx::query_as(
        "SELECT rate FROM exchange_rate WHERE currency = ?1 AND rate_date <= ?2 ORDER BY rate_date DESC LIMIT 1",
    )
    .bind(currency)
    .bind(d2s(date))
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    r.map(|(s,)| ExchangeRate::parse(&s).map_err(AppError::from))
        .transpose()
}
