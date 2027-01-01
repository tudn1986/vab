use crate::db;
use crate::{Db, codec::col};
use sqlx::SqliteConnection;
use std::collections::HashMap;
use vab_app::AppError;
use vab_domain::audit::{GENESIS_HASH, chain_hash, event_content};

pub use vab_app::admin::VerifyReport;

const REQUIRED_TRIGGERS: &[&str] = &[
    "ledger_line_append_only_u",
    "ledger_line_append_only_d",
    "audit_event_append_only_u",
    "audit_event_append_only_d",
    "ledger_entry_append_only_d",
    "ledger_entry_append_only_u",
    "voucher_snapshot_append_only_u",
    "voucher_snapshot_append_only_d",
    "ledger_entry_seal_i",
    "ledger_entry_seal_u",
    "ledger_line_sealed_i",
    "ledger_entry_period_i",
    "ledger_entry_period_void",
    "stock_move_period_i",
    "stock_move_period_u",
    "stock_move_period_d",
];

type BalKey = (Vec<u8>, Vec<u8>, String);
type BalVal = (i64, i64, i64, i64);

impl Db {
    pub async fn verify(&self) -> Result<VerifyReport, AppError> {
        let mut c = self.read().await?;
        let c = &mut *c;
        let mut rep = VerifyReport::default();

        let (count, min, max): (i64, Option<i64>, Option<i64>) =
            sqlx::query_as("SELECT COUNT(*), MIN(entry_no), MAX(entry_no) FROM ledger_entry")
                .fetch_one(&mut *c)
                .await
                .map_err(db)?;
        rep.entries = count;
        if count > 0 && (min != Some(1) || max != Some(count)) {
            let gap: Option<(i64,)> = sqlx::query_as(
                "SELECT entry_no + 1 FROM ledger_entry e WHERE entry_no < ?1 AND NOT EXISTS \
                 (SELECT 1 FROM ledger_entry x WHERE x.entry_no = e.entry_no + 1) ORDER BY entry_no LIMIT 1",
            )
            .bind(max.unwrap_or(0))
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
            rep.issues.push(format!(
                "Số bút toán không liên tục (thiếu số {}).",
                gap.map_or(0, |g| g.0)
            ));
        }

        let names: Vec<(String,)> =
            sqlx::query_as("SELECT name FROM sqlite_master WHERE type = 'trigger'")
                .fetch_all(&mut *c)
                .await
                .map_err(db)?;
        for t in REQUIRED_TRIGGERS {
            if !names.iter().any(|n| n.0 == *t) {
                rep.issues
                    .push(format!("Thiếu trigger bảo vệ sổ cái: {t}."));
            }
        }

        let unbalanced = sqlx::query(
            "SELECT e.entry_no AS no, SUM(CASE l.side WHEN 'D' THEN l.amount ELSE 0 END) AS d, \
             SUM(CASE l.side WHEN 'C' THEN l.amount ELSE 0 END) AS c FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id \
             GROUP BY e.id HAVING d <> c",
        )
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        for r in &unbalanced {
            rep.issues.push(format!(
                "Bút toán số {} không cân (Nợ {} ≠ Có {}).",
                col::<i64>(r, "no")?,
                col::<i64>(r, "d")?,
                col::<i64>(r, "c")?
            ));
        }
        let empty: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM ledger_entry e WHERE NOT EXISTS (SELECT 1 FROM ledger_line l WHERE l.entry_id = e.id)")
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
        if empty.0 > 0 {
            rep.issues
                .push(format!("Có {} bút toán không có dòng nào.", empty.0));
        }

        let open: Vec<i64> = sqlx::query_scalar(
            "SELECT entry_no FROM ledger_entry WHERE sealed = 0 ORDER BY entry_no",
        )
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        if let Some(first) = open.first() {
            rep.issues.push(format!(
                "Có {} bút toán chưa được đóng (từ bút toán số {first}): có thể đã bị ghi ngoài VAB.",
                open.len()
            ));
        }

        let rebuilt = sqlx::query(
            "SELECT l.account_id AS a, e.period_id AS p, COALESCE(l.fc_currency,'') AS cur, \
             SUM(CASE l.side WHEN 'D' THEN l.amount ELSE 0 END) AS d, SUM(CASE l.side WHEN 'C' THEN l.amount ELSE 0 END) AS c, \
             SUM(CASE l.side WHEN 'D' THEN COALESCE(l.fc_original,0) ELSE 0 END) AS dfc, \
             SUM(CASE l.side WHEN 'C' THEN COALESCE(l.fc_original,0) ELSE 0 END) AS cfc \
             FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id GROUP BY 1, 2, 3",
        )
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        let mut want: HashMap<BalKey, BalVal> = HashMap::new();
        for r in &rebuilt {
            want.insert(
                (col(r, "a")?, col(r, "p")?, col(r, "cur")?),
                (col(r, "d")?, col(r, "c")?, col(r, "dfc")?, col(r, "cfc")?),
            );
        }
        let stored = sqlx::query("SELECT account_id AS a, period_id AS p, currency AS cur, debit AS d, credit AS c, debit_fc AS dfc, credit_fc AS cfc FROM account_balance")
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
        let mut have: HashMap<BalKey, BalVal> = HashMap::new();
        for r in &stored {
            have.insert(
                (col(r, "a")?, col(r, "p")?, col(r, "cur")?),
                (col(r, "d")?, col(r, "c")?, col(r, "dfc")?, col(r, "cfc")?),
            );
        }
        let mut bad = 0;
        for (k, v) in &want {
            if have.get(k) != Some(v) {
                bad += 1;
            }
        }
        for (k, v) in &have {
            if !want.contains_key(k) && *v != (0, 0, 0, 0) {
                bad += 1;
            }
        }
        if bad > 0 {
            rep.issues.push(format!(
                "Số dư lũy kế khác số dựng lại từ sổ cái ở {bad} dòng (tài khoản × kỳ × tiền tệ)."
            ));
        }

        let rebuilt_o = sqlx::query(
            "SELECT l.account_id AS a, l.object_id AS o, e.period_id AS p, COALESCE(l.fc_currency,'') AS cur, \
             SUM(CASE l.side WHEN 'D' THEN l.amount ELSE 0 END) AS d, SUM(CASE l.side WHEN 'C' THEN l.amount ELSE 0 END) AS c \
             FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
             WHERE a.object_kind IS NOT NULL AND l.object_id IS NOT NULL GROUP BY 1, 2, 3, 4",
        )
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        let stored_o = sqlx::query("SELECT account_id AS a, object_id AS o, period_id AS p, currency AS cur, debit AS d, credit AS c FROM object_balance")
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
        type OKey = (Vec<u8>, Vec<u8>, Vec<u8>, String);
        let mut wo: HashMap<OKey, (i64, i64)> = HashMap::new();
        for r in &rebuilt_o {
            wo.insert(
                (col(r, "a")?, col(r, "o")?, col(r, "p")?, col(r, "cur")?),
                (col(r, "d")?, col(r, "c")?),
            );
        }
        let mut ho: HashMap<OKey, (i64, i64)> = HashMap::new();
        for r in &stored_o {
            ho.insert(
                (col(r, "a")?, col(r, "o")?, col(r, "p")?, col(r, "cur")?),
                (col(r, "d")?, col(r, "c")?),
            );
        }
        let bad_o = wo.iter().filter(|(k, v)| ho.get(*k) != Some(v)).count()
            + ho.iter()
                .filter(|(k, v)| !wo.contains_key(*k) && **v != (0, 0))
                .count();
        if bad_o > 0 {
            rep.issues.push(format!(
                "Số dư theo đối tượng khác số dựng lại từ sổ cái ở {bad_o} dòng."
            ));
        }

        let events = sqlx::query("SELECT * FROM audit_event ORDER BY seq")
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
        let mut prev = GENESIS_HASH.to_owned();
        for (expected_seq, e) in (1..).zip(events.iter()) {
            let seq: i64 = col(e, "seq")?;
            rep.audit_events += 1;
            let hash: String = col(e, "hash")?;
            let stored_prev: String = col(e, "prev_hash")?;
            let calc = chain_hash(
                &prev,
                &event_content(
                    seq,
                    &col::<String>(e, "at")?,
                    &col::<String>(e, "actor")?,
                    &col::<String>(e, "kind")?,
                    &col::<String>(e, "subject")?,
                    &col::<String>(e, "detail")?,
                ),
            );
            if seq != expected_seq || stored_prev != prev || calc != hash {
                rep.issues.push(format!(
                    "Nhật ký kiểm toán bị sửa hoặc mất tại sự kiện số {seq}."
                ));
                break;
            }
            prev = hash;
        }

        rep.issues
            .extend(crate::cancel::verify_snapshots(&mut *c).await?);

        let fk = sqlx::query("PRAGMA foreign_key_check")
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
        if !fk.is_empty() {
            rep.issues
                .push(format!("Có {} vi phạm khóa ngoại.", fk.len()));
        }

        rep.warnings.extend(stock_against_ledger(&mut *c).await?);
        rep.warnings
            .extend(crate::partners::over_offset(&mut *c).await?);
        Ok(rep)
    }
}

async fn stock_against_ledger(c: &mut SqliteConnection) -> Result<Vec<String>, AppError> {
    let used: i64 = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM stock_move)")
        .fetch_one(&mut *c)
        .await
        .map_err(db)?;
    if used == 0 {
        return Ok(Vec::new());
    }
    let all = time::Date::from_calendar_date(9999, time::Month::December, 31)
        .map_err(AppError::internal)?;
    let rows = crate::stock::reconcile_on(c, all).await?;
    Ok(rows
        .into_iter()
        .filter(|r| r.difference != 0)
        .map(|r| {
            let waiting = if r.uncosted_issues > 0 {
                format!(" Còn {} phiếu xuất chưa tính giá vốn.", r.uncosted_issues)
            } else {
                String::new()
            };
            format!(
                "Kho lệch sổ cái ở TK {}: sổ cái {}, sổ kho {}, chênh {} đồng.{waiting}",
                r.account, r.ledger, r.sub_ledger, r.difference
            )
        })
        .collect())
}
