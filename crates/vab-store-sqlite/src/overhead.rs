use crate::assets::account_ok;
use crate::codec::*;
use crate::stock::{bad, pks};
use crate::vouchers::{act_in_tx, save_in_tx};
use crate::{Db, audit, db, in_tx};
use sqlx::SqliteConnection;
use std::collections::BTreeMap;
use time::Date;
use vab_app::AppError;
use vab_app::input::VoucherLineInput;
use vab_app::overhead::*;
use vab_app::stock::StockCancelInput;
use vab_domain::period::ranges_compatible;
use vab_domain::permission::Actor;
use vab_domain::workflow::WorkflowAction;
use vab_domain::{DimId, Dims, VoucherId, VoucherStatus};

fn column(kind: &str) -> Result<&'static str, AppError> {
    match kind {
        "project" => Ok("l.dim_project"),
        "contract" => Ok("l.dim_contract"),
        "cost_object" => Ok("l.dim_cost_object"),
        _ => Err(bad(
            "Chọn loại đối tượng nhận: công trình, hợp đồng hoặc đối tượng tập hợp chi phí.",
        )),
    }
}

fn dims_of(kind: &str, id: DimId) -> Dims {
    let mut d = Dims::default();
    match kind {
        "project" => d.project = Some(id),
        "contract" => d.contract = Some(id),
        _ => d.cost_object = Some(id),
    }
    d
}

async fn unallocated(
    c: &mut SqliteConnection,
    from: Date,
    to: Date,
) -> Result<Vec<(String, String, i64)>, AppError> {
    sqlx::query_as(
        "SELECT a.code, a.name, COALESCE(SUM(CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END), 0) AS net \
         FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
         WHERE e.voided = 0 AND e.kind NOT IN ('opening','closing') AND e.posting_date BETWEEN ?1 AND ?2 \
         AND (a.code LIKE '621%' OR a.code LIKE '622%' OR a.code LIKE '623%' OR a.code LIKE '627%') \
         AND ((l.dim_project IS NULL AND l.dim_contract IS NULL AND l.dim_cost_object IS NULL) \
           OR e.voucher_id IN (SELECT voucher_id FROM overhead_run)) \
         GROUP BY a.code, a.name HAVING net <> 0 ORDER BY a.code",
    )
    .bind(d2s(from))
    .bind(d2s(to))
    .fetch_all(&mut *c)
    .await
    .map_err(db)
}

fn dmy(d: Date) -> String {
    format!("{:02}/{:02}/{}", d.day(), u8::from(d.month()), d.year())
}

async fn ensure_not_overlapping(
    c: &mut SqliteConnection,
    from: Date,
    to: Date,
) -> Result<(), AppError> {
    let posted: Vec<(String, String)> = sqlx::query_as(
        "SELECT from_date, to_date FROM overhead_run WHERE status = 'posted' ORDER BY from_date, id",
    )
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    for (f, t) in posted {
        let old = (s2d(&f)?, s2d(&t)?);
        if !ranges_compatible(old, (from, to)) {
            return Err(AppError::conflict(
                "overhead_overlaps",
                format!(
                    "Chi phí chung từ {} đến {} đã phân bổ. Hãy hủy lần đó trước khi chọn khoảng khác.",
                    dmy(old.0),
                    dmy(old.1)
                ),
            ));
        }
    }
    Ok(())
}

struct Target {
    id: Vec<u8>,
    code: String,
    name: String,
    weight: i64,
}

async fn ledger_basis(
    c: &mut SqliteConnection,
    i: &OverheadInput,
    column: &'static str,
) -> Result<BTreeMap<Vec<u8>, i64>, AppError> {
    let (accounts, sign) = match i.basis.as_str() {
        "material" => ("a.code LIKE '621%'", 1),
        "labor" => ("a.code LIKE '622%'", 1),
        "direct" => (
            "(a.code LIKE '621%' OR a.code LIKE '622%' OR a.code LIKE '623%')",
            1,
        ),
        "revenue" => ("(a.code LIKE '511%' OR a.code LIKE '512%')", -1),
        _ => return Err(bad("Tiêu thức phân bổ không hợp lệ.")),
    };
    let sql = crate::sqlsafe::sql(&[
        "SELECT ",
        column,
        " AS dim, SUM(CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END) AS net \
         FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
         WHERE e.voided = 0 AND e.kind NOT IN ('opening','closing') AND e.posting_date BETWEEN ?1 AND ?2 \
         AND (e.voucher_id IS NULL OR e.voucher_id NOT IN (SELECT voucher_id FROM jobcost_run WHERE voucher_id IS NOT NULL \
           UNION SELECT voucher_id FROM stage_run WHERE voucher_id IS NOT NULL \
           UNION SELECT voucher_id FROM overhead_run)) AND ",
        accounts,
        " AND ",
        column,
        " IS NOT NULL GROUP BY 1",
    ]);
    let rows: Vec<(Vec<u8>, i64)> = sqlx::query_as(sql)
        .bind(d2s(i.from))
        .bind(d2s(i.to))
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
    Ok(rows.into_iter().map(|(d, n)| (d, n * sign)).collect())
}

