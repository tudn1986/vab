use super::*;

pub(super) struct Used {
    pub(super) runs: i64,
    pub(super) vouchers: i64,
    until: Option<Date>,
}

pub(super) async fn used(c: &mut SqliteConnection, id: i64) -> Result<Used, AppError> {
    let (runs, vouchers, until): (i64, i64, Option<String>) = sqlx::query_as(
        "SELECT (SELECT COUNT(*) FROM loan_interest WHERE contract_id = ?1), (SELECT COUNT(*) FROM loan_voucher WHERE contract_id = ?1), \
         (SELECT MAX(to_date) FROM loan_interest WHERE contract_id = ?1)",
    )
    .bind(id)
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    Ok(Used {
        runs,
        vouchers,
        until: until.map(|s| s2d(&s)).transpose()?,
    })
}

pub(super) fn keep_blank(input: &LoanInput, it: &Item) -> LoanInput {
    let keep = |new: &str, old: &str| {
        if new.trim().is_empty() {
            old.to_owned()
        } else {
            new.to_owned()
        }
    };
    LoanInput {
        account: keep(&input.account, &it.account),
        interest_account: keep(&input.interest_account, &it.interest_account),
        accrual_account: keep(&input.accrual_account, &it.accrual_account),
        day_rule: keep(&input.day_rule, &it.day_rule),
        currency: keep(&input.currency, &it.currency),
        amount_fc: input.amount_fc.or(it.amount_fc),
        day_basis: if input.day_basis == 0 {
            it.day_basis
        } else {
            input.day_basis
        },
        ..input.clone()
    }
}

pub(super) async fn check_locked(
    c: &mut SqliteConnection,
    it: &Item,
    k: &Checked,
    u: &Used,
) -> Result<(), AppError> {
    let (mut interest, mut accrual) = (it.interest_account.clone(), it.accrual_account.clone());
    if interest.trim().is_empty() || accrual.trim().is_empty() {
        let (i, a) = interest_accounts(c, it.lend, "", "").await?;
        if interest.trim().is_empty() {
            interest = i;
        }
        if accrual.trim().is_empty() {
            accrual = a;
        }
    }
    let same = |old: &str, new: &str| new.starts_with(old);
    let mut what: Vec<String> = Vec::new();
    if !same(&it.account, &k.account) {
        what.push(format!("tài khoản gốc {}", it.account));
    }
    if !same(&interest, &k.interest_account) {
        what.push(format!("tài khoản lãi {interest}"));
    }
    if !same(&accrual, &k.accrual_account) {
        what.push(format!(
            "tài khoản lãi {} {accrual}",
            if it.lend {
                "phải thu"
            } else {
                "phải trả"
            }
        ));
    }
    if it.lender_code != k.lender_code {
        what.push(format!(
            "bên {} {}",
            if it.lend { "vay" } else { "cho vay" },
            it.lender_code
        ));
    }
    if it.currency != k.currency {
        what.push(format!(
            "loại tiền {}",
            if it.foreign() {
                it.currency.as_str()
            } else {
                "đồng"
            }
        ));
    }
    if it.start != k.start {
        what.push(format!("ngày vay {}", interest::vn(it.start)));
    }
    if let Some(until) = u.until {
        if it.day_basis != k.day_basis || it.day_rule != k.day_rule {
            what.push("cách tính ngày".to_owned());
        }
        let units = |r: &str| rate_units(r).unwrap_or(0);
        let mut days: Vec<Date> = it.rates.iter().chain(&k.rates).map(|x| x.0).collect();
        days.push(it.start);
        if days
            .iter()
            .filter(|d| **d <= until)
            .any(|d| units(it.rate_on(*d)) != units(rate_at(&k.rate, &k.rates, *d)))
        {
            what.push(format!(
                "lãi suất đến hết ngày {} (lãi suất mới khai ở lần đổi từ sau ngày này)",
                interest::vn(until)
            ));
        }
    }
    if what.is_empty() {
        return Ok(());
    }
    Err(AppError::conflict(
        "loan_in_use",
        format!(
            "Khế ước {} đã có {} lần tính lãi và {} chứng từ nhận nợ, trả nợ nên phải giữ: {}. Hãy hủy các lần tính lãi, chứng từ đó rồi sửa, hoặc lập khế ước mới.",
            it.code,
            u.runs,
            u.vouchers,
            what.join(", ")
        ),
    ))
}

pub(crate) async fn check_version(
    c: &mut SqliteConnection,
    kind: &str,
    subject: &str,
    what: &str,
    now: i64,
    expected: Option<i64>,
) -> Result<(), AppError> {
    if expected.is_none_or(|v| v == now) {
        return Ok(());
    }
    let last: Option<(String, String)> = sqlx::query_as(
        "SELECT actor, at FROM audit_event WHERE subject = ?1 AND kind LIKE ?2 ORDER BY seq DESC LIMIT 1",
    )
    .bind(subject)
    .bind(kind)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    let who = match last {
        Some((actor, at)) => {
            let t = s2t(&at)?.to_offset(time::macros::offset!(+7));
            let (h, m) = (t.hour(), t.minute());
            format!(
                "{actor} sửa lúc {h:02}:{m:02} ngày {}",
                interest::vn(t.date())
            )
        }
        None => "người khác sửa".to_owned(),
    };
    Err(AppError::conflict(
        "version_conflict",
        format!(
            "{what} {subject} đã được {who}, sau khi bạn mở ra. Chưa ghi gì. Mở lại {} để xem bản mới rồi sửa.",
            what.to_lowercase()
        ),
    ))
}
