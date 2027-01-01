use crate::codec::{now, t2s};
use crate::{Db, db};
use sha2::{Digest, Sha256};
use sqlx::SqliteConnection;
use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use vab_app::AppError;

pub const KEEP_DAYS: i64 = 30;

#[derive(Clone, Debug)]
pub struct RequestKey {
    pub user_id: String,
    pub route: String,
    pub key: String,
    pub body_sha256: String,
}

pub fn body_hash(query: Option<&str>, body: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(query.unwrap_or_default().as_bytes());
    h.update([0]);
    h.update(body);
    hex::encode(h.finalize())
}

struct Running {
    req: RequestKey,
    recorded: AtomicBool,
}

tokio::task_local! {
    static RUNNING: Running;
    static CONFIRM_PENDING: ();
}

pub async fn scope<F: Future>(req: RequestKey, f: F) -> (F::Output, bool) {
    let running = Running {
        req,
        recorded: AtomicBool::new(false),
    };
    RUNNING
        .scope(running, async {
            let out = f.await;
            let recorded = RUNNING.with(|r| r.recorded.load(Ordering::Acquire));
            (out, recorded)
        })
        .await
}

pub async fn confirm_pending_scope<F: Future>(f: F) -> F::Output {
    CONFIRM_PENDING.scope((), f).await
}

pub fn pending_confirmed() -> bool {
    CONFIRM_PENDING.try_with(|()| ()).is_ok()
}

fn already_done() -> AppError {
    AppError::conflict(
        "request_already_done",
        "Yêu cầu này đã được ghi từ trước. Tải lại màn hình để xem kết quả trước khi làm lại.",
    )
}

pub(crate) async fn stamp(c: &mut SqliteConnection) -> Result<bool, AppError> {
    let Ok(Some(req)) =
        RUNNING.try_with(|r| (!r.recorded.load(Ordering::Acquire)).then(|| r.req.clone()))
    else {
        return Ok(false);
    };
    let done = sqlx::query(
        "INSERT OR IGNORE INTO request_log (user_id, route, key, body_sha256, created_at) VALUES (?1,?2,?3,?4,?5)",
    )
    .bind(&req.user_id)
    .bind(&req.route)
    .bind(&req.key)
    .bind(&req.body_sha256)
    .bind(t2s(now()))
    .execute(&mut *c)
    .await
    .map_err(db)?;
    if done.rows_affected() == 0 {
        return Err(already_done());
    }
    Ok(true)
}

pub(crate) fn mark_recorded() {
    let _ = RUNNING.try_with(|r| r.recorded.store(true, Ordering::Release));
}

impl Db {
    pub async fn request_lookup(
        &self,
        req: &RequestKey,
    ) -> Result<Option<(String, Option<String>)>, AppError> {
        let mut c = self.read().await?;
        sqlx::query_as(
            "SELECT body_sha256, response FROM request_log WHERE user_id = ?1 AND route = ?2 AND key = ?3 AND created_at >= ?4",
        )
        .bind(&req.user_id)
        .bind(&req.route)
        .bind(&req.key)
        .bind(t2s(now() - time::Duration::days(KEEP_DAYS)))
        .fetch_optional(&mut *c)
        .await
        .map_err(db)
    }

    pub async fn request_finish(
        &self,
        req: &RequestKey,
        response: &str,
        recorded: bool,
    ) -> Result<(), AppError> {
        let mut c = self.write_conn().await?;
        let sql = if recorded {
            "UPDATE request_log SET response = ?5 WHERE user_id = ?1 AND route = ?2 AND key = ?3 AND body_sha256 = ?4"
        } else {
            "INSERT OR REPLACE INTO request_log (user_id, route, key, body_sha256, response, created_at) VALUES (?1,?2,?3,?4,?5,?6)"
        };
        sqlx::query(sql)
            .bind(&req.user_id)
            .bind(&req.route)
            .bind(&req.key)
            .bind(&req.body_sha256)
            .bind(response)
            .bind(t2s(now()))
            .execute(&mut *c)
            .await
            .map_err(db)?;
        Ok(())
    }

    pub async fn request_log_prune(&self) -> Result<u64, AppError> {
        let mut c = self.write_conn().await?;
        let done = sqlx::query("DELETE FROM request_log WHERE created_at < ?1")
            .bind(t2s(now() - time::Duration::days(KEEP_DAYS)))
            .execute(&mut *c)
            .await
            .map_err(db)?;
        Ok(done.rows_affected())
    }
}
