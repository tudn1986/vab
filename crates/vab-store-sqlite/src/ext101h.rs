use crate::codec::*;
use crate::stock::{
    Lot, NewMove, insert_move, is_outflow, item_by_code, link_pair, lot_required, pks,
    pool_quantities, tag_lot,
};
use crate::vouchers::{act_in_tx, save_in_tx};
use crate::{Db, audit, db, in_tx};
use rust_decimal::Decimal;
use sqlx::SqliteConnection;
use std::collections::BTreeMap;
use time::Date;
use vab_app::AppError;
use vab_app::ext101h::*;
use vab_app::input::VoucherLineInput;
use vab_domain::ObjectId;
use vab_domain::permission::Actor;
use vab_domain::workflow::WorkflowAction;

mod refs;
use refs::*;

fn bad(msg: impl Into<String>) -> AppError {
    AppError::bad_request("invalid_input", msg)
}

fn clean_reason(s: &str) -> Result<String, AppError> {
    let t = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.is_empty() {
        return Err(bad("Hãy nhập lý do gộp."));
    }
    if t.chars().count() > 200 {
        return Err(bad("Lý do gộp tối đa 200 ký tự."));
    }
    Ok(t)
}

async fn check_transit(c: &mut SqliteConnection, code: &str) -> Result<(), AppError> {
    let n: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM account a WHERE a.code = ?1 AND a.active = 1 \
         AND NOT EXISTS (SELECT 1 FROM account k WHERE k.parent_id = a.id)",
    )
    .bind(code)
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    if n == 0 {
        return Err(bad(format!(
            "TK trung gian {code} không dùng để hạch toán được (không tồn tại, ngừng theo dõi hoặc còn tài khoản con)."
        )));
    }
    Ok(())
}

struct Obj {
    id: Vec<u8>,
    code: String,
    kind: String,
    active: bool,
}

async fn object(c: &mut SqliteConnection, code: &str) -> Result<Obj, AppError> {
    let r: Option<(Vec<u8>, String, String, i64)> =
        sqlx::query_as("SELECT id, code, kind, active FROM accounting_object WHERE code = ?1")
            .bind(code.trim())
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
    let (id, code, kind, active) = r.ok_or_else(|| AppError::not_found("đối tượng"))?;
    Ok(Obj {
        id,
        code,
        kind,
        active: active == 1,
    })
}

#[allow(clippy::too_many_arguments)]
async fn record(
    c: &mut SqliteConnection,
    actor: &Actor,
    kind: &str,
    from: &str,
    into: &str,
    input: &MergeInput,
    reason: &str,
    vouchers: &[String],
    moved: usize,
) -> Result<MergeView, AppError> {
    let at = t2s(now());
    sqlx::query(
        "INSERT INTO catalog_merge (kind, from_code, into_code, merge_date, reason, vouchers, moved, merged_by, merged_at) \
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
    )
    .bind(kind)
    .bind(from)
    .bind(into)
    .bind(d2s(input.date))
    .bind(reason)
    .bind(serde_json::to_string(vouchers).map_err(AppError::internal)?)
    .bind(moved as i64)
    .bind(&actor.username)
    .bind(&at)
    .execute(&mut *c)
    .await
    .map_err(db)?;
    audit::append(
        c,
        &actor.username,
        if kind == "object" {
            "object_merged"
        } else {
            "item_merged"
        },
        from,
        &format!("→ {into} ngày {}: {reason}", d2s(input.date)),
    )
    .await?;
    Ok(MergeView {
        kind: kind.to_owned(),
        from_code: from.to_owned(),
        into_code: into.to_owned(),
        date: d2s(input.date),
        reason: reason.to_owned(),
        vouchers: vouchers.to_vec(),
        moved,
        merged_by: actor.username.clone(),
        merged_at: at,
        balances: Vec::new(),
        refs: Vec::new(),
    })
}

