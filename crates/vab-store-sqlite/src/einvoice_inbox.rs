use crate::codec::*;
use crate::{Db, audit, db, in_tx};
use sqlx::SqliteConnection;
use sqlx::sqlite::SqliteRow;
use time::Date;
use vab_app::AppError;
use vab_app::trade::{EinvInboxRow, EinvItemMap, EinvRecord, EinvSkip, EinvUpsert, einv_doc_kind};
use vab_domain::VoucherId;

fn norm_number(s: &str) -> String {
    let t = s.trim().trim_start_matches('0');
    if t.is_empty() && !s.trim().is_empty() {
        "0".into()
    } else {
        t.to_owned()
    }
}

fn norm_key(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

macro_rules! doc_invoices {
    () => {
        "(SELECT d.voucher_id AS voucher_id, CASE d.kind WHEN 'sale' THEN 'output' ELSE 'input' END AS direction, \
          o.tax_code AS tax, TRIM(json_extract(i.input, '$.invoice.form_no')) AS form_no, \
          TRIM(json_extract(i.input, '$.invoice.series')) AS series, TRIM(json_extract(i.input, '$.invoice.number')) AS number \
          FROM trade_doc d JOIN trade_input i ON i.voucher_id = d.voucher_id \
          JOIN accounting_object o ON o.id = d.partner_id WHERE d.invoice_no <> '' \
          UNION ALL SELECT r.voucher_id, 'input', r.seller_tax_code, r.form_no, r.series, r.number FROM invoice_receipt r \
          UNION ALL SELECT p.voucher_id, 'input', o.tax_code, TRIM(json_extract(p.input, '$.invoice.form_no')), \
          TRIM(json_extract(p.input, '$.invoice.series')), TRIM(json_extract(p.input, '$.invoice.number')) \
          FROM purchase_cost p JOIN accounting_object o ON o.id = p.partner_id WHERE p.invoice_no <> '')"
    };
}

pub(crate) async fn invoice_booked(
    c: &mut SqliteConnection,
    (tax_code, form_no, series, number): (&str, &str, &str, &str),
    except: Option<VoucherId>,
    drafts: bool,
) -> Result<Option<String>, AppError> {
    let sql = concat!(
        "SELECT v.voucher_no FROM (SELECT voucher_id FROM invoice_line \
         WHERE role = 'goods' AND direction = 'input' AND party_tax_code = ?1 AND form_no = ?2 AND series = ?3 \
         AND ltrim(number, '0') = ltrim(?4, '0') \
         UNION ALL SELECT voucher_id FROM ",
        doc_invoices!(),
        " b WHERE b.direction = 'input' AND b.tax = ?1 AND b.form_no = ?2 AND b.series = ?3 \
         AND ltrim(b.number, '0') = ltrim(?4, '0')) x JOIN voucher v ON v.id = x.voucher_id \
         WHERE (v.status = 'posted' OR (?6 AND v.status <> 'cancelled')) AND v.reversed_by IS NULL \
         AND (?5 IS NULL OR v.id <> ?5) LIMIT 1"
    );
    sqlx::query_scalar(sql)
        .bind(tax_code)
        .bind(form_no)
        .bind(series)
        .bind(number)
        .bind(except.map(|v| v.blob()))
        .bind(drafts)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)
}

type Unlined = Vec<(String, String, String, String, String)>;

async fn unlined(c: &mut SqliteConnection) -> Result<Unlined, AppError> {
    let sql = concat!(
        "SELECT v.voucher_no, b.direction, b.tax, b.series, b.number FROM ",
        doc_invoices!(),
        " b JOIN voucher v ON v.id = b.voucher_id WHERE v.status = 'posted' AND v.reversed_by IS NULL \
         AND NOT EXISTS (SELECT 1 FROM invoice_line il WHERE il.voucher_id = b.voucher_id AND il.role = 'goods' \
         AND il.series = b.series AND ltrim(il.number, '0') = ltrim(b.number, '0')) ORDER BY v.voucher_no"
    );
    sqlx::query_as(sql).fetch_all(&mut *c).await.map_err(db)
}

fn unlined_nos<'a>(
    all: &'a Unlined,
    sold: bool,
    seller: &str,
    series: &str,
    number: &str,
) -> impl Iterator<Item = &'a str> {
    let ten = |s: &str| s.trim().chars().take(10).collect::<String>();
    let want = (ten(seller), series.trim().to_owned(), norm_number(number));
    all.iter()
        .filter(move |(_, dir, tax, ser, num)| {
            (dir == "output") == sold
                && (sold || ten(tax) == want.0)
                && *ser == want.1
                && norm_number(num) == want.2
        })
        .map(|x| x.0.as_str())
}

