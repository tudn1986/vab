use crate::codec::*;
use crate::posting::{context_for, post_draft};
use crate::stock::bad;
use crate::{Db, audit, db, in_tx, load};
use sqlx::SqliteConnection;
use std::collections::HashMap;
use time::Date;
use uuid::Uuid;
use vab_app::AppError;
use vab_app::fx_issue::*;
use vab_domain::closing::{FxAdjustment, build_fx_adjust};
use vab_domain::permission::Actor;
use vab_domain::posting::check_period;
use vab_domain::*;

vab_app::fx_issue_ops!(impl_port);

impl Db {
    pub fn fx_issue(&self) -> vab_app::service::FxIssueService<'_, Db> {
        vab_app::service::FxIssueService::new(self)
    }
}

type Ids = HashMap<Key, (AccountId, CurrencyCode, Option<ObjectId>)>;

fn line_ref(entry: &[u8], line_no: i64) -> Result<String, AppError> {
    Ok(format!("{}:{line_no}", uuid_of(entry)?))
}

fn parse_ref(s: &str) -> Result<(Vec<u8>, i64), AppError> {
    let wrong = || bad("Mã dòng sổ không hợp lệ.");
    let (u, n) = s.trim().rsplit_once(':').ok_or_else(wrong)?;
    let u = Uuid::parse_str(u).map_err(|_| wrong())?;
    let n: i64 = n.parse().map_err(|_| wrong())?;
    Ok((u.as_bytes().to_vec(), n))
}

fn range(from: &str, to: &str) -> Result<(Date, Date), AppError> {
    let p = |s: &str| {
        vab_domain::dates::parse_date(s.trim()).map_err(|_| bad("Ngày phải theo dạng YYYY-MM-DD."))
    };
    let (f, t) = (p(from)?, p(to)?);
    if f > t {
        return Err(bad("Từ ngày phải trước hoặc bằng đến ngày."));
    }
    Ok((f, t))
}

async fn moves(c: &mut SqliteConnection, to: Date) -> Result<(Vec<Move>, Ids), AppError> {
    let rows = sqlx::query(
        "SELECT l.entry_id AS eid, l.line_no AS ln, l.account_id AS account_id, a.code AS acode, l.fc_currency AS cur, \
         CASE WHEN a.object_kind IS NOT NULL THEN l.object_id END AS obj, \
         CASE WHEN a.object_kind IS NOT NULL THEN o.code END AS ocode, \
         l.side AS side, l.amount AS amount, COALESCE(l.fc_original, 0) AS orig, COALESCE(l.fc_rate, '') AS rate, \
         l.memo AS memo, e.posting_date AS d, e.entry_no AS no, e.source AS source \
         FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
         LEFT JOIN accounting_object o ON o.id = l.object_id \
         WHERE e.posting_date <= ?1 AND e.voided = 0 AND l.fc_currency IS NOT NULL AND l.fc_currency <> '' AND a.track_fx = 1 AND (a.code LIKE '111%' OR a.code LIKE '112%') \
         ORDER BY e.posting_date, e.entry_no, l.line_no"
    )
    .bind(d2s(to))
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut out = Vec::with_capacity(rows.len());
    let mut ids = Ids::new();
    for r in &rows {
        let cur: String = col(r, "cur")?;
        let key: Key = (col(r, "acode")?, cur.clone(), col(r, "ocode")?);
        ids.entry(key.clone()).or_insert((
            get_account_id(r, "account_id")?,
            CurrencyCode::new(&cur)?,
            opt_blob_id(r, "obj", ObjectId::from_uuid)?,
        ));
        let eid: Vec<u8> = col(r, "eid")?;
        let side: String = col(r, "side")?;
        let source: String = col(r, "source")?;
        out.push(Move {
            key,
            line: line_ref(&eid, col(r, "ln")?)?,
            date: s2d(&col::<String>(r, "d")?)?,
            entry_no: col(r, "no")?,
            debit: side == "D",
            amount: col(r, "amount")?,
            original: col::<i64>(r, "orig")?.abs(),
            rate: col(r, "rate")?,
            own: source == SOURCE,
            memo: col(r, "memo")?,
        });
    }
    Ok((out, ids))
}

