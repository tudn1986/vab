use super::*;

pub(super) struct Checked {
    pub(super) lend: bool,
    pub(super) day_basis: i64,
    pub(super) day_rule: String,
    pub(super) interest_account: String,
    pub(super) accrual_account: String,
    pub(super) rates: Vec<(Date, String)>,
    pub(super) name: String,
    pub(super) lender_code: String,
    pub(super) account: String,
    pub(super) amount: i64,
    pub(super) rate: String,
    pub(super) start: Date,
    pub(super) maturity: Date,
    pub(super) purpose: String,
    pub(super) note: String,
    pub(super) installments: Vec<(Date, i64)>,
    pub(super) currency: String,
    pub(super) amount_fc: Option<i64>,
    pub(super) installments_fc: Vec<i64>,
}

pub(super) async fn interest_accounts(
    c: &mut SqliteConnection,
    lend: bool,
    interest: &str,
    accrual: &str,
) -> Result<(String, String), AppError> {
    let interest = match interest.trim() {
        "" => {
            crate::leafpick::pick(
                c,
                if lend { "515" } else { "635" },
                None,
                None,
                "tài khoản lãi",
            )
            .await?
        }
        a => a.to_owned(),
    };
    let accrual = match accrual.trim() {
        "" => {
            crate::leafpick::pick(
                c,
                if lend { "1388" } else { "335" },
                None,
                None,
                "tài khoản lãi phải thu, phải trả",
            )
            .await?
        }
        a => a.to_owned(),
    };
    let ok = |a: &str, ps: &[&str]| ps.iter().any(|p| a.starts_with(p));
    if lend {
        account_ok_soft(
            c,
            0,
            "interest",
            Side::Credit,
            &interest,
            "doanh thu lãi",
            &["revenue"],
        )
        .await?;
        if !ok(&accrual, &["138"]) {
            class(
                c,
                0,
                "accrual",
                Side::Debit,
                &accrual,
                format!("TK lãi phải thu thường thuộc TK 138, đang chọn {accrual}."),
            )
            .await?;
        }
        account_ok_soft(
            c,
            0,
            "accrual",
            Side::Debit,
            &accrual,
            "lãi phải thu",
            &["asset"],
        )
        .await?;
    } else {
        if !ok(&interest, &["635", "627", "154", "241"]) {
            let msg = format!(
                "TK chi phí lãi thường thuộc 635, hoặc 627, 154, 241 khi lãi vay được vốn hóa, đang chọn {interest}."
            );
            class(c, 0, "interest", Side::Debit, &interest, msg).await?;
        }
        account_ok_soft(
            c,
            0,
            "interest",
            Side::Debit,
            &interest,
            "chi phí lãi",
            &["expense", "asset"],
        )
        .await?;
        if !ok(&accrual, &["335", "338"]) {
            let msg = format!("TK lãi phải trả thường thuộc TK 335 hoặc 338, đang chọn {accrual}.");
            class(c, 0, "accrual", Side::Credit, &accrual, msg).await?;
        }
        account_ok_soft(
            c,
            0,
            "accrual",
            Side::Credit,
            &accrual,
            "lãi phải trả",
            &["liability"],
        )
        .await?;
    }
    Ok((interest, accrual))
}

