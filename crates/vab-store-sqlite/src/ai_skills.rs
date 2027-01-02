use crate::codec::*;
use crate::{Db, audit, db, in_tx};
use serde::Serialize;
use sqlx::sqlite::SqliteRow;
use std::collections::BTreeMap;
use vab_app::AppError;
use vab_domain::permission::Actor;

#[derive(Clone, Debug, Serialize)]
pub struct AiSkillRow {
    pub id: i64,
    pub name: String,
    pub version: String,
    pub scope: String,
    pub owner_key: String,
    pub owner: String,
    pub plugin_id: Option<i64>,
    pub plugin: String,
    pub status: String,
    pub description: String,
    pub allowed_tools: Vec<String>,
    pub created_by: String,
    pub created_at: String,
    pub updated_at: String,
    pub approved_by: String,
    pub approved_at: String,
}

#[derive(Clone, Debug, Default)]
pub struct AiSkillNew {
    pub name: String,
    pub version: String,
    pub scope: String,
    pub owner_key: String,
    pub plugin_id: Option<i64>,
    pub status: String,
    pub description: String,
    pub allowed_tools: Vec<String>,
    pub skill_md: String,
    pub files: BTreeMap<String, Vec<u8>>,
}

#[derive(Clone, Debug, Serialize)]
pub struct AiPluginRow {
    pub id: i64,
    pub name: String,
    pub version: String,
    pub scope: String,
    pub status: String,
    pub description: String,
    pub readme: String,
    pub manifest: serde_json::Value,
    pub installed_by: String,
    pub installed_at: String,
    pub approved_by: String,
    pub approved_at: String,
    pub skills: i64,
}

const SKILL_SELECT: &str = "SELECT s.id, s.name, s.version, s.scope, s.owner_key, s.plugin_id, COALESCE(p.name, '') AS plugin, \
     s.status, s.description, s.allowed_tools, s.created_at, s.updated_at, s.approved_at, \
     COALESCE(cu.username, '') AS created_by, COALESCE(au.username, '') AS approved_by, COALESCE(ou.username, '') AS owner \
     FROM ai_skill s LEFT JOIN ai_plugin p ON p.id = s.plugin_id LEFT JOIN app_user cu ON cu.id = s.created_by \
     LEFT JOIN app_user au ON au.id = s.approved_by LEFT JOIN app_user ou ON lower(hex(ou.id)) = s.owner_key";

fn skill_row(r: &SqliteRow) -> Result<AiSkillRow, AppError> {
    let tools: String = col(r, "allowed_tools")?;
    Ok(AiSkillRow {
        id: col(r, "id")?,
        name: col(r, "name")?,
        version: col(r, "version")?,
        scope: col(r, "scope")?,
        owner_key: col(r, "owner_key")?,
        owner: col(r, "owner")?,
        plugin_id: col(r, "plugin_id")?,
        plugin: col(r, "plugin")?,
        status: col(r, "status")?,
        description: col(r, "description")?,
        allowed_tools: serde_json::from_str(&tools).unwrap_or_default(),
        created_by: col(r, "created_by")?,
        created_at: col(r, "created_at")?,
        updated_at: col(r, "updated_at")?,
        approved_by: col(r, "approved_by")?,
        approved_at: col(r, "approved_at")?,
    })
}

const PLUGIN_SELECT: &str = "SELECT p.id, p.name, p.version, p.scope, p.status, p.description, p.readme, p.manifest, \
     p.installed_at, p.approved_at, COALESCE(iu.username, '') AS installed_by, COALESCE(au.username, '') AS approved_by, \
     (SELECT COUNT(*) FROM ai_skill s WHERE s.plugin_id = p.id) AS skills \
     FROM ai_plugin p LEFT JOIN app_user iu ON iu.id = p.installed_by LEFT JOIN app_user au ON au.id = p.approved_by";

