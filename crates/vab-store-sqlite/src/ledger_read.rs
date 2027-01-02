use crate::codec::*;
use crate::{Db, db};
use sqlx::{Sqlite, Transaction};
use time::Date;
use tokio::sync::Mutex;
use vab_app::AppError;
use vab_app::admin::VerifyReport;
use vab_app::ledger_read::*;
use vab_app::notetext::{NoteFacts, NoteTextRow};
use vab_domain::dates::format_date;
type R<T> = Result<T, AppError>;
use vab_domain::period::{FiscalYear, Period};
use vab_domain::permission::{Action, Actor, Function};
use vab_domain::{AccountId, DimKind, ObjectId, PeriodId};

const SIGNED: &str = "CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END";

fn like(prefix: &str) -> String {
    format!("{}%", prefix.replace(['%', '_'], ""))
}

pub struct LedgerSnapshot {
    pub(crate) tx: Mutex<Transaction<'static, Sqlite>>,
    scoped: bool,
    sees_payroll: bool,
    pay: tokio::sync::OnceCell<payroll::PayEntries>,
    notes: Option<delegate::Notes>,
}

pub(crate) const TURNOVER_ONLY: &str = " e.kind NOT IN ('closing', 'opening') AND a.code NOT LIKE '911%' \
     AND NOT EXISTS (SELECT 1 FROM account x WHERE x.id = l.contra_account_id AND (x.code LIKE '911%' \
         OR (x.code LIKE '511%' AND a.code LIKE '521%') OR (x.code LIKE '521%' AND a.code LIKE '511%'))) ";

fn vid(r: &sqlx::sqlite::SqliteRow) -> Result<Option<String>, AppError> {
    Ok(opt_blob_id(r, "vid", vab_domain::VoucherId::from_uuid)?.map(|v| v.to_string()))
}

impl Db {
    pub async fn ledger_snapshot(&self) -> Result<LedgerSnapshot, AppError> {
        self.open_snapshot(false).await
    }

    pub async fn ledger_snapshot_for(&self, actor: &Actor) -> Result<LedgerSnapshot, AppError> {
        self.open_snapshot(actor.has(Function::Payroll, Action::USE))
            .await
    }

    pub(crate) fn snapshot_on(
        tx: Transaction<'static, Sqlite>,
        sees_payroll: bool,
    ) -> LedgerSnapshot {
        LedgerSnapshot {
            tx: Mutex::new(tx),
            scoped: false,
            sees_payroll,
            pay: tokio::sync::OnceCell::new(),
            notes: None,
        }
    }

    async fn open_snapshot(&self, sees_payroll: bool) -> Result<LedgerSnapshot, AppError> {
        let mut tx = self.reader_pool().begin().await.map_err(db)?;
        crate::branch::apply_scope(&mut tx, self.scope.as_ref(), self.guard.is_some()).await?;
        Ok(LedgerSnapshot {
            tx: Mutex::new(tx),
            scoped: self.scope.is_some() || self.guard.is_some(),
            sees_payroll,
            pay: tokio::sync::OnceCell::new(),
            notes: None,
        })
    }
}

impl LedgerRead for LedgerSnapshot {
    async fn accounts(&self) -> Result<Vec<AccountNode>, AppError> {
        let mut tx = self.tx.lock().await;
        let rows = sqlx::query(
            "SELECT id, code, name, level, parent_id, nature, object_kind FROM account ORDER BY code",
        )
        .fetch_all(&mut **tx)
        .await
        .map_err(db)?;
        rows.iter()
            .map(|a| {
                let nature: String = col(a, "nature")?;
                let ok: Option<String> = col(a, "object_kind")?;
                Ok(AccountNode {
                    id: get_account_id(a, "id")?,
                    code: col(a, "code")?,
                    name: col(a, "name")?,
                    level: u8::try_from(col::<i64>(a, "level")?).map_err(AppError::internal)?,
                    parent: opt_blob_id(a, "parent_id", AccountId::from_uuid)?,
                    both_object: nature == "both" && ok.is_some(),
                })
            })
            .collect()
    }

