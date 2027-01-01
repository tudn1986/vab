use crate::codec::*;
use crate::{Db, audit, db, in_tx};
use sqlx::SqliteConnection;
use time::Date;
use vab_app::AppError;
use vab_app::dim_extra::*;
use vab_domain::dates::{format_date, parse_date};
use vab_domain::permission::Actor;
use vab_domain::{DimId, DimKind};

fn bad(msg: impl Into<String>) -> AppError {
    AppError::bad_request("invalid_input", msg)
}

fn clean_code(s: &str) -> Result<String, AppError> {
    let t = s.trim();
    if t.is_empty()
        || t.chars().count() > 20
        || t.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(bad(
            "Mã không hợp lệ: không được để trống, không chứa khoảng trắng, tối đa 20 ký tự.",
        ));
    }
    Ok(t.to_owned())
}

fn clean_name(s: &str) -> Result<String, AppError> {
    let t = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.is_empty() || t.chars().count() > 200 || t.chars().any(char::is_control) {
        return Err(bad("Tên là bắt buộc, tối đa 200 ký tự."));
    }
    Ok(t)
}

fn clean_date(label: &str, s: &str) -> Result<String, AppError> {
    let t = s.trim();
    if t.is_empty() {
        return Ok(String::new());
    }
    parse_date(t)
        .map(format_date)
        .map_err(|_| bad(format!("{label} phải có dạng YYYY-MM-DD.")))
}

async fn head(
    c: &mut SqliteConnection,
    id: DimId,
) -> Result<(DimKind, String, String, String), AppError> {
    let r: Option<(String, String, String, String)> =
        sqlx::query_as("SELECT kind, code, name, start_date FROM dimension_value WHERE id = ?1")
            .bind(id.blob())
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
    let (k, code, name, start) = r.ok_or_else(|| AppError::not_found("giá trị chiều"))?;
    Ok((DimKind::parse(&k)?, code, name, start))
}

const DETAIL: &str = "SELECT d.id, d.kind, d.code, d.name, COALESCE(p.code, '') AS pcode, COALESCE(p.name, '') AS pname, \
     d.category, COALESCE(c.name, '') AS cname, d.start_date, d.end_date FROM dimension_value d \
     LEFT JOIN dimension_value p ON p.id = d.parent_id LEFT JOIN dim_category c ON c.kind = d.kind AND c.code = d.category";

fn detail_row(r: &sqlx::sqlite::SqliteRow) -> Result<DimDetail, AppError> {
    Ok(DimDetail {
        id: get_dim_id(r, "id")?.as_uuid().to_string(),
        kind: col(r, "kind")?,
        code: col(r, "code")?,
        name: col(r, "name")?,
        parent: col(r, "pcode")?,
        parent_name: col(r, "pname")?,
        category: col(r, "category")?,
        category_name: col(r, "cname")?,
        start_date: col(r, "start_date")?,
        end_date: col(r, "end_date")?,
    })
}

async fn detail(c: &mut SqliteConnection, id: DimId) -> Result<DimDetail, AppError> {
    let sql = crate::sqlsafe::sql(&[DETAIL, " WHERE d.id = ?1"]);
    let r = sqlx::query(sql)
        .bind(id.blob())
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?
        .ok_or_else(|| AppError::not_found("giá trị chiều"))?;
    detail_row(&r)
}

async fn budget_lines(c: &mut SqliteConnection, id: DimId) -> Result<Vec<BudgetLine>, AppError> {
    let rows: Vec<(String, String, i64, String)> = sqlx::query_as(
        "SELECT b.item_code, COALESCE(e.name, ''), b.amount, b.note FROM dim_budget b \
         LEFT JOIN dimension_value e ON e.kind = 'expense_item' AND e.code = b.item_code \
         WHERE b.dim_id = ?1 ORDER BY b.item_code = '', b.item_code",
    )
    .bind(id.blob())
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    Ok(rows
        .into_iter()
        .map(|(item, item_name, amount, note)| BudgetLine {
            item,
            item_name,
            amount,
            note,
        })
        .collect())
}

async fn budget(c: &mut SqliteConnection, id: DimId) -> Result<DimBudget, AppError> {
    let (kind, code, name, _) = head(c, id).await?;
    let lines = budget_lines(c, id).await?;
    Ok(DimBudget {
        kind: kind.as_str().to_owned(),
        code,
        name,
        total: lines.iter().map(|l| l.amount).sum(),
        lines,
    })
}

