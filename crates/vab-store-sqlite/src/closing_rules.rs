use crate::closing_ops::fmt_money;
use crate::codec::*;
use crate::posting::{load_entry, post_draft, void_pair};
use crate::{Db, audit, db, in_tx};
use sqlx::SqliteConnection;
use std::collections::HashMap;
use time::Date;
use vab_app::closing::{ClosingCancelOut, ClosingRun};
use vab_app::ext101h::{ClosingPair, ClosingRulesInput, ClosingRulesView};
use vab_app::{AppError, ErrorKind};
use vab_catalog::Catalog;
use vab_domain::closing::{ClosingPlan, ClosingRules, PnlBalance, TransferRule};
use vab_domain::period::ranges_compatible;
use vab_domain::permission::Actor;
use vab_domain::posting::{AccountInfo, build_reversal};
use vab_domain::{AccountCode, AccountId, LedgerEntryId};

const MAX_PAIRS: usize = 20;
const MAX_FROM: usize = 20;

fn bad(msg: impl Into<String>) -> AppError {
    AppError::bad_request("invalid_input", msg)
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Stored {
    pairs: Vec<ClosingPair>,
}

fn defaults(cat: &Catalog) -> Vec<ClosingPair> {
    cat.closing
        .transfers
        .iter()
        .map(|t| ClosingPair {
            from: t.from.clone(),
            to: t.to.clone(),
            memo: t.memo.clone(),
        })
        .collect()
}

async fn stored(
    c: &mut SqliteConnection,
) -> Result<Option<(Vec<ClosingPair>, String, String)>, AppError> {
    let r: Option<(String, String, String)> = sqlx::query_as(
        "SELECT data, updated_at, updated_by FROM catalog_ext WHERE kind = 'company' AND key = 'closing'",
    )
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    match r {
        None => Ok(None),
        Some((d, at, by)) => {
            let s: Stored = serde_json::from_str(&d).map_err(AppError::internal)?;
            Ok(Some((s.pairs, at, by)))
        }
    }
}

pub(crate) async fn check_opening_balanced(
    c: &mut SqliteConnection,
    year: &str,
    from: Date,
    to: Date,
) -> Result<(), AppError> {
    let parked: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(CASE l.side WHEN 'C' THEN l.amount ELSE -l.amount END), 0) \
         FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id \
         WHERE e.kind = 'opening' AND e.voided = 0 AND e.posting_date BETWEEN ?1 AND ?2 AND l.memo = ?3",
    )
    .bind(d2s(from))
    .bind(d2s(to))
    .bind(crate::closing_ops::BALANCING_MEMO)
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    if parked == 0 {
        return Ok(());
    }
    Err(AppError::conflict(
        "opening_unbalanced",
        format!(
            "Chưa khóa được sổ năm {year}: số dư đầu kỳ chưa cân, tổng {} {} đồng. Sửa số dư đầu kỳ cho cân rồi khóa lại.",
            if parked > 0 {
                "Nợ lớn hơn tổng Có"
            } else {
                "Có lớn hơn tổng Nợ"
            },
            fmt_money(parked.abs())
        ),
    ))
}

pub(crate) async fn check_result_accounts_empty(
    c: &mut SqliteConnection,
    year: &str,
    to: Date,
) -> Result<(), AppError> {
    let left: Vec<(String, i64)> = sqlx::query_as(
        "SELECT a.code, SUM(CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END) AS net \
         FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
         WHERE e.voided = 0 AND e.posting_date <= ?1 AND substr(a.code, 1, 1) = '9' \
         GROUP BY a.code HAVING net <> 0 ORDER BY a.code",
    )
    .bind(d2s(to))
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    if left.is_empty() {
        return Ok(());
    }
    let left: Vec<String> = left
        .iter()
        .map(|(code, net)| {
            let side = if *net > 0 { "Nợ" } else { "Có" };
            format!("TK {code} còn dư {side} {} đồng", fmt_money(net.abs()))
        })
        .collect();
    Err(AppError::conflict(
        "year_not_ready",
        format!(
            "Chưa khóa được sổ năm {year}: {}. Kết chuyển hết sang TK lợi nhuận chưa phân phối rồi khóa lại.",
            left.join(", ")
        ),
    ))
}

pub(crate) async fn uses(c: &mut SqliteConnection, code: &str) -> Result<bool, AppError> {
    let pairs = stored(c).await?.map(|(p, _, _)| p).unwrap_or_default();
    Ok(pairs
        .iter()
        .any(|p| p.to == code || p.from.iter().any(|f| f == code)))
}