    async fn account_movements(
        &self,
        from: Date,
        to: Date,
        include_voided: bool,
    ) -> Result<Vec<AccountMovement>, AppError> {
        let mut tx = self.tx.lock().await;
        let sql = crate::sqlsafe::sql(&[
            "SELECT l.account_id AS aid, \
             SUM(CASE WHEN e.kind = 'opening' OR e.posting_date < ?1 THEN ",
            SIGNED,
            " ELSE 0 END) AS open_net, \
             SUM(CASE WHEN e.kind <> 'opening' AND e.posting_date >= ?1 AND l.side = 'D' THEN l.amount ELSE 0 END) AS pd, \
             SUM(CASE WHEN e.kind <> 'opening' AND e.posting_date >= ?1 AND l.side = 'C' THEN l.amount ELSE 0 END) AS pc \
             FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id \
             WHERE e.posting_date <= ?2 AND (?3 = 1 OR e.voided = 0) GROUP BY l.account_id",
        ]);
        let rows = sqlx::query(sql)
            .bind(format_date(from))
            .bind(format_date(to))
            .bind(i64::from(include_voided))
            .fetch_all(&mut **tx)
            .await
            .map_err(db)?;
        movements(&rows)
    }

    async fn object_movements(
        &self,
        from: Date,
        to: Date,
        include_voided: bool,
    ) -> Result<Vec<AccountMovement>, AppError> {
        let mut tx = self.tx.lock().await;
        let sql = crate::sqlsafe::sql(&[
            "SELECT l.account_id AS aid, l.object_id AS oid, \
             SUM(CASE WHEN e.kind = 'opening' OR e.posting_date < ?1 THEN ",
            SIGNED,
            " ELSE 0 END) AS open_net, \
             SUM(CASE WHEN e.kind <> 'opening' AND e.posting_date >= ?1 AND l.side = 'D' THEN l.amount ELSE 0 END) AS pd, \
             SUM(CASE WHEN e.kind <> 'opening' AND e.posting_date >= ?1 AND l.side = 'C' THEN l.amount ELSE 0 END) AS pc \
             FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
             WHERE a.nature = 'both' AND a.object_kind IS NOT NULL AND e.posting_date <= ?2 AND (?3 = 1 OR e.voided = 0) \
             GROUP BY l.account_id, l.object_id",
        ]);
        let rows = sqlx::query(sql)
            .bind(format_date(from))
            .bind(format_date(to))
            .bind(i64::from(include_voided))
            .fetch_all(&mut **tx)
            .await
            .map_err(db)?;
        movements(&rows)
    }

    async fn journal_lines(
        &self,
        from: Date,
        to: Date,
        include_voided: bool,
    ) -> Result<Vec<JournalLine>, AppError> {
        let mut tx = self.tx.lock().await;
        let rows = sqlx::query(
            "SELECT e.entry_no, e.posting_date, COALESCE(v.voucher_no, e.voucher_no) AS voucher_no, e.voucher_id AS vid, v.voucher_type AS vtype, v.voucher_date, l.memo, a.code, ca.code AS contra, l.side, l.amount, e.kind AS kind \
             FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
             LEFT JOIN account ca ON ca.id = l.contra_account_id \
             LEFT JOIN voucher v ON v.id = e.voucher_id \
             WHERE e.posting_date BETWEEN ?1 AND ?2 AND (?3 = 1 OR e.voided = 0) ORDER BY e.posting_date, e.entry_no, l.line_no",
        )
        .bind(format_date(from))
        .bind(format_date(to))
        .bind(i64::from(include_voided))
        .fetch_all(&mut **tx)
        .await
        .map_err(db)?;
        let list = rows
            .iter()
            .map(|r| {
                let line = JournalLine {
                    entry_no: col(r, "entry_no")?,
                    posting_date: col(r, "posting_date")?,
                    voucher_no: col(r, "voucher_no")?,
                    voucher_id: vid(r)?,
                    voucher_type: col(r, "vtype")?,
                    voucher_date: col(r, "voucher_date")?,
                    memo: col(r, "memo")?,
                    account_code: col(r, "code")?,
                    debit_side: col::<String>(r, "side")? == "D",
                    amount: col(r, "amount")?,
                    kind: col(r, "kind")?,
                };
                Ok((line, col::<Option<String>>(r, "contra")?))
            })
            .collect::<R<Vec<_>>>()?;
        let list = match self.pay_entries(&mut tx).await? {
            None => list,
            Some(p) => p.fold(
                list,
                |(l, contra)| PayKey {
                    entry_no: l.entry_no,
                    account: &l.account_code,
                    contra: contra.as_deref(),
                    debit_side: l.debit_side,
                    currency: None,
                },
                |(l, _)| payroll::MEMO.clone_into(&mut l.memo),
                |(a, _), (b, _)| a.amount += b.amount,
            ),
        };
        Ok(list.into_iter().map(|(l, _)| l).collect())
    }

