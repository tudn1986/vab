use crate::codec::*;
use crate::{Db, audit, db, in_tx};
use sqlx::SqliteConnection;
use time::Date;
use vab_app::AppError;
use vab_app::cash_item::*;
use vab_domain::VoucherId;
use vab_domain::dates::format_date;
use vab_domain::permission::{Action, Actor, Function};

fn bad(msg: impl Into<String>) -> AppError {
    AppError::bad_request("invalid_input", msg)
}

const SELECT: &str = "SELECT c.id, c.code, c.name, c.kind, c.b03_code, c.note, c.active, \
     (SELECT COUNT(*) FROM voucher_cash_item v WHERE v.item_id = c.id) AS n FROM cash_item c";

fn row(r: &sqlx::sqlite::SqliteRow) -> Result<CashItemView, AppError> {
    let id: Vec<u8> = col(r, "id")?;
    Ok(CashItemView {
        id: uuid::Uuid::from_slice(&id)
            .map_err(AppError::internal)?
            .to_string(),
        code: col(r, "code")?,
        name: col(r, "name")?,
        kind: col(r, "kind")?,
        b03: col(r, "b03_code")?,
        note: col(r, "note")?,
        active: col::<i64>(r, "active")? != 0,
        vouchers: col(r, "n")?,
    })
}

async fn all(c: &mut SqliteConnection) -> Result<Vec<CashItemView>, AppError> {
    let sql = crate::sqlsafe::sql(&[SELECT, " ORDER BY c.code"]);
    let rows = sqlx::query(sql).fetch_all(&mut *c).await.map_err(db)?;
    rows.iter().map(row).collect()
}

async fn by_code(c: &mut SqliteConnection, code: &str) -> Result<Option<CashItemView>, AppError> {
    let sql = crate::sqlsafe::sql(&[SELECT, " WHERE c.code = ?1 COLLATE NOCASE"]);
    let r = sqlx::query(sql)
        .bind(code.trim())
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?;
    r.as_ref().map(row).transpose()
}

fn blob(id: &str) -> Result<Vec<u8>, AppError> {
    Ok(uuid::Uuid::parse_str(id.trim())
        .map_err(AppError::internal)?
        .as_bytes()
        .to_vec())
}

fn text(label: &str, s: &str, max: usize, required: bool) -> Result<String, AppError> {
    let t = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if required && t.is_empty() {
        return Err(bad(format!("{label} là bắt buộc.")));
    }
    if t.chars().count() > max || t.chars().any(char::is_control) {
        return Err(bad(format!("{label}: tối đa {max} ký tự.")));
    }
    Ok(t)
}

async fn voucher_view(
    c: &mut SqliteConnection,
    id: VoucherId,
) -> Result<VoucherCashItemView, AppError> {
    let r = sqlx::query(
        "SELECT v.voucher_no, v.status, COALESCE(ci.code, '') AS icode, COALESCE(ci.name, '') AS iname \
         FROM voucher v LEFT JOIN voucher_cash_item vc ON vc.voucher_id = v.id \
         LEFT JOIN cash_item ci ON ci.id = vc.item_id WHERE v.id = ?1",
    )
    .bind(id.blob())
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?
    .ok_or_else(|| AppError::not_found("chứng từ"))?;
    Ok(VoucherCashItemView {
        voucher_id: id.as_uuid().to_string(),
        voucher_no: col(&r, "voucher_no")?,
        status: col(&r, "status")?,
        item: col(&r, "icode")?,
        item_name: col(&r, "iname")?,
    })
}

pub(crate) async fn cash_item_turnover(
    c: &mut SqliteConnection,
    from: Date,
    to: Date,
) -> Result<Vec<CashItemTurnover>, AppError> {
    let rows = sqlx::query(
        "SELECT a.code AS code, ca.code AS contra, ci.b03_code AS b03, \
         SUM(CASE l.side WHEN 'D' THEN l.amount ELSE 0 END) AS d, SUM(CASE l.side WHEN 'C' THEN l.amount ELSE 0 END) AS c \
         FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
         LEFT JOIN account ca ON ca.id = l.contra_account_id \
         JOIN voucher_cash_item vc ON vc.voucher_id = e.voucher_id JOIN cash_item ci ON ci.id = vc.item_id \
         WHERE e.posting_date BETWEEN ?1 AND ?2 AND e.voided = 0 AND e.kind NOT IN ('opening', 'closing') \
         AND e.source NOT IN ('fx_revalue', 'fx_issue') AND ci.b03_code <> '' AND (a.code LIKE '111%' OR a.code LIKE '112%') \
         AND e.voucher_id NOT IN (SELECT voucher_id FROM asset_disposal_voucher) GROUP BY 1, 2, 3",
    )
    .bind(format_date(from))
    .bind(format_date(to))
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    rows.iter()
        .map(|r| {
            Ok(CashItemTurnover {
                code: col(r, "code")?,
                contra: col(r, "contra")?,
                b03: col(r, "b03")?,
                debit: col(r, "d")?,
                credit: col(r, "c")?,
            })
        })
        .collect()
}

