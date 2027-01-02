use crate::codec::*;
use crate::{Db, db};
use sqlx::SqliteConnection;
use sqlx::sqlite::SqliteRow;
use std::collections::{BTreeSet, HashMap};
use vab_app::AppError;
use vab_app::suggest::*;
use vab_app::trade::{TradeInput, TradeLine};
use vab_domain::permission::{Action, Actor, Function};
use vab_domain::{VoucherId, VoucherType};

const MAX_VOUCHERS: i64 = 1500;
const MAX_OTHER_LINES: i64 = 20_000;
const MAX_OTHER_VOUCHERS: usize = 40;
const NORMAL_TRANSFER: &[&str] = &["154", "155", "632", "911", "631", "157"];
const STOCK_ACCOUNTS: &[&str] = &["151", "152", "155", "156", "157", "158"];

const DOC_COLS: &str = "SELECT t.voucher_id, v.voucher_no, t.doc_date, t.settlement, t.settle_account, t.currency, t.invoice_no, \
     t.net_amount, t.vat_amount, COALESCE(b.code, '') AS buyer, o.name AS oname, trim(o.tax_code) AS otax, \
     COALESCE(ti.input, '') AS input \
     FROM trade_doc t JOIN voucher v ON v.id = t.voucher_id JOIN accounting_object o ON o.id = t.partner_id \
     LEFT JOIN accounting_object b ON b.id = t.buyer_id LEFT JOIN trade_input ti ON ti.voucher_id = t.voucher_id ";

fn num(s: Option<&str>) -> f64 {
    s.unwrap_or("").trim().parse().unwrap_or(0.0)
}

fn text(s: &Option<String>) -> String {
    s.as_deref().unwrap_or("").trim().to_owned()
}

fn conversions(s: &str) -> Vec<(String, f64)> {
    s.split([';', '\n'])
        .filter_map(|p| {
            let (u, f) = p.split_once('=')?;
            let k: f64 = f.trim().replace(' ', "").replace(',', ".").parse().ok()?;
            (!u.trim().is_empty() && k > 0.0 && k.is_finite()).then(|| (u.trim().to_owned(), k))
        })
        .collect()
}

async fn config(c: &mut SqliteConnection) -> Result<SuggestConfig, AppError> {
    let v: Option<String> = sqlx::query_scalar("SELECT value FROM app_setting WHERE key = ?1")
        .bind(SUGGEST_SETTING)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?;
    Ok(v.map(|j| SuggestConfig::read(&j)).unwrap_or_default())
}

async fn catalog(c: &mut SqliteConnection) -> Result<Catalog, AppError> {
    let mut cat = Catalog::default();
    let ext: HashMap<String, String> = sqlx::query_as::<_, (String, String)>(
        "SELECT key, data FROM catalog_ext WHERE kind = 'item'",
    )
    .fetch_all(&mut *c)
    .await
    .map_err(db)?
    .into_iter()
    .collect();
    let items: Vec<(String, String, String, String, i64)> =
        sqlx::query_as("SELECT code, name, unit, inventory_account, active FROM stock_item")
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
    for (code, name, unit, inventory_account, active) in items {
        let x = ext
            .get(&code)
            .and_then(|d| serde_json::from_str::<serde_json::Value>(d).ok())
            .unwrap_or_default();
        let get = |k: &str| {
            x.get(k)
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_owned()
        };
        let it = CatItem {
            name,
            unit,
            active: active != 0,
            inventory_account,
            warehouse: get("default_warehouse"),
            conversions: conversions(&get("conversions")),
        };
        cat.items.insert(code, it);
    }
    let whs: Vec<(String, String, i64)> =
        sqlx::query_as("SELECT code, name, active FROM warehouse")
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
    cat.warehouses = whs.into_iter().map(|(k, n, a)| (k, (n, a != 0))).collect();
    let accs: Vec<(String, String, i64)> = sqlx::query_as(
        "SELECT a.code, a.name, a.active AND NOT EXISTS (SELECT 1 FROM account ch WHERE ch.parent_id = a.id) FROM account a",
    )
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    cat.accounts = accs.into_iter().map(|(k, n, a)| (k, (n, a != 0))).collect();
    let dims: Vec<(String, String, String, i64)> =
        sqlx::query_as("SELECT kind, code, name, active FROM dimension_value")
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
    cat.dims = dims
        .into_iter()
        .map(|(k, v, n, a)| ((k, v), (n, a != 0)))
        .collect();
    cat.default_direct = crate::leafpick::default_of(c, "purchase_direct")
        .await?
        .unwrap_or_default();
    cat.default_service = crate::leafpick::default_of(c, "purchase_service")
        .await?
        .unwrap_or_default();
    Ok(cat)
}

