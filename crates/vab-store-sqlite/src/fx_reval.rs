mod docs;
mod extra;
mod trial;

pub(crate) use docs::unpost_doc_row;
pub use extra::FxSkipped;
pub(crate) use extra::{post_all, preview_all};
pub use trial::FxTrial;

use crate::closing_fx::route_via_413;
use crate::codec::*;
use crate::load;
use crate::{Db, db};
use sha2::{Digest, Sha256};
use sqlx::{Row, SqliteConnection};
use std::collections::{BTreeMap, HashMap, HashSet};
use time::Date;
use vab_app::fx_reval::*;
use vab_app::{AppError, ErrorKind};
use vab_domain::closing::{FxAdjustment, build_fx_adjust};
use vab_domain::fx_reval::*;
use vab_domain::ledger::EntryDraft;
use vab_domain::money::Conversion;
use vab_domain::posting::{check_period, is_cash};
use vab_domain::*;

pub(crate) const TABLE_SOURCE: &str = "Bảng tỷ giá";

pub(crate) struct AccountMeta {
    pub(crate) code: String,
    pub(crate) name: String,
    pub(crate) bank: Option<String>,
}

pub(crate) struct Book {
    pub(crate) date: Date,
    pub(crate) items: Vec<RevalItem>,
    pub(crate) accounts: HashMap<AccountId, AccountMeta>,
    pub(crate) objects: HashMap<ObjectId, (String, String)>,
    pub(crate) currencies: HashMap<CurrencyCode, Currency>,
    pub(crate) functional_minor: u8,
    pub(crate) mode: String,
    pub(crate) exclusions: HashMap<ItemKey, Exclusion>,
}

impl Book {
    pub(crate) fn account_code(&self, id: &AccountId) -> String {
        self.accounts
            .get(id)
            .map_or_else(String::new, |a| a.code.clone())
    }

    pub(crate) fn object_code(&self, id: Option<ObjectId>) -> Option<String> {
        id.and_then(|o| self.objects.get(&o).map(|x| x.0.clone()))
    }

    pub(crate) fn item_key(&self, k: &FxItemKey) -> Option<ItemKey> {
        let account_id = self
            .accounts
            .iter()
            .find(|(_, a)| a.code == k.account_code)
            .map(|(id, _)| *id)?;
        let currency = CurrencyCode::new(&k.currency).ok()?;
        let object_id = match k.object_code.as_deref().filter(|c| !c.is_empty()) {
            Some(code) => Some(
                self.objects
                    .iter()
                    .find(|(_, o)| o.0 == code)
                    .map(|(id, _)| *id)?,
            ),
            None => None,
        };
        Some(ItemKey {
            account_id,
            currency,
            object_id,
        })
    }
}

pub(crate) async fn reval_mode(c: &mut SqliteConnection) -> Result<String, AppError> {
    sqlx::query_scalar("SELECT fx_reval_mode FROM accounting_settings WHERE id = 1")
        .fetch_optional(&mut *c)
        .await
        .map_err(db)
        .map(|m| m.unwrap_or_else(|| "net".to_owned()))
}