async fn targets(
    c: &mut SqliteConnection,
    i: &OverheadInput,
    column: &'static str,
) -> Result<Vec<Target>, AppError> {
    let rows: Vec<(Vec<u8>, String, String, i64)> = sqlx::query_as(
        "SELECT id, code, name, active FROM dimension_value WHERE kind = ?1 ORDER BY code",
    )
    .bind(&i.kind)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let manual = i.basis == "manual";
    if manual && i.targets.is_empty() {
        return Err(bad(
            "Phân bổ theo số nhập tay thì phải nhập tiêu thức cho từng đối tượng.",
        ));
    }
    let basis = if manual {
        BTreeMap::new()
    } else {
        ledger_basis(c, i, column).await?
    };
    let mut out: Vec<Target> = Vec::new();
    if i.targets.is_empty() {
        for (id, code, name, active) in rows {
            let weight = basis.get(&id).copied().unwrap_or(0);
            if active != 0 && weight > 0 {
                out.push(Target {
                    id,
                    code,
                    name,
                    weight,
                });
            }
        }
        return Ok(out);
    }
    for t in &i.targets {
        let code = t.code.trim();
        let (id, code, name, active) = rows
            .iter()
            .find(|r| r.1.eq_ignore_ascii_case(code))
            .cloned()
            .ok_or_else(|| bad(format!("Không có đối tượng {code}.")))?;
        if active == 0 {
            return Err(bad(format!("Đối tượng {code} đã ngừng theo dõi.")));
        }
        if out.iter().any(|x| x.id == id) {
            return Err(bad(format!("Đối tượng {code} chọn hai lần.")));
        }
        let weight = if manual {
            units4(&t.weight)
                .ok_or_else(|| bad(format!("Tiêu thức của {code} không hợp lệ: {}", t.weight)))?
        } else {
            basis.get(&id).copied().unwrap_or(0).max(0)
        };
        out.push(Target {
            id,
            code,
            name,
            weight,
        });
    }
    Ok(out)
}

struct Plan {
    sources: Vec<OverheadSource>,
    targets: Vec<Target>,
    matrix: Vec<Vec<i64>>,
    wip: String,
    idle_account: String,
    capacity: String,
    memo: String,
}

impl Plan {
    fn view(&self, i: &OverheadInput) -> OverheadView {
        let total: i64 = self.sources.iter().map(|s| s.amount).sum();
        let idle: i64 = self.sources.iter().map(|s| s.idle).sum();
        OverheadView {
            id: 0,
            kind: i.kind.clone(),
            from: d2s(i.from),
            to: d2s(i.to),
            basis: i.basis.clone(),
            capacity: self.capacity.clone(),
            acct_wip: self.wip.clone(),
            acct_idle: self.idle_account.clone(),
            memo: self.memo.clone(),
            sources: self.sources.clone(),
            targets: self
                .targets
                .iter()
                .enumerate()
                .map(|(j, t)| OverheadTarget {
                    code: t.code.clone(),
                    name: t.name.clone(),
                    weight: t.weight,
                    amount: self.matrix.iter().map(|r| r[j]).sum(),
                })
                .collect(),
            total,
            idle,
            allocated: total - idle,
            voucher_id: None,
            voucher_no: None,
            status: "preview".to_owned(),
            cancel_reason: String::new(),
        }
    }
}

