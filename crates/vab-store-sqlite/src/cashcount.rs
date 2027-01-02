use crate::codec::*;
use crate::vouchers::{act_in_tx, save_in_tx};
use crate::{Db, audit, db, in_tx};
use sqlx::SqliteConnection;
use sqlx::sqlite::SqliteRow;
use time::Date;
use vab_app::AppError;
use vab_app::cashcount::{
    CashBookBalance, CashCancelInput, CashCountInput, CashCountView, DENOMINATIONS, DenomLine,
};
use vab_app::input::VoucherLineInput;
use vab_domain::permission::{Action, Actor, Function};
use vab_domain::workflow::WorkflowAction;
use vab_domain::{VoucherId, VoucherStatus};

const MAX_AMOUNT: i64 = 1_000_000_000_000_000;

fn bad(msg: impl Into<String>) -> AppError {
    AppError::bad_request("invalid_input", msg)
}

fn clean_name(label: &str, s: &str) -> Result<String, AppError> {
    let t = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.chars().count() > 120 || t.chars().any(char::is_control) {
        return Err(bad(format!(
            "{label}: tối đa 120 ký tự trên một dòng, không có ký tự điều khiển."
        )));
    }
    Ok(t)
}

fn clean_long(label: &str, s: &str, max: usize) -> Result<String, AppError> {
    let t = s.trim();
    if t.chars().count() > max
        || t.chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\r'))
    {
        return Err(bad(format!(
            "{label}: tối đa {max} ký tự, không có ký tự điều khiển."
        )));
    }
    Ok(t.replace("\r\n", "\n"))
}

pub(crate) async fn leaf_account(
    c: &mut SqliteConnection,
    code: &str,
    what: &str,
) -> Result<(), AppError> {
    let r: Option<(i64, i64)> = sqlx::query_as(
        "SELECT a.active, (SELECT COUNT(*) FROM account ch WHERE ch.parent_id = a.id AND ch.active = 1) \
         FROM account a WHERE a.code = ?1",
    )
    .bind(code)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    match r {
        None => Err(bad(format!(
            "Tài khoản {what} {code} không có trong hệ thống tài khoản."
        ))),
        Some((0, _)) => Err(bad(format!("Tài khoản {what} {code} đã ngừng theo dõi."))),
        Some((_, n)) if n > 0 => Err(bad(format!(
            "Tài khoản {what} {code} có tài khoản chi tiết: hãy chọn tài khoản chi tiết (lá)."
        ))),
        Some(_) => Ok(()),
    }
}

async fn book_at(c: &mut SqliteConnection, gl: &str, date: Date) -> Result<i64, AppError> {
    sqlx::query_scalar(
        "SELECT COALESCE(SUM(CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END), 0) \
         FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
         WHERE e.voided = 0 AND a.code = ?1 AND e.posting_date <= ?2",
    )
    .bind(gl)
    .bind(d2s(date))
    .fetch_one(&mut *c)
    .await
    .map_err(db)
}

struct Clean {
    gl: String,
    denoms: Vec<DenomLine>,
    other: i64,
    counted: i64,
    surplus: String,
    shortage: String,
    counter: String,
    treasurer: String,
    accountant: String,
    explanation: String,
    resolution: String,
}

