use super::*;
use crate::stock::{
    MoveLink, NewMove, check_inventory_account, insert_linked_move, insert_move, parse_qty,
    warehouse_by_code,
};
use crate::{audit, in_tx};
use std::collections::BTreeSet;
use vab_app::stock::StockCancelInput;

struct LotState {
    arrived_qty: Decimal,
    arrived_value: i64,
    adjusted: i64,
    last_arrival: Option<String>,
    adjusted_after: bool,
}

async fn lot_state(
    c: &mut SqliteConnection,
    move_id: i64,
    as_of: Date,
) -> Result<LotState, AppError> {
    let arr: Vec<(String, Option<i64>, String)> = sqlx::query_as(
        "SELECT qty, amount, move_date FROM stock_move WHERE transit_of = ?1 AND move_date <= ?2",
    )
    .bind(move_id)
    .bind(d2s(as_of))
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut st = LotState {
        arrived_qty: Decimal::ZERO,
        arrived_value: 0,
        adjusted: 0,
        last_arrival: None,
        adjusted_after: false,
    };
    for (q, a, d) in arr {
        st.arrived_qty += q.parse::<Decimal>().map_err(AppError::internal)?;
        st.arrived_value += a.unwrap_or(0);
        if st.last_arrival.as_deref().is_none_or(|x| x < d.as_str()) {
            st.last_arrival = Some(d);
        }
    }
    let adj: Vec<(i64, String)> =
        sqlx::query_as("SELECT amount, move_date FROM stock_move WHERE adjust_of = ?1")
            .bind(move_id)
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
    for (a, d) in adj {
        if d <= d2s(as_of) {
            st.adjusted += a;
        } else {
            st.adjusted_after = true;
        }
    }
    Ok(st)
}

type OpenRow = (
    i64,
    String,
    String,
    String,
    Option<i64>,
    Option<Vec<u8>>,
    String,
    String,
    String,
    String,
);

pub(super) async fn open_rows(
    c: &mut SqliteConnection,
    as_of: Date,
    partner: Option<&str>,
) -> Result<Vec<TransitOpenRow>, AppError> {
    let rows: Vec<OpenRow> = sqlx::query_as(
        "SELECT m.id, m.move_date, COALESCE(m.inventory_account, i.inventory_account), m.qty, m.amount, m.voucher_id, \
         i.code, i.name, i.unit, w.code FROM stock_move m JOIN stock_item i ON i.id = m.item_id \
         JOIN warehouse w ON w.id = m.warehouse_id \
         WHERE m.kind = 'receipt' AND m.adjust_of IS NULL AND COALESCE(m.inventory_account, i.inventory_account) LIKE '151%' \
         AND m.move_date <= ?1 ORDER BY m.move_date, m.id",
    )
    .bind(d2s(as_of))
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let want = partner.map(str::trim).filter(|s| !s.is_empty());
    let mut out = Vec::new();
    for (id, date, acct, qty, amount, voucher, icode, iname, unit, wcode) in rows {
        let (vno, vid_s, pcode, pname) = match &voucher {
            Some(b) => {
                let vid = VoucherId::from_uuid(uuid_of(b)?);
                let (no, _) = voucher_state(c, vid).await?;
                let p: Option<(String, String)> = sqlx::query_as(
                    "SELECT o.code, o.name FROM trade_doc t JOIN accounting_object o ON o.id = t.partner_id WHERE t.voucher_id = ?1",
                )
                .bind(b)
                .fetch_optional(&mut *c)
                .await
                .map_err(db)?;
                let (pc, pn) = p.unwrap_or_default();
                (no, vid.to_string(), pc, pn)
            }
            None => (String::new(), String::new(), String::new(), String::new()),
        };
        if want.is_some_and(|w| w != pcode) {
            continue;
        }
        let q = qty.parse::<Decimal>().map_err(AppError::internal)?;
        let st = lot_state(c, id, as_of).await?;
        let rem = q - st.arrived_qty;
        if rem <= Decimal::ZERO {
            continue;
        }
        let value = amount.unwrap_or(0) + st.adjusted;
        out.push(TransitOpenRow {
            move_id: id,
            voucher_id: vid_s,
            voucher_no: vno,
            date,
            partner: pcode,
            partner_name: pname,
            item: icode,
            item_name: iname,
            unit,
            warehouse: wcode,
            account: acct,
            qty: q.normalize().to_string(),
            arrived_qty: st.arrived_qty.normalize().to_string(),
            remaining_qty: rem.normalize().to_string(),
            value,
            arrived_value: st.arrived_value,
            remaining_value: value - st.arrived_value,
        });
    }
    Ok(out)
}

