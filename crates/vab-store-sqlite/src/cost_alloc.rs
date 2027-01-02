use crate::codec::*;
use crate::ledger_read::TURNOVER_ONLY;
use crate::stock::{bad, clean_code};
use crate::{Db, audit, db, in_tx};
use sqlx::SqliteConnection;
use std::collections::BTreeMap;
use time::Date;
use vab_app::AppError;
use vab_app::cost_alloc::*;
use vab_domain::permission::Actor;
use vab_domain::{DimId, DimKind};

const TURNOVER: &str =
    "SELECT a.code AS code, SUM(CASE WHEN l.side = 'D' THEN l.amount ELSE -l.amount END) AS net, ";
const TURNOVER_FROM: &str = " AS dim FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
     WHERE e.voided = 0 AND e.posting_date BETWEEN ?1 AND ?2 AND substr(a.code, 1, 1) IN ('5','6','7','8') AND ";

fn kind_ok(kind: DimKind) -> Result<(), AppError> {
    if matches!(
        kind,
        DimKind::Department | DimKind::Project | DimKind::Contract
    ) {
        Ok(())
    } else {
        Err(bad("Chỉ phân bổ cho phòng ban, công trình hoặc hợp đồng."))
    }
}

fn range_ok(from: Date, to: Date) -> Result<(), AppError> {
    if from > to {
        return Err(bad("Từ ngày phải trước hoặc bằng đến ngày."));
    }
    Ok(())
}

fn is_cost(code: &str) -> bool {
    COST_PREFIXES.iter().any(|p| code.starts_with(p))
}

async fn turnover(
    c: &mut SqliteConnection,
    kind: DimKind,
    from: Date,
    to: Date,
) -> Result<BTreeMap<(String, Option<Vec<u8>>), i64>, AppError> {
    let rows = sqlx::query(crate::sqlsafe::sql(&[
        TURNOVER,
        dim_column(kind),
        TURNOVER_FROM,
        TURNOVER_ONLY,
        " GROUP BY a.code, dim",
    ]))
    .bind(d2s(from))
    .bind(d2s(to))
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut out = BTreeMap::new();
    for r in &rows {
        out.insert((col(r, "code")?, col(r, "dim")?), col(r, "net")?);
    }
    Ok(out)
}

struct Dim {
    id: String,
    code: String,
    name: String,
    active: bool,
}

async fn dims_of_kind(
    c: &mut SqliteConnection,
    kind: DimKind,
) -> Result<BTreeMap<Vec<u8>, Dim>, AppError> {
    let rows = sqlx::query("SELECT id, code, name, active FROM dimension_value WHERE kind = ?1")
        .bind(kind.as_str())
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
    let mut out = BTreeMap::new();
    for r in &rows {
        let id: Vec<u8> = col(r, "id")?;
        out.insert(
            id.clone(),
            Dim {
                id: uuid_of(&id)?.to_string(),
                code: col(r, "code")?,
                name: col(r, "name")?,
                active: col::<i64>(r, "active")? != 0,
            },
        );
    }
    Ok(out)
}

async fn account_names(c: &mut SqliteConnection) -> Result<BTreeMap<String, String>, AppError> {
    let rows: Vec<(String, String)> = sqlx::query_as("SELECT code, name FROM account")
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
    Ok(rows.into_iter().collect())
}

async fn used_in(
    c: &mut SqliteConnection,
    kind: DimKind,
    from: Date,
    to: Date,
    account: &str,
    exclude: Option<i64>,
) -> Result<Option<String>, AppError> {
    let r: Option<(String,)> = sqlx::query_as(
        "SELECT s.code FROM cost_alloc s JOIN cost_alloc_cost k ON k.alloc_id = s.id \
         WHERE s.kind = ?1 AND s.from_date <= ?3 AND s.to_date >= ?2 AND k.account = ?4 AND (?5 IS NULL OR s.id <> ?5) \
         ORDER BY s.code LIMIT 1",
    )
    .bind(kind.as_str())
    .bind(d2s(from))
    .bind(d2s(to))
    .bind(account)
    .bind(exclude)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    Ok(r.map(|x| x.0))
}

