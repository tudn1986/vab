mod ops;
mod view;
mod write;

use super::*;
use crate::closing_rules::cancel_entry;
use crate::posting::post_draft;
use crate::{audit, in_tx};
use uuid::Uuid;
use vab_domain::permission::{Action, Actor, Function};
use view::*;
use write::*;
pub(crate) use write::{input_date, insert_doc, post_run, unpost_doc_row};

const LEGACY: &str = "legacy-";

pub(crate) struct Doc {
    pub(crate) id: Vec<u8>,
    pub(crate) doc_no: String,
    pub(crate) date: Date,
    memo: String,
    posted: bool,
    ever_posted: bool,
    skip_reason: String,
    version: i64,
}

pub(crate) struct Run {
    id: Vec<u8>,
    entry_id: LedgerEntryId,
    entry_no: i64,
    mode: String,
    gain: i64,
    loss: i64,
}

impl Doc {
    fn key(&self) -> Result<String, AppError> {
        Ok(Uuid::from_slice(&self.id)
            .map_err(AppError::internal)?
            .to_string())
    }

    fn status(&self, run: Option<&Run>) -> &'static str {
        match run {
            Some(_) if self.posted => "posted",
            _ if self.ever_posted => "unposted",
            _ => "draft",
        }
    }
}

fn not_found() -> AppError {
    AppError::not_found("phiếu đánh giá lại ngoại tệ")
}

fn posted_doc() -> AppError {
    AppError::conflict(
        "fx_doc_posted",
        "Phiếu đã ghi sổ. Hãy bỏ ghi trước khi sửa hoặc xóa.",
    )
}

fn nothing(msg: &str) -> AppError {
    AppError::conflict("nothing_to_do", msg.to_owned())
}

fn check_version(doc: &Doc, version: Option<i64>) -> Result<(), AppError> {
    match version {
        Some(v) if v == doc.version => Ok(()),
        Some(_) => Err(AppError::conflict(
            "version_conflict",
            "Phiếu vừa được người khác sửa. Hãy mở lại rồi làm tiếp.",
        )),
        None => Err(AppError::new(
            ErrorKind::VersionRequired,
            "version_required",
            "Thiếu phiên bản của phiếu đang sửa.",
        )),
    }
}

async fn find_doc(c: &mut SqliteConnection, id: &str) -> Result<Doc, AppError> {
    let id = Uuid::parse_str(id).map_err(|_| not_found())?;
    let r = sqlx::query("SELECT * FROM fx_reval_doc WHERE id = ?1")
        .bind(id.as_bytes().to_vec())
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?
        .ok_or_else(not_found)?;
    Ok(Doc {
        id: col(&r, "id")?,
        doc_no: col(&r, "doc_no")?,
        date: s2d(&col::<String>(&r, "reval_date")?)?,
        memo: col(&r, "memo")?,
        posted: col::<String>(&r, "status")? == "posted",
        ever_posted: col::<i64>(&r, "ever_posted")? != 0,
        skip_reason: col(&r, "skip_reason")?,
        version: col(&r, "version")?,
    })
}

async fn live_run(c: &mut SqliteConnection, doc: &[u8]) -> Result<Option<Run>, AppError> {
    let r = sqlx::query(
        "SELECT r.id AS id, r.entry_id AS entry_id, e.entry_no AS entry_no, r.mode AS mode, r.gain AS gain, r.loss AS loss \
         FROM fx_reval_run r JOIN ledger_entry e ON e.id = r.entry_id WHERE r.doc_id = ?1 AND e.voided = 0 \
         ORDER BY e.entry_no DESC LIMIT 1",
    )
    .bind(doc)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    r.map(|r| {
        Ok(Run {
            id: col(&r, "id")?,
            entry_id: get_entry_id(&r, "entry_id")?,
            entry_no: col(&r, "entry_no")?,
            mode: col(&r, "mode")?,
            gain: col(&r, "gain")?,
            loss: col(&r, "loss")?,
        })
    })
    .transpose()
}