async fn actual(
    c: &mut SqliteConnection,
    kind: DimKind,
    id: DimId,
    from: &str,
    to: &str,
) -> Result<Vec<(String, String, i64)>, AppError> {
    let sql = crate::sqlsafe::sql(&[
        "SELECT COALESCE(e.code, '') AS icode, COALESCE(e.name, '') AS iname, a.code AS acode, COALESCE(ca.code, '') AS ccode, \
         SUM(CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END) AS amt \
         FROM ledger_line l JOIN ledger_entry en ON en.id = l.entry_id JOIN account a ON a.id = l.account_id \
         LEFT JOIN account ca ON ca.id = l.contra_account_id LEFT JOIN dimension_value e ON e.id = l.dim_expense_item WHERE ",
        crate::codec::dim_column(kind),
        " = ?1 AND en.posting_date BETWEEN ?2 AND ?3 AND en.voided = 0 AND en.kind <> 'closing' GROUP BY 1, 2, 3, 4",
    ]);
    let rows = sqlx::query(sql)
        .bind(id.blob())
        .bind(from)
        .bind(to)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
    let mut out: Vec<(String, String, i64)> = Vec::new();
    for r in &rows {
        let acode: String = col(r, "acode")?;
        let ccode: String = col(r, "ccode")?;
        if !is_cost_account(&acode) || is_skipped_contra(&ccode) {
            continue;
        }
        let item: String = col(r, "icode")?;
        let amt: i64 = col(r, "amt")?;
        match out.iter_mut().find(|x| x.0 == item) {
            Some(x) => x.2 += amt,
            None => out.push((item, col(r, "iname")?, amt)),
        }
    }
    Ok(out)
}

impl Db {
    pub(crate) async fn list_dim_categories(
        &self,
        _actor: &Actor,
        kind: Option<DimKind>,
    ) -> Result<Vec<DimCategory>, AppError> {
        let mut r = self.read().await?;
        let rows: Vec<(String, String, String, i64)> = sqlx::query_as(
            "SELECT c.kind, c.code, c.name, (SELECT COUNT(*) FROM dimension_value d WHERE d.kind = c.kind AND d.category = c.code) \
             FROM dim_category c WHERE (?1 IS NULL OR c.kind = ?1) ORDER BY c.kind, c.code COLLATE NOCASE",
        )
        .bind(kind.map(DimKind::as_str))
        .fetch_all(&mut *r)
        .await
        .map_err(db)?;
        Ok(rows
            .into_iter()
            .map(|(kind, code, name, used)| DimCategory {
                kind,
                code,
                name,
                used,
            })
            .collect())
    }

