use crate::codec::*;
use crate::{Db, audit, db, in_tx, options};
use sqlx::sqlite::SqlitePoolOptions;
use sqlx::{SqliteConnection, SqlitePool};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use vab_app::branch::{UserBranchesInput, UserBranchesView};
use vab_app::{AppError, ErrorKind};
use vab_domain::UserId;
use vab_domain::permission::Actor;

#[macro_use]
mod rules;
pub(crate) use rules::RULES;

#[cfg(test)]
const SHARED: &[(&str, &str)] = &[
    (
        "voucher_type_numbering",
        "khai báo loại chứng từ, không có chứng từ nào",
    ),
    (
        "recurring_voucher",
        "mẫu chứng từ định kỳ; `voucher_type` là loại",
    ),
    (
        "catalog_merge",
        "nhật ký gộp danh mục; đường xem là việc toàn công ty",
    ),
    ("cit_loss", "lỗ của năm; đường xem là việc toàn công ty"),
    ("stock_issue_lot", "lô đã xuất: tồn kho dùng chung"),
    ("stocktake", "kiểm kê kho: tồn kho dùng chung"),
    ("stock_count_line", "kiểm kê kho: tồn kho dùng chung"),
    (
        "asset_count_line",
        "kiểm kê tài sản: thẻ tài sản dùng chung",
    ),
    (
        "asset_count_extra",
        "kiểm kê tài sản: thẻ tài sản dùng chung",
    ),
    ("custody_line", "hàng giữ hộ: sổ ngoài, không sinh chứng từ"),
    ("fx_reval_doc", "đánh giá lại ngoại tệ: việc toàn công ty"),
    ("fx_reval_rate", "đánh giá lại ngoại tệ: việc toàn công ty"),
    ("fx_reval_skip", "đánh giá lại ngoại tệ: việc toàn công ty"),
    ("fx_reval_run", "đánh giá lại ngoại tệ: việc toàn công ty"),
    ("fx_reval_line", "đánh giá lại ngoại tệ: việc toàn công ty"),
];

const STOCK_FACTS: &str = concat!(
    "CREATE TEMP VIEW stock_move AS SELECT t.id, t.item_id, t.warehouse_id, t.move_date, t.kind, t.qty, t.amount, \
     CASE WHEN ",
    foreign!("t.voucher_id"),
    " THEN NULL ELSE t.voucher_id END AS voucher_id, \
     CASE WHEN ",
    foreign!("t.costed_voucher_id"),
    " THEN NULL ELSE t.costed_voucher_id END AS costed_voucher_id, \
     t.pair_move_id, CASE WHEN ",
    foreign!("t.voucher_id"),
    " THEN 'Chứng từ của chi nhánh khác' ELSE t.memo END AS memo, \
     t.created_by, t.created_at, t.debit_account, t.inventory_account, t.dims, t.adjust_of, t.transit_of, t.doc_id, t.ord, \
     t.lot_no, t.expiry, t.inventory_account_was FROM main.stock_move t"
);

const STOCK_PATHS: &[&str] = &[
    "/api/v1/stock/card",
    "/api/v1/stock/summary",
    "/api/v1/stock/on-hand",
    "/api/v1/stock/lots",
    "/api/v1/stock/lot-balance",
    "/api/v1/stock/aging",
    "/api/v1/stock/stocktakes",
    "/api/v1/stock/counts",
    "/api/v1/stock/counts/sheet",
    "/api/v1/stock/counts/{id}",
    "/api/v1/stock/provisions/sheet",
];

const COMPANY_EXPORTS: &[&str] = &["gtgt01", "tndn03", "kk05", "qtt05", "b09", "b09a"];

