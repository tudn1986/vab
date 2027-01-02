use crate::codec::*;
use crate::{Db, audit, db, in_tx};
use serde::Serialize;
use serde_json::{Value, json};
use sqlx::Row;
use sqlx::sqlite::SqliteRow;
use std::collections::BTreeMap;
use vab_app::AppError;
use vab_domain::permission::Actor;
use vab_domain::{UserId, VoucherId};

mod drafts;

fn bad(code: &'static str, msg: impl Into<String>) -> AppError {
    AppError::bad_request(code, msg)
}

fn without_secrets(url: &str) -> String {
    let url = url.split(['?', '#']).next().unwrap_or_default();
    let Some((scheme, rest)) = url.split_once("://") else {
        return url.to_owned();
    };
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let host = host.rsplit('@').next().unwrap_or_default();
    let slash = if rest.contains('/') { "/" } else { "" };
    format!("{scheme}://{host}{slash}{path}")
}

#[derive(Clone, Debug, Serialize)]
pub struct AiSetting {
    pub enabled: bool,
    pub provider: String,
    pub base_url: String,
    pub model: String,
    pub has_key: bool,
    pub monthly_token_quota: i64,
    pub max_drafts_per_turn: i64,
    pub mask_pii: bool,
    pub ai_role_grants: BTreeMap<String, u16>,
    pub updated_at: String,
}

#[derive(Clone, Debug, Default)]
pub struct AiSettingInput {
    pub enabled: bool,
    pub provider: String,
    pub base_url: String,
    pub model: String,
    pub api_key: Option<String>,
    pub monthly_token_quota: i64,
    pub max_drafts_per_turn: i64,
    pub mask_pii: bool,
    pub ai_role_grants: BTreeMap<String, u16>,
}