#[allow(clippy::too_many_arguments)]
async fn insert_arrival_move(
    c: &mut SqliteConnection,
    actor: &Actor,
    item: &[u8],
    warehouse: &[u8],
    date: Date,
    issue: Option<i64>,
    qty: Decimal,
    amount: i64,
    voucher: VoucherId,
    memo: &str,
    account: &str,
) -> Result<i64, AppError> {
    let row = NewMove {
        item,
        warehouse,
        date,
        kind: if issue.is_some() { "issue" } else { "receipt" },
        qty,
        amount: Some(amount),
        voucher: Some(voucher),
        memo,
        account: Some(account),
    };
    match issue {
        Some(source) => insert_linked_move(c, actor, row, MoveLink::TransitOf(source)).await,
        None => insert_move(c, actor, row).await,
    }
}

struct Planned {
    transit: MoveRow,
    item_id: Vec<u8>,
    item_code: String,
    from_wh: Vec<u8>,
    to_wh: Vec<u8>,
    to_account: String,
    qty: Decimal,
    amount: i64,
}

#[allow(clippy::too_many_lines)]
async fn post_in_tx(
    c: &mut SqliteConnection,
    actor: &Actor,
    input: &TransitArrivalInput,
    request_id: Option<&str>,
) -> Result<TransitArrivalView, AppError> {
    if input.lines.is_empty() {
        return Err(bad("Chọn ít nhất một dòng hàng đi đường để nhập kho."));
    }
    if let Some(rid) = request_id.filter(|s| !s.is_empty()) {
        let again: Option<Vec<u8>> = sqlx::query_scalar(
            "SELECT a.voucher_id FROM transit_arrival a JOIN voucher v ON v.id = a.voucher_id \
             WHERE v.request_id IN (?1, ?2) AND v.created_by = ?3",
        )
        .bind(rid)
        .bind(format!("{}:{rid}", actor.user_id))
        .bind(actor.user_id.as_uuid().as_bytes().to_vec())
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?;
        if let Some(b) = again {
            return view_of(c, VoucherId::from_uuid(uuid_of(&b)?)).await;
        }
    }
    let mut seen = BTreeSet::new();
    let mut plan: Vec<Planned> = Vec::new();
    for (i, l) in input.lines.iter().enumerate() {
        let n = i + 1;
        if !seen.insert(l.receipt_move_id) {
            return Err(bad(format!(
                "Dòng {n}: phiếu hàng đi đường {} được chọn hai lần.",
                l.receipt_move_id
            )));
        }
        let t = find_move(c, l.receipt_move_id).await?;
        if t.kind != "receipt" || t.adjust_of.is_some() || !t.inventory_account.starts_with("151") {
            return Err(bad(format!(
                "Dòng {n}: phiếu kho {} không phải phiếu nhập hàng đi đường (TK 151).",
                t.id
            )));
        }
        if t.date > input.date {
            return Err(bad(format!(
                "Dòng {n}: hàng đi đường ghi ngày {}, sau ngày nhập kho {}.",
                d2s(t.date),
                d2s(input.date)
            )));
        }
        let (item_id, from_wh, code, method, _) = move_keys(c, t.id).await?;
        if method == "specific" {
            return Err(conflict(
                "transit_unsupported",
                format!(
                    "Dòng {n}: mặt hàng {code} tính giá đích danh, chưa hỗ trợ nhập kho hàng đi đường (không chọn được lô)."
                ),
            ));
        }
        let qty = parse_qty(&l.qty)?;
        let far = Date::from_calendar_date(9999, time::Month::December, 31).expect("max date");
        let all = lot_state(c, t.id, far).await?;
        if let Some(d) = all
            .last_arrival
            .as_deref()
            .filter(|d| *d > d2s(input.date).as_str())
        {
            return Err(conflict(
                "not_latest_arrival",
                format!(
                    "Dòng {n}: hàng đi đường {code} đã có lần nhập kho ngày {d}, sau ngày {}. Nhập theo thứ tự ngày.",
                    d2s(input.date)
                ),
            ));
        }
        let st = lot_state(c, t.id, input.date).await?;
        if st.adjusted_after {
            return Err(conflict(
                "has_dependents",
                format!(
                    "Dòng {n}: hàng đi đường {code} có điều chỉnh giá trị sau ngày {}; nhập kho từ ngày đó trở đi hoặc hủy chứng từ điều chỉnh.",
                    d2s(input.date)
                ),
            ));
        }
        let rem_qty = t.qty - st.arrived_qty;
        if qty > rem_qty {
            return Err(conflict(
                "insufficient_stock",
                format!(
                    "Dòng {n}: hàng đi đường {code} chỉ còn {} chưa về, không nhập kho {qty} được.",
                    rem_qty.normalize()
                ),
            ));
        }
        let rem_value = t.amount.unwrap_or(0) + st.adjusted - st.arrived_value;
        let amount = if qty == rem_qty {
            rem_value
        } else {
            use rust_decimal::prelude::ToPrimitive;
            (Decimal::from(rem_value) * qty / rem_qty)
                .round()
                .to_i64()
                .unwrap_or(0)
        };
        if amount < 0 {
            return Err(conflict(
                "stock_value_negative",
                format!("Dòng {n}: giá trị còn lại của hàng đi đường {code} âm ({rem_value})."),
            ));
        }
        if costed_issues_from(c, &item_id, &from_wh, &t.inventory_account, input.date).await? > 0 {
            return Err(conflict(
                "receipt_in_use",
                format!(
                    "Dòng {n}: đã tính giá vốn xuất kho {code} ở TK {} từ ngày {}: hủy lần tính giá vốn đó trước.",
                    t.inventory_account,
                    d2s(input.date)
                ),
            ));
        }
        let (to_wh, _) = warehouse_by_code(c, &l.warehouse).await?;
        let default_acct: String =
            sqlx::query_scalar("SELECT inventory_account FROM stock_item WHERE id = ?1")
                .bind(&item_id)
                .fetch_one(&mut *c)
                .await
                .map_err(db)?;
        let to_account = l
            .inventory_account
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map_or(default_acct, str::to_owned);
        if to_account.starts_with("151") {
            return Err(bad(format!(
                "Dòng {n}: TK kho nhận phải là TK kho (152, 153, 155, 156…), không phải {to_account}."
            )));
        }
        check_inventory_account(c, &to_account).await?;
        plan.push(Planned {
            transit: t,
            item_id,
            item_code: code,
            from_wh,
            to_wh,
            to_account,
            qty,
            amount,
        });
    }
    let mut lines = Vec::new();
    for p in &plan {
        if p.amount == 0 {
            continue;
        }
        lines.push(VoucherLineInput {
            debit_code: Some(p.to_account.clone()),
            credit_code: Some(p.transit.inventory_account.clone()),
            amount: Some(p.amount),
            memo: format!(
                "Nhập kho hàng đi đường {} {}",
                p.item_code,
                p.qty.normalize()
            ),
            ..Default::default()
        });
    }
    if lines.is_empty() {
        return Err(bad("Hàng đi đường chọn nhập kho không có giá trị."));
    }
    let memo = if input.memo.trim().is_empty() {
        "Nhập kho hàng mua đang đi đường".to_owned()
    } else {
        input.memo.trim().to_owned()
    };
    let (vid, _no, again) =
        post_voucher(c, actor, input.date, memo.clone(), None, lines, request_id).await?;
    if again {
        return view_of(c, vid).await;
    }
    for (i, p) in plan.iter().enumerate() {
        let m = format!(
            "Nhập kho hàng đi đường {} {}",
            p.item_code,
            p.qty.normalize()
        );
        let issue = insert_arrival_move(
            c,
            actor,
            &p.item_id,
            &p.from_wh,
            input.date,
            Some(p.transit.id),
            p.qty,
            p.amount,
            vid,
            &m,
            &p.transit.inventory_account,
        )
        .await?;
        let receipt = insert_arrival_move(
            c,
            actor,
            &p.item_id,
            &p.to_wh,
            input.date,
            None,
            p.qty,
            p.amount,
            vid,
            &m,
            &p.to_account,
        )
        .await?;
        for id in [issue, receipt] {
            crate::stock::copy_lot(c, p.transit.id, id).await?;
        }
        sqlx::query(
            "INSERT INTO transit_arrival_line (voucher_id, line_no, transit_move_id, issue_move_id, receipt_move_id, qty, amount) \
             VALUES (?1,?2,?3,?4,?5,?6,?7)",
        )
        .bind(vid_bytes(vid))
        .bind(i64::try_from(i + 1).unwrap_or(0))
        .bind(p.transit.id)
        .bind(issue)
        .bind(receipt)
        .bind(p.qty.to_string())
        .bind(p.amount)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    }
    sqlx::query("INSERT INTO transit_arrival (voucher_id, doc_date, memo) VALUES (?1,?2,?3)")
        .bind(vid_bytes(vid))
        .bind(d2s(input.date))
        .bind(&memo)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    let v = view_of(c, vid).await?;
    audit::append(
        c,
        &actor.username,
        "transit_arrival",
        &v.voucher_no,
        &format!("{} dòng", plan.len()),
    )
    .await?;
    Ok(v)
}