pub(super) async fn checked(
    c: &mut SqliteConnection,
    input: &LoanInput,
    lend: Option<bool>,
) -> Result<Checked, AppError> {
    let given = match input.side.trim() {
        "" => lend.unwrap_or(false),
        "borrow" => false,
        "lend" => true,
        _ => return Err(bad("Loại khế ước phải là đi vay hoặc cho vay.")),
    };
    if lend.is_some_and(|l| l != given) {
        return Err(bad(
            "Không đổi được khế ước đi vay thành cho vay hoặc ngược lại; hãy lập khế ước mới.",
        ));
    }
    let lend = given;
    let day_basis = match input.day_basis {
        0 | 365 => 365,
        360 => 360,
        _ => return Err(bad("Số ngày của năm khi tính lãi phải là 365 hoặc 360.")),
    };
    let day_rule = match input.day_rule.trim() {
        "" | "first" => "first",
        "last" => "last",
        _ => {
            return Err(bad(
                "Cách tính ngày phải là tính ngày đầu hoặc tính ngày cuối.",
            ));
        }
    }
    .to_owned();
    let name = text("Tên khế ước", &input.name, 200, true)?;
    let purpose = text("Mục đích vay", &input.purpose, 300, false)?;
    let note = text("Ghi chú", &input.note, 500, false)?;
    let lender = input.lender_code.trim();
    if lender.is_empty() {
        return Err(bad(if lend {
            "Phải chọn bên vay."
        } else {
            "Phải chọn bên cho vay."
        }));
    }
    let lender_code = sqlx::query_scalar::<_, String>(
        "SELECT code FROM accounting_object WHERE LOWER(code) = LOWER(?1)",
    )
    .bind(lender)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?
    .ok_or_else(|| bad(format!("Không có đối tượng {lender}.")))?;
    let account = match input.account.trim() {
        "" if lend => crate::leafpick::pick(c, "1283", None, None, "tài khoản cho vay").await?,
        "" => "3411".to_owned(),
        a => a.to_owned(),
    };
    if lend {
        if !account.starts_with("128") {
            return Err(bad("Tài khoản cho vay phải thuộc TK 128."));
        }
        account_ok(c, &account, "cho vay", &["asset"]).await?;
    } else {
        if !account.starts_with("341") {
            return Err(bad("Tài khoản vay phải thuộc TK 341."));
        }
        account_ok(c, &account, "vay", &["liability"]).await?;
    }
    let (interest_account, accrual_account) =
        interest_accounts(c, lend, &input.interest_account, &input.accrual_account).await?;
    let start = date_arg("Ngày vay", &input.start_date)?;
    let currency = input.currency.trim().to_uppercase();
    let functional = crate::load::settings(c).await?.functional_currency;
    let currency = if currency == functional.to_string() {
        String::new()
    } else {
        currency
    };
    let (amount, amount_fc) = if currency.is_empty() {
        (input.amount, None)
    } else {
        let tracks: Option<bool> =
            sqlx::query_scalar("SELECT track_fx FROM account WHERE code = ?1")
                .bind(&account)
                .fetch_optional(&mut *c)
                .await
                .map_err(db)?;
        if tracks != Some(true) {
            return Err(bad(format!(
                "TK {account} chưa bật theo dõi ngoại tệ: bật ở Danh mục tài khoản rồi lập khế ước {currency}."
            )));
        }
        let fc = input
            .amount_fc
            .filter(|x| *x > 0)
            .ok_or_else(|| bad(format!("Nhập số tiền vay theo {currency}.")))?;
        let money = fx::Fx::load(c, &currency).await?;
        let dong = if input.amount > 0 {
            input.amount
        } else {
            let rate = money
                .rate(c, "", start)
                .await?
                .ok_or_else(|| bad(format!("Chưa có tỷ giá {currency} tại ngày vay.")))?;
            money.dong(fc, rate)?
        };
        (dong, Some(fc))
    };
    if amount <= 0 {
        return Err(bad("Số tiền vay phải lớn hơn 0."));
    }
    let rate = input.rate.trim().to_owned();
    if !rate.is_empty() && rate_units(&rate).is_none() {
        return Err(bad("Lãi suất ghi theo %/năm, dạng 8.5, từ 0 đến 100."));
    }
    let maturity = date_arg("Ngày đáo hạn", &input.maturity_date)?;
    if maturity < start {
        return Err(bad("Ngày đáo hạn phải từ ngày vay trở đi."));
    }
    let mut rates: Vec<(Date, String)> = Vec::new();
    for (i, x) in input.rates.iter().enumerate() {
        let n = i + 1;
        let d = date_arg(&format!("Lần đổi lãi suất {n}: ngày"), &x.from_date)?;
        if d <= start {
            return Err(bad(format!(
                "Lần đổi lãi suất {n}: ngày áp dụng phải sau ngày vay."
            )));
        }
        let r = x.rate.trim();
        if rate_units(r).is_none() {
            return Err(bad(format!(
                "Lần đổi lãi suất {n}: lãi suất ghi theo %/năm, dạng 8.5, từ 0 đến 100."
            )));
        }
        rates.push((d, r.to_owned()));
    }
    rates.sort_by_key(|x| x.0);
    if rates.windows(2).any(|w| w[0].0 == w[1].0) {
        return Err(bad("Có hai lần đổi lãi suất cùng ngày."));
    }
    if input.installments.len() > 600 {
        return Err(bad("Lịch trả gốc tối đa 600 kỳ."));
    }
    let mut installments = Vec::new();
    for (i, x) in input.installments.iter().enumerate() {
        let d = date_arg(&format!("Kỳ trả {}: ngày", i + 1), &x.due_date)?;
        if d < start || d > maturity {
            return Err(bad(format!(
                "Kỳ trả {}: ngày trả phải trong thời hạn vay.",
                i + 1
            )));
        }
        let principal = match amount_fc {
            None => x.principal,
            Some(_) => x.principal_fc.unwrap_or(0),
        };
        if principal <= 0 {
            return Err(bad(format!("Kỳ trả {}: số gốc phải lớn hơn 0.", i + 1)));
        }
        installments.push((d, principal));
    }
    installments.sort();
    if installments.windows(2).any(|w| w[0].0 == w[1].0) {
        return Err(bad("Lịch trả gốc có hai kỳ cùng ngày."));
    }
    let total = amount_fc.unwrap_or(amount);
    if !installments.is_empty() && installments.iter().map(|x| x.1).sum::<i64>() != total {
        return Err(bad("Tổng gốc của lịch trả phải bằng số tiền vay."));
    }
    let mut installments_fc = Vec::new();
    if amount_fc.is_some() {
        let (mut left, mut left_fc) = (amount, total);
        for x in &mut installments {
            installments_fc.push(x.1);
            let dong = fx::share(left, x.1, left_fc);
            left -= dong;
            left_fc -= x.1;
            x.1 = dong;
        }
    }
    Ok(Checked {
        lend,
        day_basis,
        day_rule,
        interest_account,
        accrual_account,
        rates,
        name,
        lender_code,
        account,
        amount,
        currency,
        amount_fc,
        installments_fc,
        rate,
        start,
        maturity,
        purpose,
        note,
        installments,
    })
}