async fn merges(c: &mut SqliteConnection) -> Result<HashMap<String, String>, AppError> {
    let v: Vec<(String, String)> = sqlx::query_as(
        "SELECT from_code, into_code FROM catalog_merge WHERE kind = 'item' ORDER BY id",
    )
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    Ok(v.into_iter().collect())
}

fn merged_code(m: &HashMap<String, String>, code: &str) -> String {
    let mut k = code.to_owned();
    for _ in 0..10 {
        match m.get(&k) {
            Some(n) if *n != k => k = n.clone(),
            _ => break,
        }
    }
    k
}

struct Reader<'a> {
    cat: &'a Catalog,
    merged: &'a HashMap<String, String>,
    pending: [String; 2],
    tax: String,
    may_trade: bool,
}

impl Reader<'_> {
    fn seller(&self, tax: &str) -> Seller {
        if tax == self.tax {
            Seller::Same
        } else if tax.chars().take(10).eq(self.tax.chars().take(10)) {
            Seller::Branch
        } else {
            Seller::Other
        }
    }

    fn held(&self, account: &str) -> bool {
        self.pending.iter().any(|p| !p.is_empty() && account == p)
            || account.starts_with("1381")
            || account.starts_with("3381")
    }

    fn line(&self, v: &PastVoucher, l: &TradeLine, n: usize) -> PastLine {
        let item = merged_code(self.merged, &text(&l.item));
        let has = !item.is_empty();
        let mode = match (has, l.mode.as_deref().map(str::trim).unwrap_or("")) {
            (false, _) => "none",
            (true, "direct") => "direct",
            (true, "transit") => "transit",
            _ => "stock",
        };
        let stock = matches!(mode, "stock" | "transit");
        let it = self.cat.items.get(&item);
        let mut p = PastLine {
            voucher_id: v.id.clone(),
            voucher_no: v.no.clone(),
            date: v.date.clone(),
            line_no: n as i64,
            visible: v.visible,
            trade: true,
            seller: v.seller,
            desc: l.description.trim().to_owned(),
            warehouse: Some(if stock {
                text(&l.warehouse)
            } else {
                String::new()
            }),
            account: Some(if stock {
                it.map(|x| x.inventory_account.clone()).unwrap_or_default()
            } else {
                text(&l.account)
            }),
            department: Some(text(&l.dims.department)),
            expense_item: Some(text(&l.dims.expense_item)),
            project: Some(text(&l.dims.project)),
            contract: Some(text(&l.dims.contract)),
            cost_object: Some(text(&l.dims.cost_object)),
            statistic: Some(text(&l.dims.statistic)),
            unit: match text(&l.unit) {
                u if u.is_empty() => it.map(|x| x.unit.clone()).unwrap_or_default(),
                u => u,
            },
            qty: num(l.qty.as_deref()),
            unit_price: num(l.unit_price.as_deref()),
            net: l.amount - l.discount.unwrap_or(0),
            vat_code: text(&l.vat_code),
            non_deductible: l.non_deductible.unwrap_or(false),
            foreign: l.original.is_some(),
            item: Some(item),
            mode: Some(mode.to_owned()),
            ..Default::default()
        };
        if let Some(s) = &l.seller {
            p.seller_code = s.code.trim().to_owned();
            p.seller_name = s.name.trim().to_owned();
            p.seller_unit = s.unit.trim().to_owned();
            p.seller_qty = num(Some(&s.qty));
            p.seller_price = num(Some(&s.unit_price));
        }
        for f in &l.filled {
            match f.state.as_str() {
                "new" => p.unseen.insert(f.field.clone()),
                "edited" => p.edited.insert(f.field.clone()),
                _ => false,
            };
        }
        p
    }

    async fn doc(&self, c: &mut SqliteConnection, r: &SqliteRow) -> Result<PastVoucher, AppError> {
        let id = get_voucher_id(r, "voucher_id")?;
        let (net, vat): (i64, i64) = (col(r, "net_amount")?, col(r, "vat_amount")?);
        let otax: String = col(r, "otax")?;
        let mut v = PastVoucher {
            id: id.to_string(),
            no: col(r, "voucher_no")?,
            date: col(r, "doc_date")?,
            visible: self.may_trade,
            trade: true,
            seller: self.seller(&otax),
            net,
            gross: net + vat,
            ..Default::default()
        };
        let label: String = col(r, "oname")?;
        let raw: String = col(r, "input")?;
        let input: Option<TradeInput> = serde_json::from_str(&raw).ok();
        let lines: Vec<TradeLine> = match &input {
            Some(t) => t.lines.clone(),
            None => old_lines(c, id).await?,
        };
        v.lines = lines
            .iter()
            .enumerate()
            .map(|(i, l)| PastLine {
                seller_label: label.clone(),
                ..self.line(&v, l, i + 1)
            })
            .collect();
        if v.lines.iter().any(|l| l.account.as_deref() == Some("")) {
            let posted: Vec<(String, i64)> = sqlx::query_as(
                "SELECT a.code, l.amount FROM voucher_line l JOIN account a ON a.id = l.debit_account WHERE l.voucher_id = ?1 ORDER BY l.line_no",
            )
            .bind(id.blob())
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
            for l in v
                .lines
                .iter_mut()
                .filter(|l| l.account.as_deref() == Some(""))
            {
                let hit: BTreeSet<&str> = posted
                    .iter()
                    .filter(|p| p.1 == l.net && !p.0.starts_with("133"))
                    .map(|p| p.0.as_str())
                    .collect();
                if hit.len() == 1 {
                    l.account = hit.into_iter().next().map(str::to_owned);
                }
            }
        }
        v.lines
            .retain(|l| !l.account.as_deref().is_some_and(|a| self.held(a)));
        if v.seller == Seller::Same {
            let t = input.as_ref();
            v.head = Some(PastHead {
                voucher_id: v.id.clone(),
                date: v.date.clone(),
                doc_type: t.and_then(|t| t.doc_type.clone()).unwrap_or_default(),
                settlement: col(r, "settlement")?,
                settlement_account: col(r, "settle_account")?,
                vat_account: lines
                    .iter()
                    .map(|l| text(&l.vat_account))
                    .find(|a| !a.is_empty())
                    .unwrap_or_default(),
                non_deductible: lines.iter().any(|l| l.non_deductible == Some(true)),
                buyer: col(r, "buyer")?,
            });
        }
        let own: String = col(r, "invoice_no")?;
        v.awaiting = own.is_empty() && t_mode(input.as_ref()) != "none";
        Ok(v)
    }
}

