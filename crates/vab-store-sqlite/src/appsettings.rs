use crate::codec::*;
use crate::stock::bad;
use crate::{Db, audit, db, in_tx};
use sqlx::SqliteConnection;
use vab_app::AppError;
use vab_app::appsettings::{
    APP_SETTING_KEYS, AppSettingInput, AppSettingView, VatPeriodChange, VatPeriodInput,
    VatPeriodView, check_vat_change, period_on,
};
use vab_domain::permission::Actor;

fn known(key: &str) -> Result<(), AppError> {
    if APP_SETTING_KEYS.contains(&key) {
        Ok(())
    } else {
        Err(AppError::not_found("thông số"))
    }
}

pub(crate) async fn changes(c: &mut SqliteConnection) -> Result<Vec<VatPeriodChange>, AppError> {
    let rows: Vec<(String, String, String, String, String)> = sqlx::query_as(
        "SELECT effective_from, period, reason, changed_by, changed_at FROM vat_period_change ORDER BY effective_from",
    )
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    Ok(rows
        .into_iter()
        .map(
            |(effective_from, period, reason, changed_by, changed_at)| VatPeriodChange {
                effective_from,
                period,
                reason,
                changed_by,
                changed_at,
            },
        )
        .collect())
}

pub(crate) async fn vat_period_today(
    c: &mut SqliteConnection,
    initial: &str,
) -> Result<String, AppError> {
    let h = changes(c).await?;
    Ok(period_on(initial, &h, &d2s(now().date())))
}

async fn view(c: &mut SqliteConnection) -> Result<VatPeriodView, AppError> {
    let (initial, books_start_date): (String, String) =
        sqlx::query_as("SELECT vat_period, books_start_date FROM accounting_settings WHERE id = 1")
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
    let history = changes(c).await?;
    let current = period_on(&initial, &history, &d2s(now().date()));
    Ok(VatPeriodView {
        initial,
        books_start_date,
        current,
        history,
    })
}

impl Db {
    pub(crate) async fn get_app_setting(
        &self,
        _actor: &Actor,
        key: &str,
    ) -> Result<AppSettingView, AppError> {
        known(key)?;
        let mut r = self.read().await?;
        let row: Option<(String, String, String)> =
            sqlx::query_as("SELECT value, updated_by, updated_at FROM app_setting WHERE key = ?1")
                .bind(key)
                .fetch_optional(&mut *r)
                .await
                .map_err(db)?;
        let (value, updated_by, updated_at) = row.unwrap_or_default();
        Ok(AppSettingView {
            key: key.to_owned(),
            value,
            updated_by,
            updated_at,
        })
    }

    pub(crate) async fn default_accounts(&self, actor: &Actor) -> Result<AppSettingView, AppError> {
        self.get_app_setting(actor, "default_accounts").await
    }

    pub async fn keep_session(&self) -> Result<bool, AppError> {
        let mut r = self.read().await?;
        let v: Option<String> = sqlx::query_scalar("SELECT value FROM app_setting WHERE key = ?1")
            .bind(vab_app::appsettings::KEEP_SESSION)
            .fetch_optional(&mut *r)
            .await
            .map_err(db)?;
        Ok(v.as_deref() == Some("true"))
    }

    pub(crate) async fn set_app_setting(
        &self,
        actor: &Actor,
        key: &str,
        input: &AppSettingInput,
    ) -> Result<AppSettingView, AppError> {
        known(key)?;
        let v = input.value.trim().to_owned();
        if v.chars().count() > 4000 {
            return Err(bad("Giá trị tối đa 4.000 ký tự."));
        }
        if !v.is_empty() && serde_json::from_str::<serde_json::Value>(&v).is_err() {
            return Err(bad("Giá trị phải là JSON."));
        }
        if key == vab_app::suggest::SUGGEST_SETTING && !v.is_empty() {
            vab_app::suggest::SuggestConfig::check_json(&v)?;
        }
        if key == vab_app::appsettings::KEEP_SESSION {
            if !actor.is_data_admin {
                return Err(AppError::new(
                    vab_app::ErrorKind::Forbidden,
                    "forbidden",
                    "Chỉ quản trị dữ liệu bật, tắt được việc giữ phiên khi tải lại trang.",
                ));
            }
            if !matches!(v.as_str(), "" | "true" | "false") {
                return Err(bad("Giá trị là true hoặc false."));
            }
        }
        let stamp = t2s(now());
        in_tx!(self, |tx| {
            let c = tx.c();
            sqlx::query(
                "INSERT INTO app_setting (key, value, updated_by, updated_at) VALUES (?1, ?2, ?3, ?4) \
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_by = excluded.updated_by, updated_at = excluded.updated_at",
            )
            .bind(key)
            .bind(&v)
            .bind(&actor.username)
            .bind(&stamp)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "app_setting_saved",
                key,
                &v.chars().take(200).collect::<String>(),
            )
            .await?;
            Ok::<(), AppError>(())
        })?;
        Ok(AppSettingView {
            key: key.to_owned(),
            value: v,
            updated_by: actor.username.clone(),
            updated_at: stamp,
        })
    }

    pub(crate) async fn vat_period(&self, _actor: &Actor) -> Result<VatPeriodView, AppError> {
        let mut r = self.read().await?;
        view(&mut r).await
    }

    pub(crate) async fn change_vat_period(
        &self,
        actor: &Actor,
        input: &VatPeriodInput,
    ) -> Result<VatPeriodView, AppError> {
        let stamp = t2s(now());
        in_tx!(self, |tx| {
            let c = tx.c();
            let v = view(&mut *c).await?;
            if let Some(e) = check_vat_change(&v.initial, &v.books_start_date, &v.history, input) {
                return Err(AppError::bad_request("invalid_vat_period_change", e));
            }
            sqlx::query(
                "INSERT INTO vat_period_change (effective_from, period, reason, changed_by, changed_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            )
            .bind(&input.effective_from)
            .bind(&input.period)
            .bind(input.reason.trim())
            .bind(&actor.username)
            .bind(&stamp)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "vat_period_changed",
                &input.effective_from,
                &format!("{}: {}", input.period, input.reason.trim()),
            )
            .await?;
            Ok::<(), AppError>(())
        })?;
        let mut r = self.read().await?;
        view(&mut r).await
    }
}

vab_app::appsettings_ops!(impl_port);

impl Db {
    pub fn appsettings(&self) -> vab_app::service::AppsettingsService<'_, Db> {
        vab_app::service::AppsettingsService::new(self)
    }
}