const NUMBERED: &[(&str, &str, &str)] = &[
    ("/api/v1/stock/docs/", "d", "stock_doc"),
    ("/api/v1/stock/docs/", "m", "stock_move"),
    ("/api/v1/stock/transits/", "", "stock_doc"),
    ("/api/v1/stock/receipts/", "", "stock_move"),
    ("/api/v1/stock/issues/", "", "stock_move"),
    ("/api/v1/stock/transfers/", "", "stock_move"),
    ("/api/v1/stock/provisions/", "", "stock_provision"),
    ("/api/v1/cash-counts/", "", "cash_count"),
    ("/api/v1/assemblies/", "", "assembly"),
    ("/api/v1/advances/settlements/", "", "advance_settlement"),
    ("/api/v1/payroll/runs/", "", "payroll_run"),
    ("/api/v1/payroll/payments/", "", "payroll_payment"),
    ("/api/v1/loan-interest/", "", "loan_interest"),
    ("/api/v1/loan-vouchers/", "", "loan_voucher"),
    ("/api/v1/partners/offsets/", "", "debt_offset"),
];

#[derive(Debug)]
pub(crate) struct Guard {
    ids: Vec<Vec<u8>>,
    codes: Vec<String>,
    facts: bool,
}

type Sets = HashMap<(Vec<Vec<u8>>, bool), (Arc<Guard>, SqlitePool, SqlitePool)>;

#[derive(Clone, Default)]
pub(crate) struct Guards(Arc<Mutex<Sets>>);

const MAX_SETS: usize = 32;

impl Guards {
    pub(crate) async fn close(&self) {
        let all: Vec<_> = {
            let mut m = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            m.drain().collect()
        };
        for (_, (_, readers, writer)) in all {
            readers.close().await;
            writer.close().await;
        }
    }
}

fn refuse(msg: impl Into<String>) -> AppError {
    AppError::new(ErrorKind::Forbidden, "branch_forbidden", msg)
}

pub(crate) fn not_in(code: &str) -> AppError {
    refuse(format!(
        "Bạn không thuộc chi nhánh {code}. Nhờ quản trị gán chi nhánh này cho bạn nếu cần."
    ))
}

fn other_branch() -> AppError {
    refuse(
        "Việc này động tới chứng từ của chi nhánh bạn không thuộc. Nhờ người thuộc mọi chi nhánh làm, hoặc nhờ quản trị gán chi nhánh đó cho bạn.",
    )
}

fn whole_company_only() -> AppError {
    refuse(
        "Việc này làm trên số của toàn công ty, chỉ người thuộc mọi chi nhánh làm được. Nhờ quản trị gán mọi chi nhánh cho bạn nếu cần.",
    )
}

pub(crate) fn refused(e: &sqlx::Error) -> Option<AppError> {
    match e {
        sqlx::Error::Database(d) if d.message().contains("branch_forbidden") => {
            Some(other_branch())
        }
        _ => None,
    }
}

async fn run(c: &mut SqliteConnection, sql: crate::sqlsafe::Sql) -> Result<(), sqlx::Error> {
    sqlx::raw_sql(sql).execute(&mut *c).await.map(|_| ())
}

async fn set_mine(c: &mut SqliteConnection, ids: &[Vec<u8>]) -> Result<(), sqlx::Error> {
    sqlx::raw_sql("CREATE TEMP TABLE vab_mine (id BLOB)")
        .execute(&mut *c)
        .await?;
    for id in ids {
        sqlx::query("INSERT INTO temp.vab_mine (id) VALUES (?1)")
            .bind(id)
            .execute(&mut *c)
            .await?;
    }
    sqlx::raw_sql(
        "INSERT INTO temp.vab_mine (id) SELECT NULL FROM main.branch b JOIN temp.vab_mine m ON m.id = b.id WHERE b.is_head = 1",
    )
    .execute(&mut *c)
    .await?;
    Ok(())
}

async fn cover(c: &mut SqliteConnection, g: &Guard) -> Result<(), sqlx::Error> {
    set_mine(c, &g.ids).await?;
    for r in RULES {
        let Some(see) = r.see else { continue };
        if g.facts && r.table == "stock_move" {
            run(c, crate::sqlsafe::sql(&[STOCK_FACTS])).await?;
            continue;
        }
        let parts = [
            "CREATE TEMP VIEW ",
            r.table,
            " AS SELECT t.* FROM main.",
            r.table,
            " t WHERE ",
            see,
        ];
        run(c, crate::sqlsafe::sql(&parts)).await?;
    }
    Ok(())
}

