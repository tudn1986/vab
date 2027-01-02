use crate::codec::*;
use crate::{Db, audit, db, in_tx};
use serde::Serialize;
use serde_json::{Map, Value, json};
use sqlx::sqlite::SqliteRow;
use sqlx::{Row, SqliteConnection};
use std::collections::{BTreeMap, BTreeSet, HashMap};
pub use vab_app::admin::{RoleRow, UserRow};
use vab_app::input::NewUserInput;
use vab_app::{AppError, ErrorKind, auth};
use vab_domain::permission::{Action, Actor, Function, default_roles};
use vab_domain::*;

mod signin;
use signin::{hashed, is_locked};

pub(crate) async fn insert_default_roles(c: &mut SqliteConnection) -> Result<RoleId, AppError> {
    let mut admin = None;
    for r in default_roles() {
        let id = RoleId::new();
        if r.is_admin {
            admin = Some(id);
        }
        sqlx::query("INSERT INTO role (id, code, name, description, is_admin, is_system) VALUES (?1,?2,?3,?4,?5,1)")
            .bind(id.blob())
            .bind(&r.code)
            .bind(&r.name)
            .bind(&r.description)
            .bind(i64::from(r.is_admin))
            .execute(&mut *c)
            .await
            .map_err(db)?;
        for (f, a) in &r.grants {
            sqlx::query("INSERT INTO role_grant (role_id, function, actions) VALUES (?1,?2,?3)")
                .bind(id.blob())
                .bind(f.as_str())
                .bind(i64::from(a.bits()))
                .execute(&mut *c)
                .await
                .map_err(db)?;
        }
    }
    admin.ok_or_else(|| AppError::internal("không có vai trò quản trị"))
}

