use super::*;

pub(super) async fn history(
    c: &mut SqliteConnection,
    doc_no: &str,
) -> Result<Vec<FxHistory>, AppError> {
    let rows: Vec<(String, String, String, String)> = sqlx::query_as(
        "SELECT at, actor, kind, detail FROM audit_event WHERE subject = ?1 AND kind LIKE 'fx_reval_doc_%' ORDER BY seq",
    )
    .bind(doc_no)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    Ok(rows
        .into_iter()
        .map(|(at, user, kind, detail)| FxHistory {
            at,
            user,
            action: kind.trim_start_matches("fx_reval_doc_").to_owned(),
            detail,
        })
        .collect())
}

pub(super) async fn entry_lines(
    c: &mut SqliteConnection,
    entry: LedgerEntryId,
) -> Result<Vec<FxEntryLine>, AppError> {
    let rows = sqlx::query(
        "SELECT a.code AS account, o.code AS object, l.side AS side, l.amount AS amount, l.memo AS memo \
         FROM ledger_line l JOIN account a ON a.id = l.account_id LEFT JOIN accounting_object o ON o.id = l.object_id \
         WHERE l.entry_id = ?1 ORDER BY l.line_no",
    )
    .bind(entry.blob())
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    rows.iter()
        .map(|r| {
            Ok(FxEntryLine {
                account_code: col(r, "account")?,
                object_code: col(r, "object")?,
                debit: col::<String>(r, "side")? == "D",
                amount: col(r, "amount")?,
                memo: col(r, "memo")?,
            })
        })
        .collect()
}

pub(super) async fn run_lines(
    c: &mut SqliteConnection,
    run: &Run,
    date: Date,
    rates: &[FxRateRow],
) -> Result<Vec<FxLine>, AppError> {
    let currencies = load::currencies(c).await?;
    let settings = load::settings(c).await?;
    let fm = currencies
        .get(&settings.functional_currency)
        .map_or(0, |x| x.minor_units);
    let rows = sqlx::query(
        "SELECT a.code AS code, a.name AS name, o.code AS ocode, o.name AS oname, b.bank_name AS bank, l.* \
         FROM fx_reval_line l JOIN account a ON a.id = l.account_id LEFT JOIN accounting_object o ON o.id = l.object_id \
         LEFT JOIN bank_account b ON b.gl_account = a.code WHERE l.run_id = ?1 ORDER BY l.line_no",
    )
    .bind(&run.id)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    rows.iter()
        .map(|r| {
            let currency: String = col(r, "currency")?;
            let cur = currencies.get(&CurrencyCode::new(&currency)?);
            let handling: String = col(r, "handling")?;
            let code: String = col(r, "code")?;
            let fc_net: i64 = col(r, "fc_net")?;
            let conv_before: i64 = col(r, "conv_before")?;
            let rate: Option<String> = col(r, "rate")?;
            let source: String = col(r, "rate_source")?;
            let rate_date = rate.as_ref().map(|_| {
                let account = (source == "account").then_some(code.as_str());
                rates
                    .iter()
                    .find(|x| x.currency == currency && x.account_code.as_deref() == account)
                    .and_then(|x| x.carried_from.clone())
                    .unwrap_or_else(|| d2s(date))
            });
            Ok(FxLine {
                account_name: col(r, "name")?,
                object_code: col(r, "ocode")?,
                object_name: col(r, "oname")?,
                bank_name: col(r, "bank")?,
                minor_units: cur.map_or(0, |c| c.minor_units),
                item_class: col(r, "item_class")?,
                fc_excluded: col(r, "fc_excluded")?,
                book_rate: cur.and_then(|c| book_rate(c, fm, fc_net, conv_before)),
                conv_after: col(r, "conv_after")?,
                diff: col(r, "diff")?,
                skipped_diff: col(r, "skipped_diff")?,
                selected: handling != "skipped" && handling != "advance",
                selectable: handling != "advance",
                exclusion_invalid: false,
                account_code: code,
                currency,
                handling,
                fc_net,
                conv_before,
                rate,
                rate_source: source,
                rate_date,
            })
        })
        .collect()
}

