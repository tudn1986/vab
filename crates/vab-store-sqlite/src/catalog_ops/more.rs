use super::*;

impl Db {
    pub(crate) async fn object_split(
        &self,
        _actor: &Actor,
        id: AccountId,
        object_kind: &str,
    ) -> Result<ObjectSplitView, AppError> {
        let kind = ObjectKind::parse(object_kind)?;
        let mut r = self.read().await?;
        let a = account_of(&mut r, id).await?;
        crate::account_move::split_view(&mut r, &a, kind).await
    }

    pub(crate) async fn apply_object_split(
        &self,
        actor: &Actor,
        id: AccountId,
        input: &ObjectSplitInput,
    ) -> Result<Account, AppError> {
        let kind = ObjectKind::parse(&input.object_kind)?;
        in_tx!(self, |tx| {
            let c = tx.c();
            let a = account_of(c, id).await?;
            crate::account_move::post_split(c, actor, &a, kind, input).await?;
            if !crate::account_move::unfit_nets(c, id, kind)
                .await?
                .is_empty()
            {
                return Err(AppError::internal(
                    "còn số dư chưa gắn đối tượng sau khi chia",
                ));
            }
            sqlx::query("UPDATE account SET object_kind = ?2 WHERE id = ?1")
                .bind(id.blob())
                .bind(kind.as_str())
                .execute(&mut *c)
                .await
                .map_err(db)?;
            crate::account_move::rebuild_object_balance(c, id).await?;
            audit::append(
                c,
                &actor.username,
                "account_object_split",
                a.code.as_str(),
                &format!(
                    "object={} date={} parts={}",
                    kind.as_str(),
                    d2s(input.date),
                    input.parts.len()
                ),
            )
            .await?;
            account_of(c, id).await
        })
    }

    pub(crate) async fn delete_exchange_rate(
        &self,
        actor: &Actor,
        currency: &str,
        date: time::Date,
    ) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let old: Option<String> = sqlx::query_scalar(
                "DELETE FROM exchange_rate WHERE currency = ?1 AND rate_date = ?2 RETURNING rate",
            )
            .bind(currency)
            .bind(d2s(date))
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
            let Some(old) = old else {
                return Err(AppError::not_found("dòng tỷ giá"));
            };
            audit::append(
                c,
                &actor.username,
                "rate_deleted",
                currency,
                &format!("{} {}", d2s(date), old),
            )
            .await?;
            Ok::<(), AppError>(())
        })
    }

    pub(crate) async fn search_audit(
        &self,
        viewer: &Actor,
        q: &AuditQuery,
    ) -> Result<AuditPage, AppError> {
        let limit = q.limit.clamp(1, 5000) as usize;
        let bound = |d: time::Date| {
            t2s(d
                .midnight()
                .assume_offset(time::macros::offset!(+7))
                .to_offset(time::UtcOffset::UTC))[..19]
                .to_owned()
        };
        let from = q.from.map(bound);
        let to = q.to.and_then(|d| d.next_day()).map(bound);
        let text = q
            .text
            .as_deref()
            .map(|t| t.trim().to_lowercase())
            .filter(|t| !t.is_empty());
        let actor = q.actor.as_deref().filter(|a| !a.is_empty());
        let mut r = self.read().await?;
        let all: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM audit_event")
            .fetch_one(&mut *r)
            .await
            .map_err(db)?;
        let actors: Vec<String> =
            sqlx::query_scalar("SELECT DISTINCT actor FROM audit_event ORDER BY actor")
                .fetch_all(&mut *r)
                .await
                .map_err(db)?;
        let mut rows = Vec::new();
        let mut total = 0i64;
        const STEP: i64 = 5000;
        let mut below = i64::MAX;
        loop {
            let got = sqlx::query(
                "SELECT * FROM audit_event WHERE seq < ?4 AND (?1 IS NULL OR substr(at, 1, 19) >= ?1) \
                 AND (?2 IS NULL OR substr(at, 1, 19) < ?2) AND (?3 IS NULL OR actor = ?3) \
                 ORDER BY seq DESC LIMIT ?5",
            )
            .bind(from.as_deref())
            .bind(to.as_deref())
            .bind(actor)
            .bind(below)
            .bind(STEP)
            .fetch_all(&mut *r)
            .await
            .map_err(db)?;
            for x in &got {
                let mut row = audit_row(x)?;
                row.detail = crate::payroll::mask_salary_audit(viewer, &row.kind, row.detail);
                below = row.seq;
                let hit = text.as_deref().is_none_or(|t| {
                    q.kinds.contains(&row.kind)
                        || format!("{} {} {}", row.kind, row.subject, row.detail)
                            .to_lowercase()
                            .contains(t)
                });
                if !hit {
                    continue;
                }
                total += 1;
                if rows.len() < limit && q.before.is_none_or(|b| row.seq < b) {
                    rows.push(row);
                }
            }
            if (got.len() as i64) < STEP {
                break;
            }
        }
        Ok(AuditPage {
            rows,
            total,
            all,
            actors,
        })
    }
}
