use crate::codec::*;
use crate::stock::{
    Affected, MoveLink, MoveRow, NewMove, bad, delete_moves, find_move, insert_linked_move,
    receipt_needed,
};
use crate::trade::{Kind, settle_account};
use crate::vouchers::{act_in_tx, save_in_tx};
use crate::{Db, db};
use rust_decimal::Decimal;
use sqlx::SqliteConnection;
use time::Date;
use vab_app::AppError;
use vab_app::input::VoucherLineInput;
use vab_app::purchase::*;
use vab_app::stock::StockCancelInput;
use vab_app::trade::TradeView;
use vab_app::trade::{TradeDims, TradeInput};
use vab_domain::permission::Actor;
use vab_domain::workflow::WorkflowAction;
use vab_domain::{DimKind, Dims, ObjectId, VoucherId, VoucherStatus};

mod cost;
mod foreign;
mod precustoms;
pub(crate) use precustoms::{drop_linked, line_shares, post_linked};
mod receipt;
mod reports;
mod transit;

vab_app::purchase_ops!(impl_port);

impl Db {
    pub fn purchase(&self) -> vab_app::service::PurchaseService<'_, Db> {
        vab_app::service::PurchaseService::new(self)
    }
}

pub(crate) fn vid_bytes(v: VoucherId) -> Vec<u8> {
    v.as_uuid().as_bytes().to_vec()
}

pub(crate) fn parse_vid(s: &str) -> Result<VoucherId, AppError> {
    s.trim().parse::<VoucherId>().map_err(AppError::from)
}

fn conflict(code: &'static str, msg: impl Into<String>) -> AppError {
    AppError::conflict(code, msg)
}

pub(crate) async fn employee_by_code(
    c: &mut SqliteConnection,
    code: Option<&str>,
) -> Result<Option<ObjectId>, AppError> {
    let Some(code) = code.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let id: Option<Vec<u8>> = sqlx::query_scalar(
        "SELECT o.id FROM accounting_object o WHERE o.code = ?1 AND o.active = 1 AND (o.kind = 'employee' \
         OR EXISTS (SELECT 1 FROM object_role r WHERE r.object_id = o.id AND r.role = 'employee' AND r.active = 1))",
    )
    .bind(code)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    match id {
        Some(b) => Ok(Some(ObjectId::from_uuid(uuid_of(&b)?))),
        None => Err(bad(format!(
            "Nhân viên mua hàng {code} không có hoặc không phải đối tượng nhân viên."
        ))),
    }
}

pub(crate) async fn voucher_state(
    c: &mut SqliteConnection,
    vid: VoucherId,
) -> Result<(String, bool), AppError> {
    let r: Option<(String, String, Option<Vec<u8>>)> =
        sqlx::query_as("SELECT voucher_no, status, reversed_by FROM voucher WHERE id = ?1")
            .bind(vid_bytes(vid))
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
    let (no, status, rev) = r.ok_or_else(|| AppError::not_found("chứng từ"))?;
    Ok((no, status == "posted" && rev.is_none()))
}

const LIVE: &str = "v.status = 'posted' AND v.reversed_by IS NULL";

pub(crate) async fn ensure_no_dependents(
    c: &mut SqliteConnection,
    move_id: i64,
) -> Result<(), AppError> {
    let adj: Option<String> = sqlx::query_scalar(
        "SELECT v.voucher_no FROM stock_move m JOIN voucher v ON v.id = m.voucher_id WHERE m.adjust_of = ?1 \
         ORDER BY m.id LIMIT 1",
    )
    .bind(move_id)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    if let Some(no) = adj {
        return Err(conflict(
            "has_dependents",
            format!(
                "Dòng hàng này đã nhận điều chỉnh giá trị từ chứng từ {no} (chi phí mua hàng, giảm giá hàng mua hoặc thuế không khấu trừ); hủy chứng từ {no} trước."
            ),
        ));
    }
    let arr: Option<String> = sqlx::query_scalar(
        "SELECT v.voucher_no FROM stock_move m JOIN voucher v ON v.id = m.voucher_id WHERE m.transit_of = ?1 \
         ORDER BY m.id LIMIT 1",
    )
    .bind(move_id)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    if let Some(no) = arr {
        return Err(conflict(
            "has_dependents",
            format!(
                "Hàng đi đường của dòng này đã nhập kho ở chứng từ {no}; hủy chứng từ nhập kho hàng đi đường {no} trước."
            ),
        ));
    }
    Ok(())
}

