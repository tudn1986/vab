use super::*;
use crate::pairs::soft;

pub(super) fn rate_error(msg: &str) -> AppError {
    AppError::new(ErrorKind::Invariant, "fx_invalid", msg.to_owned())
}

pub(super) async fn build_lines(
    c: &mut SqliteConnection,
    input: &VoucherInput,
    ctx: &vab_domain::posting::PostingContext,
    currency: Option<&Currency>,
    voucher_rate: Option<ExchangeRate>,
) -> Result<Vec<VoucherLine>, AppError> {
    let by_code = |code: &str| {
        ctx.accounts
            .values()
            .find(|i| i.account.code.as_str() == code)
            .map(|i| i.account.id)
            .ok_or_else(|| {
                AppError::bad_request("invalid_input", format!("Không có tài khoản {code}."))
            })
    };
    let code_of = |id: AccountId| ctx.accounts.get(&id).map(|i| i.account.code.to_string());
    let resolve =
        |id: Option<AccountId>, code: &Option<String>| -> Result<Option<AccountId>, AppError> {
            match (id, code.as_deref().map(str::trim).filter(|s| !s.is_empty())) {
                (Some(i), _) => Ok(Some(i)),
                (None, Some(c)) => by_code(c).map(Some),
                _ => Ok(None),
            }
        };
    let functional_minor = ctx
        .currencies
        .get(&ctx.settings.functional_currency)
        .map(|c| c.minor_units)
        .unwrap_or(0);
    let mut out = Vec::with_capacity(input.lines.len());
    for (i, l) in input.lines.iter().enumerate() {
        let n = i + 1;
        let amount = match currency {
            None => {
                let a = l.amount.ok_or_else(|| {
                    AppError::bad_request("invalid_line", format!("Dòng {n}: thiếu số tiền."))
                })?;
                LineAmount::functional(Money::line_amount(a)?)
            }
            Some(_) if l.dong_only => {
                let a = l.amount.ok_or_else(|| {
                    AppError::bad_request("invalid_line", format!("Dòng {n}: thiếu số tiền."))
                })?;
                LineAmount::functional(Money::line_amount(a)?)
            }
            Some(cur) => foreign_amount(c, l, n, cur, voucher_rate, functional_minor).await?,
        };
        crate::dimensions::check_dims(c, &l.dims, n).await?;
        let mut debit = resolve(l.debit_account, &l.debit_code)?;
        let mut credit = resolve(l.credit_account, &l.credit_code)?;
        if debit.is_none() {
            let other = credit.and_then(code_of);
            debit = Some(by_code(
                &soft::missing(c, n, "debit", soft::Side::Debit, other.as_deref(), "TK Nợ").await?,
            )?);
        }
        if credit.is_none() {
            let other = debit.and_then(code_of);
            credit = Some(by_code(
                &soft::missing(
                    c,
                    n,
                    "credit",
                    soft::Side::Credit,
                    other.as_deref(),
                    "TK Có",
                )
                .await?,
            )?);
        }
        let (Some(debit_account), Some(credit_account)) = (debit, credit) else {
            return Err(AppError::internal("dòng thiếu tài khoản"));
        };
        crate::dimensions::check_required(c, &[debit_account, credit_account], &l.dims, n).await?;
        out.push(VoucherLine {
            debit_account,
            credit_account,
            amount,
            debit_object: l.debit_object,
            credit_object: l.credit_object,
            memo: l.memo.clone(),
            tax: l.tax.clone(),
            dims: l.dims,
        });
    }
    if currency.is_some() {
        let auto: Vec<bool> = input.lines.iter().map(|l| l.amount.is_none()).collect();
        vab_domain::posting::price_with_advances(&mut out, &auto, input.cash_functional, ctx)?;
    }
    let built: Vec<soft::Built> = out
        .iter()
        .map(|l| {
            let code = |id| code_of(id).unwrap_or_default();
            (
                code(l.debit_account),
                code(l.credit_account),
                l.amount.amount.get(),
            )
        })
        .collect();
    soft::settle(c, &built).await?;
    Ok(out)
}