    async fn opening_net(
        &self,
        prefix: &str,
        from: Date,
        to: Date,
        include_voided: bool,
    ) -> Result<i64, AppError> {
        let mut tx = self.tx.lock().await;
        let sql = crate::sqlsafe::sql(&[
            "SELECT COALESCE(SUM(",
            SIGNED,
            "), 0) AS net FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id \
             JOIN account a ON a.id = l.account_id WHERE a.code LIKE ?1 AND (e.kind = 'opening' OR e.posting_date < ?2) \
             AND e.posting_date <= ?3 AND (?4 = 1 OR e.voided = 0)",
        ]);
        let open: (i64,) = sqlx::query_as(sql)
            .bind(like(prefix))
            .bind(format_date(from))
            .bind(format_date(to))
            .bind(i64::from(include_voided))
            .fetch_one(&mut **tx)
            .await
            .map_err(db)?;
        Ok(open.0)
    }

    async fn ledger_lines(
        &self,
        prefix: &str,
        from: Date,
        to: Date,
        include_voided: bool,
    ) -> Result<Vec<LedgerLine>, AppError> {
        let mut tx = self.tx.lock().await;
        let rows = sqlx::query(
            "SELECT e.entry_no, e.posting_date, COALESCE(v.voucher_no, e.voucher_no) AS voucher_no, e.voucher_id AS vid, v.voucher_type AS vtype, l.memo, a.code, ca.code AS contra, l.side, l.amount \
             FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
             LEFT JOIN account ca ON ca.id = l.contra_account_id LEFT JOIN voucher v ON v.id = e.voucher_id \
             WHERE a.code LIKE ?1 AND e.kind <> 'opening' AND e.posting_date BETWEEN ?2 AND ?3 AND (?4 = 1 OR e.voided = 0) \
             ORDER BY e.posting_date, e.entry_no, l.line_no",
        )
        .bind(like(prefix))
        .bind(format_date(from))
        .bind(format_date(to))
        .bind(i64::from(include_voided))
        .fetch_all(&mut **tx)
        .await
        .map_err(db)?;
        let list = rows
            .iter()
            .map(|r| {
                Ok(LedgerLine {
                    entry_no: col(r, "entry_no")?,
                    posting_date: col(r, "posting_date")?,
                    voucher_no: col(r, "voucher_no")?,
                    memo: col(r, "memo")?,
                    account_code: col(r, "code")?,
                    contra_code: col(r, "contra")?,
                    voucher_id: vid(r)?,
                    voucher_type: col(r, "vtype")?,
                    debit_side: col::<String>(r, "side")? == "D",
                    amount: col(r, "amount")?,
                })
            })
            .collect::<R<Vec<_>>>()?;
        Ok(match self.pay_entries(&mut tx).await? {
            None => list,
            Some(p) => p.fold(
                list,
                |l| PayKey {
                    entry_no: l.entry_no,
                    account: &l.account_code,
                    contra: l.contra_code.as_deref(),
                    debit_side: l.debit_side,
                    currency: None,
                },
                |l| payroll::MEMO.clone_into(&mut l.memo),
                |a, b| a.amount += b.amount,
            ),
        })
    }