pub(crate) async fn load_book(c: &mut SqliteConnection, date: Date) -> Result<Book, AppError> {
    let settings = load::settings(c).await?;
    let currencies = load::currencies(c).await?;
    let functional_minor = currencies
        .get(&settings.functional_currency)
        .map_or(0, |x| x.minor_units);
    let infos = load::accounts(c).await?;
    let banks: Vec<(String, String)> =
        sqlx::query_as("SELECT gl_account, bank_name FROM bank_account")
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
    let banks: HashMap<String, String> = banks.into_iter().collect();
    let objects: HashMap<ObjectId, (String, String)> = load::objects(c)
        .await?
        .into_iter()
        .map(|(k, v)| (k, (v.code, v.name)))
        .collect();
    let mut items = Vec::new();
    for ((account_id, currency, object_id), b) in load::book_balances(c, date).await? {
        if currency == settings.functional_currency {
            continue;
        }
        let a = &infos
            .get(&account_id)
            .ok_or_else(|| AppError::internal("tài khoản thiếu"))?
            .account;
        items.extend(items_of(
            ItemKey {
                account_id,
                currency,
                object_id,
            },
            &b,
            a.kind,
            a.nature,
            is_cash(a.code.as_str()),
        ));
    }
    let accounts: HashMap<AccountId, AccountMeta> = infos
        .into_iter()
        .map(|(id, i)| {
            let code = i.account.code.to_string();
            let bank = banks.get(&code).cloned();
            (
                id,
                AccountMeta {
                    code,
                    name: i.account.name,
                    bank,
                },
            )
        })
        .collect();
    items.sort_by_cached_key(|it| {
        (
            accounts
                .get(&it.key.account_id)
                .map(|a| a.code.clone())
                .unwrap_or_default(),
            it.key.currency.to_string(),
            it.key
                .object_id
                .and_then(|o| objects.get(&o).map(|x| x.0.clone())),
            it.advance,
        )
    });
    let exclusions = load_exclusions(c, date, &items).await?;
    Ok(Book {
        date,
        items,
        accounts,
        objects,
        currencies,
        functional_minor,
        mode: reval_mode(c).await?,
        exclusions,
    })
}

async fn load_exclusions(
    c: &mut SqliteConnection,
    date: Date,
    items: &[RevalItem],
) -> Result<HashMap<ItemKey, Exclusion>, AppError> {
    let rows = sqlx::query(
        "SELECT account_id, object_id, currency, fc_excluded, conv_kept FROM fx_reval_exclusion \
         WHERE from_date <= ?1 AND (to_date IS NULL OR to_date >= ?1)",
    )
    .bind(d2s(date))
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut m: HashMap<ItemKey, Exclusion> = HashMap::new();
    for r in &rows {
        let key = ItemKey {
            account_id: get_account_id(r, "account_id")?,
            currency: CurrencyCode::new(&col::<String>(r, "currency")?)?,
            object_id: opt_blob_id(r, "object_id", ObjectId::from_uuid)?,
        };
        if !items
            .iter()
            .any(|i| !i.advance && i.key == key && i.fc_net != 0)
        {
            continue;
        }
        let e = m.entry(key).or_insert(Exclusion { fc: 0, conv: 0 });
        e.fc =
            e.fc.checked_add(col(r, "fc_excluded")?)
                .ok_or(DomainError::Overflow)?;
        e.conv = e
            .conv
            .checked_add(col(r, "conv_kept")?)
            .ok_or(DomainError::Overflow)?;
    }
    Ok(m)
}

fn opt_rate(s: Option<&str>) -> Result<Option<ExchangeRate>, AppError> {
    match s.map(str::trim).filter(|s| !s.is_empty()) {
        Some(s) => ExchangeRate::parse(s).map(Some).map_err(AppError::from),
        None => Ok(None),
    }
}

fn derive(row: &mut FxRateRow) -> Result<(), AppError> {
    if !matches!(row.kind.as_str(), "avg" | "buy" | "sell") {
        return Err(AppError::bad_request(
            "invalid_input",
            "Loại tỷ giá phải là trung bình, mua hoặc bán.",
        ));
    }
    let buy = opt_rate(row.buy.as_deref())?;
    let sell = opt_rate(row.sell.as_deref())?;
    let picked = match row.kind.as_str() {
        "avg" => match (buy, sell) {
            (Some(b), Some(s)) => {
                let mid = (b.get() + s.get()) / rust_decimal::Decimal::from(2);
                Some(ExchangeRate::new(mid.round_dp_with_strategy(
                    6,
                    rust_decimal::RoundingStrategy::MidpointAwayFromZero,
                ))?)
            }
            _ => None,
        },
        "buy" => buy,
        _ => sell,
    };
    let rate = match picked {
        Some(r) => Some(r),
        None => opt_rate(row.rate.as_deref())?,
    };
    row.buy = buy.map(|r| r.to_string());
    row.sell = sell.map(|r| r.to_string());
    row.rate = rate.map(|r| r.to_string());
    Ok(())
}

