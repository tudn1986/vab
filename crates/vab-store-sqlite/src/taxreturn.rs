use crate::codec::*;
use crate::stock::bad;
use crate::{Db, audit, db, in_tx};
use sqlx::SqliteConnection;
use std::collections::BTreeMap;
use time::Date;
use vab_app::AppError;
use vab_app::taxreturn::*;
use vab_domain::permission::{Action, Actor, Function};

const COLS: &str = "id, kind, period_from, period_to, label, status, manual, headline_label, headline_amount, note, filed_date, filed_ref, created_by, created_at, updated_at";

type Row = (
    i64,
    String,
    String,
    String,
    String,
    String,
    String,
    String,
    i64,
    String,
    Option<String>,
    String,
    String,
    String,
    String,
);

fn meta(r: Row) -> Result<TaxReturnMeta, AppError> {
    let manual: BTreeMap<String, i64> = serde_json::from_str(&r.6).map_err(AppError::internal)?;
    Ok(TaxReturnMeta {
        id: r.0,
        kind: r.1,
        from: r.2,
        to: r.3,
        label: r.4,
        status: r.5,
        manual,
        headline_label: r.7,
        headline_amount: r.8,
        note: r.9,
        filed_date: r.10,
        filed_ref: r.11,
        created_by: r.12,
        created_at: r.13,
        updated_at: r.14,
    })
}

async fn load(c: &mut SqliteConnection, id: i64) -> Result<(TaxReturnMeta, String), AppError> {
    let row: Option<Row> = sqlx::query_as(crate::sqlsafe::sql(&[
        "SELECT ",
        COLS,
        " FROM tax_return WHERE id = ?1",
    ]))
    .bind(id)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    let Some(row) = row else {
        return Err(AppError::not_found("tờ khai đã lập"));
    };
    let snapshot: String = sqlx::query_scalar("SELECT snapshot FROM tax_return WHERE id = ?1")
        .bind(id)
        .fetch_one(&mut *c)
        .await
        .map_err(db)?;
    Ok((meta(row)?, snapshot))
}

fn check_record(rec: &TaxReturnRecord) -> Result<(), AppError> {
    if !KINDS.contains(&rec.kind.as_str()) {
        return Err(bad("Loại tờ khai phải là gtgt01, tndn03, kk05 hoặc qtt05."));
    }
    if rec.from > rec.to {
        return Err(bad("Kỳ tờ khai: ngày bắt đầu phải trước ngày kết thúc."));
    }
    if rec.note.chars().count() > 500 {
        return Err(bad("Ghi chú tối đa 500 ký tự."));
    }
    Ok(())
}

impl Db {
    pub(crate) async fn list_tax_returns(
        &self,
        _actor: &Actor,
        kind: Option<&str>,
        from: Option<Date>,
        to: Option<Date>,
        year: Option<i32>,
    ) -> Result<Vec<TaxReturnMeta>, AppError> {
        let mut r = self.read().await?;
        let rows: Vec<Row> = sqlx::query_as(crate::sqlsafe::sql(&["SELECT ", COLS, " FROM tax_return \
             WHERE (?1 IS NULL OR kind = ?1) AND (?2 IS NULL OR period_from = ?2) AND (?3 IS NULL OR period_to = ?3) \
               AND (?4 IS NULL OR substr(period_to, 1, 4) = ?4) \
             ORDER BY period_to DESC, id DESC"]))
        .bind(kind)
        .bind(from.map(d2s))
        .bind(to.map(d2s))
        .bind(year.map(|y| format!("{y:04}")))
        .fetch_all(&mut *r)
        .await
        .map_err(db)?;
        rows.into_iter().map(meta).collect()
    }

    pub(crate) async fn get_tax_return(
        &self,
        _actor: &Actor,
        id: i64,
    ) -> Result<(TaxReturnMeta, String), AppError> {
        let mut r = self.read().await?;
        load(&mut r, id).await
    }