fn t_mode(t: Option<&TradeInput>) -> &str {
    t.and_then(|t| t.invoice_mode.as_deref()).unwrap_or("")
}

async fn old_lines(c: &mut SqliteConnection, id: VoucherId) -> Result<Vec<TradeLine>, AppError> {
    let rows: Vec<(String, String, String, String, String, i64, String)> = sqlx::query_as(
        "SELECT item_code, description, unit, qty, unit_price, amount, vat_code FROM trade_line WHERE voucher_id = ?1 ORDER BY line_no",
    )
    .bind(id.blob())
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    Ok(rows
        .into_iter()
        .map(
            |(item, description, unit, qty, price, amount, vat)| TradeLine {
                item: Some(item),
                description,
                unit: Some(unit),
                qty: Some(qty),
                unit_price: Some(price),
                amount,
                vat_code: Some(vat),
                ..Default::default()
            },
        )
        .collect())
}

async fn own_docs(
    c: &mut SqliteConnection,
    rd: &Reader<'_>,
    from: &str,
) -> Result<Vec<PastVoucher>, AppError> {
    let sql = crate::sqlsafe::sql(&[
        DOC_COLS,
        "WHERE t.voucher_id IN (SELECT x.voucher_id FROM accounting_object s CROSS JOIN trade_doc x ON x.partner_id = s.id \
           CROSS JOIN voucher w ON w.id = x.voucher_id \
           WHERE trim(s.tax_code) <> '' AND substr(trim(s.tax_code), 1, 10) = ?1 AND x.kind = 'purchase' AND x.doc_date >= ?2 \
           AND w.status = 'posted' AND w.reversed_by IS NULL AND w.reversal_of IS NULL ORDER BY x.doc_date DESC LIMIT ?3) \
         ORDER BY t.doc_date DESC",
    ]);
    let rows = sqlx::query(sql)
        .bind(rd.tax.chars().take(10).collect::<String>())
        .bind(from)
        .bind(MAX_VOUCHERS)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
    let mut out = Vec::with_capacity(rows.len());
    let mut at: HashMap<Vec<u8>, usize> = HashMap::new();
    for r in &rows {
        at.insert(col(r, "voucher_id")?, out.len());
        out.push(rd.doc(c, r).await?);
    }
    let inv: Vec<(Vec<u8>, String, String)> = sqlx::query_as(
        "SELECT voucher_id, series, number FROM invoice_line WHERE party_tax_code = ?1 AND role = 'goods' AND direction = 'input' \
         AND voucher_id IN (SELECT x.voucher_id FROM accounting_object s CROSS JOIN trade_doc x ON x.partner_id = s.id \
           WHERE trim(s.tax_code) = ?1 AND x.doc_date >= ?2 ORDER BY x.doc_date DESC LIMIT ?3) \
         UNION SELECT l.source_voucher_id, r.series, r.number FROM invoice_receipt r CROSS JOIN voucher v ON v.id = r.voucher_id \
         CROSS JOIN invoice_receipt_line l ON l.voucher_id = r.voucher_id WHERE trim(r.seller_tax_code) = ?1 AND v.status = 'posted' AND v.reversed_by IS NULL",
    )
    .bind(&rd.tax)
    .bind(from)
    .bind(MAX_VOUCHERS * 2)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    for (id, series, number) in inv {
        if let Some(&i) = at.get(&id) {
            let k = inv_key(&series, &number);
            for l in &mut out[i].lines {
                l.invoice_no = number.clone();
            }
            if !out[i].invoices.contains(&k) {
                out[i].invoices.push(k);
            }
            out[i].awaiting = false;
        }
    }
    Ok(out)
}