type RateCells = (
    String,
    Option<String>,
    Option<String>,
    String,
    String,
    Option<String>,
);

async fn closing_rate(
    c: &mut SqliteConnection,
    currency: &str,
    date: &str,
    account: Option<AccountId>,
) -> Result<Option<RateCells>, AppError> {
    sqlx::query_as(
        "SELECT kind, buy, sell, rate, source, carried_from FROM fx_closing_rate \
         WHERE currency = ?1 AND rate_date = ?2 AND COALESCE(account_id, x'') = COALESCE(?3, x'')",
    )
    .bind(currency)
    .bind(date)
    .bind(account.map(|a| a.blob()))
    .fetch_optional(&mut *c)
    .await
    .map_err(db)
}

async fn nearest_rate(
    c: &mut SqliteConnection,
    currency: &str,
    date: &str,
    account: Option<AccountId>,
) -> Result<Option<(String, String)>, AppError> {
    let mut best: Option<(String, String)> = sqlx::query_as(
        "SELECT rate_date, rate FROM fx_closing_rate WHERE currency = ?1 AND rate_date < ?2 \
         AND COALESCE(account_id, x'') = COALESCE(?3, x'') ORDER BY rate_date DESC LIMIT 1",
    )
    .bind(currency)
    .bind(date)
    .bind(account.map(|a| a.blob()))
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    if account.is_none() {
        let t: Option<(String, String)> = sqlx::query_as(
            "SELECT rate_date, rate FROM exchange_rate WHERE currency = ?1 AND rate_date < ?2 \
             ORDER BY rate_date DESC LIMIT 1",
        )
        .bind(currency)
        .bind(date)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?;
        if let Some(t) = t
            && best.as_ref().is_none_or(|b| b.0 < t.0)
        {
            best = Some(t);
        }
    }
    Ok(best)
}