    pub(crate) async fn save_tax_return(
        &self,
        actor: &Actor,
        rec: &TaxReturnRecord,
    ) -> Result<TaxReturnMeta, AppError> {
        check_record(rec)?;
        let id = in_tx!(self, |tx| {
            let c = tx.c();
            let existing: Option<i64> = sqlx::query_scalar(
                "SELECT id FROM tax_return WHERE kind = ?1 AND period_from = ?2 AND period_to = ?3 AND status = 'draft'",
            )
            .bind(&rec.kind)
            .bind(d2s(rec.from))
            .bind(d2s(rec.to))
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
            let stamp = t2s(now());
            let id = if let Some(id) = existing {
                sqlx::query(
                    "UPDATE tax_return SET label = ?2, manual = ?3, snapshot = ?4, headline_label = ?5, headline_amount = ?6, note = ?7, updated_at = ?8 WHERE id = ?1",
                )
                .bind(id)
                .bind(&rec.label)
                .bind(&rec.manual_json)
                .bind(&rec.snapshot_json)
                .bind(&rec.headline_label)
                .bind(rec.headline_amount)
                .bind(rec.note.trim())
                .bind(&stamp)
                .execute(&mut *c)
                .await
                .map_err(db)?;
                id
            } else {
                sqlx::query(
                    "INSERT INTO tax_return (kind, period_from, period_to, label, status, manual, snapshot, headline_label, headline_amount, note, created_by, created_at, updated_at) \
                     VALUES (?1,?2,?3,?4,'draft',?5,?6,?7,?8,?9,?10,?11,?11)",
                )
                .bind(&rec.kind)
                .bind(d2s(rec.from))
                .bind(d2s(rec.to))
                .bind(&rec.label)
                .bind(&rec.manual_json)
                .bind(&rec.snapshot_json)
                .bind(&rec.headline_label)
                .bind(rec.headline_amount)
                .bind(rec.note.trim())
                .bind(&actor.username)
                .bind(&stamp)
                .execute(&mut *c)
                .await
                .map_err(db)?
                .last_insert_rowid()
            };
            keep_manual(c, actor, rec).await?;
            audit::append(
                c,
                &actor.username,
                "tax_return_saved",
                &format!("{} {}..{}", rec.kind, d2s(rec.from), d2s(rec.to)),
                &id.to_string(),
            )
            .await?;
            Ok::<i64, AppError>(id)
        })?;
        let mut r = self.read().await?;
        Ok(load(&mut r, id).await?.0)
    }

    pub(crate) async fn file_tax_return(
        &self,
        actor: &Actor,
        id: i64,
        input: &TaxReturnFile,
        snap: &TaxReturnSnapshot,
    ) -> Result<TaxReturnMeta, AppError> {
        if input.filed_ref.chars().count() > 200 || input.note.chars().count() > 500 {
            return Err(bad("Số tờ khai tối đa 200 ký tự, ghi chú tối đa 500."));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let status: Option<String> =
                sqlx::query_scalar("SELECT status FROM tax_return WHERE id = ?1")
                    .bind(id)
                    .fetch_optional(&mut *c)
                    .await
                    .map_err(db)?;
            match status.as_deref() {
                None => return Err(AppError::not_found("tờ khai đã lập")),
                Some("draft") => {}
                Some(_) => {
                    return Err(AppError::conflict(
                        "tax_return_filed",
                        "Tờ khai này đã được đánh dấu nộp.",
                    ));
                }
            }
            sqlx::query(
                "UPDATE tax_return SET status = 'filed', snapshot = ?2, headline_label = ?3, headline_amount = ?4, filed_date = ?5, filed_ref = ?6, \
                   note = CASE WHEN ?7 = '' THEN note ELSE ?7 END, updated_at = ?8 WHERE id = ?1",
            )
            .bind(id)
            .bind(&snap.snapshot_json)
            .bind(&snap.headline_label)
            .bind(snap.headline_amount)
            .bind(d2s(input.filed_date))
            .bind(input.filed_ref.trim())
            .bind(input.note.trim())
            .bind(t2s(now()))
            .execute(&mut *c)
            .await
            .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "tax_return_filed",
                &id.to_string(),
                &d2s(input.filed_date),
            )
            .await?;
            Ok::<(), AppError>(())
        })?;
        let mut r = self.read().await?;
        Ok(load(&mut r, id).await?.0)
    }

    pub(crate) async fn delete_tax_return(&self, actor: &Actor, id: i64) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let status: Option<String> =
                sqlx::query_scalar("SELECT status FROM tax_return WHERE id = ?1")
                    .bind(id)
                    .fetch_optional(&mut *c)
                    .await
                    .map_err(db)?;
            match status.as_deref() {
                None => return Err(AppError::not_found("tờ khai đã lập")),
                Some("draft") => {}
                Some(_) => {
                    return Err(AppError::conflict(
                        "tax_return_filed",
                        "Tờ khai đã đánh dấu nộp, không xóa được.",
                    ));
                }
            }
            sqlx::query("DELETE FROM tax_return WHERE id = ?1")
                .bind(id)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "tax_return_deleted",
                &id.to_string(),
                "",
            )
            .await?;
            Ok::<(), AppError>(())
        })
    }
}

