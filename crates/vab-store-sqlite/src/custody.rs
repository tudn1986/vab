use crate::codec::*;
use crate::stock::{bad, parse_qty};
use crate::{Db, audit, db, in_tx};
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;
use sqlx::{Row, SqliteConnection};
use std::collections::BTreeMap;
use std::str::FromStr;
use time::Date;
use vab_app::AppError;
use vab_app::custody::*;
use vab_app::stock_doc::StockDocAction;
use vab_domain::permission::Actor;

vab_app::custody_ops!(impl_port);

impl Db {
    pub fn custody(&self) -> vab_app::service::CustodyService<'_, Db> {
        vab_app::service::CustodyService::new(self)
    }
}

type Key = (String, String, String, String, String);

struct Entry {
    doc_id: i64,
    line_no: i64,
    kind: String,
    doc_no: String,
    date: String,
    partner_name: String,
    item: String,
    name: String,
    expiry: Option<String>,
    qty: Decimal,
    value: i64,
    disposal: String,
    memo: String,
    key: Key,
    left_qty: Decimal,
    left_value: i64,
}

async fn walk(c: &mut SqliteConnection, to: Option<Date>) -> Result<Vec<Entry>, AppError> {
    let rows = sqlx::query(
        "SELECT d.id, d.kind, d.purpose, d.doc_no, d.doc_date, d.memo, o.code AS pcode, o.name AS pname, \
         l.line_no, l.item, l.name, l.unit, l.lot_no, l.expiry, l.qty, l.value, l.disposal, l.note \
         FROM custody_line l JOIN custody_doc d ON d.id = l.doc_id JOIN accounting_object o ON o.id = d.partner_id \
         WHERE d.status = 'posted' AND (?1 IS NULL OR d.doc_date <= ?1) \
         ORDER BY d.doc_date, CASE d.kind WHEN 'in' THEN 0 ELSE 1 END, d.id, l.line_no",
    )
    .bind(to.map(d2s))
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut run: BTreeMap<Key, (Decimal, i64)> = BTreeMap::new();
    let mut out = Vec::with_capacity(rows.len());
    for r in &rows {
        let item: String = col(r, "item")?;
        let name: String = col(r, "name")?;
        let key: Key = (
            col(r, "purpose")?,
            col(r, "pcode")?,
            if item.is_empty() {
                name.to_lowercase()
            } else {
                item.clone()
            },
            col(r, "unit")?,
            col(r, "lot_no")?,
        );
        let kind: String = col(r, "kind")?;
        let qty = Decimal::from_str(&col::<String>(r, "qty")?).map_err(AppError::internal)?;
        let left = run.entry(key.clone()).or_insert((Decimal::ZERO, 0));
        let value = if kind == "in" {
            let v: i64 = col(r, "value")?;
            *left = (left.0 + qty, left.1 + v);
            v
        } else {
            let v = if qty == left.0 || left.0.is_zero() {
                left.1
            } else {
                (Decimal::from(left.1) * qty / left.0)
                    .round_dp_with_strategy(0, rust_decimal::RoundingStrategy::MidpointAwayFromZero)
                    .to_i64()
                    .unwrap_or(0)
            };
            *left = (left.0 - qty, left.1 - v);
            v
        };
        let note: String = col(r, "note")?;
        out.push(Entry {
            doc_id: col(r, "id")?,
            line_no: col(r, "line_no")?,
            kind,
            doc_no: col(r, "doc_no")?,
            date: col(r, "doc_date")?,
            partner_name: col(r, "pname")?,
            item,
            name,
            expiry: col(r, "expiry")?,
            qty,
            value,
            disposal: col(r, "disposal")?,
            memo: if note.is_empty() {
                col(r, "memo")?
            } else {
                note
            },
            key,
            left_qty: left.0,
            left_value: left.1,
        });
    }
    Ok(out)
}

async fn ensure_covered(c: &mut SqliteConnection) -> Result<(), AppError> {
    let all = walk(c, None).await?;
    if let Some(e) = all.iter().find(|e| e.left_qty < Decimal::ZERO) {
        return Err(AppError::conflict(
            "custody_short",
            format!(
                "Phiếu {} ngày {} xuất {} {} của {} nhưng chỉ còn giữ {}.",
                e.doc_no,
                e.date,
                e.qty.normalize(),
                e.name,
                e.partner_name,
                (e.left_qty + e.qty).normalize()
            ),
        ));
    }
    Ok(())
}