pub(crate) async fn pick_in_tx(
    c: &mut SqliteConnection,
    actor: &Actor,
    id: VoucherId,
    item: &str,
) -> Result<(), AppError> {
    let cur = voucher_view(c, id).await?;
    if item.trim().is_empty() {
        sqlx::query("DELETE FROM voucher_cash_item WHERE voucher_id = ?1")
            .bind(id.blob())
            .execute(&mut *c)
            .await
            .map_err(db)?;
    } else {
        let it = by_code(c, item)
            .await?
            .ok_or_else(|| bad(format!("Không có mục thu chi mã {}.", item.trim())))?;
        if !it.active {
            return Err(bad(format!("Mục {} đã ngừng theo dõi.", it.code)));
        }
        let (dr, cr): (i64, i64) = sqlx::query_as(
            "SELECT COALESCE(SUM(da.code LIKE '111%' OR da.code LIKE '112%'), 0), \
             COALESCE(SUM(ca.code LIKE '111%' OR ca.code LIKE '112%'), 0) \
             FROM voucher_line vl JOIN account da ON da.id = vl.debit_account \
             JOIN account ca ON ca.id = vl.credit_account WHERE vl.voucher_id = ?1",
        )
        .bind(id.blob())
        .fetch_one(&mut *c)
        .await
        .map_err(db)?;
        let fits = match it.kind.as_str() {
            "thu" => dr > 0,
            "chi" => cr > 0,
            _ => dr + cr > 0,
        };
        if !fits {
            return Err(bad(format!(
                "Mục {} là mục {}, nhưng chứng từ không có dòng {} tiền mặt, tiền gửi (111, 112).",
                it.code,
                if it.kind == "thu" { "thu" } else { "chi" },
                match it.kind.as_str() {
                    "thu" => "Nợ",
                    "chi" => "Có",
                    _ => "thu chi",
                }
            )));
        }
        sqlx::query(
            "INSERT INTO voucher_cash_item (voucher_id, item_id) VALUES (?1, ?2) \
             ON CONFLICT (voucher_id) DO UPDATE SET item_id = excluded.item_id",
        )
        .bind(id.blob())
        .bind(blob(&it.id)?)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    }
    let v = voucher_view(c, id).await?;
    audit::append(
        c,
        &actor.username,
        "voucher_cash_item_changed",
        &v.voucher_no,
        &format!("{} → {}", cur.item, v.item),
    )
    .await?;
    Ok(())
}

pub(crate) fn may_change(
    v: &vab_domain::Voucher,
    actor: &Actor,
    code: &'static str,
    posted: &str,
) -> Result<(), AppError> {
    match crate::vouchers::may_edit(v, actor, Action::EDIT) {
        Err(e)
            if e.kind != vab_app::ErrorKind::Forbidden
                && v.status == vab_domain::VoucherStatus::Posted =>
        {
            Err(AppError::conflict(code, posted))
        }
        r => r,
    }
}

async fn guard_closed_use(c: &mut SqliteConnection, it: &CashItemView) -> Result<(), AppError> {
    let n: i64 = sqlx::query_scalar(
        "SELECT COUNT(DISTINCT vc.voucher_id) FROM voucher_cash_item vc JOIN ledger_entry e ON e.voucher_id = vc.voucher_id \
         JOIN period p ON p.id = e.period_id JOIN fiscal_year y ON y.id = p.fiscal_year_id \
         WHERE vc.item_id = ?1 AND e.voided = 0 AND (p.locked = 1 OR y.closed = 1 \
           OR EXISTS (SELECT 1 FROM catalog_ext x WHERE x.kind = 'company' AND x.key = 'lock_date' \
             AND json_extract(x.data, '$.date') BETWEEN e.posting_date AND p.end_date))",
    )
    .bind(blob(&it.id)?)
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    if n == 0 {
        return Ok(());
    }
    Err(AppError::conflict(
        "cash_item_in_use",
        format!(
            "Mục {} đã gắn {n} chứng từ của kỳ đã khóa sổ, không đổi được loại và chỉ tiêu B03. Hãy lập mục mới với chỉ tiêu đúng và dùng từ kỳ này; mục cũ thì ngừng theo dõi.",
            it.code
        ),
    ))
}