async fn other_vouchers(
    c: &mut SqliteConnection,
    rd: &Reader<'_>,
    actor: &Actor,
    from: &str,
) -> Result<Vec<PastVoucher>, AppError> {
    let rows = sqlx::query(
        "WITH own(id) AS (SELECT id FROM accounting_object WHERE trim(tax_code) = ?1), \
         pick(id) AS (SELECT voucher_id FROM invoice_line WHERE party_tax_code = ?1 AND direction = 'input' \
           UNION SELECT l.voucher_id FROM own CROSS JOIN voucher_line l ON l.credit_object = own.id \
             JOIN account a ON a.id = l.credit_account WHERE a.code LIKE '331%') \
         SELECT v.id AS voucher_id, v.voucher_no, v.voucher_type, v.posting_date, l.line_no, l.amount, l.memo, \
           d.code AS debit, COALESCE(k.code, '') AS credit, \
           COALESCE(l.credit_object IN (SELECT id FROM own), 0) AS mine, \
           COALESCE(d1.code, '') AS department, COALESCE(d2.code, '') AS expense_item, COALESCE(d3.code, '') AS project, \
           COALESCE(d4.code, '') AS contract, COALESCE(d5.code, '') AS cost_object, COALESCE(d6.code, '') AS statistic, \
           (SELECT group_concat(x.series || char(9) || x.number || char(9) || x.vat_code, char(10)) FROM invoice_line x \
             WHERE x.voucher_id = v.id AND x.role = 'goods' AND x.direction = 'input' AND x.party_tax_code = ?1) AS inv \
         FROM pick JOIN voucher v ON v.id = pick.id JOIN voucher_line l ON l.voucher_id = v.id \
         JOIN account d ON d.id = l.debit_account LEFT JOIN account k ON k.id = l.credit_account \
         LEFT JOIN dimension_value d1 ON d1.id = l.dim_department LEFT JOIN dimension_value d2 ON d2.id = l.dim_expense_item \
         LEFT JOIN dimension_value d3 ON d3.id = l.dim_project LEFT JOIN dimension_value d4 ON d4.id = l.dim_contract \
         LEFT JOIN dimension_value d5 ON d5.id = l.dim_cost_object LEFT JOIN dimension_value d6 ON d6.id = l.dim_statistic \
         WHERE v.posting_date >= ?2 AND v.status = 'posted' AND v.reversed_by IS NULL AND v.reversal_of IS NULL \
         AND NOT EXISTS (SELECT 1 FROM trade_doc t WHERE t.voucher_id = v.id) \
         AND NOT EXISTS (SELECT 1 FROM invoice_receipt r WHERE r.voucher_id = v.id) \
         ORDER BY v.posting_date DESC, v.id, l.line_no LIMIT ?3",
    )
    .bind(&rd.tax)
    .bind(from)
    .bind(MAX_VOUCHERS * 5)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut out: Vec<PastVoucher> = Vec::new();
    for r in &rows {
        let id = get_voucher_id(r, "voucher_id")?.to_string();
        let (debit, credit): (String, String) = (col(r, "debit")?, col(r, "credit")?);
        let mine: i64 = col(r, "mine")?;
        let inv: Option<String> = col(r, "inv")?;
        let amount: i64 = col(r, "amount")?;
        if out.last().is_none_or(|v| v.id != id) {
            let t: String = col(r, "voucher_type")?;
            let visible = VoucherType::new(&t)
                .is_ok_and(|t| actor.has(Function::for_voucher_type(&t), Action::USE));
            let invoices = inv.as_deref().unwrap_or("").lines().filter_map(|x| {
                let mut p = x.split('\t');
                Some(inv_key(p.next()?, p.next()?))
            });
            out.push(PastVoucher {
                id: id.clone(),
                no: col(r, "voucher_no")?,
                date: col(r, "posting_date")?,
                visible,
                invoices: invoices.collect::<BTreeSet<_>>().into_iter().collect(),
                ..Default::default()
            });
        }
        let Some(v) = out.last_mut() else { continue };
        if credit.starts_with("331") && mine == 0 {
            continue;
        }
        v.gross += amount;
        if debit.starts_with("133") {
            continue;
        }
        v.net += amount;
        if debit.starts_with("331")
            || STOCK_ACCOUNTS.iter().any(|a| debit.starts_with(a))
            || rd.held(&debit)
        {
            continue;
        }
        let vats: BTreeSet<&str> = inv
            .as_deref()
            .unwrap_or("")
            .lines()
            .filter_map(|x| x.split('\t').nth(2))
            .collect();
        let dim = |k: &str| -> Result<Option<String>, AppError> { Ok(Some(col(r, k)?)) };
        v.lines.push(PastLine {
            voucher_id: id,
            voucher_no: v.no.clone(),
            date: v.date.clone(),
            line_no: col(r, "line_no")?,
            visible: v.visible,
            desc: col(r, "memo")?,
            invoice_no: v.invoices.first().map(|k| k.1.clone()).unwrap_or_default(),
            account: Some(debit),
            department: dim("department")?,
            expense_item: dim("expense_item")?,
            project: dim("project")?,
            contract: dim("contract")?,
            cost_object: dim("cost_object")?,
            statistic: dim("statistic")?,
            net: amount,
            vat_code: if vats.len() == 1 {
                vats.into_iter().next().unwrap_or("").to_owned()
            } else {
                String::new()
            },
            ..Default::default()
        });
    }
    out.retain(|v| !v.lines.is_empty());
    Ok(out)
}

