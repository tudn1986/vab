use super::*;

pub(super) const SELECT: &str = "SELECT id, code, name, kind, cost_account, credit_account, expense_account, cost, salvage, \
    life_months, in_service, start_rule, depreciated_before, first_month, months, base, method, total_units, method_life, lead, note, \
    disposed_on, disposal_voucher_id, version FROM asset";

#[derive(Clone)]
pub(super) struct Card {
    pub(super) id: i64,
    pub(super) code: String,
    pub(super) name: String,
    pub(super) kind: String,
    pub(super) cost_account: String,
    pub(super) credit_account: String,
    pub(super) expense_account: String,
    pub(super) cost: i64,
    pub(super) salvage: i64,
    pub(super) life_months: i64,
    pub(super) in_service: String,
    pub(super) start_rule: String,
    pub(super) before: i64,
    pub(super) first: Month,
    pub(super) segs: Vec<Seg>,
    pub(super) method: String,
    pub(super) total_units: i64,
    pub(super) note: String,
    pub(super) disposed_on: Option<String>,
    pub(super) disposal_voucher: Option<Vec<u8>>,
    pub(super) version: i64,
}

pub(super) fn month_of(s: &str) -> Result<Month, AppError> {
    Month::parse(s).ok_or_else(|| AppError::internal(format!("bad month in the asset table: {s}")))
}

pub(super) fn card_of(r: &SqliteRow) -> Result<Card, AppError> {
    let months: i64 = col(r, "months")?;
    let method: String = col(r, "method")?;
    let life_months: i64 = col(r, "life_months")?;
    let method_life: i64 = col(r, "method_life")?;
    Ok(Card {
        id: col(r, "id")?,
        code: col(r, "code")?,
        name: col(r, "name")?,
        kind: col(r, "kind")?,
        cost_account: col(r, "cost_account")?,
        credit_account: col(r, "credit_account")?,
        expense_account: col(r, "expense_account")?,
        cost: col(r, "cost")?,
        salvage: col(r, "salvage")?,
        life_months,
        in_service: col(r, "in_service")?,
        start_rule: col(r, "start_rule")?,
        before: col(r, "depreciated_before")?,
        first: month_of(&col::<String>(r, "first_month")?)?,
        segs: vec![{
            let mut seg = Seg::straight(
                month_of(&col::<String>(r, "first_month")?)?,
                u32::try_from(months).map_err(AppError::internal)?,
                col(r, "base")?,
            );
            seg.lead = col(r, "lead")?;
            if method == "declining" {
                seg.coef10 =
                    amortization::declining_coefficient10(u32::try_from(method_life).unwrap_or(0));
                seg.life = u32::try_from(method_life).unwrap_or(0);
            }
            seg
        }],
        method,
        total_units: col(r, "total_units")?,
        note: col(r, "note")?,
        disposed_on: col(r, "disposed_on")?,
        disposal_voucher: col(r, "disposal_voucher_id")?,
        version: col(r, "version")?,
    })
}

impl Card {
    pub(super) fn view(&self, runs: u32, booked: i64) -> AssetView {
        let accumulated = self.before + booked;
        let latest = self
            .segs
            .last()
            .expect("a card has at least its own segment");
        AssetView {
            id: self.id,
            code: self.code.clone(),
            name: self.name.clone(),
            kind: self.kind.clone(),
            cost_account: self.cost_account.clone(),
            credit_account: self.credit_account.clone(),
            expense_account: self.expense_account.clone(),
            cost: self.cost,
            salvage: self.salvage,
            life_months: u32::try_from(self.life_months).unwrap_or(0),
            in_service: self.in_service.clone(),
            start_rule: self.start_rule.clone(),
            depreciated_before: self.before,
            first_month: self.first.to_string(),
            months: latest.months,
            monthly: if self.method == "units" {
                0
            } else {
                latest.amount(0)
            },
            method: self.method.clone(),
            total_units: self.total_units,
            accumulated,
            remaining: self.cost - accumulated,
            runs,
            upgrades: u32::try_from(self.segs.len() - 1).unwrap_or(0),
            active: self.disposed_on.is_none(),
            disposed_on: self.disposed_on.clone(),
            note: self.note.clone(),
            version: self.version,
            warnings: Vec::new(),
        }
    }

    pub(super) fn units_amount(&self, accumulated: i64, units: i64) -> i64 {
        if self.total_units <= 0 || units <= 0 {
            return 0;
        }
        let depreciable = self.cost - self.salvage;
        let share = i64::try_from(
            i128::from(depreciable) * i128::from(units) / i128::from(self.total_units),
        )
        .unwrap_or(i64::MAX);
        share.min((depreciable - accumulated).max(0))
    }

    pub(super) fn amount_in(&self, month: Month) -> Option<i64> {
        seg_amount(&self.segs, month)
    }

    pub(super) fn due_before(&self, month: Month) -> i64 {
        seg_due_before(&self.segs, month)
    }
}

