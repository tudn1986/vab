use crate::db;
use sqlx::SqliteConnection;
use vab_app::{AppError, ErrorKind};

pub(crate) async fn default_of(
    c: &mut SqliteConnection,
    key: &str,
) -> Result<Option<String>, AppError> {
    let v: Option<String> =
        sqlx::query_scalar("SELECT value FROM app_setting WHERE key = 'default_accounts'")
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
    let Some(code) = v
        .and_then(|j| serde_json::from_str::<serde_json::Value>(&j).ok())
        .and_then(|o| {
            o.get(key)
                .and_then(|x| x.as_str())
                .map(|s| s.trim().to_owned())
        })
        .filter(|s| !s.is_empty())
    else {
        return Ok(None);
    };
    Ok(leaves(c, &code)
        .await?
        .into_iter()
        .find(|(a, _)| *a == code)
        .map(|(a, _)| a))
}

async fn leaves(c: &mut SqliteConnection, base: &str) -> Result<Vec<(String, bool)>, AppError> {
    let v: Vec<(String, i64, i64)> = sqlx::query_as(
        "SELECT a.code, a.track_fx <> 0, a.name LIKE '%goại tệ%' FROM account a WHERE a.active = 1 AND substr(a.code, 1, length(?1)) = ?1 \
         AND NOT EXISTS (SELECT 1 FROM account ch WHERE ch.parent_id = a.id AND ch.active = 1) ORDER BY a.code",
    )
    .bind(base)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let named = v.iter().any(|x| x.2 != 0);
    Ok(v.into_iter()
        .map(|(a, f, n)| (a, if named { n != 0 } else { f != 0 }))
        .collect())
}

pub(crate) async fn given_or(
    c: &mut SqliteConnection,
    given: Option<&str>,
    base: &str,
    what: &str,
) -> Result<String, AppError> {
    let key = match base {
        "154" => Some("cost_wip"),
        "155" => Some("cost_finished"),
        "632" => Some("cost_cogs"),
        _ => None,
    };
    match given.map(str::trim).filter(|s| !s.is_empty()) {
        Some(a) => Ok(a.to_owned()),
        None => pick(c, base, key, None, what).await,
    }
}

pub(crate) async fn fx_account(
    c: &mut SqliteConnection,
    base: &str,
    key: &str,
) -> Result<Option<String>, AppError> {
    if let Some(a) = default_of(c, key).await?.filter(|a| a.starts_with(base)) {
        return Ok(Some(a));
    }
    let mut all = leaves(c, base).await?;
    if all.len() > 1 {
        let named: Vec<String> = sqlx::query_scalar(
            "SELECT code FROM account WHERE active = 1 AND substr(code, 1, length(?1)) = ?1 AND (name LIKE '%tỷ giá%' OR name LIKE '%tỉ giá%')",
        )
        .bind(base)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        if named.is_empty() {
            return package_fx(c, base, all).await;
        }
        all.retain(|x| named.contains(&x.0));
    }
    Ok(if all.len() == 1 {
        Some(all.remove(0).0)
    } else {
        None
    })
}

async fn package_fx(
    c: &mut SqliteConnection,
    base: &str,
    all: Vec<(String, bool)>,
) -> Result<Option<String>, AppError> {
    let key = if base.starts_with('6') {
        "special.fx_loss"
    } else {
        "special.fx_gain"
    };
    let declared: Option<String> = sqlx::query_scalar("SELECT value FROM meta WHERE key = ?1")
        .bind(key)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?;
    let other: Option<String> = sqlx::query_scalar(
        "SELECT code FROM account WHERE active = 1 AND code = '6358' AND name LIKE '%tài chính khác%'",
    )
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    Ok([declared, other]
        .into_iter()
        .flatten()
        .find(|a| all.iter().any(|x| x.0 == *a)))
}