async fn all_picks(
    c: &mut SqliteConnection,
) -> Result<HashMap<String, Vec<(String, i64)>>, AppError> {
    type Row = (Vec<u8>, i64, Vec<u8>, i64, i64);
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT p.entry_id, p.line_no, p.src_entry_id, p.src_line_no, p.original FROM fx_issue_pick p \
         JOIN ledger_entry e ON e.id = p.entry_id JOIN ledger_entry s ON s.id = p.src_entry_id \
         WHERE e.voided = 0 AND s.voided = 0 ORDER BY 1, 2, 3, 4",
    )
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut m: HashMap<String, Vec<(String, i64)>> = HashMap::new();
    for (e, n, se, sn, o) in rows {
        m.entry(line_ref(&e, n)?)
            .or_default()
            .push((line_ref(&se, sn)?, o));
    }
    Ok(m)
}

async fn plan(
    c: &mut SqliteConnection,
    from: Date,
    to: Date,
) -> Result<(FxIssueView, Vec<Move>, Ids), AppError> {
    let settings = load::settings(c).await?;
    let specific = settings.book_rate == BookRateMethod::SpecificIdentification;
    let (mv, ids) = moves(c, to).await?;
    let picks = if specific {
        all_picks(c).await?
    } else {
        HashMap::new()
    };
    let calc = compute(&mv, from, specific, &picks)?;
    let gain = calc
        .adjust
        .iter()
        .filter(|a| a.diff > 0)
        .map(|a| a.diff)
        .sum();
    let loss = calc
        .adjust
        .iter()
        .filter(|a| a.diff < 0)
        .map(|a| -a.diff)
        .sum();
    let view = FxIssueView {
        from: d2s(from),
        to: d2s(to),
        method: settings.book_rate.as_str().to_owned(),
        lines: calc.lines,
        adjust: calc.adjust,
        gain,
        loss,
        unpicked: calc.unpicked,
        entry_no: None,
    };
    Ok((view, mv, ids))
}

async fn rate_for(
    c: &mut SqliteConnection,
    mv: &[Move],
    key: &Key,
    to: Date,
) -> Result<ExchangeRate, AppError> {
    if let Some(r) = mv
        .iter()
        .rev()
        .find(|m| &m.key == key && !m.own && !m.rate.is_empty())
    {
        return Ok(ExchangeRate::parse(&r.rate)?);
    }
    load::table_rate(c, &key.1, to).await?.ok_or_else(|| {
        AppError::new(
            vab_app::ErrorKind::Invariant,
            "fx_invalid",
            format!("Thiếu tỷ giá {} đến ngày {}.", key.1, d2s(to)),
        )
    })
}

struct LineInfo {
    entry: Vec<u8>,
    line_no: i64,
    account_id: Vec<u8>,
    account_code: String,
    currency: String,
    object: Option<Vec<u8>>,
    object_code: Option<String>,
    tracks_object: bool,
    debit: bool,
    original: i64,
    date: String,
}