pub(crate) async fn received_invoice_of(
    c: &mut SqliteConnection,
    vid: VoucherId,
) -> Result<Option<(String, String)>, AppError> {
    let sql = crate::sqlsafe::sql(&[
        "SELECT r.form_no || ' ' || r.series || ' ' || r.number, v.voucher_no FROM invoice_receipt_line l \
         JOIN invoice_receipt r ON r.voucher_id = l.voucher_id JOIN voucher v ON v.id = r.voucher_id \
         WHERE l.source_voucher_id = ?1 AND ",
        LIVE,
        " ORDER BY v.voucher_no LIMIT 1",
    ]);
    sqlx::query_as(sql)
        .bind(vid_bytes(vid))
        .fetch_optional(&mut *c)
        .await
        .map_err(db)
}

pub(crate) async fn ensure_no_invoice_receipt(
    c: &mut SqliteConnection,
    vid: VoucherId,
) -> Result<(), AppError> {
    if let Some((_, no)) = received_invoice_of(c, vid).await? {
        return Err(conflict(
            "invoice_received",
            format!("Chứng từ đã nhận hóa đơn ở {no}; hủy chứng từ nhận hóa đơn trước."),
        ));
    }
    Ok(())
}

pub(crate) async fn allocated_costs_of(
    c: &mut SqliteConnection,
    vid: VoucherId,
) -> Result<Vec<AllocatedCost>, AppError> {
    let sql = crate::sqlsafe::sql(&[
        "SELECT a.voucher_id, v.voucher_no, p.doc_date, SUM(a.amount) FROM purchase_cost_alloc a \
         JOIN purchase_cost p ON p.voucher_id = a.voucher_id JOIN voucher v ON v.id = a.voucher_id \
         WHERE a.target_voucher_id = ?1 AND ",
        LIVE,
        " GROUP BY a.voucher_id, v.voucher_no, p.doc_date ORDER BY p.doc_date, v.voucher_no",
    ]);
    let rows: Vec<(Vec<u8>, String, String, i64)> = sqlx::query_as(sql)
        .bind(vid_bytes(vid))
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
    rows.into_iter()
        .map(|(id, no, d, amt)| {
            Ok(AllocatedCost {
                voucher_id: VoucherId::from_uuid(uuid_of(&id)?).to_string(),
                voucher_no: no,
                date: d,
                amount: amt,
            })
        })
        .collect()
}

#[derive(Clone)]
pub(crate) struct SrcLine {
    pub(crate) line_no: i64,
    pub(crate) description: String,
    pub(crate) item: String,
    pub(crate) unit: String,
    pub(crate) qty: String,
    pub(crate) account: String,
    pub(crate) base: i64,
    pub(crate) original: Option<i64>,
    pub(crate) move_id: Option<i64>,
    pub(crate) dims: TradeDims,
    pub(crate) import: bool,
}

pub(crate) async fn load_trade_input(
    c: &mut SqliteConnection,
    vid: VoucherId,
) -> Result<Option<TradeInput>, AppError> {
    let j: Option<String> =
        sqlx::query_scalar("SELECT input FROM trade_input WHERE voucher_id = ?1")
            .bind(vid_bytes(vid))
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
    j.map(|j| serde_json::from_str(&j).map_err(AppError::internal))
        .transpose()
}