type LineRow = (i64, i64, Option<i64>, Option<i64>, String, i64);

async fn view_of(c: &mut SqliteConnection, vid: VoucherId) -> Result<TransitArrivalView, AppError> {
    let r: Option<(String, String)> =
        sqlx::query_as("SELECT doc_date, memo FROM transit_arrival WHERE voucher_id = ?1")
            .bind(vid_bytes(vid))
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
    let (date, memo) = r.ok_or_else(|| AppError::not_found("chứng từ nhập kho hàng đi đường"))?;
    let (no, active) = voucher_state(c, vid).await?;
    let rows: Vec<LineRow> = sqlx::query_as(
        "SELECT line_no, transit_move_id, issue_move_id, receipt_move_id, qty, amount FROM transit_arrival_line \
         WHERE voucher_id = ?1 ORDER BY line_no",
    )
    .bind(vid_bytes(vid))
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut lines = Vec::new();
    let mut total = 0i64;
    for (ln, tid, iss, rec, qty, amount) in rows {
        total += amount;
        let t: Option<(String, String, Option<Vec<u8>>)> = sqlx::query_as(
            "SELECT i.code, COALESCE(m.inventory_account, i.inventory_account), m.voucher_id FROM stock_move m \
             JOIN stock_item i ON i.id = m.item_id WHERE m.id = ?1",
        )
        .bind(tid)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?;
        let (item, from_account, src) = t.unwrap_or_default();
        let source_voucher_no = match src {
            Some(b) => {
                voucher_state(c, VoucherId::from_uuid(uuid_of(&b)?))
                    .await?
                    .0
            }
            None => String::new(),
        };
        let to: Option<(String, String)> = match rec {
            Some(id) => sqlx::query_as(
                "SELECT w.code, COALESCE(m.inventory_account, '') FROM stock_move m JOIN warehouse w ON w.id = m.warehouse_id WHERE m.id = ?1",
            )
            .bind(id)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?,
            None => None,
        };
        let (warehouse, account) = to.unwrap_or_default();
        lines.push(TransitArrivalLineView {
            line_no: ln,
            transit_move_id: tid,
            source_voucher_no,
            item,
            qty,
            amount,
            from_account,
            warehouse,
            account,
            issue_move_id: if active { iss } else { None },
            receipt_move_id: if active { rec } else { None },
        });
    }
    Ok(TransitArrivalView {
        voucher_id: vid.to_string(),
        voucher_no: no,
        date,
        memo,
        amount: total,
        lines,
        active,
    })
}