struct Sheet {
    id: i64,
    code: String,
    name: String,
    kind: DimKind,
    from: Date,
    to: Date,
    basis: String,
    note: String,
    version: i64,
}

async fn sheets(c: &mut SqliteConnection, id: Option<i64>) -> Result<Vec<Sheet>, AppError> {
    let rows = sqlx::query(
        "SELECT id, code, name, kind, from_date, to_date, basis, note, version FROM cost_alloc \
         WHERE (?1 IS NULL OR id = ?1) ORDER BY from_date DESC, code",
    )
    .bind(id)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    rows.iter()
        .map(|r| {
            Ok(Sheet {
                id: col(r, "id")?,
                code: col(r, "code")?,
                name: col(r, "name")?,
                kind: DimKind::parse(&col::<String>(r, "kind")?)?,
                from: s2d(&col::<String>(r, "from_date")?)?,
                to: s2d(&col::<String>(r, "to_date")?)?,
                basis: col(r, "basis")?,
                note: col(r, "note")?,
                version: col(r, "version")?,
            })
        })
        .collect()
}

async fn view_of(c: &mut SqliteConnection, s: Sheet) -> Result<CostAllocView, AppError> {
    let now = turnover(c, s.kind, s.from, s.to).await?;
    let names = account_names(c).await?;
    let costs = sqlx::query(
        "SELECT account, source, percent, amount FROM cost_alloc_cost WHERE alloc_id = ?1 ORDER BY account",
    )
    .bind(s.id)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let lines = sqlx::query(
        "SELECT l.account, l.dim_id, l.ratio, l.amount, d.code, d.name FROM cost_alloc_line l \
         JOIN dimension_value d ON d.id = l.dim_id WHERE l.alloc_id = ?1 ORDER BY l.account, d.code",
    )
    .bind(s.id)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut out = Vec::with_capacity(costs.len());
    let (mut total, mut stale) = (0i64, false);
    for r in &costs {
        let account: String = col(r, "account")?;
        let source: i64 = col(r, "source")?;
        let amount: i64 = col(r, "amount")?;
        let source_now = now.get(&(account.clone(), None)).copied().unwrap_or(0);
        total += amount;
        stale |= source != source_now;
        let mut parts = Vec::new();
        for l in &lines {
            if col::<String>(l, "account")? != account {
                continue;
            }
            parts.push(AllocLineView {
                dim: uuid_of(&col::<Vec<u8>>(l, "dim_id")?)?.to_string(),
                code: col(l, "code")?,
                name: col(l, "name")?,
                ratio: col(l, "ratio")?,
                amount: col(l, "amount")?,
            });
        }
        out.push(AllocCostView {
            account_name: names.get(&account).cloned().unwrap_or_default(),
            account,
            source,
            source_now,
            percent: col(r, "percent")?,
            amount,
            lines: parts,
        });
    }
    Ok(CostAllocView {
        id: s.id,
        code: s.code,
        name: s.name,
        kind: s.kind,
        kind_label: s.kind.label().to_owned(),
        from: d2s(s.from),
        to: d2s(s.to),
        basis: s.basis,
        note: s.note,
        total,
        stale,
        costs: out,
        version: s.version,
    })
}

async fn view_by_id(c: &mut SqliteConnection, id: i64) -> Result<CostAllocView, AppError> {
    let s = sheets(c, Some(id))
        .await?
        .pop()
        .ok_or_else(|| AppError::not_found("bảng phân bổ chi phí"))?;
    view_of(c, s).await
}

