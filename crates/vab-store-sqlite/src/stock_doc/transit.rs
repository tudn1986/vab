use super::docs::create_in_tx;
use super::*;

const SEND: &str = "CK_DI";
const ARRIVE: &str = "CK_DEN";
const LOST: &str = "XK_DD";

pub(super) async fn check_final(
    c: &mut SqliteConnection,
    input: &StockDocInput,
) -> Result<(), AppError> {
    let reason = input.reason.trim();
    let last = some(input.final_warehouse.as_deref());
    if reason != SEND {
        return if last.is_some() {
            Err(bad(
                "Kho nhận cuối chỉ dùng cho nghiệp vụ Chuyển đi, chờ kho nhận xác nhận.",
            ))
        } else {
            Ok(())
        };
    }
    let last = last.ok_or_else(|| bad("Chọn kho nhận cuối của phiếu chuyển đi."))?;
    let to = some(input.to_warehouse.as_deref()).unwrap_or_default();
    if last == input.warehouse.trim() || last == to {
        return Err(bad(
            "Kho xuất, kho trung chuyển và kho nhận cuối phải là ba kho khác nhau.",
        ));
    }
    warehouse_by_code(c, last).await?;
    if some(input.account.as_deref()).is_some()
        || input
            .lines
            .iter()
            .any(|l| some(l.account.as_deref()).is_some())
    {
        return Err(bad(
            "Chuyển kho hai bước giữ nguyên tài khoản kho, để trống tài khoản kho nhận.",
        ));
    }
    Ok(())
}

pub(super) fn ensure_typed_reason(input: &StockDocInput) -> Result<(), AppError> {
    if matches!(input.reason.trim(), ARRIVE | LOST) {
        return Err(bad(
            "Nghiệp vụ này do VAB lập khi xác nhận ở thẻ Hàng đang chuyển kho.",
        ));
    }
    Ok(())
}

pub(super) async fn ensure_not_received(
    c: &mut SqliteConnection,
    id: i64,
    what: &str,
) -> Result<(), AppError> {
    let no: Option<String> = sqlx::query_scalar(
        "SELECT doc_no FROM stock_doc WHERE source_id = ?1 AND status = 'posted' ORDER BY id DESC LIMIT 1",
    )
    .bind(id)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    match no {
        Some(no) => Err(AppError::conflict(
            "transit_received",
            format!(
                "Hàng của phiếu này đã được xác nhận ở phiếu {no}. Hãy hủy phiếu {no} trước khi {what}."
            ),
        )),
        None => Ok(()),
    }
}

pub(super) async fn ensure_free(
    c: &mut SqliteConnection,
    id: i64,
    what: &str,
) -> Result<(), AppError> {
    let source: Option<i64> = sqlx::query_scalar("SELECT source_id FROM stock_doc WHERE id = ?1")
        .bind(id)
        .fetch_one(&mut *c)
        .await
        .map_err(db)?;
    if source.is_some() {
        return Err(AppError::conflict(
            "transit_receipt",
            format!(
                "Phiếu xác nhận hàng đang chuyển kho không {what} được. Hãy hủy phiếu này rồi xác nhận lại."
            ),
        ));
    }
    ensure_not_received(c, id, what).await
}

#[derive(Default, Clone, Copy)]
struct Done {
    received: Decimal,
    returned: Decimal,
    lost: Decimal,
}

impl Done {
    fn all(self) -> Decimal {
        self.received + self.returned + self.lost
    }
}

struct Transit {
    head: Head,
    warehouse: String,
    to: String,
    last: String,
    done: BTreeMap<i64, Done>,
    receipts: Vec<StockTransitReceipt>,
}

async fn load(c: &mut SqliteConnection, id: i64, as_of: Option<Date>) -> Result<Transit, AppError> {
    let head = head(c, id).await?;
    let last = some(head.input.final_warehouse.as_deref())
        .map(str::to_owned)
        .ok_or_else(|| AppError::not_found("phiếu chuyển kho hai bước"))?;
    let warehouse = head.input.warehouse.trim().to_owned();
    let to = some(head.input.to_warehouse.as_deref())
        .unwrap_or_default()
        .to_owned();
    let rows: Vec<(i64, String, String, String, String, i64, String)> = sqlx::query_as(
        "SELECT d.id, d.doc_no, d.doc_date, d.kind, COALESCE(w.code, ''), t.source_line, t.qty \
         FROM stock_doc d JOIN stock_transit_line t ON t.doc_id = d.id LEFT JOIN warehouse w ON w.id = d.to_warehouse_id \
         WHERE d.source_id = ?1 AND d.status = 'posted' AND (?2 IS NULL OR d.doc_date <= ?2) ORDER BY d.doc_date, d.id, t.source_line",
    )
    .bind(id)
    .bind(as_of.map(d2s))
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut done: BTreeMap<i64, Done> = BTreeMap::new();
    let mut receipts: Vec<StockTransitReceipt> = Vec::new();
    for (doc, doc_no, date, kind, dest, line, qty) in rows {
        let q = dec(&qty)?;
        let e = done.entry(line).or_default();
        let what = if kind == "issue" {
            e.lost += q;
            "lost"
        } else if dest == warehouse {
            e.returned += q;
            "returned"
        } else {
            e.received += q;
            "received"
        };
        if receipts.last().is_none_or(|r| r.id != doc) {
            receipts.push(StockTransitReceipt {
                id: doc,
                doc_no,
                date,
                what: what.into(),
            });
        }
    }
    Ok(Transit {
        head,
        warehouse,
        to,
        last,
        done,
        receipts,
    })
}