async fn transit_of(
    c: &mut SqliteConnection,
    chosen: &str,
    per: &BTreeMap<String, i64>,
) -> Result<String, AppError> {
    if !per.contains_key(chosen) {
        check_transit(c, chosen).await?;
        return Ok(chosen.to_owned());
    }
    if chosen == "1388" {
        for a in ["3388", "1385", "3381", "1381", "331", "131"] {
            if !per.contains_key(a) && check_transit(c, a).await.is_ok() {
                return Ok(a.to_owned());
            }
        }
    }
    Err(bad(format!(
        "TK trung gian {chosen} trùng TK có số dư cần chuyển; hãy chọn TK trung gian khác."
    )))
}

async fn by_lot(
    c: &mut SqliteConnection,
    item: &[u8],
    warehouse: &[u8],
    account: &str,
    qty: Decimal,
) -> Result<Vec<(String, Option<String>, Decimal)>, AppError> {
    let rows: Vec<(String, Option<String>, String, String)> = sqlx::query_as(
        "SELECT m.lot_no, m.expiry, m.kind, m.qty FROM stock_move m JOIN stock_item i ON i.id = m.item_id \
         WHERE m.item_id = ?1 AND m.warehouse_id = ?2 AND COALESCE(m.inventory_account, i.inventory_account) = ?3 AND m.lot_no <> '' \
         ORDER BY m.move_date, m.id",
    )
    .bind(item)
    .bind(warehouse)
    .bind(account)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut lots: BTreeMap<String, (Option<String>, Decimal)> = BTreeMap::new();
    for (no, expiry, kind, q) in rows {
        let q: Decimal = q.parse().map_err(AppError::internal)?;
        let e = lots.entry(no).or_default();
        e.0 = e.0.take().or(expiry);
        e.1 += if is_outflow(&kind) { -q } else { q };
    }
    let mut lots: Vec<(String, Option<String>, Decimal)> = lots
        .into_iter()
        .filter(|(_, (_, q))| *q > Decimal::ZERO)
        .map(|(no, (expiry, q))| (no, expiry, q))
        .collect();
    lots.sort_by(|a, b| (a.1.is_none(), &a.1, &a.0).cmp(&(b.1.is_none(), &b.1, &b.0)));
    let mut left = qty;
    let mut out = Vec::new();
    for (no, expiry, q) in lots {
        let take = q.min(left);
        if take > Decimal::ZERO {
            left -= take;
            out.push((no, expiry, take));
        }
    }
    if left > Decimal::ZERO {
        out.push((String::new(), None, left));
    }
    Ok(out)
}

async fn finish(
    mut tx: crate::WriteTx,
    r: Result<MergeView, AppError>,
    preview: bool,
) -> Result<MergeView, AppError> {
    let r = match r {
        Ok(v) => crate::pairs::before_commit(tx.c())
            .await
            .map(|keep| (v, keep)),
        Err(e) => Err(e),
    };
    match r {
        Ok((v, true)) if !preview => {
            tx.commit().await?;
            Ok(v)
        }
        Ok((v, _)) => {
            tx.rollback().await;
            Ok(v)
        }
        Err(e) => {
            tx.rollback().await;
            Err(e)
        }
    }
}