fn check_ratios(
    ratios: &[AllocRatio],
    dims: &BTreeMap<Vec<u8>, Dim>,
    kind: DimKind,
    what: &str,
) -> Result<(), AppError> {
    let mut seen = std::collections::BTreeSet::new();
    for r in ratios {
        let d = dims.get(&r.dim.blob()).ok_or_else(|| {
            bad(format!(
                "{what}: có giá trị không thuộc danh mục {}.",
                kind.label()
            ))
        })?;
        if !d.active {
            return Err(bad(format!("{what}: {} đã ngừng theo dõi.", d.code)));
        }
        if !(1..=FULL).contains(&r.ratio) {
            return Err(bad(format!(
                "{what}: tỷ lệ của {} phải từ 0,01 % đến 100 %.",
                d.code
            )));
        }
        if !seen.insert(r.dim.blob()) {
            return Err(bad(format!("{what}: {} được chọn hai lần.", d.code)));
        }
    }
    let sum: i64 = ratios.iter().map(|r| r.ratio).sum();
    if sum != FULL {
        return Err(bad(format!(
            "{what}: tổng tỷ lệ là {},{:02} %, phải đúng 100 %.",
            sum / 100,
            sum % 100
        )));
    }
    Ok(())
}

async fn write_lines(
    c: &mut SqliteConnection,
    id: i64,
    i: &CostAllocInput,
) -> Result<(), AppError> {
    let dims = dims_of_kind(c, i.kind).await?;
    let source = turnover(c, i.kind, i.from, i.to).await?;
    if i.costs.is_empty() {
        return Err(bad("Chọn ít nhất một tài khoản chi phí để phân bổ."));
    }
    if i.costs.iter().any(|k| k.ratios.is_empty()) {
        check_ratios(&i.ratios, &dims, i.kind, "Tỷ lệ chung")?;
    }
    sqlx::query("DELETE FROM cost_alloc_cost WHERE alloc_id = ?1")
        .bind(id)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    sqlx::query("DELETE FROM cost_alloc_line WHERE alloc_id = ?1")
        .bind(id)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    let mut seen = std::collections::BTreeSet::new();
    for k in &i.costs {
        let account = k.account.trim();
        if !is_cost(account) {
            return Err(bad(format!(
                "TK {account} không thuộc các TK được phân bổ (632, 635, 641, 642, 811)."
            )));
        }
        if !seen.insert(account.to_owned()) {
            return Err(bad(format!("TK {account} được chọn hai lần.")));
        }
        let own = !k.ratios.is_empty();
        if own {
            check_ratios(&k.ratios, &dims, i.kind, &format!("Tỷ lệ của TK {account}"))?;
        }
        let ratios = if own { &k.ratios } else { &i.ratios };
        let percent = k.percent.unwrap_or(FULL);
        if !(1..=FULL).contains(&percent) {
            return Err(bad(format!(
                "TK {account}: phần đem phân bổ phải từ 0,01 % đến 100 %."
            )));
        }
        if let Some(other) = used_in(c, i.kind, i.from, i.to, account, Some(id)).await? {
            return Err(AppError::conflict(
                "cost_alloc_overlap",
                format!("TK {account} đã được phân bổ ở bảng {other} có kỳ trùng với bảng này."),
            ));
        }
        let from_ledger = source
            .get(&(account.to_owned(), None))
            .copied()
            .unwrap_or(0);
        let total = split_by_weight(from_ledger, &[percent, FULL - percent])[0];
        if total <= 0 {
            return Err(bad(format!(
                "TK {account} không còn chi phí chưa gắn {} trong kỳ để phân bổ.",
                i.kind.label().to_lowercase()
            )));
        }
        sqlx::query("INSERT INTO cost_alloc_cost (alloc_id, account, source, percent, amount) VALUES (?1,?2,?3,?4,?5)")
            .bind(id)
            .bind(account)
            .bind(from_ledger)
            .bind(percent)
            .bind(total)
            .execute(&mut *c)
            .await
            .map_err(db)?;
        let weights: Vec<i64> = ratios.iter().map(|r| r.ratio).collect();
        for (r, amount) in ratios.iter().zip(split_by_weight(total, &weights)) {
            sqlx::query("INSERT INTO cost_alloc_line (alloc_id, account, dim_id, ratio, amount) VALUES (?1,?2,?3,?4,?5)")
                .bind(id)
                .bind(account)
                .bind(r.dim.blob())
                .bind(r.ratio)
                .bind(amount)
                .execute(&mut *c)
                .await
                .map_err(db)?;
        }
    }
    Ok(())
}