    async fn object_lines(
        &self,
        prefix: &str,
        object_code: Option<&str>,
        to: Date,
        include_voided: bool,
    ) -> Result<Vec<ObjectLine>, AppError> {
        let mut tx = self.tx.lock().await;
        let rows = sqlx::query(
            "SELECT o.code AS ocode, o.name AS oname, e.entry_no, e.posting_date, COALESCE(v.voucher_no, e.voucher_no) AS voucher_no, e.voucher_id AS vid, v.voucher_type AS vtype, v.voucher_date, e.kind, l.memo, a.code, ca.code AS contra, l.side, l.amount, \
             l.fc_currency, COALESCE(l.fc_original, 0) AS fc, l.fc_rate \
             FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
             JOIN accounting_object o ON o.id = l.object_id LEFT JOIN account ca ON ca.id = l.contra_account_id \
             LEFT JOIN voucher v ON v.id = e.voucher_id \
             WHERE a.code LIKE ?1 AND (?2 IS NULL OR o.code = ?2) AND e.posting_date <= ?3 AND (?4 = 1 OR e.voided = 0) \
             ORDER BY o.code, e.posting_date, e.entry_no, l.line_no",
        )
        .bind(like(prefix))
        .bind(object_code)
        .bind(format_date(to))
        .bind(i64::from(include_voided))
        .fetch_all(&mut **tx)
        .await
        .map_err(db)?;
        let list = rows
            .iter()
            .map(|r| {
                Ok(ObjectLine {
                    object_code: col(r, "ocode")?,
                    object_name: col(r, "oname").unwrap_or_default(),
                    entry_no: col(r, "entry_no")?,
                    posting_date: col(r, "posting_date")?,
                    voucher_date: col(r, "voucher_date")?,
                    voucher_no: col(r, "voucher_no")?,
                    voucher_id: vid(r)?,
                    voucher_type: col(r, "vtype")?,
                    entry_kind: col(r, "kind")?,
                    memo: col(r, "memo")?,
                    account_code: col(r, "code")?,
                    contra_code: col(r, "contra")?,
                    debit_side: col::<String>(r, "side")? == "D",
                    amount: col(r, "amount")?,
                    fc_currency: col(r, "fc_currency")?,
                    fc_amount: col(r, "fc")?,
                    fc_rate: col(r, "fc_rate")?,
                })
            })
            .collect::<R<Vec<_>>>()?;
        Ok(match self.pay_entries(&mut tx).await? {
            None => list,
            Some(p) => p.object_lines(list, object_code.is_some(), true),
        })
    }
    async fn long_term_objects(&self) -> Result<Vec<ObjectId>, AppError> {
        let mut tx = self.tx.lock().await;
        crate::term_class::long_term(&mut tx).await
    }
    async fn account_term_classes(&self) -> Result<Vec<(String, String)>, AppError> {
        let mut tx = self.tx.lock().await;
        crate::term_class::account_classes(&mut tx).await
    }
    async fn loan_plans(&self, asof: Date) -> R<Vec<vab_app::loans::LoanPair>> {
        crate::loans::plans(&mut *self.tx.lock().await, asof).await
    }
    async fn fx_turnover(&self, from: Date, to: Date) -> Result<Vec<CodeTurnover>, AppError> {
        let mut tx = self.tx.lock().await;
        crate::term_class::fx_turnover(&mut tx, from, to).await
    }
    async fn cash_item_turnover(
        &self,
        f: Date,
        t: Date,
    ) -> R<Vec<vab_app::cash_item::CashItemTurnover>> {
        crate::cash_item::cash_item_turnover(&mut *self.tx.lock().await, f, t).await
    }
    async fn disposal_turnover(&self, from: Date, to: Date) -> Result<Vec<CodeTurnover>, AppError> {
        let mut tx = self.tx.lock().await;
        crate::term_class::disposal_turnover(&mut tx, from, to).await
    }