    pub(crate) async fn save_dim_category(
        &self,
        actor: &Actor,
        input: &DimCategory,
    ) -> Result<DimCategory, AppError> {
        let kind = DimKind::parse(input.kind.trim())?;
        let code = clean_code(&input.code)?;
        let name = clean_name(&input.name)?;
        in_tx!(self, |tx| {
            let c = tx.c();
            sqlx::query(
                "INSERT INTO dim_category (kind, code, name) VALUES (?1, ?2, ?3) \
                 ON CONFLICT (kind, code) DO UPDATE SET name = excluded.name",
            )
            .bind(kind.as_str())
            .bind(&code)
            .bind(&name)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "dim_category_saved",
                &code,
                &format!("{}: {name}", kind.label()),
            )
            .await?;
            let used: (i64,) = sqlx::query_as(
                "SELECT COUNT(*) FROM dimension_value WHERE kind = ?1 AND category = ?2",
            )
            .bind(kind.as_str())
            .bind(&code)
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
            Ok::<DimCategory, AppError>(DimCategory {
                kind: kind.as_str().to_owned(),
                code: code.clone(),
                name: name.clone(),
                used: used.0,
            })
        })
    }

    pub(crate) async fn delete_dim_category(
        &self,
        actor: &Actor,
        kind: DimKind,
        code: &str,
    ) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let used: (i64,) = sqlx::query_as(
                "SELECT COUNT(*) FROM dimension_value WHERE kind = ?1 AND category = ?2",
            )
            .bind(kind.as_str())
            .bind(code)
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
            if used.0 > 0 {
                return Err(AppError::conflict(
                    "dim_category_used",
                    format!(
                        "Phân loại {code} đang được {} giá trị chiều dùng; đổi phân loại của chúng trước.",
                        used.0
                    ),
                ));
            }
            let n = sqlx::query("DELETE FROM dim_category WHERE kind = ?1 AND code = ?2")
                .bind(kind.as_str())
                .bind(code)
                .execute(&mut *c)
                .await
                .map_err(db)?
                .rows_affected();
            if n == 0 {
                return Err(AppError::not_found("phân loại"));
            }
            audit::append(
                c,
                &actor.username,
                "dim_category_deleted",
                code,
                kind.label(),
            )
            .await?;
            Ok::<(), AppError>(())
        })
    }

    pub(crate) async fn list_dim_details(
        &self,
        _actor: &Actor,
        kind: Option<DimKind>,
    ) -> Result<Vec<DimDetail>, AppError> {
        let mut r = self.read().await?;
        let sql = crate::sqlsafe::sql(&[
            DETAIL,
            " WHERE (?1 IS NULL OR d.kind = ?1) ORDER BY d.kind, d.code COLLATE NOCASE",
        ]);
        let rows = sqlx::query(sql)
            .bind(kind.map(DimKind::as_str))
            .fetch_all(&mut *r)
            .await
            .map_err(db)?;
        rows.iter().map(detail_row).collect()
    }

    pub(crate) async fn dim_detail(
        &self,
        _actor: &Actor,
        id: DimId,
    ) -> Result<DimDetail, AppError> {
        let mut r = self.read().await?;
        detail(&mut r, id).await
    }

    pub(crate) async fn set_dim_detail(
        &self,
        actor: &Actor,
        id: DimId,
        input: &DimDetailInput,
    ) -> Result<DimDetail, AppError> {
        let start = clean_date("Ngày bắt đầu", &input.start_date)?;
        let end = clean_date("Ngày kết thúc", &input.end_date)?;
        if !start.is_empty() && !end.is_empty() && end < start {
            return Err(bad("Ngày kết thúc phải từ ngày bắt đầu trở đi."));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let (kind, code, _, _) = head(c, id).await?;
            let parent: Option<Vec<u8>> = if input.parent.trim().is_empty() {
                None
            } else {
                let p: Option<(Vec<u8>,)> = sqlx::query_as(
                    "SELECT id FROM dimension_value WHERE kind = ?1 AND lower(code) = lower(?2)",
                )
                .bind(kind.as_str())
                .bind(input.parent.trim())
                .fetch_optional(&mut *c)
                .await
                .map_err(db)?;
                let p = p.ok_or_else(|| {
                    bad(format!(
                        "Cấp trên {} không có trong danh mục {}.",
                        input.parent.trim(),
                        kind.label()
                    ))
                })?;
                let mut cur = Some(p.0.clone());
                let mut steps = 0;
                while let Some(x) = cur {
                    if x == id.blob() {
                        return Err(bad(
                            "Không chọn được cấp trên là chính nó hoặc một cấp dưới của nó.",
                        ));
                    }
                    steps += 1;
                    if steps > 100 {
                        break;
                    }
                    let up: Option<(Option<Vec<u8>>,)> =
                        sqlx::query_as("SELECT parent_id FROM dimension_value WHERE id = ?1")
                            .bind(&x)
                            .fetch_optional(&mut *c)
                            .await
                            .map_err(db)?;
                    cur = up.and_then(|u| u.0);
                }
                Some(p.0)
            };
            let category = input.category.trim().to_owned();
            if !category.is_empty() {
                let f: Option<(i64,)> =
                    sqlx::query_as("SELECT 1 FROM dim_category WHERE kind = ?1 AND code = ?2")
                        .bind(kind.as_str())
                        .bind(&category)
                        .fetch_optional(&mut *c)
                        .await
                        .map_err(db)?;
                if f.is_none() {
                    return Err(bad(format!(
                        "Phân loại {category} không có cho {}.",
                        kind.label()
                    )));
                }
            }
            sqlx::query(
                "UPDATE dimension_value SET parent_id = ?2, category = ?3, start_date = ?4, end_date = ?5 WHERE id = ?1",
            )
            .bind(id.blob())
            .bind(parent)
            .bind(&category)
            .bind(&start)
            .bind(&end)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "dimension_detail_updated",
                &code,
                &format!(
                    "{}: cấp trên {}, phân loại {category}",
                    kind.label(),
                    input.parent.trim()
                ),
            )
            .await?;
            detail(c, id).await
        })
    }

    pub(crate) async fn dim_budget(
        &self,
        _actor: &Actor,
        id: DimId,
    ) -> Result<DimBudget, AppError> {
        let mut r = self.read().await?;
        budget(&mut r, id).await
    }

    pub(crate) async fn set_dim_budget(
        &self,
        actor: &Actor,
        id: DimId,
        input: &DimBudgetInput,
    ) -> Result<DimBudget, AppError> {
        if input.lines.len() > 500 {
            return Err(bad("Dự toán tối đa 500 dòng."));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let (kind, code, _, _) = head(c, id).await?;
            if kind == DimKind::ExpenseItem {
                return Err(bad(
                    "Khoản mục chi phí không có dự toán riêng; lập dự toán cho công trình, đối tượng THCP, hợp đồng hoặc phòng ban.",
                ));
            }
            let mut lines: Vec<(String, i64, String)> = Vec::new();
            for (i, l) in input.lines.iter().enumerate() {
                let n = i + 1;
                if l.amount < 0 {
                    return Err(bad(format!("Dòng {n}: số dự toán không được âm.")));
                }
                if l.amount == 0 {
                    continue;
                }
                let item = if l.item.trim().is_empty() {
                    String::new()
                } else {
                    let e: Option<(String,)> = sqlx::query_as(
                        "SELECT code FROM dimension_value WHERE kind = 'expense_item' AND lower(code) = lower(?1)",
                    )
                    .bind(l.item.trim())
                    .fetch_optional(&mut *c)
                    .await
                    .map_err(db)?;
                    e.ok_or_else(|| {
                        bad(format!(
                            "Dòng {n}: khoản mục {} không có trong danh mục.",
                            l.item.trim()
                        ))
                    })?
                    .0
                };
                if lines.iter().any(|x| x.0 == item) {
                    return Err(bad(format!(
                        "Dòng {n}: khoản mục {item} đã có ở dòng trước."
                    )));
                }
                let note = l.note.split_whitespace().collect::<Vec<_>>().join(" ");
                if note.chars().count() > 500 {
                    return Err(bad(format!("Dòng {n}: ghi chú tối đa 500 ký tự.")));
                }
                lines.push((item, l.amount, note));
            }
            sqlx::query("DELETE FROM dim_budget WHERE dim_id = ?1")
                .bind(id.blob())
                .execute(&mut *c)
                .await
                .map_err(db)?;
            for (item, amount, note) in &lines {
                sqlx::query("INSERT INTO dim_budget (dim_id, item_code, amount, note) VALUES (?1, ?2, ?3, ?4)")
                    .bind(id.blob())
                    .bind(item)
                    .bind(amount)
                    .bind(note)
                    .execute(&mut *c)
                    .await
                    .map_err(db)?;
            }
            let total: i64 = lines.iter().map(|x| x.1).sum();
            audit::append(
                c,
                &actor.username,
                "dim_budget_saved",
                &code,
                &format!("{}: {} dòng, tổng {total}", kind.label(), lines.len()),
            )
            .await?;
            budget(c, id).await
        })
    }

    pub(crate) async fn dim_budget_report(
        &self,
        _actor: &Actor,
        id: DimId,
        from: Option<Date>,
        to: Date,
    ) -> Result<BudgetReport, AppError> {
        let snap = self.ledger_snapshot().await?;
        let mut c = snap.tx.lock().await;
        let (kind, code, name, start) = head(&mut c, id).await?;
        let from = match from {
            Some(d) => format_date(d),
            None if !start.is_empty() => start,
            None => "0001-01-01".to_owned(),
        };
        let to = format_date(to);
        if to < from {
            return Err(bad("Đến ngày phải từ ngày bắt đầu trở đi."));
        }
        let b = budget_lines(&mut c, id).await?;
        let a = actual(&mut c, kind, id, &from, &to).await?;
        let rows = merge_budget(&b, &a);
        Ok(BudgetReport {
            kind: kind.as_str().to_owned(),
            code,
            name,
            from,
            to,
            budget: rows.iter().map(|r| r.budget).sum(),
            actual: rows.iter().map(|r| r.actual).sum(),
            rows,
        })
    }
}

vab_app::dim_extra_ops!(impl_port);

impl Db {
    pub fn dim_extra(&self) -> vab_app::service::DimExtraService<'_, Db> {
        vab_app::service::DimExtraService::new(self)
    }
}