struct Head {
    code: String,
    name: String,
}

fn head_of(i: &CostAllocInput) -> Result<Head, AppError> {
    kind_ok(i.kind)?;
    range_ok(i.from, i.to)?;
    if !matches!(i.basis.as_str(), "manual" | "revenue" | "direct_cost") {
        return Err(bad("Cách lấy tỷ lệ không hợp lệ."));
    }
    let name = i.name.trim();
    if name.is_empty() || name.chars().count() > 200 {
        return Err(bad("Tên bảng phân bổ là bắt buộc, tối đa 200 ký tự."));
    }
    if i.note.chars().count() > 500 {
        return Err(bad("Ghi chú tối đa 500 ký tự."));
    }
    Ok(Head {
        code: clean_code(&i.code, "bảng phân bổ")?,
        name: name.to_owned(),
    })
}

async fn code_free(c: &mut SqliteConnection, code: &str, id: i64) -> Result<(), AppError> {
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM cost_alloc WHERE code = ?1 AND id <> ?2")
        .bind(code)
        .bind(id)
        .fetch_one(&mut *c)
        .await
        .map_err(db)?;
    if n > 0 {
        return Err(AppError::conflict(
            "cost_alloc_code_taken",
            format!("Mã bảng phân bổ {code} đã được dùng."),
        ));
    }
    Ok(())
}

fn add(
    rows: &mut BTreeMap<Option<Vec<u8>>, AllocReportRow>,
    dim: &Option<Vec<u8>>,
    f: impl FnOnce(&mut AllocReportRow),
) {
    f(rows.entry(dim.clone()).or_default());
}

impl Db {
    pub(crate) async fn cost_alloc_sources(
        &self,
        _actor: &Actor,
        kind: DimKind,
        from: Date,
        to: Date,
        exclude: Option<i64>,
    ) -> Result<Vec<AllocSource>, AppError> {
        kind_ok(kind)?;
        range_ok(from, to)?;
        let mut r = self.read().await?;
        let c = &mut *r;
        let names = account_names(c).await?;
        let mut out = Vec::new();
        for ((account, dim), amount) in turnover(c, kind, from, to).await? {
            if dim.is_some() || amount <= 0 || !is_cost(&account) {
                continue;
            }
            out.push(AllocSource {
                name: names.get(&account).cloned().unwrap_or_default(),
                used_in: used_in(c, kind, from, to, &account, exclude).await?,
                account,
                amount,
            });
        }
        Ok(out)
    }