async fn plan(c: &mut SqliteConnection, i: &OverheadInput) -> Result<Plan, AppError> {
    if i.from > i.to {
        return Err(bad("Từ ngày phải không sau đến ngày."));
    }
    let column = column(&i.kind)?;
    ensure_not_overlapping(c, i.from, i.to).await?;
    let wip =
        crate::leafpick::given_or(c, Some(&i.acct_wip), "154", "tài khoản chi phí dở dang").await?;
    let idle_account =
        crate::leafpick::given_or(c, Some(&i.acct_idle), "632", "tài khoản giá vốn").await?;
    account_ok(c, &wip, "chi phí dở dang", &["asset"]).await?;
    account_ok(c, &idle_account, "giá vốn", &["expense"]).await?;
    let capacity = i.capacity.trim().to_owned();
    let cap = if capacity.is_empty() {
        None
    } else {
        Some(
            units4(&capacity)
                .ok_or_else(|| bad("Mức công suất là số % từ 0, tối đa 4 chữ số lẻ, ví dụ 80."))?,
        )
    };
    let memo = i.memo.split_whitespace().collect::<Vec<_>>().join(" ");
    if memo.chars().count() > 300 {
        return Err(bad("Diễn giải tối đa 300 ký tự."));
    }
    let picked = |code: &str| {
        if i.accounts.is_empty() {
            code.starts_with("627")
        } else {
            i.accounts.iter().any(|a| a.trim() == code)
        }
    };
    let mut sources = Vec::new();
    for (account, name, amount) in unallocated(c, i.from, i.to).await? {
        if !picked(&account) {
            continue;
        }
        let fixed = i
            .fixed_accounts
            .iter()
            .any(|f| !f.trim().is_empty() && account.starts_with(f.trim()));
        sources.push(OverheadSource {
            account,
            name,
            amount,
            fixed,
            idle: if fixed { idle_part(amount, cap) } else { 0 },
        });
    }
    if let Some(a) = i
        .accounts
        .iter()
        .find(|a| !sources.iter().any(|s| s.account == a.trim()))
    {
        return Err(bad(format!(
            "TK {} không còn chi phí chưa phân bổ trong kỳ.",
            a.trim()
        )));
    }
    let targets = targets(c, i, column).await?;
    let weights: Vec<i64> = targets.iter().map(|t| t.weight).collect();
    let rest: Vec<i64> = sources.iter().map(|s| s.amount - s.idle).collect();
    if rest.iter().any(|r| *r != 0) && weights.iter().all(|w| *w <= 0) {
        return Err(AppError::conflict(
            "overhead_no_basis",
            "Không có đối tượng nào có tiêu thức phân bổ trong kỳ. Hãy đổi tiêu thức hoặc nhập tay.",
        ));
    }
    Ok(Plan {
        matrix: spread(&rest, &weights),
        sources,
        targets,
        wip,
        idle_account,
        capacity,
        memo,
    })
}

const RUN_SELECT: &str = "SELECT r.*, v.voucher_no AS vno FROM overhead_run r LEFT JOIN voucher v ON v.id = r.voucher_id";

async fn run_view(
    c: &mut SqliteConnection,
    r: &sqlx::sqlite::SqliteRow,
) -> Result<OverheadView, AppError> {
    let id: i64 = col(r, "id")?;
    let sources: Vec<(String, Option<String>, i64, i64, i64)> = sqlx::query_as(
        "SELECT s.account, a.name, s.amount, s.fixed, s.idle FROM overhead_source s \
         LEFT JOIN account a ON a.code = s.account WHERE s.run_id = ?1 ORDER BY s.account",
    )
    .bind(id)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let targets: Vec<(String, String, i64, i64)> = sqlx::query_as(
        "SELECT d.code, d.name, t.weight, t.amount FROM overhead_target t JOIN dimension_value d ON d.id = t.dim_id \
         WHERE t.run_id = ?1 ORDER BY d.code",
    )
    .bind(id)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let (total, idle): (i64, i64) = (col(r, "total")?, col(r, "idle")?);
    Ok(OverheadView {
        id,
        kind: col(r, "dim_kind")?,
        from: col(r, "from_date")?,
        to: col(r, "to_date")?,
        basis: col(r, "basis")?,
        capacity: col(r, "capacity")?,
        acct_wip: col(r, "acct_wip")?,
        acct_idle: col(r, "acct_idle")?,
        memo: col(r, "memo")?,
        sources: sources
            .into_iter()
            .map(|(account, name, amount, fixed, idle)| OverheadSource {
                account,
                name: name.unwrap_or_default(),
                amount,
                fixed: fixed != 0,
                idle,
            })
            .collect(),
        targets: targets
            .into_iter()
            .map(|(code, name, weight, amount)| OverheadTarget {
                code,
                name,
                weight,
                amount,
            })
            .collect(),
        total,
        idle,
        allocated: total - idle,
        voucher_id: Some(uuid_of(&col::<Vec<u8>>(r, "voucher_id")?)?.to_string()),
        voucher_no: col(r, "vno")?,
        status: col(r, "status")?,
        cancel_reason: col(r, "cancel_reason")?,
    })
}