fn text(s: &str, what: &str, max: usize) -> Result<String, AppError> {
    let t = s.trim();
    if t.chars().count() > max {
        return Err(bad(format!("{what} tối đa {max} ký tự.")));
    }
    Ok(t.to_owned())
}

fn rule(kind: &str) -> &'static str {
    if kind == "in" { "GN" } else { "GX" }
}

async fn taken(
    c: &mut SqliteConnection,
    kind: &str,
    no: &str,
    except: i64,
) -> Result<bool, AppError> {
    let n: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM custody_doc WHERE kind = ?1 AND doc_no = ?2 AND status <> 'cancelled' AND id <> ?3",
    )
    .bind(kind)
    .bind(no)
    .bind(except)
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    Ok(n > 0)
}

async fn number(
    c: &mut SqliteConnection,
    input: &CustodyInput,
    old: Option<(i64, String)>,
) -> Result<String, AppError> {
    let except = old.as_ref().map_or(0, |o| o.0);
    if let Some(n) = input
        .doc_no
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let no = vab_domain::numbering::VoucherNo::new(n)?.to_string();
        if taken(c, &input.kind, &no, except).await? {
            return Err(AppError::conflict(
                "slip_no_taken",
                format!("Số phiếu {no} đã dùng cho một phiếu khác."),
            ));
        }
        return Ok(no);
    }
    if let Some((_, no)) = old {
        return Ok(no);
    }
    let rule = crate::vouchers::rule_by_code(c, rule(&input.kind)).await?;
    let mut seq = crate::vouchers::counter_next(c, &rule, input.date).await?;
    loop {
        let no = rule
            .format(input.date, u64::try_from(seq).map_err(AppError::internal)?)?
            .to_string();
        seq += 1;
        if !taken(c, &input.kind, &no, 0).await? {
            crate::vouchers::set_counter(c, &rule, input.date, seq).await?;
            return Ok(no);
        }
    }
}

struct Clean {
    partner: Vec<u8>,
    person: String,
    contract: String,
    place: String,
    memo: String,
    lines: Vec<CustodyLine>,
}

async fn check(c: &mut SqliteConnection, input: &CustodyInput) -> Result<Clean, AppError> {
    let incoming = match input.kind.as_str() {
        "in" => true,
        "out" => false,
        _ => return Err(bad("Loại phiếu phải là nhận hoặc xuất hàng giữ hộ.")),
    };
    if !matches!(input.purpose.as_str(), "keep" | "process" | "consign") {
        return Err(bad(
            "Chọn hình thức: giữ hộ, nhận gia công hoặc nhận bán hộ.",
        ));
    }
    let ctx = crate::posting::context_for(c, input.date, None).await?;
    vab_domain::posting::check_period(&ctx, input.date)?;
    let partner = crate::stock::object_by_code(c, Some(&input.partner))
        .await?
        .ok_or_else(|| bad("Chọn chủ hàng (đối tượng gửi hàng)."))?;
    if input.lines.is_empty() {
        return Err(bad("Phiếu chưa có dòng hàng nào."));
    }
    if input.lines.len() > 300 {
        return Err(bad("Một phiếu có tối đa 300 dòng hàng."));
    }
    let mut lines = Vec::with_capacity(input.lines.len());
    for (i, l) in input.lines.iter().enumerate() {
        let n = i + 1;
        let qty = parse_qty(&l.qty).map_err(|mut e| {
            e.message_vi = format!("Dòng {n}: {}", e.message_vi);
            e
        })?;
        let item = l.item.trim().to_owned();
        let (mut name, mut unit) = (
            text(&l.name, "Tên hàng", 200)?,
            text(&l.unit, "Đơn vị tính", 30)?,
        );
        if !item.is_empty() {
            let (n1, u1): (String, String) =
                sqlx::query_as("SELECT name, unit FROM stock_item WHERE code = ?1")
                    .bind(&item)
                    .fetch_optional(&mut *c)
                    .await
                    .map_err(db)?
                    .ok_or_else(|| {
                        bad(format!(
                            "Dòng {n}: mặt hàng {item} không có trong danh mục."
                        ))
                    })?;
            if name.is_empty() {
                name = n1;
            }
            unit = u1;
        }
        if name.is_empty() {
            return Err(bad(format!("Dòng {n}: nhập tên hàng hoặc chọn mã hàng.")));
        }
        if l.value < 0 {
            return Err(bad(format!("Dòng {n}: giá trị không được âm.")));
        }
        let disposal = match (incoming, l.disposal.trim()) {
            (true, _) => "",
            (false, "" | "returned") => "returned",
            (false, d @ ("used" | "sold" | "lost")) => d,
            _ => return Err(bad(format!("Dòng {n}: chọn lý do xuất hàng."))),
        };
        let lot = crate::stock::clean_lot(n, &l.lot_no, l.expiry.as_deref())?;
        lines.push(CustodyLine {
            item,
            name,
            unit,
            lot_no: lot.no,
            expiry: lot.expiry,
            qty: qty.to_string(),
            value: if incoming { l.value } else { 0 },
            disposal: disposal.to_owned(),
            note: text(&l.note, "Ghi chú dòng", 300)?,
        });
    }
    Ok(Clean {
        partner: partner.blob(),
        person: text(&input.person, "Người giao, nhận", 150)?,
        contract: text(&input.contract, "Số hợp đồng", 100)?,
        place: text(&input.place, "Nơi để hàng", 150)?,
        memo: text(&input.memo, "Diễn giải", 500)?,
        lines,
    })
}