#[derive(Clone, Debug)]
pub struct Session {
    pub actor: Actor,
    pub display_name: String,
    pub must_change_password: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct LoginResult {
    pub token: String,
    pub user_id: String,
    pub username: String,
    pub display_name: String,
    pub must_change_password: bool,
    pub is_admin: bool,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct UserAccess {
    pub locked_until: Option<String>,
    pub all_branches: bool,
    pub branches: Vec<String>,
}

pub(crate) async fn grants_of(
    c: &mut SqliteConnection,
    user: UserId,
) -> Result<HashMap<Function, Action>, AppError> {
    let rows = sqlx::query(
        "SELECT hex(g.role_id) AS rid, g.function, g.actions FROM user_role ur JOIN role_grant g ON g.role_id = ur.role_id WHERE ur.user_id = ?1",
    )
    .bind(user.blob())
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut per_role: HashMap<String, HashMap<Function, Action>> = HashMap::new();
    for r in &rows {
        let Ok(f) = Function::parse(&col::<String>(r, "function")?) else {
            continue;
        };
        let bits = u16::try_from(col::<i64>(r, "actions")?).map_err(AppError::internal)?;
        *per_role
            .entry(col::<String>(r, "rid")?)
            .or_default()
            .entry(f)
            .or_insert(Action::empty()) |= Action::from_bits_truncate(bits);
    }
    let mut m: HashMap<Function, Action> = HashMap::new();
    for (_, mut g) in per_role {
        vab_domain::permission::resolve_children(&mut g);
        for (f, a) in g {
            *m.entry(f).or_insert(Action::empty()) |= a;
        }
    }
    Ok(m)
}

impl Db {
    pub async fn reset_password_cli(&self, username: &str) -> Result<String, AppError> {
        let temp = auth::temp_password()?;
        let hash = hashed(&temp).await?;
        in_tx!(self, |tx| {
            let c = tx.c();
            let r = sqlx::query(
                "UPDATE app_user SET password_hash = ?2, must_change_password = 1, failed_attempts = 0, locked_until = NULL, active = 1 \
                 WHERE username = ?1",
            )
            .bind(username)
            .bind(&hash)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            if r.rows_affected() == 0 {
                return Err(AppError::not_found("người dùng"));
            }
            sqlx::query(
                "DELETE FROM session WHERE user_id = (SELECT id FROM app_user WHERE username = ?1)",
            )
            .bind(username)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            audit::append(c, "cli", "password_reset_cli", username, "").await?;
            Ok::<(), AppError>(())
        })?;
        Ok(temp)
    }

    pub(crate) async fn reset_password(
        &self,
        actor: &Actor,
        user: UserId,
    ) -> Result<String, AppError> {
        if user == actor.user_id {
            return Err(AppError::bad_request(
                "reset_own_password",
                "Đổi mật khẩu của chính mình ở Đổi mật khẩu.",
            ));
        }
        let temp = auth::temp_password()?;
        let hash = hashed(&temp).await?;
        in_tx!(self, |tx| {
            let c = tx.c();
            let me = current(c, actor, Function::Users, Action::EDIT).await?;
            let row = user_row(c, user).await?;
            let uname: String = col(&row, "username")?;
            if col::<i64>(&row, "is_admin")? != 0 && !me.is_data_admin {
                return Err(AppError::forbidden());
            }
            let over = account_exceeds(c, &me, user).await?;
            if !over.is_empty() {
                return Err(auth::account_exceeds_own(&over));
            }
            sqlx::query(
                "UPDATE app_user SET password_hash = ?2, must_change_password = 1, failed_attempts = 0, locked_until = NULL \
                 WHERE id = ?1",
            )
            .bind(user.blob())
            .bind(&hash)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            sqlx::query("DELETE FROM session WHERE user_id = ?1")
                .bind(user.blob())
                .execute(&mut *c)
                .await
                .map_err(db)?;
            audit::append(c, &actor.username, "password_reset", &uname, "").await?;
            auth::throttle().forget(&self.data_name(), &uname);
            Ok::<(), AppError>(())
        })?;
        Ok(temp)
    }

    pub(crate) async fn create_user(
        &self,
        actor: &Actor,
        input: &NewUserInput,
    ) -> Result<UserId, AppError> {
        if input.username.trim().is_empty() {
            return Err(AppError::bad_request(
                "invalid_input",
                "Tên đăng nhập là bắt buộc.",
            ));
        }
        auth::check_password_for(&input.username, &input.password)?;
        let hash = hashed(&input.password).await?;
        in_tx!(self, |tx| {
            let c = tx.c();
            let me = current(c, actor, Function::Users, Action::CREATE).await?;
            let id = UserId::new();
            let dup: Option<(i64,)> = sqlx::query_as("SELECT 1 FROM app_user WHERE username = ?1")
                .bind(input.username.trim())
                .fetch_optional(&mut *c)
                .await
                .map_err(db)?;
            if dup.is_some() {
                return Err(AppError::conflict(
                    "user_exists",
                    "Tên đăng nhập đã tồn tại.",
                ));
            }
            let uname = input.username.trim();
            let shown = if input.display_name.is_empty() {
                uname
            } else {
                &input.display_name
            };
            sqlx::query(
                "INSERT INTO app_user (id, username, display_name, password_hash, is_admin, self_posting, active, must_change_password, created_at) \
                 VALUES (?1,?2,?3,?4,0,?5,1,1,?6)",
            )
            .bind(id.blob())
            .bind(uname)
            .bind(shown)
            .bind(&hash)
            .bind(i64::from(input.self_posting))
            .bind(t2s(now()))
            .execute(&mut *c)
            .await
            .map_err(db)?;
            for code in &input.role_codes {
                assign_role(c, id, code).await?;
            }
            put_in_branches(c, id).await?;
            let over = account_exceeds(c, &me, id).await?;
            if !over.is_empty() {
                return Err(auth::grant_exceeds_own(&over));
            }
            let made = json!({
                "display_name": shown,
                "roles": role_codes_of(c, id).await?,
                "active": true,
                "self_posting": input.self_posting,
                "branches": branches_named(c, id).await?,
            });
            changed(c, actor, "user_created", uname, (json!({}), made)).await?;
            if input.self_posting {
                let tick = one("self_posting", json!(false), json!(true));
                changed(c, actor, "self_posting_granted", uname, tick).await?;
            }
            Ok::<UserId, AppError>(id)
        })
    }

    pub(crate) async fn update_user(
        &self,
        actor: &Actor,
        user: UserId,
        display_name: Option<&str>,
        active: Option<bool>,
        self_posting: Option<bool>,
        role_codes: Option<&[String]>,
    ) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let me = current(c, actor, Function::Users, Action::EDIT).await?;
            let row = user_row(c, user).await?;
            let uname: String = col(&row, "username")?;
            let is_admin = col::<i64>(&row, "is_admin")? != 0;
            let was_active = col::<i64>(&row, "active")? != 0;
            let was_self_posting = col::<i64>(&row, "self_posting")? != 0;
            let old_roles = role_codes_of(c, user).await?;
            let old_grants = grants_of(c, user).await?;
            let active = active.filter(|a| *a != was_active);
            let self_posting = self_posting.filter(|s| *s != was_self_posting);
            let role_codes = role_codes.filter(|codes| !same_codes(codes, &old_roles));
            if user == me.user_id
                && !me.is_data_admin
                && (self_posting.is_some() || role_codes.is_some())
            {
                return Err(own_role_change());
            }
            if active.is_some() || self_posting.is_some() || role_codes.is_some() {
                if is_admin && !me.is_data_admin {
                    return Err(AppError::forbidden());
                }
                let over = account_exceeds(c, &me, user).await?;
                if !over.is_empty() {
                    return Err(auth::account_exceeds_own(&over));
                }
            }
            let old_name: String = col(&row, "display_name")?;
            if let Some(n) = display_name.filter(|n| **n != old_name) {
                sqlx::query("UPDATE app_user SET display_name = ?2 WHERE id = ?1")
                    .bind(user.blob())
                    .bind(n)
                    .execute(&mut *c)
                    .await
                    .map_err(db)?;
                let what = one("display_name", json!(old_name), json!(n));
                changed(c, actor, "user_updated", &uname, what).await?;
            }
            if let Some(a) = active {
                if is_admin && !a {
                    return Err(AppError::forbidden());
                }
                sqlx::query("UPDATE app_user SET active = ?2 WHERE id = ?1")
                    .bind(user.blob())
                    .bind(i64::from(a))
                    .execute(&mut *c)
                    .await
                    .map_err(db)?;
                if !a {
                    sqlx::query("DELETE FROM session WHERE user_id = ?1")
                        .bind(user.blob())
                        .execute(&mut *c)
                        .await
                        .map_err(db)?;
                }
                let kind = if a {
                    "user_reactivated"
                } else {
                    "user_deactivated"
                };
                let what = one("active", json!(was_active), json!(a));
                changed(c, actor, kind, &uname, what).await?;
            }
            if let Some(s) = self_posting {
                sqlx::query("UPDATE app_user SET self_posting = ?2 WHERE id = ?1")
                    .bind(user.blob())
                    .bind(i64::from(s))
                    .execute(&mut *c)
                    .await
                    .map_err(db)?;
                let kind = if s {
                    "self_posting_granted"
                } else {
                    "self_posting_revoked"
                };
                let what = one("self_posting", json!(was_self_posting), json!(s));
                changed(c, actor, kind, &uname, what).await?;
            }
            if let Some(codes) = role_codes {
                if is_admin {
                    return Err(AppError::forbidden());
                }
                sqlx::query("DELETE FROM user_role WHERE user_id = ?1")
                    .bind(user.blob())
                    .execute(&mut *c)
                    .await
                    .map_err(db)?;
                for code in codes {
                    assign_role(c, user, code).await?;
                }
                let new_roles = role_codes_of(c, user).await?;
                let what = one("roles", json!(old_roles), json!(new_roles));
                changed(c, actor, "user_roles_changed", &uname, what).await?;
            }
            if extra().unlock && col::<Option<String>>(&row, "locked_until")?.is_some() {
                sqlx::query(
                    "UPDATE app_user SET failed_attempts = 0, locked_until = NULL WHERE id = ?1",
                )
                .bind(user.blob())
                .execute(&mut *c)
                .await
                .map_err(db)?;
                let until: Option<String> = col(&row, "locked_until")?;
                let what = one("locked_until", json!(until), Value::Null);
                changed(c, actor, "user_unlocked", &uname, what).await?;
                auth::throttle().forget(&self.data_name(), &uname);
            }
            let mut over = auth::exceeding(&me, &added(&old_grants, &grants_of(c, user).await?));
            if self_posting == Some(true) && !me.self_posting {
                over.push(auth::SELF_POSTING.to_owned());
            }
            if !over.is_empty() {
                return Err(auth::grant_exceeds_own(&over));
            }
            Ok::<(), AppError>(())
        })
    }

    pub(crate) async fn list_users(&self, _actor: &Actor) -> Result<Vec<UserRow>, AppError> {
        let mut r = self.read().await?;
        let rows = sqlx::query("SELECT * FROM app_user ORDER BY username")
            .fetch_all(&mut *r)
            .await
            .map_err(db)?;
        let mut out = Vec::new();
        for u in &rows {
            let id = get_user_id(u, "id")?;
            out.push(UserRow {
                id: id.to_string(),
                username: col(u, "username")?,
                display_name: col(u, "display_name")?,
                is_admin: col::<i64>(u, "is_admin")? != 0,
                self_posting: col::<i64>(u, "self_posting")? != 0,
                active: col::<i64>(u, "active")? != 0,
                roles: role_codes_of(&mut r, id).await?,
            });
        }
        Ok(out)
    }

    pub async fn user_access(&self) -> Result<HashMap<String, UserAccess>, AppError> {
        let mut r = self.read().await?;
        let rows = sqlx::query("SELECT * FROM app_user")
            .fetch_all(&mut *r)
            .await
            .map_err(db)?;
        let mut out = HashMap::new();
        for u in &rows {
            let id = get_user_id(u, "id")?;
            let access = UserAccess {
                locked_until: if is_locked(u)? {
                    col(u, "locked_until")?
                } else {
                    None
                },
                all_branches: in_all_branches(u)?,
                branches: branch_codes_of(&mut r, id).await?,
            };
            out.insert(id.to_string(), access);
        }
        Ok(out)
    }

    pub async fn role_versions(&self) -> Result<HashMap<String, i64>, AppError> {
        let mut r = self.read().await?;
        let rows: Vec<(String, i64)> = sqlx::query_as("SELECT code, version FROM role")
            .fetch_all(&mut *r)
            .await
            .map_err(db)?;
        Ok(rows.into_iter().collect())
    }

    pub(crate) async fn list_roles(&self, _actor: &Actor) -> Result<Vec<RoleRow>, AppError> {
        let mut r = self.read().await?;
        let roles = sqlx::query("SELECT * FROM role ORDER BY code")
            .fetch_all(&mut *r)
            .await
            .map_err(db)?;
        let mut out = Vec::new();
        for ro in &roles {
            let id = get_role_id(ro, "id")?;
            let g: Vec<(String, i64)> = sqlx::query_as(
                "SELECT function, actions FROM role_grant WHERE role_id = ?1 ORDER BY function",
            )
            .bind(id.blob())
            .fetch_all(&mut *r)
            .await
            .map_err(db)?;
            out.push(RoleRow {
                code: col(ro, "code")?,
                name: col(ro, "name")?,
                is_admin: col::<i64>(ro, "is_admin")? != 0,
                grants: g
                    .into_iter()
                    .map(|(f, a)| (f, u16::try_from(a).unwrap_or(0)))
                    .collect(),
            });
        }
        Ok(out)
    }

    pub(crate) async fn set_role_grants(
        &self,
        actor: &Actor,
        role_code: &str,
        grants: &[(Function, Action)],
    ) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let me = current(c, actor, Function::Roles, Action::EDIT).await?;
            let r = sqlx::query("SELECT id, is_admin, version FROM role WHERE code = ?1")
                .bind(role_code)
                .fetch_optional(&mut *c)
                .await
                .map_err(db)?
                .ok_or_else(|| AppError::not_found("vai trò"))?;
            if col::<i64>(&r, "is_admin")? != 0 {
                return Err(AppError::forbidden());
            }
            let id = get_role_id(&r, "id")?;
            let held: Option<(i64,)> =
                sqlx::query_as("SELECT 1 FROM user_role WHERE user_id = ?1 AND role_id = ?2")
                    .bind(me.user_id.blob())
                    .bind(id.blob())
                    .fetch_optional(&mut *c)
                    .await
                    .map_err(db)?;
            if held.is_some() && !me.is_data_admin {
                return Err(own_role_change());
            }
            let version: i64 = col(&r, "version")?;
            if extra().expected_version.is_some_and(|v| v != version) {
                return Err(role_conflict(c, role_code, version).await?);
            }
            if role_code != CHIEF_ACCOUNTANT
                && grants
                    .iter()
                    .any(|(f, a)| LOCK_RIGHTS.contains(f) && !a.is_empty())
            {
                return Err(AppError::new(
                    ErrorKind::Forbidden,
                    "forbidden",
                    "Chỉ vai trò Quản trị dữ liệu và Kế toán trưởng được khóa, mở khóa sổ. Bỏ chọn Khóa kỳ, Mở khóa kỳ rồi cất lại.",
                ));
            }
            let old = role_grants(c, id).await?;
            let mut new: BTreeMap<Function, Action> = BTreeMap::new();
            for (f, a) in grants {
                *new.entry(*f).or_insert(Action::empty()) |= *a;
            }
            let over = auth::exceeding(&me, &added(&resolved(&old), &resolved(&new)));
            if !over.is_empty() {
                return Err(auth::grant_exceeds_own(&over));
            }
            if old == new {
                return Ok(());
            }
            sqlx::query("DELETE FROM role_grant WHERE role_id = ?1")
                .bind(id.blob())
                .execute(&mut *c)
                .await
                .map_err(db)?;
            for (f, a) in &new {
                sqlx::query(
                    "INSERT INTO role_grant (role_id, function, actions) VALUES (?1,?2,?3)",
                )
                .bind(id.blob())
                .bind(f.as_str())
                .bind(i64::from(a.bits()))
                .execute(&mut *c)
                .await
                .map_err(db)?;
            }
            sqlx::query("UPDATE role SET version = version + 1 WHERE id = ?1")
                .bind(id.blob())
                .execute(&mut *c)
                .await
                .map_err(db)?;
            let what = (named(&old), named(&new));
            changed(c, actor, "role_changed", role_code, what).await?;
            Ok::<(), AppError>(())
        })
    }
}