impl Db {
    pub async fn list_cash_items(&self) -> Result<Vec<CashItemView>, AppError> {
        let mut r = self.read().await?;
        all(&mut r).await
    }

    pub(crate) async fn save_cash_item(
        &self,
        actor: &Actor,
        input: &CashItemInput,
    ) -> Result<CashItemView, AppError> {
        let code = input.code.trim().to_owned();
        if code.is_empty()
            || code.chars().count() > 20
            || code.chars().any(|c| c.is_whitespace() || c.is_control())
        {
            return Err(bad(
                "Mã mục thu chi không được để trống, không chứa khoảng trắng, tối đa 20 ký tự.",
            ));
        }
        let name = text("Tên mục thu chi", &input.name, 200, true)?;
        let note = text("Ghi chú", &input.note, 500, false)?;
        let kind = input.kind.trim();
        if !matches!(kind, "thu" | "chi" | "ca") {
            return Err(bad("Loại mục là thu, chi hoặc cả thu và chi."));
        }
        let b03 = input.b03.trim();
        if !b03.is_empty() && !B03_LEAVES.contains(&b03) {
            return Err(bad(format!(
                "Chỉ tiêu B03 {b03} không phải chỉ tiêu chi tiết của báo cáo lưu chuyển tiền tệ trực tiếp."
            )));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let same = by_code(c, &code).await?;
            let cur = match input.id.as_deref().filter(|s| !s.trim().is_empty()) {
                Some(id) => Some(
                    all(c)
                        .await?
                        .into_iter()
                        .find(|b| b.id == id.trim())
                        .ok_or_else(|| AppError::not_found("mục thu chi"))?,
                ),
                None => None,
            };
            if let Some(s) = &same
                && cur.as_ref().is_none_or(|c| c.id != s.id)
            {
                return Err(AppError::conflict(
                    "cash_item_exists",
                    format!("Mã mục thu chi {code} đã có."),
                ));
            }
            if let Some(cur) = &cur {
                if cur.kind != kind || cur.b03 != b03 {
                    guard_closed_use(c, cur).await?;
                }
                sqlx::query(
                    "UPDATE cash_item SET code = ?2, name = ?3, kind = ?4, b03_code = ?5, note = ?6, active = ?7 \
                     WHERE id = ?1",
                )
                .bind(blob(&cur.id)?)
                .bind(&code)
                .bind(&name)
                .bind(kind)
                .bind(b03)
                .bind(&note)
                .bind(i64::from(input.active))
                .execute(&mut *c)
                .await
                .map_err(db)?;
            } else {
                sqlx::query(
                    "INSERT INTO cash_item (id, code, name, kind, b03_code, note, active) \
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                )
                .bind(uuid::Uuid::now_v7().as_bytes().to_vec())
                .bind(&code)
                .bind(&name)
                .bind(kind)
                .bind(b03)
                .bind(&note)
                .bind(i64::from(input.active))
                .execute(&mut *c)
                .await
                .map_err(db)?;
            }
            audit::append(
                c,
                &actor.username,
                if cur.is_some() {
                    "cash_item_updated"
                } else {
                    "cash_item_created"
                },
                &code,
                &match &cur {
                    Some(old) if old.b03 != b03 || old.kind != kind => {
                        let show = |s: &str| {
                            if s.is_empty() {
                                "trống".to_owned()
                            } else {
                                s.to_owned()
                            }
                        };
                        format!(
                            "{name} (B03: {} → {}; loại: {} → {kind})",
                            show(&old.b03),
                            show(b03),
                            old.kind
                        )
                    }
                    _ => format!("{name} (B03: {b03})"),
                },
            )
            .await?;
            by_code(c, &code)
                .await?
                .ok_or_else(|| AppError::not_found("mục thu chi"))
        })
    }