async fn ledger_moves(
    c: &mut SqliteConnection,
    actor: &Actor,
    vs: &mut [PastVoucher],
    from: &str,
) -> Result<(), AppError> {
    let codes: BTreeSet<String> = vs
        .iter()
        .flat_map(|v| &v.lines)
        .filter_map(|l| l.account.clone())
        .filter(|a| a.starts_with('6') || a.starts_with('8'))
        .collect();
    if codes.is_empty() {
        return Ok(());
    }
    let list = serde_json::to_string(&codes).map_err(AppError::internal)?;
    let rows: Vec<(String, String, i64, String, String, String)> = sqlx::query_as(
        "SELECT k.code, d.code, l.amount, v.posting_date, v.voucher_no, v.voucher_type FROM json_each(?1) j \
         CROSS JOIN account k ON k.code = j.value CROSS JOIN voucher_line l ON l.credit_account = k.id \
         CROSS JOIN voucher v ON v.id = l.voucher_id CROSS JOIN account d ON d.id = l.debit_account \
         WHERE v.posting_date >= ?2 AND v.status = 'posted' AND v.reversed_by IS NULL AND v.reversal_of IS NULL \
         AND NOT EXISTS (SELECT 1 FROM trade_doc t WHERE t.voucher_id = v.id) ORDER BY v.posting_date LIMIT 20000",
    )
    .bind(list)
    .bind(from)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    for (credit, debit, amount, date, no, vt) in rows {
        if debit == credit || NORMAL_TRANSFER.iter().any(|p| debit.starts_with(p)) {
            continue;
        }
        let hit = vs
            .iter_mut()
            .flat_map(|v| &mut v.lines)
            .filter(|l| {
                l.moved.is_none()
                    && l.net == amount
                    && l.account.as_deref() == Some(credit.as_str())
                    && l.date <= date
            })
            .max_by(|a, b| a.date.cmp(&b.date));
        if let Some(l) = hit {
            let visible = VoucherType::new(&vt)
                .is_ok_and(|t| actor.has(Function::for_voucher_type(&t), Action::USE));
            l.moved = Some(Moved {
                account: debit,
                voucher_no: if visible { no } else { String::new() },
            });
        }
    }
    Ok(())
}