async fn merge_object_in(
    c: &mut SqliteConnection,
    actor: &Actor,
    code: &str,
    input: &MergeInput,
) -> Result<MergeView, AppError> {
    let reason = clean_reason(&input.reason)?;
    let transit = input
        .transit
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("1388");
    crate::load::ensure_period_open(c, input.date).await?;
    let from = object(c, code).await?;
    let into = object(c, &input.into).await?;
    if from.id == into.id {
        return Err(bad("Mã giữ lại phải khác mã bị gộp."));
    }
    if !from.active {
        return Err(bad(format!("Đối tượng {} đã ngừng theo dõi.", from.code)));
    }
    if !into.active {
        return Err(bad(format!(
            "Đối tượng giữ lại {} đã ngừng theo dõi.",
            into.code
        )));
    }
    if from.kind != into.kind && from.kind != "other" && into.kind != "other" {
        return Err(bad(format!(
            "Hai đối tượng khác loại ({} là {}, {} là {}); chỉ gộp được đối tượng cùng loại.",
            from.code, from.kind, into.code, into.kind
        )));
    }
    let later: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id \
         WHERE l.object_id = ?1 AND e.voided = 0 AND e.posting_date > ?2",
    )
    .bind(&from.id)
    .bind(d2s(input.date))
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    if later > 0 {
        return Err(AppError::conflict(
            "merge_has_later_entries",
            format!(
                "Đối tượng {} còn phát sinh sau ngày {}; hãy chọn ngày gộp từ ngày phát sinh cuối trở đi.",
                from.code,
                d2s(input.date)
            ),
        ));
    }
    ensure_free(
        c,
        OBJECT_REFS,
        (&from.id, &from.code),
        (&into.id, &into.code),
    )
    .await?;
    sqlx::query(
        "INSERT OR IGNORE INTO object_role (object_id, role, active) \
         SELECT ?2, role, 1 FROM object_role WHERE object_id = ?1 AND active = 1",
    )
    .bind(&from.id)
    .bind(&into.id)
    .execute(&mut *c)
    .await
    .map_err(db)?;
    sqlx::query(
        "UPDATE object_role SET active = 1 WHERE object_id = ?2 AND role IN \
         (SELECT role FROM object_role WHERE object_id = ?1 AND active = 1)",
    )
    .bind(&from.id)
    .bind(&into.id)
    .execute(&mut *c)
    .await
    .map_err(db)?;
    let rows: Vec<(String, i64, Option<String>, Option<i64>)> = sqlx::query_as(
        "SELECT a.code, SUM(CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END), l.fc_currency, \
         SUM(CASE l.side WHEN 'D' THEN COALESCE(l.fc_original, 0) ELSE -COALESCE(l.fc_original, 0) END) \
         FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
         WHERE l.object_id = ?1 AND e.voided = 0 AND e.posting_date <= ?2 \
         AND a.code NOT GLOB '[5-9]*' AND a.code NOT LIKE '11%' \
         GROUP BY a.code, l.fc_currency ORDER BY a.code, l.fc_currency",
    )
    .bind(&from.id)
    .bind(d2s(input.date))
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut lines: Vec<(String, i64)> = Vec::new();
    for (acct, vnd, fc, orig) in rows {
        if fc.is_some() && orig.unwrap_or(0) != 0 {
            return Err(AppError::conflict(
                "merge_foreign_balance",
                format!(
                    "Đối tượng {} còn số dư nguyên tệ {} ở TK {acct}. Hãy thanh toán hoặc đánh giá lại và \
                     bù trừ số dư ngoại tệ trước khi gộp.",
                    from.code,
                    fc.unwrap_or_default()
                ),
            ));
        }
        if vnd != 0 {
            lines.push((acct, vnd));
        }
    }
    let mut per: BTreeMap<String, i64> = BTreeMap::new();
    for (a, v) in lines {
        *per.entry(a).or_insert(0) += v;
    }
    per.retain(|_, v| *v != 0);
    let mut vouchers = Vec::new();
    let moved = per.len();
    if !per.is_empty() {
        let transit = transit_of(c, transit, &per).await?;
        let from_obj = ObjectId::from_uuid(uuid_of(&from.id)?);
        let into_obj = ObjectId::from_uuid(uuid_of(&into.id)?);
        let mut vl = Vec::new();
        for (acct, bal) in &per {
            let amount = bal.abs();
            let memo = format!(
                "Gộp {} vào {}: chuyển số dư TK {acct}",
                from.code, into.code
            );
            let (d1, c1, d2, c2) = if *bal > 0 {
                (
                    (acct.clone(), Some(into_obj)),
                    (transit.clone(), Some(from_obj)),
                    (transit.clone(), Some(from_obj)),
                    (acct.clone(), Some(from_obj)),
                )
            } else {
                (
                    (acct.clone(), Some(from_obj)),
                    (transit.clone(), Some(from_obj)),
                    (transit.clone(), Some(from_obj)),
                    (acct.clone(), Some(into_obj)),
                )
            };
            for ((da, dobj), (ca, cobj)) in [(d1, c1), (d2, c2)] {
                vl.push(VoucherLineInput {
                    dong_only: false,
                    debit_account: None,
                    credit_account: None,
                    debit_code: Some(da),
                    credit_code: Some(ca),
                    amount: Some(amount),
                    original: None,
                    rate: None,
                    debit_object: dobj,
                    credit_object: cobj,
                    memo: memo.clone(),
                    tax: None,
                    dims: Default::default(),
                });
            }
        }
        let mut vi = pks(
            input.date,
            format!("Gộp đối tượng {} vào {}: {reason}", from.code, into.code),
            vl,
        );
        vi.object_id = Some(into_obj);
        let saved = save_in_tx(c, actor, None, &vi, None).await?;
        let posted = act_in_tx(
            c,
            actor,
            saved.voucher.id,
            WorkflowAction::SelfPost,
            "",
            None,
        )
        .await?;
        vouchers.push(posted.voucher.voucher_no.to_string());
    }
    let (old, new) = (
        (from.id.as_slice(), from.code.as_str()),
        (into.id.as_slice(), into.code.as_str()),
    );
    let mut refs = move_all(c, OBJECT_REFS, old, new).await?;
    refs.extend(move_recurring(c, &from.id, &into.id).await?);
    sqlx::query("UPDATE accounting_object SET active = 0 WHERE id = ?1")
        .bind(&from.id)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    sqlx::query("UPDATE object_role SET active = 0 WHERE object_id = ?1")
        .bind(&from.id)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    let mut done = record(
        c, actor, "object", &from.code, &into.code, input, &reason, &vouchers, moved,
    )
    .await?;
    done.balances = per
        .into_iter()
        .map(|(account, amount)| MergeBalance { account, amount })
        .collect();
    done.refs = refs;
    Ok(done)
}