    pub(crate) async fn delete_cash_item(&self, actor: &Actor, code: &str) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let b = by_code(c, code)
                .await?
                .ok_or_else(|| AppError::not_found("mục thu chi"))?;
            if b.vouchers > 0 {
                return Err(AppError::conflict(
                    "cash_item_in_use",
                    format!(
                        "Mục {} đã gắn {} chứng từ; hãy ngừng theo dõi thay vì xóa.",
                        b.code, b.vouchers
                    ),
                ));
            }
            sqlx::query("DELETE FROM cash_item WHERE id = ?1")
                .bind(blob(&b.id)?)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            audit::append(c, &actor.username, "cash_item_deleted", &b.code, &b.name).await?;
            Ok::<_, AppError>(())
        })
    }

    pub(crate) async fn voucher_cash_item(
        &self,
        _actor: &Actor,
        id: VoucherId,
    ) -> Result<VoucherCashItemView, AppError> {
        let mut r = self.read().await?;
        voucher_view(&mut r, id).await
    }

    pub(crate) async fn set_voucher_cash_item(
        &self,
        actor: &Actor,
        id: VoucherId,
        pick: &CashItemPick,
    ) -> Result<VoucherCashItemView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let (v, _, _) = crate::vouchers::load_voucher(c, id).await?;
            may_change(
                &v,
                actor,
                "voucher_posted",
                "Chứng từ đã ghi sổ; bỏ ghi sổ trước khi đổi mục thu chi.",
            )?;
            pick_in_tx(c, actor, id, &pick.item).await?;
            voucher_view(c, id).await
        })
    }

    pub(crate) async fn cash_item_summary(
        &self,
        _actor: &Actor,
        from: Date,
        to: Date,
    ) -> Result<Vec<CashItemSummaryRow>, AppError> {
        let snap = self.ledger_snapshot().await?;
        summary(&mut *snap.tx.lock().await, from, to).await
    }
}

pub(crate) async fn summary(
    c: &mut SqliteConnection,
    from: Date,
    to: Date,
) -> Result<Vec<CashItemSummaryRow>, AppError> {
    let rows = sqlx::query(
        "SELECT COALESCE(ci.code, '') AS icode, COALESCE(ci.name, 'Chưa gắn mục thu chi') AS iname, \
         COALESCE(ci.kind, '') AS ikind, COALESCE(ci.b03_code, '') AS ib03, \
         SUM(CASE l.side WHEN 'D' THEN l.amount ELSE 0 END) AS rec, \
         SUM(CASE l.side WHEN 'C' THEN l.amount ELSE 0 END) AS pay, COUNT(DISTINCT e.voucher_id) AS n \
         FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
         LEFT JOIN account ca ON ca.id = l.contra_account_id \
         LEFT JOIN voucher_cash_item vc ON vc.voucher_id = e.voucher_id LEFT JOIN cash_item ci ON ci.id = vc.item_id \
         WHERE e.posting_date BETWEEN ?1 AND ?2 AND e.voided = 0 AND e.kind NOT IN ('opening', 'closing') \
         AND e.source NOT IN ('fx_revalue', 'fx_issue') AND (a.code LIKE '111%' OR a.code LIKE '112%') \
         AND NOT (COALESCE(ca.code, '') LIKE '111%' OR COALESCE(ca.code, '') LIKE '112%') \
         GROUP BY 1, 2, 3, 4 ORDER BY (icode = ''), icode",
    )
    .bind(format_date(from))
    .bind(format_date(to))
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    rows.iter()
        .map(|r| {
            Ok(CashItemSummaryRow {
                code: col(r, "icode")?,
                name: col(r, "iname")?,
                kind: col(r, "ikind")?,
                b03: col(r, "ib03")?,
                receipts: col(r, "rec")?,
                payments: col(r, "pay")?,
                vouchers: col(r, "n")?,
            })
        })
        .collect()
}

impl Db {
    pub(crate) async fn voucher_function(&self, id: VoucherId) -> Result<Function, AppError> {
        let mut r = self.read().await?;
        let t: Option<(String,)> = sqlx::query_as("SELECT voucher_type FROM voucher WHERE id = ?1")
            .bind(id.blob())
            .fetch_optional(&mut *r)
            .await
            .map_err(db)?;
        let t = t.ok_or_else(|| AppError::not_found("chứng từ"))?;
        let t = vab_domain::VoucherType::new(&t.0).map_err(AppError::internal)?;
        Ok(Function::for_voucher_type(&t))
    }

    pub(crate) async fn voucher_cash_item_extra(
        &self,
        _actor: &Actor,
        id: VoucherId,
    ) -> Result<Vec<(Function, Action)>, AppError> {
        Ok(vec![(self.voucher_function(id).await?, Action::USE)])
    }

    pub(crate) async fn set_voucher_cash_item_extra(
        &self,
        _actor: &Actor,
        id: VoucherId,
        _pick: &CashItemPick,
    ) -> Result<Vec<(Function, Action)>, AppError> {
        Ok(vec![(self.voucher_function(id).await?, Action::EDIT)])
    }
}

vab_app::cash_item_ops!(impl_port);

impl Db {
    pub fn cash_items(&self) -> vab_app::service::CashItemService<'_, Db> {
        vab_app::service::CashItemService::new(self)
    }
}