async fn fill_unlined(c: &mut SqliteConnection, rows: &mut [EinvInboxRow]) -> Result<(), AppError> {
    if rows.iter().all(|r| !r.voucher_no.is_empty()) {
        return Ok(());
    }
    let all = unlined(c).await?;
    for r in rows.iter_mut().filter(|r| r.voucher_no.is_empty()) {
        let found = unlined_nos(
            &all,
            r.direction == "sold",
            &r.seller_tax_code,
            &r.series,
            &r.number,
        )
        .next()
        .map(str::to_owned);
        if let Some(no) = found {
            r.voucher_no = no;
        }
    }
    Ok(())
}

fn row_of(r: &SqliteRow) -> Result<EinvInboxRow, AppError> {
    let hx: i64 = col(r, "has_xml")?;
    let hd: i64 = col(r, "has_detail")?;
    Ok(EinvInboxRow {
        id: col(r, "id")?,
        direction: col(r, "direction")?,
        source: col(r, "source")?,
        portal: col(r, "portal")?,
        seller_tax_code: col(r, "seller_tax_code")?,
        form_no: col(r, "form_no")?,
        series: col(r, "series")?,
        number: col(r, "number")?,
        issue_date: col(r, "issue_date")?,
        party_name: col(r, "party_name")?,
        party_tax_code: col(r, "party_tax_code")?,
        net_amount: col(r, "net_amount")?,
        vat_amount: col(r, "vat_amount")?,
        gross_amount: col(r, "gross_amount")?,
        gdt_status: col(r, "gdt_status")?,
        has_xml: hx != 0,
        has_detail: hd != 0,
        voucher_no: col(r, "voucher_no")?,
        invoice_status: col(r, "invoice_status")?,
        doc_kind: col(r, "doc_kind")?,
        currency: col(r, "currency")?,
        fx_rate: col(r, "fx_rate")?,
        buyer_tax_code: col(r, "buyer_tax_code")?,
        rel_nature: col(r, "rel_nature")?,
        rel_form_no: col(r, "rel_form_no")?,
        rel_series: col(r, "rel_series")?,
        rel_number: col(r, "rel_number")?,
        rel_date: col(r, "rel_date")?,
        buyer_mismatch: false,
    })
}

async fn put_ext(c: &mut SqliteConnection, id: i64, u: &EinvUpsert) -> Result<(), AppError> {
    let kind = if u.doc_kind.trim().is_empty() {
        einv_doc_kind(&u.form_no)
    } else {
        u.doc_kind.trim()
    };
    sqlx::query(
        "UPDATE einv_inbox SET doc_kind = ?2, \
         invoice_status = CASE WHEN ?3 = '' THEN invoice_status ELSE ?3 END, \
         currency = CASE WHEN ?4 = '' THEN currency ELSE ?4 END, \
         fx_rate = CASE WHEN ?5 = '' THEN fx_rate ELSE ?5 END, \
         buyer_tax_code = CASE WHEN ?6 = '' THEN buyer_tax_code ELSE ?6 END, \
         rel_nature = CASE WHEN ?9 = '' THEN rel_nature ELSE ?7 END, \
         rel_form_no = CASE WHEN ?9 = '' THEN rel_form_no ELSE ?8 END, \
         rel_number = CASE WHEN ?9 = '' THEN rel_number ELSE ?9 END, \
         rel_series = CASE WHEN ?9 = '' THEN rel_series ELSE ?10 END, \
         rel_date = CASE WHEN ?9 = '' THEN rel_date ELSE ?11 END WHERE id = ?1",
    )
    .bind(id)
    .bind(kind)
    .bind(u.invoice_status.trim())
    .bind(u.currency.trim())
    .bind(u.fx_rate.trim())
    .bind(u.buyer_tax_code.trim())
    .bind(u.rel_nature.trim())
    .bind(u.rel_form_no.trim())
    .bind(norm_number(&u.rel_number))
    .bind(u.rel_series.trim())
    .bind(u.rel_date.trim())
    .execute(&mut *c)
    .await
    .map_err(db)?;
    Ok(())
}