async fn put_lines(
    c: &mut SqliteConnection,
    id: i64,
    lines: &[CustodyLine],
) -> Result<(), AppError> {
    sqlx::query("DELETE FROM custody_line WHERE doc_id = ?1")
        .bind(id)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    for (i, l) in lines.iter().enumerate() {
        sqlx::query(
            "INSERT INTO custody_line (doc_id, line_no, item, name, unit, lot_no, expiry, qty, value, disposal, note) \
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
        )
        .bind(id)
        .bind(i64::try_from(i + 1).map_err(AppError::internal)?)
        .bind(&l.item)
        .bind(&l.name)
        .bind(&l.unit)
        .bind(&l.lot_no)
        .bind(&l.expiry)
        .bind(&l.qty)
        .bind(l.value)
        .bind(&l.disposal)
        .bind(&l.note)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    }
    Ok(())
}

async fn docs(
    c: &mut SqliteConnection,
    from: Option<Date>,
    to: Option<Date>,
    only: Option<i64>,
) -> Result<Vec<CustodyDoc>, AppError> {
    let values: BTreeMap<(i64, i64), i64> = walk(c, None)
        .await?
        .into_iter()
        .map(|e| ((e.doc_id, e.line_no), e.value))
        .collect();
    let rows = sqlx::query(
        "SELECT d.*, o.code AS pcode, o.name AS pname, u.display_name AS maker FROM custody_doc d \
         JOIN accounting_object o ON o.id = d.partner_id JOIN app_user u ON u.id = d.created_by \
         WHERE (?1 IS NULL OR d.doc_date >= ?1) AND (?2 IS NULL OR d.doc_date <= ?2) AND (?3 IS NULL OR d.id = ?3) \
         ORDER BY d.doc_date DESC, d.id DESC",
    )
    .bind(from.map(d2s))
    .bind(to.map(d2s))
    .bind(only)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut out = Vec::with_capacity(rows.len());
    for r in &rows {
        let id: i64 = col(r, "id")?;
        let mut lines = Vec::new();
        for l in sqlx::query("SELECT * FROM custody_line WHERE doc_id = ?1 ORDER BY line_no")
            .bind(id)
            .fetch_all(&mut *c)
            .await
            .map_err(db)?
        {
            let line_no: i64 = col(&l, "line_no")?;
            let stored: i64 = l.try_get("value").map_err(db)?;
            lines.push(CustodyLine {
                item: col(&l, "item")?,
                name: col(&l, "name")?,
                unit: col(&l, "unit")?,
                lot_no: col(&l, "lot_no")?,
                expiry: col(&l, "expiry")?,
                qty: col(&l, "qty")?,
                value: values.get(&(id, line_no)).copied().unwrap_or(stored),
                disposal: col(&l, "disposal")?,
                note: col(&l, "note")?,
            });
        }
        out.push(CustodyDoc {
            id,
            kind: col(r, "kind")?,
            purpose: col(r, "purpose")?,
            doc_no: col(r, "doc_no")?,
            date: col(r, "doc_date")?,
            partner: col(r, "pcode")?,
            partner_name: col(r, "pname")?,
            person: col(r, "person")?,
            contract: col(r, "contract")?,
            place: col(r, "place")?,
            memo: col(r, "memo")?,
            status: col(r, "status")?,
            cancel_reason: col(r, "cancel_reason")?,
            version: col(r, "version")?,
            created_by: col(r, "maker")?,
            value: lines.iter().map(|l| l.value).sum(),
            lines,
        });
    }
    Ok(out)
}