    pub(crate) async fn cost_alloc_basis(
        &self,
        _actor: &Actor,
        kind: DimKind,
        from: Date,
        to: Date,
        basis: &str,
    ) -> Result<Vec<AllocBasisRow>, AppError> {
        kind_ok(kind)?;
        range_ok(from, to)?;
        let (prefixes, sign): (&[&str], i64) = match basis {
            "revenue" => (&["511", "521"], -1),
            "direct_cost" => (&["621", "622", "623", "627", "632"], 1),
            _ => {
                return Err(bad(
                    "Căn cứ tính tỷ lệ phải là doanh thu hoặc chi phí trực tiếp.",
                ));
            }
        };
        let mut r = self.read().await?;
        let c = &mut *r;
        let dims = dims_of_kind(c, kind).await?;
        let mut sums: BTreeMap<Vec<u8>, i64> = BTreeMap::new();
        for ((account, dim), net) in turnover(c, kind, from, to).await? {
            if let Some(d) = dim
                && prefixes.iter().any(|p| account.starts_with(p))
                && dims.get(&d).is_some_and(|x| x.active)
            {
                *sums.entry(d).or_default() += sign * net;
            }
        }
        sums.retain(|_, v| *v > 0);
        let weights: Vec<i64> = sums.values().copied().collect();
        let ratios = split_by_weight(FULL, &weights);
        let mut out: Vec<AllocBasisRow> = sums
            .iter()
            .zip(ratios)
            .filter_map(|((d, value), ratio)| {
                dims.get(d).map(|x| AllocBasisRow {
                    dim: x.id.clone(),
                    code: x.code.clone(),
                    name: x.name.clone(),
                    value: *value,
                    ratio,
                })
            })
            .collect();
        out.sort_by(|a, b| a.code.cmp(&b.code));
        Ok(out)
    }

    pub(crate) async fn list_cost_allocs(
        &self,
        _actor: &Actor,
    ) -> Result<Vec<CostAllocView>, AppError> {
        let mut r = self.read().await?;
        let c = &mut *r;
        let mut out = Vec::new();
        for s in sheets(c, None).await? {
            out.push(view_of(c, s).await?);
        }
        Ok(out)
    }

