use super::*;

type CountLineRow = (i64, String, String, String, i64, i64, String, String);

const RESULTS: [&str; 4] = ["pending", "found", "missing", "damaged"];

async fn summary_of(c: &mut SqliteConnection, id: i64) -> Result<AssetCountSummary, AppError> {
    let r: Option<(String, String, String, String, String)> = sqlx::query_as(
        "SELECT count_no, count_date, scope, status, note FROM asset_count WHERE id = ?1",
    )
    .bind(id)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    let Some((count_no, date, scope, status, note)) = r else {
        return Err(AppError::not_found("đợt kiểm kê"));
    };
    let by: Vec<(String, i64)> = sqlx::query_as(
        "SELECT result, COUNT(*) FROM asset_count_line WHERE count_id = ?1 GROUP BY result",
    )
    .bind(id)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let n = |k: &str| {
        by.iter()
            .find(|x| x.0 == k)
            .map_or(0, |x| u32::try_from(x.1).unwrap_or(0))
    };
    let extras: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM asset_count_extra WHERE count_id = ?1")
            .bind(id)
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
    Ok(AssetCountSummary {
        id,
        count_no,
        date,
        scope,
        status,
        lines: by.iter().map(|x| u32::try_from(x.1).unwrap_or(0)).sum(),
        pending: n("pending"),
        found: n("found"),
        missing: n("missing"),
        damaged: n("damaged"),
        extras: u32::try_from(extras).unwrap_or(0),
        note,
    })
}

async fn view_of_count(c: &mut SqliteConnection, id: i64) -> Result<AssetCountView, AppError> {
    let summary = summary_of(c, id).await?;
    let lines: Vec<CountLineRow> = sqlx::query_as(
        "SELECT asset_id, code, name, kind, cost, remaining, result, note FROM asset_count_line \
         WHERE count_id = ?1 ORDER BY code",
    )
    .bind(id)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let lines: Vec<AssetCountLine> = lines
        .into_iter()
        .map(
            |(asset_id, code, name, kind, cost, remaining, result, note)| AssetCountLine {
                asset_id,
                code,
                name,
                kind,
                cost,
                remaining,
                result,
                note,
            },
        )
        .collect();
    let extras = sqlx::query_as::<_, (i64, String, String, String)>(
        "SELECT id, name, location, note FROM asset_count_extra WHERE count_id = ?1 ORDER BY id",
    )
    .bind(id)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?
    .into_iter()
    .map(|(id, name, location, note)| AssetCountExtra {
        id,
        name,
        location,
        note,
    })
    .collect();
    let missing_value = lines
        .iter()
        .filter(|l| l.result == "missing")
        .map(|l| l.remaining)
        .sum();
    Ok(AssetCountView {
        summary,
        lines,
        extras,
        missing_value,
    })
}

async fn open_count(c: &mut SqliteConnection, id: i64) -> Result<(), AppError> {
    let st: Option<String> = sqlx::query_scalar("SELECT status FROM asset_count WHERE id = ?1")
        .bind(id)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?;
    match st.as_deref() {
        None => Err(AppError::not_found("đợt kiểm kê")),
        Some("open") => Ok(()),
        Some(_) => Err(AppError::conflict(
            "count_closed",
            "Đợt kiểm kê đã đóng. Hãy mở lại trước khi sửa.",
        )),
    }
}

impl Db {
    pub(crate) async fn list_asset_counts(
        &self,
        _actor: &Actor,
    ) -> Result<Vec<AssetCountSummary>, AppError> {
        let mut r = self.read().await?;
        let ids: Vec<i64> =
            sqlx::query_scalar("SELECT id FROM asset_count ORDER BY count_date DESC, id DESC")
                .fetch_all(&mut *r)
                .await
                .map_err(db)?;
        let mut out = Vec::new();
        for id in ids {
            out.push(summary_of(&mut r, id).await?);
        }
        Ok(out)
    }