async fn clean(c: &mut SqliteConnection, input: &CashCountInput) -> Result<Clean, AppError> {
    let gl = input.gl_account.trim().to_owned();
    if !gl.starts_with("111") {
        return Err(bad(format!("Tài khoản quỹ {gl} phải là tiền mặt (111…).")));
    }
    leaf_account(c, &gl, "quỹ").await?;
    let surplus = input
        .surplus_account
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("3381")
        .to_owned();
    let shortage = input
        .shortage_account
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("1381")
        .to_owned();
    for (code, what) in [(&surplus, "ghi quỹ thừa"), (&shortage, "ghi quỹ thiếu")] {
        if code.starts_with("111") {
            return Err(bad(format!(
                "Tài khoản {what} không được là tài khoản tiền mặt ({code})."
            )));
        }
        leaf_account(c, code, what).await?;
    }
    if input.other_amount < 0 || input.other_amount > MAX_AMOUNT {
        return Err(bad(
            "Số tiền không kê theo mệnh giá phải từ 0 đến 10^15 đồng.",
        ));
    }
    let mut denoms: Vec<DenomLine> = Vec::new();
    for l in &input.denominations {
        if !DENOMINATIONS.contains(&l.denom) {
            return Err(bad(format!(
                "Mệnh giá {} không hợp lệ (các mệnh giá: 500.000, 200.000, 100.000, 50.000, 20.000, 10.000, 5.000, 2.000, 1.000, 500, 200, 100).",
                l.denom
            )));
        }
        if !(1..=1_000_000_000).contains(&l.qty) {
            return Err(bad(format!(
                "Số tờ của mệnh giá {} phải từ 1 đến 1.000.000.000 (bỏ dòng nếu không có).",
                l.denom
            )));
        }
        if denoms.iter().any(|d| d.denom == l.denom) {
            return Err(bad(format!("Mệnh giá {} xuất hiện hai lần.", l.denom)));
        }
        denoms.push(l.clone());
    }
    denoms.sort_by_key(|b| std::cmp::Reverse(b.denom));
    let mut counted = input.other_amount;
    for d in &denoms {
        counted = d
            .denom
            .checked_mul(d.qty)
            .and_then(|v| counted.checked_add(v))
            .filter(|v| *v <= MAX_AMOUNT)
            .ok_or_else(|| bad("Tổng số tiền đếm được vượt quá 10^15 đồng."))?;
    }
    Ok(Clean {
        gl,
        denoms,
        other: input.other_amount,
        counted,
        surplus,
        shortage,
        counter: clean_name("Người kiểm kê", &input.counter)?,
        treasurer: clean_name("Thủ quỹ", &input.treasurer)?,
        accountant: clean_name("Kế toán", &input.accountant)?,
        explanation: clean_long("Nguyên nhân chênh lệch", &input.explanation, 1000)?,
        resolution: clean_long("Hướng xử lý", &input.resolution, 1000)?,
    })
}

async fn next_seq(c: &mut SqliteConnection, year: i32) -> Result<i64, AppError> {
    sqlx::query_scalar("SELECT COALESCE(MAX(seq), 0) + 1 FROM cash_count WHERE year = ?1")
        .bind(i64::from(year))
        .fetch_one(&mut *c)
        .await
        .map_err(db)
}

const SELECT: &str = "SELECT id, year, seq, count_date, gl_account, status, other_amount, counted, book_balance, difference, \
     surplus_account, shortage_account, counter, treasurer, accountant, explanation, resolution, voucher_id, cancel_reason, \
     created_by, created_at, confirmed_by, confirmed_at, cancelled_by, cancelled_at FROM cash_count";

async fn view_of(c: &mut SqliteConnection, r: &SqliteRow) -> Result<CashCountView, AppError> {
    let id: i64 = col(r, "id")?;
    let date = s2d(&col::<String>(r, "count_date")?)?;
    let gl: String = col(r, "gl_account")?;
    let status: String = col(r, "status")?;
    let counted: i64 = col(r, "counted")?;
    let stored: Option<i64> = col(r, "book_balance")?;
    let book_now = book_at(c, &gl, date).await?;
    let book = stored.unwrap_or(book_now);
    let denominations: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT denom, qty FROM cash_count_denom WHERE count_id = ?1 ORDER BY denom DESC",
    )
    .bind(id)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let vblob: Option<Vec<u8>> = col(r, "voucher_id")?;
    let (voucher_id, voucher_no) = match vblob {
        Some(b) => {
            let vid = VoucherId::from_uuid(uuid_of(&b)?);
            let no: Option<String> =
                sqlx::query_scalar("SELECT voucher_no FROM voucher WHERE id = ?1")
                    .bind(&b)
                    .fetch_optional(&mut *c)
                    .await
                    .map_err(db)?;
            (Some(vid), no)
        }
        None => (None, None),
    };
    let year: i64 = col(r, "year")?;
    let seq: i64 = col(r, "seq")?;
    Ok(CashCountView {
        id,
        count_no: format!("KKQ{year}-{seq:04}"),
        date: d2s(date),
        gl_account: gl,
        stale: status == "confirmed" && book_now != counted,
        status,
        denominations: denominations
            .into_iter()
            .map(|(denom, qty)| DenomLine { denom, qty })
            .collect(),
        other_amount: col(r, "other_amount")?,
        counted,
        book_balance: book,
        difference: counted - book,
        book_now,
        surplus_account: col(r, "surplus_account")?,
        shortage_account: col(r, "shortage_account")?,
        counter: col(r, "counter")?,
        treasurer: col(r, "treasurer")?,
        accountant: col(r, "accountant")?,
        explanation: col(r, "explanation")?,
        resolution: col(r, "resolution")?,
        voucher_id,
        voucher_no,
        cancel_reason: col(r, "cancel_reason")?,
        created_by: col(r, "created_by")?,
        created_at: col(r, "created_at")?,
        confirmed_by: col(r, "confirmed_by")?,
        confirmed_at: col(r, "confirmed_at")?,
        cancelled_by: col(r, "cancelled_by")?,
        cancelled_at: col(r, "cancelled_at")?,
    })
}