    pub(crate) async fn create_cost_alloc(
        &self,
        actor: &Actor,
        input: &CostAllocInput,
    ) -> Result<CostAllocView, AppError> {
        let h = head_of(input)?;
        in_tx!(self, |tx| {
            let c = tx.c();
            code_free(c, &h.code, 0).await?;
            let id = sqlx::query(
                "INSERT INTO cost_alloc (code, name, kind, from_date, to_date, basis, note, created_by, created_at) \
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            )
            .bind(&h.code)
            .bind(&h.name)
            .bind(input.kind.as_str())
            .bind(d2s(input.from))
            .bind(d2s(input.to))
            .bind(&input.basis)
            .bind(input.note.trim())
            .bind(&actor.username)
            .bind(t2s(now()))
            .execute(&mut *c)
            .await
            .map_err(db)?
            .last_insert_rowid();
            write_lines(c, id, input).await?;
            audit::append(c, &actor.username, "cost_alloc_created", &h.code, "").await?;
            view_by_id(c, id).await
        })
    }

    pub(crate) async fn update_cost_alloc(
        &self,
        actor: &Actor,
        id: i64,
        input: &CostAllocInput,
    ) -> Result<CostAllocView, AppError> {
        self.update_cost_alloc_checked(actor, id, input, None).await
    }

    pub(crate) async fn update_cost_alloc_checked(
        &self,
        actor: &Actor,
        id: i64,
        input: &CostAllocInput,
        expected_version: Option<i64>,
    ) -> Result<CostAllocView, AppError> {
        let h = head_of(input)?;
        in_tx!(self, |tx| {
            let c = tx.c();
            let before = view_by_id(c, id).await?;
            if expected_version.is_some_and(|v| v != before.version) {
                return Err(AppError::conflict(
                    "version_conflict",
                    "Bảng phân bổ này vừa được người khác sửa. Đóng lại, mở bản mới rồi sửa tiếp.",
                ));
            }
            code_free(c, &h.code, id).await?;
            sqlx::query(
                "UPDATE cost_alloc SET code=?2, name=?3, kind=?4, from_date=?5, to_date=?6, basis=?7, note=?8, version=version+1 WHERE id=?1",
            )
            .bind(id)
            .bind(&h.code)
            .bind(&h.name)
            .bind(input.kind.as_str())
            .bind(d2s(input.from))
            .bind(d2s(input.to))
            .bind(&input.basis)
            .bind(input.note.trim())
            .execute(&mut *c)
            .await
            .map_err(db)?;
            write_lines(c, id, input).await?;
            audit::append(c, &actor.username, "cost_alloc_updated", &h.code, "").await?;
            view_by_id(c, id).await
        })
    }

    pub(crate) async fn delete_cost_alloc(&self, actor: &Actor, id: i64) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let v = view_by_id(c, id).await?;
            sqlx::query("DELETE FROM cost_alloc WHERE id = ?1")
                .bind(id)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            audit::append(c, &actor.username, "cost_alloc_deleted", &v.code, "").await?;
            Ok::<(), AppError>(())
        })
    }

    pub(crate) async fn cost_alloc_report(
        &self,
        _actor: &Actor,
        kind: DimKind,
        from: Date,
        to: Date,
    ) -> Result<AllocReport, AppError> {
        kind_ok(kind)?;
        range_ok(from, to)?;
        let mut r = self.read().await?;
        let c = &mut *r;
        let dims = dims_of_kind(c, kind).await?;
        let mut rows: BTreeMap<Option<Vec<u8>>, AllocReportRow> = BTreeMap::new();
        for ((account, dim), net) in turnover(c, kind, from, to).await? {
            if ["511", "521", "515", "711"]
                .iter()
                .any(|p| account.starts_with(p))
            {
                add(&mut rows, &dim, |x| x.revenue -= net);
            } else if is_cost(&account) {
                add(&mut rows, &dim, |x| x.direct_cost += net);
            }
        }
        let (mut used, mut warnings) = (Vec::new(), Vec::new());
        for s in sheets(c, None).await? {
            if s.kind != kind || s.to < from || s.from > to {
                continue;
            }
            if s.from < from || s.to > to {
                warnings.push(format!(
                    "Bảng {} ({} đến {}) chỉ trùng một phần khoảng xem nên không tính vào báo cáo.",
                    s.code,
                    d2s(s.from),
                    d2s(s.to)
                ));
                continue;
            }
            let v = view_of(c, s).await?;
            if v.stale {
                warnings.push(format!(
                    "Bảng {}: sổ đã đổi sau khi lập, cần tính lại.",
                    v.code
                ));
            }
            for l in v.costs.iter().flat_map(|k| &k.lines) {
                let id = l.dim.parse::<DimId>().map_err(AppError::internal)?.blob();
                add(&mut rows, &Some(id), |x| x.allocated += l.amount);
                add(&mut rows, &None, |x| x.allocated -= l.amount);
            }
            used.push(v.code);
        }
        used.sort();
        let mut total = AllocReportRow {
            name: "Cộng".into(),
            ..AllocReportRow::default()
        };
        let mut list = Vec::with_capacity(rows.len());
        let mut untagged = None;
        for (dim, mut x) in rows {
            x.result = x.revenue - x.direct_cost - x.allocated;
            total.revenue += x.revenue;
            total.direct_cost += x.direct_cost;
            total.allocated += x.allocated;
            total.result += x.result;
            match dim.and_then(|d| dims.get(&d)) {
                Some(d) => {
                    x.dim.clone_from(&d.id);
                    x.code.clone_from(&d.code);
                    x.name.clone_from(&d.name);
                    list.push(x);
                }
                None => {
                    x.name = "(Chưa gắn)".into();
                    untagged = Some(x);
                }
            }
        }
        list.sort_by(|a, b| a.code.cmp(&b.code));
        list.extend(untagged);
        Ok(AllocReport {
            kind,
            kind_label: kind.label().to_owned(),
            from: d2s(from),
            to: d2s(to),
            rows: list,
            total,
            sheets: used,
            warnings,
        })
    }
}

vab_app::cost_alloc_ops!(impl_port);

impl Db {
    pub fn cost_alloc(&self) -> vab_app::service::CostAllocService<'_, Db> {
        vab_app::service::CostAllocService::new(self)
    }
}
