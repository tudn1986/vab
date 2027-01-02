use crate::account_move::code_at;
use crate::assets::account_ok;
use crate::codec::*;
use crate::loans::check_version;
use crate::stock::{bad, clean_code, pks};
use crate::vouchers::{act_in_tx, save_in_tx};
use crate::{Db, audit, db, in_tx};
use sqlx::SqliteConnection;
use std::collections::{BTreeMap, HashMap};
use time::Date;
use vab_app::AppError;
use vab_app::deferred::*;
use vab_app::input::VoucherLineInput;
use vab_app::stock::StockCancelInput;
use vab_domain::VoucherId;
use vab_domain::VoucherStatus;
use vab_domain::amortization::Month;
use vab_domain::permission::Actor;
use vab_domain::workflow::WorkflowAction;

vab_app::deferred_ops!(impl_port);

impl Db {
    pub fn deferred(&self) -> vab_app::service::DeferredService<'_, Db> {
        vab_app::service::DeferredService::new(self)
    }
}

const SELECT: &str = "SELECT id, code, name, object_code, deferred_account, revenue_account, amount, months, start_month, \
     status, stopped_month, note, version FROM deferred_revenue";

type Row = (
    i64,
    String,
    String,
    String,
    String,
    String,
    i64,
    i64,
    String,
    String,
    String,
    String,
    i64,
);

struct Item {
    id: i64,
    code: String,
    name: String,
    object_code: String,
    deferred_account: String,
    revenue_account: String,
    amount: i64,
    months: u32,
    start: Month,
    status: String,
    stopped: Option<Month>,
    note: String,
    version: i64,
}

fn month_arg(s: &str) -> Result<Month, AppError> {
    Month::parse(s).ok_or_else(|| bad("Tháng phải có dạng yyyy-MM."))
}

fn vn_month(m: Month) -> String {
    format!("{:02}/{}", m.month(), m.year())
}

fn id_bytes(v: VoucherId) -> Vec<u8> {
    v.as_uuid().as_bytes().to_vec()
}

fn item_of(r: Row) -> Result<Item, AppError> {
    Ok(Item {
        id: r.0,
        code: r.1,
        name: r.2,
        object_code: r.3,
        deferred_account: r.4,
        revenue_account: r.5,
        amount: r.6,
        months: u32::try_from(r.7).unwrap_or(0),
        start: month_arg(&r.8)?,
        status: r.9,
        stopped: if r.10.is_empty() {
            None
        } else {
            Some(month_arg(&r.10)?)
        },
        note: r.11,
        version: r.12,
    })
}

async fn books_start(c: &mut SqliteConnection) -> Result<Month, AppError> {
    let s: String =
        sqlx::query_scalar("SELECT books_start_date FROM accounting_settings WHERE id = 1")
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
    Ok(Month::of(s2d(&s)?))
}

async fn load(c: &mut SqliteConnection, id: Option<i64>) -> Result<Vec<Item>, AppError> {
    let rows: Vec<Row> = match id {
        Some(id) => sqlx::query_as(crate::sqlsafe::sql(&[SELECT, " WHERE id = ?1"]))
            .bind(id)
            .fetch_all(&mut *c)
            .await
            .map_err(db)?,
        None => sqlx::query_as(crate::sqlsafe::sql(&[SELECT, " ORDER BY code"]))
            .fetch_all(&mut *c)
            .await
            .map_err(db)?,
    };
    rows.into_iter().map(item_of).collect()
}

type Posted = HashMap<(i64, Month), (i64, String, Month)>;

async fn posted(c: &mut SqliteConnection) -> Result<Posted, AppError> {
    let rows: Vec<(i64, String, String, i64, String)> = sqlx::query_as(
        "SELECT r.item_id, r.month, r.run_month, r.amount, COALESCE(v.voucher_no, '') FROM deferred_revenue_run r \
         LEFT JOIN voucher v ON v.id = r.voucher_id",
    )
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut out = HashMap::new();
    for (id, m, rm, a, no) in rows {
        out.insert((id, month_arg(&m)?), (a, no, month_arg(&rm)?));
    }
    Ok(out)
}