async fn merge_item_in(
    c: &mut SqliteConnection,
    actor: &Actor,
    code: &str,
    input: &MergeInput,
) -> Result<MergeView, AppError> {
    let reason = clean_reason(&input.reason)?;
    crate::load::ensure_period_open(c, input.date).await?;
    let from = item_by_code(c, code).await?;
    let into = item_by_code(c, &input.into).await?;
    if from.id == into.id {
        return Err(bad("Mã giữ lại phải khác mã bị gộp."));
    }
    for it in [&from, &into] {
        if it.method == "specific" {
            return Err(bad(format!(
                "Mặt hàng {} tính giá đích danh: chưa gộp được (không chọn được lô).",
                it.code
            )));
        }
    }
    let units: Vec<(String,)> = sqlx::query_as("SELECT unit FROM stock_item WHERE id IN (?1, ?2)")
        .bind(&from.id)
        .bind(&into.id)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
    if units.len() == 2 && units[0].0.trim().to_lowercase() != units[1].0.trim().to_lowercase() {
        return Err(bad(format!(
            "Hai mặt hàng khác đơn vị tính ({} và {}); chỉ gộp được mặt hàng cùng đơn vị tính.",
            units[0].0, units[1].0
        )));
    }
    let later: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM stock_move WHERE item_id = ?1 AND move_date > ?2")
            .bind(&from.id)
            .bind(d2s(input.date))
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
    if later > 0 {
        return Err(AppError::conflict(
            "merge_has_later_entries",
            format!(
                "Mặt hàng {} còn phiếu nhập, xuất sau ngày {}; hãy chọn ngày gộp từ ngày phiếu cuối trở đi.",
                from.code,
                d2s(input.date)
            ),
        ));
    }
    let whs: Vec<(Vec<u8>, String)> = sqlx::query_as(
        "SELECT DISTINCT w.id, w.code FROM stock_move m JOIN warehouse w ON w.id = m.warehouse_id \
         WHERE m.item_id = ?1 ORDER BY w.code",
    )
    .bind(&from.id)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let (old, new) = (
        (from.id.as_slice(), from.code.as_str()),
        (into.id.as_slice(), into.code.as_str()),
    );
    ensure_free(c, ITEM_REFS, old, new).await?;
    let into_by_lot = lot_required(c, &into.code).await?;
    let memo = format!("Gộp mặt hàng {} vào {}: {reason}", from.code, into.code);
    let mut moved = 0usize;
    for (wh, wcode) in whs {
        let pools = pool_quantities(c, &from.id, &wh).await?;
        for (pool, qty) in pools {
            if qty < Decimal::ZERO {
                return Err(AppError::conflict(
                    "negative_stock",
                    format!(
                        "Mặt hàng {} đang âm kho ở kho {wcode} (TK {pool}); hãy xử lý trước khi gộp.",
                        from.code
                    ),
                ));
            }
            if qty == Decimal::ZERO {
                continue;
            }
            for (lot_no, expiry, qty) in by_lot(c, &from.id, &wh, &pool, qty).await? {
                if lot_no.is_empty() && into_by_lot {
                    return Err(AppError::bad_request(
                        "lot_required",
                        format!(
                            "{} theo dõi theo số lô, mà {} còn {} ở kho {wcode} không có số lô: gộp xong sẽ không xuất được. Hãy xuất số này rồi nhập lại có số lô, hoặc bỏ dấu theo dõi số lô ở {} trước khi gộp.",
                            into.code,
                            from.code,
                            qty.normalize(),
                            into.code
                        ),
                    ));
                }
                let lot = Lot { no: lot_no, expiry };
                let mut ids = [0i64; 2];
                for (i, (item, kind)) in [(&from.id, "transfer_out"), (&into.id, "transfer_in")]
                    .into_iter()
                    .enumerate()
                {
                    ids[i] = insert_move(
                        c,
                        actor,
                        NewMove {
                            item,
                            warehouse: &wh,
                            date: input.date,
                            kind,
                            qty,
                            amount: None,
                            voucher: None,
                            memo: &memo,
                            account: Some(&pool),
                        },
                    )
                    .await?;
                    tag_lot(c, ids[i], &lot).await?;
                }
                link_pair(c, ids[0], ids[1]).await?;
            }
            moved += 1;
        }
    }
    let mut refs = move_all(c, ITEM_REFS, old, new).await?;
    refs.extend(move_norms(c, old, new).await?);
    sqlx::query("UPDATE stock_item SET active = 0 WHERE id = ?1")
        .bind(&from.id)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    let mut done = record(
        c,
        actor,
        "item",
        &from.code,
        &into.code,
        input,
        &reason,
        &[],
        moved,
    )
    .await?;
    done.refs = refs;
    Ok(done)
}