    async fn retro_effects(&self) -> R<Vec<vab_app::comparative::RetroEffect>> {
        if self.scoped {
            return Ok(Vec::new());
        }
        crate::comparative::retro_effects(&mut *self.tx.lock().await).await
    }
    async fn comparative_figures(
        &self,
        statement: &str,
        from: Date,
        to: Date,
    ) -> R<Vec<vab_app::comparative::ComparativeFigure>> {
        if self.scoped {
            return Ok(Vec::new());
        }
        let mut tx = self.tx.lock().await;
        Ok(crate::comparative::saved(&mut tx, statement, from, to)
            .await?
            .map(|s| s.figures)
            .unwrap_or_default())
    }

    async fn code_balances(&self, asof: Date) -> Result<Vec<CodeBalance>, AppError> {
        let mut tx = self.tx.lock().await;
        let rows = sqlx::query(
            "SELECT a.code AS code, CASE WHEN a.object_kind IS NOT NULL THEN l.object_id END AS obj, \
             SUM(CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END) AS net \
             FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
             WHERE e.posting_date <= ?1 AND e.voided = 0 GROUP BY 1, 2",
        )
        .bind(format_date(asof))
        .fetch_all(&mut **tx)
        .await
        .map_err(db)?;
        rows.iter()
            .map(|r| {
                Ok(CodeBalance {
                    code: col(r, "code")?,
                    object: opt_blob_id(r, "obj", ObjectId::from_uuid)?,
                    net: col(r, "net")?,
                })
            })
            .collect()
    }

    async fn opening_code_balances(
        &self,
        from: Date,
        to: Date,
    ) -> Result<Vec<CodeBalance>, AppError> {
        let mut tx = self.tx.lock().await;
        let rows = sqlx::query(
            "SELECT a.code AS code, CASE WHEN a.object_kind IS NOT NULL THEN l.object_id END AS obj, \
             SUM(CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END) AS net \
             FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
             WHERE e.posting_date BETWEEN ?1 AND ?2 AND e.voided = 0 AND e.kind = 'opening' GROUP BY 1, 2",
        )
        .bind(format_date(from))
        .bind(format_date(to))
        .fetch_all(&mut **tx)
        .await
        .map_err(db)?;
        rows.iter()
            .map(|r| {
                Ok(CodeBalance {
                    code: col(r, "code")?,
                    object: opt_blob_id(r, "obj", ObjectId::from_uuid)?,
                    net: col(r, "net")?,
                })
            })
            .collect()
    }

    async fn code_turnover(&self, from: Date, to: Date) -> Result<Vec<CodeTurnover>, AppError> {
        let mut tx = self.tx.lock().await;
        let sql = crate::sqlsafe::sql(&[
            "SELECT a.code AS code, ca.code AS contra, \
             SUM(CASE l.side WHEN 'D' THEN l.amount ELSE 0 END) AS d, SUM(CASE l.side WHEN 'C' THEN l.amount ELSE 0 END) AS c \
             FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
             LEFT JOIN account ca ON ca.id = l.contra_account_id \
             WHERE e.posting_date BETWEEN ?1 AND ?2 AND e.voided = 0 AND",
            TURNOVER_ONLY,
            "GROUP BY 1, 2",
        ]);
        let rows = sqlx::query(sql)
            .bind(format_date(from))
            .bind(format_date(to))
            .fetch_all(&mut **tx)
            .await
            .map_err(db)?;
        rows.iter()
            .map(|r| {
                Ok(CodeTurnover {
                    code: col(r, "code")?,
                    contra: col(r, "contra")?,
                    debit: col(r, "d")?,
                    credit: col(r, "c")?,
                })
            })
            .collect()
    }