async fn load(c: &mut SqliteConnection, id: i64) -> Result<CashCountView, AppError> {
    let r = sqlx::query(crate::sqlsafe::sql(&[SELECT, " WHERE id = ?1"]))
        .bind(id)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?
        .ok_or_else(|| AppError::not_found("biên bản kiểm kê quỹ"))?;
    view_of(c, &r).await
}

async fn save_denoms(c: &mut SqliteConnection, id: i64, d: &[DenomLine]) -> Result<(), AppError> {
    sqlx::query("DELETE FROM cash_count_denom WHERE count_id = ?1")
        .bind(id)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    for l in d {
        sqlx::query("INSERT INTO cash_count_denom (count_id, denom, qty) VALUES (?1, ?2, ?3)")
            .bind(id)
            .bind(l.denom)
            .bind(l.qty)
            .execute(&mut *c)
            .await
            .map_err(db)?;
    }
    Ok(())
}

fn pair(debit: &str, credit: &str, amount: i64, memo: &str) -> VoucherLineInput {
    VoucherLineInput {
        debit_code: Some(debit.to_owned()),
        credit_code: Some(credit.to_owned()),
        amount: Some(amount),
        memo: memo.to_owned(),
        ..Default::default()
    }
}

impl Db {
    pub(crate) async fn list_cash_counts(
        &self,
        _actor: &Actor,
        from: Option<Date>,
        to: Option<Date>,
    ) -> Result<Vec<CashCountView>, AppError> {
        let mut r = self.read().await?;
        let rows = sqlx::query(crate::sqlsafe::sql(&[
            SELECT,
            " WHERE (?1 IS NULL OR count_date >= ?1) AND (?2 IS NULL OR count_date <= ?2) ORDER BY count_date DESC, id DESC",
        ]))
        .bind(from.map(d2s))
        .bind(to.map(d2s))
        .fetch_all(&mut *r)
        .await
        .map_err(db)?;
        let mut out = Vec::with_capacity(rows.len());
        for row in &rows {
            out.push(view_of(&mut r, row).await?);
        }
        Ok(out)
    }

    pub(crate) async fn get_cash_count(
        &self,
        _actor: &Actor,
        id: i64,
    ) -> Result<CashCountView, AppError> {
        let mut r = self.read().await?;
        load(&mut r, id).await
    }

    pub(crate) async fn cash_book_balance(
        &self,
        _actor: &Actor,
        gl_account: &str,
        date: Date,
    ) -> Result<CashBookBalance, AppError> {
        let gl = gl_account.trim();
        let mut r = self.read().await?;
        if !gl.starts_with("111") {
            return Err(bad(format!("Tài khoản quỹ {gl} phải là tiền mặt (111…).")));
        }
        leaf_account(&mut r, gl, "quỹ").await?;
        Ok(CashBookBalance {
            gl_account: gl.to_owned(),
            date: d2s(date),
            balance: book_at(&mut r, gl, date).await?,
        })
    }