pub(crate) async fn effective(
    c: &mut SqliteConnection,
    cat: &Catalog,
    accts: &HashMap<AccountId, AccountInfo>,
    pnl: &[PnlBalance],
) -> Result<ClosingRules, AppError> {
    let mut rules = cat.closing_rules();
    if let Some((pairs, _, _)) = stored(c).await? {
        rules.transfers = pairs
            .into_iter()
            .map(|p| TransferRule {
                from: p.from,
                to: p.to,
                memo: p.memo,
            })
            .collect();
    }
    for t in &mut rules.transfers {
        let split = accts
            .values()
            .any(|i| i.has_active_children && i.account.code.as_str() == t.to);
        if !split {
            continue;
        }
        let leaves: Vec<&str> = accts
            .values()
            .filter(|i| i.account.active && !i.has_active_children)
            .map(|i| i.account.code.as_str())
            .filter(|code| code.starts_with(t.to.as_str()))
            .collect();
        if let [only] = leaves.as_slice() {
            t.to = (*only).to_owned();
            continue;
        }
        let waiting = pnl.iter().any(|p| {
            let code = p.code.as_str();
            p.net_debit != 0 && code != t.to && t.from.iter().any(|f| code.starts_with(f.as_str()))
        });
        if waiting {
            return Err(AppError::new(
                ErrorKind::Invariant,
                "closing_target_not_leaf",
                format!(
                    "TK {} đã có tài khoản con. Vào Cặp kết chuyển, chọn tài khoản con nhận kết chuyển của TK {}.",
                    t.to,
                    t.from.join(", ")
                ),
            ));
        }
    }
    Ok(rules)
}

pub(crate) fn check_leaves(
    plan: &ClosingPlan,
    accts: &HashMap<AccountId, AccountInfo>,
) -> Result<(), AppError> {
    let parent = plan
        .lines
        .iter()
        .flat_map(|l| [l.debit, l.credit])
        .filter_map(|id| accts.get(&id))
        .find(|i| i.has_active_children);
    let Some(parent) = parent else {
        return Ok(());
    };
    let code = parent.account.code.as_str();
    let how = if code.starts_with(['5', '6', '7', '8']) {
        format!(
            "Chọn khoảng ngày gồm cả ngày chuyển số dư của TK {code} sang tài khoản con. Nếu một lần kết chuyển trước đã \
             ghi vào TK {code} thì hủy lần đó rồi kết chuyển lại."
        )
    } else {
        format!("Ngừng theo dõi các tài khoản con của TK {code} rồi kết chuyển lại.")
    };
    Err(AppError::new(
        ErrorKind::Invariant,
        "account_not_postable",
        format!("TK {code} đã có tài khoản con nên không nhận bút toán kết chuyển. {how}"),
    ))
}

struct Run {
    id: LedgerEntryId,
    entry_no: i64,
    from: Date,
    to: Date,
}

impl Run {
    fn view(&self) -> ClosingRun {
        ClosingRun {
            from: d2s(self.from),
            to: d2s(self.to),
            entry_no: self.entry_no,
        }
    }

    fn range(&self) -> String {
        format!("{}–{}", dmy(self.from), dmy(self.to))
    }
}

fn dmy(d: Date) -> String {
    format!("{:02}/{:02}/{}", d.day(), u8::from(d.month()), d.year())
}

pub(crate) async fn cancel_entry(
    c: &mut SqliteConnection,
    actor: &Actor,
    id: LedgerEntryId,
    (source, key): (&str, &str),
    reason: &str,
) -> Result<i64, AppError> {
    let orig = load_entry(c, id).await?;
    crate::load::ensure_period_open(c, orig.draft.posting_date).await?;
    let rev = build_reversal(
        &orig,
        None,
        None,
        orig.draft.period_id,
        orig.draft.posting_date,
        source,
        &format!("{key}:{}", orig.id),
    );
    let posted = post_draft(c, &rev, actor.user_id, reason).await?;
    void_pair(c, orig.id, posted.id).await?;
    Ok(posted.entry_no)
}

async fn runs(c: &mut SqliteConnection) -> Result<Vec<Run>, AppError> {
    let rows = sqlx::query(
        "SELECT id, entry_no, source_key FROM ledger_entry WHERE source = 'closing' AND voided = 0 ORDER BY entry_no",
    )
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    rows.iter()
        .map(|r| {
            let key: String = col(r, "source_key")?;
            let mut parts = key.split(':');
            let (Some(from), Some(to)) = (parts.next(), parts.next()) else {
                return Err(AppError::internal(format!("khóa kết chuyển lạ: {key}")));
            };
            Ok(Run {
                id: get_entry_id(r, "id")?,
                entry_no: col(r, "entry_no")?,
                from: s2d(from)?,
                to: s2d(to)?,
            })
        })
        .collect()
}