async fn upsert_in_tx(c: &mut SqliteConnection, u: &EinvUpsert) -> Result<(i64, bool), AppError> {
    if !matches!(u.direction.as_str(), "purchase" | "sold") {
        return Err(AppError::bad_request(
            "einv_direction",
            "Hướng hóa đơn phải là purchase (mua vào) hoặc sold (bán ra).",
        ));
    }
    let number = norm_number(&u.number);
    let (form, series, seller) = (
        u.form_no.trim().to_owned(),
        u.series.trim().to_owned(),
        u.seller_tax_code.trim().to_owned(),
    );
    if number.is_empty() || series.is_empty() || seller.is_empty() {
        return Err(AppError::bad_request(
            "einv_key",
            "Hóa đơn thiếu số, ký hiệu hoặc mã số thuế người bán.",
        ));
    }
    let existing: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM einv_inbox WHERE direction = ?1 AND seller_tax_code = ?2 AND form_no = ?3 AND series = ?4 AND number = ?5",
    )
    .bind(&u.direction)
    .bind(&seller)
    .bind(&form)
    .bind(&series)
    .bind(&number)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    let ts = t2s(now());
    let portal = if u.portal == "pos" { "pos" } else { "standard" };
    let source = match u.source.as_str() {
        "gdt" | "xml" | "tvan" => u.source.as_str(),
        _ => "xml",
    };
    match existing {
        Some(id) => {
            sqlx::query(
                "UPDATE einv_inbox SET issue_date = CASE WHEN ?2 = '' THEN issue_date ELSE ?2 END, \
                 party_name = CASE WHEN ?3 = '' THEN party_name ELSE ?3 END, \
                 party_tax_code = CASE WHEN ?4 = '' THEN party_tax_code ELSE ?4 END, \
                 net_amount = COALESCE(?5, net_amount), vat_amount = COALESCE(?6, vat_amount), gross_amount = COALESCE(?7, gross_amount), \
                 gdt_status = CASE WHEN ?8 = '' THEN gdt_status ELSE ?8 END, \
                 xml = COALESCE(?9, xml), detail_json = CASE WHEN ?10 = '' THEN detail_json ELSE ?10 END, \
                 source = CASE WHEN ?9 IS NOT NULL THEN ?11 ELSE source END, updated_at = ?12 WHERE id = ?1",
            )
            .bind(id)
            .bind(&u.issue_date)
            .bind(&u.party_name)
            .bind(&u.party_tax_code)
            .bind(u.net)
            .bind(u.vat)
            .bind(u.gross)
            .bind(&u.gdt_status)
            .bind(u.xml.as_deref())
            .bind(u.detail_json.as_deref().unwrap_or(""))
            .bind(source)
            .bind(&ts)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            put_ext(c, id, u).await?;
            Ok((id, false))
        }
        None => {
            let id: i64 = sqlx::query_scalar(
                "INSERT INTO einv_inbox (direction, source, portal, seller_tax_code, form_no, series, number, issue_date, party_name, \
                 party_tax_code, net_amount, vat_amount, gross_amount, gdt_status, xml, detail_json, created_at, updated_at) \
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?17) RETURNING id",
            )
            .bind(&u.direction)
            .bind(source)
            .bind(portal)
            .bind(&seller)
            .bind(&form)
            .bind(&series)
            .bind(&number)
            .bind(&u.issue_date)
            .bind(&u.party_name)
            .bind(&u.party_tax_code)
            .bind(u.net)
            .bind(u.vat)
            .bind(u.gross)
            .bind(&u.gdt_status)
            .bind(u.xml.as_deref())
            .bind(u.detail_json.as_deref().unwrap_or(""))
            .bind(&ts)
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
            put_ext(c, id, u).await?;
            Ok((id, true))
        }
    }
}