pub(crate) async fn rate_grid(
    c: &mut SqliteConnection,
    book: &Book,
    manual: &[FxRateRow],
    carry: bool,
) -> Result<Vec<FxRateRow>, AppError> {
    let date = d2s(book.date);
    let mut wanted: BTreeMap<String, Vec<(String, AccountId)>> = BTreeMap::new();
    for it in &book.items {
        if it.advance || it.fc_net == 0 {
            continue;
        }
        let banks = wanted.entry(it.key.currency.to_string()).or_default();
        let Some(a) = book.accounts.get(&it.key.account_id) else {
            continue;
        };
        if a.code.starts_with("112") && !banks.iter().any(|b| b.1 == it.key.account_id) {
            banks.push((a.code.clone(), it.key.account_id));
        }
    }
    let mut out = Vec::new();
    for (currency, mut banks) in wanted {
        banks.sort();
        let mut common = FxRateRow {
            currency: currency.clone(),
            picked: true,
            kind: "avg".into(),
            ..FxRateRow::default()
        };
        if let Some((kind, buy, sell, rate, source, carried)) =
            closing_rate(c, &currency, &date, None).await?
        {
            common.kind = kind;
            common.buy = buy;
            common.sell = sell;
            common.rate = Some(rate);
            common.source = source;
            common.carried_from = carried;
        } else {
            let exact: Option<(String,)> = sqlx::query_as(
                "SELECT rate FROM exchange_rate WHERE currency = ?1 AND rate_date = ?2",
            )
            .bind(&currency)
            .bind(&date)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
            if let Some((r,)) = exact {
                common.rate = Some(r);
                common.source = TABLE_SOURCE.into();
            }
        }
        let near = nearest_rate(c, &currency, &date, None).await?;
        if carry && common.rate.is_none() {
            let cur: Option<(String, String)> = sqlx::query_as(
                "SELECT rate_date, rate FROM exchange_rate WHERE currency = ?1 AND rate_date <= ?2 \
                 ORDER BY rate_date DESC LIMIT 1",
            )
            .bind(&currency)
            .bind(&date)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
            if let Some((d, r)) = cur {
                common.rate = Some(r);
                common.source = TABLE_SOURCE.into();
                common.carried_from = Some(d);
            }
        }
        common.nearest_date = near.as_ref().map(|n| n.0.clone());
        common.nearest_rate = near.as_ref().map(|n| n.1.clone());
        let mut rows = vec![common];
        for (code, id) in banks {
            let bank_name = book.accounts.get(&id).and_then(|a| a.bank.clone());
            let own = closing_rate(c, &currency, &date, Some(id)).await?;
            if bank_name.is_none() && own.is_none() {
                continue;
            }
            let mut row = FxRateRow {
                currency: currency.clone(),
                account_code: Some(code),
                bank_name,
                picked: false,
                kind: "avg".into(),
                ..FxRateRow::default()
            };
            if let Some((kind, buy, sell, rate, source, carried)) = own {
                row.picked = true;
                row.kind = kind;
                row.buy = buy;
                row.sell = sell;
                row.rate = Some(rate);
                row.source = source;
                row.carried_from = carried;
            }
            let near = nearest_rate(c, &currency, &date, Some(id)).await?;
            row.nearest_date = near.as_ref().map(|n| n.0.clone());
            row.nearest_rate = near.as_ref().map(|n| n.1.clone());
            rows.push(row);
        }
        out.extend(rows);
    }
    for row in &mut out {
        let Some(m) = manual.iter().rev().find(|m| {
            m.manual
                && m.currency == row.currency
                && m.account_code.as_deref().filter(|s| !s.is_empty())
                    == row.account_code.as_deref()
        }) else {
            continue;
        };
        row.manual = true;
        row.picked = m.picked;
        row.kind = m.kind.clone();
        row.buy = m.buy.clone();
        row.sell = m.sell.clone();
        row.rate = m.rate.clone();
        row.source = m.source.trim().to_owned();
        row.carried_from = m.carried_from.clone().filter(|d| !d.is_empty());
        if let Some(d) = &row.carried_from {
            s2d(d).map_err(|_| {
                AppError::bad_request("invalid_input", "Ngày lấy tỷ giá không hợp lệ.")
            })?;
        }
        derive(row)?;
    }
    Ok(out)
}

fn rate_for(grid: &[FxRateRow], book: &Book, key: &ItemKey) -> Option<RateUse> {
    let currency = key.currency.to_string();
    let code = book.account_code(&key.account_id);
    let own = grid.iter().find(|r| {
        r.currency == currency && r.account_code.as_deref() == Some(code.as_str()) && r.picked
    });
    let (row, source) = match own {
        Some(r) => (r, "account"),
        None => (
            grid.iter()
                .find(|r| r.currency == currency && r.account_code.is_none() && r.picked)?,
            "common",
        ),
    };
    let rate = ExchangeRate::parse(row.rate.as_deref()?).ok()?;
    Some(RateUse {
        rate,
        source,
        date: row.carried_from.clone().unwrap_or_else(|| d2s(book.date)),
    })
}

pub(crate) struct Computed {
    pub(crate) book: Book,
    pub(crate) grid: Vec<FxRateRow>,
    pub(crate) lines: Vec<PlanLine>,
}

pub(crate) async fn compute(
    c: &mut SqliteConnection,
    date: Date,
    manual: &[FxRateRow],
    skips: &[FxItemKey],
    carry: bool,
) -> Result<Computed, AppError> {
    let book = load_book(c, date).await?;
    let grid = rate_grid(c, &book, manual, carry).await?;
    let mut skip: HashSet<ItemKey> = skips.iter().filter_map(|k| book.item_key(k)).collect();
    for r in &grid {
        if r.account_code.is_none() && !r.picked {
            skip.extend(
                book.items
                    .iter()
                    .filter(|i| i.key.currency.to_string() == r.currency)
                    .map(|i| i.key),
            );
        }
    }
    let lines = plan(
        &book.items,
        |k| rate_for(&grid, &book, k),
        &book.currencies,
        book.functional_minor,
        &skip,
        &book.exclusions,
    )?;
    Ok(Computed { book, grid, lines })
}

