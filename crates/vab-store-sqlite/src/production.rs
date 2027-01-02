use crate::assets::account_ok;
use crate::codec::*;
use crate::{Db, audit, db, in_tx};
use sqlx::SqliteConnection;
use std::collections::{BTreeMap, HashSet};
use vab_app::AppError;
use vab_app::production::*;
use vab_domain::DimId;
use vab_domain::dates::parse_date;
use vab_domain::permission::Actor;

fn bad(msg: impl Into<String>) -> AppError {
    AppError::bad_request("invalid_input", msg)
}

fn clean(label: &str, s: &str, max: usize, required: bool) -> Result<String, AppError> {
    let t = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if required && t.is_empty() {
        return Err(bad(format!("{label} là bắt buộc.")));
    }
    if t.chars().count() > max || t.chars().any(char::is_control) {
        return Err(bad(format!(
            "{label}: tối đa {max} ký tự, không có ký tự điều khiển."
        )));
    }
    Ok(t)
}

fn clean_code(s: &str) -> Result<String, AppError> {
    let t = s.trim();
    if t.is_empty()
        || t.chars().count() > 20
        || t.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(bad(
            "Số lệnh không hợp lệ: không được để trống, không chứa khoảng trắng, tối đa 20 ký tự.",
        ));
    }
    Ok(t.to_owned())
}

fn due(s: &str, from: &str) -> Result<String, AppError> {
    let t = s.trim();
    if t.is_empty() {
        return Ok(String::new());
    }
    let d = parse_date(t).map_err(|_| bad(format!("Ngày hoàn thành không hợp lệ: {t}")))?;
    let d = d2s(d);
    if d.as_str() < from {
        return Err(bad("Ngày hoàn thành phải từ ngày lệnh trở đi."));
    }
    Ok(d)
}

async fn checked_lines(
    c: &mut SqliteConnection,
    lines: &[ProductionLine],
) -> Result<Vec<ProductionLine>, AppError> {
    if let Some(e) = check_lines(lines) {
        return Err(bad(e));
    }
    let mut out = Vec::with_capacity(lines.len());
    for (i, l) in lines.iter().enumerate() {
        let item: Option<(String, String)> = sqlx::query_as(
            "SELECT code, name FROM stock_item WHERE LOWER(code) = LOWER(?1) AND active = 1",
        )
        .bind(l.item.trim())
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?;
        let Some((code, name)) = item else {
            return Err(bad(format!(
                "Dòng {}: không có mặt hàng {} đang theo dõi.",
                i + 1,
                l.item.trim()
            )));
        };
        let wh = l.warehouse.trim();
        let warehouse = if wh.is_empty() {
            String::new()
        } else {
            let w: Option<String> = sqlx::query_scalar(
                "SELECT code FROM warehouse WHERE LOWER(code) = LOWER(?1) AND active = 1",
            )
            .bind(wh)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
            w.ok_or_else(|| bad(format!("Dòng {}: không có kho {wh} đang theo dõi.", i + 1)))?
        };
        out.push(ProductionLine {
            item: code,
            item_name: name,
            qty: l.qty.trim().to_owned(),
            coef: l.coef.trim().to_owned(),
            warehouse,
        });
    }
    Ok(out)
}

async fn write_lines(
    c: &mut SqliteConnection,
    order: i64,
    lines: &[ProductionLine],
) -> Result<(), AppError> {
    sqlx::query("DELETE FROM production_order_line WHERE order_id = ?1")
        .bind(order)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    for (i, l) in lines.iter().enumerate() {
        sqlx::query(
            "INSERT INTO production_order_line (order_id, line_no, item_code, qty, coef, warehouse) VALUES (?1,?2,?3,?4,?5,?6)",
        )
        .bind(order)
        .bind(i as i64 + 1)
        .bind(&l.item)
        .bind(&l.qty)
        .bind(&l.coef)
        .bind(&l.warehouse)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    }
    Ok(())
}