pub(super) fn line_totals(lines: &[FxLine]) -> FxTotals {
    let mut t = FxTotals::default();
    for l in lines {
        if l.diff > 0 {
            t.gain += l.diff;
        } else {
            t.loss -= l.diff;
        }
        if l.selectable {
            t.selectable += 1;
            if l.selected {
                t.selected += 1;
            } else {
                t.skipped += 1;
            }
        }
    }
    t.net = t.gain - t.loss;
    t
}

pub(crate) async fn doc_view(
    c: &mut SqliteConnection,
    actor: &Actor,
    id: &str,
) -> Result<FxDocView, AppError> {
    if let Some(no) = id.strip_prefix(LEGACY) {
        return legacy_view(c, actor, no).await;
    }
    let doc = find_doc(c, id).await?;
    let run = live_run(c, &doc.id).await?;
    let status = doc.status(run.as_ref());
    let mut view = FxDocView {
        id: doc.key()?,
        doc_no: doc.doc_no.clone(),
        reval_date: d2s(doc.date),
        memo: doc.memo.clone(),
        status: status.to_owned(),
        version: doc.version,
        skip_reason: doc.skip_reason.clone(),
        legacy: false,
        plan: empty_plan(doc.date),
        entry_no: None,
        entry_lines: Vec::new(),
        history: history(c, &doc.doc_no).await?,
        changed_after: false,
        can_unpost: false,
        unpost_block: None,
    };
    let Some(run) = run.filter(|_| status == "posted") else {
        let computed = compute_doc(c, &doc).await?;
        view.plan = plan_view(c, actor, &computed, Some(id)).await?;
        return Ok(view);
    };
    let rates = stored_rates(c, &doc.id).await?;
    let lines = run_lines(c, &run, doc.date, &rates).await?;
    view.plan.mode = run.mode.clone();
    view.plan.totals = line_totals(&lines);
    let skipped = stored_skips(c, &doc.id).await?;
    let now = compute(c, doc.date, &rates, &skipped, false).await?;
    view.changed_after = now.lines.iter().any(|l| l.diff != 0);
    view.plan.same_day = posted_on(c, doc.date, Some(id)).await?;
    view.plan.lines = lines;
    view.plan.rates = rates;
    view.entry_no = Some(run.entry_no);
    view.entry_lines = entry_lines(c, run.entry_id).await?;
    let keys = run_keys(c, &run.id).await?;
    view.unpost_block = unpost_block(c, actor, doc.date, run.entry_no, &keys).await?;
    view.can_unpost = view.unpost_block.is_none();
    Ok(view)
}

pub(super) async fn run_keys(
    c: &mut SqliteConnection,
    run: &[u8],
) -> Result<HashSet<ItemKey>, AppError> {
    let rows = sqlx::query(
        "SELECT account_id, object_id, currency FROM fx_reval_line WHERE run_id = ?1 AND handling NOT IN ('skipped','advance')",
    )
    .bind(run)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    key_rows(&rows)
}

pub(super) async fn unpost_block(
    c: &mut SqliteConnection,
    actor: &Actor,
    date: Date,
    entry_no: i64,
    keys: &HashSet<ItemKey>,
) -> Result<Option<String>, AppError> {
    if let Some(d) = blocker(posted_after(c, date, entry_no).await?, keys) {
        return Ok(Some(later_message(&d, "bỏ ghi phiếu này")?));
    }
    if let Err(e) = load::ensure_period_open(c, date).await {
        return Ok(Some(e.message_vi));
    }
    if !actor.has(Function::FxRevaluation, Action::UNPOST) {
        return Ok(Some(
            "Cần quyền Bỏ ghi của Đánh giá lại ngoại tệ.".to_owned(),
        ));
    }
    Ok(None)
}

pub(super) struct Old {
    pub(super) id: LedgerEntryId,
    pub(super) entry_no: i64,
    pub(super) date: Date,
}