async fn other_sellers(
    c: &mut SqliteConnection,
    rd: &Reader<'_>,
    q: &SuggestQuery,
    from: &str,
    want: &[NameKey],
) -> Result<Vec<PastLine>, AppError> {
    let own = rd.tax.chars().take(10).collect::<String>();
    let names: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT name FROM (SELECT CASE WHEN l.seller_name = '' THEN l.description ELSE l.seller_name END AS name \
         FROM trade_doc t CROSS JOIN trade_line l ON l.voucher_id = t.voucher_id WHERE t.kind = 'purchase' AND t.doc_date >= ?1 \
         AND t.partner_id NOT IN (SELECT id FROM accounting_object WHERE substr(trim(tax_code), 1, 10) = ?2) \
         ORDER BY t.doc_date DESC LIMIT ?3)",
    )
    .bind(from)
    .bind(&own)
    .bind(MAX_OTHER_LINES)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let near: Vec<&String> = names
        .iter()
        .filter(|s| {
            let k = name_key(s, &q.seller_name);
            want.iter().any(|w| w.similar(&k, 70))
        })
        .collect();
    if near.is_empty() {
        return Ok(Vec::new());
    }
    let rows: Vec<(Vec<u8>, i64)> = sqlx::query_as(
        "SELECT l.voucher_id, l.line_no FROM trade_doc t CROSS JOIN trade_line l ON l.voucher_id = t.voucher_id \
         WHERE t.kind = 'purchase' AND t.doc_date >= ?1 \
         AND t.partner_id NOT IN (SELECT id FROM accounting_object WHERE substr(trim(tax_code), 1, 10) = ?2) \
         AND CASE WHEN l.seller_name = '' THEN l.description ELSE l.seller_name END IN (SELECT value FROM json_each(?3)) \
         ORDER BY t.doc_date DESC LIMIT ?4",
    )
    .bind(from)
    .bind(&own)
    .bind(serde_json::to_string(&near).map_err(AppError::internal)?)
    .bind(MAX_OTHER_VOUCHERS as i64 * 10)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut hits: Vec<(Vec<u8>, BTreeSet<i64>)> = Vec::new();
    for (id, n) in rows {
        let at = hits.iter().position(|h| h.0 == id);
        match at {
            Some(i) => {
                hits[i].1.insert(n);
            }
            None if hits.len() < MAX_OTHER_VOUCHERS => hits.push((id, BTreeSet::from([n]))),
            None => break,
        }
    }
    let mut out = Vec::new();
    for (id, lines) in hits {
        let sql = crate::sqlsafe::sql(&[
            DOC_COLS,
            "WHERE t.voucher_id = ?1 AND v.status = 'posted' AND v.reversed_by IS NULL AND v.reversal_of IS NULL",
        ]);
        if let Some(r) = sqlx::query(sql)
            .bind(id)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?
        {
            out.extend(
                rd.doc(c, &r)
                    .await?
                    .lines
                    .into_iter()
                    .filter(|l| lines.contains(&l.line_no)),
            );
        }
    }
    Ok(out)
}

