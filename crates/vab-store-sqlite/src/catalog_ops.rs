use crate::codec::*;
use crate::load::{self, row_account, row_currency, row_object, row_period};
use crate::{Db, audit, db, in_tx};
use rust_decimal::Decimal;
use sqlx::SqliteConnection;
use std::str::FromStr;
use vab_app::AppError;
mod guards;
mod lock_date;
mod more;

pub use vab_app::admin::{AuditPage, AuditQuery, AuditRow};
pub use vab_app::closing::{LockDateResult, LockDateView, LockResult};
use vab_app::input::{
    NewAccountInput, NewObjectInput, ObjectRolesInput, ObjectSplitInput, ObjectSplitView,
    UpdateAccountInput, UpdateObjectInput,
};
use vab_domain::permission::Actor;
use vab_domain::*;

pub use vab_app::admin::ExchangeRateRow;

mod rates;

async fn sync_roles_in_tx(
    c: &mut SqliteConnection,
    id: ObjectId,
    roles: &[ObjectRole],
) -> Result<(), AppError> {
    const ALL: [ObjectRole; 4] = [
        ObjectRole::Customer,
        ObjectRole::Supplier,
        ObjectRole::Employee,
        ObjectRole::InternalUnit,
    ];
    for role in ALL {
        let active = roles.contains(&role);
        sqlx::query(
            "INSERT INTO object_role (object_id, role, active) VALUES (?1,?2,?3) \
             ON CONFLICT(object_id, role) DO UPDATE SET active = ?3",
        )
        .bind(id.blob())
        .bind(role.as_str())
        .bind(i64::from(active))
        .execute(&mut *c)
        .await
        .map_err(db)?;
    }
    Ok(())
}

fn parse_roles_in(roles: &Option<Vec<String>>) -> Result<Option<Vec<ObjectRole>>, AppError> {
    match roles {
        None => Ok(None),
        Some(list) => {
            let mut v = Vec::with_capacity(list.len());
            for r in list {
                v.push(ObjectRole::parse(r)?);
            }
            Ok(Some(v))
        }
    }
}

impl Db {
    pub(crate) async fn list_accounts(&self, _actor: &Actor) -> Result<Vec<Account>, AppError> {
        let mut r = self.read().await?;
        let rows = sqlx::query("SELECT * FROM account ORDER BY code")
            .fetch_all(&mut *r)
            .await
            .map_err(db)?;
        rows.iter().map(row_account).collect()
    }