async fn current(
    c: &mut SqliteConnection,
    actor: &Actor,
    f: Function,
    a: Action,
) -> Result<Actor, AppError> {
    let row =
        sqlx::query("SELECT is_admin, self_posting FROM app_user WHERE id = ?1 AND active = 1")
            .bind(actor.user_id.blob())
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?
            .ok_or_else(AppError::unauthorized)?;
    let me = Actor::new(
        actor.user_id,
        &actor.username,
        col::<i64>(&row, "is_admin")? != 0 && actor.is_data_admin,
        col::<i64>(&row, "self_posting")? != 0,
        grants_of(c, actor.user_id).await?,
    );
    if actor.has(f, a) && me.has(f, a) {
        Ok(me)
    } else {
        Err(AppError::forbidden())
    }
}

const CHIEF_ACCOUNTANT: &str = "KTT";
const LOCK_RIGHTS: [Function; 2] = [Function::PeriodLock, Function::PeriodUnlock];

tokio::task_local! {
    static EXTRA: UserExtra;
}

#[derive(Clone, Debug, Default)]
pub struct UserExtra {
    pub unlock: bool,
    pub expected_version: Option<i64>,
    pub all_branches: bool,
    pub branches: Vec<String>,
}

pub async fn with_extra<F: Future>(extra: UserExtra, f: F) -> F::Output {
    EXTRA.scope(extra, f).await
}