async fn line_info(c: &mut SqliteConnection, r: &str) -> Result<LineInfo, AppError> {
    let (e, n) = parse_ref(r)?;
    let row = sqlx::query(
        "SELECT l.account_id AS account_id, a.code AS acode, l.fc_currency AS cur, l.object_id AS obj, o.code AS ocode, \
         a.object_kind IS NOT NULL AS tracks, l.side AS side, COALESCE(l.fc_original, 0) AS orig, \
         e.posting_date AS d, e.voided AS voided, e.source AS source \
         FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
         LEFT JOIN accounting_object o ON o.id = l.object_id \
         WHERE l.entry_id = ?1 AND l.line_no = ?2 AND l.fc_currency IS NOT NULL AND a.track_fx = 1 AND (a.code LIKE '111%' OR a.code LIKE '112%')"
    )
    .bind(&e)
    .bind(n)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?
    .ok_or_else(|| AppError::not_found("dòng ngoại tệ của tài khoản tiền"))?;
    let voided: i64 = col(&row, "voided")?;
    let source: String = col(&row, "source")?;
    let orig: i64 = col(&row, "orig")?;
    if voided != 0 || source == SOURCE || orig <= 0 {
        return Err(bad(
            "Dòng này không phải dòng thu, chi ngoại tệ còn hiệu lực.",
        ));
    }
    let side: String = col(&row, "side")?;
    let tracks: i64 = col(&row, "tracks")?;
    Ok(LineInfo {
        entry: e,
        line_no: n,
        account_id: col(&row, "account_id")?,
        account_code: col(&row, "acode")?,
        currency: col(&row, "cur")?,
        object: col(&row, "obj")?,
        object_code: col(&row, "ocode")?,
        tracks_object: tracks != 0,
        debit: side == "D",
        original: orig.abs(),
        date: col(&row, "d")?,
    })
}

async fn current_picks(c: &mut SqliteConnection, i: &LineInfo) -> Result<Vec<FxPick>, AppError> {
    let rows: Vec<(Vec<u8>, i64, i64)> = sqlx::query_as(
        "SELECT src_entry_id, src_line_no, original FROM fx_issue_pick WHERE entry_id = ?1 AND line_no = ?2 ORDER BY 1, 2",
    )
    .bind(&i.entry)
    .bind(i.line_no)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    rows.into_iter()
        .map(|(e, n, o)| {
            Ok(FxPick {
                source: line_ref(&e, n)?,
                original: o,
            })
        })
        .collect()
}

async fn candidates(
    c: &mut SqliteConnection,
    i: &LineInfo,
) -> Result<Vec<FxIssueSource>, AppError> {
    let rows = sqlx::query(
        "SELECT l.entry_id AS eid, l.line_no AS ln, e.posting_date AS d, e.entry_no AS no, l.amount AS amount, \
         ABS(l.fc_original) AS orig, COALESCE(l.fc_rate, '') AS rate, l.memo AS memo, \
         ABS(l.fc_original) - COALESCE((SELECT SUM(p.original) FROM fx_issue_pick p \
            JOIN ledger_entry pe ON pe.id = p.entry_id AND pe.voided = 0 WHERE p.src_entry_id = l.entry_id AND p.src_line_no = l.line_no \
            AND NOT (p.entry_id = ?6 AND p.line_no = ?7)), 0) AS remaining \
         FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id \
         WHERE l.account_id = ?1 AND l.fc_currency = ?2 AND (?3 = 0 OR l.object_id IS ?4) AND l.side = ?5 \
         AND e.voided = 0 AND e.source <> 'fx_issue' AND COALESCE(l.fc_original, 0) <> 0 AND e.posting_date <= ?8 \
         AND NOT (l.entry_id = ?6 AND l.line_no = ?7) \
         ORDER BY e.posting_date, e.entry_no, l.line_no",
    )
    .bind(&i.account_id)
    .bind(&i.currency)
    .bind(i64::from(i.tracks_object))
    .bind(&i.object)
    .bind(if i.debit { "C" } else { "D" })
    .bind(&i.entry)
    .bind(i.line_no)
    .bind(&i.date)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut out = Vec::with_capacity(rows.len());
    for r in &rows {
        let eid: Vec<u8> = col(r, "eid")?;
        out.push(FxIssueSource {
            line: line_ref(&eid, col(r, "ln")?)?,
            posting_date: col(r, "d")?,
            entry_no: col(r, "no")?,
            original: col(r, "orig")?,
            amount: col(r, "amount")?,
            rate: col(r, "rate")?,
            remaining: col(r, "remaining")?,
            memo: col(r, "memo")?,
        });
    }
    Ok(out)
}