async fn stored_rates(c: &mut SqliteConnection, doc: &[u8]) -> Result<Vec<FxRateRow>, AppError> {
    let rows = sqlx::query(
        "SELECT r.currency AS currency, a.code AS code, b.bank_name AS bank, r.picked AS picked, r.manual AS manual, \
         r.kind AS kind, r.buy AS buy, r.sell AS sell, r.rate AS rate, r.source AS source, r.carried_from AS carried_from \
         FROM fx_reval_rate r LEFT JOIN account a ON a.id = r.account_id LEFT JOIN bank_account b ON b.gl_account = a.code \
         WHERE r.doc_id = ?1 ORDER BY r.line_no",
    )
    .bind(doc)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    rows.iter()
        .map(|r| {
            Ok(FxRateRow {
                currency: col(r, "currency")?,
                account_code: col(r, "code")?,
                bank_name: col(r, "bank")?,
                picked: col::<i64>(r, "picked")? != 0,
                manual: col::<i64>(r, "manual")? != 0,
                kind: col(r, "kind")?,
                buy: col(r, "buy")?,
                sell: col(r, "sell")?,
                rate: col(r, "rate")?,
                source: col(r, "source")?,
                carried_from: col(r, "carried_from")?,
                nearest_date: None,
                nearest_rate: None,
            })
        })
        .collect()
}

async fn stored_skips(c: &mut SqliteConnection, doc: &[u8]) -> Result<Vec<FxItemKey>, AppError> {
    let rows: Vec<(String, Option<String>, String)> = sqlx::query_as(
        "SELECT a.code, o.code, s.currency FROM fx_reval_skip s JOIN account a ON a.id = s.account_id \
         LEFT JOIN accounting_object o ON o.id = s.object_id WHERE s.doc_id = ?1",
    )
    .bind(doc)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    Ok(rows
        .into_iter()
        .map(|(account_code, object_code, currency)| FxItemKey {
            account_code,
            object_code,
            currency,
        })
        .collect())
}

async fn compute_doc(c: &mut SqliteConnection, doc: &Doc) -> Result<Computed, AppError> {
    let rates = stored_rates(c, &doc.id).await?;
    let skips = stored_skips(c, &doc.id).await?;
    compute(c, doc.date, &rates, &skips, false).await
}

pub(super) struct FxTrialDoc {
    pub(super) doc_no: String,
    pub(super) date: Date,
    pub(super) computed: Computed,
    pub(super) mode: String,
}

pub(super) async fn trial_doc(c: &mut SqliteConnection, id: &str) -> Result<FxTrialDoc, AppError> {
    let doc = find_doc(c, id).await?;
    if doc.posted {
        return Err(AppError::conflict(
            "fx_doc_posted",
            format!(
                "Phiếu {} đã ghi sổ: xem báo cáo như bình thường.",
                doc.doc_no
            ),
        ));
    }
    let computed = compute_doc(c, &doc).await?;
    let need = computed.need_rate();
    if !need.is_empty() {
        return Err(rate_missing(&need, doc.date));
    }
    if computed.exclusion_invalid() {
        return Err(AppError::new(
            ErrorKind::Invariant,
            "fx_exclusion_invalid",
            "Phần khai không đánh giá lại lớn hơn số còn nợ. Hãy khai lại.",
        ));
    }
    let mode = reval_mode(c).await?;
    Ok(FxTrialDoc {
        doc_no: doc.doc_no,
        date: doc.date,
        computed,
        mode,
    })
}

pub(crate) struct Posted {
    doc: FxDocRef,
    keys: HashSet<ItemKey>,
}

impl Posted {
    pub(crate) fn touches(&self, keys: &HashSet<ItemKey>) -> bool {
        !self.keys.is_disjoint(keys)
    }
}

fn key_rows(rows: &[sqlx::sqlite::SqliteRow]) -> Result<HashSet<ItemKey>, AppError> {
    rows.iter()
        .map(|r| {
            Ok(ItemKey {
                account_id: get_account_id(r, "account_id")?,
                currency: CurrencyCode::new(&col::<String>(r, "currency")?)?,
                object_id: opt_blob_id(r, "object_id", ObjectId::from_uuid)?,
            })
        })
        .collect()
}

