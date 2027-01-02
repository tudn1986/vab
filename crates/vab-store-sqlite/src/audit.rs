use crate::codec::*;
use crate::db;
use serde_json::{Map, Value, json};
use sqlx::SqliteConnection;
use vab_app::AppError;
use vab_domain::audit::{GENESIS_HASH, chain_hash, event_content};

pub(crate) async fn append(
    c: &mut SqliteConnection,
    actor: &str,
    kind: &str,
    subject: &str,
    detail: &str,
) -> Result<i64, AppError> {
    let last: Option<(i64, String)> =
        sqlx::query_as("SELECT seq, hash FROM audit_event ORDER BY seq DESC LIMIT 1")
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
    let (seq, prev) = match last {
        Some((s, h)) => (s + 1, h),
        None => (1, GENESIS_HASH.to_owned()),
    };
    let at = t2s(now());
    let hash = chain_hash(
        &prev,
        &event_content(seq, &at, actor, kind, subject, detail),
    );
    sqlx::query(
        "INSERT INTO audit_event (seq, at, actor, kind, subject, detail, prev_hash, hash) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
    )
    .bind(seq)
    .bind(at)
    .bind(actor)
    .bind(kind)
    .bind(subject)
    .bind(detail)
    .bind(prev)
    .bind(hash)
    .execute(&mut *c)
    .await
    .map_err(db)?;
    Ok(seq)
}

#[allow(dead_code)]
pub(crate) async fn append_change(
    c: &mut SqliteConnection,
    actor: &str,
    event: &str,
    subject: &str,
    before: &Value,
    after: &Value,
) -> Result<Option<i64>, AppError> {
    let changed = differences(before, after);
    if changed.is_empty() {
        return Ok(None);
    }
    let detail = Value::Object(changed).to_string();
    append(c, actor, event, subject, &detail).await.map(Some)
}

fn differences(before: &Value, after: &Value) -> Map<String, Value> {
    let empty = Map::new();
    let b = before.as_object().unwrap_or(&empty);
    let a = after.as_object().unwrap_or(&empty);
    b.keys()
        .chain(a.keys().filter(|k| !b.contains_key(*k)))
        .filter_map(|k| {
            let (old, new) = (b.get(k), a.get(k));
            (old != new).then(|| (k.clone(), json!({ "before": old, "after": new })))
        })
        .collect()
}

#[allow(dead_code)]
pub(crate) async fn flag_voucher(
    c: &mut SqliteConnection,
    actor: &str,
    voucher_id: &[u8],
    voucher_no: &str,
    kind: &str,
    detail: Option<&str>,
) -> Result<(), AppError> {
    let (event, note) = match detail {
        Some(detail) => {
            sqlx::query(
                "INSERT INTO voucher_flag (voucher_id, kind, detail, created_by, created_at) VALUES (?1,?2,?3,?4,?5) \
                 ON CONFLICT (voucher_id, kind) DO UPDATE SET detail = excluded.detail, created_by = excluded.created_by, created_at = excluded.created_at",
            )
            .bind(voucher_id)
            .bind(kind)
            .bind(detail)
            .bind(actor)
            .bind(t2s(now()))
            .execute(&mut *c)
            .await
            .map_err(db)?;
            ("voucher_flag_set", format!("{kind}: {detail}"))
        }
        None => {
            let done = sqlx::query("DELETE FROM voucher_flag WHERE voucher_id = ?1 AND kind = ?2")
                .bind(voucher_id)
                .bind(kind)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            if done.rows_affected() == 0 {
                return Ok(());
            }
            ("voucher_flag_cleared", kind.to_owned())
        }
    };
    append(c, actor, event, voucher_no, &note).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_differences_are_kept() {
        let d = differences(
            &json!({"role": "KTTH", "active": true, "gone": 1}),
            &json!({"role": "KTT", "active": true, "new": 2}),
        );
        assert_eq!(
            Value::Object(d),
            json!({
                "role": {"before": "KTTH", "after": "KTT"},
                "gone": {"before": 1, "after": null},
                "new": {"before": null, "after": 2},
            })
        );
        assert!(differences(&json!({"a": 1}), &json!({"a": 1})).is_empty());
    }
}