pub(super) async fn foreign_amount(
    _c: &mut SqliteConnection,
    l: &VoucherLineInput,
    n: usize,
    cur: &Currency,
    voucher_rate: Option<ExchangeRate>,
    functional_minor: u8,
) -> Result<LineAmount, AppError> {
    let original = l.original.ok_or_else(|| {
        AppError::bad_request("invalid_line", format!("Dòng {n}: thiếu nguyên tệ."))
    })?;
    let original = Money::line_amount(original)?;
    let rate = match &l.rate {
        Some(r) => ExchangeRate::parse(r)?,
        None => voucher_rate.ok_or_else(|| rate_error("Chưa có tỷ giá cho chứng từ."))?,
    };
    let computed = LineAmount::from_foreign(original, cur, functional_minor, rate)?;
    match l.amount {
        Some(a) if a != computed.amount.get() => Ok(LineAmount::manual(
            original,
            cur,
            rate,
            Money::line_amount(a)?,
        )),
        _ => Ok(computed),
    }
}

pub(super) async fn type_accounts(
    c: &mut SqliteConnection,
    ctx: &mut vab_domain::posting::PostingContext,
    v: &Voucher,
) -> Result<(), AppError> {
    let Some(rule) = ctx.type_rule.clone() else {
        return Ok(());
    };
    if soft::class_blocks(c).await? {
        return Ok(());
    }
    let code = |id: AccountId| {
        ctx.accounts
            .get(&id)
            .map(|i| i.account.code.to_string())
            .unwrap_or_default()
    };
    let mut loose = false;
    for (i, l) in v.lines.iter().enumerate() {
        let (d, k) = (code(l.debit_account), code(l.credit_account));
        let ps = (
            rule.debit_prefixes.as_slice(),
            rule.credit_prefixes.as_slice(),
        );
        loose |= soft::of_type(c, v.voucher_type.as_str(), ps, i + 1, (&d, &k)).await?;
    }
    if loose {
        ctx.type_rule = None;
    }
    Ok(())
}