const REMOVED: &str = "-";

fn event_of(kind: &str) -> &'static str {
    if matches!(kind, "kk05" | "qtt05") {
        "tax_override_pit"
    } else {
        "tax_override"
    }
}

fn pit_rights(kind: &str) -> Vec<(Function, Action)> {
    if matches!(kind, "kk05" | "qtt05") {
        vec![(Function::PitReports, Action::USE)]
    } else {
        Vec::new()
    }
}

type OverrideRow = (
    String,
    String,
    String,
    String,
    Option<String>,
    String,
    String,
    String,
);

pub(crate) async fn overrides(
    c: &mut SqliteConnection,
    kind: &str,
    from: &str,
    to: &str,
) -> Result<Vec<TaxOverride>, AppError> {
    let rows: Vec<OverrideRow> = sqlx::query_as(
        "SELECT sheet, row_key, code, op, value, note, user_id, updated_at FROM tax_override \
         WHERE kind = ?1 AND period_from = ?2 AND period_to = ?3 ORDER BY sheet, row_key, code",
    )
    .bind(kind)
    .bind(from)
    .bind(to)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    Ok(rows
        .into_iter()
        .map(|r| TaxOverride {
            sheet: r.0,
            row_key: r.1,
            code: r.2,
            op: r.3,
            value: r.4.unwrap_or_default(),
            note: r.5,
            user: r.6,
            updated_at: r.7,
        })
        .collect())
}

async fn period_edits(
    c: &mut SqliteConnection,
    kind: &str,
    from: &str,
    to: &str,
) -> Result<TaxEdits, AppError> {
    let mut edits = overrides(c, kind, from, to).await?;
    let draft: Option<(String, String, String)> = sqlx::query_as(
        "SELECT manual, created_by, updated_at FROM tax_return \
         WHERE kind = ?1 AND period_from = ?2 AND period_to = ?3 AND status = 'draft'",
    )
    .bind(kind)
    .bind(from)
    .bind(to)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    let has_draft = draft.is_some();
    if let Some((manual, user, updated_at)) = draft {
        let manual: BTreeMap<String, i64> =
            serde_json::from_str(&manual).map_err(AppError::internal)?;
        for (code, value) in manual {
            if !edits
                .iter()
                .any(|e| e.sheet.is_empty() && e.row_key.is_empty() && e.code == code)
            {
                edits.push(TaxOverride {
                    sheet: String::new(),
                    row_key: String::new(),
                    code,
                    op: "set".to_owned(),
                    value: value.to_string(),
                    note: String::new(),
                    user: user.clone(),
                    updated_at: updated_at.clone(),
                });
            }
        }
    }
    let filed_date: Option<String> = sqlx::query_scalar(
        "SELECT MAX(filed_date) FROM tax_return \
         WHERE kind = ?1 AND period_from = ?2 AND period_to = ?3 AND status = 'filed'",
    )
    .bind(kind)
    .bind(from)
    .bind(to)
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    let other_periods: Vec<(String, String)> = sqlx::query_as(
        "SELECT DISTINCT period_from, period_to FROM tax_override \
         WHERE kind = ?1 AND NOT (period_from = ?2 AND period_to = ?3) AND period_from <= ?3 AND period_to >= ?2 \
         ORDER BY period_from, period_to",
    )
    .bind(kind)
    .bind(from)
    .bind(to)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    Ok(TaxEdits {
        edits,
        filed_date,
        has_draft,
        other_periods,
    })
}

struct At<'a> {
    actor: &'a str,
    kind: &'a str,
    from: &'a str,
    to: &'a str,
}

fn shown(e: Option<&TaxOverride>) -> serde_json::Value {
    e.map_or_else(
        || serde_json::json!({}),
        |e| serde_json::json!({ "op": e.op, "value": e.value, "note": e.note }),
    )
}

