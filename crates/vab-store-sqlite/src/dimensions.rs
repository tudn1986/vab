use crate::codec::*;
use crate::{Db, audit, db, in_tx};
use sqlx::SqliteConnection;
use vab_app::AppError;
use vab_app::dimensions::{DimensionValue, NewDimensionInput, UpdateDimensionInput};
use vab_domain::permission::Actor;
use vab_domain::{AccountId, DimId, DimKind, Dims};

fn bad(msg: impl Into<String>) -> AppError {
    AppError::bad_request("invalid_input", msg)
}

pub(crate) fn clean_dim_code(s: &str) -> Result<String, AppError> {
    let t = s.trim();
    if t.is_empty()
        || t.chars().count() > 20
        || t.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(bad(
            "Mã chiều không hợp lệ: không được để trống, không chứa khoảng trắng, tối đa 20 ký tự.",
        ));
    }
    Ok(t.to_owned())
}

fn clean_text(label: &str, s: &str, max: usize, required: bool) -> Result<String, AppError> {
    let t = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if required && t.is_empty() {
        return Err(bad(format!("{label} là bắt buộc.")));
    }
    if t.chars().count() > max || t.chars().any(char::is_control) {
        return Err(bad(format!(
            "{label}: tối đa {max} ký tự, không có ký tự điều khiển."
        )));
    }
    Ok(t)
}

fn row_value(r: &sqlx::sqlite::SqliteRow) -> Result<DimensionValue, AppError> {
    let kind: String = col(r, "kind")?;
    Ok(DimensionValue {
        id: get_dim_id(r, "id")?,
        kind: DimKind::parse(&kind)?,
        code: col(r, "code")?,
        name: col(r, "name")?,
        note: col(r, "note")?,
        active: col::<i64>(r, "active")? != 0,
    })
}

async fn load(c: &mut SqliteConnection, id: DimId) -> Result<DimensionValue, AppError> {
    let r =
        sqlx::query("SELECT id, kind, code, name, note, active FROM dimension_value WHERE id = ?1")
            .bind(id.blob())
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?
            .ok_or_else(|| AppError::not_found("giá trị chiều"))?;
    row_value(&r)
}

pub(crate) async fn dims_by_codes(
    c: &mut SqliteConnection,
    codes: &[(DimKind, Option<&str>)],
    line: usize,
) -> Result<Dims, AppError> {
    let mut d = Dims::default();
    for &(kind, code) in codes {
        let Some(code) = code.map(str::trim).filter(|s| !s.is_empty()) else {
            continue;
        };
        let r = sqlx::query(
            "SELECT id FROM dimension_value WHERE kind = ?1 AND LOWER(code) = LOWER(?2)",
        )
        .bind(kind.as_str())
        .bind(code)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?;
        let Some(r) = r else {
            return Err(AppError::bad_request(
                "invalid_dimension",
                format!(
                    "Dòng {line}: {} {code} không có trong danh mục.",
                    kind.label()
                ),
            ));
        };
        let id = get_dim_id(&r, "id")?;
        match kind {
            DimKind::Department => d.department = Some(id),
            DimKind::ExpenseItem => d.expense_item = Some(id),
            DimKind::Project => d.project = Some(id),
            DimKind::Contract => d.contract = Some(id),
            DimKind::CostObject => d.cost_object = Some(id),
            DimKind::Statistic => d.statistic = Some(id),
        }
    }
    Ok(d)
}

pub(crate) async fn check_dims(
    c: &mut SqliteConnection,
    dims: &Dims,
    line: usize,
) -> Result<(), AppError> {
    for (kind, id) in dims.set_keys() {
        let r = sqlx::query("SELECT kind, active, code FROM dimension_value WHERE id = ?1")
            .bind(id.blob())
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
        let Some(r) = r else {
            return Err(AppError::bad_request(
                "invalid_dimension",
                format!(
                    "Dòng {line}: {} đã chọn không có trong danh mục.",
                    kind.label()
                ),
            ));
        };
        let found: String = col(&r, "kind")?;
        if found != kind.as_str() {
            return Err(AppError::bad_request(
                "invalid_dimension",
                format!(
                    "Dòng {line}: giá trị chọn cho {} thuộc loại chiều khác.",
                    kind.label()
                ),
            ));
        }
        if col::<i64>(&r, "active")? == 0 {
            let code: String = col(&r, "code")?;
            return Err(AppError::bad_request(
                "invalid_dimension",
                format!("Dòng {line}: {} {code} đã ngừng theo dõi.", kind.label()),
            ));
        }
    }
    Ok(())
}