pub(crate) async fn posted_after(
    c: &mut SqliteConnection,
    date: Date,
    after: i64,
) -> Result<Vec<Posted>, AppError> {
    let mut out = Vec::new();
    let runs = sqlx::query(
        "SELECT r.id AS run, d.id AS doc, d.doc_no AS doc_no, r.reval_date AS date FROM fx_reval_run r \
         JOIN ledger_entry e ON e.id = r.entry_id JOIN fx_reval_doc d ON d.id = r.doc_id \
         WHERE e.voided = 0 AND (r.reval_date > ?1 OR (r.reval_date = ?1 AND e.entry_no > ?2)) \
         ORDER BY r.reval_date DESC, e.entry_no DESC",
    )
    .bind(d2s(date))
    .bind(after)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    for r in &runs {
        out.push(Posted {
            doc: FxDocRef {
                id: Uuid::from_slice(&col::<Vec<u8>>(r, "doc")?)
                    .map_err(AppError::internal)?
                    .to_string(),
                doc_no: col(r, "doc_no")?,
                reval_date: col(r, "date")?,
            },
            keys: run_keys(c, &col::<Vec<u8>>(r, "run")?).await?,
        });
    }
    let old = sqlx::query(
        "SELECT e.id AS id, e.entry_no AS entry_no, e.posting_date AS date FROM ledger_entry e \
         WHERE e.source = 'fx_revalue' AND e.voided = 0 AND NOT EXISTS (SELECT 1 FROM fx_reval_run r WHERE r.entry_id = e.id) \
         AND (e.posting_date > ?1 OR (e.posting_date = ?1 AND e.entry_no > ?2)) ORDER BY e.posting_date DESC, e.entry_no DESC",
    )
    .bind(d2s(date))
    .bind(after)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    for r in &old {
        let no: i64 = col(r, "entry_no")?;
        out.push(Posted {
            doc: FxDocRef {
                id: format!("{LEGACY}{no}"),
                doc_no: format!("bút toán {no}"),
                reval_date: col(r, "date")?,
            },
            keys: old_keys(c, get_entry_id(r, "id")?).await?,
        });
    }
    Ok(out)
}

fn blocker(later: Vec<Posted>, keys: &HashSet<ItemKey>) -> Option<FxDocRef> {
    later
        .into_iter()
        .find(|p| !p.keys.is_disjoint(keys))
        .map(|p| p.doc)
}

fn later_message(d: &FxDocRef, verb: &str) -> Result<String, AppError> {
    Ok(format!(
        "Có phiếu {} ngày {} ghi sau, dùng chung khoản mục. Hãy bỏ ghi phiếu đó trước rồi {verb}.",
        d.doc_no,
        dmy(s2d(&d.reval_date)?)
    ))
}

fn later_error(d: FxDocRef, verb: &str) -> Result<AppError, AppError> {
    Ok(
        AppError::conflict("not_latest_run", later_message(&d, verb)?)
            .with_details(serde_json::json!({ "doc": d })),
    )
}

async fn posted_on(
    c: &mut SqliteConnection,
    date: Date,
    except: Option<&str>,
) -> Result<Vec<FxDocRef>, AppError> {
    let rows: Vec<(Vec<u8>, String)> = sqlx::query_as(
        "SELECT DISTINCT d.id, d.doc_no FROM fx_reval_run r JOIN ledger_entry e ON e.id = r.entry_id \
         JOIN fx_reval_doc d ON d.id = r.doc_id WHERE e.voided = 0 AND r.reval_date = ?1 ORDER BY d.doc_no",
    )
    .bind(d2s(date))
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut out = Vec::new();
    for (id, doc_no) in rows {
        let id = Uuid::from_slice(&id)
            .map_err(AppError::internal)?
            .to_string();
        if except != Some(id.as_str()) {
            out.push(FxDocRef {
                id,
                doc_no,
                reval_date: d2s(date),
            });
        }
    }
    Ok(out)
}

fn plain_rate(r: &str) -> &str {
    if r.contains('.') {
        r.trim_end_matches('0').trim_end_matches('.')
    } else {
        r
    }
}