fn schedule(it: &Item, start: Month, done: &Posted) -> (Vec<DeferredMonth>, i64, i64) {
    let (mut before, mut booked) = (0, 0);
    let rows = split(it.amount, it.months)
        .into_iter()
        .enumerate()
        .map(|(k, amount)| {
            let m = it.start.plus(k as i64);
            let p = done.get(&(it.id, m));
            let state = if m < start {
                before += amount;
                "before_books"
            } else if p.is_some() {
                booked += amount;
                "posted"
            } else if it.stopped.is_some_and(|s| m >= s) {
                "stopped"
            } else {
                "due"
            };
            DeferredMonth {
                month: m.to_string(),
                amount,
                state: state.into(),
                voucher_no: p.map(|x| x.1.clone()),
            }
        })
        .collect();
    (rows, before, booked)
}

fn view(it: Item, start: Month, done: &Posted) -> DeferredRevenue {
    let (rows, before, booked) = schedule(&it, start, done);
    DeferredRevenue {
        id: it.id,
        code: it.code,
        name: it.name,
        object_code: it.object_code,
        deferred_account: it.deferred_account,
        revenue_account: it.revenue_account,
        amount: it.amount,
        months: it.months,
        start_month: it.start.to_string(),
        status: it.status,
        stopped_month: it.stopped.map(|m| m.to_string()).unwrap_or_default(),
        note: it.note,
        version: it.version,
        before_books: before,
        posted: booked,
        remaining: it.amount - before - booked,
        schedule: rows,
    }
}

async fn read_one(c: &mut SqliteConnection, id: i64) -> Result<DeferredRevenue, AppError> {
    let it = load(c, Some(id))
        .await?
        .pop()
        .ok_or_else(|| AppError::not_found("khoản doanh thu chưa thực hiện"))?;
    let start = books_start(c).await?;
    let done = posted(c).await?;
    Ok(view(it, start, &done))
}

fn text(label: &str, s: &str, max: usize, required: bool) -> Result<String, AppError> {
    let t = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if required && t.is_empty() {
        return Err(bad(format!("{label} là bắt buộc.")));
    }
    if t.chars().count() > max {
        return Err(bad(format!("{label}: tối đa {max} ký tự.")));
    }
    Ok(t)
}

struct Checked {
    name: String,
    object_code: String,
    deferred_account: String,
    revenue_account: String,
    amount: i64,
    months: u32,
    start: Month,
    note: String,
}

async fn checked(
    c: &mut SqliteConnection,
    input: &DeferredRevenueInput,
) -> Result<Checked, AppError> {
    let name = text("Tên khoản", &input.name, 200, true)?;
    let note = text("Ghi chú", &input.note, 500, false)?;
    let deferred_account = match input.deferred_account.trim() {
        "" => "3387".to_owned(),
        a => a.to_owned(),
    };
    account_ok(
        c,
        &deferred_account,
        "doanh thu chưa thực hiện",
        &["liability"],
    )
    .await?;
    let revenue_account = input.revenue_account.trim().to_owned();
    if revenue_account.is_empty() {
        return Err(bad("Phải nhập tài khoản doanh thu."));
    }
    account_ok(c, &revenue_account, "doanh thu", &["revenue"]).await?;
    if input.amount <= 0 {
        return Err(bad("Số tiền phân bổ phải lớn hơn 0."));
    }
    if !(1..=600).contains(&input.months) {
        return Err(bad("Số tháng phân bổ từ 1 đến 600."));
    }
    if i64::from(input.months) > input.amount {
        return Err(bad("Số tiền nhỏ hơn số tháng: không chia được."));
    }
    let start = month_arg(&input.start_month)
        .map_err(|_| bad("Tháng bắt đầu phân bổ phải có dạng yyyy-MM."))?;
    let object_code = match input.object_code.trim() {
        "" => String::new(),
        o => sqlx::query_scalar::<_, String>(
            "SELECT code FROM accounting_object WHERE LOWER(code) = LOWER(?1)",
        )
        .bind(o)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?
        .ok_or_else(|| bad(format!("Không có đối tượng {o}.")))?,
    };
    Ok(Checked {
        name,
        object_code,
        deferred_account,
        revenue_account,
        amount: input.amount,
        months: input.months,
        start,
        note,
    })
}