pub(super) async fn build_voucher(
    c: &mut SqliteConnection,
    input: &VoucherInput,
    id: VoucherId,
    creator: UserId,
    existing: Option<&Voucher>,
) -> Result<(Voucher, Vec<TaxWarning>), AppError> {
    let vt = VoucherType::new(&input.voucher_type)?;
    let mut ctx = context_for(c, input.posting_date, Some(vt.as_str())).await?;
    if ctx.type_rule.is_none() {
        load_rule(c, vt.as_str()).await?;
    }
    let (currency, rate) = match input.currency.as_deref().filter(|s| !s.is_empty()) {
        Some(code) if code != ctx.settings.functional_currency.as_str() => {
            if !ctx.settings.foreign_enabled {
                return Err(rate_error("Dữ liệu chưa bật \"Có phát sinh ngoại tệ\"."));
            }
            let cc = CurrencyCode::new(code)?;
            let cur = ctx
                .currencies
                .get(&cc)
                .filter(|x| x.active)
                .ok_or_else(|| rate_error("Tiền tệ không tồn tại hoặc ngừng theo dõi."))?
                .clone();
            let table = load::table_rate(c, code, input.posting_date).await?;
            let rate = match &input.exchange_rate {
                Some(r) if !r.is_empty() => ExchangeRate::parse(r)?,
                _ => table.ok_or_else(|| {
                    rate_error("Chưa có tỷ giá trong bảng tỷ giá và chưa nhập tỷ giá.")
                })?,
            };
            if let Some(t) = table {
                let dev = ((rate.get() - t.get()) / t.get()).abs();
                if dev > ctx.settings.rate_tolerance && input.rate_reason.trim().is_empty() {
                    return Err(AppError::new(
                        ErrorKind::Invariant,
                        "fx_rate_reason_required",
                        format!(
                            "Tỷ giá {rate} lệch {}% so với tỷ giá trong bảng ({t}), vượt mức cho phép; cần nhập lý do.",
                            (dev * Decimal::from(100)).round_dp(2)
                        ),
                    ));
                }
            }
            (Some(cur), Some(rate))
        }
        _ => (None, None),
    };
    let lines = build_lines(c, input, &ctx, currency.as_ref(), rate).await?;

    let rule = load_rule(c, vt.as_str()).await?;
    let suggestion = suggest_no(c, vt.as_str(), input.voucher_date).await?;
    let voucher_no = match (&input.voucher_no, existing) {
        (Some(n), _) if !n.trim().is_empty() && n.trim() != suggestion => {
            let no = VoucherNo::new(n.trim())?;
            let keep = existing.is_some_and(|e| e.voucher_no == no);
            if !keep && number_taken(c, vt.as_str(), no.as_str(), existing.map(|e| e.id)).await? {
                return Err(AppError::conflict(
                    "voucher_no_taken",
                    format!("Số chứng từ {no} đã được dùng. Gợi ý: {suggestion}."),
                )
                .with_details(serde_json::json!({ "suggestion": suggestion })));
            }
            no
        }
        (Some(n), Some(e)) if !n.trim().is_empty() && n.trim() != e.voucher_no.as_str() => {
            allocate_no(c, &rule, vt.as_str(), input.voucher_date).await?
        }
        (_, Some(e)) => e.voucher_no.clone(),
        _ => allocate_no(c, &rule, vt.as_str(), input.voucher_date).await?,
    };

    let v = Voucher {
        id,
        voucher_type: vt,
        voucher_no,
        number_rule_id: Some(rule.id),
        currency: currency.as_ref().map(|x| x.code),
        exchange_rate: rate,
        cash_functional: input.cash_functional,
        voucher_date: input.voucher_date,
        posting_date: input.posting_date,
        memo: input.memo.clone(),
        object_id: input.object_id,
        status: existing.map_or(VoucherStatus::Draft, |e| e.status),
        created_by: existing.map_or(creator, |e| e.created_by),
        created_at: existing.map_or_else(now, |e| e.created_at),
        approved_by: None,
        posted_by: None,
        posted_at: None,
        version: existing.map_or(1, |e| e.version + 1),
        request_id: existing.and_then(|e| e.request_id.clone()),
        posting_revision: existing.map_or(0, |e| e.posting_revision),
        source: if crate::account_move::splitting() {
            vab_domain::posting::OBJECT_SPLIT_SOURCE
        } else {
            "manual"
        }
        .into(),
        entry_id: None,
        lines,
    };
    type_accounts(c, &mut ctx, &v).await?;
    let (allow_missing_object, _) =
        crate::policy::mode_of(c, vab_app::policy::VOUCHER_OBJECT_MISSING).await?;
    let (allow_missing_original, _) =
        crate::policy::mode_of(c, vab_app::policy::FX_ORIGINAL_MISSING).await?;
    let (_, object_warnings) = build_entry_with(
        &v,
        &ctx,
        EntryKind::Normal,
        "preview",
        "preview",
        PostingOptions {
            allow_missing_object_role: allow_missing_object || crate::pairs::previewing(),
            allow_missing_original,
        },
    )?;
    let mut warnings = validate_voucher_tax(
        &v,
        &|i| ctx.accounts.get(&i).map(|x| x.account.code.to_string()),
        &ctx.tax,
    )?;
    warnings.extend(object_warnings.into_iter().map(object_missing_warning));
    warnings.extend(fx_warnings(&v, &ctx));
    warnings.extend(duplicate_invoices(c, &v).await?);
    Ok((v, warnings))
}

pub(super) fn fx_warnings(
    v: &Voucher,
    ctx: &vab_domain::posting::PostingContext,
) -> Vec<TaxWarning> {
    use vab_domain::posting::{cash_fc, dong_debts_paid_in_foreign, is_cash, missing_originals};
    let mut out: Vec<TaxWarning> = missing_originals(v, ctx)
        .into_iter()
        .map(|m| TaxWarning {
            code: "fx_original_missing",
            message: format!("Dòng {}: {}", m.line, m.message),
        })
        .collect();
    out.extend(
        dong_debts_paid_in_foreign(v, ctx)
            .into_iter()
            .map(|m| TaxWarning {
                code: "fx_dong_debt",
                message: format!("Dòng {}: {}", m.line, m.message),
            }),
    );
    if v.cash_functional {
        return out;
    }
    let mut paid = std::collections::BTreeMap::new();
    for l in &v.lines {
        if let Some(f) = &l.amount.foreign
            && let Some(a) = ctx.accounts.get(&l.credit_account)
            && a.account.track_fx
            && is_cash(a.account.code.as_str())
        {
            let code = a.account.code.to_string();
            let e = paid.entry((code, f.currency.to_string())).or_insert((
                l.credit_account,
                f.currency,
                0_i64,
            ));
            e.2 = e.2.saturating_add(f.original.get());
        }
    }
    for ((code, cur), (account, currency, orig)) in paid {
        if orig > cash_fc(ctx, account, currency).max(0) {
            out.push(TaxWarning {
                code: "fx_cash_short",
                message: format!(
                    "TK {code} không đủ {cur} để chi số này. Nếu trả bằng tiền đồng thì chọn \"Thu, trả bằng tiền đồng\"."
                ),
            });
        }
    }
    out
}