impl Db {
    pub(crate) async fn transit_open(
        &self,
        _actor: &Actor,
        as_of: Date,
        partner: Option<&str>,
    ) -> Result<Vec<TransitOpenRow>, AppError> {
        let mut r = self.read().await?;
        open_rows(&mut r, as_of, partner).await
    }

    pub(crate) async fn post_transit_arrival(
        &self,
        actor: &Actor,
        input: &TransitArrivalInput,
        request_id: Option<&str>,
    ) -> Result<TransitArrivalView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            post_in_tx(c, actor, input, request_id).await
        })
    }

    pub(crate) async fn list_transit_arrivals(
        &self,
        _actor: &Actor,
        from: Date,
        to: Date,
    ) -> Result<Vec<TransitArrivalView>, AppError> {
        let mut r = self.read().await?;
        let ids: Vec<Vec<u8>> = sqlx::query_scalar(
            "SELECT voucher_id FROM transit_arrival WHERE doc_date BETWEEN ?1 AND ?2 \
             AND NOT EXISTS (SELECT 1 FROM voucher v WHERE v.id = transit_arrival.voucher_id AND v.status = 'cancelled') ORDER BY doc_date DESC, voucher_id DESC LIMIT 1000",
        )
        .bind(d2s(from))
        .bind(d2s(to))
        .fetch_all(&mut *r)
        .await
        .map_err(db)?;
        let mut out = Vec::new();
        for b in ids {
            out.push(view_of(&mut r, VoucherId::from_uuid(uuid_of(&b)?)).await?);
        }
        Ok(out)
    }

    pub(crate) async fn get_transit_arrival(
        &self,
        _actor: &Actor,
        id: VoucherId,
    ) -> Result<TransitArrivalView, AppError> {
        let mut r = self.read().await?;
        view_of(&mut r, id).await
    }

    pub(crate) async fn cancel_transit_arrival(
        &self,
        actor: &Actor,
        id: VoucherId,
        input: &StockCancelInput,
    ) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let v = view_of(c, id).await?;
            if !v.active {
                return Err(conflict(
                    "already_reversed",
                    "Chứng từ đã được hủy hoặc bỏ ghi.",
                ));
            }
            for l in &v.lines {
                let Some(iss) = l.issue_move_id else { continue };
                let later: Option<String> = sqlx::query_scalar(
                    "SELECT v.voucher_no FROM stock_move m JOIN voucher v ON v.id = m.voucher_id \
                     WHERE m.transit_of = ?1 AND m.id <> ?2 AND (m.move_date > ?3 OR (m.move_date = ?3 AND m.id > ?2)) LIMIT 1",
                )
                .bind(l.transit_move_id)
                .bind(iss)
                .bind(&v.date)
                .fetch_optional(&mut *c)
                .await
                .map_err(db)?;
                if let Some(no) = later {
                    return Err(conflict(
                        "not_latest_arrival",
                        format!(
                            "Hàng đi đường {} đã có lần nhập kho sau ở chứng từ {no}: hủy chứng từ {no} trước.",
                            l.item
                        ),
                    ));
                }
                let m = find_move(c, iss).await?;
                let (item_id, wh, _, _, _) = move_keys(c, iss).await?;
                if costed_issues_from(c, &item_id, &wh, &m.inventory_account, m.date).await? > 0 {
                    return Err(conflict(
                        "receipt_in_use",
                        format!(
                            "Đã tính giá vốn xuất kho {} ở TK {} từ ngày {}: hủy lần tính giá vốn đó trước.",
                            l.item,
                            m.inventory_account,
                            d2s(m.date)
                        ),
                    ));
                }
                if let Some(rec) = l.receipt_move_id {
                    let rm = find_move(c, rec).await?;
                    crate::stock::ensure_receipt_editable(c, &rm).await?;
                }
            }
            reverse_voucher(c, actor, id, s2d(&v.date)?, input, true).await?;
            audit::append(
                c,
                &actor.username,
                "transit_arrival_cancelled",
                &v.voucher_no,
                &input.reason,
            )
            .await?;
            Ok::<(), AppError>(())
        })
    }
}