pub(crate) async fn source_lines(
    c: &mut SqliteConnection,
    vid: VoucherId,
    voucher_no: &str,
) -> Result<Vec<SrcLine>, AppError> {
    let input = load_trade_input(c, vid).await?.ok_or_else(|| {
        conflict(
            "edit_not_available",
            format!(
                "Chứng từ {voucher_no} lập trước khi lưu nội dung dòng hàng (trước lô 101h) hoặc do phân hệ khác lập: không dùng được ở đây."
            ),
        )
    })?;
    let moves: Vec<(i64, String)> = sqlx::query_as(
        "SELECT id, COALESCE(inventory_account, '') FROM stock_move WHERE voucher_id = ?1 AND kind = 'receipt' \
         AND adjust_of IS NULL ORDER BY id",
    )
    .bind(vid_bytes(vid))
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut mv = moves.into_iter();
    let mut out = Vec::new();
    for (i, l) in input.lines.iter().enumerate() {
        let item = l.item.as_deref().map(str::trim).unwrap_or("").to_owned();
        let mode = l.mode.as_deref().map(str::trim).unwrap_or("");
        let stock = !item.is_empty() && mode != "direct";
        let (move_id, account) = if stock {
            match mv.next() {
                Some((id, acct)) => (Some(id), acct),
                None => (None, l.account.clone().unwrap_or_default()),
            }
        } else {
            (
                None,
                l.account.as_deref().map(str::trim).unwrap_or("").to_owned(),
            )
        };
        let unit = if l.unit.as_deref().is_some_and(|u| !u.trim().is_empty()) {
            l.unit.clone().unwrap_or_default()
        } else if !item.is_empty() {
            sqlx::query_scalar::<_, String>("SELECT unit FROM stock_item WHERE code = ?1")
                .bind(&item)
                .fetch_optional(&mut *c)
                .await
                .map_err(db)?
                .unwrap_or_default()
        } else {
            String::new()
        };
        out.push(SrcLine {
            line_no: i64::try_from(i + 1).unwrap_or(0),
            description: if l.description.trim().is_empty() {
                input.memo.clone()
            } else {
                l.description.trim().to_owned()
            },
            item,
            unit,
            qty: l.qty.clone().unwrap_or_default(),
            account,
            base: l.amount - l.discount.unwrap_or(0),
            original: l
                .original
                .map(|o| crate::trade::scale(l.amount - l.discount.unwrap_or(0), o, l.amount)),
            move_id,
            dims: l.dims.clone(),
            import: l
                .import_vat_code
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty()),
        });
    }
    Ok(out)
}

pub(crate) async fn dims_of_line(
    c: &mut SqliteConnection,
    d: &TradeDims,
) -> Result<Dims, AppError> {
    crate::dimensions::dims_by_codes(
        c,
        &[
            (DimKind::Department, d.department.as_deref()),
            (DimKind::ExpenseItem, d.expense_item.as_deref()),
            (DimKind::Project, d.project.as_deref()),
            (DimKind::Contract, d.contract.as_deref()),
            (DimKind::CostObject, d.cost_object.as_deref()),
            (DimKind::Statistic, d.statistic.as_deref()),
        ],
        0,
    )
    .await
}

pub(crate) async fn settle_of(
    c: &mut SqliteConnection,
    settlement: &str,
    settlement_account: Option<&str>,
) -> Result<String, AppError> {
    if settle_account(Kind::Purchase, settlement.trim())? == "331"
        && settlement_account
            .map(str::trim)
            .is_some_and(|a| !a.is_empty() && !a.starts_with("331"))
    {
        return Err(bad(
            "Khoản chưa thanh toán của chứng từ này chỉ ghi vào tài khoản thuộc 331.",
        ));
    }
    crate::trade::settle_pick(
        c,
        Kind::Purchase,
        settlement.trim(),
        settlement_account,
        Some(false),
    )
    .await
}

pub(crate) async fn post_voucher(
    c: &mut SqliteConnection,
    actor: &Actor,
    date: Date,
    memo: String,
    object: Option<ObjectId>,
    lines: Vec<VoucherLineInput>,
    request_id: Option<&str>,
) -> Result<(VoucherId, String, bool), AppError> {
    let mut vinput = crate::stock::pks(date, memo, lines);
    vinput.object_id = object;
    let saved = save_in_tx(c, actor, None, &vinput, request_id).await?;
    let vid = saved.voucher.id;
    let no = saved.voucher.voucher_no.as_str().to_owned();
    if saved.voucher.status == VoucherStatus::Posted {
        return Ok((vid, no, true));
    }
    act_in_tx(c, actor, vid, WorkflowAction::SelfPost, "", None).await?;
    Ok((vid, no, false))
}