async fn put(
    c: &mut SqliteConnection,
    at: &At<'_>,
    ch: &TaxOverrideChange,
    code: &str,
    value: Option<&str>,
) -> Result<(), AppError> {
    let old = overrides(c, at.kind, at.from, at.to)
        .await?
        .into_iter()
        .find(|e| e.sheet == ch.sheet && e.row_key == ch.row_key && e.code == code);
    let new = TaxOverride {
        sheet: ch.sheet.clone(),
        row_key: ch.row_key.clone(),
        code: code.to_owned(),
        op: ch.op.clone(),
        value: value.unwrap_or_default().to_owned(),
        note: ch.note.trim().to_owned(),
        user: at.actor.to_owned(),
        updated_at: t2s(now()),
    };
    if old
        .as_ref()
        .is_some_and(|o| o.op == new.op && o.value == new.value && o.note == new.note)
    {
        return Ok(());
    }
    sqlx::query(
        "INSERT INTO tax_override (kind, period_from, period_to, sheet, row_key, code, op, value, note, user_id, updated_at) \
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11) \
         ON CONFLICT (kind, period_from, period_to, sheet, row_key, code) DO UPDATE SET \
           op = excluded.op, value = excluded.value, note = excluded.note, user_id = excluded.user_id, updated_at = excluded.updated_at",
    )
    .bind(at.kind)
    .bind(at.from)
    .bind(at.to)
    .bind(&new.sheet)
    .bind(&new.row_key)
    .bind(&new.code)
    .bind(&new.op)
    .bind(value)
    .bind(&new.note)
    .bind(&new.user)
    .bind(&new.updated_at)
    .execute(&mut *c)
    .await
    .map_err(db)?;
    log(c, at, &new, shown(old.as_ref()), shown(Some(&new))).await
}

async fn log(
    c: &mut SqliteConnection,
    at: &At<'_>,
    e: &TaxOverride,
    before: serde_json::Value,
    after: serde_json::Value,
) -> Result<(), AppError> {
    let subject = format!(
        "{} {}..{} {} {} {}",
        at.kind, at.from, at.to, e.sheet, e.row_key, e.code
    );
    audit::append_change(c, at.actor, event_of(at.kind), &subject, &before, &after).await?;
    Ok(())
}

async fn drop_where(
    c: &mut SqliteConnection,
    at: &At<'_>,
    matches: impl Fn(&TaxOverride) -> bool,
) -> Result<(), AppError> {
    for e in overrides(c, at.kind, at.from, at.to).await? {
        if !matches(&e) {
            continue;
        }
        sqlx::query(
            "DELETE FROM tax_override WHERE kind = ?1 AND period_from = ?2 AND period_to = ?3 \
             AND sheet = ?4 AND row_key = ?5 AND code = ?6",
        )
        .bind(at.kind)
        .bind(at.from)
        .bind(at.to)
        .bind(&e.sheet)
        .bind(&e.row_key)
        .bind(&e.code)
        .execute(&mut *c)
        .await
        .map_err(db)?;
        log(c, at, &e, shown(Some(&e)), shown(None)).await?;
    }
    Ok(())
}

async fn apply(
    c: &mut SqliteConnection,
    at: &At<'_>,
    ch: &TaxOverrideChange,
) -> Result<(), AppError> {
    if ch.note.chars().count() > 500 {
        return Err(bad("Ghi chú tối đa 500 ký tự."));
    }
    let here = |e: &TaxOverride| e.sheet == ch.sheet && e.row_key == ch.row_key;
    match ch.op.as_str() {
        "set" => put(c, at, ch, &ch.code, Some(ch.value.trim())).await,
        "add" => put(c, at, ch, "", None).await,
        "remove" => put(c, at, ch, REMOVED, None).await,
        "restore" => drop_where(c, at, |e| here(e) && e.op == "remove").await,
        "reset" if ch.code.is_empty() && !ch.row_key.is_empty() => drop_where(c, at, here).await,
        "reset" => drop_where(c, at, |e| here(e) && e.code == ch.code).await,
        _ => Err(bad(
            "Thao tác sửa phải là set, add, remove, restore hoặc reset.",
        )),
    }
}

