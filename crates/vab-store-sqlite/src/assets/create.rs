use super::*;

pub(super) fn card_accounts(
    input: &NewAssetInput,
    kind: &str,
) -> Result<(String, String), AppError> {
    let cost_account = match (input.cost_account.trim(), kind) {
        ("", "fixed") => "211",
        ("", _) => "242",
        (a, _) => a,
    }
    .to_owned();
    let credit_account = match input.credit_account.trim() {
        "" if kind == "fixed" => default_credit(&cost_account)
            .ok_or_else(|| {
                bad(format!(
                    "Chưa biết tài khoản hao mòn của {cost_account}: hãy nhập tài khoản hao mòn."
                ))
            })?
            .to_owned(),
        "" => cost_account.clone(),
        a => a.to_owned(),
    };
    Ok((cost_account, credit_account))
}

pub(crate) async fn add_asset_in_tx(
    c: &mut SqliteConnection,
    actor: &Actor,
    input: &NewAssetInput,
) -> Result<AssetView, AppError> {
    let code = clean_code(&input.code, "tài sản")?;
    if input.name.trim().is_empty() {
        return Err(bad("Phải nhập tên tài sản."));
    }
    let kind = input.kind.trim();
    if kind != "fixed" && kind != "prepaid" {
        return Err(bad(
            "Loại thẻ phải là fixed (TSCĐ) hoặc prepaid (chi phí trả trước, CCDC).",
        ));
    }
    let rule = StartRule::parse(&input.start_rule)
        .ok_or_else(|| bad("Cách bắt đầu khấu hao phải là next_month, same_month hoặc by_day."))?;
    let (cost_account, credit_account) = card_accounts(input, kind)?;
    let expense_account = input.expense_account.trim().to_owned();
    if expense_account.is_empty() {
        return Err(bad("Phải nhập tài khoản chi phí."));
    }
    account_ok(c, &cost_account, "nguyên giá", &["asset"]).await?;
    account_ok(c, &credit_account, "hao mòn, phân bổ", &["asset"]).await?;
    account_ok(c, &expense_account, "chi phí", &["expense"]).await?;
    let method = input.method.trim();
    let method = if method.is_empty() {
        "straight"
    } else {
        method
    };
    if !["straight", "declining", "units"].contains(&method) {
        return Err(bad(
            "Phương pháp khấu hao phải là straight (đường thẳng), declining (số dư giảm dần) hoặc units (theo sản lượng).",
        ));
    }
    if method != "straight" && rule == StartRule::ByDay {
        return Err(bad(
            "Khấu hao theo ngày chỉ dùng với phương pháp đường thẳng.",
        ));
    }
    if method != "straight" && kind != "fixed" {
        return Err(bad(
            "Chi phí trả trước, công cụ dụng cụ chỉ phân bổ theo đường thẳng.",
        ));
    }
    if method == "units" && input.total_units <= 0 {
        return Err(bad(
            "Khấu hao theo sản lượng phải nhập sản lượng theo công suất thiết kế (lớn hơn 0).",
        ));
    }
    if method != "units" && input.total_units != 0 {
        return Err(bad(
            "Sản lượng theo công suất thiết kế chỉ nhập cho khấu hao theo sản lượng.",
        ));
    }
    let start = books_start(c).await?;
    let plan = amortization::plan(
        input.cost,
        input.salvage,
        input.life_months,
        input.in_service,
        rule,
        start,
        input.depreciated_before,
    )
    .map_err(bad)?;
    let id = sqlx::query(
        "INSERT INTO asset (code, name, kind, cost_account, credit_account, expense_account, cost, salvage, \
         life_months, in_service, start_rule, depreciated_before, first_month, months, base, method, total_units, method_life, \
         note, created_by, created_at, lead) \
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22)",
    )
    .bind(&code)
    .bind(input.name.trim())
    .bind(kind)
    .bind(&cost_account)
    .bind(&credit_account)
    .bind(&expense_account)
    .bind(input.cost)
    .bind(input.salvage)
    .bind(i64::from(input.life_months))
    .bind(d2s(input.in_service))
    .bind(rule.as_str())
    .bind(plan.before)
    .bind(plan.first_month.to_string())
    .bind(i64::from(plan.months))
    .bind(plan.base)
    .bind(method)
    .bind(input.total_units)
    .bind(if method == "declining" { i64::from(input.life_months) } else { 0 })
    .bind(input.note.trim())
    .bind(&actor.username)
    .bind(t2s(now()))
    .bind(plan.lead)
    .execute(&mut *c)
    .await
    .map_err(|e| {
        if e.to_string().contains("UNIQUE") {
            AppError::conflict("code_exists", format!("Mã tài sản {code} đã có."))
        } else {
            db(e)
        }
    })?
    .last_insert_rowid();
    audit::append(
        c,
        &actor.username,
        "asset_added",
        &code,
        &input.cost.to_string(),
    )
    .await?;
    let mut made = view_by_id(c, id).await?;
    if method != "units" && plan.months > 0 {
        made.warnings
            .extend(closed_start(c, plan.first_month).await?);
    }
    Ok(made)
}

async fn closed_start(c: &mut SqliteConnection, first: Month) -> Result<Option<String>, AppError> {
    let books_end: Option<String> = sqlx::query_scalar("SELECT MAX(end_date) FROM period")
        .fetch_one(&mut *c)
        .await
        .map_err(db)?;
    let Some(end) = books_end else {
        return Ok(None);
    };
    let end = Month::of(s2d(&end)?);
    let mut last = None;
    let mut m = first;
    while m <= end && !month_open(c, m).await? {
        last = Some(m);
        m = m.plus(1);
    }
    Ok(last.map(|last| {
        let span = if last == first {
            format!("Tháng bắt đầu khấu hao, phân bổ {}", vn_month(first))
        } else {
            format!("Các tháng khấu hao, phân bổ từ {} đến {}", vn_month(first), vn_month(last))
        };
        format!("{span} thuộc kỳ đã khóa nên chưa ghi được. Khi chạy khấu hao tháng đang mở, chọn ghi bù để đưa phần này vào tháng đó.")
    }))
}