async fn one(c: &mut SqliteConnection, id: i64) -> Result<OverheadView, AppError> {
    let r = sqlx::query(crate::sqlsafe::sql(&[RUN_SELECT, " WHERE r.id = ?1"]))
        .bind(id)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?
        .ok_or_else(|| AppError::not_found("lần phân bổ chi phí chung"))?;
    run_view(c, &r).await
}

impl Db {
    pub(crate) async fn overhead_sources(
        &self,
        _actor: &Actor,
        from: Date,
        to: Date,
    ) -> Result<Vec<OverheadSource>, AppError> {
        let mut c = self.read().await?;
        Ok(unallocated(&mut c, from, to)
            .await?
            .into_iter()
            .map(|(account, name, amount)| OverheadSource {
                account,
                name,
                amount,
                fixed: false,
                idle: 0,
            })
            .collect())
    }

    pub(crate) async fn overhead_preview(
        &self,
        _actor: &Actor,
        input: &OverheadInput,
    ) -> Result<OverheadView, AppError> {
        let mut c = self.read().await?;
        Ok(plan(&mut c, input).await?.view(input))
    }

    pub(crate) async fn overhead_runs(
        &self,
        _actor: &Actor,
        year: i32,
    ) -> Result<Vec<OverheadView>, AppError> {
        let mut c = self.read().await?;
        let rows = sqlx::query(crate::sqlsafe::sql(&[
            RUN_SELECT,
            " WHERE r.to_date LIKE ?1 ORDER BY r.to_date DESC, r.id DESC",
        ]))
        .bind(format!("{year:04}-%"))
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        let mut out = Vec::with_capacity(rows.len());
        for r in &rows {
            out.push(run_view(&mut c, r).await?);
        }
        Ok(out)
    }