async fn source_view(
    c: &mut SqliteConnection,
    i: &LineInfo,
) -> Result<FxIssueSourceView, AppError> {
    Ok(FxIssueSourceView {
        line: line_ref(&i.entry, i.line_no)?,
        account_code: i.account_code.clone(),
        currency: i.currency.clone(),
        object: i.object_code.clone().filter(|_| i.tracks_object),
        original: i.original,
        picks: current_picks(c, i).await?,
        sources: candidates(c, i).await?,
    })
}

async fn no_later_revaluation(c: &mut SqliteConnection, to: Date) -> Result<(), AppError> {
    let last: Option<String> = sqlx::query_scalar(
        "SELECT MAX(posting_date) FROM ledger_entry WHERE source = 'fx_revalue' AND voided = 0 AND posting_date > ?1",
    )
    .bind(d2s(to))
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    let Some(last) = last else {
        return Ok(());
    };
    let last = s2d(&last)?;
    let last = format!(
        "{:02}/{:02}/{}",
        last.day(),
        u8::from(last.month()),
        last.year()
    );
    Err(AppError::conflict(
        "not_latest_run",
        format!(
            "Đã đánh giá lại ngoại tệ đến ngày {last}. Hãy tính tỷ giá xuất quỹ đến ngày {last} trở đi, rồi đánh giá lại ngoại tệ ngày đó lần nữa."
        ),
    ))
}

impl Db {
    pub(crate) async fn fx_issue_preview(
        &self,
        _actor: &Actor,
        input: &FxIssueRange,
    ) -> Result<FxIssueView, AppError> {
        let (from, to) = range(&input.from, &input.to)?;
        let mut r = self.read().await?;
        Ok(plan(&mut r, from, to).await?.0)
    }