pub(crate) async fn object_costs(
    c: &mut SqliteConnection,
    dim: &[u8],
) -> Result<(i64, i64, i64, i64), AppError> {
    let opening: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(material + labor + machine + overhead), 0) FROM opening_wip WHERE dim_id = ?1",
    )
    .bind(dim)
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    let net: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END), 0) \
         FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
         WHERE e.voided = 0 AND e.kind NOT IN ('opening','closing') AND l.dim_cost_object = ?1 \
         AND (a.code LIKE '621%' OR a.code LIKE '622%' OR a.code LIKE '623%' OR a.code LIKE '627%' OR a.code LIKE '154%') \
         AND (a.code LIKE '154%' OR e.voucher_id IS NULL OR e.voucher_id NOT IN (SELECT voucher_id FROM overhead_run))",
    )
    .bind(dim)
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    let (finished, runs): (i64, i64) = sqlx::query_as(
        "SELECT COALESCE(SUM(finished), 0), COUNT(*) FROM jobcost_run WHERE dim_id = ?1 AND status = 'posted'",
    )
    .bind(dim)
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    Ok((opening, net + finished, finished, runs))
}

const ORDER_SELECT: &str = "SELECT o.id, o.dim_id, d.code, d.name, o.order_date, o.due_date, o.status, o.note \
    FROM production_order o JOIN dimension_value d ON d.id = o.dim_id";

async fn load(c: &mut SqliteConnection, id: i64) -> Result<ProductionOrder, AppError> {
    let r = sqlx::query(crate::sqlsafe::sql(&[ORDER_SELECT, " WHERE o.id = ?1"]))
        .bind(id)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?
        .ok_or_else(|| AppError::not_found("lệnh sản xuất"))?;
    view(c, &r).await
}

async fn view(
    c: &mut SqliteConnection,
    r: &sqlx::sqlite::SqliteRow,
) -> Result<ProductionOrder, AppError> {
    let id: i64 = col(r, "id")?;
    let dim: Vec<u8> = col(r, "dim_id")?;
    let lines: Vec<(String, String, String, String, Option<String>)> = sqlx::query_as(
        "SELECT l.item_code, l.qty, l.coef, l.warehouse, i.name FROM production_order_line l \
         LEFT JOIN stock_item i ON i.code = l.item_code WHERE l.order_id = ?1 ORDER BY l.line_no",
    )
    .bind(id)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let (opening_wip, cost, finished, runs) = object_costs(c, &dim).await?;
    Ok(ProductionOrder {
        id,
        dim_id: uuid_of(&dim)?.to_string(),
        code: col(r, "code")?,
        name: col(r, "name")?,
        date: col(r, "order_date")?,
        due_date: col(r, "due_date")?,
        status: col(r, "status")?,
        note: col(r, "note")?,
        lines: lines
            .into_iter()
            .map(|(item, qty, coef, warehouse, name)| ProductionLine {
                item,
                item_name: name.unwrap_or_default(),
                qty,
                coef,
                warehouse,
            })
            .collect(),
        opening_wip,
        cost,
        finished,
        runs,
    })
}

impl Db {
    pub(crate) async fn list_production_orders(
        &self,
        _actor: &Actor,
        status: Option<&str>,
    ) -> Result<Vec<ProductionOrder>, AppError> {
        let status = status.map(str::trim).filter(|s| !s.is_empty());
        if let Some(s) = status
            && !["open", "done", "cancelled"].contains(&s)
        {
            return Err(bad("Trạng thái phải là open, done hoặc cancelled."));
        }
        let mut c = self.read().await?;
        let rows = sqlx::query(crate::sqlsafe::sql(&[
            ORDER_SELECT,
            " WHERE (?1 IS NULL OR o.status = ?1) ORDER BY o.order_date DESC, d.code DESC LIMIT 1000",
        ]))
        .bind(status)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        let mut out = Vec::with_capacity(rows.len());
        for r in &rows {
            out.push(view(&mut c, r).await?);
        }
        Ok(out)
    }

    pub(crate) async fn production_order(
        &self,
        _actor: &Actor,
        id: i64,
    ) -> Result<ProductionOrder, AppError> {
        let mut c = self.read().await?;
        load(&mut c, id).await
    }