    async fn dimension_turnover(
        &self,
        kind: DimKind,
        prefix: &str,
        from: Date,
        to: Date,
    ) -> Result<Vec<DimensionTurnover>, AppError> {
        let column = crate::codec::dim_column(kind);
        let mut tx = self.tx.lock().await;
        let sql = crate::sqlsafe::sql(&[
            "SELECT d.id AS did, COALESCE(d.code, '') AS dcode, COALESCE(d.name, '') AS dname, a.code AS acode, \
             SUM(CASE l.side WHEN 'D' THEN l.amount ELSE 0 END) AS dsum, SUM(CASE l.side WHEN 'C' THEN l.amount ELSE 0 END) AS csum \
             FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
             LEFT JOIN dimension_value d ON d.id = ",
            column,
            " WHERE e.posting_date BETWEEN ?1 AND ?2 AND e.voided = 0 AND",
            TURNOVER_ONLY,
            "AND a.code LIKE ?3 GROUP BY d.id, a.code ORDER BY dcode, a.code",
        ]);
        let rows = sqlx::query(sql)
            .bind(format_date(from))
            .bind(format_date(to))
            .bind(like(prefix))
            .fetch_all(&mut **tx)
            .await
            .map_err(db)?;
        rows.iter()
            .map(|r| {
                Ok(DimensionTurnover {
                    dim: opt_blob_id(r, "did", vab_domain::DimId::from_uuid)?,
                    dim_code: col(r, "dcode")?,
                    dim_name: col(r, "dname")?,
                    account_code: col(r, "acode")?,
                    debit: col(r, "dsum")?,
                    credit: col(r, "csum")?,
                })
            })
            .collect()
    }

    async fn dimension_cross(
        &self,
        row_kind: DimKind,
        col_kind: DimKind,
        prefix: &str,
        from: Date,
        to: Date,
    ) -> Result<Vec<DimensionCross>, AppError> {
        use crate::codec::dim_column as column;
        let mut tx = self.tx.lock().await;
        let sql = crate::sqlsafe::sql(&[
            "SELECT COALESCE(r.code, '') AS rcode, COALESCE(r.name, '') AS rname, COALESCE(c.code, '') AS ccode, \
             COALESCE(c.name, '') AS cname, \
             SUM(CASE l.side WHEN 'D' THEN l.amount ELSE 0 END) AS dsum, SUM(CASE l.side WHEN 'C' THEN l.amount ELSE 0 END) AS csum \
             FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
             LEFT JOIN dimension_value r ON r.id = ",
            column(row_kind),
            " LEFT JOIN dimension_value c ON c.id = ",
            column(col_kind),
            " WHERE e.posting_date BETWEEN ?1 AND ?2 AND e.voided = 0 AND",
            TURNOVER_ONLY,
            "AND a.code LIKE ?3 GROUP BY r.id, c.id ORDER BY rcode, ccode",
        ]);
        let rows = sqlx::query(sql)
            .bind(format_date(from))
            .bind(format_date(to))
            .bind(like(prefix))
            .fetch_all(&mut **tx)
            .await
            .map_err(db)?;
        rows.iter()
            .map(|r| {
                Ok(DimensionCross {
                    row_code: col(r, "rcode")?,
                    row_name: col(r, "rname")?,
                    col_code: col(r, "ccode")?,
                    col_name: col(r, "cname")?,
                    debit: col(r, "dsum")?,
                    credit: col(r, "csum")?,
                })
            })
            .collect()
    }

    async fn account_names(&self) -> Result<Vec<(String, String)>, AppError> {
        let mut tx = self.tx.lock().await;
        let rows = sqlx::query("SELECT code, name FROM account")
            .fetch_all(&mut **tx)
            .await
            .map_err(db)?;
        rows.iter()
            .map(|r| Ok((col(r, "code")?, col(r, "name")?)))
            .collect()
    }