async fn rate_conflicts(
    c: &mut SqliteConnection,
    computed: &Computed,
    posted: &[FxDocRef],
) -> Result<Vec<FxRateConflict>, AppError> {
    let mut out = Vec::new();
    for doc in posted {
        let id = Uuid::parse_str(&doc.id).map_err(AppError::internal)?;
        let used: Vec<(String, Option<String>, String)> = sqlx::query_as(
            "SELECT r.currency, a.code, r.rate FROM fx_reval_rate r LEFT JOIN account a ON a.id = r.account_id \
             WHERE r.doc_id = ?1 AND r.picked = 1 AND r.rate IS NOT NULL ORDER BY r.line_no",
        )
        .bind(id.as_bytes().to_vec())
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        for (currency, account_code, rate) in used {
            let differs = computed.grid.iter().any(|g| {
                g.picked
                    && g.currency == currency
                    && g.account_code == account_code
                    && g.rate
                        .as_deref()
                        .is_some_and(|now| plain_rate(now) != plain_rate(&rate))
            });
            if differs {
                out.push(FxRateConflict {
                    currency,
                    account_code,
                    rate,
                    doc_no: doc.doc_no.clone(),
                });
            }
        }
    }
    Ok(out)
}

fn money(v: i64) -> String {
    let digits = v.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(ch);
    }
    if v < 0 { format!("-{out}") } else { out }
}

pub(crate) async fn plan_view(
    c: &mut SqliteConnection,
    actor: &Actor,
    computed: &Computed,
    doc_id: Option<&str>,
) -> Result<FxPlanView, AppError> {
    let date = computed.book.date;
    let totals = computed.totals()?;
    let later = blocker(
        posted_after(c, date, i64::MAX).await?,
        &computed.selected_keys(),
    );
    let closed = load::ensure_period_open(c, date).await.err();
    let mut block: Option<(&str, String)> = None;
    if computed.exclusion_invalid() {
        block = Some((
            "exclusion_invalid",
            "Phần khai không đánh giá lại lớn hơn số còn nợ. Hãy khai lại.".into(),
        ));
    } else if !totals.need_rate.is_empty() {
        block = Some((
            "need_rate",
            rate_missing(&totals.need_rate, date).message_vi,
        ));
    } else if totals.selected == 0 && totals.selectable > 0 {
        block = Some(("nothing_selected", "Chưa chọn khoản nào.".into()));
    } else if totals.gain == 0 && totals.loss == 0 {
        block = Some(("nothing_to_do", "Không có chênh lệch cần ghi.".into()));
    } else if let Some(d) = &later {
        block = Some(("not_latest_run", later_message(d, "ghi")?));
    } else if let Some(e) = closed {
        block = Some((
            "period_locked",
            format!("{} Vẫn lập được báo cáo thử.", e.message_vi),
        ));
    } else if !actor.has(Function::FxRevaluation, Action::POST) {
        block = Some((
            "no_permission",
            "Cần quyền Ghi sổ của Đánh giá lại ngoại tệ.".into(),
        ));
    }
    let same_day = posted_on(c, date, doc_id).await?;
    let rate_conflicts = rate_conflicts(c, computed, &same_day).await?;
    let mid_period = load::period_for(c, date)
        .await?
        .is_some_and(|(p, _)| p.end != date);
    Ok(FxPlanView {
        date: d2s(date),
        mode: computed.book.mode.clone(),
        rates: computed.grid.clone(),
        lines: computed.view_lines(),
        totals,
        plan_hash: computed.hash(),
        can_post: block.is_none(),
        block_reason: block.as_ref().map(|b| b.0.to_owned()),
        block_message: block.map(|b| b.1),
        blocking_doc: later,
        same_day,
        rate_conflicts,
        mid_period,
    })
}

fn empty_plan(date: Date) -> FxPlanView {
    FxPlanView {
        date: d2s(date),
        mode: String::new(),
        rates: Vec::new(),
        lines: Vec::new(),
        totals: FxTotals::default(),
        plan_hash: String::new(),
        can_post: false,
        block_reason: None,
        block_message: None,
        blocking_doc: None,
        same_day: Vec::new(),
        rate_conflicts: Vec::new(),
        mid_period: false,
    }
}