async fn view(
    c: &mut SqliteConnection,
    t: &Transit,
    as_of: Date,
) -> Result<StockTransitView, AppError> {
    let show = |d: Decimal| d.normalize().to_string();
    let mut lines = Vec::with_capacity(t.head.input.lines.len());
    for (i, l) in t.head.input.lines.iter().enumerate() {
        let line = i64::try_from(i + 1).map_err(AppError::internal)?;
        let (item_name, unit): (String, String) =
            sqlx::query_as("SELECT name, unit FROM stock_item WHERE code = ?1")
                .bind(l.item.trim())
                .fetch_optional(&mut *c)
                .await
                .map_err(db)?
                .unwrap_or_default();
        let d = t.done.get(&line).copied().unwrap_or_default();
        let qty = dec(l.qty.trim())?;
        lines.push(StockTransitLine {
            line,
            item: l.item.trim().to_owned(),
            item_name,
            unit,
            lot_no: l.lot_no.trim().to_owned(),
            expiry: l.expiry.clone(),
            qty: show(qty),
            received: show(d.received),
            returned: show(d.returned),
            lost: show(d.lost),
            remaining: show(qty - d.all()),
        });
    }
    let done = lines.iter().all(|l| l.remaining == "0");
    Ok(StockTransitView {
        id: t.head.id,
        doc_no: t.head.doc_no.clone(),
        date: d2s(t.head.date),
        warehouse: t.warehouse.clone(),
        transit_warehouse: t.to.clone(),
        final_warehouse: t.last.clone(),
        person: t.head.input.person.clone(),
        memo: t.head.input.memo.clone(),
        days: if done {
            0
        } else {
            (as_of - t.head.date).whole_days().max(0)
        },
        done,
        lines,
        receipts: t.receipts.clone(),
    })
}

impl Db {
    pub(crate) async fn stock_transits(
        &self,
        _actor: &Actor,
        as_of: Date,
        all: bool,
    ) -> Result<Vec<StockTransitView>, AppError> {
        let mut c = self.read().await?;
        let ids: Vec<i64> = sqlx::query_scalar(
            "SELECT id FROM stock_doc WHERE final_warehouse_id IS NOT NULL AND status = 'posted' AND doc_date <= ?1 ORDER BY doc_date DESC, id DESC",
        )
        .bind(d2s(as_of))
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        let mut out = Vec::new();
        for id in ids {
            let t = load(&mut c, id, Some(as_of)).await?;
            let v = view(&mut c, &t, as_of).await?;
            if all || !v.done {
                out.push(v);
            }
        }
        Ok(out)
    }