pub(crate) async fn pick(
    c: &mut SqliteConnection,
    base: &str,
    key: Option<&str>,
    foreign: Option<bool>,
    what: &str,
) -> Result<String, AppError> {
    if let Some(k) = key
        && let Some(a) = default_of(c, k).await?.filter(|a| a.starts_with(base))
    {
        return Ok(a);
    }
    let mut all = leaves(c, base).await?;
    if let Some(f) = foreign
        && all.iter().any(|x| x.1 == f)
    {
        all.retain(|x| x.1 == f);
    }
    if base == "635" && all.len() > 1 {
        let named: Vec<String> = sqlx::query_scalar(
            "SELECT code FROM account WHERE active = 1 AND substr(code, 1, 3) = '635' \
             AND (name LIKE '%đi vay%' OR name LIKE '%lãi vay%' OR name LIKE '%lãi tiền vay%')",
        )
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        let mut own = all.iter().filter(|x| named.contains(&x.0));
        if let (Some(a), None) = (own.next(), own.next()) {
            return Ok(a.0.clone());
        }
    }
    match all.len() {
        0 => Ok(base.to_owned()),
        1 => Ok(all.remove(0).0),
        _ => {
            let some: Vec<&str> = all.iter().take(6).map(|x| x.0.as_str()).collect();
            let refuse = AppError::new(
                ErrorKind::Invariant,
                "account_ambiguous",
                format!(
                    "Chưa chọn {what}: TK {base} có nhiều tài khoản chi tiết ({}{}). Chọn một tài khoản trên chứng từ{}.",
                    some.join(", "),
                    if all.len() > 6 { "…" } else { "" },
                    if key.is_some() { ", hoặc khai ở Danh mục, Tài khoản ngầm định" } else { "" }
                ),
            )
            .with_details(serde_json::json!({ "base": base, "accounts": all.iter().map(|x| x.0.clone()).collect::<Vec<_>>() }));
            crate::pairs::soft::unsure(c, base, &all[0].0, what, refuse).await
        }
    }
}

pub(crate) async fn input_vat_account(
    c: &mut SqliteConnection,
    n: usize,
    chosen: Option<&str>,
    account: &str,
) -> Result<String, AppError> {
    if let Some(a) = chosen.map(str::trim).filter(|s| !s.is_empty()) {
        crate::cashcount::leaf_account(c, a, "thuế GTGT đầu vào").await?;
        if ["151", "152", "153", "155", "156", "157", "158"]
            .iter()
            .any(|p| a.starts_with(p))
        {
            return Err(crate::stock::bad(format!(
                "Dòng {n}: TK kho {a} chỉ ghi theo phiếu kho. Muốn cộng thuế vào giá trị hàng thì tích Không khấu trừ ở dòng."
            )));
        }
        if !deductible(a) {
            crate::pairs::soft::class(
                c,
                n,
                "vat",
                crate::pairs::soft::Side::Debit,
                a,
                format!("TK thuế GTGT đầu vào thường thuộc 133, đang chọn {a}: thuế ghi là không được khấu trừ, không lên bảng kê mua vào."),
            )
            .await?;
        }
        return Ok(a.to_owned());
    }
    let base = if account.starts_with("21") || account.starts_with("241") {
        "1332"
    } else {
        "1331"
    };
    let a = pick(c, base, None, None, "tài khoản thuế GTGT đầu vào").await?;
    crate::pairs::soft::locate(n, "vat");
    Ok(a)
}

pub(crate) fn deductible(vat_account: &str) -> bool {
    vat_account.starts_with("133")
}

pub(crate) async fn revenue(
    c: &mut SqliteConnection,
    item: Option<&str>,
) -> Result<String, AppError> {
    let what = "tài khoản doanh thu";
    let nature: String = match item {
        None => "service".into(),
        Some(code) => sqlx::query_scalar(
            "SELECT COALESCE(json_extract(data, '$.nature'), '') FROM catalog_ext WHERE kind = 'item' AND key = ?1",
        )
        .bind(code)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?
        .unwrap_or_default(),
    };
    if nature == "service"
        && let Some(a) = default_of(c, "sale_service")
            .await?
            .filter(|a| a.starts_with("511"))
    {
        return Ok(a);
    }
    if let Some(a) = default_of(c, "sale_revenue")
        .await?
        .filter(|a| a.starts_with("511"))
    {
        return Ok(a);
    }
    let own = match nature.as_str() {
        "service" => "5113",
        "finished" => "5112",
        _ => "5111",
    };
    if leaves(c, own).await?.is_empty() {
        pick(c, "511", None, None, what).await
    } else {
        pick(c, own, None, None, what).await
    }
}

pub(crate) fn no_fx(base: &str) -> AppError {
    AppError::new(
        ErrorKind::Invariant,
        "account_ambiguous",
        format!(
            "Chưa chọn tài khoản chi tiết của {base} để ghi chênh lệch tỷ giá: khai ở Danh mục, Tài khoản ngầm định."
        ),
    )
}