impl Db {
    pub async fn gdt_account_event(
        &self,
        by: &str,
        kind: &'static str,
        username: &str,
        detail: &str,
    ) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            audit::append(tx.c(), by, kind, username, detail).await?;
            Ok::<(), AppError>(())
        })
    }

    pub async fn einv_upsert_many(
        &self,
        items: &[EinvUpsert],
    ) -> Result<Vec<(i64, bool)>, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let mut out = Vec::with_capacity(items.len());
            for u in items {
                out.push(upsert_in_tx(c, u).await?);
            }
            Ok(out)
        })
    }

    pub async fn einv_list(
        &self,
        direction: &str,
        from: Date,
        to: Date,
        q: Option<&str>,
    ) -> Result<Vec<EinvInboxRow>, AppError> {
        let mut r = self.read().await?;
        let like = q
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| format!("%{}%", s.replace(['%', '_'], "")));
        let rows = sqlx::query(SELECT_LIST)
            .bind(direction)
            .bind(d2s(from))
            .bind(d2s(to))
            .bind(like)
            .fetch_all(&mut *r)
            .await
            .map_err(db)?;
        let mut out = rows.iter().map(row_of).collect::<Result<Vec<_>, _>>()?;
        fill_unlined(&mut r, &mut out).await?;
        Ok(out)
    }

    pub async fn einv_record(&self, id: i64) -> Result<EinvRecord, AppError> {
        let mut r = self.read().await?;
        let row = sqlx::query(SELECT_ONE)
            .bind(id)
            .fetch_optional(&mut *r)
            .await
            .map_err(db)?
            .ok_or_else(|| AppError::not_found("hóa đơn trong hộp chờ nhập"))?;
        let xml: Option<Vec<u8>> = col(&row, "xml")?;
        let mut one = [row_of(&row)?];
        fill_unlined(&mut r, &mut one).await?;
        let [one] = one;
        Ok(EinvRecord {
            row: one,
            xml,
            detail_json: col(&row, "detail_json")?,
        })
    }

    pub async fn einv_attach(
        &self,
        id: i64,
        xml: Option<&[u8]>,
        detail_json: Option<&str>,
    ) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            sqlx::query(
                "UPDATE einv_inbox SET xml = COALESCE(?2, xml), detail_json = COALESCE(?3, detail_json), updated_at = ?4 WHERE id = ?1",
            )
            .bind(id)
            .bind(xml)
            .bind(detail_json)
            .bind(t2s(now()))
            .execute(&mut *c)
            .await
            .map_err(db)?;
            Ok(())
        })
    }

    pub async fn einv_item_map_list(
        &self,
        seller_tax_code: &str,
    ) -> Result<Vec<EinvItemMap>, AppError> {
        let mut r = self.read().await?;
        let rows = sqlx::query(
            "SELECT seller_tax_code, seller_item_key, seller_item_name, unit, item_code, account FROM einv_item_map \
             WHERE seller_tax_code = ?1 ORDER BY uses DESC, updated_at DESC",
        )
        .bind(seller_tax_code.trim())
        .fetch_all(&mut *r)
        .await
        .map_err(db)?;
        rows.iter()
            .map(|x| {
                Ok(EinvItemMap {
                    seller_tax_code: col(x, "seller_tax_code")?,
                    seller_item_code: col(x, "seller_item_key")?,
                    seller_item_name: col(x, "seller_item_name")?,
                    unit: col(x, "unit")?,
                    item_code: col(x, "item_code")?,
                    account: col(x, "account")?,
                })
            })
            .collect()
    }

    pub async fn einv_item_map_put(&self, rows: &[EinvItemMap]) -> Result<usize, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let mut n = 0usize;
            for m in rows {
                let seller = m.seller_tax_code.trim();
                let key = if m.seller_item_code.trim().is_empty() {
                    norm_key(&m.seller_item_name)
                } else {
                    m.seller_item_code.trim().to_owned()
                };
                if seller.is_empty()
                    || key.is_empty()
                    || (m.item_code.trim().is_empty() && m.account.trim().is_empty())
                {
                    continue;
                }
                sqlx::query(
                    "INSERT INTO einv_item_map (seller_tax_code, seller_item_key, seller_item_name, unit, item_code, account, uses, updated_at) \
                     VALUES (?1,?2,?3,?4,?5,?6,1,?7) \
                     ON CONFLICT (seller_tax_code, seller_item_key) DO UPDATE SET seller_item_name = excluded.seller_item_name, \
                     unit = excluded.unit, item_code = excluded.item_code, account = excluded.account, \
                     uses = einv_item_map.uses + 1, updated_at = excluded.updated_at",
                )
                .bind(seller)
                .bind(&key)
                .bind(m.seller_item_name.trim())
                .bind(m.unit.trim())
                .bind(m.item_code.trim())
                .bind(m.account.trim())
                .bind(t2s(now()))
                .execute(&mut *c)
                .await
                .map_err(db)?;
                n += 1;
            }
            Ok(n)
        })
    }
}