    pub(crate) async fn get_asset_count(
        &self,
        _actor: &Actor,
        id: i64,
    ) -> Result<AssetCountView, AppError> {
        let mut r = self.read().await?;
        view_of_count(&mut r, id).await
    }

    pub(crate) async fn start_asset_count(
        &self,
        actor: &Actor,
        input: &AssetCountInput,
    ) -> Result<AssetCountView, AppError> {
        let scope = match input.scope.trim() {
            "" | "all" => "all",
            "fixed" => "fixed",
            "prepaid" => "prepaid",
            _ => return Err(bad("Phạm vi kiểm kê phải là all, fixed hoặc prepaid.")),
        };
        in_tx!(self, |tx| {
            let c = tx.c();
            let rows = sqlx::query(crate::sqlsafe::sql(&[SELECT, " ORDER BY code"]))
                .fetch_all(&mut *c)
                .await
                .map_err(db)?;
            let runs: Vec<(i64, String, i64)> =
                sqlx::query_as("SELECT r.asset_id, v.posting_date, r.amount FROM asset_run r JOIN voucher v ON v.id = r.voucher_id")
                    .fetch_all(&mut *c)
                    .await
                    .map_err(db)?;
            let mut booked: HashMap<i64, i64> = HashMap::new();
            for (id, m, a) in runs {
                if s2d(&m)? <= input.date {
                    *booked.entry(id).or_default() += a;
                }
            }
            let year = input.date.year();
            let n: i64 =
                sqlx::query_scalar("SELECT COALESCE(MAX(CAST(substr(count_no, length(?1) + 1) AS INTEGER)), 0) FROM asset_count \
                     WHERE substr(count_no, 1, length(?1)) = ?1")
                    .bind(format!("KKTS-{year}-"))
                    .fetch_one(&mut *c)
                    .await
                    .map_err(db)?;
            let count_no = format!("KKTS-{year}-{:03}", n + 1);
            let id = sqlx::query(
                "INSERT INTO asset_count (count_no, count_date, scope, status, note, created_by, created_at) \
                 VALUES (?1,?2,?3,'open',?4,?5,?6)",
            )
            .bind(&count_no)
            .bind(d2s(input.date))
            .bind(scope)
            .bind(input.note.trim())
            .bind(&actor.username)
            .bind(t2s(now()))
            .execute(&mut *c)
            .await
            .map_err(db)?
            .last_insert_rowid();
            let mut lines = 0;
            for row in &rows {
                let card = card_of(row)?;
                if scope != "all" && card.kind != scope {
                    continue;
                }
                if s2d(&card.in_service)? > input.date {
                    continue;
                }
                if card
                    .disposed_on
                    .as_deref()
                    .is_some_and(|d| d <= d2s(input.date).as_str())
                {
                    continue;
                }
                let acc = card.before + booked.get(&card.id).copied().unwrap_or(0);
                sqlx::query(
                    "INSERT INTO asset_count_line (count_id, asset_id, code, name, kind, cost, remaining) \
                     VALUES (?1,?2,?3,?4,?5,?6,?7)",
                )
                .bind(id)
                .bind(card.id)
                .bind(&card.code)
                .bind(&card.name)
                .bind(&card.kind)
                .bind(card.cost)
                .bind(card.cost - acc)
                .execute(&mut *c)
                .await
                .map_err(db)?;
                lines += 1;
            }
            if lines == 0 {
                return Err(bad("Không có thẻ nào đang dùng tại ngày kiểm kê."));
            }
            audit::append(c, &actor.username, "asset_count_started", &count_no, "").await?;
            view_of_count(c, id).await
        })
    }

