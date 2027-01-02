use super::docs::{FxTrialDoc, trial_doc};
use super::*;
use crate::ledger_read::LedgerSnapshot;
use sqlx::sqlite::SqlitePoolOptions;
use vab_domain::permission::{Action, Actor, Function};

pub struct FxTrial {
    pub doc_no: String,
    pub date: Date,
}

const SHADOW: &str = "CREATE TEMP TABLE fx_trial_entry AS SELECT * FROM main.ledger_entry WHERE 0;
    CREATE TEMP TABLE fx_trial_line AS SELECT * FROM main.ledger_line WHERE 0;
    CREATE TEMP VIEW ledger_entry AS SELECT * FROM main.ledger_entry UNION ALL SELECT * FROM temp.fx_trial_entry;
    CREATE TEMP VIEW ledger_line AS SELECT * FROM main.ledger_line UNION ALL SELECT * FROM temp.fx_trial_line;";

impl Db {
    pub async fn fx_trial_snapshot(
        &self,
        actor: &Actor,
        doc_id: &str,
    ) -> Result<(LedgerSnapshot, FxTrial), AppError> {
        if !actor.has(Function::FxRevaluation, Action::USE) {
            return Err(AppError::forbidden());
        }
        if self.guard.is_some() || self.scope.is_some() {
            return Err(AppError::new(
                ErrorKind::Forbidden,
                "branch_forbidden",
                "Báo cáo thử đánh giá lại ngoại tệ lập trên số của toàn công ty: bỏ lọc chi nhánh rồi lập lại.",
            ));
        }
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(crate::options(&self.path, false, true))
            .await
            .map_err(db)?;
        let mut tx = pool.begin().await.map_err(db)?;
        let FxTrialDoc {
            doc_no,
            date,
            computed,
            mode,
        } = trial_doc(&mut tx, doc_id).await?;
        sqlx::raw_sql(SHADOW).execute(&mut *tx).await.map_err(db)?;
        if !computed.adjustments().is_empty() {
            let mut draft = build_entry(&mut tx, &computed, &mode, false, true).await?;
            draft.voucher_no = Some(doc_no.clone());
            insert_shadow(&mut tx, &draft, actor).await?;
        }
        let snap = Db::snapshot_on(tx, actor.has(Function::Payroll, Action::USE));
        Ok((snap, FxTrial { doc_no, date }))
    }
}

async fn insert_shadow(
    c: &mut SqliteConnection,
    draft: &EntryDraft,
    actor: &Actor,
) -> Result<(), AppError> {
    draft.check_balanced()?;
    let id = LedgerEntryId::new();
    sqlx::query(
        "INSERT INTO temp.fx_trial_entry (id, entry_no, kind, voucher_no, period_id, posting_date, source, source_key, \
         reason, voided, posted_by, posted_at, sealed) \
         VALUES (?1, (SELECT next FROM main.entry_counter WHERE id = 1), ?2, ?3, ?4, ?5, ?6, ?7, '', 0, ?8, ?9, 1)",
    )
    .bind(id.blob())
    .bind(draft.kind.as_str())
    .bind(draft.voucher_no.clone())
    .bind(draft.period_id.blob())
    .bind(d2s(draft.posting_date))
    .bind(&draft.source)
    .bind(&draft.source_key)
    .bind(actor.user_id.blob())
    .bind(t2s(now()))
    .execute(&mut *c)
    .await
    .map_err(db)?;
    for (i, l) in draft.lines.iter().enumerate() {
        sqlx::query(
            "INSERT INTO temp.fx_trial_line (entry_id, line_no, account_id, side, amount, contra_account_id, object_id, \
             memo, fc_currency, fc_original) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
        )
        .bind(id.blob())
        .bind(i64::try_from(i + 1).map_err(AppError::internal)?)
        .bind(l.account_id.blob())
        .bind(l.side.as_char().to_string())
        .bind(l.amount.get())
        .bind(l.contra_account_id.map(|v| v.blob()))
        .bind(l.object_id.map(|v| v.blob()))
        .bind(&l.memo)
        .bind(l.fx.as_ref().map(|f| f.currency.to_string()))
        .bind(l.fx.as_ref().map(|f| f.original))
        .execute(&mut *c)
        .await
        .map_err(db)?;
    }
    Ok(())
}