fn object_missing_warning(w: vab_domain::posting::ObjectRoleWarning) -> TaxWarning {
    let message = match (&w.object, w.role) {
        (Some(code), Some(role)) => format!(
            "Dòng {}: tài khoản {} cần đối tượng vai trò {role}, nhưng đối tượng {code} chưa có vai trò này — đã lưu nháp, cần sửa trước khi ghi sổ.",
            w.line, w.account
        ),
        (None, Some(role)) => format!(
            "Dòng {}: tài khoản {} cần đối tượng vai trò {role}, chưa chọn đối tượng — đã lưu nháp, cần chọn đối tượng trước khi ghi sổ.",
            w.line, w.account
        ),
        (Some(code), None) => format!(
            "Dòng {}: tài khoản {} cần một đối tượng, đối tượng {code} không hợp lệ — đã lưu nháp, cần sửa trước khi ghi sổ.",
            w.line, w.account
        ),
        (None, None) => format!(
            "Dòng {}: tài khoản {} cần một đối tượng, chưa chọn — đã lưu nháp, cần chọn đối tượng trước khi ghi sổ.",
            w.line, w.account
        ),
    };
    TaxWarning {
        code: "voucher_object_missing",
        message,
    }
}

pub(super) async fn insert_voucher(
    c: &mut SqliteConnection,
    v: &Voucher,
    rate_reason: &str,
) -> Result<(), AppError> {
    sqlx::query(
        "INSERT INTO voucher (id, voucher_type, voucher_no, number_rule_id, currency, exchange_rate, rate_reason, voucher_date, \
         posting_date, memo, object_id, status, created_by, created_at, version, request_id, posting_revision, source, \
         cash_functional) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19)",
    )
    .bind(v.id.blob())
    .bind(v.voucher_type.as_str())
    .bind(v.voucher_no.as_str())
    .bind(v.number_rule_id.map(|x| x.blob()))
    .bind(v.currency.map(|x| x.to_string()))
    .bind(v.exchange_rate.map(|x| x.to_string()))
    .bind(rate_reason)
    .bind(d2s(v.voucher_date))
    .bind(d2s(v.posting_date))
    .bind(&v.memo)
    .bind(v.object_id.map(|x| x.blob()))
    .bind(v.status.as_str())
    .bind(v.created_by.blob())
    .bind(t2s(v.created_at))
    .bind(v.version)
    .bind(&v.request_id)
    .bind(i64::from(v.posting_revision))
    .bind(&v.source)
    .bind(i64::from(v.cash_functional))
    .execute(&mut *c)
    .await
    .map_err(|e| match e {
        sqlx::Error::Database(ref d) if d.is_unique_violation() => {
            AppError::conflict("voucher_no_taken", "Số chứng từ đã được dùng.")
        }
        e => db(e),
    })?;
    insert_lines(c, v).await
}