pub(super) async fn upgrade_segs(
    c: &mut SqliteConnection,
) -> Result<HashMap<i64, Vec<Seg>>, AppError> {
    let rows: Vec<(i64, String, i64, i64)> = sqlx::query_as(
        "SELECT asset_id, effective_month, months, base FROM (\
           SELECT asset_id, effective_month, months, base, created_at FROM asset_upgrade \
           UNION ALL \
           SELECT asset_id, effective_month, months, base, created_at FROM asset_revalue) \
         ORDER BY effective_month, created_at",
    )
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut out: HashMap<i64, Vec<Seg>> = HashMap::new();
    for (id, m, months, base) in rows {
        out.entry(id).or_default().push(Seg::straight(
            month_of(&m)?,
            u32::try_from(months).map_err(AppError::internal)?,
            base,
        ));
    }
    Ok(out)
}

pub(super) async fn cards_of(
    c: &mut SqliteConnection,
    rows: &[SqliteRow],
) -> Result<Vec<Card>, AppError> {
    let mut ups = upgrade_segs(c).await?;
    rows.iter()
        .map(|r| {
            let mut card = card_of(r)?;
            if let Some(more) = ups.remove(&card.id) {
                card.segs.extend(more);
            }
            Ok(card)
        })
        .collect()
}

pub(super) fn run_totals(rows: Vec<(i64, i64, i64)>) -> HashMap<i64, (u32, i64)> {
    rows.into_iter()
        .map(|(id, n, s)| (id, (u32::try_from(n).unwrap_or(0), s)))
        .collect()
}

pub(super) async fn totals(c: &mut SqliteConnection) -> Result<HashMap<i64, (u32, i64)>, AppError> {
    let rows: Vec<(i64, i64, i64)> = sqlx::query_as(
        "SELECT asset_id, COUNT(*), COALESCE(SUM(amount), 0) FROM asset_run GROUP BY asset_id",
    )
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    Ok(run_totals(rows))
}

pub(super) async fn card_by_id(c: &mut SqliteConnection, id: i64) -> Result<Card, AppError> {
    let r = sqlx::query(crate::sqlsafe::sql(&[SELECT, " WHERE id = ?1"]))
        .bind(id)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?
        .ok_or_else(|| AppError::not_found("thẻ tài sản"))?;
    Ok(cards_of(c, &[r]).await?.remove(0))
}

pub(super) async fn view_by_id(c: &mut SqliteConnection, id: i64) -> Result<AssetView, AppError> {
    let card = card_by_id(c, id).await?;
    let (n, s): (i64, i64) = sqlx::query_as(
        "SELECT COUNT(*), COALESCE(SUM(amount), 0) FROM asset_run WHERE asset_id = ?1",
    )
    .bind(id)
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    Ok(card.view(u32::try_from(n).unwrap_or(0), s))
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn account_ok_soft(
    c: &mut SqliteConnection,
    line: usize,
    field: &str,
    side: crate::pairs::soft::Side,
    code: &str,
    what: &str,
    kinds: &[&str],
) -> Result<(), AppError> {
    const ANY: &[&str] = &[
        "asset",
        "liability",
        "equity",
        "revenue",
        "expense",
        "result",
    ];
    let kind: Option<String> = sqlx::query_scalar("SELECT kind FROM account WHERE code = ?1")
        .bind(code)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?;
    if kind
        .as_deref()
        .is_some_and(|k| !kinds.contains(&k) && ANY.contains(&k))
    {
        account_ok(c, code, what, ANY).await?;
        let msg = format!("Tài khoản {what} {code} khác loại tài khoản thường dùng cho ô này.");
        return crate::pairs::soft::class(c, line, field, side, code, msg).await;
    }
    account_ok(c, code, what, kinds).await
}

pub(crate) async fn account_ok(
    c: &mut SqliteConnection,
    code: &str,
    what: &str,
    kinds: &[&str],
) -> Result<(), AppError> {
    let r: Option<(String, i64)> = sqlx::query_as(
        "SELECT a.kind, (SELECT COUNT(*) FROM account ch WHERE ch.parent_id = a.id AND ch.active = 1) \
         FROM account a WHERE a.code = ?1 AND a.active = 1",
    )
    .bind(code)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    let Some((kind, children)) = r else {
        return Err(bad(format!(
            "Tài khoản {what} {code} không có trong hệ thống tài khoản."
        )));
    };
    if children > 0 {
        return Err(bad(format!(
            "Tài khoản {what} {code} có tài khoản chi tiết: hãy chọn tài khoản chi tiết."
        )));
    }
    if !kinds.contains(&kind.as_str()) {
        return Err(bad(format!(
            "Tài khoản {what} {code} không đúng loại tài khoản."
        )));
    }
    Ok(())
}

pub(super) async fn books_start(c: &mut SqliteConnection) -> Result<Month, AppError> {
    let s: String =
        sqlx::query_scalar("SELECT books_start_date FROM accounting_settings WHERE id = 1")
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
    Ok(Month::of(s2d(&s)?))
}

pub(super) fn default_credit(cost_account: &str) -> Option<&'static str> {
    match cost_account {
        "211" | "2111" => Some("2141"),
        "212" | "2112" => Some("2142"),
        "213" | "2113" => Some("2143"),
        "217" => Some("2147"),
        _ => None,
    }
}

pub(super) fn money(n: i64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(c);
    }
    out
}

pub(super) fn vn_month(m: Month) -> String {
    format!("{:02}/{}", m.month(), m.year())
}