async fn is_child_of(c: &mut SqliteConnection, new: &str, old: &str) -> Result<bool, AppError> {
    let n: i64 = sqlx::query_scalar(
        "WITH RECURSIVE up(id, parent_id) AS (SELECT id, parent_id FROM account WHERE code = ?1 \
         UNION ALL SELECT a.id, a.parent_id FROM account a JOIN up ON a.id = up.parent_id) \
         SELECT COUNT(*) FROM up JOIN account p ON p.id = up.parent_id WHERE p.code = ?2",
    )
    .bind(new)
    .bind(old)
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    Ok(n > 0)
}

async fn runs_of(c: &mut SqliteConnection, id: i64) -> Result<(i64, Option<String>), AppError> {
    sqlx::query_as("SELECT COUNT(*), MAX(month) FROM deferred_revenue_run WHERE item_id = ?1")
        .bind(id)
        .fetch_one(&mut *c)
        .await
        .map_err(db)
}

fn has_runs() -> AppError {
    AppError::conflict(
        "deferred_has_runs",
        "Khoản đã ghi sổ phân bổ: chỉ sửa được tên, khách hàng, ghi chú và đổi tài khoản sang tài khoản con của tài khoản đang dùng. Hủy các tháng đã ghi sổ trước khi sửa số tiền, số tháng hoặc đổi sang tài khoản khác.",
    )
}

async fn plan_run(
    c: &mut SqliteConnection,
    month: Month,
) -> Result<Vec<(i64, DeferredRunLine)>, AppError> {
    let start = books_start(c).await?;
    if month < start {
        return Err(bad("Tháng phân bổ phải từ tháng bắt đầu sổ trở đi."));
    }
    let latest: Option<String> =
        sqlx::query_scalar("SELECT MAX(run_month) FROM deferred_revenue_run")
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
    if let Some(l) = latest
        && month_arg(&l)? > month
    {
        return Err(AppError::conflict(
            "deferred_month_order",
            format!(
                "Đã ghi sổ phân bổ tháng {l}: hủy các tháng sau trước khi ghi sổ tháng {month}."
            ),
        ));
    }
    let done = posted(c).await?;
    let mut out = Vec::new();
    for it in load(c, None).await? {
        let (rows, _, _) = schedule(&it, start, &done);
        for r in rows {
            if r.state == "due" && month_arg(&r.month)? <= month {
                out.push((
                    it.id,
                    DeferredRunLine {
                        code: it.code.clone(),
                        name: it.name.clone(),
                        month: r.month,
                        deferred_account: it.deferred_account.clone(),
                        revenue_account: it.revenue_account.clone(),
                        amount: r.amount,
                    },
                ));
            }
        }
    }
    Ok(out)
}

fn run_view(month: Month, lines: Vec<DeferredRunLine>, vouchers: Vec<String>) -> DeferredRunView {
    DeferredRunView {
        month: month.to_string(),
        total: lines.iter().map(|l| l.amount).sum(),
        lines,
        vouchers,
    }
}

impl Db {
    pub(crate) async fn list_deferred_revenues(
        &self,
        _actor: &Actor,
    ) -> Result<Vec<DeferredRevenue>, AppError> {
        let mut r = self.read().await?;
        let start = books_start(&mut r).await?;
        let done = posted(&mut r).await?;
        Ok(load(&mut r, None)
            .await?
            .into_iter()
            .map(|it| view(it, start, &done))
            .collect())
    }

    pub(crate) async fn deferred_revenue(
        &self,
        _actor: &Actor,
        id: i64,
    ) -> Result<DeferredRevenue, AppError> {
        let mut r = self.read().await?;
        read_one(&mut r, id).await
    }