impl Computed {
    pub(crate) fn need_rate(&self) -> Vec<String> {
        let mut v: Vec<String> = self
            .lines
            .iter()
            .filter(|l| l.handling == Handling::NeedRate && !l.exclusion_invalid)
            .map(|l| l.key.currency.to_string())
            .collect();
        v.sort();
        v.dedup();
        v
    }

    pub(crate) fn totals(&self) -> Result<FxTotals, AppError> {
        let (gain, loss) = totals(&self.lines)?;
        let mut t = FxTotals {
            gain,
            loss,
            net: gain - loss,
            need_rate: self.need_rate(),
            ..FxTotals::default()
        };
        for l in &self.lines {
            if !l.handling.selectable() {
                continue;
            }
            t.selectable += 1;
            if l.handling == Handling::Skipped {
                t.skipped += 1;
                t.skipped_diff += l.skipped_diff;
            } else {
                t.selected += 1;
            }
        }
        Ok(t)
    }

    pub(crate) fn exclusion_invalid(&self) -> bool {
        self.lines
            .iter()
            .any(|l| l.exclusion_invalid && l.handling != Handling::Skipped)
    }

    pub(crate) fn selected_keys(&self) -> HashSet<ItemKey> {
        self.lines
            .iter()
            .filter(|l| l.handling.selectable() && l.handling != Handling::Skipped)
            .map(|l| l.key)
            .collect()
    }

    pub(crate) fn hash(&self) -> String {
        let mut rows: Vec<String> = self
            .lines
            .iter()
            .map(|l| {
                format!(
                    "{}|{}|{}|{}|{}|{}|{}|{}|{}",
                    self.book.account_code(&l.key.account_id),
                    self.book.object_code(l.key.object_id).unwrap_or_default(),
                    l.key.currency,
                    l.fc_net,
                    l.fc_excluded,
                    l.conv_before,
                    l.rate
                        .as_ref()
                        .map(|r| r.rate.to_string())
                        .unwrap_or_default(),
                    l.conv_after,
                    l.handling.as_str(),
                )
            })
            .collect();
        rows.sort();
        let mut h = Sha256::new();
        h.update(format!("{}\n{}\n", d2s(self.book.date), self.book.mode));
        for r in rows {
            h.update(r);
            h.update("\n");
        }
        h.finalize().iter().map(|b| format!("{b:02x}")).collect()
    }

    pub(crate) fn view_lines(&self) -> Vec<FxLine> {
        self.lines
            .iter()
            .map(|l| {
                let a = self.book.accounts.get(&l.key.account_id);
                let o = l.key.object_id.and_then(|o| self.book.objects.get(&o));
                let cur = self.book.currencies.get(&l.key.currency);
                FxLine {
                    account_code: a.map(|a| a.code.clone()).unwrap_or_default(),
                    account_name: a.map(|a| a.name.clone()).unwrap_or_default(),
                    object_code: o.map(|o| o.0.clone()),
                    object_name: o.map(|o| o.1.clone()),
                    bank_name: a.and_then(|a| a.bank.clone()),
                    currency: l.key.currency.to_string(),
                    minor_units: cur.map_or(0, |c| c.minor_units),
                    item_class: l.class.as_str().into(),
                    handling: l.handling.as_str().into(),
                    fc_net: l.fc_net,
                    fc_excluded: l.fc_excluded,
                    conv_before: l.conv_before,
                    book_rate: cur.and_then(|c| {
                        book_rate(c, self.book.functional_minor, l.fc_net, l.conv_before)
                    }),
                    rate: l.rate.as_ref().map(|r| r.rate.to_string()),
                    rate_source: l
                        .rate
                        .as_ref()
                        .map_or_else(String::new, |r| r.source.into()),
                    rate_date: l.rate.as_ref().map(|r| r.date.clone()),
                    conv_after: l.conv_after,
                    diff: l.diff,
                    skipped_diff: l.skipped_diff,
                    selected: l.handling.selectable() && l.handling != Handling::Skipped,
                    selectable: l.handling.selectable(),
                    exclusion_invalid: l.exclusion_invalid,
                }
            })
            .collect()
    }