fn plugin_row(r: &SqliteRow) -> Result<AiPluginRow, AppError> {
    let m: String = col(r, "manifest")?;
    Ok(AiPluginRow {
        id: col(r, "id")?,
        name: col(r, "name")?,
        version: col(r, "version")?,
        scope: col(r, "scope")?,
        status: col(r, "status")?,
        description: col(r, "description")?,
        readme: col(r, "readme")?,
        manifest: serde_json::from_str(&m).unwrap_or_default(),
        installed_by: col(r, "installed_by")?,
        installed_at: col(r, "installed_at")?,
        approved_by: col(r, "approved_by")?,
        approved_at: col(r, "approved_at")?,
        skills: col(r, "skills")?,
    })
}

async fn insert_skill(
    c: &mut sqlx::SqliteConnection,
    actor_blob: Option<Vec<u8>>,
    s: &AiSkillNew,
    stamp: &str,
) -> Result<i64, AppError> {
    let tools = serde_json::to_string(&s.allowed_tools).map_err(AppError::internal)?;
    let active = s.status == "active";
    let r = sqlx::query(
        "INSERT INTO ai_skill (name, version, scope, owner_key, plugin_id, status, description, allowed_tools, skill_md, \
         created_by, created_at, updated_at, approved_by, approved_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?11,?12,?13)",
    )
    .bind(&s.name)
    .bind(&s.version)
    .bind(&s.scope)
    .bind(&s.owner_key)
    .bind(s.plugin_id)
    .bind(&s.status)
    .bind(&s.description)
    .bind(tools)
    .bind(&s.skill_md)
    .bind(actor_blob.clone())
    .bind(stamp)
    .bind(if active { actor_blob } else { None })
    .bind(if active { stamp } else { "" })
    .execute(&mut *c)
    .await
    .map_err(|e| {
        if e.to_string().contains("UNIQUE") {
            AppError::conflict(
                "ai_skill_version_taken",
                format!("Đã có kỹ năng {} phiên bản {} trong phạm vi này: tăng phiên bản.", s.name, s.version),
            )
        } else {
            db(e)
        }
    })?;
    let id = r.last_insert_rowid();
    for (p, b) in &s.files {
        sqlx::query("INSERT INTO ai_skill_file (skill_id, path, data) VALUES (?1, ?2, ?3)")
            .bind(id)
            .bind(p)
            .bind(b)
            .execute(&mut *c)
            .await
            .map_err(db)?;
    }
    if active {
        retire_others(c, id).await?;
    }
    Ok(id)
}

async fn retire_others(c: &mut sqlx::SqliteConnection, id: i64) -> Result<(), AppError> {
    sqlx::query(
        "UPDATE ai_skill SET status = 'retired' WHERE status = 'active' AND id <> ?1 AND (scope, owner_key, name) = \
         (SELECT scope, owner_key, name FROM ai_skill WHERE id = ?1)",
    )
    .bind(id)
    .execute(&mut *c)
    .await
    .map_err(db)?;
    Ok(())
}

impl Db {
    pub async fn ai_skills(&self) -> Result<Vec<AiSkillRow>, AppError> {
        let mut c = self.read().await?;
        let rows = sqlx::query(crate::sqlsafe::sql(&[
            SKILL_SELECT,
            " ORDER BY s.scope, s.name, s.id DESC",
        ]))
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        rows.iter().map(skill_row).collect()
    }

    pub async fn ai_skill(
        &self,
        id: i64,
    ) -> Result<(AiSkillRow, String, BTreeMap<String, Vec<u8>>), AppError> {
        let mut c = self.read().await?;
        let r = sqlx::query(crate::sqlsafe::sql(&[SKILL_SELECT, " WHERE s.id = ?1"]))
            .bind(id)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?
            .ok_or_else(|| AppError::not_found("kỹ năng"))?;
        let (md,): (String,) = sqlx::query_as("SELECT skill_md FROM ai_skill WHERE id = ?1")
            .bind(id)
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
        let files: Vec<(String, Vec<u8>)> = sqlx::query_as(
            "SELECT path, data FROM ai_skill_file WHERE skill_id = ?1 ORDER BY path",
        )
        .bind(id)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        Ok((skill_row(&r)?, md, files.into_iter().collect()))
    }