    pub(crate) async fn create_production_order(
        &self,
        actor: &Actor,
        input: &ProductionOrderInput,
    ) -> Result<ProductionOrder, AppError> {
        let code = clean_code(&input.code)?;
        let name = clean("Diễn giải", &input.name, 200, true)?;
        let note = clean("Ghi chú", &input.note, 500, false)?;
        let date = d2s(input.date);
        let due_date = due(&input.due_date, &date)?;
        in_tx!(self, |tx| {
            let c = tx.c();
            let lines = checked_lines(c, &input.lines).await?;
            let dup: Option<i64> = sqlx::query_scalar(
                "SELECT 1 FROM dimension_value WHERE kind = 'cost_object' AND LOWER(code) = LOWER(?1)",
            )
            .bind(&code)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
            if dup.is_some() {
                return Err(AppError::conflict(
                    "dimension_exists",
                    format!("Mã {code} đã có trong danh mục đối tượng tập hợp chi phí."),
                ));
            }
            sqlx::query(
                "INSERT OR IGNORE INTO dim_category (kind, code, name) VALUES ('cost_object', 'LSX', 'Lệnh sản xuất')",
            )
            .execute(&mut *c)
            .await
            .map_err(db)?;
            let dim = DimId::new().blob();
            sqlx::query(
                "INSERT INTO dimension_value (id, kind, code, name, note, active, category, start_date, end_date) \
                 VALUES (?1, 'cost_object', ?2, ?3, '', 1, 'LSX', ?4, ?5)",
            )
            .bind(&dim)
            .bind(&code)
            .bind(&name)
            .bind(&date)
            .bind(&due_date)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            let id = sqlx::query(
                "INSERT INTO production_order (dim_id, order_date, due_date, status, note, created_by, created_at) \
                 VALUES (?1,?2,?3,'open',?4,?5,?6)",
            )
            .bind(&dim)
            .bind(&date)
            .bind(&due_date)
            .bind(&note)
            .bind(&actor.username)
            .bind(t2s(now()))
            .execute(&mut *c)
            .await
            .map_err(db)?
            .last_insert_rowid();
            write_lines(c, id, &lines).await?;
            audit::append(
                c,
                &actor.username,
                "production_order_created",
                &code,
                &format!("{} thành phẩm", lines.len()),
            )
            .await?;
            load(c, id).await
        })
    }

    pub(crate) async fn update_production_order(
        &self,
        actor: &Actor,
        id: i64,
        input: &ProductionOrderInput,
    ) -> Result<ProductionOrder, AppError> {
        let name = clean("Diễn giải", &input.name, 200, true)?;
        let note = clean("Ghi chú", &input.note, 500, false)?;
        let date = d2s(input.date);
        let due_date = due(&input.due_date, &date)?;
        in_tx!(self, |tx| {
            let c = tx.c();
            let before = load(c, id).await?;
            if before.status != "open" {
                return Err(AppError::conflict(
                    "production_order_closed",
                    "Chỉ sửa được lệnh đang thực hiện. Hãy chuyển lệnh về Đang thực hiện trước.",
                ));
            }
            let lines = checked_lines(c, &input.lines).await?;
            let dim = uuid_of_str(&before.dim_id)?;
            sqlx::query("UPDATE dimension_value SET name = ?2, start_date = ?3, end_date = ?4 WHERE id = ?1")
                .bind(&dim)
                .bind(&name)
                .bind(&date)
                .bind(&due_date)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            sqlx::query(
                "UPDATE production_order SET order_date = ?2, due_date = ?3, note = ?4 WHERE id = ?1",
            )
            .bind(id)
            .bind(&date)
            .bind(&due_date)
            .bind(&note)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            write_lines(c, id, &lines).await?;
            audit::append(
                c,
                &actor.username,
                "production_order_updated",
                &before.code,
                &format!("{} thành phẩm", lines.len()),
            )
            .await?;
            load(c, id).await
        })
    }