impl Db {
    pub(crate) async fn merge_object(
        &self,
        actor: &Actor,
        code: &str,
        input: &MergeInput,
    ) -> Result<MergeView, AppError> {
        let mut tx = self.begin().await?;
        let r = merge_object_in(tx.c(), actor, code, input).await;
        finish(tx, r, input.preview).await
    }

    pub(crate) async fn merge_item(
        &self,
        actor: &Actor,
        code: &str,
        input: &MergeInput,
    ) -> Result<MergeView, AppError> {
        let mut tx = self.begin().await?;
        let r = merge_item_in(tx.c(), actor, code, input).await;
        finish(tx, r, input.preview).await
    }

    pub(crate) async fn list_merges(&self, _actor: &Actor) -> Result<Vec<MergeView>, AppError> {
        let mut c = self.read().await?;
        type Row = (
            String,
            String,
            String,
            String,
            String,
            String,
            i64,
            String,
            String,
        );
        let rows: Vec<Row> =
            sqlx::query_as(
                "SELECT kind, from_code, into_code, merge_date, reason, vouchers, moved, merged_by, merged_at \
                 FROM catalog_merge ORDER BY id DESC LIMIT 500",
            )
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
        Ok(rows
            .into_iter()
            .map(|r| MergeView {
                kind: r.0,
                from_code: r.1,
                into_code: r.2,
                date: r.3,
                reason: r.4,
                vouchers: serde_json::from_str(&r.5).unwrap_or_default(),
                moved: r.6.max(0) as usize,
                merged_by: r.7,
                merged_at: r.8,
                balances: Vec::new(),
                refs: Vec::new(),
            })
            .collect())
    }
}

