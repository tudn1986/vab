use super::*;

pub(super) async fn next_no(c: &mut SqliteConnection, date: Date) -> Result<String, AppError> {
    let rule = crate::vouchers::rule_by_code(c, "DG").await?;
    let mut seq = crate::vouchers::counter_next(c, &rule, date).await?;
    loop {
        let no = rule
            .format(date, u64::try_from(seq).map_err(AppError::internal)?)?
            .to_string();
        seq += 1;
        let taken: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM fx_reval_doc WHERE doc_no = ?1")
            .bind(&no)
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
        if taken == 0 {
            crate::vouchers::set_counter(c, &rule, date, seq).await?;
            return Ok(no);
        }
    }
}

pub(super) fn account_of(computed: &Computed, code: Option<&str>) -> Option<Vec<u8>> {
    let code = code?;
    computed
        .book
        .accounts
        .iter()
        .find(|(_, a)| a.code == code)
        .map(|(id, _)| id.blob())
}

pub(super) async fn write_grid(
    c: &mut SqliteConnection,
    doc: &[u8],
    computed: &Computed,
) -> Result<(), AppError> {
    for sql in [
        "DELETE FROM fx_reval_rate WHERE doc_id = ?1",
        "DELETE FROM fx_reval_skip WHERE doc_id = ?1",
    ] {
        sqlx::query(sql)
            .bind(doc)
            .execute(&mut *c)
            .await
            .map_err(db)?;
    }
    for (i, r) in computed.grid.iter().enumerate() {
        sqlx::query(
            "INSERT INTO fx_reval_rate (doc_id, line_no, currency, account_id, picked, manual, kind, buy, sell, rate, source, \
             carried_from) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
        )
        .bind(doc)
        .bind(i64::try_from(i + 1).map_err(AppError::internal)?)
        .bind(&r.currency)
        .bind(account_of(computed, r.account_code.as_deref()))
        .bind(i64::from(r.picked))
        .bind(i64::from(r.manual))
        .bind(&r.kind)
        .bind(&r.buy)
        .bind(&r.sell)
        .bind(&r.rate)
        .bind(&r.source)
        .bind(&r.carried_from)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    }
    for l in computed
        .lines
        .iter()
        .filter(|l| l.handling == Handling::Skipped)
    {
        sqlx::query(
            "INSERT OR IGNORE INTO fx_reval_skip (doc_id, account_id, object_id, currency) VALUES (?1,?2,?3,?4)",
        )
        .bind(doc)
        .bind(l.key.account_id.blob())
        .bind(l.key.object_id.map(|o| o.blob()))
        .bind(l.key.currency.to_string())
        .execute(&mut *c)
        .await
        .map_err(db)?;
    }
    Ok(())
}

pub(super) async fn write_closing_rates(
    c: &mut SqliteConnection,
    actor: &Actor,
    computed: &Computed,
    only_manual: bool,
) -> Result<(), AppError> {
    let date = d2s(computed.book.date);
    for r in &computed.grid {
        if only_manual && !r.manual {
            continue;
        }
        let account = account_of(computed, r.account_code.as_deref());
        let write = r.picked && r.rate.is_some();
        if write || (account.is_some() && !r.picked) {
            sqlx::query(
                "DELETE FROM fx_closing_rate WHERE currency = ?1 AND rate_date = ?2 \
                 AND COALESCE(account_id, x'') = COALESCE(?3, x'')",
            )
            .bind(&r.currency)
            .bind(&date)
            .bind(account.clone())
            .execute(&mut *c)
            .await
            .map_err(db)?;
        }
        if write {
            sqlx::query(
                "INSERT INTO fx_closing_rate (currency, rate_date, account_id, kind, buy, sell, rate, source, carried_from, \
                 updated_by, updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
            )
            .bind(&r.currency)
            .bind(&date)
            .bind(account)
            .bind(&r.kind)
            .bind(&r.buy)
            .bind(&r.sell)
            .bind(&r.rate)
            .bind(&r.source)
            .bind(&r.carried_from)
            .bind(&actor.username)
            .bind(t2s(now()))
            .execute(&mut *c)
            .await
            .map_err(db)?;
        }
    }
    Ok(())
}