pub(crate) async fn check_ranges(
    c: &mut SqliteConnection,
    from: Date,
    to: Date,
) -> Result<Option<ClosingRun>, AppError> {
    let runs = runs(c).await?;
    let Some(last) = runs.last() else {
        return Ok(None);
    };
    let clash = runs
        .iter()
        .rev()
        .find(|r| !ranges_compatible((r.from, r.to), (from, to)));
    let Some(clash) = clash else {
        return Ok(Some(last.view()));
    };
    let mut msg = format!(
        "Khoảng {} đã kết chuyển và giao với khoảng đang chọn. Hãy hủy lần kết chuyển đó trước.",
        clash.range()
    );
    if clash.entry_no != last.entry_no {
        msg.push_str(&format!(
            " Hủy lần lượt từ lần mới nhất, khoảng {}.",
            last.range()
        ));
    }
    Err(
        AppError::conflict("closing_overlaps", msg).with_details(serde_json::json!({
            "overlap": clash.view(),
            "last": last.view(),
        })),
    )
}

async fn view(c: &mut SqliteConnection) -> Result<ClosingRulesView, AppError> {
    let cat = crate::package::catalog(c).await?;
    let defaults = defaults(&cat);
    let (pairs, custom, at, by) = match stored(c).await? {
        Some((p, at, by)) => (p, true, Some(at), Some(by)),
        None => (defaults.clone(), false, None, None),
    };
    Ok(ClosingRulesView {
        pairs,
        defaults,
        result: cat.closing.result.clone(),
        retained: cat.closing.retained.clone(),
        custom,
        updated_by: by,
        updated_at: at,
    })
}

fn overlaps(a: &str, b: &str) -> bool {
    a.starts_with(b) || b.starts_with(a)
}

async fn clean(
    c: &mut SqliteConnection,
    cat: &Catalog,
    pairs: &[ClosingPair],
) -> Result<Vec<ClosingPair>, AppError> {
    if pairs.is_empty() {
        return Err(bad(
            "Hãy nhập ít nhất một cặp kết chuyển, hoặc chọn về mặc định.",
        ));
    }
    if pairs.len() > MAX_PAIRS {
        return Err(bad(format!("Tối đa {MAX_PAIRS} cặp kết chuyển.")));
    }
    let result = cat.closing.result.as_str();
    let mut out: Vec<ClosingPair> = Vec::with_capacity(pairs.len());
    for (i, p) in pairs.iter().enumerate() {
        let n = i + 1;
        let memo = p.memo.split_whitespace().collect::<Vec<_>>().join(" ");
        if memo.is_empty() || memo.chars().count() > 120 {
            return Err(bad(format!(
                "Cặp {n}: hãy nhập diễn giải (tối đa 120 ký tự)."
            )));
        }
        let mut from: Vec<String> = Vec::new();
        for f in &p.from {
            let f = f.trim();
            if f.is_empty() {
                continue;
            }
            let code = AccountCode::new(f)
                .map_err(|_| bad(format!("Cặp {n}: mã tài khoản {f:?} không hợp lệ.")))?;
            if !matches!(code.class(), 5..=8) {
                return Err(bad(format!(
                    "Cặp {n}: TK {f} không phải loại 5–8 nên không kết chuyển."
                )));
            }
            if overlaps(f, result) {
                return Err(bad(format!(
                    "Cặp {n}: TK {f} trùng TK xác định kết quả {result}."
                )));
            }
            let found: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM account WHERE substr(code, 1, length(?1)) = ?1",
            )
            .bind(f)
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
            if found == 0 {
                return Err(bad(format!("Cặp {n}: không có tài khoản {f}.")));
            }
            if let Some(o) = from.iter().find(|o| overlaps(o, f)) {
                return Err(bad(format!(
                    "Cặp {n}: TK {f} trùng với {o} trong cùng cặp."
                )));
            }
            for (j, q) in out.iter().enumerate() {
                if let Some(o) = q.from.iter().find(|o| overlaps(o, f)) {
                    return Err(bad(format!("Cặp {n}: TK {f} đã có ở cặp {} ({o}).", j + 1)));
                }
            }
            from.push(f.to_owned());
        }
        if from.is_empty() {
            return Err(bad(format!("Cặp {n}: hãy nhập tài khoản chuyển đi.")));
        }
        if from.len() > MAX_FROM {
            return Err(bad(format!(
                "Cặp {n}: tối đa {MAX_FROM} tài khoản chuyển đi."
            )));
        }
        let to = p.to.trim().to_owned();
        let postable: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM account a WHERE a.code = ?1 AND a.active = 1 \
             AND NOT EXISTS (SELECT 1 FROM account k WHERE k.parent_id = a.id)",
        )
        .bind(&to)
        .fetch_one(&mut *c)
        .await
        .map_err(db)?;
        if postable == 0 {
            return Err(bad(format!(
                "Cặp {n}: TK nhận {to:?} không có, đã ngừng theo dõi hoặc có tài khoản con."
            )));
        }
        if from.iter().all(|f| to.starts_with(f.as_str())) {
            return Err(bad(format!(
                "Cặp {n}: TK nhận {to} nằm trong chính nhóm chuyển đi."
            )));
        }
        for (j, q) in out.iter().enumerate() {
            if q.from.iter().any(|f| to.starts_with(f.as_str())) {
                return Err(bad(format!(
                    "Cặp {n}: TK nhận {to} thuộc nhóm chuyển đi của cặp {}, nên số dư nhận được không chuyển tiếp. \
                     Hãy đặt cặp {n} lên trước cặp {}.",
                    j + 1,
                    j + 1
                )));
            }
        }
        out.push(ClosingPair { from, to, memo });
    }
    Ok(out)
}

