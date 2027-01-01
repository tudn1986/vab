use super::*;

impl Db {
    pub async fn ai_preview_add(
        &self,
        turn: i64,
        conv: i64,
        user: &UserId,
        kind: &str,
        payload: &Value,
    ) -> Result<i64, AppError> {
        let mut c = self.write_conn().await?;
        let r = sqlx::query(
            "INSERT INTO ai_preview (turn_id, conversation_id, user_id, kind, payload, created_at) VALUES (?1,?2,?3,?4,?5,?6)",
        )
        .bind(turn)
        .bind(conv)
        .bind(user.blob())
        .bind(kind)
        .bind(payload.to_string())
        .bind(t2s(now()))
        .execute(&mut *c)
        .await
        .map_err(db)?;
        Ok(r.last_insert_rowid())
    }

    pub async fn ai_preview(&self, id: i64) -> Result<AiPreviewRow, AppError> {
        let mut c = self.read().await?;
        let r = sqlx::query(
            "SELECT id, turn_id, conversation_id, user_id, kind, payload, status, created_at FROM ai_preview WHERE id = ?1",
        )
        .bind(id)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?
        .ok_or_else(|| AppError::not_found("bản xem trước"))?;
        Ok(AiPreviewRow {
            id: col(&r, "id")?,
            turn_id: col(&r, "turn_id")?,
            conversation_id: col(&r, "conversation_id")?,
            user_id: get_user_id(&r, "user_id")?,
            kind: col(&r, "kind")?,
            payload: json_col(&r, "payload")?,
            status: col(&r, "status")?,
            created_at: col(&r, "created_at")?,
        })
    }

    pub async fn ai_previews_of_turn(&self, turn: i64) -> Result<Vec<i64>, AppError> {
        let mut c = self.read().await?;
        let rows: Vec<(i64,)> =
            sqlx::query_as("SELECT id FROM ai_preview WHERE turn_id = ?1 ORDER BY id")
                .bind(turn)
                .fetch_all(&mut *c)
                .await
                .map_err(db)?;
        Ok(rows.into_iter().map(|(i,)| i).collect())
    }

    pub async fn ai_preview_claim(&self, id: i64, to: &str) -> Result<bool, AppError> {
        let mut c = self.write_conn().await?;
        let r = sqlx::query(
            "UPDATE ai_preview SET status = ?2, decided_at = ?3 WHERE id = ?1 AND status = 'open'",
        )
        .bind(id)
        .bind(to)
        .bind(t2s(now()))
        .execute(&mut *c)
        .await
        .map_err(db)?;
        Ok(r.rows_affected() == 1)
    }

    pub async fn ai_preview_reopen(&self, id: i64) -> Result<(), AppError> {
        let mut c = self.write_conn().await?;
        sqlx::query("UPDATE ai_preview SET status = 'open', decided_at = '' WHERE id = ?1")
            .bind(id)
            .execute(&mut *c)
            .await
            .map_err(db)?;
        Ok(())
    }

    pub async fn ai_draft_add(
        &self,
        preview: &AiPreviewRow,
        user: &UserId,
        d: &AiDraftNew,
    ) -> Result<i64, AppError> {
        let mut c = self.write_conn().await?;
        let r = sqlx::query(
            "INSERT INTO ai_draft (preview_id, kind, voucher_id, einvoice_id, label, amount, file_sha, skill, conversation_id, \
             user_id, created_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
        )
        .bind(preview.id)
        .bind(&d.kind)
        .bind(d.voucher_id.map(|v| v.blob()))
        .bind(d.einvoice_id)
        .bind(&d.label)
        .bind(d.amount)
        .bind(&d.file_sha)
        .bind(&d.skill)
        .bind(preview.conversation_id)
        .bind(user.blob())
        .bind(t2s(now()))
        .execute(&mut *c)
        .await
        .map_err(db)?;
        Ok(r.last_insert_rowid())
    }

    pub async fn ai_drafts(&self, limit: i64) -> Result<Vec<AiDraftRow>, AppError> {
        let mut c = self.read().await?;
        let rows = sqlx::query(crate::sqlsafe::sql(&[
            DRAFT_SELECT,
            " ORDER BY d.id DESC LIMIT ?1",
        ]))
        .bind(limit.clamp(1, 2000))
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        rows.iter().map(draft_row).collect()
    }

    pub async fn ai_drafts_by_sha(&self, sha: &str) -> Result<Vec<AiDraftRow>, AppError> {
        let mut c = self.read().await?;
        let rows = sqlx::query(crate::sqlsafe::sql(&[
            DRAFT_SELECT,
            " WHERE d.file_sha = ?1 ORDER BY d.id",
        ]))
        .bind(sha)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        rows.iter().map(draft_row).collect()
    }

    pub async fn ai_draft_of_voucher(&self, v: &VoucherId) -> Result<Option<AiDraftRow>, AppError> {
        let mut c = self.read().await?;
        let r = sqlx::query(crate::sqlsafe::sql(&[
            DRAFT_SELECT,
            " WHERE d.voucher_id = ?1 LIMIT 1",
        ]))
        .bind(v.blob())
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?;
        r.as_ref().map(draft_row).transpose()
    }

    pub async fn ai_similar_vouchers(
        &self,
        date: &str,
        amount: i64,
        memo: &str,
    ) -> Result<Vec<(String, String, String, String)>, AppError> {
        let mut c = self.read().await?;
        let rows = sqlx::query(
            "SELECT v.id, v.voucher_type, COALESCE(v.voucher_no, '') AS no, v.memo FROM voucher v \
             WHERE v.voucher_date = ?1 AND v.status <> 'cancelled' \
             AND (SELECT COALESCE(SUM(l.amount), 0) FROM voucher_line l WHERE l.voucher_id = v.id) = ?2 \
             AND (?3 = '' OR v.memo = ?3) LIMIT 5",
        )
        .bind(date)
        .bind(amount)
        .bind(memo)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        rows.iter()
            .map(|r| {
                let id: Vec<u8> = r.try_get("id").map_err(AppError::internal)?;
                Ok((
                    uuid_of(&id)?.to_string(),
                    col(r, "voucher_type")?,
                    col(r, "no")?,
                    col(r, "memo")?,
                ))
            })
            .collect()
    }
}