pub(crate) async fn reverse_voucher(
    c: &mut SqliteConnection,
    actor: &Actor,
    vid: VoucherId,
    doc_date: Date,
    input: &vab_app::stock::StockCancelInput,
    has_moves: bool,
) -> Result<(), AppError> {
    if input.reason.trim().is_empty() {
        return Err(AppError::bad_request(
            "reason_required",
            "Phải nhập lý do hủy chứng từ.",
        ));
    }
    if let Some(d) = input.date.filter(|d| *d != doc_date) {
        return Err(AppError::conflict(
            "cancel_date_fixed",
            format!(
                "Hủy chứng từ phải ghi đảo đúng ngày chứng từ {} (không phải {}) để sổ kho, bảng kê thuế GTGT và sổ cái khớp nhau. Nếu kỳ đã khóa, hãy lập chứng từ điều chỉnh thay vì hủy.",
                d2s(doc_date),
                d2s(d)
            ),
        ));
    }
    act_in_tx(
        c,
        actor,
        vid,
        WorkflowAction::Cancel,
        &input.reason,
        input.date,
    )
    .await?;
    if has_moves {
        let ids: Vec<i64> = sqlx::query_scalar("SELECT id FROM stock_move WHERE voucher_id = ?1")
            .bind(vid_bytes(vid))
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
        let added: Vec<i64> = sqlx::query_scalar(
            "SELECT id FROM stock_move WHERE voucher_id = ?1 AND kind <> 'issue' AND qty <> '0'",
        )
        .bind(vid_bytes(vid))
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        let affected = Affected::of(c, &added).await?;
        delete_moves(c, &ids).await?;
        affected.ensure_not_short(c, receipt_needed).await?;
    }
    Ok(())
}

pub(crate) async fn move_keys(
    c: &mut SqliteConnection,
    move_id: i64,
) -> Result<(Vec<u8>, Vec<u8>, String, String, String), AppError> {
    sqlx::query_as(
        "SELECT m.item_id, m.warehouse_id, i.code, i.method, w.code FROM stock_move m \
         JOIN stock_item i ON i.id = m.item_id JOIN warehouse w ON w.id = m.warehouse_id WHERE m.id = ?1",
    )
    .bind(move_id)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?
    .ok_or_else(|| AppError::not_found("phiếu kho"))
}

pub(crate) async fn costed_issues_from(
    c: &mut SqliteConnection,
    item: &[u8],
    warehouse: &[u8],
    account: &str,
    from: Date,
) -> Result<i64, AppError> {
    sqlx::query_scalar(
        "SELECT COUNT(*) FROM stock_move WHERE item_id = ?1 AND warehouse_id = ?2 AND inventory_account = ?3 \
         AND kind IN ('issue','transfer_out') AND amount IS NOT NULL AND transit_of IS NULL AND move_date >= ?4",
    )
    .bind(item)
    .bind(warehouse)
    .bind(account)
    .bind(d2s(from))
    .fetch_one(&mut *c)
    .await
    .map_err(db)
}