    async fn note_movements(&self, from: Date, to: Date) -> Result<Vec<NoteMovement>, AppError> {
        let mut tx = self.tx.lock().await;
        let sql = crate::sqlsafe::sql(&[
            "SELECT a.code AS code, \
             SUM(CASE WHEN e.kind = 'opening' OR e.posting_date < ?1 THEN ",
            SIGNED,
            " ELSE 0 END) AS open_net, \
             SUM(CASE WHEN e.kind <> 'opening' AND e.posting_date >= ?1 AND l.side = 'D' THEN l.amount ELSE 0 END) AS pd, \
             SUM(CASE WHEN e.kind <> 'opening' AND e.posting_date >= ?1 AND l.side = 'C' THEN l.amount ELSE 0 END) AS pc, \
             SUM(CASE WHEN",
            TURNOVER_ONLY,
            "AND e.posting_date >= ?1 AND l.side = 'D' THEN l.amount ELSE 0 END) AS pd_nc, \
             SUM(CASE WHEN",
            TURNOVER_ONLY,
            "AND e.posting_date >= ?1 AND l.side = 'C' THEN l.amount ELSE 0 END) AS pc_nc \
             FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
             WHERE e.posting_date <= ?2 AND e.voided = 0 GROUP BY a.code",
        ]);
        let rows = sqlx::query(sql)
            .bind(format_date(from))
            .bind(format_date(to))
            .fetch_all(&mut **tx)
            .await
            .map_err(db)?;
        rows.iter()
            .map(|r| {
                Ok(NoteMovement {
                    code: col(r, "code")?,
                    open_net: col(r, "open_net")?,
                    debit: col(r, "pd")?,
                    credit: col(r, "pc")?,
                    debit_without_closing: col(r, "pd_nc")?,
                    credit_without_closing: col(r, "pc_nc")?,
                })
            })
            .collect()
    }

    async fn partner_balances(&self, from: Date, to: Date) -> Result<Vec<ObjectBalance>, AppError> {
        let mut tx = self.tx.lock().await;
        let sql = crate::sqlsafe::sql(&[
            "SELECT substr(a.code, 1, 3) AS acc, o.code AS ocode, o.name AS oname, \
             SUM(CASE WHEN e.kind = 'opening' OR e.posting_date < ?1 THEN ",
            SIGNED,
            " ELSE 0 END) AS open_net, \
             SUM(",
            SIGNED,
            ") AS close_net \
             FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
             JOIN accounting_object o ON o.id = l.object_id \
             WHERE (a.code LIKE '131%' OR a.code LIKE '331%') AND e.posting_date <= ?2 AND e.voided = 0 \
             GROUP BY 1, o.code, o.name ORDER BY acc, o.code",
        ]);
        let rows = sqlx::query(sql)
            .bind(format_date(from))
            .bind(format_date(to))
            .fetch_all(&mut **tx)
            .await
            .map_err(db)?;
        rows.iter()
            .map(|r| {
                Ok(ObjectBalance {
                    account: col(r, "acc")?,
                    object_code: col(r, "ocode")?,
                    object_name: col(r, "oname")?,
                    open: col(r, "open_net")?,
                    close: col(r, "close_net")?,
                })
            })
            .collect()
    }

    async fn report_settings(&self) -> Result<ReportSettings, AppError> {
        let mut tx = self.tx.lock().await;
        let r = sqlx::query(
            "SELECT fy_start_month, books_start_date, vat_method, foreign_enabled, non_cash_threshold \
             FROM accounting_settings WHERE id = 1",
        )
        .fetch_one(&mut **tx)
        .await
        .map_err(db)?;
        Ok(ReportSettings {
            fy_start_month: u8::try_from(col::<i64>(&r, "fy_start_month")?)
                .map_err(AppError::internal)?,
            books_start_date: vab_domain::dates::parse_date(&col::<String>(
                &r,
                "books_start_date",
            )?)
            .map_err(AppError::internal)?,
            vat_method: col(&r, "vat_method")?,
            foreign_enabled: col::<i64>(&r, "foreign_enabled")? != 0,
            non_cash_threshold: col(&r, "non_cash_threshold")?,
        })
    }
}

mod closing;
mod delegate;
pub(crate) mod payroll;
mod rows;
mod tax;
use payroll::PayKey;
use rows::{month_lines, movements, vat_lines};
