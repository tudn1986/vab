use crate::codec::*;
use crate::{Db, audit, db, in_tx};
use sqlx::SqliteConnection;
use vab_app::AppError;
use vab_app::policy::{self, PolicyInput, PolicyView};
use vab_domain::permission::Actor;

pub(crate) async fn mode_of(
    c: &mut SqliteConnection,
    key: &str,
) -> Result<(bool, String), AppError> {
    let d = policy::def(key).ok_or_else(|| AppError::internal(format!("chính sách lạ: {key}")))?;
    let r: Option<(String, String, String)> =
        sqlx::query_as("SELECT mode, value, updated_by FROM accounting_policy WHERE key = ?1")
            .bind(key)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
    let (mode, value) = match r {
        Some((m, v, by)) if !by.is_empty() => (m, v),
        Some((_, v, _)) => (d.default_mode.to_owned(), v),
        None => (d.default_mode.into(), d.default_value.into()),
    };
    Ok((mode == "allow" || !policy::can_block(key), value))
}

async fn view(c: &mut SqliteConnection, d: &policy::PolicyDef) -> Result<PolicyView, AppError> {
    let (allow, value) = mode_of(c, d.key).await?;
    let (by, at): (String, String) = sqlx::query_as(
        "SELECT COALESCE((SELECT updated_by FROM accounting_policy WHERE key = ?1), ''), \
                COALESCE((SELECT updated_at FROM accounting_policy WHERE key = ?1), '')",
    )
    .bind(d.key)
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    Ok(PolicyView {
        key: d.key.into(),
        label: d.label.into(),
        description: d.description.into(),
        mode: if allow { "allow" } else { "block" }.into(),
        default_mode: d.default_mode.into(),
        value,
        value_label: d.value_label.map(Into::into),
        updated_by: by,
        updated_at: at,
    })
}

impl Db {
    pub(crate) async fn list_policies(&self, _actor: &Actor) -> Result<Vec<PolicyView>, AppError> {
        let mut c = self.read().await?;
        let mut out = Vec::new();
        for d in &policy::CATALOG {
            out.push(view(&mut c, d).await?);
        }
        Ok(out)
    }

    pub(crate) async fn set_policy(
        &self,
        actor: &Actor,
        key: &str,
        input: &PolicyInput,
    ) -> Result<PolicyView, AppError> {
        let d = policy::def(key).ok_or_else(|| AppError::not_found("chính sách"))?;
        if input.mode != "block" && input.mode != "allow" {
            return Err(AppError::bad_request(
                "invalid_input",
                "Chế độ phải là \"block\" (chặn) hoặc \"allow\" (cho phép).",
            ));
        }
        if input.mode == "block" && !policy::can_block(d.key) {
            return Err(AppError::bad_request(
                "invalid_input",
                "Số dư đầu kỳ lệch luôn lưu được, quy tắc này không có mức chặn. Chỉ đổi được tài khoản ghi chênh lệch; sổ năm chưa khóa được cho tới khi số dư đầu kỳ cân.",
            ));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let (_, old_value) = mode_of(c, d.key).await?;
            let value = match (&input.value, d.value_label) {
                (Some(v), Some(_)) => {
                    let v = v.trim().to_owned();
                    let ok: Option<(i64,)> = sqlx::query_as(
                        "SELECT 1 FROM account a WHERE a.code = ?1 AND a.active = 1 \
                         AND NOT EXISTS (SELECT 1 FROM account k WHERE k.parent_id = a.id AND k.active = 1)",
                    )
                    .bind(&v)
                    .fetch_optional(&mut *c)
                    .await
                    .map_err(db)?;
                    if ok.is_none() {
                        return Err(AppError::bad_request(
                            "invalid_input",
                            format!(
                                "Tài khoản {v} không có, đã ngừng theo dõi hoặc không phải tài khoản chi tiết."
                            ),
                        ));
                    }
                    v
                }
                (None, Some(_)) => old_value,
                (_, None) => String::new(),
            };
            sqlx::query(
                "INSERT INTO accounting_policy (key, mode, value, updated_by, updated_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5) \
                 ON CONFLICT(key) DO UPDATE SET mode = ?2, value = ?3, updated_by = ?4, updated_at = ?5",
            )
            .bind(d.key)
            .bind(&input.mode)
            .bind(&value)
            .bind(&actor.username)
            .bind(t2s(now()))
            .execute(&mut *c)
            .await
            .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "policy_set",
                d.key,
                &match input
                    .reason
                    .as_deref()
                    .map(str::trim)
                    .filter(|r| !r.is_empty())
                {
                    Some(r) => format!(
                        "{} {}; lý do: {}",
                        input.mode,
                        value,
                        r.chars().take(300).collect::<String>()
                    ),
                    None => format!("{} {}", input.mode, value),
                },
            )
            .await?;
            view(c, d).await
        })
    }
}

vab_app::policy_ops!(impl_port);

impl Db {
    pub fn policy(&self) -> vab_app::service::PolicyService<'_, Db> {
        vab_app::service::PolicyService::new(self)
    }
}
