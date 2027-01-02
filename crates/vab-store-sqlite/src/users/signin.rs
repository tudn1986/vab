use super::{LoginResult, Session, grants_of, user_row};
use crate::codec::*;
use crate::{Db, audit, db, in_tx};
use sqlx::SqliteConnection;
use sqlx::sqlite::SqliteRow;
use std::net::IpAddr;
use time::Duration;
use tokio::sync::Semaphore;
use vab_app::auth::TryKey;
use vab_app::{AppError, ErrorKind, auth};
use vab_domain::UserId;
use vab_domain::permission::Actor;

pub struct ActiveUser {
    pub name: String,
    pub idle_minutes: u32,
}

fn bad_credentials() -> AppError {
    AppError::new(
        ErrorKind::Unauthorized,
        "invalid_credentials",
        "Tên đăng nhập hoặc mật khẩu không đúng. Nếu đã nhập sai nhiều lần, chờ 15 phút rồi thử lại hoặc nhờ người quản trị mở khóa.",
    )
}

const NO_ONE: &str = "$argon2id$v=19$m=19456,t=2,p=1$AAAAAAAAAAAAAAAAAAAAAA$AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";

const UNKNOWN_NAME: &str = "(tên không có)";
const NOT_SIGNED_IN: &str = "(chưa đăng nhập)";

const CHANGING: &str = "đổi mật khẩu";

static PASSWORD_SLOTS: Semaphore = Semaphore::const_new(4);

async fn hashing<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, AppError> {
    let slot = PASSWORD_SLOTS.acquire().await.map_err(AppError::internal)?;
    tokio::task::spawn_blocking(move || {
        let _slot = slot;
        work()
    })
    .await
    .map_err(AppError::internal)
}

async fn password_matches(pw: &str, stored: &str) -> Result<bool, AppError> {
    let (pw, stored) = (pw.to_owned(), stored.to_owned());
    hashing(move || auth::verify_password(&pw, &stored)).await
}

pub(super) async fn hashed(pw: &str) -> Result<String, AppError> {
    let pw = pw.to_owned();
    hashing(move || auth::hash_password(&pw)).await?
}

impl Db {
    pub async fn login(&self, username: &str, password: &str) -> Result<LoginResult, AppError> {
        self.login_from(username, password, None).await
    }

    pub async fn login_from(
        &self,
        username: &str,
        password: &str,
        ip: Option<IpAddr>,
    ) -> Result<LoginResult, AppError> {
        let source = ip.map(auth::source_name).unwrap_or_default();
        let data = self.data_name();
        let by_name = TryKey::name(&data, &source, username);
        let by_source = TryKey::source(&data, &source);
        let mut r = self.read().await?;
        let row = sqlx::query("SELECT * FROM app_user WHERE username = ?1")
            .bind(username.trim())
            .fetch_optional(&mut *r)
            .await
            .map_err(db)?;
        let full = auth::throttle().is_full(&by_name, auth::TRIES_PER_NAME, now());
        let known = !full && known_source(&mut r, username.trim(), &source).await?;
        drop(r);
        let from_source =
            !full && auth::throttle().admit(&by_source, auth::TRIES_PER_SOURCE, now());
        let admitted =
            (from_source || known) && auth::throttle().admit(&by_name, auth::TRIES_PER_NAME, now());
        let uname: String = match &row {
            Some(u) => col(u, "username")?,
            None => UNKNOWN_NAME.to_owned(),
        };
        if !admitted {
            self.record_failure(None, &uname, &source).await?;
            return Err(bad_credentials());
        }
        let hash: String = match &row {
            Some(u) => col(u, "password_hash")?,
            None => NO_ONE.to_owned(),
        };
        let matches = password_matches(password, &hash).await?;
        let locked = match &row {
            Some(u) => is_locked(u)? && !known,
            None => true,
        };
        let result = match &row {
            Some(u) if matches && !locked => {
                self.sign_in(get_user_id(u, "id")?, &hash, &source, known)
                    .await
            }
            _ => Err(bad_credentials()),
        };
        match &result {
            Ok(_) => {
                let mut tries = auth::throttle();
                tries.clear(&by_name);
                tries.refund(&by_source);
            }
            Err(e) if e.code == "invalid_credentials" => {
                let user = match &row {
                    Some(u) => Some(get_user_id(u, "id")?),
                    None => None,
                };
                self.record_failure(user, &uname, &source).await?;
            }
            Err(_) => {
                let mut tries = auth::throttle();
                tries.refund(&by_name);
                tries.refund(&by_source);
            }
        }
        result
    }