    pub(crate) async fn stock_transit_receive(
        &self,
        actor: &Actor,
        id: i64,
        input: &StockTransitReceiveInput,
        request_id: Option<&str>,
    ) -> Result<StockTransitView, AppError> {
        let key = some(request_id).map(|k| format!("nhan-{id}-{k}"));
        if key.as_ref().is_some_and(|k| k.chars().count() > 100) {
            return Err(bad("Khóa chống gửi trùng quá dài."));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let t = load(c, id, None).await?;
            for suffix in ["", "-thieu"] {
                if let Some(k) = &key {
                    let again: i64 = sqlx::query_scalar(
                        "SELECT COUNT(*) FROM stock_doc WHERE created_by = ?1 AND request_id = ?2",
                    )
                    .bind(actor.user_id.blob())
                    .bind(format!("{k}{suffix}"))
                    .fetch_one(&mut *c)
                    .await
                    .map_err(db)?;
                    if again > 0 {
                        return view(c, &t, input.date).await;
                    }
                }
            }
            if t.head.status != "posted" {
                return Err(AppError::conflict(
                    "slip_not_posted",
                    format!("Phiếu {} chưa ghi sổ kho.", t.head.doc_no),
                ));
            }
            if input.date < t.head.date {
                return Err(bad(format!(
                    "Ngày nhận không được trước ngày chuyển đi {}.",
                    d2s(t.head.date)
                )));
            }
            let accounts: Vec<String> = sqlx::query_scalar(
                "SELECT m.inventory_account FROM stock_move m WHERE m.doc_id = ?1 AND m.kind = 'transfer_in' ORDER BY m.id",
            )
            .bind(id)
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
            let mut seen = std::collections::BTreeSet::new();
            let (mut got, mut lost) = (Vec::new(), Vec::new());
            for l in &input.lines {
                let i = usize::try_from(l.line)
                    .ok()
                    .and_then(|n| n.checked_sub(1))
                    .filter(|i| *i < t.head.input.lines.len())
                    .ok_or_else(|| {
                        bad(format!("Phiếu {} không có dòng {}.", t.head.doc_no, l.line))
                    })?;
                if !seen.insert(i) {
                    return Err(bad(format!("Dòng {} xuất hiện hai lần.", l.line)));
                }
                let src = &t.head.input.lines[i];
                let (q, miss) = (
                    qty0(&l.qty, &format!("Dòng {}: số nhận", l.line))?,
                    qty0(&l.lost, &format!("Dòng {}: số thiếu", l.line))?,
                );
                let left =
                    dec(src.qty.trim())? - t.done.get(&l.line).copied().unwrap_or_default().all();
                if q + miss > left {
                    return Err(AppError::conflict(
                        "transit_over",
                        format!(
                            "Dòng {}: {} chỉ còn {} đang chuyển, không nhận được {}. Hàng nhận thừa thì lập phiếu nhập riêng, ghi Có 3381.",
                            l.line,
                            src.item,
                            left.normalize(),
                            (q + miss).normalize()
                        ),
                    ));
                }
                for (qty, out) in [(q, &mut got), (miss, &mut lost)] {
                    if qty > Decimal::ZERO {
                        out.push((
                            l.line,
                            StockDocLineInput {
                                item: src.item.clone(),
                                qty: qty.normalize().to_string(),
                                memo: src.memo.clone(),
                                inventory_account: accounts.get(i).cloned(),
                                lot_no: src.lot_no.clone(),
                                expiry: src.expiry.clone(),
                                ..Default::default()
                            },
                        ));
                    }
                }
            }
            if got.is_empty() && lost.is_empty() {
                return Err(bad("Nhập số thực nhận hoặc số thiếu của ít nhất một dòng."));
            }
            let dest = if input.back { &t.warehouse } else { &t.last };
            let blank = |kind: &str, reason: &str, memo: String| StockDocInput {
                kind: kind.into(),
                reason: reason.into(),
                doc_no: None,
                date: input.date,
                warehouse: t.to.clone(),
                to_warehouse: None,
                final_warehouse: None,
                object_code: None,
                person: input.person.clone(),
                department: String::new(),
                account: None,
                memo,
                ref_no: t.head.doc_no.clone(),
                ref_date: Some(d2s(t.head.date)),
                attachments: String::new(),
                dims: Default::default(),
                lines: Vec::new(),
                post: true,
                version: None,
            };
            let memo = |default: String| {
                if input.memo.trim().is_empty() {
                    default
                } else {
                    input.memo.trim().to_owned()
                }
            };
            let mut slips = Vec::new();
            if !got.is_empty() {
                let mut d = blank(
                    "transfer",
                    ARRIVE,
                    memo(if input.back {
                        format!(
                            "Hàng chuyển đi theo phiếu {} quay về kho {dest}",
                            t.head.doc_no
                        )
                    } else {
                        format!("Kho {dest} nhận hàng chuyển theo phiếu {}", t.head.doc_no)
                    }),
                );
                d.to_warehouse = Some(dest.clone());
                slips.push((d, got, key.clone()));
            }
            if !lost.is_empty() {
                let mut d = blank(
                    "issue",
                    LOST,
                    format!("Thiếu khi chuyển kho theo phiếu {}", t.head.doc_no),
                );
                d.account = Some(
                    some(input.lost_account.as_deref())
                        .unwrap_or("1381")
                        .to_owned(),
                );
                d.object_code = input.object_code.clone();
                slips.push((d, lost, key.as_ref().map(|k| format!("{k}-thieu"))));
            }
            for (mut d, ls, k) in slips {
                d.lines = ls.iter().map(|(_, l)| l.clone()).collect();
                let doc = create_in_tx(c, actor, &d, k.as_deref()).await?;
                sqlx::query("UPDATE stock_doc SET source_id = ?2 WHERE id = ?1")
                    .bind(doc)
                    .bind(id)
                    .execute(&mut *c)
                    .await
                    .map_err(db)?;
                for (line, l) in &ls {
                    sqlx::query(
                        "INSERT INTO stock_transit_line (doc_id, source_line, qty) VALUES (?1, ?2, ?3)",
                    )
                    .bind(doc)
                    .bind(line)
                    .bind(&l.qty)
                    .execute(&mut *c)
                    .await
                    .map_err(db)?;
                }
            }
            let t = load(c, id, None).await?;
            view(c, &t, input.date).await
        })
    }
}