async fn keep_manual(
    c: &mut SqliteConnection,
    actor: &Actor,
    rec: &TaxReturnRecord,
) -> Result<(), AppError> {
    let manual: BTreeMap<String, i64> =
        serde_json::from_str(&rec.manual_json).map_err(AppError::internal)?;
    let (from, to) = (d2s(rec.from), d2s(rec.to));
    let at = At {
        actor: &actor.username,
        kind: &rec.kind,
        from: &from,
        to: &to,
    };
    let have = overrides(c, at.kind, at.from, at.to).await?;
    for (code, value) in manual {
        let value = value.to_string();
        if have
            .iter()
            .any(|e| e.sheet.is_empty() && e.code == code && e.value == value)
        {
            continue;
        }
        let ch = TaxOverrideChange {
            sheet: String::new(),
            row_key: String::new(),
            code: code.clone(),
            op: "set".to_owned(),
            value: value.clone(),
            note: String::new(),
        };
        put(c, &at, &ch, &code, Some(&value)).await?;
    }
    Ok(())
}

impl Db {
    pub(crate) async fn tax_edits(
        &self,
        _actor: &Actor,
        kind: &str,
        from: Date,
        to: Date,
    ) -> Result<TaxEdits, AppError> {
        let mut r = self.read().await?;
        period_edits(&mut r, kind, &d2s(from), &d2s(to)).await
    }

    pub(crate) async fn list_tax_overrides(
        &self,
        actor: &Actor,
        kind: &str,
        from: Date,
        to: Date,
    ) -> Result<TaxEdits, AppError> {
        self.tax_edits(actor, kind, from, to).await
    }

    pub(crate) async fn list_tax_overrides_rights(
        &self,
        _actor: &Actor,
        kind: &str,
        _from: Date,
        _to: Date,
    ) -> Result<Vec<(Function, Action)>, AppError> {
        Ok(pit_rights(kind))
    }

    pub(crate) async fn save_tax_overrides(
        &self,
        actor: &Actor,
        kind: &str,
        from: Date,
        to: Date,
        changes: &[TaxOverrideChange],
    ) -> Result<(), AppError> {
        let (from, to) = (d2s(from), d2s(to));
        let at = At {
            actor: &actor.username,
            kind,
            from: &from,
            to: &to,
        };
        in_tx!(self, |tx| {
            let c = tx.c();
            let now_edits = period_edits(c, kind, &from, &to).await?;
            if now_edits.locked() {
                return Err(AppError::conflict(
                    "tax_return_filed",
                    "Kỳ này đã có tờ khai đã nộp, bản đã nộp không sửa. Muốn khai bổ sung thì lưu bản nháp mới rồi sửa.",
                ));
            }
            for e in &now_edits.edits {
                sqlx::query(
                    "INSERT OR IGNORE INTO tax_override (kind, period_from, period_to, sheet, row_key, code, op, value, note, user_id, updated_at) \
                     VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
                )
                .bind(kind)
                .bind(&from)
                .bind(&to)
                .bind(&e.sheet)
                .bind(&e.row_key)
                .bind(&e.code)
                .bind(&e.op)
                .bind(&e.value)
                .bind(&e.note)
                .bind(&e.user)
                .bind(&e.updated_at)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            }
            for ch in changes {
                apply(c, &at, ch).await?;
            }
            let mut manual: BTreeMap<String, i64> = BTreeMap::new();
            for e in overrides(c, kind, &from, &to).await? {
                if e.sheet.is_empty()
                    && e.op == "set"
                    && let Ok(v) = e.value.parse()
                {
                    manual.insert(e.code, v);
                }
            }
            sqlx::query(
                "UPDATE tax_return SET manual = ?4 \
                 WHERE kind = ?1 AND period_from = ?2 AND period_to = ?3 AND status = 'draft'",
            )
            .bind(kind)
            .bind(&from)
            .bind(&to)
            .bind(serde_json::to_string(&manual).map_err(AppError::internal)?)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            Ok::<(), AppError>(())
        })
    }

    pub(crate) async fn save_tax_overrides_rights(
        &self,
        _actor: &Actor,
        kind: &str,
        _from: Date,
        _to: Date,
        _changes: &[TaxOverrideChange],
    ) -> Result<Vec<(Function, Action)>, AppError> {
        Ok(pit_rights(kind))
    }
}

vab_app::taxreturn_ops!(impl_port);

impl Db {
    pub fn taxreturn(&self) -> vab_app::service::TaxreturnService<'_, Db> {
        vab_app::service::TaxreturnService::new(self)
    }
}