    pub(crate) async fn overhead_post(
        &self,
        actor: &Actor,
        input: &OverheadInput,
    ) -> Result<OverheadView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let p = plan(c, input).await?;
            let v = p.view(input);
            if v.total <= 0 {
                return Err(bad("Trong kỳ không có chi phí chung cần phân bổ."));
            }
            for (t, a) in p.targets.iter().zip(&v.targets) {
                if a.amount < 0 {
                    return Err(bad(format!(
                        "Số phân bổ cho {} âm; hãy kiểm tra TK chi phí.",
                        t.code
                    )));
                }
            }
            let memo = if p.memo.is_empty() {
                format!("Phân bổ chi phí chung từ {} đến {}", v.from, v.to)
            } else {
                p.memo.clone()
            };
            let mut lines = Vec::new();
            let mut push = |debit: &str, credit: &str, amount: i64, dims: Dims, memo: String| {
                if amount == 0 {
                    return;
                }
                let (debit, credit) = if amount > 0 {
                    (debit, credit)
                } else {
                    (credit, debit)
                };
                lines.push(VoucherLineInput {
                    debit_code: Some(debit.to_owned()),
                    credit_code: Some(credit.to_owned()),
                    amount: Some(amount.abs()),
                    memo,
                    dims,
                    ..Default::default()
                });
            };
            for (s, row) in p.sources.iter().zip(&p.matrix) {
                for (t, amount) in p.targets.iter().zip(row) {
                    let dims = dims_of(&input.kind, DimId::from_uuid(uuid_of(&t.id)?));
                    push(
                        &p.wip,
                        &s.account,
                        *amount,
                        dims,
                        format!("{memo}: {}", t.code),
                    );
                }
                push(
                    &p.idle_account,
                    &s.account,
                    s.idle,
                    Dims::default(),
                    format!("{memo}: định phí dưới công suất bình thường"),
                );
            }
            let saved = save_in_tx(c, actor, None, &pks(input.to, memo, lines), None).await?;
            let vid = saved.voucher.id;
            if saved.voucher.status != VoucherStatus::Posted {
                act_in_tx(c, actor, vid, WorkflowAction::SelfPost, "", None).await?;
            }
            let id = sqlx::query(
                "INSERT INTO overhead_run (dim_kind, from_date, to_date, basis, capacity, acct_wip, acct_idle, memo, total, idle, \
                 voucher_id, created_by, created_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",
            )
            .bind(&input.kind)
            .bind(d2s(input.from))
            .bind(d2s(input.to))
            .bind(&input.basis)
            .bind(&p.capacity)
            .bind(&p.wip)
            .bind(&p.idle_account)
            .bind(&p.memo)
            .bind(v.total)
            .bind(v.idle)
            .bind(vid.blob())
            .bind(&actor.username)
            .bind(t2s(now()))
            .execute(&mut *c)
            .await
            .map_err(db)?
            .last_insert_rowid();
            for s in &p.sources {
                sqlx::query("INSERT INTO overhead_source (run_id, account, amount, fixed, idle) VALUES (?1,?2,?3,?4,?5)")
                    .bind(id)
                    .bind(&s.account)
                    .bind(s.amount)
                    .bind(i64::from(s.fixed))
                    .bind(s.idle)
                    .execute(&mut *c)
                    .await
                    .map_err(db)?;
            }
            for (t, a) in p.targets.iter().zip(&v.targets) {
                sqlx::query("INSERT INTO overhead_target (run_id, dim_id, weight, amount) VALUES (?1,?2,?3,?4)")
                    .bind(id)
                    .bind(&t.id)
                    .bind(t.weight)
                    .bind(a.amount)
                    .execute(&mut *c)
                    .await
                    .map_err(db)?;
            }
            audit::append(
                c,
                &actor.username,
                "overhead_posted",
                &format!("{} {}", v.from, v.to),
                &v.total.to_string(),
            )
            .await?;
            one(c, id).await
        })
    }

    pub(crate) async fn overhead_cancel(
        &self,
        actor: &Actor,
        id: i64,
        input: &StockCancelInput,
    ) -> Result<OverheadView, AppError> {
        let reason = input.reason.trim().to_owned();
        if reason.is_empty() {
            return Err(AppError::bad_request(
                "reason_required",
                "Phải nhập lý do hủy.",
            ));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let row: Option<(Vec<u8>, String)> =
                sqlx::query_as("SELECT voucher_id, status FROM overhead_run WHERE id = ?1")
                    .bind(id)
                    .fetch_optional(&mut *c)
                    .await
                    .map_err(db)?;
            let (voucher, status) =
                row.ok_or_else(|| AppError::not_found("lần phân bổ chi phí chung"))?;
            if status != "posted" {
                return Err(AppError::conflict(
                    "already_cancelled",
                    "Lần phân bổ này đã hủy.",
                ));
            }
            let used: Option<String> = sqlx::query_scalar(
                "SELECT d.code FROM overhead_target t JOIN overhead_run r ON r.id = t.run_id JOIN dimension_value d ON d.id = t.dim_id \
                 WHERE t.run_id = ?1 AND t.amount <> 0 AND (EXISTS (SELECT 1 FROM jobcost_run j WHERE j.dim_id = t.dim_id \
                   AND j.status = 'posted' AND j.to_date >= r.to_date AND j.created_at >= r.created_at) \
                 OR EXISTS (SELECT 1 FROM stage_run g JOIN stage_step s ON s.route_id = g.route_id WHERE s.dim_id = t.dim_id \
                   AND g.status = 'posted' AND g.to_date >= r.to_date AND g.created_at >= r.created_at)) ORDER BY d.code LIMIT 1",
            )
            .bind(id)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
            if let Some(code) = used {
                return Err(AppError::conflict(
                    "overhead_used",
                    format!(
                        "{code} đã tính giá thành sau lần phân bổ này. Hãy hủy lần tính giá thành đó trước."
                    ),
                ));
            }
            act_in_tx(
                c,
                actor,
                VoucherId::from_uuid(uuid_of(&voucher)?),
                WorkflowAction::Cancel,
                &reason,
                input.date,
            )
            .await?;
            sqlx::query(
                "UPDATE overhead_run SET status = 'cancelled', cancel_reason = ?2 WHERE id = ?1",
            )
            .bind(id)
            .bind(&reason)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "overhead_cancelled",
                &id.to_string(),
                &reason,
            )
            .await?;
            one(c, id).await
        })
    }
}

vab_app::overhead_ops!(impl_port);

impl Db {
    pub fn overheads(&self) -> vab_app::service::OverheadService<'_, Db> {
        vab_app::service::OverheadService::new(self)
    }
}