    pub(crate) fn adjustments(&self) -> Vec<FxAdjustment> {
        self.lines
            .iter()
            .filter(|l| l.diff != 0)
            .map(|l| FxAdjustment {
                account_id: l.key.account_id,
                currency: l.key.currency,
                object_id: l.key.object_id,
                rate: l.rate.as_ref().map(|r| r.rate),
                diff: l.diff,
            })
            .collect()
    }
}

pub(crate) fn book_rate(
    cur: &Currency,
    functional_minor: u8,
    fc: i64,
    conv: i64,
) -> Option<String> {
    use rust_decimal::Decimal;
    if fc == 0 || conv == 0 {
        return None;
    }
    let scale = |v: i64, minor: u8| {
        Decimal::from(v.unsigned_abs()) / Decimal::from(10u64.pow(u32::from(minor)))
    };
    let (f, v) = (scale(fc, cur.minor_units), scale(conv, functional_minor));
    let r = match cur.conversion {
        Conversion::Multiply => v.checked_div(f),
        Conversion::Divide => f.checked_div(v),
    }?;
    Some(r.round_dp(4).normalize().to_string())
}

pub(crate) fn rate_missing(currencies: &[String], date: Date) -> AppError {
    AppError::new(
        ErrorKind::Invariant,
        "fx_rate_missing",
        format!(
            "Chưa có tỷ giá ngày {} của: {}",
            dmy(date),
            currencies.join(", ")
        ),
    )
    .with_details(serde_json::json!({ "currencies": currencies }))
}

pub(crate) fn dmy(d: Date) -> String {
    format!("{:02}/{:02}/{}", d.day(), u8::from(d.month()), d.year())
}

pub(crate) async fn count_entries(c: &mut SqliteConnection, date: Date) -> Result<i64, AppError> {
    sqlx::query(
        "SELECT COUNT(*) FROM ledger_entry WHERE source = 'fx_revalue' AND substr(source_key, 1, 11) = ?1",
    )
    .bind(format!("{}:", d2s(date)))
    .fetch_one(&mut *c)
    .await
    .map_err(db)?
    .try_get(0)
    .map_err(db)
}

pub(crate) async fn build_entry(
    c: &mut SqliteConnection,
    computed: &Computed,
    mode: &str,
    strict: bool,
    trial: bool,
) -> Result<EntryDraft, AppError> {
    let date = computed.book.date;
    let mut ctx = crate::posting::context_for(c, date, None).await?;
    if trial {
        ctx.year_closed = false;
        if let Some(p) = ctx.period.as_mut() {
            p.locked = false;
            p.locked_to = None;
        }
    }
    let period = check_period(&ctx, date)?.id;
    let (gain, loss) = (
        ctx.fx_gain_account
            .ok_or_else(|| crate::leafpick::no_fx("515"))?,
        ctx.fx_loss_account
            .ok_or_else(|| crate::leafpick::no_fx("635"))?,
    );
    let k = count_entries(c, date).await?;
    let adjs = computed.adjustments();
    let mut draft = build_fx_adjust(
        &adjs,
        gain,
        loss,
        &ctx,
        date,
        period,
        &format!("{}:{k}", d2s(date)),
    )?;
    if mode == "net" {
        match crate::closing_fx::clearing_413(c).await {
            Ok(via) => route_via_413(&mut draft, via, gain, loss)?,
            Err(e) => {
                let (g, l) = totals(&computed.lines)?;
                if strict || (g != 0 && l != 0) {
                    return Err(e);
                }
            }
        }
    }
    Ok(draft)
}

vab_app::fx_reval_ops!(impl_port);

impl Db {
    pub fn fx_reval(&self) -> vab_app::service::FxRevalService<'_, crate::Db> {
        vab_app::service::FxRevalService::new(self)
    }
}