fn extra() -> UserExtra {
    EXTRA.try_with(Clone::clone).unwrap_or_default()
}

async fn role_conflict(
    c: &mut SqliteConnection,
    role_code: &str,
    version: i64,
) -> Result<AppError, AppError> {
    let last: Option<(String, String)> = sqlx::query_as(
        "SELECT actor, at FROM audit_event WHERE kind = 'role_changed' AND subject = ?1 ORDER BY seq DESC LIMIT 1",
    )
    .bind(role_code)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    let (by, at) = last.unzip();
    Ok(AppError::conflict(
        "version_conflict",
        "Vai trò này vừa được người khác sửa. Tải bản mới rồi sửa tiếp.",
    )
    .with_details(json!({ "by": by, "at": at, "version": version })))
}

fn own_role_change() -> AppError {
    AppError::new(
        ErrorKind::Forbidden,
        "own_role_change",
        "Bạn không đổi được vai trò của chính mình. Nhờ người quản trị dữ liệu.",
    )
}

async fn account_exceeds(
    c: &mut SqliteConnection,
    me: &Actor,
    user: UserId,
) -> Result<Vec<String>, AppError> {
    if me.is_data_admin {
        return Ok(Vec::new());
    }
    let mut over = auth::exceeding(me, &grants_of(c, user).await?);
    let theirs = user_row(c, user).await?;
    if col::<i64>(&theirs, "self_posting")? != 0 && !me.self_posting {
        over.push(auth::SELF_POSTING.to_owned());
    }
    if !in_all_branches(&user_row(c, me.user_id).await?)? {
        if in_all_branches(&theirs)? {
            over.push("Mọi chi nhánh".to_owned());
        } else {
            let mine = branch_codes_of(c, me.user_id).await?;
            let theirs = branch_codes_of(c, user).await?;
            let more = theirs.iter().filter(|b| !mine.contains(b));
            over.extend(more.map(|b| format!("Chi nhánh {b}")));
        }
    }
    Ok(over)
}