    pub(crate) async fn set_asset_count_line(
        &self,
        actor: &Actor,
        id: i64,
        input: &AssetCountLineInput,
    ) -> Result<AssetCountView, AppError> {
        if !RESULTS.contains(&input.result.trim()) {
            return Err(bad(
                "Kết quả kiểm kê phải là pending, found, missing hoặc damaged.",
            ));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            open_count(c, id).await?;
            let n = sqlx::query(
                "UPDATE asset_count_line SET result = ?3, note = ?4 WHERE count_id = ?1 AND asset_id = ?2",
            )
            .bind(id)
            .bind(input.asset_id)
            .bind(input.result.trim())
            .bind(input.note.trim())
            .execute(&mut *c)
            .await
            .map_err(db)?
            .rows_affected();
            if n == 0 {
                return Err(AppError::not_found("thẻ trong đợt kiểm kê"));
            }
            let _ = actor;
            view_of_count(c, id).await
        })
    }

    pub(crate) async fn add_asset_count_extra(
        &self,
        actor: &Actor,
        id: i64,
        input: &AssetCountExtraInput,
    ) -> Result<AssetCountView, AppError> {
        if input.name.trim().is_empty() {
            return Err(bad("Phải nhập tên tài sản thừa."));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            open_count(c, id).await?;
            sqlx::query(
                "INSERT INTO asset_count_extra (count_id, name, location, note) VALUES (?1,?2,?3,?4)",
            )
            .bind(id)
            .bind(input.name.trim())
            .bind(input.location.trim())
            .bind(input.note.trim())
            .execute(&mut *c)
            .await
            .map_err(db)?;
            let _ = actor;
            view_of_count(c, id).await
        })
    }

    pub(crate) async fn remove_asset_count_extra(
        &self,
        _actor: &Actor,
        id: i64,
        extra_id: i64,
    ) -> Result<AssetCountView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            open_count(c, id).await?;
            sqlx::query("DELETE FROM asset_count_extra WHERE count_id = ?1 AND id = ?2")
                .bind(id)
                .bind(extra_id)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            view_of_count(c, id).await
        })
    }

    pub(crate) async fn close_asset_count(
        &self,
        actor: &Actor,
        id: i64,
    ) -> Result<AssetCountView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            open_count(c, id).await?;
            let pending: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM asset_count_line WHERE count_id = ?1 AND result = 'pending'",
            )
            .bind(id)
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
            if pending > 0 {
                return Err(AppError::conflict(
                    "count_pending",
                    format!("Còn {pending} thẻ chưa có kết quả kiểm kê."),
                ));
            }
            sqlx::query(
                "UPDATE asset_count SET status = 'closed', closed_by = ?2, closed_at = ?3 WHERE id = ?1",
            )
            .bind(id)
            .bind(&actor.username)
            .bind(t2s(now()))
            .execute(&mut *c)
            .await
            .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "asset_count_closed",
                &id.to_string(),
                "",
            )
            .await?;
            view_of_count(c, id).await
        })
    }

    pub(crate) async fn reopen_asset_count(
        &self,
        actor: &Actor,
        id: i64,
    ) -> Result<AssetCountView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let n = sqlx::query(
                "UPDATE asset_count SET status = 'open', closed_by = NULL, closed_at = NULL WHERE id = ?1 AND status = 'closed'",
            )
            .bind(id)
            .execute(&mut *c)
            .await
            .map_err(db)?
            .rows_affected();
            if n == 0 {
                return Err(AppError::conflict(
                    "count_open",
                    "Đợt kiểm kê chưa đóng hoặc không có.",
                ));
            }
            audit::append(
                c,
                &actor.username,
                "asset_count_reopened",
                &id.to_string(),
                "",
            )
            .await?;
            view_of_count(c, id).await
        })
    }

    pub(crate) async fn delete_asset_count(&self, actor: &Actor, id: i64) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            open_count(c, id).await?;
            for t in [
                "DELETE FROM asset_count_line WHERE count_id = ?1",
                "DELETE FROM asset_count_extra WHERE count_id = ?1",
                "DELETE FROM asset_count WHERE id = ?1",
            ] {
                sqlx::query(t).bind(id).execute(&mut *c).await.map_err(db)?;
            }
            audit::append(
                c,
                &actor.username,
                "asset_count_deleted",
                &id.to_string(),
                "",
            )
            .await?;
            Ok::<(), AppError>(())
        })
    }
}