    pub(crate) async fn set_production_status(
        &self,
        actor: &Actor,
        id: i64,
        input: &ProductionStatusInput,
    ) -> Result<ProductionOrder, AppError> {
        let status = input.status.trim().to_owned();
        if !["open", "done", "cancelled"].contains(&status.as_str()) {
            return Err(bad("Trạng thái phải là open, done hoặc cancelled."));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let before = load(c, id).await?;
            if before.status == status {
                return Ok(before);
            }
            if status == "cancelled" && (before.cost != 0 || before.opening_wip != 0) {
                return Err(AppError::conflict(
                    "production_order_has_cost",
                    "Lệnh đã có chi phí hoặc dở dang đầu kỳ nên không hủy được; hãy chuyển lệnh sang Đã hoàn thành.",
                ));
            }
            let dim = uuid_of_str(&before.dim_id)?;
            sqlx::query("UPDATE dimension_value SET active = ?2 WHERE id = ?1")
                .bind(&dim)
                .bind(i64::from(status != "cancelled"))
                .execute(&mut *c)
                .await
                .map_err(db)?;
            sqlx::query("UPDATE production_order SET status = ?2 WHERE id = ?1")
                .bind(id)
                .bind(&status)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "production_order_status",
                &before.code,
                &format!("{} → {status}", before.status),
            )
            .await?;
            load(c, id).await
        })
    }

    pub(crate) async fn opening_wip(&self, _actor: &Actor) -> Result<OpeningWip, AppError> {
        let mut c = self.read().await?;
        read_wip(&mut c).await
    }

    pub(crate) async fn set_opening_wip(
        &self,
        actor: &Actor,
        input: &OpeningWipInput,
    ) -> Result<OpeningWip, AppError> {
        self.set_opening_wip_checked(actor, input, None).await
    }

    pub(crate) async fn set_opening_wip_checked(
        &self,
        actor: &Actor,
        input: &OpeningWipInput,
        reason: Option<&str>,
    ) -> Result<OpeningWip, AppError> {
        let reason = reason.map(str::trim).unwrap_or("");
        if input.lines.len() > 1000 {
            return Err(bad("Tối đa 1.000 dòng chi phí dở dang đầu kỳ."));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let old: Vec<WipRow> = sqlx::query_as(
                "SELECT dim_id, account, material, labor, machine, overhead FROM opening_wip",
            )
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
            if !old.is_empty() || !input.lines.is_empty() {
                let start = crate::load::settings(c).await?.books_start_date;
                crate::load::ensure_period_open(c, start).await?;
            }
            let mut rows: Vec<(Vec<u8>, String, &OpeningWipLine)> = Vec::new();
            let mut seen = HashSet::new();
            for (i, l) in input.lines.iter().enumerate() {
                let n = i + 1;
                if [l.material, l.labor, l.machine, l.overhead]
                    .iter()
                    .any(|v| *v < 0)
                {
                    return Err(bad(format!("Dòng {n}: số tiền không được âm.")));
                }
                if l.total() == 0 {
                    continue;
                }
                let kind = l.kind.trim();
                if !WIP_KINDS.contains(&kind) {
                    return Err(bad(format!(
                        "Dòng {n}: loại đối tượng phải là đối tượng THCP, công trình hoặc hợp đồng."
                    )));
                }
                let dim: Option<Vec<u8>> = sqlx::query_scalar(
                    "SELECT id FROM dimension_value WHERE kind = ?1 AND LOWER(code) = LOWER(?2)",
                )
                .bind(kind)
                .bind(l.code.trim())
                .fetch_optional(&mut *c)
                .await
                .map_err(db)?;
                let dim = dim.ok_or_else(|| {
                    bad(format!(
                        "Dòng {n}: không có đối tượng {} trong danh mục.",
                        l.code.trim()
                    ))
                })?;
                let account = match l.account.trim() {
                    "" => "154".to_owned(),
                    a => a.to_owned(),
                };
                account_ok(c, &account, "chi phí dở dang", &["asset"]).await?;
                if !seen.insert((dim.clone(), account.clone())) {
                    return Err(bad(format!(
                        "Dòng {n}: đối tượng {} trên TK {account} đã có ở dòng trước.",
                        l.code.trim()
                    )));
                }
                rows.push((dim, account, l));
            }
            let old_total: i64 = old.iter().map(|r| r.2 + r.3 + r.4 + r.5).sum();
            let had_rows = !old.is_empty();
            let mut before: BTreeMap<(Vec<u8>, String), [i64; 4]> = old
                .into_iter()
                .map(|(d, a, m, l, mc, o)| ((d, a), [m, l, mc, o]))
                .collect();
            let mut changed: Vec<Vec<u8>> = Vec::new();
            for (dim, account, l) in &rows {
                let now = [l.material, l.labor, l.machine, l.overhead];
                if before.remove(&(dim.clone(), account.clone())) != Some(now) {
                    changed.push(dim.clone());
                }
            }
            changed.extend(before.into_keys().map(|(d, _)| d));
            for dim in changed {
                let (month, code): (Option<String>, String) = sqlx::query_as(
                    "SELECT (SELECT MAX(month) FROM (\
                       SELECT SUBSTR(to_date, 1, 7) AS month FROM jobcost_run WHERE dim_id = ?1 AND status = 'posted' \
                       UNION ALL \
                       SELECT g.month FROM stage_run g JOIN stage_step s ON s.route_id = g.route_id \
                         WHERE s.dim_id = ?1 AND g.status = 'posted')), \
                     COALESCE((SELECT code FROM dimension_value WHERE id = ?1), '')",
                )
                .bind(&dim)
                .fetch_one(&mut *c)
                .await
                .map_err(db)?;
                if let Some(month) = month {
                    let month = month
                        .split_once('-')
                        .map_or_else(|| month.clone(), |(y, m)| format!("{m}/{y}"));
                    return Err(AppError::conflict(
                        "opening_wip_used",
                        format!(
                            "Số dở dang đầu kỳ của {code} đã dùng cho lần tính giá thành tháng {month}. Hãy hủy lần tính đó trước."
                        ),
                    ));
                }
            }
            if rows.is_empty() && had_rows && reason.is_empty() {
                return Err(AppError::bad_request(
                    "reason_required",
                    "Bạn đang xóa toàn bộ chi phí dở dang đầu kỳ. Nhập lý do rồi ghi lại.",
                ));
            }
            sqlx::query("DELETE FROM opening_wip")
                .execute(&mut *c)
                .await
                .map_err(db)?;
            for (dim, account, l) in &rows {
                sqlx::query(
                    "INSERT INTO opening_wip (dim_id, account, material, labor, machine, overhead) VALUES (?1,?2,?3,?4,?5,?6)",
                )
                .bind(dim)
                .bind(account)
                .bind(l.material)
                .bind(l.labor)
                .bind(l.machine)
                .bind(l.overhead)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            }
            let total: i64 = rows.iter().map(|(_, _, l)| l.total()).sum();
            audit::append(
                c,
                &actor.username,
                "opening_wip_saved",
                &rows.len().to_string(),
                &format!("Tổng cũ {old_total}, tổng mới {total}. {reason}"),
            )
            .await?;
            read_wip(c).await
        })
    }
}