    pub(super) fn data_name(&self) -> String {
        self.path.display().to_string()
    }

    async fn record_failure(
        &self,
        user: Option<UserId>,
        uname: &str,
        source: &str,
    ) -> Result<(), AppError> {
        let key = TryKey::name(&self.data_name(), source, uname);
        let log = auth::throttle().log_failure(&key, now());
        if user.is_none() && log.is_none() {
            return Ok(());
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            if let Some(id) = user {
                count_failure(c, id, uname).await?;
            }
            if let Some(more) = log {
                log_failed(c, uname, source, more).await?;
            }
            Ok::<(), AppError>(())
        })
    }

    async fn sign_in(
        &self,
        user: UserId,
        hash: &str,
        source: &str,
        known: bool,
    ) -> Result<LoginResult, AppError> {
        let token = auth::new_token()?;
        let unlogged = auth::throttle().take_unlogged(&self.data_name(), now());
        in_tx!(self, |tx| {
            let c = tx.c();
            let row = sqlx::query(
                "SELECT * FROM app_user WHERE id = ?1 AND active = 1 AND password_hash = ?2",
            )
            .bind(user.blob())
            .bind(hash)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?
            .ok_or_else(bad_credentials)?;
            if is_locked(&row)? && !known {
                return Err(bad_credentials());
            }
            sqlx::query(
                "UPDATE app_user SET failed_attempts = 0, locked_until = NULL \
                 WHERE id = ?1 AND (locked_until IS NULL OR locked_until <= ?2)",
            )
            .bind(user.blob())
            .bind(t2s(now()))
            .execute(&mut *c)
            .await
            .map_err(db)?;
            prune_sessions(c).await?;
            for (from, who, times) in &unlogged {
                log_failed(c, who, from, *times).await?;
            }
            open_session(c, &row, &token, source).await
        })
    }

    pub async fn authenticate(&self, token: &str) -> Result<Session, AppError> {
        let hash = auth::token_hash(token);
        let mut r = self.read().await?;
        let row = sqlx::query(
            "SELECT s.last_used_at, s.created_at AS signed_in_at, u.* FROM session s JOIN app_user u ON u.id = s.user_id WHERE s.token_hash = ?1",
        )
        .bind(&hash)
        .fetch_optional(&mut *r)
        .await
        .map_err(db)?
        .ok_or_else(AppError::unauthorized)?;
        if col::<i64>(&row, "active")? == 0 {
            return Err(AppError::unauthorized());
        }
        let last = s2t(&col::<String>(&row, "last_used_at")?)?;
        let signed_in = s2t(&col::<String>(&row, "signed_in_at")?)?;
        if now() - last > Duration::hours(auth::SESSION_IDLE_HOURS)
            || now() - signed_in > Duration::hours(auth::SESSION_MAX_HOURS)
        {
            return Err(AppError::unauthorized());
        }
        let id = get_user_id(&row, "id")?;
        let grants = grants_of(&mut r, id).await?;
        let actor = Actor::new(
            id,
            &col::<String>(&row, "username")?,
            col::<i64>(&row, "is_admin")? != 0,
            col::<i64>(&row, "self_posting")? != 0,
            grants,
        );
        let session = Session {
            actor,
            display_name: col(&row, "display_name")?,
            must_change_password: col::<i64>(&row, "must_change_password")? != 0,
        };
        drop(r);
        if now() - last > Duration::minutes(1) {
            let mut tx = self.begin().await?;
            sqlx::query("UPDATE session SET last_used_at = ?2 WHERE token_hash = ?1")
                .bind(&hash)
                .bind(t2s(now()))
                .execute(tx.c())
                .await
                .map_err(db)?;
            tx.commit().await?;
        }
        Ok(session)
    }

    pub async fn active_users(
        &self,
        minutes: i64,
        except_token: &str,
    ) -> Result<Vec<ActiveUser>, AppError> {
        let mut r = self.read().await?;
        let rows: Vec<(String, String, String)> = sqlx::query_as(
            "SELECT u.display_name, u.username, MAX(s.last_used_at) FROM session s JOIN app_user u ON u.id = s.user_id \
             WHERE u.active = 1 AND s.last_used_at >= ?1 AND s.token_hash <> ?2 GROUP BY u.id ORDER BY u.username",
        )
        .bind(t2s(now() - Duration::minutes(minutes)))
        .bind(auth::token_hash(except_token))
        .fetch_all(&mut *r)
        .await
        .map_err(db)?;
        rows.into_iter()
            .map(|(display, username, last)| {
                let idle = (now() - s2t(&last)?).whole_minutes().max(0);
                Ok(ActiveUser {
                    name: if display.trim().is_empty() {
                        username
                    } else {
                        display
                    },
                    idle_minutes: u32::try_from(idle).unwrap_or(u32::MAX),
                })
            })
            .collect()
    }

    pub async fn logout(&self, token: &str) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            sqlx::query("DELETE FROM session WHERE token_hash = ?1")
                .bind(auth::token_hash(token))
                .execute(tx.c())
                .await
                .map_err(db)?;
            Ok::<(), AppError>(())
        })
    }

    pub async fn change_password(
        &self,
        user: UserId,
        old: &str,
        new: &str,
    ) -> Result<LoginResult, AppError> {
        let (hash, uname): (String, String) = {
            let mut r = self.read().await?;
            sqlx::query_as("SELECT password_hash, username FROM app_user WHERE id = ?1")
                .bind(user.blob())
                .fetch_optional(&mut *r)
                .await
                .map_err(db)?
                .ok_or_else(|| AppError::not_found("người dùng"))?
        };
        auth::check_new_password(&uname, old, new)?;
        let tries = TryKey::name(&self.data_name(), CHANGING, &uname);
        if !auth::throttle().admit(&tries, auth::TRIES_OWN_PASSWORD, now()) {
            return Err(AppError::new(
                ErrorKind::Unauthorized,
                "account_locked",
                "Nhập sai mật khẩu đang dùng quá nhiều lần. Chờ 15 phút rồi thử lại, hoặc nhờ người quản trị đặt lại mật khẩu.",
            ));
        }
        if !password_matches(old, &hash).await? {
            self.record_failure(None, &uname, CHANGING).await?;
            return Err(AppError::new(
                ErrorKind::Unauthorized,
                "invalid_credentials",
                "Mật khẩu đang dùng không đúng.",
            ));
        }
        auth::throttle().clear(&tries);
        let new_hash = hashed(new).await?;
        let token = auth::new_token()?;
        in_tx!(self, |tx| {
            let c = tx.c();
            let done = sqlx::query(
                "UPDATE app_user SET password_hash = ?2, must_change_password = 0 \
                 WHERE id = ?1 AND active = 1 AND password_hash = ?3",
            )
            .bind(user.blob())
            .bind(&new_hash)
            .bind(&hash)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            if done.rows_affected() == 0 {
                return Err(bad_credentials());
            }
            sqlx::query("DELETE FROM session WHERE user_id = ?1")
                .bind(user.blob())
                .execute(&mut *c)
                .await
                .map_err(db)?;
            audit::append(c, &uname, "password_changed", &uname, "").await?;
            let row = user_row(c, user).await?;
            open_session(c, &row, &token, "").await
        })
    }
}