fn in_all_branches(user: &SqliteRow) -> Result<bool, AppError> {
    Ok(col::<i64>(user, "is_admin")? != 0 || col::<i64>(user, "all_branches")? != 0)
}

async fn branch_codes_of(c: &mut SqliteConnection, user: UserId) -> Result<Vec<String>, AppError> {
    sqlx::query_scalar(
        "SELECT b.code FROM user_branch_access a JOIN branch b ON b.id = a.branch_id WHERE a.user_id = ?1 ORDER BY b.code",
    )
    .bind(user.blob())
    .fetch_all(&mut *c)
    .await
    .map_err(db)
}

async fn branches_named(c: &mut SqliteConnection, user: UserId) -> Result<Value, AppError> {
    if in_all_branches(&user_row(c, user).await?)? {
        return Ok(json!("Mọi chi nhánh"));
    }
    Ok(json!(branch_codes_of(c, user).await?))
}

async fn put_in_branches(c: &mut SqliteConnection, user: UserId) -> Result<(), AppError> {
    let want = extra();
    if want.all_branches {
        return Ok(());
    }
    if want.branches.is_empty() {
        let (n,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM branch WHERE active = 1")
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
        if n <= 1 {
            return Ok(());
        }
        return Err(AppError::bad_request(
            "invalid_input",
            "Công ty có nhiều chi nhánh. Chọn chi nhánh của người dùng, hoặc chọn Mọi chi nhánh.",
        ));
    }
    sqlx::query("UPDATE app_user SET all_branches = 0 WHERE id = ?1")
        .bind(user.blob())
        .execute(&mut *c)
        .await
        .map_err(db)?;
    for code in &want.branches {
        let done = sqlx::query(
            "INSERT INTO user_branch_access (user_id, branch_id) \
             SELECT ?1, id FROM branch WHERE code = ?2 COLLATE NOCASE AND active = 1 \
             ON CONFLICT (user_id, branch_id) DO UPDATE SET branch_id = excluded.branch_id",
        )
        .bind(user.blob())
        .bind(code.trim())
        .execute(&mut *c)
        .await
        .map_err(db)?;
        if done.rows_affected() == 0 {
            return Err(AppError::bad_request(
                "invalid_input",
                format!("Không có chi nhánh mã {} đang dùng.", code.trim()),
            ));
        }
    }
    Ok(())
}

fn added(
    old: &HashMap<Function, Action>,
    new: &HashMap<Function, Action>,
) -> HashMap<Function, Action> {
    new.iter()
        .map(|(f, a)| (*f, *a - old.get(f).copied().unwrap_or(Action::empty())))
        .collect()
}

fn resolved(grants: &BTreeMap<Function, Action>) -> HashMap<Function, Action> {
    let mut all: HashMap<Function, Action> = grants.iter().map(|(f, a)| (*f, *a)).collect();
    vab_domain::permission::resolve_children(&mut all);
    all
}

fn named(grants: &BTreeMap<Function, Action>) -> Value {
    let all: Map<String, Value> = grants
        .iter()
        .map(|(f, a)| (f.as_str().to_owned(), json!(auth::action_names(*a))))
        .collect();
    Value::Object(all)
}

fn one(field: &str, before: Value, after: Value) -> (Value, Value) {
    (json!({ field: before }), json!({ field: after }))
}

async fn changed(
    c: &mut SqliteConnection,
    actor: &Actor,
    event: &str,
    subject: &str,
    (before, after): (Value, Value),
) -> Result<(), AppError> {
    audit::append_change(c, &actor.username, event, subject, &before, &after).await?;
    Ok(())
}

async fn role_grants(
    c: &mut SqliteConnection,
    role: RoleId,
) -> Result<BTreeMap<Function, Action>, AppError> {
    let rows: Vec<(String, i64)> =
        sqlx::query_as("SELECT function, actions FROM role_grant WHERE role_id = ?1")
            .bind(role.blob())
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
    let mut out = BTreeMap::new();
    for (f, bits) in rows {
        if let Ok(f) = Function::parse(&f) {
            let bits = u16::try_from(bits).map_err(AppError::internal)?;
            out.insert(f, Action::from_bits_truncate(bits));
        }
    }
    Ok(out)
}

async fn user_row(c: &mut SqliteConnection, user: UserId) -> Result<SqliteRow, AppError> {
    sqlx::query("SELECT * FROM app_user WHERE id = ?1")
        .bind(user.blob())
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?
        .ok_or_else(|| AppError::not_found("người dùng"))
}

async fn role_codes_of(c: &mut SqliteConnection, user: UserId) -> Result<Vec<String>, AppError> {
    sqlx::query_scalar(
        "SELECT r.code FROM user_role ur JOIN role r ON r.id = ur.role_id WHERE ur.user_id = ?1 ORDER BY r.code",
    )
    .bind(user.blob())
    .fetch_all(&mut *c)
    .await
    .map_err(db)
}

fn same_codes(a: &[String], b: &[String]) -> bool {
    a.iter().collect::<BTreeSet<_>>() == b.iter().collect::<BTreeSet<_>>()
}

async fn assign_role(c: &mut SqliteConnection, user: UserId, code: &str) -> Result<(), AppError> {
    let r = sqlx::query("SELECT id, is_admin FROM role WHERE code = ?1")
        .bind(code)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?
        .ok_or_else(|| {
            AppError::bad_request("invalid_input", format!("Không có vai trò {code}."))
        })?;
    if col::<i64>(&r, "is_admin")? != 0 {
        return Err(AppError::forbidden());
    }
    sqlx::query("INSERT OR IGNORE INTO user_role (user_id, role_id) VALUES (?1, ?2)")
        .bind(user.blob())
        .bind(get_role_id(&r, "id")?.blob())
        .execute(&mut *c)
        .await
        .map_err(db)?;
    let _ = r.try_get::<Vec<u8>, _>("id");
    Ok(())
}

vab_app::users_ops!(impl_port);

impl Db {
    pub fn users(&self) -> vab_app::service::UsersService<'_, Db> {
        vab_app::service::UsersService::new(self)
    }
}