impl Db {
    pub async fn einv_booked(
        &self,
        direction: &str,
        keys: &[(String, String, String)],
    ) -> Result<Vec<String>, AppError> {
        let mut r = self.read().await?;
        let extra = unlined(&mut r).await?;
        let sold = direction == "sold";
        let mut out = Vec::with_capacity(keys.len());
        for (seller, series, number) in keys {
            let tax: String = seller.trim().chars().take(10).collect();
            let v: Vec<String> = if direction == "sold" {
                sqlx::query_scalar(
                    "SELECT DISTINCT v.voucher_no FROM invoice_line il JOIN voucher v ON v.id = il.voucher_id \
                     WHERE v.status = 'posted' AND v.reversed_by IS NULL AND il.role = 'goods' AND il.direction = 'output' \
                     AND il.series = ?1 AND ltrim(il.number, '0') = ltrim(?2, '0') ORDER BY v.voucher_no LIMIT 20",
                )
                .bind(series.trim())
                .bind(number.trim())
                .fetch_all(&mut *r)
                .await
            } else {
                sqlx::query_scalar(
                    "SELECT DISTINCT v.voucher_no FROM invoice_line il CROSS JOIN voucher v ON v.id = il.voucher_id \
                     WHERE il.party_tax_code >= ?3 AND il.party_tax_code < ?3 || '~' AND substr(il.party_tax_code, 1, 10) = ?3 \
                     AND il.series = ?1 AND ltrim(il.number, '0') = ltrim(?2, '0') AND il.role = 'goods' AND il.direction = 'input' \
                     AND v.status = 'posted' AND v.reversed_by IS NULL ORDER BY v.voucher_no LIMIT 20",
                )
                .bind(series.trim())
                .bind(number.trim())
                .bind(&tax)
                .fetch_all(&mut *r)
                .await
            }
            .map_err(db)?;
            let mut v = v;
            for no in unlined_nos(&extra, sold, seller, series, number) {
                if !v.iter().any(|x| x == no) {
                    v.push(no.to_owned());
                }
            }
            out.push(v.join(", "));
        }
        Ok(out)
    }
}

fn skip_key(seller: &str, series: &str, number: &str) -> (String, String, String) {
    (
        seller.trim().chars().take(10).collect(),
        series.trim().to_uppercase(),
        norm_number(number),
    )
}

impl Db {
    pub async fn einv_skipped(
        &self,
        direction: &str,
        keys: &[(String, String, String)],
    ) -> Result<Vec<Option<EinvSkip>>, AppError> {
        let mut r = self.read().await?;
        let all: Vec<(String, String, String, String, String, String)> = sqlx::query_as(
            "SELECT seller, series, number, reason, created_by, created_at FROM einv_skip WHERE direction = ?1",
        )
        .bind(direction)
        .fetch_all(&mut *r)
        .await
        .map_err(db)?;
        let map: std::collections::HashMap<_, _> = all
            .into_iter()
            .map(|(a, b, n, reason, by, at)| ((a, b, n), EinvSkip { reason, by, at }))
            .collect();
        Ok(keys
            .iter()
            .map(|(a, b, n)| map.get(&skip_key(a, b, n)).cloned())
            .collect())
    }

    pub async fn einv_set_skip(
        &self,
        by: &str,
        direction: &str,
        keys: &[(String, String, String)],
        reason: Option<&str>,
    ) -> Result<(), AppError> {
        let reason = reason.map(str::trim);
        if reason.is_some_and(|s| s.is_empty() || s.chars().count() > 300) {
            return Err(AppError::bad_request(
                "invalid_input",
                "Nhập lý do không lập chứng từ, tối đa 300 ký tự.",
            ));
        }
        if reason.is_some()
            && let Some((i, no)) = self
                .einv_booked(direction, keys)
                .await?
                .into_iter()
                .enumerate()
                .find(|(_, v)| !v.is_empty())
        {
            return Err(AppError::conflict(
                "einv_booked",
                format!(
                    "Hóa đơn {} {} đã có chứng từ {no}, không đánh dấu bỏ qua được.",
                    keys[i].1, keys[i].2
                ),
            ));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            for (a, b, n) in keys {
                let (seller, series, number) = skip_key(a, b, n);
                if seller.is_empty() || series.is_empty() || number.is_empty() {
                    return Err(AppError::bad_request(
                        "einv_key",
                        "Hóa đơn thiếu số, ký hiệu hoặc mã số thuế người bán.",
                    ));
                }
                match reason {
                    Some(why) => {
                        sqlx::query(
                            "INSERT INTO einv_skip (direction, seller, series, number, reason, created_by, created_at) VALUES (?1,?2,?3,?4,?5,?6,?7) \
                             ON CONFLICT (direction, seller, series, number) DO UPDATE SET reason = excluded.reason, \
                             created_by = excluded.created_by, created_at = excluded.created_at",
                        )
                        .bind(direction)
                        .bind(&seller)
                        .bind(&series)
                        .bind(&number)
                        .bind(why)
                        .bind(by)
                        .bind(t2s(now()))
                        .execute(&mut *c)
                        .await
                        .map_err(db)?;
                    }
                    None => {
                        sqlx::query("DELETE FROM einv_skip WHERE direction = ?1 AND seller = ?2 AND series = ?3 AND number = ?4")
                            .bind(direction)
                            .bind(&seller)
                            .bind(&series)
                            .bind(&number)
                            .execute(&mut *c)
                            .await
                            .map_err(db)?;
                    }
                }
                let (kind, detail) = match reason {
                    Some(why) => ("einv_skipped", format!("{direction} {seller}: {why}")),
                    None => ("einv_unskipped", format!("{direction} {seller}")),
                };
                audit::append(c, by, kind, &format!("{series} {number}"), &detail).await?;
            }
            Ok::<(), AppError>(())
        })
    }
}