pub(super) fn is_locked(user: &SqliteRow) -> Result<bool, AppError> {
    let until: Option<String> = col(user, "locked_until")?;
    let until = until.map(|s| s2t(&s)).transpose()?;
    Ok(until.is_some_and(|t| t > now()))
}

async fn count_failure(
    c: &mut SqliteConnection,
    user: UserId,
    uname: &str,
) -> Result<(), AppError> {
    let t = now();
    let fails: Option<i64> = sqlx::query_scalar(
        "UPDATE app_user SET failed_attempts = failed_attempts + 1 \
         WHERE id = ?1 AND (locked_until IS NULL OR locked_until <= ?2) RETURNING failed_attempts",
    )
    .bind(user.blob())
    .bind(t2s(t))
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    if fails.is_none_or(|n| n < auth::MAX_FAILED_ATTEMPTS) {
        return Ok(());
    }
    sqlx::query("UPDATE app_user SET failed_attempts = 0, locked_until = ?2 WHERE id = ?1")
        .bind(user.blob())
        .bind(t2s(t + Duration::minutes(auth::LOCKOUT_MINUTES)))
        .execute(&mut *c)
        .await
        .map_err(db)?;
    audit::append(c, uname, "login_locked", uname, "5 lần sai").await?;
    Ok(())
}