impl Db {
    pub(crate) async fn save_currency(
        &self,
        actor: &Actor,
        input: &CurrencyInput,
    ) -> Result<vab_domain::money::Currency, AppError> {
        use vab_domain::money::{Conversion, Currency, CurrencyCode};
        let code = CurrencyCode::new(input.code.trim()).map_err(|_| {
            bad("Mã tiền tệ gồm đúng 3 chữ cái in hoa theo ISO 4217 (ví dụ USD, EUR, JPY).")
        })?;
        let name = input.name.split_whitespace().collect::<Vec<_>>().join(" ");
        if name.is_empty() || name.chars().count() > 100 {
            return Err(bad("Hãy nhập tên loại tiền (tối đa 100 ký tự)."));
        }
        if input.minor_units > 4 {
            return Err(bad("Số chữ số thập phân từ 0 đến 4."));
        }
        let conv = match input.conversion.as_deref().map(str::trim) {
            None | Some("") | Some("M") => Conversion::Multiply,
            Some("D") => Conversion::Divide,
            Some(o) => {
                return Err(bad(format!(
                    "Cách quy đổi phải là M hoặc D, không phải {o:?}."
                )));
            }
        };
        let cur = Currency {
            code,
            name,
            minor_units: input.minor_units,
            conversion: conv,
            active: input.active,
        };
        in_tx!(self, |tx| {
            let c = tx.c();
            let func: String = sqlx::query_scalar(
                "SELECT functional_currency FROM accounting_settings WHERE id = 1",
            )
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
            let old: Option<(i64, String)> =
                sqlx::query_as("SELECT minor_units, conversion FROM currency WHERE code = ?1")
                    .bind(cur.code.as_str())
                    .fetch_optional(&mut *c)
                    .await
                    .map_err(db)?;
            if cur.code.as_str() == func && !cur.active {
                return Err(bad("Không ngừng theo dõi được đồng tiền hạch toán."));
            }
            let conv_s = cur.conversion.as_char().to_string();
            match old {
                None => {
                    sqlx::query(
                        "INSERT INTO currency (code, name, minor_units, conversion, active) VALUES (?1, ?2, ?3, ?4, ?5)",
                    )
                    .bind(cur.code.as_str())
                    .bind(&cur.name)
                    .bind(i64::from(cur.minor_units))
                    .bind(&conv_s)
                    .bind(i64::from(cur.active))
                    .execute(&mut *c)
                    .await
                    .map_err(db)?;
                }
                Some((mu, cv)) => {
                    if mu != i64::from(cur.minor_units) || cv != conv_s {
                        let used: i64 =
                            sqlx::query_scalar("SELECT COUNT(*) FROM voucher WHERE currency = ?1")
                                .bind(cur.code.as_str())
                                .fetch_one(&mut *c)
                                .await
                                .map_err(db)?;
                        if used > 0 || cur.code.as_str() == func {
                            return Err(bad(
                                "Loại tiền đã có chứng từ (hoặc là đồng tiền hạch toán): không đổi được số chữ số thập phân hay cách quy đổi.",
                            ));
                        }
                    }
                    sqlx::query(
                        "UPDATE currency SET name = ?2, minor_units = ?3, conversion = ?4, active = ?5 WHERE code = ?1",
                    )
                    .bind(cur.code.as_str())
                    .bind(&cur.name)
                    .bind(i64::from(cur.minor_units))
                    .bind(&conv_s)
                    .bind(i64::from(cur.active))
                    .execute(&mut *c)
                    .await
                    .map_err(db)?;
                }
            }
            audit::append(
                c,
                &actor.username,
                "currency_saved",
                cur.code.as_str(),
                &format!(
                    "{} ({} số lẻ, {}){}",
                    cur.name,
                    cur.minor_units,
                    conv_s,
                    if cur.active {
                        ""
                    } else {
                        ", ngừng theo dõi"
                    }
                ),
            )
            .await?;
            Ok::<_, AppError>(cur.clone())
        })
    }
}

vab_app::ext101h_ops!(impl_port);

impl Db {
    pub fn ext101h(&self) -> vab_app::service::Ext101hService<'_, Db> {
        vab_app::service::Ext101hService::new(self)
    }
}