pub(super) async fn insert_lines(c: &mut SqliteConnection, v: &Voucher) -> Result<(), AppError> {
    sqlx::query("DELETE FROM invoice_line WHERE voucher_id = ?1")
        .bind(v.id.blob())
        .execute(&mut *c)
        .await
        .map_err(db)?;
    for (i, l) in v.lines.iter().enumerate() {
        let (cur, orig, rate, manual) = match &l.amount.foreign {
            Some(f) => (
                Some(f.currency.to_string()),
                Some(f.original.get()),
                Some(f.rate.to_string()),
                if f.advance { 2 } else { i64::from(f.manual) },
            ),
            None => (None, None, None, 0),
        };
        let tax = l
            .tax
            .as_ref()
            .map(serde_json::to_string)
            .transpose()
            .map_err(AppError::internal)?;
        let dims = dim_blobs(&l.dims);
        sqlx::query(
            "INSERT INTO voucher_line (voucher_id, line_no, debit_account, credit_account, amount, fc_currency, fc_original, \
             fc_rate, fc_manual, debit_object, credit_object, memo, tax_json, dim_department, dim_expense_item, dim_project, \
             dim_contract, dim_cost_object, dim_statistic) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19)",
        )
        .bind(v.id.blob())
        .bind(i64::try_from(i + 1).map_err(AppError::internal)?)
        .bind(l.debit_account.blob())
        .bind(l.credit_account.blob())
        .bind(l.amount.amount.get())
        .bind(cur)
        .bind(orig)
        .bind(rate)
        .bind(manual)
        .bind(l.debit_object.map(|x| x.blob()))
        .bind(l.credit_object.map(|x| x.blob()))
        .bind(&l.memo)
        .bind(tax)
        .bind(dims[0].clone())
        .bind(dims[1].clone())
        .bind(dims[2].clone())
        .bind(dims[3].clone())
        .bind(dims[4].clone())
        .bind(dims[5].clone())
        .execute(&mut *c)
        .await
        .map_err(db)?;
    }
    for (i, l) in v.lines.iter().enumerate() {
        let Some(t) = &l.tax else { continue };
        let inv = t.invoice.as_ref();
        sqlx::query(
            "INSERT INTO invoice_line (voucher_id, line_no, tax_group, role, direction, form_no, series, number, invoice_date, \
             party_tax_code, party_name, vat_code, amount) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",
        )
        .bind(v.id.blob())
        .bind(i64::try_from(i + 1).map_err(AppError::internal)?)
        .bind(&t.group)
        .bind(match t.role {
            vab_domain::tax::TaxRole::Goods => "goods",
            vab_domain::tax::TaxRole::Vat => "vat",
        })
        .bind(inv.map(|x| match x.direction {
            vab_domain::tax::TaxDirection::Input => "input",
            vab_domain::tax::TaxDirection::Output => "output",
        }))
        .bind(inv.map(|x| x.form_no.clone()))
        .bind(inv.map(|x| x.series.clone()))
        .bind(inv.map(|x| x.number.clone()))
        .bind(inv.map(|x| d2s(x.date)))
        .bind(inv.map(|x| x.party_tax_code.clone()))
        .bind(inv.map(|x| x.party_name.clone()))
        .bind(t.vat_code.clone())
        .bind(l.amount.amount.get())
        .execute(&mut *c)
        .await
        .map_err(db)?;
    }
    Ok(())
}

pub(super) fn row_voucher(r: &SqliteRow, lines: Vec<VoucherLine>) -> Result<Voucher, AppError> {
    let cur: Option<String> = col(r, "currency")?;
    let rate: Option<String> = col(r, "exchange_rate")?;
    let posted_at: Option<String> = col(r, "posted_at")?;
    let status: String = col(r, "status")?;
    Ok(Voucher {
        id: get_voucher_id(r, "id")?,
        voucher_type: VoucherType::new(&col::<String>(r, "voucher_type")?)?,
        voucher_no: VoucherNo::new(&col::<String>(r, "voucher_no")?)?,
        number_rule_id: opt_blob_id(r, "number_rule_id", NumberRuleId::from_uuid)?,
        currency: cur.as_deref().map(CurrencyCode::new).transpose()?,
        exchange_rate: rate.as_deref().map(ExchangeRate::parse).transpose()?,
        cash_functional: col::<i64>(r, "cash_functional")? != 0,
        voucher_date: s2d(&col::<String>(r, "voucher_date")?)?,
        posting_date: s2d(&col::<String>(r, "posting_date")?)?,
        memo: col(r, "memo")?,
        object_id: opt_blob_id(r, "object_id", ObjectId::from_uuid)?,
        status: VoucherStatus::parse(&status)?,
        created_by: get_user_id(r, "created_by")?,
        created_at: s2t(&col::<String>(r, "created_at")?)?,
        approved_by: opt_blob_id(r, "approved_by", UserId::from_uuid)?,
        posted_by: opt_blob_id(r, "posted_by", UserId::from_uuid)?,
        posted_at: posted_at.as_deref().map(s2t).transpose()?,
        version: col(r, "version")?,
        request_id: col(r, "request_id")?,
        posting_revision: i32::try_from(col::<i64>(r, "posting_revision")?)
            .map_err(AppError::internal)?,
        source: col(r, "source")?,
        entry_id: opt_blob_id(r, "entry_id", LedgerEntryId::from_uuid)?,
        lines,
    })
}