    pub(crate) async fn add_account(
        &self,
        actor: &Actor,
        input: &NewAccountInput,
    ) -> Result<Account, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let p = sqlx::query("SELECT * FROM account WHERE id = ?1")
                .bind(input.parent.blob())
                .fetch_optional(&mut *c)
                .await
                .map_err(db)?
                .ok_or_else(|| AppError::not_found("tài khoản cha"))?;
            let parent = row_account(&p)?;
            let code = AccountCode::new(&input.code)?;
            if !parent.active {
                return Err(AppError::bad_request(
                    "invalid_input",
                    "Tài khoản cha đã ngừng theo dõi.",
                ));
            }
            if !code.as_str().starts_with(parent.code.as_str())
                || code.as_str().len() <= parent.code.as_str().len()
            {
                return Err(AppError::bad_request(
                    "invalid_account_code",
                    format!(
                        "Số hiệu tài khoản con phải bắt đầu bằng {} và dài hơn.",
                        parent.code
                    ),
                ));
            }
            if input.name.trim().is_empty() {
                return Err(AppError::bad_request(
                    "invalid_input",
                    "Tên tài khoản là bắt buộc.",
                ));
            }
            let dup: Option<(i64,)> = sqlx::query_as("SELECT 1 FROM account WHERE code = ?1")
                .bind(code.as_str())
                .fetch_optional(&mut *c)
                .await
                .map_err(db)?;
            if dup.is_some() {
                return Err(AppError::conflict(
                    "account_exists",
                    "Số hiệu tài khoản đã tồn tại.",
                ));
            }
            let leaf = crate::account_move::is_leaf(c, parent.id).await?;
            let nets = if leaf {
                crate::account_move::nets(c, parent.id).await?
            } else {
                Vec::new()
            };
            let move_on = if nets.is_empty() {
                None
            } else {
                let Some(date) = input.move_balance else {
                    let total: i64 = nets.iter().map(|x| x.1).sum();
                    let side = if total >= 0 { "Nợ" } else { "Có" };
                    return Err(AppError::conflict(
                        "account_has_balance",
                        format!(
                            "TK {} đang có số dư (dư {side} {} đồng). Mở TK con thì phải chuyển số dư này sang TK con: hãy chọn ngày chuyển.",
                            parent.code,
                            total.abs()
                        ),
                    ));
                };
                crate::account_move::check_move(c, parent.id, parent.code.as_str(), date).await?;
                Some(date)
            };
            let a = Account {
                id: AccountId::new(),
                code,
                name: input.name.trim().to_owned(),
                parent: Some(parent.id),
                level: parent.level + 1,
                kind: parent.kind,
                nature: parent.nature,
                is_contra: parent.is_contra,
                object_kind: parent.object_kind,
                track_fx: parent.track_fx,
                is_system: false,
                dim_required: parent.dim_required.clone(),
                active: true,
            };
            sqlx::query(
                "INSERT INTO account (id, code, name, parent_id, level, kind, nature, is_contra, object_kind, track_fx, is_system, active, policy_note, dim_required) \
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,0,1,?11,?12)",
            )
            .bind(a.id.blob())
            .bind(a.code.as_str())
            .bind(&a.name)
            .bind(move_on.is_none().then(|| parent.id.blob()))
            .bind(i64::from(a.level))
            .bind(a.kind.as_str())
            .bind(a.nature.as_str())
            .bind(i64::from(a.is_contra))
            .bind(a.object_kind.map(|k| k.as_str()))
            .bind(i64::from(a.track_fx))
            .bind(&input.policy_note)
            .bind(a.dim_required.iter().map(|k| k.as_str()).collect::<Vec<_>>().join(","))
            .execute(&mut *c)
            .await
            .map_err(db)?;
            if let Some(date) = move_on {
                crate::account_move::post_move(
                    c,
                    actor,
                    parent.code.as_str(),
                    a.code.as_str(),
                    date,
                    &nets,
                )
                .await?;
                sqlx::query("UPDATE account SET parent_id = ?2 WHERE id = ?1")
                    .bind(a.id.blob())
                    .bind(parent.id.blob())
                    .execute(&mut *c)
                    .await
                    .map_err(db)?;
            }
            if leaf {
                let n =
                    crate::account_move::move_settings(c, parent.code.as_str(), a.code.as_str())
                        .await?;
                if n > 0 || move_on.is_some() {
                    audit::append(
                        c,
                        &actor.username,
                        "account_balance_moved",
                        a.code.as_str(),
                        &format!("từ {}; {n} thiết lập", parent.code),
                    )
                    .await?;
                }
            }
            audit::append(
                c,
                &actor.username,
                "account_added",
                a.code.as_str(),
                &a.name,
            )
            .await?;
            Ok::<Account, AppError>(a)
        })
    }

    pub(crate) async fn update_account(
        &self,
        actor: &Actor,
        id: AccountId,
        input: &vab_app::input::UpdateAccountInput,
    ) -> Result<Account, AppError> {
        let name = input.name.trim().to_owned();
        if name.is_empty() {
            return Err(AppError::bad_request(
                "invalid_input",
                "Tên tài khoản là bắt buộc.",
            ));
        }
        let nature = BalanceNature::parse(&input.nature)?;
        let object_kind = match input.object_kind.as_deref().map(str::trim) {
            None | Some("") => None,
            Some(k) => Some(ObjectKind::parse(k)?),
        };
        let mut dims: Vec<vab_domain::dims::DimKind> = Vec::new();
        for k in &input.dim_required {
            let k = vab_domain::dims::DimKind::parse(k.trim())?;
            if !dims.contains(&k) {
                dims.push(k);
            }
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let r = sqlx::query("SELECT * FROM account WHERE id = ?1")
                .bind(id.blob())
                .fetch_optional(&mut *c)
                .await
                .map_err(db)?
                .ok_or_else(|| AppError::not_found("tài khoản"))?;
            let old = row_account(&r)?;
            let in_use = |what: String| {
                AppError::conflict("account_in_use", format!("Tài khoản {} {what}", old.code))
            };
            if object_kind != old.object_kind
                && let Some(k) = object_kind
            {
                let left = crate::account_move::unfit_nets(c, id, k).await?;
                if !left.is_empty() {
                    let names: Vec<String> = left
                        .iter()
                        .take(5)
                        .map(|(o, _)| o.clone().unwrap_or_else(|| "chưa có đối tượng".into()))
                        .collect();
                    return Err(in_use(format!(
                        "còn số dư chưa gắn đối tượng loại {} ({}): chia số dư cho đối tượng trước khi bật theo dõi.",
                        k.as_str(),
                        names.join(", ")
                    )));
                }
            }
            if input.track_fx != old.track_fx {
                if input.track_fx {
                    let (foreign_enabled,): (i64,) = sqlx::query_as(
                        "SELECT foreign_enabled FROM accounting_settings WHERE id = 1",
                    )
                    .fetch_one(&mut *c)
                    .await
                    .map_err(db)?;
                    if foreign_enabled == 0 {
                        return Err(AppError::bad_request(
                            "fx_disabled",
                            "Sổ chưa bật ngoại tệ nên chưa theo dõi nguyên tệ theo tài khoản được.",
                        ));
                    }
                } else {
                    let (n,): (i64,) = sqlx::query_as(
                        "SELECT COUNT(*) FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id \
                         WHERE l.account_id = ?1 AND e.voided = 0 AND l.fc_currency IS NOT NULL",
                    )
                    .bind(id.blob())
                    .fetch_one(&mut *c)
                    .await
                    .map_err(db)?;
                    if n > 0 {
                        return Err(in_use(format!(
                            "đã có {n} dòng sổ ghi nguyên tệ: không tắt theo dõi nguyên tệ được."
                        )));
                    }
                }
            }
            sqlx::query(
                "UPDATE account SET name = ?2, nature = ?3, is_contra = ?4, object_kind = ?5, track_fx = ?6, dim_required = ?7 WHERE id = ?1",
            )
            .bind(id.blob())
            .bind(&name)
            .bind(nature.as_str())
            .bind(i64::from(input.is_contra))
            .bind(object_kind.map(|k| k.as_str()))
            .bind(i64::from(input.track_fx))
            .bind(dims.iter().map(|k| k.as_str()).collect::<Vec<_>>().join(","))
            .execute(&mut *c)
            .await
            .map_err(db)?;
            if object_kind.is_some() != old.object_kind.is_some() {
                crate::account_move::rebuild_object_balance(c, id).await?;
            }
            audit::append(
                c,
                &actor.username,
                "account_updated",
                old.code.as_str(),
                &format!(
                    "nature={} contra={} object={} fx={} dims={}",
                    nature.as_str(),
                    input.is_contra,
                    object_kind.map_or("-", |k| k.as_str()),
                    input.track_fx,
                    dims.len()
                ),
            )
            .await?;
            let r = sqlx::query("SELECT * FROM account WHERE id = ?1")
                .bind(id.blob())
                .fetch_one(&mut *c)
                .await
                .map_err(db)?;
            row_account(&r)
        })
    }

    pub(crate) async fn set_account_active(
        &self,
        actor: &Actor,
        id: AccountId,
        active: bool,
    ) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let r = sqlx::query("SELECT * FROM account WHERE id = ?1")
                .bind(id.blob())
                .fetch_optional(&mut *c)
                .await
                .map_err(db)?
                .ok_or_else(|| AppError::not_found("tài khoản"))?;
            let a = row_account(&r)?;
            if a.is_system {
                return Err(AppError::bad_request(
                    "invalid_input",
                    "Không ngừng theo dõi được tài khoản của hệ thống tài khoản theo chế độ kế toán.",
                ));
            }
            if !active {
                let kids: (i64,) = sqlx::query_as(
                    "SELECT COUNT(*) FROM account WHERE parent_id = ?1 AND active = 1",
                )
                .bind(id.blob())
                .fetch_one(&mut *c)
                .await
                .map_err(db)?;
                if kids.0 > 0 {
                    return Err(AppError::bad_request(
                        "invalid_input",
                        "Tài khoản còn tài khoản con đang theo dõi.",
                    ));
                }
                guards::check_account_unused(c, &a).await?;
            }
            sqlx::query("UPDATE account SET active = ?2 WHERE id = ?1")
                .bind(id.blob())
                .bind(i64::from(active))
                .execute(&mut *c)
                .await
                .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                if active {
                    "account_activated"
                } else {
                    "account_deactivated"
                },
                a.code.as_str(),
                "",
            )
            .await?;
            Ok::<(), AppError>(())
        })
    }

    pub(crate) async fn list_objects(
        &self,
        _actor: &Actor,
    ) -> Result<Vec<AccountingObject>, AppError> {
        let mut r = self.read().await?;
        let rows = sqlx::query("SELECT * FROM accounting_object ORDER BY code")
            .fetch_all(&mut *r)
            .await
            .map_err(db)?;
        let mut roles_map = load::object_roles_map(&mut r).await?;
        rows.iter()
            .map(|row| {
                let id = get_object_id(row, "id")?;
                let roles = roles_map.remove(&id).unwrap_or_default();
                row_object(row, roles)
            })
            .collect()
    }

    pub(crate) async fn add_object(
        &self,
        actor: &Actor,
        input: &NewObjectInput,
    ) -> Result<AccountingObject, AppError> {
        let kind = ObjectKind::parse(&input.kind)?;
        if input.code.trim().is_empty() || input.name.trim().is_empty() {
            return Err(AppError::bad_request(
                "invalid_input",
                "Mã và tên đối tượng là bắt buộc.",
            ));
        }
        let roles_in = parse_roles_in(&input.roles)?;
        in_tx!(self, |tx| {
            let c = tx.c();
            let dup: Option<(i64,)> =
                sqlx::query_as("SELECT 1 FROM accounting_object WHERE code = ?1")
                    .bind(input.code.trim())
                    .fetch_optional(&mut *c)
                    .await
                    .map_err(db)?;
            if dup.is_some() {
                return Err(AppError::conflict(
                    "object_exists",
                    "Mã đối tượng đã tồn tại.",
                ));
            }
            let id = ObjectId::new();
            sqlx::query("INSERT INTO accounting_object (id, code, name, kind, tax_code, address, active) VALUES (?1,?2,?3,?4,?5,?6,1)")
                .bind(id.blob())
                .bind(input.code.trim())
                .bind(input.name.trim())
                .bind(kind.as_str())
                .bind(&input.tax_code)
                .bind(&input.address)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            match &roles_in {
                Some(roles) => sync_roles_in_tx(&mut *c, id, roles).await?,
                None => {
                    if let Some(role) = kind.as_role() {
                        sqlx::query(
                            "INSERT INTO object_role (object_id, role, active) VALUES (?1,?2,1)",
                        )
                        .bind(id.blob())
                        .bind(role.as_str())
                        .execute(&mut *c)
                        .await
                        .map_err(db)?;
                    }
                }
            }
            let row = sqlx::query("SELECT * FROM accounting_object WHERE id = ?1")
                .bind(id.blob())
                .fetch_one(&mut *c)
                .await
                .map_err(db)?;
            let roles_now = load::object_roles_of(&mut *c, id).await?;
            let o = row_object(&row, roles_now)?;
            let o = if roles_in.is_some() {
                let new_kind = o.primary_kind();
                sqlx::query("UPDATE accounting_object SET kind = ?2 WHERE id = ?1")
                    .bind(id.blob())
                    .bind(new_kind.as_str())
                    .execute(&mut *c)
                    .await
                    .map_err(db)?;
                AccountingObject {
                    kind: new_kind,
                    ..o
                }
            } else {
                o
            };
            audit::append(c, &actor.username, "object_added", &o.code, &o.name).await?;
            Ok::<AccountingObject, AppError>(o)
        })
    }

    pub(crate) async fn update_object(
        &self,
        actor: &Actor,
        id: ObjectId,
        input: &UpdateObjectInput,
    ) -> Result<AccountingObject, AppError> {
        let kind = ObjectKind::parse(&input.kind)?;
        if input.name.trim().is_empty() {
            return Err(AppError::bad_request(
                "invalid_input",
                "Tên đối tượng là bắt buộc.",
            ));
        }
        let roles_in = parse_roles_in(&input.roles)?;
        in_tx!(self, |tx| {
            let c = tx.c();
            if let Some(want) = &input.expected {
                let row = sqlx::query(
                    "SELECT name, tax_code, address FROM accounting_object WHERE id = ?1",
                )
                .bind(id.blob())
                .fetch_optional(&mut *c)
                .await
                .map_err(db)?
                .ok_or_else(|| AppError::not_found("đối tượng"))?;
                let (name, tax, addr): (String, String, String) = (
                    col(&row, "name")?,
                    col(&row, "tax_code")?,
                    col(&row, "address")?,
                );
                let mut changed = name.trim() != want.name.trim()
                    || tax.trim() != want.tax_code.trim()
                    || addr.trim() != want.address.trim();
                if let Some(rs) = &want.roles {
                    let now: Vec<String> = sqlx::query_scalar(
                        "SELECT role FROM object_role WHERE object_id = ?1 AND active = 1",
                    )
                    .bind(id.blob())
                    .fetch_all(&mut *c)
                    .await
                    .map_err(db)?;
                    let a: std::collections::BTreeSet<&str> =
                        now.iter().map(|s| s.as_str()).collect();
                    let b: std::collections::BTreeSet<&str> = rs.iter().map(|s| s.trim()).collect();
                    changed |= a != b;
                }
                if changed {
                    return Err(AppError::conflict(
                        "version_conflict",
                        "Đối tượng đã được người khác sửa. Hãy tải lại.",
                    ));
                }
            }
            let r = sqlx::query(
                "UPDATE accounting_object SET name = ?2, kind = ?3, tax_code = ?4, address = ?5 WHERE id = ?1",
            )
            .bind(id.blob())
            .bind(input.name.trim())
            .bind(kind.as_str())
            .bind(&input.tax_code)
            .bind(&input.address)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            if r.rows_affected() == 0 {
                return Err(AppError::not_found("đối tượng"));
            }
            match &roles_in {
                Some(roles) => sync_roles_in_tx(&mut *c, id, roles).await?,
                None => {
                    sqlx::query("DELETE FROM object_role WHERE object_id = ?1")
                        .bind(id.blob())
                        .execute(&mut *c)
                        .await
                        .map_err(db)?;
                    if let Some(role) = kind.as_role() {
                        sqlx::query(
                            "INSERT INTO object_role (object_id, role, active) VALUES (?1,?2,1)",
                        )
                        .bind(id.blob())
                        .bind(role.as_str())
                        .execute(&mut *c)
                        .await
                        .map_err(db)?;
                    }
                }
            }
            let row = sqlx::query("SELECT * FROM accounting_object WHERE id = ?1")
                .bind(id.blob())
                .fetch_one(&mut *c)
                .await
                .map_err(db)?;
            let roles_now = load::object_roles_of(&mut *c, id).await?;
            let o = row_object(&row, roles_now)?;
            let o = if roles_in.is_some() {
                let new_kind = o.primary_kind();
                sqlx::query("UPDATE accounting_object SET kind = ?2 WHERE id = ?1")
                    .bind(id.blob())
                    .bind(new_kind.as_str())
                    .execute(&mut *c)
                    .await
                    .map_err(db)?;
                AccountingObject {
                    kind: new_kind,
                    ..o
                }
            } else {
                o
            };
            audit::append(c, &actor.username, "object_updated", &o.code, &o.name).await?;
            Ok::<AccountingObject, AppError>(o)
        })
    }

    pub(crate) async fn set_object_roles(
        &self,
        actor: &Actor,
        id: ObjectId,
        input: &ObjectRolesInput,
    ) -> Result<AccountingObject, AppError> {
        let mut roles = Vec::with_capacity(input.roles.len());
        for r in &input.roles {
            roles.push(ObjectRole::parse(r)?);
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let exists: Option<(i64,)> =
                sqlx::query_as("SELECT 1 FROM accounting_object WHERE id = ?1")
                    .bind(id.blob())
                    .fetch_optional(&mut *c)
                    .await
                    .map_err(db)?;
            if exists.is_none() {
                return Err(AppError::not_found("đối tượng"));
            }
            sync_roles_in_tx(&mut *c, id, &roles).await?;
            let row = sqlx::query("SELECT * FROM accounting_object WHERE id = ?1")
                .bind(id.blob())
                .fetch_one(&mut *c)
                .await
                .map_err(db)?;
            let roles_now = load::object_roles_of(&mut *c, id).await?;
            let o = row_object(&row, roles_now)?;
            let new_kind = o.primary_kind();
            sqlx::query("UPDATE accounting_object SET kind = ?2 WHERE id = ?1")
                .bind(id.blob())
                .bind(new_kind.as_str())
                .execute(&mut *c)
                .await
                .map_err(db)?;
            audit::append(c, &actor.username, "object_roles_set", &o.code, &o.name).await?;
            Ok::<AccountingObject, AppError>(AccountingObject {
                kind: new_kind,
                ..o
            })
        })
    }

    pub(crate) async fn set_object_active(
        &self,
        _actor: &Actor,
        id: ObjectId,
        active: bool,
    ) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let r = sqlx::query("UPDATE accounting_object SET active = ?2 WHERE id = ?1")
                .bind(id.blob())
                .bind(i64::from(active))
                .execute(tx.c())
                .await
                .map_err(db)?;
            if r.rows_affected() == 0 {
                return Err(AppError::not_found("đối tượng"));
            }
            Ok::<(), AppError>(())
        })
    }

    pub(crate) async fn list_periods(&self, _actor: &Actor) -> Result<Vec<Period>, AppError> {
        self.periods_unchecked().await
    }

    pub async fn periods_unchecked(&self) -> Result<Vec<Period>, AppError> {
        let mut r = self.read().await?;
        let rows = sqlx::query("SELECT * FROM period ORDER BY start_date")
            .fetch_all(&mut *r)
            .await
            .map_err(db)?;
        let mut out: Vec<Period> = rows.iter().map(row_period).collect::<Result<_, _>>()?;
        if let Some(d) = load::mid_period_lock(&mut r).await? {
            for p in out.iter_mut().filter(|p| !p.locked && p.contains(d)) {
                p.locked_to = Some(d);
            }
        }
        Ok(out)
    }

    pub(crate) async fn lock_period(
        &self,
        actor: &Actor,
        id: PeriodId,
    ) -> Result<LockResult, AppError> {
        self.lock_period_with_note(actor, id, "").await
    }

    pub(crate) async fn lock_period_with_note(
        &self,
        actor: &Actor,
        id: PeriodId,
        note: &str,
    ) -> Result<LockResult, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let p = load::period_by_id(c, id).await?;
            guards::check_lock_order(c, &p).await?;
            let pending: (i64,) = sqlx::query_as(
                "SELECT COUNT(*) FROM voucher WHERE status IN ('submitted','approved') AND posting_date BETWEEN ?1 AND ?2",
            )
            .bind(d2s(p.start))
            .bind(d2s(p.end))
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
            sqlx::query("UPDATE period SET locked = 1, locked_by = ?2, locked_at = ?3, lock_reason = NULL WHERE id = ?1")
                .bind(id.blob())
                .bind(actor.user_id.blob())
                .bind(t2s(now()))
                .execute(&mut *c)
                .await
                .map_err(db)?;
            lock_date::after_whole_period(c, actor).await?;
            audit::append(
                c,
                &actor.username,
                "period_locked",
                &format!("{:02}/{}", p.start.month() as u8, p.start.year()),
                note.trim(),
            )
            .await?;
            let p = load::period_by_id(c, id).await?;
            Ok::<LockResult, AppError>(LockResult {
                period: p,
                pending_vouchers: pending.0,
            })
        })
    }

    pub(crate) async fn unlock_period(
        &self,
        actor: &Actor,
        id: PeriodId,
        reason: &str,
    ) -> Result<Period, AppError> {
        if reason.trim().is_empty() {
            return Err(AppError::bad_request(
                "reason_required",
                "Phải nhập lý do mở khóa kỳ.",
            ));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let p = load::period_by_id(c, id).await?;
            let closed: (i64,) = sqlx::query_as("SELECT closed FROM fiscal_year WHERE id = ?1")
                .bind(p.fiscal_year_id.blob())
                .fetch_one(&mut *c)
                .await
                .map_err(db)?;
            if closed.0 != 0 {
                return Err(AppError::conflict(
                    "year_closed",
                    "Năm tài chính đã khóa, không mở khóa kỳ.",
                ));
            }
            guards::check_unlock_order(c, &p).await?;
            sqlx::query("UPDATE period SET locked = 0, lock_reason = ?2 WHERE id = ?1")
                .bind(id.blob())
                .bind(reason)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "period_unlocked",
                &format!("{:02}/{}", p.start.month() as u8, p.start.year()),
                reason,
            )
            .await?;
            let p = load::period_by_id(c, id).await?;
            Ok::<Period, AppError>(p)
        })
    }

    pub(crate) async fn list_audit(
        &self,
        actor: &Actor,
        limit: i64,
    ) -> Result<Vec<AuditRow>, AppError> {
        let mut r = self.read().await?;
        let rows = sqlx::query("SELECT * FROM audit_event ORDER BY seq DESC LIMIT ?1")
            .bind(limit.clamp(1, 5000))
            .fetch_all(&mut *r)
            .await
            .map_err(db)?;
        rows.iter()
            .map(|x| {
                let mut row = audit_row(x)?;
                row.detail = crate::payroll::mask_salary_audit(actor, &row.kind, row.detail);
                Ok(row)
            })
            .collect()
    }

    pub(crate) async fn update_number_rule(
        &self,
        actor: &Actor,
        code: &str,
        pattern: &str,
        reset: &str,
    ) -> Result<(), AppError> {
        let rule = vab_domain::numbering::NumberRule {
            id: NumberRuleId::new(),
            code: code.to_owned(),
            name: code.to_owned(),
            pattern: vab_domain::numbering::NumberPattern::parse(pattern)?,
            reset: vab_domain::numbering::ResetCycle::parse(reset)?,
            start_value: 1,
            active: true,
        };
        rule.validate()?;
        in_tx!(self, |tx| {
            let c = tx.c();
            let r = sqlx::query("UPDATE number_rule SET pattern = ?2, reset = ?3 WHERE code = ?1")
                .bind(code)
                .bind(pattern)
                .bind(reset)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            if r.rows_affected() == 0 {
                return Err(AppError::not_found("quy tắc đánh số"));
            }
            audit::append(c, &actor.username, "number_rule_changed", code, pattern).await?;
            Ok::<(), AppError>(())
        })
    }
}

#[allow(dead_code)]
fn _unused() {
    let _ = Decimal::from_str("0");
}

vab_app::catalog_ops_ops!(impl_port);

impl Db {
    pub fn catalog_ops(&self) -> vab_app::service::CatalogOpsService<'_, Db> {
        vab_app::service::CatalogOpsService::new(self)
    }
}

fn audit_row(x: &sqlx::sqlite::SqliteRow) -> Result<AuditRow, AppError> {
    Ok(AuditRow {
        seq: col(x, "seq")?,
        at: col(x, "at")?,
        actor: col(x, "actor")?,
        kind: col(x, "kind")?,
        subject: col(x, "subject")?,
        detail: col(x, "detail")?,
    })
}

async fn account_of(c: &mut SqliteConnection, id: AccountId) -> Result<Account, AppError> {
    let r = sqlx::query("SELECT * FROM account WHERE id = ?1")
        .bind(id.blob())
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?
        .ok_or_else(|| AppError::not_found("tài khoản"))?;
    row_account(&r)
}