type WipRow = (Vec<u8>, String, i64, i64, i64, i64);

fn uuid_of_str(s: &str) -> Result<Vec<u8>, AppError> {
    uuid::Uuid::parse_str(s)
        .map(|u| u.as_bytes().to_vec())
        .map_err(|_| AppError::not_found("đối tượng tập hợp chi phí"))
}

async fn read_wip(c: &mut SqliteConnection) -> Result<OpeningWip, AppError> {
    type Row = (String, String, String, String, i64, i64, i64, i64);
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT d.kind, d.code, d.name, w.account, w.material, w.labor, w.machine, w.overhead \
         FROM opening_wip w JOIN dimension_value d ON d.id = w.dim_id ORDER BY w.account, d.kind, d.code",
    )
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let lines: Vec<OpeningWipLine> = rows
        .into_iter()
        .map(
            |(kind, code, name, account, material, labor, machine, overhead)| OpeningWipLine {
                kind,
                code,
                name,
                account,
                material,
                labor,
                machine,
                overhead,
            },
        )
        .collect();
    let mut detail: BTreeMap<String, i64> = BTreeMap::new();
    for l in &lines {
        *detail.entry(l.account.clone()).or_default() += l.total();
    }
    let mut checks = Vec::new();
    for (account, d) in detail {
        let opening: i64 = sqlx::query_scalar(
            "SELECT COALESCE(SUM(CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END), 0) \
             FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
             WHERE e.voided = 0 AND e.kind = 'opening' AND a.code = ?1",
        )
        .bind(&account)
        .fetch_one(&mut *c)
        .await
        .map_err(db)?;
        checks.push(OpeningWipCheck {
            account,
            detail: d,
            opening,
        });
    }
    Ok(OpeningWip { lines, checks })
}

vab_app::production_ops!(impl_port);

impl Db {
    pub fn production(&self) -> vab_app::service::ProductionService<'_, Db> {
        vab_app::service::ProductionService::new(self)
    }
}