impl Db {
    pub(crate) async fn closing_cancel(
        &self,
        actor: &Actor,
        entry_no: i64,
        reason: &str,
    ) -> Result<ClosingCancelOut, AppError> {
        let reason = reason.trim();
        if reason.is_empty() {
            return Err(AppError::bad_request(
                "reason_required",
                "Hãy nhập lý do hủy lần kết chuyển.",
            ));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let runs = runs(c).await?;
            let (Some(run), Some(last)) =
                (runs.iter().find(|r| r.entry_no == entry_no), runs.last())
            else {
                return Err(AppError::not_found("lần kết chuyển còn hiệu lực"));
            };
            if run.entry_no != last.entry_no {
                return Err(AppError::conflict(
                    "not_latest_run",
                    format!(
                        "Chỉ hủy được lần kết chuyển mới nhất. Hãy hủy lần kết chuyển khoảng {} trước.",
                        last.range()
                    ),
                )
                .with_details(serde_json::json!({ "last": last.view() })));
            }
            let reversal_no = cancel_entry(
                c,
                actor,
                run.id,
                ("closing_cancel", "closing-cancel"),
                reason,
            )
            .await?;
            let ClosingRun { from, to, entry_no } = run.view();
            audit::append(
                c,
                &actor.username,
                "closing_cancelled",
                &format!("{from}..{to}"),
                &format!("hủy bút toán {entry_no}, bút toán đảo {reversal_no}; lý do: {reason}"),
            )
            .await?;
            Ok::<ClosingCancelOut, AppError>(ClosingCancelOut {
                from,
                to,
                entry_no,
                reversal_no,
            })
        })
    }

    pub(crate) async fn closing_rules(&self, _actor: &Actor) -> Result<ClosingRulesView, AppError> {
        let mut r = self.read().await?;
        view(&mut r).await
    }

    pub(crate) async fn save_closing_rules(
        &self,
        actor: &Actor,
        input: &ClosingRulesInput,
    ) -> Result<ClosingRulesView, AppError> {
        let cat = self.rule_catalog().await?;
        let input = input.clone();
        in_tx!(self, |tx| {
            let c = tx.c();
            if input.reset {
                if !input.pairs.is_empty() {
                    return Err(bad("Về mặc định thì không gửi kèm cặp kết chuyển."));
                }
                sqlx::query("DELETE FROM catalog_ext WHERE kind = 'company' AND key = 'closing'")
                    .execute(&mut *c)
                    .await
                    .map_err(db)?;
                audit::append(
                    c,
                    &actor.username,
                    "closing_rules_saved",
                    "closing",
                    "về mặc định",
                )
                .await?;
                return view(c).await;
            }
            let pairs = clean(c, &cat, &input.pairs).await?;
            let data = serde_json::to_string(&Stored {
                pairs: pairs.clone(),
            })
            .map_err(AppError::internal)?;
            sqlx::query(
                "INSERT INTO catalog_ext (kind, key, data, updated_at, updated_by) VALUES ('company','closing',?1,?2,?3) \
                 ON CONFLICT (kind, key) DO UPDATE SET data = excluded.data, updated_at = excluded.updated_at, \
                 updated_by = excluded.updated_by",
            )
            .bind(&data)
            .bind(t2s(now()))
            .bind(&actor.username)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            let detail = pairs
                .iter()
                .map(|p| format!("{}→{}", p.from.join("+"), p.to))
                .collect::<Vec<_>>()
                .join("; ");
            audit::append(
                c,
                &actor.username,
                "closing_rules_saved",
                "closing",
                &detail,
            )
            .await?;
            view(c).await
        })
    }
}