pub(crate) async fn check_required(
    c: &mut SqliteConnection,
    accounts: &[AccountId],
    dims: &Dims,
    line: usize,
) -> Result<(), AppError> {
    let mut need: Vec<(String, DimKind)> = Vec::new();
    for a in accounts {
        let r: Option<(String, String)> =
            sqlx::query_as("SELECT code, dim_required FROM account WHERE id = ?1")
                .bind(a.blob())
                .fetch_optional(&mut *c)
                .await
                .map_err(db)?;
        let Some((code, list)) = r else { continue };
        for k in crate::load::parse_dim_list(&list)? {
            if dims.get(k).is_none() && !need.iter().any(|(cc, kk)| *cc == code && *kk == k) {
                need.push((code.clone(), k));
            }
        }
    }
    if need.is_empty() {
        return Ok(());
    }
    let (allow, _) = crate::policy::mode_of(c, vab_app::policy::DIMENSION_REQUIRED).await?;
    if allow {
        return Ok(());
    }
    let (code, k) = &need[0];
    Err(AppError::bad_request(
        "dimension_required",
        format!(
            "Dòng {line}: tài khoản {code} bắt buộc chọn {}. Chọn giá trị cho chiều này, hoặc đổi thông số tài khoản, hoặc đặt chính sách \"chiều phân tích bắt buộc\" là cho phép.",
            k.label()
        ),
    ))
}

impl Db {
    pub(crate) async fn list_dimensions(
        &self,
        _actor: &Actor,
        kind: Option<DimKind>,
    ) -> Result<Vec<DimensionValue>, AppError> {
        let mut r = self.read().await?;
        let rows = sqlx::query(
            "SELECT id, kind, code, name, note, active FROM dimension_value WHERE (?1 IS NULL OR kind = ?1) \
             ORDER BY kind, code COLLATE NOCASE",
        )
        .bind(kind.map(DimKind::as_str))
        .fetch_all(&mut *r)
        .await
        .map_err(db)?;
        rows.iter().map(row_value).collect()
    }

    pub(crate) async fn add_dimension(
        &self,
        actor: &Actor,
        input: &NewDimensionInput,
    ) -> Result<DimensionValue, AppError> {
        let code = clean_dim_code(&input.code)?;
        let name = clean_text("Tên", &input.name, 200, true)?;
        let note = clean_text("Ghi chú", &input.note, 500, false)?;
        in_tx!(self, |tx| {
            let c = tx.c();
            let dup: Option<(i64,)> = sqlx::query_as(
                "SELECT 1 FROM dimension_value WHERE kind = ?1 AND lower(code) = lower(?2)",
            )
            .bind(input.kind.as_str())
            .bind(&code)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
            if dup.is_some() {
                return Err(AppError::conflict(
                    "dimension_exists",
                    format!("Mã {code} đã có trong danh mục {}.", input.kind.label()),
                ));
            }
            let id = DimId::new();
            sqlx::query("INSERT INTO dimension_value (id, kind, code, name, note, active) VALUES (?1,?2,?3,?4,?5,1)")
                .bind(id.blob())
                .bind(input.kind.as_str())
                .bind(&code)
                .bind(&name)
                .bind(&note)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "dimension_added",
                &code,
                &format!("{}: {name}", input.kind.label()),
            )
            .await?;
            load(c, id).await
        })
    }

    pub(crate) async fn update_dimension(
        &self,
        actor: &Actor,
        id: DimId,
        input: &UpdateDimensionInput,
    ) -> Result<DimensionValue, AppError> {
        let name = clean_text("Tên", &input.name, 200, true)?;
        let note = clean_text("Ghi chú", &input.note, 500, false)?;
        in_tx!(self, |tx| {
            let c = tx.c();
            let before = load(c, id).await?;
            sqlx::query("UPDATE dimension_value SET name = ?2, note = ?3 WHERE id = ?1")
                .bind(id.blob())
                .bind(&name)
                .bind(&note)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "dimension_updated",
                &before.code,
                &format!("{}: {} → {name}", before.kind.label(), before.name),
            )
            .await?;
            load(c, id).await
        })
    }

    pub(crate) async fn set_dimension_active(
        &self,
        actor: &Actor,
        id: DimId,
        active: bool,
    ) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let v = load(c, id).await?;
            sqlx::query("UPDATE dimension_value SET active = ?2 WHERE id = ?1")
                .bind(id.blob())
                .bind(i64::from(active))
                .execute(&mut *c)
                .await
                .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                if active {
                    "dimension_enabled"
                } else {
                    "dimension_disabled"
                },
                &v.code,
                v.kind.label(),
            )
            .await?;
            Ok::<(), AppError>(())
        })
    }
}

vab_app::dimensions_ops!(impl_port);

impl Db {
    pub fn dimensions(&self) -> vab_app::service::DimensionsService<'_, Db> {
        vab_app::service::DimensionsService::new(self)
    }
}