pub(super) async fn save_terms(
    c: &mut SqliteConnection,
    id: i64,
    k: &Checked,
) -> Result<(), AppError> {
    clear_terms(c, id).await?;
    for (d, r) in &k.rates {
        sqlx::query("INSERT INTO loan_rate (contract_id, from_date, rate) VALUES (?1, ?2, ?3)")
            .bind(id)
            .bind(d2s(*d))
            .bind(r)
            .execute(&mut *c)
            .await
            .map_err(db)?;
    }
    for (i, (d, a)) in k.installments.iter().enumerate() {
        sqlx::query(
            "INSERT INTO loan_installment (contract_id, due_date, principal, principal_fc) VALUES (?1, ?2, ?3, ?4)",
        )
        .bind(id)
        .bind(d2s(*d))
        .bind(*a)
        .bind(k.installments_fc.get(i).copied())
        .execute(&mut *c)
        .await
        .map_err(db)?;
    }
    Ok(())
}

pub(super) async fn clear_terms(c: &mut SqliteConnection, id: i64) -> Result<(), AppError> {
    for sql in [
        "DELETE FROM loan_rate WHERE contract_id = ?1",
        "DELETE FROM loan_installment WHERE contract_id = ?1",
    ] {
        sqlx::query(sql)
            .bind(id)
            .execute(&mut *c)
            .await
            .map_err(db)?;
    }
    Ok(())
}
