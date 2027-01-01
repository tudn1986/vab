use super::*;

pub(super) struct Reason {
    pub(super) code: String,
    pub(super) kind: String,
    pub(super) name: String,
    pub(super) account: String,
    pub(super) hint: String,
    pub(super) active: bool,
}

pub(super) async fn reasons(c: &mut SqliteConnection) -> Result<Vec<Reason>, AppError> {
    let rows: Vec<(String, String, String, String, String, i64)> = sqlx::query_as(
        "SELECT code, kind, name, account, hint, active FROM stock_reason ORDER BY CASE kind WHEN 'receipt' THEN 0 WHEN 'issue' THEN 1 ELSE 2 END, sort, code",
    )
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    Ok(rows
        .into_iter()
        .map(|(code, kind, name, account, hint, active)| Reason {
            code,
            kind,
            name,
            account,
            hint,
            active: active == 1,
        })
        .collect())
}

async fn leaf_of(c: &mut SqliteConnection, account: &str) -> Result<String, AppError> {
    if account.is_empty() {
        return Ok(String::new());
    }
    let found: Option<String> = sqlx::query_scalar(
        "SELECT a.code FROM account a WHERE a.active = 1 AND a.code LIKE ?1 || '%' \
         AND NOT EXISTS (SELECT 1 FROM account k WHERE k.parent_id = a.id) ORDER BY a.code LIMIT 1",
    )
    .bind(account)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    Ok(found.unwrap_or_default())
}

const PREFERRED: &[(&str, &[&str])] = &[
    ("NK_THUA", &["621", "154"]),
    ("NK_NB", &["3368"]),
    ("XK_SX", &["621", "154"]),
    ("XK_PX", &["6272", "154"]),
    ("XK_QL", &["6422"]),
    ("XK_BH", &["6412", "6421"]),
    ("XK_XD", &["2412"]),
    ("XK_GOP", &["2281"]),
    ("XK_PL", &["3532"]),
    ("XK_NB", &["1368"]),
];

async fn default_of(c: &mut SqliteConnection, r: &Reason) -> Result<String, AppError> {
    let first = leaf_of(c, &r.account).await?;
    if r.account.is_empty() || first == r.account {
        return Ok(first);
    }
    let prefer = PREFERRED
        .iter()
        .find(|(code, _)| *code == r.code)
        .map_or(&[][..], |(_, l)| *l);
    for a in prefer {
        if (first.is_empty() || a.starts_with(r.account.as_str())) && leaf_of(c, a).await? == *a {
            return Ok((*a).to_owned());
        }
    }
    Ok(first)
}

async fn view(c: &mut SqliteConnection, r: Reason) -> Result<StockReasonView, AppError> {
    Ok(StockReasonView {
        default_account: default_of(c, &r).await?,
        code: r.code,
        kind: r.kind,
        name: r.name,
        account: r.account,
        hint: r.hint,
        active: r.active,
    })
}

impl Db {
    pub(crate) async fn stock_reasons(
        &self,
        _actor: &Actor,
    ) -> Result<Vec<StockReasonView>, AppError> {
        let mut c = self.read().await?;
        let mut out = Vec::new();
        for r in reasons(&mut c).await? {
            out.push(view(&mut c, r).await?);
        }
        Ok(out)
    }

    pub(crate) async fn set_stock_reason(
        &self,
        actor: &Actor,
        code: &str,
        input: &StockReasonInput,
    ) -> Result<StockReasonView, AppError> {
        let name = text(&input.name, "Tên loại nghiệp vụ", 200)?;
        if name.is_empty() {
            return Err(bad("Tên loại nghiệp vụ không được để trống."));
        }
        let hint = text(&input.hint, "Ghi chú", 300)?;
        let account = input.account.trim().to_owned();
        let code = code.trim().to_owned();
        in_tx!(self, |tx| {
            let c = tx.c();
            if !account.is_empty() && leaf_of(c, &account).await?.is_empty() {
                return Err(bad(format!(
                    "Tài khoản {account} không có trong hệ thống tài khoản đang dùng."
                )));
            }
            let n = sqlx::query(
                "UPDATE stock_reason SET name = ?2, account = ?3, hint = ?4, active = ?5 WHERE code = ?1",
            )
            .bind(&code)
            .bind(&name)
            .bind(&account)
            .bind(&hint)
            .bind(i64::from(input.active))
            .execute(&mut *c)
            .await
            .map_err(db)?
            .rows_affected();
            if n == 0 {
                return Err(AppError::not_found("loại nghiệp vụ kho"));
            }
            audit::append(
                c,
                &actor.username,
                "stock_reason_updated",
                &code,
                &format!("{name}; TK {account}"),
            )
            .await?;
            let r = reasons(c)
                .await?
                .into_iter()
                .find(|r| r.code == code)
                .ok_or_else(|| AppError::not_found("loại nghiệp vụ kho"))?;
            view(c, r).await
        })
    }
}