pub(crate) async fn load_voucher(
    c: &mut SqliteConnection,
    id: VoucherId,
) -> Result<(Voucher, Option<LedgerEntryId>, String), AppError> {
    let r = sqlx::query("SELECT * FROM voucher WHERE id = ?1")
        .bind(id.blob())
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?
        .ok_or_else(|| AppError::not_found("chứng từ"))?;
    let rows = sqlx::query("SELECT * FROM voucher_line WHERE voucher_id = ?1 ORDER BY line_no")
        .bind(id.blob())
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
    let currencies = load::currencies(c).await?;
    let mut lines = Vec::with_capacity(rows.len());
    for l in &rows {
        let amount = Money::line_amount(col(l, "amount")?)?;
        let cur: Option<String> = col(l, "fc_currency")?;
        let foreign = match cur {
            Some(cur) => {
                let code = CurrencyCode::new(&cur)?;
                let _ = currencies.get(&code);
                Some(ForeignPart {
                    currency: code,
                    original: Money::line_amount(
                        col::<Option<i64>>(l, "fc_original")?.unwrap_or(0),
                    )?,
                    rate: ExchangeRate::parse(&col::<String>(l, "fc_rate")?)?,
                    manual: col::<i64>(l, "fc_manual")? != 0,
                    advance: col::<i64>(l, "fc_manual")? == 2,
                })
            }
            None => None,
        };
        let tax: Option<String> = col(l, "tax_json")?;
        lines.push(VoucherLine {
            debit_account: get_account_id(l, "debit_account")?,
            credit_account: get_account_id(l, "credit_account")?,
            amount: LineAmount { amount, foreign },
            debit_object: opt_blob_id(l, "debit_object", ObjectId::from_uuid)?,
            credit_object: opt_blob_id(l, "credit_object", ObjectId::from_uuid)?,
            memo: col(l, "memo")?,
            tax: tax
                .as_deref()
                .map(serde_json::from_str)
                .transpose()
                .map_err(AppError::internal)?,
            dims: dims_of(l)?,
        });
    }
    let reversed = opt_blob_id(&r, "reversed_by", LedgerEntryId::from_uuid)?;
    let reason: String = col(&r, "rate_reason")?;
    Ok((row_voucher(&r, lines)?, reversed, reason))
}

pub(super) fn view(
    v: Voucher,
    reversed: Option<LedgerEntryId>,
    rate_reason: String,
    actor: &Actor,
    warnings: Vec<TaxWarning>,
) -> VoucherView {
    let mut allowed: Vec<&'static str> = allowed_actions(&v, actor)
        .into_iter()
        .map(WorkflowAction::as_str)
        .collect();
    if reversed.is_some() {
        allowed.retain(|a| *a != "unpost" && *a != "cancel");
    }
    if v.status == VoucherStatus::Draft && can_edit_draft(&v, actor, Action::EDIT).is_ok() {
        allowed.push("edit");
        allowed.push("delete");
    }
    if !matches!(v.status, VoucherStatus::Draft | VoucherStatus::Cancelled)
        && reversed.is_none()
        && can_unpost(actor, &v).is_ok()
    {
        allowed.push("renumber");
    }
    let unposted = v.status == VoucherStatus::Draft && v.posting_revision > 0;
    if unposted {
        allowed.retain(|a| *a != "delete");
    }
    VoucherView {
        voucher: v,
        allowed_actions: allowed,
        reversed_by: reversed.map(|x| x.to_string()),
        rate_reason,
        warnings,
        unposted,
        owner: None,
        cancel: None,
        reversal_of: None,
        reversed_in: None,
        pending_account: None,
    }
}