#[derive(Clone, Debug, Serialize)]
pub struct AiConversationRow {
    pub id: i64,
    pub title: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct AiMessageRow {
    pub id: i64,
    pub role: String,
    pub text: String,
    pub turn_id: Option<i64>,
    pub payload: Value,
    pub created_at: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct AiFileMeta {
    pub id: i64,
    pub conversation_id: Option<i64>,
    pub name: String,
    pub total: i64,
    pub received: i64,
    pub sha256: String,
    pub complete: bool,
    pub created_at: String,
}

#[derive(Clone, Debug)]
pub struct AiFile {
    pub meta: AiFileMeta,
    pub user_id: UserId,
    pub data: Vec<u8>,
}

#[derive(Clone, Debug, Serialize)]
pub struct AiTurnRow {
    pub id: i64,
    pub conversation_id: i64,
    pub username: String,
    pub status: String,
    pub request: String,
    pub skill: String,
    pub model: String,
    pub provider: String,
    pub tokens_in: i64,
    pub tokens_out: i64,
    pub error: String,
    pub started_at: String,
    pub finished_at: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct AiToolCallRow {
    pub seq: i64,
    pub tool: String,
    pub input: Value,
    pub ok: bool,
    pub summary: String,
}

#[derive(Clone, Debug, Default)]
pub struct AiTurnFinish {
    pub status: String,
    pub skill: String,
    pub model: String,
    pub provider: String,
    pub tokens_in: i64,
    pub tokens_out: i64,
    pub error: String,
    pub calls: Vec<(String, Value, bool, String)>,
}

#[derive(Clone, Debug, Serialize)]
pub struct AiPreviewRow {
    pub id: i64,
    pub turn_id: i64,
    pub conversation_id: i64,
    #[serde(skip)]
    pub user_id: UserId,
    pub kind: String,
    pub payload: Value,
    pub status: String,
    pub created_at: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct AiDraftRow {
    pub id: i64,
    pub preview_id: i64,
    pub kind: String,
    pub voucher_id: Option<String>,
    pub einvoice_id: Option<i64>,
    pub label: String,
    pub amount: i64,
    pub file_sha: String,
    pub skill: String,
    pub conversation_id: i64,
    pub username: String,
    pub created_at: String,
    pub voucher_status: String,
    pub voucher_type: String,
}

#[derive(Clone, Debug)]
pub struct AiDraftNew {
    pub kind: String,
    pub voucher_id: Option<VoucherId>,
    pub einvoice_id: Option<i64>,
    pub label: String,
    pub amount: i64,
    pub file_sha: String,
    pub skill: String,
}

fn json_col(row: &SqliteRow, c: &str) -> Result<Value, AppError> {
    let s: String = col(row, c)?;
    Ok(serde_json::from_str(&s).unwrap_or(Value::Null))
}

pub fn ai_memory_key_user(u: &UserId) -> String {
    format!("user:{}", hex::encode(u.blob()))
}

const DRAFT_SELECT: &str = "SELECT d.id, d.preview_id, d.kind, d.voucher_id, d.einvoice_id, d.label, d.amount, d.file_sha, \
     d.skill, d.conversation_id, d.created_at, COALESCE(u.username, '') AS username, COALESCE(v.status, '') AS vstatus, COALESCE(v.voucher_type, '') AS vtype \
     FROM ai_draft d LEFT JOIN app_user u ON u.id = d.user_id LEFT JOIN voucher v ON v.id = d.voucher_id";

fn draft_row(r: &SqliteRow) -> Result<AiDraftRow, AppError> {
    let vid: Option<Vec<u8>> = col(r, "voucher_id")?;
    Ok(AiDraftRow {
        id: col(r, "id")?,
        preview_id: col(r, "preview_id")?,
        kind: col(r, "kind")?,
        voucher_id: vid
            .map(|b| uuid_of(&b).map(|u| u.to_string()))
            .transpose()?,
        einvoice_id: col(r, "einvoice_id")?,
        label: col(r, "label")?,
        amount: col(r, "amount")?,
        file_sha: col(r, "file_sha")?,
        skill: col(r, "skill")?,
        conversation_id: col(r, "conversation_id")?,
        username: col(r, "username")?,
        created_at: col(r, "created_at")?,
        voucher_status: col(r, "vstatus")?,
        voucher_type: col(r, "vtype")?,
    })
}

const TURN_SELECT: &str = "SELECT t.id, t.conversation_id, COALESCE(u.username, '') AS username, t.status, t.request, t.skill, \
     t.model, t.provider, t.tokens_in, t.tokens_out, t.error, t.started_at, t.finished_at \
     FROM ai_turn t LEFT JOIN app_user u ON u.id = t.user_id";

fn turn_row(r: &SqliteRow) -> Result<AiTurnRow, AppError> {
    Ok(AiTurnRow {
        id: col(r, "id")?,
        conversation_id: col(r, "conversation_id")?,
        username: col(r, "username")?,
        status: col(r, "status")?,
        request: col(r, "request")?,
        skill: col(r, "skill")?,
        model: col(r, "model")?,
        provider: col(r, "provider")?,
        tokens_in: col(r, "tokens_in")?,
        tokens_out: col(r, "tokens_out")?,
        error: col(r, "error")?,
        started_at: col(r, "started_at")?,
        finished_at: col(r, "finished_at")?,
    })
}

fn file_meta(r: &SqliteRow) -> Result<AiFileMeta, AppError> {
    Ok(AiFileMeta {
        id: col(r, "id")?,
        conversation_id: col(r, "conversation_id")?,
        name: col(r, "name")?,
        total: col(r, "total")?,
        received: col(r, "received")?,
        sha256: col(r, "sha256")?,
        complete: col::<i64>(r, "complete")? == 1,
        created_at: col(r, "created_at")?,
    })
}

impl Db {
    pub async fn ai_setting_with_key(&self) -> Result<(AiSetting, String), AppError> {
        let mut c = self.read().await?;
        let r = sqlx::query("SELECT * FROM ai_setting WHERE id = 1")
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
        let key: String = col(&r, "api_key")?;
        let grants: String = col(&r, "ai_role_grants")?;
        Ok((
            AiSetting {
                enabled: col::<i64>(&r, "enabled")? == 1,
                provider: col(&r, "provider")?,
                base_url: col(&r, "base_url")?,
                model: col(&r, "model")?,
                has_key: !key.is_empty(),
                monthly_token_quota: col(&r, "monthly_token_quota")?,
                max_drafts_per_turn: col(&r, "max_drafts_per_turn")?,
                mask_pii: col::<i64>(&r, "mask_pii")? == 1,
                ai_role_grants: serde_json::from_str(&grants).unwrap_or_default(),
                updated_at: col(&r, "updated_at")?,
            },
            key,
        ))
    }

    pub async fn ai_setting(&self) -> Result<AiSetting, AppError> {
        Ok(self.ai_setting_with_key().await?.0)
    }

    pub async fn ai_clear_legacy_key(&self) -> Result<(), AppError> {
        let mut c = self.writer.acquire().await.map_err(db)?;
        sqlx::query("PRAGMA secure_delete = ON")
            .execute(&mut *c)
            .await
            .map_err(db)?;
        let r = sqlx::query("UPDATE ai_setting SET api_key = '' WHERE id = 1 AND api_key <> ''")
            .execute(&mut *c)
            .await
            .map_err(db);
        let _ = sqlx::query("PRAGMA secure_delete = OFF")
            .execute(&mut *c)
            .await;
        r?;
        sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
            .execute(&mut *c)
            .await
            .map_err(db)?;
        Ok(())
    }

    pub async fn ai_set_setting(
        &self,
        actor: &Actor,
        s: &AiSettingInput,
    ) -> Result<AiSetting, AppError> {
        if !["anthropic", "openai", "local"].contains(&s.provider.as_str()) {
            return Err(bad(
                "ai_provider",
                "Nhà cung cấp phải là anthropic, openai hoặc local.",
            ));
        }
        let url = s.base_url.trim();
        if !url.is_empty() && !(url.starts_with("https://") || url.starts_with("http://")) {
            return Err(bad(
                "ai_url",
                "Địa chỉ máy chủ mô hình phải bắt đầu bằng https:// hoặc http://.",
            ));
        }
        if !(1..=200).contains(&s.max_drafts_per_turn) || s.monthly_token_quota < 0 {
            return Err(bad(
                "ai_limits",
                "Hạn mức không hợp lệ (số chứng từ mỗi lượt từ 1 đến 200).",
            ));
        }
        for k in s.ai_role_grants.keys() {
            vab_domain::permission::Function::parse(k).map_err(AppError::from)?;
        }
        let grants = serde_json::to_string(&s.ai_role_grants).map_err(AppError::internal)?;
        let stamp = t2s(now());
        in_tx!(self, |tx| {
            let c = tx.c();
            let old = sqlx::query("SELECT * FROM ai_setting WHERE id = 1")
                .fetch_one(&mut *c)
                .await
                .map_err(db)?;
            let old_grants: Value =
                serde_json::from_str(&col::<String>(&old, "ai_role_grants")?).unwrap_or_default();
            let before = json!({
                "enabled": col::<i64>(&old, "enabled")? == 1,
                "provider": col::<String>(&old, "provider")?,
                "base_url": without_secrets(&col::<String>(&old, "base_url")?),
                "model": col::<String>(&old, "model")?,
                "monthly_token_quota": col::<i64>(&old, "monthly_token_quota")?,
                "max_drafts_per_turn": col::<i64>(&old, "max_drafts_per_turn")?,
                "mask_pii": col::<i64>(&old, "mask_pii")? == 1,
                "ai_role_grants": old_grants,
                "api_key": null,
            });
            sqlx::query(
                "UPDATE ai_setting SET enabled = ?1, provider = ?2, base_url = ?3, model = ?4, monthly_token_quota = ?5, \
                 max_drafts_per_turn = ?6, mask_pii = ?7, ai_role_grants = ?8, updated_by = ?9, updated_at = ?10 WHERE id = 1",
            )
            .bind(i64::from(s.enabled))
            .bind(&s.provider)
            .bind(url)
            .bind(s.model.trim())
            .bind(s.monthly_token_quota)
            .bind(s.max_drafts_per_turn)
            .bind(i64::from(s.mask_pii))
            .bind(&grants)
            .bind(actor.user_id.blob())
            .bind(&stamp)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            let key = match &s.api_key {
                None => Value::Null,
                Some(k) if k.is_empty() => json!("xóa"),
                Some(_) => json!("đặt mới"),
            };
            let after = json!({
                "enabled": s.enabled, "provider": s.provider, "base_url": without_secrets(url),
                "model": s.model.trim(), "monthly_token_quota": s.monthly_token_quota,
                "max_drafts_per_turn": s.max_drafts_per_turn, "mask_pii": s.mask_pii,
                "ai_role_grants": s.ai_role_grants, "api_key": key,
            });
            let event = "ai_setting_saved";
            audit::append_change(c, &actor.username, event, "", &before, &after).await?;
            Ok(())
        })?;
        self.ai_setting().await
    }

    pub async fn ai_tokens_in_month(&self, month: &str) -> Result<i64, AppError> {
        let mut c = self.read().await?;
        let (n,): (i64,) = sqlx::query_as(
            "SELECT COALESCE(SUM(tokens_in + tokens_out), 0) FROM ai_turn WHERE substr(started_at, 1, 7) = ?1",
        )
        .bind(month)
        .fetch_one(&mut *c)
        .await
        .map_err(db)?;
        Ok(n)
    }

    pub async fn ai_memory(&self, key: &str) -> Result<(String, String), AppError> {
        let mut c = self.read().await?;
        let r: Option<(String, String)> =
            sqlx::query_as("SELECT text, updated_at FROM ai_memory WHERE key = ?1")
                .bind(key)
                .fetch_optional(&mut *c)
                .await
                .map_err(db)?;
        Ok(r.unwrap_or_default())
    }

    pub async fn ai_set_memory(
        &self,
        actor: &Actor,
        key: &str,
        text: &str,
    ) -> Result<(), AppError> {
        if text.chars().count() > 4000 {
            return Err(bad("ai_memory", "Ghi nhớ tối đa 4000 ký tự."));
        }
        let mut c = self.write_conn().await?;
        sqlx::query(
            "INSERT INTO ai_memory (key, text, updated_by, updated_at) VALUES (?1, ?2, ?3, ?4) \
             ON CONFLICT (key) DO UPDATE SET text = excluded.text, updated_by = excluded.updated_by, updated_at = excluded.updated_at",
        )
        .bind(key)
        .bind(text.trim())
        .bind(actor.user_id.blob())
        .bind(t2s(now()))
        .execute(&mut *c)
        .await
        .map_err(db)?;
        Ok(())
    }

    pub async fn ai_conv_create(&self, user: &UserId, title: &str) -> Result<i64, AppError> {
        let stamp = t2s(now());
        let mut c = self.write_conn().await?;
        let r = sqlx::query(
            "INSERT INTO ai_conversation (user_id, title, created_at, updated_at) VALUES (?1, ?2, ?3, ?3)",
        )
        .bind(user.blob())
        .bind(title.chars().take(120).collect::<String>())
        .bind(&stamp)
        .execute(&mut *c)
        .await
        .map_err(db)?;
        Ok(r.last_insert_rowid())
    }

    pub async fn ai_conv_list(&self, user: &UserId) -> Result<Vec<AiConversationRow>, AppError> {
        let mut c = self.read().await?;
        let rows = sqlx::query(
            "SELECT id, title, created_at, updated_at FROM ai_conversation WHERE user_id = ?1 ORDER BY updated_at DESC LIMIT 200",
        )
        .bind(user.blob())
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        rows.iter()
            .map(|r| {
                Ok(AiConversationRow {
                    id: col(r, "id")?,
                    title: col(r, "title")?,
                    created_at: col(r, "created_at")?,
                    updated_at: col(r, "updated_at")?,
                })
            })
            .collect()
    }

    pub async fn ai_conv_owner(&self, id: i64) -> Result<UserId, AppError> {
        let mut c = self.read().await?;
        let r = sqlx::query("SELECT user_id FROM ai_conversation WHERE id = ?1")
            .bind(id)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?
            .ok_or_else(|| AppError::not_found("cuộc trò chuyện"))?;
        get_user_id(&r, "user_id")
    }

    pub async fn ai_conv_set_title(&self, id: i64, title: &str) -> Result<(), AppError> {
        let mut c = self.write_conn().await?;
        sqlx::query("UPDATE ai_conversation SET title = ?2 WHERE id = ?1")
            .bind(id)
            .bind(title.trim().chars().take(120).collect::<String>())
            .execute(&mut *c)
            .await
            .map_err(db)?;
        Ok(())
    }

    pub async fn ai_conv_delete(&self, id: i64) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            for q in [
                "DELETE FROM ai_tool_call WHERE turn_id IN (SELECT id FROM ai_turn WHERE conversation_id = ?1)",
                "DELETE FROM ai_preview WHERE conversation_id = ?1",
                "DELETE FROM ai_turn WHERE conversation_id = ?1",
                "DELETE FROM ai_message WHERE conversation_id = ?1",
                "DELETE FROM ai_file WHERE conversation_id = ?1",
                "DELETE FROM ai_conversation WHERE id = ?1",
            ] {
                sqlx::query(q).bind(id).execute(&mut *c).await.map_err(db)?;
            }
            Ok(())
        })
    }

    pub async fn ai_purge_before(&self, cutoff: &str) -> Result<usize, AppError> {
        let ids: Vec<(i64,)> = {
            let mut c = self.read().await?;
            sqlx::query_as("SELECT id FROM ai_conversation WHERE updated_at < ?1")
                .bind(cutoff)
                .fetch_all(&mut *c)
                .await
                .map_err(db)?
        };
        for (id,) in &ids {
            self.ai_conv_delete(*id).await?;
        }
        Ok(ids.len())
    }

    pub async fn ai_messages(&self, conv: i64) -> Result<Vec<AiMessageRow>, AppError> {
        let mut c = self.read().await?;
        let rows = sqlx::query(
            "SELECT id, role, text, turn_id, payload, created_at FROM ai_message WHERE conversation_id = ?1 ORDER BY id",
        )
        .bind(conv)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        rows.iter()
            .map(|r| {
                Ok(AiMessageRow {
                    id: col(r, "id")?,
                    role: col(r, "role")?,
                    text: col(r, "text")?,
                    turn_id: col(r, "turn_id")?,
                    payload: json_col(r, "payload")?,
                    created_at: col(r, "created_at")?,
                })
            })
            .collect()
    }

    pub async fn ai_message_add(
        &self,
        conv: i64,
        role: &str,
        text: &str,
        turn_id: Option<i64>,
        payload: &Value,
    ) -> Result<i64, AppError> {
        let stamp = t2s(now());
        in_tx!(self, |tx| {
            let c = tx.c();
            let r = sqlx::query(
                "INSERT INTO ai_message (conversation_id, role, text, turn_id, payload, created_at) VALUES (?1,?2,?3,?4,?5,?6)",
            )
            .bind(conv)
            .bind(role)
            .bind(text)
            .bind(turn_id)
            .bind(payload.to_string())
            .bind(&stamp)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            sqlx::query("UPDATE ai_conversation SET updated_at = ?2 WHERE id = ?1")
                .bind(conv)
                .bind(&stamp)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            Ok(r.last_insert_rowid())
        })
    }

    pub async fn ai_file_create(
        &self,
        user: &UserId,
        conv: Option<i64>,
        name: &str,
        total: i64,
    ) -> Result<i64, AppError> {
        if !(1..=20 * 1024 * 1024).contains(&total) {
            return Err(bad("ai_file_size", "Tệp phải từ 1 byte đến 20 MB."));
        }
        let name: String = name
            .chars()
            .filter(|c| !c.is_control() && !matches!(c, '/' | '\\'))
            .take(200)
            .collect();
        if name.trim().is_empty() {
            return Err(bad("ai_file_name", "Thiếu tên tệp."));
        }
        let mut c = self.write_conn().await?;
        let r = sqlx::query(
            "INSERT INTO ai_file (conversation_id, user_id, name, total, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
        )
        .bind(conv)
        .bind(user.blob())
        .bind(name.trim())
        .bind(total)
        .bind(t2s(now()))
        .execute(&mut *c)
        .await
        .map_err(db)?;
        Ok(r.last_insert_rowid())
    }

    pub async fn ai_file_append(
        &self,
        id: i64,
        user: &UserId,
        chunk: &[u8],
    ) -> Result<AiFileMeta, AppError> {
        use sha2::{Digest, Sha256};
        in_tx!(self, |tx| {
            let c = tx.c();
            let r = sqlx::query("SELECT user_id, total, length(data) AS received, complete FROM ai_file WHERE id = ?1")
                .bind(id)
                .fetch_optional(&mut *c)
                .await
                .map_err(db)?
                .ok_or_else(|| AppError::not_found("tệp đính kèm"))?;
            if get_user_id(&r, "user_id")? != *user {
                return Err(AppError::forbidden());
            }
            let total: i64 = col(&r, "total")?;
            let received: i64 = col(&r, "received")?;
            if col::<i64>(&r, "complete")? == 1 || received + chunk.len() as i64 > total {
                return Err(bad(
                    "ai_file_size",
                    "Đoạn tệp vượt quá kích thước đã khai báo.",
                ));
            }
            let (mut data,): (Vec<u8>,) = sqlx::query_as("SELECT data FROM ai_file WHERE id = ?1")
                .bind(id)
                .fetch_one(&mut *c)
                .await
                .map_err(db)?;
            data.extend_from_slice(chunk);
            sqlx::query("UPDATE ai_file SET data = ?2 WHERE id = ?1")
                .bind(id)
                .bind(&data)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            if received + chunk.len() as i64 == total {
                sqlx::query("UPDATE ai_file SET sha256 = ?2, complete = 1 WHERE id = ?1")
                    .bind(id)
                    .bind(hex::encode(Sha256::digest(&data)))
                    .execute(&mut *c)
                    .await
                    .map_err(db)?;
            }
            Ok(())
        })?;
        Ok(self.ai_file(id).await?.meta)
    }

    pub async fn ai_file(&self, id: i64) -> Result<AiFile, AppError> {
        let mut c = self.read().await?;
        let r = sqlx::query(
            "SELECT id, conversation_id, user_id, name, total, length(data) AS received, sha256, complete, created_at, data \
             FROM ai_file WHERE id = ?1",
        )
        .bind(id)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?
        .ok_or_else(|| AppError::not_found("tệp đính kèm"))?;
        Ok(AiFile {
            meta: file_meta(&r)?,
            user_id: get_user_id(&r, "user_id")?,
            data: col(&r, "data")?,
        })
    }

    pub async fn ai_files_of(&self, conv: i64) -> Result<Vec<AiFileMeta>, AppError> {
        let mut c = self.read().await?;
        let rows = sqlx::query(
            "SELECT id, conversation_id, name, total, length(data) AS received, sha256, complete, created_at \
             FROM ai_file WHERE conversation_id = ?1 ORDER BY id",
        )
        .bind(conv)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        rows.iter().map(file_meta).collect()
    }

    pub async fn ai_file_attach(&self, id: i64, conv: i64) -> Result<(), AppError> {
        let mut c = self.write_conn().await?;
        sqlx::query(
            "UPDATE ai_file SET conversation_id = ?2 WHERE id = ?1 AND conversation_id IS NULL",
        )
        .bind(id)
        .bind(conv)
        .execute(&mut *c)
        .await
        .map_err(db)?;
        Ok(())
    }

    pub async fn ai_turn_start(
        &self,
        conv: i64,
        user: &UserId,
        request: &str,
    ) -> Result<i64, AppError> {
        let mut c = self.write_conn().await?;
        let r = sqlx::query(
            "INSERT INTO ai_turn (conversation_id, user_id, status, request, started_at) VALUES (?1, ?2, 'running', ?3, ?4)",
        )
        .bind(conv)
        .bind(user.blob())
        .bind(request.chars().take(2000).collect::<String>())
        .bind(t2s(now()))
        .execute(&mut *c)
        .await
        .map_err(db)?;
        Ok(r.last_insert_rowid())
    }

    pub async fn ai_turn_running(&self, conv: i64) -> Result<bool, AppError> {
        let mut c = self.read().await?;
        let (n,): (i64,) = sqlx::query_as(
            "SELECT COUNT(*) FROM ai_turn WHERE conversation_id = ?1 AND status = 'running'",
        )
        .bind(conv)
        .fetch_one(&mut *c)
        .await
        .map_err(db)?;
        Ok(n > 0)
    }

    pub async fn ai_turn_finish(&self, id: i64, f: &AiTurnFinish) -> Result<(), AppError> {
        let stamp = t2s(now());
        in_tx!(self, |tx| {
            let c = tx.c();
            sqlx::query(
                "UPDATE ai_turn SET status = ?2, skill = ?3, model = ?4, provider = ?5, tokens_in = ?6, tokens_out = ?7, \
                 error = ?8, finished_at = ?9 WHERE id = ?1",
            )
            .bind(id)
            .bind(&f.status)
            .bind(&f.skill)
            .bind(&f.model)
            .bind(&f.provider)
            .bind(f.tokens_in)
            .bind(f.tokens_out)
            .bind(&f.error)
            .bind(&stamp)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            for (i, (tool, input, ok, summary)) in f.calls.iter().enumerate() {
                sqlx::query(
                    "INSERT INTO ai_tool_call (turn_id, seq, tool, input, ok, summary) VALUES (?1,?2,?3,?4,?5,?6)",
                )
                .bind(id)
                .bind(i as i64 + 1)
                .bind(tool)
                .bind(input.to_string())
                .bind(i64::from(*ok))
                .bind(summary)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            }
            Ok(())
        })
    }

    pub async fn ai_turns_abandon(&self) -> Result<(), AppError> {
        let mut c = self.write_conn().await?;
        sqlx::query(
            "UPDATE ai_turn SET status = 'error', error = 'Máy chủ khởi động lại khi lượt đang chạy.' WHERE status = 'running'",
        )
        .execute(&mut *c)
        .await
        .map_err(db)?;
        Ok(())
    }

    pub async fn ai_turn(&self, id: i64) -> Result<AiTurnRow, AppError> {
        let mut c = self.read().await?;
        let r = sqlx::query(crate::sqlsafe::sql(&[TURN_SELECT, " WHERE t.id = ?1"]))
            .bind(id)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?
            .ok_or_else(|| AppError::not_found("lượt hỏi"))?;
        turn_row(&r)
    }

    pub async fn ai_turns(&self, limit: i64) -> Result<Vec<AiTurnRow>, AppError> {
        let mut c = self.read().await?;
        let rows = sqlx::query(crate::sqlsafe::sql(&[
            TURN_SELECT,
            " ORDER BY t.id DESC LIMIT ?1",
        ]))
        .bind(limit.clamp(1, 1000))
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        rows.iter().map(turn_row).collect()
    }

    pub async fn ai_tool_calls(&self, turn: i64) -> Result<Vec<AiToolCallRow>, AppError> {
        let mut c = self.read().await?;
        let rows = sqlx::query("SELECT seq, tool, input, ok, summary FROM ai_tool_call WHERE turn_id = ?1 ORDER BY seq")
            .bind(turn)
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
        rows.iter()
            .map(|r| {
                Ok(AiToolCallRow {
                    seq: col(r, "seq")?,
                    tool: col(r, "tool")?,
                    input: json_col(r, "input")?,
                    ok: col::<i64>(r, "ok")? == 1,
                    summary: col(r, "summary")?,
                })
            })
            .collect()
    }
}
