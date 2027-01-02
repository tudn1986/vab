use crate::codec::*;
use crate::{Db, audit, db, in_tx};
use sqlx::SqliteConnection;
use vab_app::cash_control::CashControl;
use vab_app::{AppError, ErrorKind};
use vab_domain::ledger::{EntryDraft, EntryKind};
use vab_domain::permission::Actor;

async fn enabled(c: &mut SqliteConnection) -> Result<bool, AppError> {
    let v: i64 = sqlx::query_scalar("SELECT block_negative_cash FROM cash_control WHERE id = 1")
        .fetch_one(&mut *c)
        .await
        .map_err(db)?;
    Ok(v == 1)
}

pub(crate) async fn begin(c: &mut SqliteConnection) -> Result<(), AppError> {
    for sql in [
        "CREATE TEMP TABLE IF NOT EXISTS tx_cash (account BLOB NOT NULL, date TEXT NOT NULL, delta INTEGER NOT NULL, exempt INTEGER NOT NULL)",
        "DELETE FROM temp.tx_cash",
    ] {
        sqlx::query(sql).execute(&mut *c).await.map_err(db)?;
    }
    Ok(())
}

pub(crate) async fn record(c: &mut SqliteConnection, draft: &EntryDraft) -> Result<(), AppError> {
    if !enabled(c).await? {
        return Ok(());
    }
    let cash: Vec<Vec<u8>> = sqlx::query_scalar("SELECT id FROM account WHERE code LIKE '111%'")
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
    let exempt = matches!(draft.kind, EntryKind::Opening | EntryKind::Closing);
    for l in draft
        .lines
        .iter()
        .filter(|l| cash.contains(&l.account_id.blob()))
    {
        let delta = match l.side {
            vab_domain::account::Side::Debit => l.amount.get(),
            vab_domain::account::Side::Credit => -l.amount.get(),
        };
        sqlx::query(
            "INSERT INTO temp.tx_cash (account, date, delta, exempt) VALUES (?1, ?2, ?3, ?4)",
        )
        .bind(l.account_id.blob())
        .bind(d2s(draft.posting_date))
        .bind(delta)
        .bind(i64::from(exempt))
        .execute(&mut *c)
        .await
        .map_err(db)?;
    }
    Ok(())
}

pub(crate) async fn before_commit(c: &mut SqliteConnection) -> Result<(), AppError> {
    let accounts: Vec<(Vec<u8>, String)> = sqlx::query_as(
        "SELECT a.id, a.code FROM account a WHERE EXISTS (SELECT 1 FROM temp.tx_cash t WHERE t.account = a.id AND t.exempt = 0) ORDER BY a.code",
    )
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    for (id, code) in accounts {
        let rows: Vec<(String, i64, i64)> = sqlx::query_as(
            "SELECT date, SUM(book), SUM(own) FROM ( \
               SELECT e.posting_date AS date, CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END AS book, 0 AS own \
                 FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id WHERE e.voided = 0 AND l.account_id = ?1 \
               UNION ALL SELECT date, 0, delta FROM temp.tx_cash WHERE account = ?1 \
             ) GROUP BY date ORDER BY date",
        )
        .bind(&id)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        let (mut balance, mut own) = (0i64, 0i64);
        for (date, book, changed) in rows {
            balance += book;
            own += changed;
            if balance < 0 && own < 0 {
                return Err(AppError::new(
                    ErrorKind::Invariant,
                    "cash_negative",
                    format!(
                        "Quỹ tiền mặt (TK {code}) sẽ âm {} đồng vào ngày {date}. Hãy kiểm tra số tiền hoặc ngày ghi sổ, hoặc tắt kiểm soát quỹ ở Cài đặt nếu thật sự cần.",
                        -balance
                    ),
                ));
            }
        }
    }
    sqlx::query("DELETE FROM temp.tx_cash")
        .execute(&mut *c)
        .await
        .map_err(db)?;
    Ok(())
}

impl Db {
    pub(crate) async fn cash_control(&self, _actor: &Actor) -> Result<CashControl, AppError> {
        let mut c = self.write_conn().await?;
        Ok(CashControl {
            block_negative_cash: enabled(&mut c).await?,
        })
    }

    pub(crate) async fn set_cash_control(
        &self,
        actor: &Actor,
        input: &CashControl,
    ) -> Result<CashControl, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            sqlx::query("UPDATE cash_control SET block_negative_cash = ?1 WHERE id = 1")
                .bind(i64::from(input.block_negative_cash))
                .execute(&mut *c)
                .await
                .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "cash_control",
                &input.block_negative_cash.to_string(),
                "",
            )
            .await?;
            Ok::<(), AppError>(())
        })?;
        self.cash_control(actor).await
    }
}

vab_app::cashctl_ops!(impl_port);

impl Db {
    pub fn cashctl(&self) -> vab_app::service::CashctlService<'_, Db> {
        vab_app::service::CashctlService::new(self)
    }
}