    pub async fn ai_skill_insert(&self, actor: &Actor, s: &AiSkillNew) -> Result<i64, AppError> {
        let stamp = t2s(now());
        in_tx!(self, |tx| {
            let c = tx.c();
            let id = insert_skill(c, Some(actor.user_id.blob()), s, &stamp).await?;
            audit::append(
                c,
                &actor.username,
                "ai_skill_created",
                &id.to_string(),
                &format!("{}@{} ({}, {})", s.name, s.version, s.scope, s.status),
            )
            .await?;
            Ok(id)
        })
    }

    pub async fn ai_skill_update(
        &self,
        actor: &Actor,
        id: i64,
        s: &AiSkillNew,
    ) -> Result<(), AppError> {
        let tools = serde_json::to_string(&s.allowed_tools).map_err(AppError::internal)?;
        let stamp = t2s(now());
        in_tx!(self, |tx| {
            let c = tx.c();
            let r = sqlx::query(
                "UPDATE ai_skill SET name = ?2, version = ?3, description = ?4, allowed_tools = ?5, skill_md = ?6, updated_at = ?7 \
                 WHERE id = ?1 AND status IN ('draft', 'testing')",
            )
            .bind(id)
            .bind(&s.name)
            .bind(&s.version)
            .bind(&s.description)
            .bind(tools)
            .bind(&s.skill_md)
            .bind(&stamp)
            .execute(&mut *c)
            .await
            .map_err(|e| {
                if e.to_string().contains("UNIQUE") {
                    AppError::conflict("ai_skill_version_taken", "Đã có phiên bản này: đổi phiên bản.")
                } else {
                    db(e)
                }
            })?;
            if r.rows_affected() == 0 {
                return Err(AppError::conflict(
                    "ai_skill_locked",
                    "Chỉ sửa được kỹ năng đang Soạn hoặc Chạy thử; bản đã gửi duyệt hoặc đang dùng thì tạo phiên bản mới.",
                ));
            }
            sqlx::query("DELETE FROM ai_skill_file WHERE skill_id = ?1")
                .bind(id)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            for (p, b) in &s.files {
                sqlx::query("INSERT INTO ai_skill_file (skill_id, path, data) VALUES (?1, ?2, ?3)")
                    .bind(id)
                    .bind(p)
                    .bind(b)
                    .execute(&mut *c)
                    .await
                    .map_err(db)?;
            }
            audit::append(
                c,
                &actor.username,
                "ai_skill_edited",
                &id.to_string(),
                &format!("{}@{}", s.name, s.version),
            )
            .await?;
            Ok(())
        })
    }

    pub async fn ai_skill_set_status(
        &self,
        actor: &Actor,
        id: i64,
        from: &[&str],
        to: &str,
    ) -> Result<(), AppError> {
        let stamp = t2s(now());
        in_tx!(self, |tx| {
            let c = tx.c();
            let (cur,): (String,) = sqlx::query_as("SELECT status FROM ai_skill WHERE id = ?1")
                .bind(id)
                .fetch_optional(&mut *c)
                .await
                .map_err(db)?
                .ok_or_else(|| AppError::not_found("kỹ năng"))?;
            if !from.contains(&cur.as_str()) {
                return Err(AppError::conflict(
                    "ai_skill_status",
                    format!("Kỹ năng đang ở trạng thái {cur}, không chuyển sang {to} được."),
                ));
            }
            let blob = actor.user_id.blob();
            sqlx::query("UPDATE ai_skill SET status = ?2, updated_at = ?3 WHERE id = ?1")
                .bind(id)
                .bind(to)
                .bind(&stamp)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            if to == "pending" {
                sqlx::query("UPDATE ai_skill SET submitted_by = ?2 WHERE id = ?1")
                    .bind(id)
                    .bind(&blob)
                    .execute(&mut *c)
                    .await
                    .map_err(db)?;
            }
            if to == "active" {
                sqlx::query("UPDATE ai_skill SET approved_by = ?2, approved_at = ?3 WHERE id = ?1")
                    .bind(id)
                    .bind(&blob)
                    .bind(&stamp)
                    .execute(&mut *c)
                    .await
                    .map_err(db)?;
                retire_others(c, id).await?;
            }
            audit::append(
                c,
                &actor.username,
                "ai_skill_status",
                &id.to_string(),
                &format!("{cur} → {to}"),
            )
            .await?;
            Ok(())
        })
    }