async fn same_invoice(
    c: &mut SqliteConnection,
    actor: &Actor,
    q: &SuggestQuery,
) -> Result<Vec<RelatedVoucher>, AppError> {
    let tax: String = q.seller_tax_code.trim().chars().take(10).collect();
    type Row = (
        Vec<u8>,
        String,
        String,
        String,
        String,
        i64,
        String,
        String,
        i64,
        i64,
    );
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT v.id, v.voucher_no, v.voucher_type, v.posting_date, v.status, v.reversed_by IS NOT NULL, \
         COALESCE(v.cancelled_no, ''), COALESCE(v.cancel_reason, ''), \
         EXISTS (SELECT 1 FROM trade_doc t WHERE t.voucher_id = v.id), EXISTS (SELECT 1 FROM invoice_receipt r WHERE r.voucher_id = v.id) \
         FROM (SELECT DISTINCT voucher_id FROM invoice_line WHERE party_tax_code >= ?1 AND party_tax_code < ?1 || '~' \
           AND substr(party_tax_code, 1, 10) = ?1 AND series = ?2 AND ltrim(number, '0') = ltrim(?3, '0') AND direction = 'input') i \
         CROSS JOIN voucher v ON v.id = i.voucher_id ORDER BY v.posting_date DESC, v.voucher_no LIMIT 20",
    )
    .bind(&tax)
    .bind(q.series.trim())
    .bind(q.number.trim())
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let trade =
        actor.has(Function::Trade, Action::USE) || actor.has(Function::Purchase, Action::USE);
    let mut out = Vec::new();
    for (id, no, vt, date, status, reversed, cancelled_no, reason, is_trade, receipt) in rows {
        let kind = match (status.as_str(), reversed) {
            ("posted", 0) => "booked",
            ("posted", _) | ("cancelled", _) => "cancelled",
            _ => continue,
        };
        let visible = if is_trade != 0 || receipt != 0 {
            trade
        } else {
            VoucherType::new(&vt)
                .is_ok_and(|t| actor.has(Function::for_voucher_type(&t), Action::USE))
        };
        let shown = if cancelled_no.is_empty() {
            no
        } else {
            cancelled_no
        };
        out.push(RelatedVoucher {
            kind: kind.into(),
            voucher_id: if visible {
                VoucherId::from_uuid(uuid_of(&id)?).to_string()
            } else {
                String::new()
            },
            voucher_no: if visible { shown } else { String::new() },
            date,
            amount: 0,
            trade: is_trade != 0,
            reason: if visible { reason } else { String::new() },
        });
    }
    out.sort_by(|a, b| a.kind.cmp(&b.kind));
    Ok(out)
}

impl Db {
    pub(crate) async fn suggest_config(&self, _actor: &Actor) -> Result<SuggestConfig, AppError> {
        let mut r = self.read().await?;
        config(&mut r).await
    }