pub(crate) async fn insert_doc(
    c: &mut SqliteConnection,
    actor: &Actor,
    computed: &Computed,
    memo: &str,
    skip_reason: &str,
) -> Result<(Vec<u8>, String), AppError> {
    let id = Uuid::now_v7().as_bytes().to_vec();
    let doc_no = next_no(c, computed.book.date).await?;
    let at = t2s(now());
    sqlx::query(
        "INSERT INTO fx_reval_doc (id, doc_no, reval_date, memo, skip_reason, created_by, created_at, updated_by, updated_at) \
         VALUES (?1,?2,?3,?4,?5,?6,?7,?6,?7)",
    )
    .bind(&id)
    .bind(&doc_no)
    .bind(d2s(computed.book.date))
    .bind(memo)
    .bind(skip_reason)
    .bind(actor.user_id.blob())
    .bind(&at)
    .execute(&mut *c)
    .await
    .map_err(db)?;
    write_grid(c, &id, computed).await?;
    audit::append(c, &actor.username, "fx_reval_doc_created", &doc_no, "").await?;
    Ok((id, doc_no))
}

pub(crate) async fn post_run(
    c: &mut SqliteConnection,
    actor: &Actor,
    doc: &[u8],
    doc_no: &str,
    computed: &Computed,
    mode: &str,
    strict: bool,
) -> Result<i64, AppError> {
    let mut draft = build_entry(c, computed, mode, strict, false).await?;
    draft.voucher_no = Some(doc_no.to_owned());
    let posted = post_draft(c, &draft, actor.user_id, "").await?;
    let (gain, loss) = totals(&computed.lines)?;
    let run = Uuid::now_v7().as_bytes().to_vec();
    sqlx::query(
        "INSERT INTO fx_reval_run (id, doc_id, entry_id, reval_date, mode, plan_hash, gain, loss, created_by, created_at) \
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
    )
    .bind(&run)
    .bind(doc)
    .bind(posted.id.blob())
    .bind(d2s(computed.book.date))
    .bind(mode)
    .bind(computed.hash())
    .bind(gain)
    .bind(loss)
    .bind(actor.user_id.blob())
    .bind(t2s(now()))
    .execute(&mut *c)
    .await
    .map_err(db)?;
    for (i, l) in computed
        .lines
        .iter()
        .filter(|l| l.handling != Handling::NeedRate)
        .enumerate()
    {
        sqlx::query(
            "INSERT INTO fx_reval_line (run_id, line_no, account_id, object_id, currency, item_class, handling, fc_net, \
             fc_excluded, conv_before, rate, rate_source, conv_after, diff, skipped_diff) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15)",
        )
        .bind(&run)
        .bind(i64::try_from(i + 1).map_err(AppError::internal)?)
        .bind(l.key.account_id.blob())
        .bind(l.key.object_id.map(|o| o.blob()))
        .bind(l.key.currency.to_string())
        .bind(l.class.as_str())
        .bind(l.handling.as_str())
        .bind(l.fc_net)
        .bind(l.fc_excluded)
        .bind(l.conv_before)
        .bind(l.rate.as_ref().map(|r| r.rate.to_string()))
        .bind(l.rate.as_ref().map_or("", |r| r.source))
        .bind(l.conv_after)
        .bind(l.diff)
        .bind(l.skipped_diff)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    }
    sqlx::query(
        "UPDATE fx_reval_doc SET status = 'posted', ever_posted = 1, version = version + 1, updated_by = ?2, updated_at = ?3 \
         WHERE id = ?1",
    )
    .bind(doc)
    .bind(actor.user_id.blob())
    .bind(t2s(now()))
    .execute(&mut *c)
    .await
    .map_err(db)?;
    audit::append(
        c,
        &actor.username,
        "fx_reval_doc_posted",
        doc_no,
        &format!(
            "bút toán {}, lãi {}, lỗ {}",
            posted.entry_no,
            money(gain),
            money(loss)
        ),
    )
    .await?;
    Ok(posted.entry_no)
}

pub(crate) async fn unpost_doc_row(
    c: &mut SqliteConnection,
    actor: &Actor,
    doc: &[u8],
) -> Result<(), AppError> {
    sqlx::query(
        "UPDATE fx_reval_doc SET status = 'draft', version = version + 1, updated_by = ?2, updated_at = ?3 WHERE id = ?1",
    )
    .bind(doc)
    .bind(actor.user_id.blob())
    .bind(t2s(now()))
    .execute(&mut *c)
    .await
    .map_err(db)?;
    Ok(())
}

pub(crate) fn input_date(s: &str) -> Result<Date, AppError> {
    s2d(s).map_err(|_| AppError::bad_request("invalid_input", "Ngày đánh giá không hợp lệ."))
}