    pub(crate) async fn create_deferred_revenue(
        &self,
        actor: &Actor,
        input: &DeferredRevenueInput,
    ) -> Result<DeferredRevenue, AppError> {
        let code = clean_code(&input.code, "khoản doanh thu")?;
        in_tx!(self, |tx| {
            let c = tx.c();
            let k = checked(c, input).await?;
            let dup: i64 =
                sqlx::query_scalar("SELECT COUNT(*) FROM deferred_revenue WHERE code = ?1")
                    .bind(&code)
                    .fetch_one(&mut *c)
                    .await
                    .map_err(db)?;
            if dup > 0 {
                return Err(AppError::conflict(
                    "deferred_exists",
                    format!("Đã có khoản {code}."),
                ));
            }
            let id: i64 = sqlx::query_scalar(
                "INSERT INTO deferred_revenue (code, name, object_code, deferred_account, revenue_account, amount, months, \
                 start_month, note, created_by, created_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11) RETURNING id",
            )
            .bind(&code)
            .bind(&k.name)
            .bind(&k.object_code)
            .bind(&k.deferred_account)
            .bind(&k.revenue_account)
            .bind(k.amount)
            .bind(i64::from(k.months))
            .bind(k.start.to_string())
            .bind(&k.note)
            .bind(&actor.username)
            .bind(t2s(now()))
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "deferred_revenue_created",
                &code,
                &k.amount.to_string(),
            )
            .await?;
            read_one(c, id).await
        })
    }

    pub(crate) async fn update_deferred_revenue(
        &self,
        actor: &Actor,
        id: i64,
        input: &DeferredRevenueInput,
    ) -> Result<DeferredRevenue, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let old = read_one(c, id).await?;
            check_version(
                c,
                "deferred_revenue%",
                &old.code,
                "Khoản",
                old.version,
                input.expected_version,
            )
            .await?;
            let k = checked(c, input).await?;
            let (n, _) = runs_of(c, id).await?;
            let money_changed = k.amount != old.amount
                || k.months != old.months
                || k.start.to_string() != old.start_month;
            if n > 0 {
                if money_changed {
                    return Err(has_runs());
                }
                for (new, was) in [
                    (&k.deferred_account, &old.deferred_account),
                    (&k.revenue_account, &old.revenue_account),
                ] {
                    if new != was && !is_child_of(c, new, was).await? {
                        return Err(has_runs());
                    }
                }
            }
            sqlx::query(
                "UPDATE deferred_revenue SET name = ?2, object_code = ?3, deferred_account = ?4, revenue_account = ?5, \
                 amount = ?6, months = ?7, start_month = ?8, note = ?9, version = version + 1 WHERE id = ?1",
            )
            .bind(id)
            .bind(&k.name)
            .bind(&k.object_code)
            .bind(&k.deferred_account)
            .bind(&k.revenue_account)
            .bind(k.amount)
            .bind(i64::from(k.months))
            .bind(k.start.to_string())
            .bind(&k.note)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "deferred_revenue_updated",
                &old.code,
                &k.amount.to_string(),
            )
            .await?;
            read_one(c, id).await
        })
    }

    pub(crate) async fn set_deferred_status(
        &self,
        actor: &Actor,
        id: i64,
        input: &DeferredStatusInput,
    ) -> Result<DeferredRevenue, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let old = read_one(c, id).await?;
            let stopped = match input.status.trim() {
                "active" => String::new(),
                "stopped" => {
                    let (_, last) = runs_of(c, id).await?;
                    let first = month_arg(&old.start_month)?;
                    let m = match input.month.trim() {
                        "" => last
                            .as_deref()
                            .map(month_arg)
                            .transpose()?
                            .map_or(first, |l| l.plus(1)),
                        s => month_arg(s)?,
                    };
                    if last
                        .as_deref()
                        .map(month_arg)
                        .transpose()?
                        .is_some_and(|l| m <= l)
                    {
                        return Err(bad(
                            "Tháng ngừng phải sau tháng đã ghi sổ phân bổ cuối cùng của khoản.",
                        ));
                    }
                    m.to_string()
                }
                _ => return Err(bad("Trạng thái phải là active hoặc stopped.")),
            };
            let status = if stopped.is_empty() {
                "active"
            } else {
                "stopped"
            };
            sqlx::query(
                "UPDATE deferred_revenue SET status = ?2, stopped_month = ?3, version = version + 1 WHERE id = ?1",
            )
            .bind(id)
            .bind(status)
            .bind(&stopped)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "deferred_revenue_status",
                &old.code,
                &format!("{status} {stopped}"),
            )
            .await?;
            read_one(c, id).await
        })
    }

    pub(crate) async fn delete_deferred_revenue(
        &self,
        actor: &Actor,
        id: i64,
    ) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let old = read_one(c, id).await?;
            if runs_of(c, id).await?.0 > 0 {
                return Err(AppError::conflict(
                    "deferred_has_runs",
                    "Khoản đã ghi sổ phân bổ: hủy các tháng đã ghi sổ hoặc ngừng phân bổ thay vì xóa.",
                ));
            }
            sqlx::query("DELETE FROM deferred_revenue WHERE id = ?1")
                .bind(id)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "deferred_revenue_deleted",
                &old.code,
                "",
            )
            .await?;
            Ok::<(), AppError>(())
        })
    }

    pub(crate) async fn deferred_run_preview(
        &self,
        _actor: &Actor,
        month: &str,
    ) -> Result<DeferredRunView, AppError> {
        let month = month_arg(month)?;
        let mut r = self.read().await?;
        let lines = plan_run(&mut r, month).await?;
        Ok(run_view(
            month,
            lines.into_iter().map(|(_, l)| l).collect(),
            vec![],
        ))
    }

    pub(crate) async fn deferred_run_post(
        &self,
        actor: &Actor,
        month: &str,
    ) -> Result<DeferredRunView, AppError> {
        let month = month_arg(month)?;
        in_tx!(self, |tx| {
            let c = tx.c();
            let plan = plan_run(c, month).await?;
            if plan.is_empty() {
                return Ok(run_view(month, vec![], vec![]));
            }
            let lines: Vec<VoucherLineInput> = plan
                .iter()
                .map(|(_, l)| VoucherLineInput {
                    debit_code: Some(l.deferred_account.clone()),
                    credit_code: Some(l.revenue_account.clone()),
                    amount: Some(l.amount),
                    memo: format!(
                        "Phân bổ doanh thu chưa thực hiện {} tháng {}",
                        l.code,
                        Month::parse(&l.month).map_or_else(|| l.month.clone(), vn_month)
                    ),
                    ..Default::default()
                })
                .collect();
            let memo = format!("Phân bổ doanh thu chưa thực hiện tháng {}", vn_month(month));
            let saved =
                save_in_tx(c, actor, None, &pks(month.last_day(), memo, lines), None).await?;
            if saved.voucher.status != VoucherStatus::Posted {
                act_in_tx(
                    c,
                    actor,
                    saved.voucher.id,
                    WorkflowAction::SelfPost,
                    "",
                    None,
                )
                .await?;
            }
            for (id, l) in &plan {
                sqlx::query(
                    "INSERT INTO deferred_revenue_run (item_id, month, run_month, amount, voucher_id) VALUES (?1,?2,?3,?4,?5)",
                )
                .bind(id)
                .bind(&l.month)
                .bind(month.to_string())
                .bind(l.amount)
                .bind(id_bytes(saved.voucher.id))
                .execute(&mut *c)
                .await
                .map_err(db)?;
            }
            audit::append(
                c,
                &actor.username,
                "deferred_run",
                &month.to_string(),
                &plan.len().to_string(),
            )
            .await?;
            let no = saved.voucher.voucher_no.as_str().to_owned();
            Ok::<DeferredRunView, AppError>(run_view(
                month,
                plan.into_iter().map(|(_, l)| l).collect(),
                vec![no],
            ))
        })
    }

    pub(crate) async fn deferred_runs(
        &self,
        _actor: &Actor,
    ) -> Result<Vec<DeferredRunRecord>, AppError> {
        let mut r = self.read().await?;
        let rows: Vec<(String, i64, i64, String)> = sqlx::query_as(
            "SELECT r.run_month, COUNT(*), SUM(r.amount), GROUP_CONCAT(DISTINCT v.voucher_no) \
             FROM deferred_revenue_run r JOIN voucher v ON v.id = r.voucher_id GROUP BY r.run_month ORDER BY r.run_month DESC",
        )
        .fetch_all(&mut *r)
        .await
        .map_err(db)?;
        Ok(rows
            .into_iter()
            .map(|(month, n, total, v)| DeferredRunRecord {
                month,
                items: u32::try_from(n).unwrap_or(0),
                total,
                vouchers: v.split(',').map(str::to_owned).collect(),
            })
            .collect())
    }

    pub(crate) async fn deferred_run_cancel(
        &self,
        actor: &Actor,
        month: &str,
        input: &StockCancelInput,
    ) -> Result<(), AppError> {
        let month = month_arg(month)?;
        if input.reason.trim().is_empty() {
            return Err(AppError::bad_request(
                "reason_required",
                "Phải nhập lý do hủy.",
            ));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let latest: Option<String> =
                sqlx::query_scalar("SELECT MAX(run_month) FROM deferred_revenue_run")
                    .fetch_one(&mut *c)
                    .await
                    .map_err(db)?;
            if latest.as_deref() != Some(month.to_string().as_str()) {
                return Err(AppError::conflict(
                    "not_latest_run",
                    "Chỉ hủy được tháng phân bổ doanh thu gần nhất đã ghi sổ.",
                ));
            }
            let vouchers: Vec<Vec<u8>> = sqlx::query_scalar(
                "SELECT DISTINCT voucher_id FROM deferred_revenue_run WHERE run_month = ?1",
            )
            .bind(month.to_string())
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
            for v in vouchers {
                let vid = VoucherId::from_uuid(uuid_of(&v)?);
                act_in_tx(
                    c,
                    actor,
                    vid,
                    WorkflowAction::Cancel,
                    &input.reason,
                    input.date,
                )
                .await?;
            }
            sqlx::query("DELETE FROM deferred_revenue_run WHERE run_month = ?1")
                .bind(month.to_string())
                .execute(&mut *c)
                .await
                .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "deferred_run_cancelled",
                &month.to_string(),
                &input.reason,
            )
            .await?;
            Ok::<(), AppError>(())
        })
    }

    pub(crate) async fn deferred_check(
        &self,
        _actor: &Actor,
        as_of: Date,
    ) -> Result<Vec<DeferredCheck>, AppError> {
        let mut r = self.read().await?;
        let start = books_start(&mut r).await?;
        let done = posted(&mut r).await?;
        let cut = Month::of(as_of);
        let mut per: BTreeMap<String, i64> = BTreeMap::new();
        for it in load(&mut r, None).await? {
            let acc = code_at(&mut r, &it.deferred_account, None, as_of).await?;
            per.entry(acc.clone()).or_default();
            if it.start > cut || it.stopped.is_some_and(|s| s <= cut) {
                continue;
            }
            let (_, before, _) = schedule(&it, start, &done);
            let booked: i64 = done
                .iter()
                .filter(|((id, _), (_, _, rm))| *id == it.id && rm.last_day() <= as_of)
                .map(|(_, (a, _, _))| *a)
                .sum();
            *per.entry(acc).or_default() += it.amount - before - booked;
        }
        let mut out = Vec::new();
        for (account, schedule) in per {
            let signed: i64 = sqlx::query_scalar(
                "SELECT COALESCE(SUM(CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END), 0) \
                 FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
                 WHERE e.voided = 0 AND e.posting_date <= ?2 AND a.code = ?1",
            )
            .bind(&account)
            .bind(d2s(as_of))
            .fetch_one(&mut *r)
            .await
            .map_err(db)?;
            out.push(DeferredCheck {
                account,
                schedule,
                ledger: -signed,
                difference: -signed - schedule,
            });
        }
        Ok(out)
    }
}
