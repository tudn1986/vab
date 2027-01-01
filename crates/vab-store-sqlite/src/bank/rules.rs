use super::*;

const RULE: &str = "SELECT r.id, r.position, r.account, r.direction, r.keyword, r.contra_account, r.object_id, r.memo, r.active, \
    COALESCE(o.code, '') AS ocode, COALESCE(o.name, '') AS oname FROM bank_rule r LEFT JOIN accounting_object o ON o.id = r.object_id";

fn rule_row(r: &SqliteRow) -> Result<BankRuleView, AppError> {
    Ok(BankRuleView {
        id: col(r, "id")?,
        position: col(r, "position")?,
        account: col(r, "account")?,
        direction: col(r, "direction")?,
        keyword: col(r, "keyword")?,
        contra_account: col(r, "contra_account")?,
        object: opt_blob_id(r, "object_id", ObjectId::from_uuid)?,
        object_code: col(r, "ocode")?,
        object_name: col(r, "oname")?,
        memo: col(r, "memo")?,
        active: col::<i64>(r, "active")? != 0,
    })
}

pub(super) async fn rules(c: &mut SqliteConnection) -> Result<Vec<BankRuleView>, AppError> {
    sqlx::query(crate::sqlsafe::sql(&[RULE, " ORDER BY r.position, r.id"]))
        .fetch_all(&mut *c)
        .await
        .map_err(db)?
        .iter()
        .map(rule_row)
        .collect()
}

async fn rule(c: &mut SqliteConnection, id: i64) -> Result<BankRuleView, AppError> {
    let r = sqlx::query(crate::sqlsafe::sql(&[RULE, " WHERE r.id = ?1"]))
        .bind(id)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?
        .ok_or_else(|| AppError::not_found("quy tắc hạch toán sao kê"))?;
    rule_row(&r)
}

pub(super) fn suggest(rules: &[BankRuleView], s: &Stmt) -> Option<BankSuggestion> {
    let text = format!("{} {}", s.description, s.reference);
    rules
        .iter()
        .find(|r| rule_matches(r, &s.account, s.amount, &text))
        .map(|r| BankSuggestion {
            rule_id: r.id,
            contra_account: r.contra_account.clone(),
            object: r.object,
            object_code: r.object_code.clone(),
            memo: r.memo.clone(),
        })
}

struct CheckedRule {
    account: String,
    contra: String,
    keyword: String,
    memo: String,
}

async fn check_rule(c: &mut SqliteConnection, i: &BankRuleInput) -> Result<CheckedRule, AppError> {
    if !matches!(i.direction.as_str(), "in" | "out" | "any") {
        return Err(bad("Chiều tiền phải là tiền vào, tiền ra hoặc cả hai."));
    }
    let keyword = i.keyword.trim().to_owned();
    if keyword.split(';').all(|k| k.trim().is_empty()) || keyword.chars().count() > 200 {
        return Err(bad("Nhập chữ cần tìm trong diễn giải, tối đa 200 ký tự."));
    }
    let account = i.account.trim().to_owned();
    if !account.is_empty() {
        account_ok(c, &account, "ngân hàng", &["asset"]).await?;
    }
    let contra = i.contra_account.trim().to_owned();
    if contra.is_empty() || contra == account {
        return Err(bad("Chọn tài khoản đối ứng khác tài khoản ngân hàng."));
    }
    account_ok(
        c,
        &contra,
        "đối ứng",
        &["asset", "liability", "equity", "revenue", "expense"],
    )
    .await?;
    if let Some(o) = i.object {
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM accounting_object WHERE id = ?1")
            .bind(o.blob())
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
        if n == 0 {
            return Err(AppError::not_found("đối tượng"));
        }
    }
    let memo = i.memo.trim().to_owned();
    if memo.chars().count() > 300 {
        return Err(bad("Diễn giải tối đa 300 ký tự."));
    }
    Ok(CheckedRule {
        account,
        contra,
        keyword,
        memo,
    })
}

impl Db {
    pub(crate) async fn list_bank_rules(
        &self,
        _actor: &Actor,
    ) -> Result<Vec<BankRuleView>, AppError> {
        let mut r = self.read().await?;
        rules(&mut r).await
    }

    pub(crate) async fn create_bank_rule(
        &self,
        actor: &Actor,
        input: &BankRuleInput,
    ) -> Result<BankRuleView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let k = check_rule(c, input).await?;
            let next: i64 =
                sqlx::query_scalar("SELECT COALESCE(MAX(position), 0) + 1 FROM bank_rule")
                    .fetch_one(&mut *c)
                    .await
                    .map_err(db)?;
            let id = sqlx::query(
                "INSERT INTO bank_rule (position, account, direction, keyword, contra_account, object_id, memo, active, created_by, created_at) \
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
            )
            .bind(input.position.unwrap_or(next))
            .bind(&k.account)
            .bind(&input.direction)
            .bind(&k.keyword)
            .bind(&k.contra)
            .bind(input.object.map(|o| o.blob()))
            .bind(&k.memo)
            .bind(i64::from(input.active))
            .bind(&actor.username)
            .bind(t2s(now()))
            .execute(&mut *c)
            .await
            .map_err(db)?
            .last_insert_rowid();
            audit::append(
                c,
                &actor.username,
                "bank_rule_created",
                &k.keyword,
                &k.contra,
            )
            .await?;
            rule(c, id).await
        })
    }

    pub(crate) async fn update_bank_rule(
        &self,
        actor: &Actor,
        id: i64,
        input: &BankRuleInput,
    ) -> Result<BankRuleView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let old = rule(c, id).await?;
            let k = check_rule(c, input).await?;
            sqlx::query(
                "UPDATE bank_rule SET position = ?2, account = ?3, direction = ?4, keyword = ?5, contra_account = ?6, object_id = ?7, \
                 memo = ?8, active = ?9 WHERE id = ?1",
            )
            .bind(id)
            .bind(input.position.unwrap_or(old.position))
            .bind(&k.account)
            .bind(&input.direction)
            .bind(&k.keyword)
            .bind(&k.contra)
            .bind(input.object.map(|o| o.blob()))
            .bind(&k.memo)
            .bind(i64::from(input.active))
            .execute(&mut *c)
            .await
            .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "bank_rule_updated",
                &k.keyword,
                &k.contra,
            )
            .await?;
            rule(c, id).await
        })
    }

    pub(crate) async fn delete_bank_rule(&self, actor: &Actor, id: i64) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let old = rule(c, id).await?;
            sqlx::query("DELETE FROM bank_rule WHERE id = ?1")
                .bind(id)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            audit::append(c, &actor.username, "bank_rule_deleted", &old.keyword, "").await?;
            Ok::<(), AppError>(())
        })
    }
}
