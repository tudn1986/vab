use super::*;
use time::Date;

fn dmy(d: Date) -> String {
    format!("{:02}/{:02}/{}", d.day(), u8::from(d.month()), d.year())
}

fn bad(msg: String) -> AppError {
    AppError::bad_request("invalid_input", msg)
}

async fn current(c: &mut SqliteConnection) -> Result<Option<Date>, AppError> {
    let whole: Option<String> =
        sqlx::query_scalar("SELECT MAX(end_date) FROM period WHERE locked = 1")
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
    let whole = whole.map(|d| s2d(&d)).transpose()?;
    Ok(whole.max(load::mid_period_lock(c).await?))
}

async fn open_before(c: &mut SqliteConnection, date: Option<Date>) -> Result<i64, AppError> {
    let Some(date) = date else { return Ok(0) };
    let start = load::settings(c).await?.books_start_date;
    sqlx::query_scalar(
        "SELECT COUNT(*) FROM period WHERE locked = 0 AND end_date <= ?1 AND end_date >= ?2",
    )
    .bind(d2s(date))
    .bind(d2s(start))
    .fetch_one(&mut *c)
    .await
    .map_err(db)
}

async fn keep_partial(
    c: &mut SqliteConnection,
    actor: &Actor,
    date: Option<Date>,
) -> Result<(), AppError> {
    sqlx::query("DELETE FROM catalog_ext WHERE kind = 'company' AND key = 'lock_date'")
        .execute(&mut *c)
        .await
        .map_err(db)?;
    let Some(date) = date else { return Ok(()) };
    sqlx::query(
        "INSERT INTO catalog_ext (kind, key, data, updated_at, updated_by) \
         SELECT 'company', 'lock_date', json_object('date', ?1), ?2, ?3 \
         WHERE EXISTS (SELECT 1 FROM period WHERE locked = 0 AND start_date <= ?1 AND end_date > ?1)",
    )
    .bind(d2s(date))
    .bind(t2s(now()))
    .bind(&actor.username)
    .execute(&mut *c)
    .await
    .map_err(db)?;
    Ok(())
}

pub(super) async fn after_whole_period(
    c: &mut SqliteConnection,
    actor: &Actor,
) -> Result<(), AppError> {
    let partial = load::mid_period_lock(c).await?;
    keep_partial(c, actor, partial).await
}

impl Db {
    pub(crate) async fn lock_date(&self, _actor: &Actor) -> Result<LockDateView, AppError> {
        self.lock_date_unchecked().await
    }

    pub async fn lock_date_unchecked(&self) -> Result<LockDateView, AppError> {
        let mut r = self.read().await?;
        let date = current(&mut r).await?;
        Ok(LockDateView {
            date: date.map(d2s),
            open_before: open_before(&mut r, date).await?,
            books_start: d2s(load::settings(&mut r).await?.books_start_date),
        })
    }

    pub(crate) async fn lock_to_date(
        &self,
        actor: &Actor,
        date: Date,
        note: &str,
    ) -> Result<LockDateResult, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let start = load::settings(c).await?.books_start_date;
            if date < start {
                return Err(bad(format!(
                    "Sổ bắt đầu từ ngày {}. Nhập ngày khóa từ ngày này trở đi.",
                    dmy(start)
                )));
            }
            let end: String = sqlx::query_scalar("SELECT MAX(end_date) FROM period")
                .fetch_one(&mut *c)
                .await
                .map_err(db)?;
            if d2s(date) > end {
                return Err(bad(format!(
                    "Năm tài chính của ngày {} chưa mở. Nhập ngày khóa đến {} trở về trước.",
                    dmy(date),
                    dmy(s2d(&end)?)
                )));
            }
            let from = current(c).await?;
            if let Some(cur) = from {
                let gaps = cur == date && open_before(c, from).await? > 0;
                if date <= cur && !gaps {
                    return Err(bad(format!(
                        "Sổ đang khóa đến ngày {}. Nhập ngày sau ngày này để khóa thêm; muốn lùi ngày khóa thì dùng Mở khóa.",
                        dmy(cur)
                    )));
                }
            }
            let pending: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM voucher WHERE status IN ('submitted','approved') AND posting_date > ?1 AND posting_date <= ?2",
            )
            .bind(from.map(d2s).unwrap_or_default())
            .bind(d2s(date))
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
            sqlx::query(
                "UPDATE period SET locked = 1, locked_by = ?2, locked_at = ?3, lock_reason = NULL WHERE locked = 0 AND end_date <= ?1",
            )
            .bind(d2s(date))
            .bind(actor.user_id.blob())
            .bind(t2s(now()))
            .execute(&mut *c)
            .await
            .map_err(db)?;
            keep_partial(c, actor, Some(date)).await?;
            record(c, actor, "period_locked", from, Some(date), note).await?;
            Ok::<LockDateResult, AppError>(LockDateResult {
                from: from.map(d2s),
                date: Some(d2s(date)),
                pending_vouchers: pending,
            })
        })
    }

    pub(crate) async fn unlock_to_date(
        &self,
        actor: &Actor,
        date: Date,
        reason: &str,
    ) -> Result<LockDateResult, AppError> {
        let reason = reason.trim();
        if reason.is_empty() {
            return Err(AppError::bad_request(
                "reason_required",
                "Phải nhập lý do mở khóa sổ.",
            ));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let Some(cur) = current(c).await? else {
                return Err(bad("Sổ chưa khóa ngày nào.".into()));
            };
            if date >= cur {
                return Err(bad(format!(
                    "Sổ đang khóa đến ngày {}. Nhập ngày sớm hơn để mở khóa.",
                    dmy(cur)
                )));
            }
            let closed: Option<String> = sqlx::query_scalar(
                "SELECT MAX(end_date) FROM fiscal_year WHERE closed = 1 AND end_date > ?1",
            )
            .bind(d2s(date))
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
            if let Some(closed) = closed {
                return Err(AppError::conflict(
                    "year_closed",
                    format!(
                        "Năm tài chính đến ngày {0} đã khóa sổ năm, không mở lại được. Nhập ngày khóa từ {0} trở đi.",
                        dmy(s2d(&closed)?)
                    ),
                ));
            }
            sqlx::query(
                "UPDATE period SET locked = 0, lock_reason = ?2 WHERE locked = 1 AND end_date > ?1",
            )
            .bind(d2s(date))
            .bind(reason)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            let start = load::settings(c).await?.books_start_date;
            keep_partial(c, actor, Some(date).filter(|d| *d >= start)).await?;
            let now_at = current(c).await?;
            record(c, actor, "period_unlocked", Some(cur), now_at, reason).await?;
            Ok::<LockDateResult, AppError>(LockDateResult {
                from: Some(d2s(cur)),
                date: now_at.map(d2s),
                pending_vouchers: 0,
            })
        })
    }
}

async fn record(
    c: &mut SqliteConnection,
    actor: &Actor,
    kind: &str,
    from: Option<Date>,
    to: Option<Date>,
    note: &str,
) -> Result<(), AppError> {
    let day = |d: Option<Date>| d.map_or_else(|| "chưa khóa".to_owned(), dmy);
    let mut detail = format!("trước đó: {}", day(from));
    if !note.trim().is_empty() {
        detail.push_str("; ");
        detail.push_str(note.trim());
    }
    audit::append(c, &actor.username, kind, &day(to), &detail).await?;
    Ok(())
}