pub(crate) async fn check_adjust(
    c: &mut SqliteConnection,
    target: &MoveRow,
    date: Date,
    amount: i64,
) -> Result<(), AppError> {
    if target.adjust_of.is_some() || !(target.kind == "receipt" || target.kind == "opening") {
        return Err(bad(format!(
            "Phiếu kho {} không phải phiếu nhập: không nhận điều chỉnh giá trị.",
            target.id
        )));
    }
    if target.date > date {
        return Err(bad(format!(
            "Phiếu nhập {} ngày {} sau ngày điều chỉnh {}.",
            target.id,
            d2s(target.date),
            d2s(date)
        )));
    }
    let (item_id, wh_id, code, method, wh_code) = move_keys(c, target.id).await?;
    let acct = target.inventory_account.clone();
    let from = if method == "period_average" {
        Date::from_calendar_date(date.year(), date.month(), 1).map_err(AppError::internal)?
    } else {
        date
    };
    if costed_issues_from(c, &item_id, &wh_id, &acct, from).await? > 0 {
        return Err(conflict(
            "receipt_in_use",
            format!(
                "Mặt hàng {code} ở kho {wh_code} (TK {acct}) đã tính giá vốn xuất kho từ ngày {}: hủy lần tính giá vốn đó trước khi điều chỉnh giá trị.",
                d2s(from)
            ),
        ));
    }
    if method == "specific" {
        let taken: Vec<String> =
            sqlx::query_scalar("SELECT qty FROM stock_issue_lot WHERE receipt_move_id = ?1")
                .bind(target.id)
                .fetch_all(&mut *c)
                .await
                .map_err(db)?;
        let mut rem = target.qty;
        for t in taken {
            rem -= t.parse::<Decimal>().map_err(AppError::internal)?;
        }
        if rem <= Decimal::ZERO {
            return Err(conflict(
                "lot_issued",
                format!(
                    "Mặt hàng {code} tính giá đích danh: lô của phiếu nhập {} đã xuất hết, không nhận thêm giá trị. Ghi phần này vào giá vốn bằng chứng từ khác.",
                    target.id
                ),
            ));
        }
    }
    if acct.starts_with("151") {
        let rows: Vec<(String, String)> =
            sqlx::query_as("SELECT qty, move_date FROM stock_move WHERE transit_of = ?1")
                .bind(target.id)
                .fetch_all(&mut *c)
                .await
                .map_err(db)?;
        let mut rem = target.qty;
        for (q, d) in rows {
            rem -= q.parse::<Decimal>().map_err(AppError::internal)?;
            if d >= d2s(date) {
                return Err(conflict(
                    "has_dependents",
                    format!(
                        "Hàng đi đường của phiếu nhập {} đã nhập kho từ ngày {d}: hủy chứng từ nhập kho hàng đi đường đó trước khi điều chỉnh giá trị ngày {}.",
                        target.id,
                        d2s(date)
                    ),
                ));
            }
        }
        if rem <= Decimal::ZERO {
            return Err(conflict(
                "stock_empty",
                format!(
                    "Hàng đi đường của phiếu nhập {} ({code}) đã về kho hết: không còn hàng ở TK {acct} để nhận giá trị.",
                    target.id
                ),
            ));
        }
    }
    let (q, v) = crate::stock::pool_closing(c, &item_id, &wh_id, &acct, date).await?;
    if q <= Decimal::ZERO {
        return Err(conflict(
            "stock_empty",
            format!(
                "Mặt hàng {code} ở kho {wh_code} (TK {acct}) không còn tồn tại ngày {}: không có hàng để nhận giá trị điều chỉnh. Ghi phần này vào giá vốn (632) bằng chứng từ khác.",
                d2s(date)
            ),
        ));
    }
    if v + amount < 0 {
        return Err(conflict(
            "stock_value_negative",
            format!(
                "Giá trị tồn của mặt hàng {code} ở kho {wh_code} (TK {acct}) tại ngày {} là {v}, không đủ để ghi giảm {}.",
                d2s(date),
                -amount
            ),
        ));
    }
    Ok(())
}

pub(crate) async fn insert_adjust_move(
    c: &mut SqliteConnection,
    actor: &Actor,
    target: &MoveRow,
    date: Date,
    amount: i64,
    voucher: VoucherId,
    memo: &str,
) -> Result<i64, AppError> {
    let (item, warehouse, ..) = move_keys(c, target.id).await?;
    insert_linked_move(
        c,
        actor,
        NewMove {
            item: &item,
            warehouse: &warehouse,
            date,
            kind: "receipt",
            qty: Decimal::ZERO,
            amount: Some(amount),
            voucher: Some(voucher),
            memo,
            account: Some(&target.inventory_account),
        },
        MoveLink::AdjustOf(target.id),
    )
    .await
}

pub(crate) async fn target_move(c: &mut SqliteConnection, id: i64) -> Result<MoveRow, AppError> {
    find_move(c, id).await
}

pub(crate) async fn ensure_not_purchase_move(
    c: &mut SqliteConnection,
    move_id: i64,
) -> Result<(), AppError> {
    let no: Option<String> = sqlx::query_scalar(
        "SELECT v.voucher_no FROM stock_move m JOIN voucher v ON v.id = m.voucher_id WHERE m.id = ?1 AND (\
         m.adjust_of IS NOT NULL OR m.transit_of IS NOT NULL \
         OR EXISTS (SELECT 1 FROM transit_arrival a WHERE a.voucher_id = m.voucher_id) \
         OR EXISTS (SELECT 1 FROM purchase_cost p WHERE p.voucher_id = m.voucher_id) \
         OR EXISTS (SELECT 1 FROM invoice_receipt r WHERE r.voucher_id = m.voucher_id))",
    )
    .bind(move_id)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    if let Some(no) = no {
        return Err(conflict(
            "owned_by_trade",
            format!(
                "Phiếu kho này do chứng từ {no} của phân hệ mua hàng tạo ra: hủy chứng từ {no}."
            ),
        ));
    }
    Ok(())
}