async fn one(c: &mut SqliteConnection, id: i64) -> Result<CustodyDoc, AppError> {
    docs(c, None, None, Some(id))
        .await?
        .pop()
        .ok_or_else(|| AppError::not_found("phiếu hàng giữ hộ"))
}

fn range(from: Date, to: Date) -> Result<(), AppError> {
    if from > to {
        return Err(bad("Từ ngày phải trước hoặc bằng đến ngày."));
    }
    Ok(())
}

impl Db {
    pub(crate) async fn custody_docs(
        &self,
        _actor: &Actor,
        from: Date,
        to: Date,
    ) -> Result<Vec<CustodyDoc>, AppError> {
        range(from, to)?;
        let mut c = self.read().await?;
        docs(&mut c, Some(from), Some(to), None).await
    }

    pub(crate) async fn custody_doc(
        &self,
        _actor: &Actor,
        id: i64,
    ) -> Result<CustodyDoc, AppError> {
        let mut c = self.read().await?;
        one(&mut c, id).await
    }

    pub(crate) async fn custody_create(
        &self,
        actor: &Actor,
        input: &CustodyInput,
        request_id: Option<&str>,
    ) -> Result<CustodyDoc, AppError> {
        let key = request_id.map(str::trim).filter(|k| !k.is_empty());
        if key.is_some_and(|k| k.chars().count() > 100) {
            return Err(bad("Khóa chống gửi trùng dài tối đa 100 ký tự."));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            if let Some(k) = key {
                let again: Option<i64> = sqlx::query_scalar(
                    "SELECT id FROM custody_doc WHERE created_by = ?1 AND request_id = ?2",
                )
                .bind(actor.user_id.blob())
                .bind(k)
                .fetch_optional(&mut *c)
                .await
                .map_err(db)?;
                if let Some(id) = again {
                    return one(c, id).await;
                }
            }
            let v = check(c, input).await?;
            let no = number(c, input, None).await?;
            let id = sqlx::query(
                "INSERT INTO custody_doc (kind, purpose, doc_no, doc_date, partner_id, person, contract, place, memo, status, request_id, \
                 created_by, created_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,'posted',?10,?11,?12)",
            )
            .bind(&input.kind)
            .bind(&input.purpose)
            .bind(&no)
            .bind(d2s(input.date))
            .bind(&v.partner)
            .bind(&v.person)
            .bind(&v.contract)
            .bind(&v.place)
            .bind(&v.memo)
            .bind(key)
            .bind(actor.user_id.blob())
            .bind(t2s(now()))
            .execute(&mut *c)
            .await
            .map_err(db)?
            .last_insert_rowid();
            put_lines(c, id, &v.lines).await?;
            ensure_covered(c).await?;
            audit::append(c, &actor.username, "custody_created", &no, &input.purpose).await?;
            one(c, id).await
        })
    }

    pub(crate) async fn custody_update(
        &self,
        actor: &Actor,
        id: i64,
        input: &CustodyInput,
    ) -> Result<CustodyDoc, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let old = one(c, id).await?;
            if old.status == "cancelled" {
                return Err(AppError::conflict(
                    "slip_cancelled",
                    format!("Phiếu {} đã hủy, không sửa được.", old.doc_no),
                ));
            }
            if input.version.is_some_and(|v| v != old.version) {
                return Err(AppError::conflict(
                    "version_conflict",
                    "Phiếu đã được người khác sửa. Hãy tải lại.",
                ));
            }
            if input.kind != old.kind {
                return Err(bad("Không đổi được loại phiếu."));
            }
            let ctx = crate::posting::context_for(c, s2d(&old.date)?, None).await?;
            vab_domain::posting::check_period(&ctx, s2d(&old.date)?)?;
            let v = check(c, input).await?;
            let no = number(c, input, Some((id, old.doc_no.clone()))).await?;
            sqlx::query(
                "UPDATE custody_doc SET purpose = ?2, doc_no = ?3, doc_date = ?4, partner_id = ?5, person = ?6, contract = ?7, place = ?8, \
                 memo = ?9, version = version + 1 WHERE id = ?1",
            )
            .bind(id)
            .bind(&input.purpose)
            .bind(&no)
            .bind(d2s(input.date))
            .bind(&v.partner)
            .bind(&v.person)
            .bind(&v.contract)
            .bind(&v.place)
            .bind(&v.memo)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            put_lines(c, id, &v.lines).await?;
            ensure_covered(c).await?;
            audit::append(c, &actor.username, "custody_updated", &no, &input.purpose).await?;
            one(c, id).await
        })
    }

    pub(crate) async fn custody_cancel(
        &self,
        actor: &Actor,
        id: i64,
        input: &StockDocAction,
    ) -> Result<CustodyDoc, AppError> {
        let reason = text(&input.reason, "Lý do", 500)?;
        if reason.is_empty() {
            return Err(AppError::bad_request(
                "reason_required",
                "Phải nhập lý do hủy phiếu hàng giữ hộ.",
            ));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let old = one(c, id).await?;
            if old.status == "cancelled" {
                return Err(AppError::conflict(
                    "slip_cancelled",
                    format!("Phiếu {} đã hủy.", old.doc_no),
                ));
            }
            let ctx = crate::posting::context_for(c, s2d(&old.date)?, None).await?;
            vab_domain::posting::check_period(&ctx, s2d(&old.date)?)?;
            sqlx::query(
                "UPDATE custody_doc SET status = 'cancelled', cancelled_at = ?2, cancel_reason = ?3, version = version + 1 WHERE id = ?1",
            )
            .bind(id)
            .bind(t2s(now()))
            .bind(&reason)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            ensure_covered(c).await?;
            audit::append(
                c,
                &actor.username,
                "custody_cancelled",
                &old.doc_no,
                &reason,
            )
            .await?;
            one(c, id).await
        })
    }

    pub(crate) async fn custody_balance(
        &self,
        _actor: &Actor,
        from: Date,
        to: Date,
    ) -> Result<Vec<CustodyBalance>, AppError> {
        range(from, to)?;
        let mut c = self.read().await?;
        #[derive(Default)]
        struct Sum {
            name: String,
            partner_name: String,
            item: String,
            expiry: Option<String>,
            open: (Decimal, i64),
            inn: (Decimal, i64),
            out: (Decimal, i64),
        }
        let first = d2s(from);
        let mut per: BTreeMap<Key, Sum> = BTreeMap::new();
        for e in walk(&mut c, Some(to)).await? {
            let s = per.entry(e.key).or_default();
            s.name = e.name;
            s.partner_name = e.partner_name;
            s.item = e.item;
            if e.expiry.is_some() {
                s.expiry = e.expiry;
            }
            let incoming = e.kind == "in";
            let slot = if e.date < first {
                let sign = if incoming { 1 } else { -1 };
                s.open.0 += e.qty * Decimal::from(sign);
                s.open.1 += e.value * sign;
                continue;
            } else if incoming {
                &mut s.inn
            } else {
                &mut s.out
            };
            slot.0 += e.qty;
            slot.1 += e.value;
        }
        let show = |d: Decimal| d.normalize().to_string();
        Ok(per
            .into_iter()
            .filter(|(_, s)| !(s.open.0.is_zero() && s.inn.0.is_zero() && s.out.0.is_zero()))
            .map(|((purpose, partner, _, unit, lot_no), s)| CustodyBalance {
                purpose,
                partner,
                partner_name: s.partner_name,
                item: s.item,
                name: s.name,
                unit,
                lot_no,
                expiry: s.expiry,
                opening_qty: show(s.open.0),
                opening_value: s.open.1,
                in_qty: show(s.inn.0),
                in_value: s.inn.1,
                out_qty: show(s.out.0),
                out_value: s.out.1,
                closing_qty: show(s.open.0 + s.inn.0 - s.out.0),
                closing_value: s.open.1 + s.inn.1 - s.out.1,
            })
            .collect())
    }

    pub(crate) async fn custody_entries(
        &self,
        _actor: &Actor,
        from: Date,
        to: Date,
    ) -> Result<Vec<CustodyEntry>, AppError> {
        range(from, to)?;
        let mut c = self.read().await?;
        let first = d2s(from);
        let show = |d: Decimal| d.normalize().to_string();
        Ok(walk(&mut c, Some(to))
            .await?
            .into_iter()
            .filter(|e| e.date >= first)
            .map(|e| CustodyEntry {
                doc_id: e.doc_id,
                doc_no: e.doc_no,
                date: e.date,
                kind: e.kind,
                purpose: e.key.0,
                partner: e.key.1,
                partner_name: e.partner_name,
                item: e.item,
                name: e.name,
                unit: e.key.3,
                lot_no: e.key.4,
                qty: show(e.qty),
                value: e.value,
                disposal: e.disposal,
                left_qty: show(e.left_qty),
                left_value: e.left_value,
                memo: e.memo,
            })
            .collect())
    }
}