async fn lock_down(c: &mut SqliteConnection, g: &Guard) -> Result<(), sqlx::Error> {
    set_mine(c, &g.ids).await?;
    const NO: &str = " BEGIN SELECT RAISE(ABORT, 'branch_forbidden'); END";
    for r in RULES {
        let (Some(old), Some(new)) = (r.old, r.new) else {
            continue;
        };
        let t = r.table;
        let fresh = if t == "voucher" {
            "NEW.branch_id IS NOT NULL AND "
        } else {
            ""
        };
        run(
            c,
            crate::sqlsafe::sql(&[
                "CREATE TEMP TRIGGER vab_i_",
                t,
                " BEFORE INSERT ON main.",
                t,
                " WHEN ",
                fresh,
                new,
                NO,
            ]),
        )
        .await?;
        run(
            c,
            crate::sqlsafe::sql(&[
                "CREATE TEMP TRIGGER vab_u_",
                t,
                " BEFORE UPDATE ON main.",
                t,
                " WHEN (",
                old,
                ") OR (",
                new,
                ")",
                NO,
            ]),
        )
        .await?;
        let gone = if t == "voucher" {
            concat!("NOT ", mine!("OLD.branch_id"))
        } else {
            old
        };
        run(
            c,
            crate::sqlsafe::sql(&[
                "CREATE TEMP TRIGGER vab_d_",
                t,
                " BEFORE DELETE ON main.",
                t,
                " WHEN ",
                gone,
                NO,
            ]),
        )
        .await?;
    }
    Ok(())
}

fn ids_in(text: &str, out: &mut Vec<String>) {
    let mut run = String::new();
    for ch in text.chars().chain(std::iter::once(' ')) {
        if ch.is_ascii_hexdigit() {
            run.push(ch.to_ascii_uppercase());
        } else if ch != '-' {
            if (32..=128).contains(&run.len()) {
                out.extend((0..=run.len() - 32).map(|i| run[i..i + 32].to_owned()));
            }
            run.clear();
        }
    }
}

fn strings_of(v: &serde_json::Value, out: &mut Vec<String>) {
    match v {
        serde_json::Value::String(s) => ids_in(s, out),
        serde_json::Value::Array(a) => a.iter().for_each(|x| strings_of(x, out)),
        serde_json::Value::Object(o) => o.iter().for_each(|(k, x)| {
            ids_in(k, out);
            strings_of(x, out);
        }),
        _ => {}
    }
}

fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        let hex = (b[i] == b'%')
            .then(|| s.get(i + 1..i + 3))
            .flatten()
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(hex.unwrap_or(b[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

impl Db {
    pub async fn for_user(&self, user: UserId) -> Result<Db, AppError> {
        self.for_request(user, "GET", "").await
    }

    pub async fn for_request(
        &self,
        user: UserId,
        method: &str,
        pattern: &str,
    ) -> Result<Db, AppError> {
        if self.guard.is_some() {
            return Ok(self.clone());
        }
        let mut r = self.read().await?;
        let all: Option<i64> = sqlx::query_scalar(
            "SELECT is_admin = 1 OR all_branches = 1 FROM app_user WHERE id = ?1",
        )
        .bind(user.blob())
        .fetch_optional(&mut *r)
        .await
        .map_err(db)?;
        if all == Some(1) {
            return Ok(self.clone());
        }
        let rows: Vec<(Vec<u8>, String, i64, i64)> = sqlx::query_as(
            "SELECT b.id, b.code, b.is_head, b.active FROM user_branch_access a JOIN branch b ON b.id = a.branch_id \
             WHERE a.user_id = ?1 ORDER BY b.code",
        )
        .bind(user.blob())
        .fetch_all(&mut *r)
        .await
        .map_err(db)?;
        let work: Option<(Vec<u8>,)> = sqlx::query_as(
            "SELECT COALESCE((SELECT branch_id FROM user_branch WHERE user_id = ?1), (SELECT id FROM branch WHERE is_head = 1))",
        )
        .bind(user.blob())
        .fetch_optional(&mut *r)
        .await
        .map_err(db)?;
        drop(r);
        let work = work.map(|w| w.0);
        if !rows.iter().any(|b| Some(&b.0) == work.as_ref())
            && let Some(b) = rows
                .iter()
                .find(|b| b.2 != 0)
                .or_else(|| rows.iter().find(|b| b.3 != 0))
        {
            let _ = self.move_to_branch(user, &b.0, b.2 != 0).await;
        }
        let facts = method != "GET" || STOCK_PATHS.contains(&pattern);
        let mut ids: Vec<Vec<u8>> = rows.iter().map(|b| b.0.clone()).collect();
        ids.sort();
        self.guarded(Guard {
            ids,
            codes: rows.into_iter().map(|b| b.1).collect(),
            facts,
        })
    }

    async fn move_to_branch(&self, user: UserId, id: &[u8], head: bool) -> Result<(), AppError> {
        in_tx!(self, |tx| put_to_work(tx.c(), user, id, head).await)
    }

    fn guarded(&self, g: Guard) -> Result<Db, AppError> {
        let key = (g.ids.clone(), g.facts);
        let mut all = self.guards.0.lock().unwrap_or_else(PoisonError::into_inner);
        if all.len() >= MAX_SETS && !all.contains_key(&key) {
            all.clear();
        }
        let (guard, readers, writer) = all
            .entry(key)
            .or_insert_with(|| {
                let g = Arc::new(g);
                let (r, w) = (g.clone(), g.clone());
                let idle = Duration::from_secs(120);
                let readers = SqlitePoolOptions::new()
                    .max_connections(4)
                    .idle_timeout(idle)
                    .after_connect(move |c, _| {
                        let g = r.clone();
                        Box::pin(async move { cover(c, &g).await })
                    })
                    .connect_lazy_with(options(&self.path, false, true));
                let writer = SqlitePoolOptions::new()
                    .max_connections(1)
                    .idle_timeout(idle)
                    .after_connect(move |c, _| {
                        let g = w.clone();
                        Box::pin(async move { lock_down(c, &g).await })
                    })
                    .connect_lazy_with(options(&self.path, false, false));
                (g, readers, writer)
            })
            .clone();
        drop(all);
        let mut d = self.clone();
        d.whole = Some((self.readers.clone(), self.writer.clone()));
        d.readers = readers;
        d.writer = writer;
        d.guard = Some(guard);
        Ok(d)
    }

    pub fn limited_to(&self) -> Option<&[String]> {
        self.guard.as_ref().map(|g| g.codes.as_slice())
    }

    pub async fn branches_shown(&self) -> Result<Vec<String>, AppError> {
        let list = self.list_branches().await?;
        let scope = self.branch_scope();
        Ok(list
            .into_iter()
            .filter(|b| b.member && scope.is_none_or(|s| s.holds(&b.id)))
            .map(|b| b.code)
            .collect())
    }

    pub(crate) fn may_see(&self, id: &[u8]) -> bool {
        self.guard
            .as_ref()
            .is_none_or(|g| g.ids.iter().any(|x| x == id))
    }

    pub(crate) async fn read_whole(
        &self,
    ) -> Result<sqlx::pool::PoolConnection<sqlx::Sqlite>, AppError> {
        match &self.whole {
            Some((readers, _)) => readers.acquire().await.map_err(db),
            None => self.read().await,
        }
    }

    pub async fn check_refs(
        &self,
        pattern: &str,
        path: &str,
        company_only: bool,
    ) -> Result<(), AppError> {
        if self.guard.is_none() {
            return Ok(());
        }
        let path = unescape(path);
        let export = pattern == "/api/v1/reports/export/{kind}"
            && COMPANY_EXPORTS.contains(&path.rsplit('/').next().unwrap_or_default());
        if company_only || export {
            return Err(whole_company_only());
        }
        self.check_text(&path).await?;
        let mut r = self.read().await?;
        for (prefix, letter, table) in NUMBERED {
            let id = path
                .strip_prefix(prefix)
                .and_then(|p| p.split('/').next())
                .and_then(|p| p.strip_prefix(letter))
                .and_then(|p| p.parse::<i64>().ok());
            let (Some(id), Some(rule)) = (id, RULES.iter().find(|r| r.table == *table)) else {
                continue;
            };
            let see = rule.see.unwrap_or("1");
            let sql = crate::sqlsafe::sql(&[
                "SELECT EXISTS (SELECT 1 FROM main.",
                rule.table,
                " t WHERE t.id = ?1 AND NOT (",
                see,
                "))",
            ]);
            let hidden: i64 = sqlx::query_scalar(sql)
                .bind(id)
                .fetch_one(&mut *r)
                .await
                .map_err(db)?;
            if hidden != 0 {
                return Err(other_branch());
            }
        }
        Ok(())
    }

    pub async fn check_text(&self, text: &str) -> Result<(), AppError> {
        if self.guard.is_none() {
            return Ok(());
        }
        let mut ids = Vec::new();
        ids_in(&unescape(text), &mut ids);
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(text) {
            strings_of(&v, &mut ids);
        }
        ids.sort_unstable();
        ids.dedup();
        if ids.is_empty() {
            return Ok(());
        }
        let list = serde_json::to_string(&ids).map_err(AppError::internal)?;
        let mut r = self.read().await?;
        let code: Option<String> = sqlx::query_scalar(concat!(
            "WITH ask(id) AS (SELECT unhex(value) FROM json_each(?1)), \
             hit(branch_id) AS (\
               SELECT v.branch_id FROM ask JOIN main.voucher v ON v.id = ask.id \
               UNION ALL SELECT v.branch_id FROM ask JOIN main.ledger_entry e ON e.id = ask.id LEFT JOIN main.voucher v ON v.id = e.voucher_id) \
             SELECT b.code FROM hit h JOIN main.branch b ON b.id = h.branch_id OR (h.branch_id IS NULL AND b.is_head = 1) \
             WHERE NOT ",
            mine!("h.branch_id"),
            " LIMIT 1"
        ))
        .bind(list)
        .fetch_optional(&mut *r)
        .await
        .map_err(db)?;
        code.map_or(Ok(()), |c| Err(not_in(&c)))
    }

    pub async fn check_request(&self, user: UserId, key: &str) -> Result<(), AppError> {
        if self.guard.is_none() {
            return Ok(());
        }
        let mut r = self.read().await?;
        let code: Option<String> = sqlx::query_scalar(concat!(
            "SELECT b.code FROM main.voucher v JOIN main.branch b ON b.id = v.branch_id OR (v.branch_id IS NULL AND b.is_head = 1) \
             WHERE v.request_id IN (?1, ?2 || ':' || ?1) AND NOT ",
            mine!("v.branch_id"),
            " LIMIT 1"
        ))
        .bind(key)
        .bind(user.to_string())
        .fetch_optional(&mut *r)
        .await
        .map_err(db)?;
        code.map_or(Ok(()), |c| Err(not_in(&c)))
    }
}

async fn put_to_work(
    c: &mut SqliteConnection,
    user: UserId,
    branch: &[u8],
    head: bool,
) -> Result<(), AppError> {
    let sql = if head {
        "DELETE FROM user_branch WHERE user_id = ?1 AND ?2 IS NOT NULL"
    } else {
        "INSERT INTO user_branch (user_id, branch_id) VALUES (?1, ?2) \
         ON CONFLICT (user_id) DO UPDATE SET branch_id = excluded.branch_id"
    };
    sqlx::query(sql)
        .bind(user.blob())
        .bind(branch)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    Ok(())
}

type UserLine = (Vec<u8>, String, String, i64, i64, i64);

async fn view(c: &mut SqliteConnection, u: UserLine) -> Result<UserBranchesView, AppError> {
    let (id, username, display_name, is_admin, active, all) = u;
    let all_branches = is_admin != 0 || all != 0;
    let branches = if all_branches {
        Vec::new()
    } else {
        sqlx::query_scalar(
            "SELECT b.code FROM user_branch_access a JOIN branch b ON b.id = a.branch_id WHERE a.user_id = ?1 ORDER BY b.code",
        )
        .bind(&id)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?
    };
    Ok(UserBranchesView {
        user_id: UserId::from_uuid(uuid_of(&id)?).to_string(),
        username,
        display_name,
        is_admin: is_admin != 0,
        active: active != 0,
        all_branches,
        branches,
    })
}

const USER_LINE: &str =
    "SELECT id, username, display_name, is_admin, active, all_branches FROM app_user";

impl Db {
    pub async fn user_branches(&self) -> Result<Vec<UserBranchesView>, AppError> {
        let mut r = self.read().await?;
        let rows: Vec<UserLine> =
            sqlx::query_as(crate::sqlsafe::sql(&[USER_LINE, " ORDER BY username"]))
                .fetch_all(&mut *r)
                .await
                .map_err(db)?;
        let mut out = Vec::with_capacity(rows.len());
        for u in rows {
            out.push(view(&mut r, u).await?);
        }
        Ok(out)
    }

    pub async fn set_user_branches(
        &self,
        actor: &Actor,
        user: UserId,
        input: &UserBranchesInput,
    ) -> Result<UserBranchesView, AppError> {
        if !actor.is_data_admin {
            return Err(AppError::forbidden());
        }
        let bad = |m: String| AppError::bad_request("invalid_input", m);
        in_tx!(self, |tx| {
            let c = tx.c();
            let load = || crate::sqlsafe::sql(&[USER_LINE, " WHERE id = ?1"]);
            let row: UserLine = sqlx::query_as(load())
                .bind(user.blob())
                .fetch_optional(&mut *c)
                .await
                .map_err(db)?
                .ok_or_else(|| AppError::not_found("người dùng"))?;
            let before = view(c, row).await?;
            if before.is_admin {
                return Err(bad(format!(
                    "{} là quản trị dữ liệu, luôn thuộc mọi chi nhánh.",
                    before.username
                )));
            }
            let mut want: Vec<(Vec<u8>, String, i64)> = Vec::new();
            if !input.all_branches {
                for code in input.branches.iter().map(|b| b.trim()) {
                    let b: Option<(Vec<u8>, String, i64)> = sqlx::query_as(
                        "SELECT id, code, is_head FROM branch WHERE code = ?1 COLLATE NOCASE AND active = 1",
                    )
                    .bind(code)
                    .fetch_optional(&mut *c)
                    .await
                    .map_err(db)?;
                    let b =
                        b.ok_or_else(|| bad(format!("Không có chi nhánh mã {code} đang dùng.")))?;
                    if !want.contains(&b) {
                        want.push(b);
                    }
                }
                if want.is_empty() {
                    return Err(bad(
                        "Chọn ít nhất một chi nhánh, hoặc chọn Mọi chi nhánh. Muốn người này không vào được nữa thì ngừng tài khoản ở màn Người dùng."
                            .into(),
                    ));
                }
            }
            sqlx::query(
                "UPDATE app_user SET all_branches = ?2 WHERE id = ?1 AND all_branches <> ?2",
            )
            .bind(user.blob())
            .bind(i64::from(input.all_branches))
            .execute(&mut *c)
            .await
            .map_err(db)?;
            sqlx::query("DELETE FROM user_branch_access WHERE user_id = ?1")
                .bind(user.blob())
                .execute(&mut *c)
                .await
                .map_err(db)?;
            for (id, _, _) in &want {
                sqlx::query("INSERT INTO user_branch_access (user_id, branch_id) VALUES (?1, ?2)")
                    .bind(user.blob())
                    .bind(id)
                    .execute(&mut *c)
                    .await
                    .map_err(db)?;
            }
            let work: Vec<u8> = sqlx::query_scalar(
                "SELECT COALESCE((SELECT branch_id FROM user_branch WHERE user_id = ?1), (SELECT id FROM branch WHERE is_head = 1))",
            )
            .bind(user.blob())
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
            if !input.all_branches && !want.iter().any(|b| b.0 == work) {
                let to = want.iter().find(|b| b.2 != 0).unwrap_or(&want[0]);
                put_to_work(c, user, &to.0, to.2 != 0).await?;
            }
            let row: UserLine = sqlx::query_as(load())
                .bind(user.blob())
                .fetch_one(&mut *c)
                .await
                .map_err(db)?;
            let after = view(c, row).await?;
            let named = |v: &UserBranchesView| {
                if v.all_branches {
                    serde_json::json!({ "branches": "Mọi chi nhánh" })
                } else {
                    serde_json::json!({ "branches": v.branches })
                }
            };
            audit::append_change(
                c,
                &actor.username,
                "user_branches_changed",
                &after.username,
                &named(&before),
                &named(&after),
            )
            .await?;
            Ok::<_, AppError>(after)
        })
    }
}

#[cfg(test)]
mod tests;