    pub(crate) async fn purchase_suggest(
        &self,
        actor: &Actor,
        q: &SuggestQuery,
    ) -> Result<SuggestAnswer, AppError> {
        let mut r = self.read().await?;
        let c = &mut *r;
        let mut cfg = config(c).await?;
        if cfg.mode == "fill" && q.show_only {
            cfg.mode = "show".into();
        }
        let mut ans = SuggestAnswer {
            mode: cfg.mode.clone(),
            months: cfg.months,
            ..Default::default()
        };
        if cfg.mode == "off" {
            return Ok(ans);
        }
        let base = vab_domain::dates::parse_date(q.date.trim())
            .unwrap_or_else(|_| vab_domain::dates::business_today());
        let from = d2s(months_before(base, cfg.months));
        let cat = catalog(c).await?;
        let merged = merges(c).await?;
        let rd = Reader {
            cat: &cat,
            merged: &merged,
            pending: crate::pairs::pending_pair(c).await?,
            tax: q.seller_tax_code.trim().to_owned(),
            may_trade: actor.has(Function::Trade, Action::USE)
                || actor.has(Function::Purchase, Action::USE),
        };
        let mut vs = Vec::new();
        if !rd.tax.is_empty() {
            vs = own_docs(c, &rd, &from).await?;
            vs.extend(other_vouchers(c, &rd, actor, &from).await?);
            ledger_moves(c, actor, &mut vs, &from).await?;
            ans.related = same_invoice(c, actor, q).await?;
        }
        ans.related
            .extend(related(&vs, q.net, q.gross, q.date.trim()));
        let heads: Vec<PastHead> = vs.iter().filter_map(|v| v.head.clone()).collect();
        let linked = link(vs, &q.old, &q.confirmed, &q.seller_name);
        let mut past = linked.lines;
        ans.maybe = linked.maybe;
        ans.portal = linked.stats;
        if cfg.others {
            let own: Vec<NameKey> = past
                .iter()
                .filter(|p| p.seller == Seller::Same)
                .map(|p| p.shown_name())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .map(|n| name_key(n, &q.seller_name))
                .collect();
            let want: Vec<NameKey> = q
                .lines
                .iter()
                .map(|l| name_key(&l.name, &q.seller_name))
                .filter(|k| !k.is_empty() && !own.iter().any(|o| o.similar(k, 60)))
                .collect();
            if !want.is_empty() {
                past.extend(other_sellers(c, &rd, q, &from, &want).await?);
            }
        }
        let s = suggest(&Input {
            cfg: &cfg,
            seller_name: &q.seller_name,
            lines: &q.lines,
            past: &past,
            heads: &heads,
            catalog: &cat,
            foreign: q.foreign,
        });
        ans.lines = s.lines;
        ans.doc_type = s.doc_type;
        ans.habits = s.habits;
        ans.vouchers = s.vouchers;
        Ok(ans)
    }
}

fn months_before(d: time::Date, n: u32) -> time::Date {
    let k = d.year() * 12 + i32::from(u8::from(d.month())) - 1 - n as i32;
    let (y, m) = (k.div_euclid(12), k.rem_euclid(12) as u8 + 1);
    time::Date::from_calendar_date(
        y,
        time::Month::try_from(m).unwrap_or(time::Month::January),
        1,
    )
    .unwrap_or(d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merged_items_follow_the_chain_and_conversions_read_like_the_screen() {
        let m: HashMap<String, String> =
            std::collections::BTreeMap::from([("A".into(), "B".into()), ("B".into(), "C".into())])
                .into_iter()
                .collect();
        assert_eq!(merged_code(&m, "A"), "C");
        assert_eq!(merged_code(&m, "X"), "X");
        assert_eq!(
            conversions("thùng=24; hộp = 6,5;sai;x=0"),
            [("thùng".to_owned(), 24.0), ("hộp".to_owned(), 6.5)]
        );
        assert_eq!(
            d2s(months_before(
                vab_domain::dates::parse_date("2026-12-26").unwrap(),
                24
            )),
            "2024-12-01"
        );
    }
}