    pub(crate) async fn add_cash_count(
        &self,
        actor: &Actor,
        input: &CashCountInput,
    ) -> Result<CashCountView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let k = clean(c, input).await?;
            let year = input.date.year();
            let seq = next_seq(c, year).await?;
            let id: i64 = sqlx::query_scalar(
                "INSERT INTO cash_count (year, seq, count_date, gl_account, status, other_amount, counted, surplus_account, \
                 shortage_account, counter, treasurer, accountant, explanation, resolution, created_by, created_at) \
                 VALUES (?1,?2,?3,?4,'draft',?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15) RETURNING id",
            )
            .bind(i64::from(year))
            .bind(seq)
            .bind(d2s(input.date))
            .bind(&k.gl)
            .bind(k.other)
            .bind(k.counted)
            .bind(&k.surplus)
            .bind(&k.shortage)
            .bind(&k.counter)
            .bind(&k.treasurer)
            .bind(&k.accountant)
            .bind(&k.explanation)
            .bind(&k.resolution)
            .bind(&actor.username)
            .bind(t2s(now()))
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
            save_denoms(c, id, &k.denoms).await?;
            let v = load(c, id).await?;
            audit::append(
                c,
                &actor.username,
                "cash_count_added",
                &v.count_no,
                &format!("TK {} đếm {}", k.gl, k.counted),
            )
            .await?;
            Ok::<CashCountView, AppError>(v)
        })
    }

    pub(crate) async fn update_cash_count(
        &self,
        actor: &Actor,
        id: i64,
        input: &CashCountInput,
    ) -> Result<CashCountView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let before = load(c, id).await?;
            if before.status != "draft" {
                return Err(AppError::conflict(
                    "cash_count_not_draft",
                    format!(
                        "Biên bản {} đã {}: chỉ sửa được biên bản nháp.",
                        before.count_no,
                        if before.status == "confirmed" {
                            "chốt"
                        } else {
                            "hủy"
                        }
                    ),
                ));
            }
            let k = clean(c, input).await?;
            let old_year: i64 = sqlx::query_scalar("SELECT year FROM cash_count WHERE id = ?1")
                .bind(id)
                .fetch_one(&mut *c)
                .await
                .map_err(db)?;
            let year = i64::from(input.date.year());
            let seq: Option<i64> = if year == old_year {
                None
            } else {
                Some(next_seq(c, input.date.year()).await?)
            };
            sqlx::query(
                "UPDATE cash_count SET count_date = ?2, gl_account = ?3, other_amount = ?4, counted = ?5, \
                 surplus_account = ?6, shortage_account = ?7, counter = ?8, treasurer = ?9, accountant = ?10, \
                 explanation = ?11, resolution = ?12, year = ?13, seq = COALESCE(?14, seq) WHERE id = ?1",
            )
            .bind(id)
            .bind(d2s(input.date))
            .bind(&k.gl)
            .bind(k.other)
            .bind(k.counted)
            .bind(&k.surplus)
            .bind(&k.shortage)
            .bind(&k.counter)
            .bind(&k.treasurer)
            .bind(&k.accountant)
            .bind(&k.explanation)
            .bind(&k.resolution)
            .bind(year)
            .bind(seq)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            save_denoms(c, id, &k.denoms).await?;
            let v = load(c, id).await?;
            audit::append(
                c,
                &actor.username,
                "cash_count_updated",
                &v.count_no,
                &format!("TK {} đếm {}", k.gl, k.counted),
            )
            .await?;
            Ok::<CashCountView, AppError>(v)
        })
    }

    pub(crate) async fn confirm_cash_count_extra(
        &self,
        _actor: &Actor,
        id: i64,
    ) -> Result<Vec<(Function, Action)>, AppError> {
        let mut r = self.read().await?;
        let v = load(&mut r, id).await?;
        Ok(if v.status == "draft" && v.counted != v.book_now {
            vec![
                (Function::GeneralJournal, Action::CREATE),
                (Function::GeneralJournal, Action::POST),
            ]
        } else {
            Vec::new()
        })
    }

    pub(crate) async fn confirm_cash_count(
        &self,
        actor: &Actor,
        id: i64,
    ) -> Result<CashCountView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let v = load(c, id).await?;
            if v.status != "draft" {
                return Err(AppError::conflict(
                    "cash_count_not_draft",
                    format!("Biên bản {} không còn là bản nháp.", v.count_no),
                ));
            }
            let date = s2d(&v.date)?;
            leaf_account(c, &v.gl_account, "quỹ").await?;
            let book = book_at(c, &v.gl_account, date).await?;
            let diff = v.counted - book;
            let mut voucher: Option<Vec<u8>> = None;
            if diff != 0 {
                let (debit, credit, what, other) = if diff > 0 {
                    (
                        v.gl_account.as_str(),
                        v.surplus_account.as_str(),
                        "thừa",
                        &v.surplus_account,
                    )
                } else {
                    (
                        v.shortage_account.as_str(),
                        v.gl_account.as_str(),
                        "thiếu",
                        &v.shortage_account,
                    )
                };
                leaf_account(c, other, "xử lý chênh lệch quỹ").await?;
                let memo = format!(
                    "Kiểm kê quỹ {} ngày {}: quỹ {what} {}",
                    v.count_no,
                    d2s(date),
                    diff.abs()
                );
                let saved = save_in_tx(
                    c,
                    actor,
                    None,
                    &crate::stock::pks(
                        date,
                        memo.clone(),
                        vec![pair(debit, credit, diff.abs(), &memo)],
                    ),
                    None,
                )
                .await?;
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
                voucher = Some(saved.voucher.id.blob());
            }
            sqlx::query(
                "UPDATE cash_count SET status = 'confirmed', book_balance = ?2, difference = ?3, voucher_id = ?4, \
                 confirmed_by = ?5, confirmed_at = ?6 WHERE id = ?1",
            )
            .bind(id)
            .bind(book)
            .bind(diff)
            .bind(voucher)
            .bind(&actor.username)
            .bind(t2s(now()))
            .execute(&mut *c)
            .await
            .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "cash_count_confirmed",
                &v.count_no,
                &format!("sổ {book}, đếm {}, chênh lệch {diff}", v.counted),
            )
            .await?;
            load(c, id).await
        })
    }

    pub(crate) async fn cancel_cash_count_extra(
        &self,
        _actor: &Actor,
        id: i64,
        _input: &CashCancelInput,
    ) -> Result<Vec<(Function, Action)>, AppError> {
        let mut r = self.read().await?;
        let v = load(&mut r, id).await?;
        Ok(if v.voucher_id.is_some() {
            vec![(Function::CashPayment, Action::UNPOST)]
        } else {
            Vec::new()
        })
    }

    pub(crate) async fn cancel_cash_count(
        &self,
        actor: &Actor,
        id: i64,
        input: &CashCancelInput,
    ) -> Result<CashCountView, AppError> {
        let reason = input.reason.trim().to_owned();
        if reason.is_empty() {
            return Err(AppError::bad_request(
                "reason_required",
                "Phải nhập lý do hủy biên bản kiểm kê quỹ.",
            ));
        }
        if reason.chars().count() > 500 {
            return Err(bad("Lý do hủy tối đa 500 ký tự."));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let v = load(c, id).await?;
            if v.status == "cancelled" {
                return Err(AppError::conflict(
                    "cash_count_cancelled",
                    format!("Biên bản {} đã hủy.", v.count_no),
                ));
            }
            if let Some(vid) = v.voucher_id {
                act_in_tx(c, actor, vid, WorkflowAction::Cancel, &reason, input.date).await?;
            }
            sqlx::query(
                "UPDATE cash_count SET status = 'cancelled', cancel_reason = ?2, cancelled_by = ?3, cancelled_at = ?4 WHERE id = ?1",
            )
            .bind(id)
            .bind(&reason)
            .bind(&actor.username)
            .bind(t2s(now()))
            .execute(&mut *c)
            .await
            .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "cash_count_cancelled",
                &v.count_no,
                &reason,
            )
            .await?;
            load(c, id).await
        })
    }
}

vab_app::cashcount_ops!(impl_port);

impl Db {
    pub fn cash_counts(&self) -> vab_app::service::CashcountService<'_, Db> {
        vab_app::service::CashcountService::new(self)
    }
}