async fn log_failed(
    c: &mut SqliteConnection,
    uname: &str,
    source: &str,
    more: u32,
) -> Result<(), AppError> {
    let from = if source.is_empty() {
        "không rõ máy"
    } else {
        source
    };
    let detail = if more > 0 {
        format!("{from}; thêm {more} lần kể từ dòng trước")
    } else {
        from.to_owned()
    };
    audit::append(c, NOT_SIGNED_IN, "login_failed", uname, &detail).await?;
    Ok(())
}

async fn known_source(
    c: &mut SqliteConnection,
    username: &str,
    source: &str,
) -> Result<bool, AppError> {
    let (known,): (i64,) = sqlx::query_as(
        "SELECT ?2 <> '' AND EXISTS (SELECT 1 FROM audit_event WHERE seq > (SELECT MAX(seq) FROM audit_event) - 10000 \
         AND kind = 'login' AND subject = ?1 COLLATE NOCASE AND detail = ?2)",
    )
    .bind(username)
    .bind(source)
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    Ok(known != 0)
}

async fn prune_sessions(c: &mut SqliteConnection) -> Result<(), AppError> {
    let t = now();
    sqlx::query("DELETE FROM session WHERE last_used_at < ?1 OR created_at < ?2")
        .bind(t2s(t - Duration::hours(auth::SESSION_IDLE_HOURS)))
        .bind(t2s(t - Duration::hours(auth::SESSION_MAX_HOURS)))
        .execute(&mut *c)
        .await
        .map_err(db)?;
    Ok(())
}

async fn open_session(
    c: &mut SqliteConnection,
    user: &SqliteRow,
    token: &str,
    source: &str,
) -> Result<LoginResult, AppError> {
    let id = get_user_id(user, "id")?;
    let username: String = col(user, "username")?;
    sqlx::query(
        "INSERT INTO session (token_hash, user_id, created_at, last_used_at) VALUES (?1,?2,?3,?3)",
    )
    .bind(auth::token_hash(token))
    .bind(id.blob())
    .bind(t2s(now()))
    .execute(&mut *c)
    .await
    .map_err(db)?;
    audit::append(c, &username, "login", &username, source).await?;
    Ok(LoginResult {
        token: token.to_owned(),
        user_id: id.to_string(),
        username,
        display_name: col(user, "display_name")?,
        must_change_password: col::<i64>(user, "must_change_password")? != 0,
        is_admin: col::<i64>(user, "is_admin")? != 0,
    })
}