pub(super) async fn old_entry(c: &mut SqliteConnection, no: &str) -> Result<Old, AppError> {
    let no: i64 = no.parse().map_err(|_| not_found())?;
    let r = sqlx::query(
        "SELECT id, posting_date FROM ledger_entry e WHERE source = 'fx_revalue' AND voided = 0 AND entry_no = ?1 \
         AND NOT EXISTS (SELECT 1 FROM fx_reval_run r WHERE r.entry_id = e.id)",
    )
    .bind(no)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?
    .ok_or_else(not_found)?;
    Ok(Old {
        id: get_entry_id(&r, "id")?,
        entry_no: no,
        date: s2d(&col::<String>(&r, "posting_date")?)?,
    })
}

pub(super) async fn old_lines(
    c: &mut SqliteConnection,
    id: LedgerEntryId,
) -> Result<Vec<FxLine>, AppError> {
    let currencies = load::currencies(c).await?;
    let rows = sqlx::query(
        "SELECT a.code AS code, a.name AS name, o.code AS ocode, o.name AS oname, b.bank_name AS bank, \
         l.fc_currency AS currency, l.fc_rate AS rate, l.side AS side, l.amount AS amount \
         FROM ledger_line l JOIN account a ON a.id = l.account_id LEFT JOIN accounting_object o ON o.id = l.object_id \
         LEFT JOIN bank_account b ON b.gl_account = a.code \
         WHERE l.entry_id = ?1 AND l.fc_currency IS NOT NULL AND l.fc_currency <> '' ORDER BY l.line_no",
    )
    .bind(id.blob())
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    rows.iter()
        .map(|r| {
            let currency: String = col(r, "currency")?;
            let amount: i64 = col(r, "amount")?;
            let code: String = col(r, "code")?;
            Ok(FxLine {
                account_name: col(r, "name")?,
                object_code: col(r, "ocode")?,
                object_name: col(r, "oname")?,
                bank_name: col(r, "bank")?,
                minor_units: currencies
                    .get(&CurrencyCode::new(&currency)?)
                    .map_or(0, |c| c.minor_units),
                item_class: if is_cash(&code) { "cash" } else { "" }.into(),
                handling: "adjust".into(),
                fc_net: 0,
                fc_excluded: 0,
                conv_before: 0,
                book_rate: None,
                rate: col(r, "rate")?,
                rate_source: String::new(),
                rate_date: None,
                conv_after: 0,
                diff: if col::<String>(r, "side")? == "D" {
                    amount
                } else {
                    -amount
                },
                skipped_diff: 0,
                selected: true,
                selectable: true,
                exclusion_invalid: false,
                account_code: code,
                currency,
            })
        })
        .collect()
}

pub(super) async fn old_keys(
    c: &mut SqliteConnection,
    id: LedgerEntryId,
) -> Result<HashSet<ItemKey>, AppError> {
    let rows = sqlx::query(
        "SELECT account_id, object_id, fc_currency AS currency FROM ledger_line \
         WHERE entry_id = ?1 AND fc_currency IS NOT NULL AND fc_currency <> ''",
    )
    .bind(id.blob())
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    key_rows(&rows)
}

pub(super) async fn legacy_view(
    c: &mut SqliteConnection,
    actor: &Actor,
    no: &str,
) -> Result<FxDocView, AppError> {
    let old = old_entry(c, no).await?;
    let lines = old_lines(c, old.id).await?;
    let keys = old_keys(c, old.id).await?;
    let unpost_block = unpost_block(c, actor, old.date, old.entry_no, &keys).await?;
    let mut plan = empty_plan(old.date);
    plan.totals = line_totals(&lines);
    plan.lines = lines;
    Ok(FxDocView {
        id: format!("{LEGACY}{}", old.entry_no),
        doc_no: format!("Bản cũ {}", old.entry_no),
        reval_date: d2s(old.date),
        memo: "Lần đánh giá ghi trước khi có phiếu: không có bảng kê chi tiết.".into(),
        status: "posted".into(),
        version: 0,
        skip_reason: String::new(),
        legacy: true,
        plan,
        entry_no: Some(old.entry_no),
        entry_lines: entry_lines(c, old.id).await?,
        history: Vec::new(),
        changed_after: false,
        can_unpost: unpost_block.is_none(),
        unpost_block,
    })
}