    pub async fn ai_skill_delete(&self, actor: &Actor, id: i64) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            sqlx::query("DELETE FROM ai_skill_file WHERE skill_id = ?1 AND skill_id IN (SELECT id FROM ai_skill WHERE status IN ('draft', 'testing'))")
                .bind(id)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            let r = sqlx::query(
                "DELETE FROM ai_skill WHERE id = ?1 AND status IN ('draft', 'testing')",
            )
            .bind(id)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            if r.rows_affected() == 0 {
                return Err(AppError::conflict(
                    "ai_skill_locked",
                    "Chỉ xóa được kỹ năng đang Soạn hoặc Chạy thử; kỹ năng đã dùng thì chuyển Ngừng dùng.",
                ));
            }
            audit::append(c, &actor.username, "ai_skill_deleted", &id.to_string(), "").await?;
            Ok(())
        })
    }

    pub async fn ai_plugins(&self) -> Result<Vec<AiPluginRow>, AppError> {
        let mut c = self.read().await?;
        let rows = sqlx::query(crate::sqlsafe::sql(&[
            PLUGIN_SELECT,
            " ORDER BY p.scope DESC, p.name",
        ]))
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        rows.iter().map(plugin_row).collect()
    }

    pub async fn ai_plugin(&self, id: i64) -> Result<AiPluginRow, AppError> {
        let mut c = self.read().await?;
        let r = sqlx::query(crate::sqlsafe::sql(&[PLUGIN_SELECT, " WHERE p.id = ?1"]))
            .bind(id)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?
            .ok_or_else(|| AppError::not_found("plugin"))?;
        plugin_row(&r)
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn ai_plugin_install(
        &self,
        actor: Option<&Actor>,
        name: &str,
        version: &str,
        scope: &str,
        status: &str,
        description: &str,
        readme: &str,
        manifest: &serde_json::Value,
        skills: &[AiSkillNew],
    ) -> Result<i64, AppError> {
        let stamp = t2s(now());
        let blob = actor.map(|a| a.user_id.blob());
        let who = actor.map_or("hệ thống".to_owned(), |a| a.username.clone());
        in_tx!(self, |tx| {
            let c = tx.c();
            let old: Option<(i64, String)> =
                sqlx::query_as("SELECT id, version FROM ai_plugin WHERE name = ?1")
                    .bind(name)
                    .fetch_optional(&mut *c)
                    .await
                    .map_err(db)?;
            let id = if let Some((id, _)) = old {
                sqlx::query("UPDATE ai_skill SET status = 'retired' WHERE plugin_id = ?1 AND status <> 'retired'")
                    .bind(id)
                    .execute(&mut *c)
                    .await
                    .map_err(db)?;
                sqlx::query(
                    "UPDATE ai_plugin SET version = ?2, scope = ?3, status = ?4, description = ?5, readme = ?6, manifest = ?7, \
                     installed_by = ?8, installed_at = ?9, approved_by = NULL, approved_at = '' WHERE id = ?1",
                )
                .bind(id)
                .bind(version)
                .bind(scope)
                .bind(status)
                .bind(description)
                .bind(readme)
                .bind(manifest.to_string())
                .bind(blob.clone())
                .bind(&stamp)
                .execute(&mut *c)
                .await
                .map_err(db)?;
                id
            } else {
                sqlx::query(
                    "INSERT INTO ai_plugin (name, version, scope, status, description, readme, manifest, installed_by, installed_at) \
                     VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
                )
                .bind(name)
                .bind(version)
                .bind(scope)
                .bind(status)
                .bind(description)
                .bind(readme)
                .bind(manifest.to_string())
                .bind(blob.clone())
                .bind(&stamp)
                .execute(&mut *c)
                .await
                .map_err(db)?
                .last_insert_rowid()
            };
            if status == "active" {
                sqlx::query(
                    "UPDATE ai_plugin SET approved_by = ?2, approved_at = ?3 WHERE id = ?1",
                )
                .bind(id)
                .bind(blob.clone())
                .bind(&stamp)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            }
            for s in skills {
                sqlx::query(
                    "DELETE FROM ai_skill_file WHERE skill_id IN (SELECT id FROM ai_skill WHERE plugin_id = ?1 AND name = ?2 AND version = ?3)",
                )
                .bind(id)
                .bind(&s.name)
                .bind(&s.version)
                .execute(&mut *c)
                .await
                .map_err(db)?;
                sqlx::query(
                    "DELETE FROM ai_skill WHERE plugin_id = ?1 AND name = ?2 AND version = ?3",
                )
                .bind(id)
                .bind(&s.name)
                .bind(&s.version)
                .execute(&mut *c)
                .await
                .map_err(db)?;
                let mut s = s.clone();
                s.plugin_id = Some(id);
                s.scope = scope.to_owned();
                s.status = status.to_owned();
                insert_skill(c, blob.clone(), &s, &stamp).await?;
            }
            audit::append(
                c,
                &who,
                "ai_plugin_installed",
                name,
                &format!("{version} ({scope}, {status}, {} kỹ năng)", skills.len()),
            )
            .await?;
            Ok(id)
        })
    }

    pub async fn ai_plugin_set_status(
        &self,
        actor: &Actor,
        id: i64,
        to: &str,
    ) -> Result<(), AppError> {
        let stamp = t2s(now());
        in_tx!(self, |tx| {
            let c = tx.c();
            let r = sqlx::query("UPDATE ai_plugin SET status = ?2 WHERE id = ?1")
                .bind(id)
                .bind(to)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            if r.rows_affected() == 0 {
                return Err(AppError::not_found("plugin"));
            }
            if to == "active" {
                sqlx::query(
                    "UPDATE ai_plugin SET approved_by = ?2, approved_at = ?3 WHERE id = ?1",
                )
                .bind(id)
                .bind(actor.user_id.blob())
                .bind(&stamp)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            }
            sqlx::query(
                "UPDATE ai_skill SET status = ?2, updated_at = ?3, approved_by = CASE WHEN ?2 = 'active' THEN ?4 ELSE approved_by END, \
                 approved_at = CASE WHEN ?2 = 'active' THEN ?3 ELSE approved_at END \
                 WHERE plugin_id = ?1 AND id IN (SELECT MAX(id) FROM ai_skill WHERE plugin_id = ?1 GROUP BY name)",
            )
            .bind(id)
            .bind(to)
            .bind(&stamp)
            .bind(actor.user_id.blob())
            .execute(&mut *c)
            .await
            .map_err(db)?;
            audit::append(c, &actor.username, "ai_plugin_status", &id.to_string(), to).await?;
            Ok(())
        })
    }

    pub async fn ai_plugin_skill_ids(&self, id: i64) -> Result<Vec<i64>, AppError> {
        let mut c = self.read().await?;
        let rows: Vec<(i64,)> = sqlx::query_as(
            "SELECT MAX(id) FROM ai_skill WHERE plugin_id = ?1 GROUP BY name ORDER BY name",
        )
        .bind(id)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        Ok(rows.into_iter().map(|(i,)| i).collect())
    }
}