const SELECT_LIST: &str = concat!(
    "SELECT e.id, e.direction, e.source, e.portal, e.seller_tax_code, e.form_no, e.series, e.number, ",
    "e.issue_date, e.party_name, e.party_tax_code, e.net_amount, e.vat_amount, e.gross_amount, e.gdt_status, ",
    "e.invoice_status, e.doc_kind, e.currency, e.fx_rate, e.buyer_tax_code, e.rel_nature, e.rel_form_no, e.rel_series, e.rel_number, e.rel_date, ",
    "(e.xml IS NOT NULL) AS has_xml, (e.detail_json <> '') AS has_detail, ",
    "COALESCE((SELECT v.voucher_no FROM invoice_line il JOIN voucher v ON v.id = il.voucher_id ",
    "WHERE v.status = 'posted' AND v.reversed_by IS NULL AND il.role = 'goods' ",
    "AND il.direction = CASE e.direction WHEN 'purchase' THEN 'input' ELSE 'output' END ",
    "AND il.series = e.series AND ltrim(il.number, '0') = ltrim(e.number, '0') ",
    "AND (e.direction = 'sold' OR substr(il.party_tax_code, 1, 10) = substr(e.seller_tax_code, 1, 10)) ",
    "ORDER BY v.voucher_no LIMIT 1), '') AS voucher_no ",
    "FROM einv_inbox e WHERE e.direction = ?1 AND (e.issue_date = '' OR e.issue_date BETWEEN ?2 AND ?3) ",
    "AND (?4 IS NULL OR e.number LIKE ?4 OR e.series LIKE ?4 OR e.party_name LIKE ?4 OR e.party_tax_code LIKE ?4) ",
    "ORDER BY e.issue_date DESC, e.id DESC LIMIT 3000"
);

const SELECT_ONE: &str = concat!(
    "SELECT e.id, e.direction, e.source, e.portal, e.seller_tax_code, e.form_no, e.series, e.number, ",
    "e.issue_date, e.party_name, e.party_tax_code, e.net_amount, e.vat_amount, e.gross_amount, e.gdt_status, ",
    "e.invoice_status, e.doc_kind, e.currency, e.fx_rate, e.buyer_tax_code, e.rel_nature, e.rel_form_no, e.rel_series, e.rel_number, e.rel_date, e.xml, e.detail_json, ",
    "(e.xml IS NOT NULL) AS has_xml, (e.detail_json <> '') AS has_detail, ",
    "COALESCE((SELECT v.voucher_no FROM invoice_line il JOIN voucher v ON v.id = il.voucher_id ",
    "WHERE v.status = 'posted' AND v.reversed_by IS NULL AND il.role = 'goods' ",
    "AND il.direction = CASE e.direction WHEN 'purchase' THEN 'input' ELSE 'output' END ",
    "AND il.series = e.series AND ltrim(il.number, '0') = ltrim(e.number, '0') ",
    "AND (e.direction = 'sold' OR substr(il.party_tax_code, 1, 10) = substr(e.seller_tax_code, 1, 10)) ",
    "ORDER BY v.voucher_no LIMIT 1), '') AS voucher_no ",
    "FROM einv_inbox e WHERE e.id = ?1"
);