    pub(crate) async fn fx_issue_post(
        &self,
        actor: &Actor,
        input: &FxIssueRange,
    ) -> Result<FxIssueView, AppError> {
        let (from, to) = range(&input.from, &input.to)?;
        in_tx!(self, |tx| {
            let c = tx.c();
            no_later_revaluation(c, to).await?;
            let (view, mv, ids) = plan(c, from, to).await?;
            let mut adjs = Vec::new();
            for a in view.adjust.iter().filter(|a| a.diff != 0) {
                let k: Key = (a.account_code.clone(), a.currency.clone(), a.object.clone());
                let (account_id, currency, object_id) = *ids
                    .get(&k)
                    .ok_or_else(|| AppError::internal("thiếu tài khoản tiền"))?;
                adjs.push(FxAdjustment {
                    account_id,
                    currency,
                    object_id,
                    rate: Some(rate_for(c, &mv, &k, to).await?),
                    diff: a.diff,
                });
            }
            if adjs.is_empty() {
                return Err(AppError::conflict(
                    "nothing_to_do",
                    "Không có chênh lệch tỷ giá xuất quỹ cần điều chỉnh.".to_owned(),
                ));
            }
            let ctx = context_for(c, to, None).await?;
            let period = check_period(&ctx, to)?.id;
            let gain = ctx
                .fx_gain_account
                .ok_or_else(|| crate::leafpick::no_fx("515"))?;
            let loss = ctx
                .fx_loss_account
                .ok_or_else(|| crate::leafpick::no_fx("635"))?;
            let prefix = format!("{}..{}:", d2s(from), d2s(to));
            let k: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM ledger_entry WHERE source = ?1 AND source_key LIKE ?2",
            )
            .bind(SOURCE)
            .bind(format!("{prefix}%"))
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
            let mut draft =
                build_fx_adjust(&adjs, gain, loss, &ctx, to, period, &format!("{prefix}{k}"))?;
            draft.source = SOURCE.into();
            for l in &mut draft.lines {
                l.memo = if l.memo.contains("lãi") {
                    "Tính tỷ giá xuất quỹ: lãi chênh lệch tỷ giá".into()
                } else {
                    "Tính tỷ giá xuất quỹ: lỗ chênh lệch tỷ giá".into()
                };
            }
            let posted = post_draft(c, &draft, actor.user_id, "").await?;
            audit::append(
                c,
                &actor.username,
                "fx_issue_posted",
                &format!("{}..{}", d2s(from), d2s(to)),
                &format!("entry {}", posted.entry_no),
            )
            .await?;
            Ok::<FxIssueView, AppError>(FxIssueView {
                entry_no: Some(posted.entry_no),
                ..view
            })
        })
    }

    pub(crate) async fn fx_issue_sources(
        &self,
        _actor: &Actor,
        line: &str,
    ) -> Result<FxIssueSourceView, AppError> {
        let mut r = self.read().await?;
        let i = line_info(&mut r, line).await?;
        source_view(&mut r, &i).await
    }

    pub(crate) async fn set_fx_issue_picks(
        &self,
        actor: &Actor,
        input: &FxPickInput,
    ) -> Result<FxIssueSourceView, AppError> {
        if input.picks.len() > 100 {
            return Err(bad("Chọn tối đa 100 chứng từ gốc cho một dòng."));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let i = line_info(c, &input.line).await?;
            let cands = candidates(c, &i).await?;
            let mut total = 0i64;
            let mut seen = std::collections::HashSet::new();
            for p in &input.picks {
                if p.original <= 0 {
                    return Err(bad("Số nguyên tệ chọn phải lớn hơn 0."));
                }
                let (se, sn) = parse_ref(&p.source)?;
                let key = line_ref(&se, sn)?;
                if !seen.insert(key.clone()) {
                    return Err(bad("Một chứng từ gốc chỉ chọn một lần cho mỗi dòng."));
                }
                let s = cands.iter().find(|x| x.line == key).ok_or_else(|| {
                    bad("Chứng từ gốc phải là dòng thu ngoại tệ cùng tài khoản, loại tiền, có trước dòng chi.")
                })?;
                if p.original > s.remaining {
                    return Err(bad(format!(
                        "Dòng nhập số {} chỉ còn {} nguyên tệ để chọn.",
                        s.entry_no, s.remaining
                    )));
                }
                total += p.original;
            }
            if total > i.original {
                return Err(bad("Tổng nguyên tệ chọn vượt số nguyên tệ của dòng chi."));
            }
            sqlx::query("DELETE FROM fx_issue_pick WHERE entry_id = ?1 AND line_no = ?2")
                .bind(&i.entry)
                .bind(i.line_no)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            for p in &input.picks {
                let (se, sn) = parse_ref(&p.source)?;
                sqlx::query(
                    "INSERT INTO fx_issue_pick (entry_id, line_no, src_entry_id, src_line_no, original) VALUES (?1, ?2, ?3, ?4, ?5)",
                )
                .bind(&i.entry)
                .bind(i.line_no)
                .bind(se)
                .bind(sn)
                .bind(p.original)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            }
            audit::append(
                c,
                &actor.username,
                "fx_issue_picks",
                &input.line,
                &total.to_string(),
            )
            .await?;
            source_view(c, &i).await
        })
    }

    pub(crate) async fn set_fx_issue_method(
        &self,
        actor: &Actor,
        input: &FxMethodInput,
    ) -> Result<FxMethodView, AppError> {
        let m = BookRateMethod::parse(input.method.trim()).map_err(|_| {
            bad("Phương pháp phải là weighted_average hoặc specific_identification.")
        })?;
        in_tx!(self, |tx| {
            let c = tx.c();
            sqlx::query("UPDATE accounting_settings SET book_rate = ?1 WHERE id = 1")
                .bind(m.as_str())
                .execute(&mut *c)
                .await
                .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "fx_issue_method",
                "accounting_settings",
                m.as_str(),
            )
            .await?;
            Ok::<FxMethodView, AppError>(FxMethodView {
                method: m.as_str().to_owned(),
            })
        })
    }
}
