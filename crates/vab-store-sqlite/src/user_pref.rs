use crate::codec::*;
use crate::stock::bad;
use crate::{Db, db, in_tx};
use std::collections::BTreeMap;
use vab_app::AppError;
use vab_app::appsettings::{USER_PREF_KEYS, USER_PREF_MAX};
use vab_domain::permission::Actor;

impl Db {
    pub async fn user_prefs(&self, actor: &Actor) -> Result<BTreeMap<String, String>, AppError> {
        let mut r = self.read().await?;
        let rows: Vec<(String, String)> =
            sqlx::query_as("SELECT key, value FROM user_pref WHERE user_id = ?1")
                .bind(actor.user_id.blob())
                .fetch_all(&mut *r)
                .await
                .map_err(db)?;
        Ok(rows.into_iter().collect())
    }

    pub async fn set_user_pref(
        &self,
        actor: &Actor,
        key: &str,
        value: &str,
    ) -> Result<(), AppError> {
        if !USER_PREF_KEYS.contains(&key) {
            return Err(AppError::not_found("tùy chọn cá nhân"));
        }
        let v = value.trim();
        if v.len() > USER_PREF_MAX {
            return Err(bad("Tùy chọn cá nhân dài quá mức cho phép."));
        }
        if !v.is_empty() && serde_json::from_str::<serde_json::Value>(v).is_err() {
            return Err(bad("Giá trị phải là JSON."));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            if v.is_empty() {
                sqlx::query("DELETE FROM user_pref WHERE user_id = ?1 AND key = ?2")
                    .bind(actor.user_id.blob())
                    .bind(key)
                    .execute(&mut *c)
                    .await
                    .map_err(db)?;
            } else {
                sqlx::query(
                    "INSERT INTO user_pref (user_id, key, value, updated_at) VALUES (?1, ?2, ?3, ?4) \
                     ON CONFLICT (user_id, key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
                )
                .bind(actor.user_id.blob())
                .bind(key)
                .bind(v)
                .bind(t2s(now()))
                .execute(&mut *c)
                .await
                .map_err(db)?;
            }
            Ok::<(), AppError>(())
        })
    }
}
