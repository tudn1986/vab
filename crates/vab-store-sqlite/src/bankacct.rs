use crate::codec::*;
use crate::{Db, audit, db, in_tx};
use sqlx::SqliteConnection;
use vab_app::AppError;
use vab_app::bankacct::{BankAccountRow, NewBankAccountInput, UpdateBankAccountInput};
use vab_domain::BankAccountId;
use vab_domain::permission::Actor;

fn bad(msg: impl Into<String>) -> AppError {
    AppError::bad_request("invalid_input", msg)
}

fn clean_code(s: &str) -> Result<String, AppError> {
    let t = s.trim();
    if t.is_empty()
        || t.chars().count() > 20
        || t.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(bad(
            "Mã tài khoản ngân hàng không hợp lệ: không được để trống, không chứa khoảng trắng, tối đa 20 ký tự.",
        ));
    }
    Ok(t.to_owned())
}

fn clean_text(label: &str, s: &str, max: usize, required: bool) -> Result<String, AppError> {
    let t = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if required && t.is_empty() {
        return Err(bad(format!("{label} là bắt buộc.")));
    }
    if t.chars().count() > max || t.chars().any(char::is_control) {
        return Err(bad(format!(
            "{label}: tối đa {max} ký tự, không có ký tự điều khiển."
        )));
    }
    Ok(t)
}

fn clean_number(s: &str) -> Result<String, AppError> {
    let t = s.trim();
    let ok = !t.is_empty()
        && t.chars().count() <= 30
        && t.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '/'));
    if !ok {
        return Err(bad(
            "Số tài khoản ngân hàng chỉ gồm chữ, số và các dấu - . /, tối đa 30 ký tự.",
        ));
    }
    Ok(t.to_owned())
}

fn row_bank(r: &sqlx::sqlite::SqliteRow) -> Result<BankAccountRow, AppError> {
    Ok(BankAccountRow {
        id: get_bank_account_id(r, "id")?,
        code: col(r, "code")?,
        bank_name: col(r, "bank_name")?,
        branch: col(r, "branch")?,
        number: col(r, "number")?,
        holder: col(r, "holder")?,
        gl_account: col(r, "gl_account")?,
        note: col(r, "note")?,
        active: col::<i64>(r, "active")? != 0,
    })
}

const SELECT: &str = "SELECT id, code, bank_name, branch, number, holder, gl_account, note, active FROM bank_account";

async fn load(c: &mut SqliteConnection, id: BankAccountId) -> Result<BankAccountRow, AppError> {
    let r = sqlx::query(crate::sqlsafe::sql(&[SELECT, " WHERE id = ?1"]))
        .bind(id.blob())
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?
        .ok_or_else(|| AppError::not_found("tài khoản ngân hàng"))?;
    row_bank(&r)
}

async fn check_gl(c: &mut SqliteConnection, gl: &str) -> Result<(), AppError> {
    let r = sqlx::query("SELECT active FROM account WHERE code = ?1")
        .bind(gl)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?;
    let Some(r) = r else {
        return Err(AppError::bad_request(
            "invalid_bank_account",
            format!("Tài khoản sổ {gl} không có trong hệ thống tài khoản."),
        ));
    };
    if !gl.starts_with("112") {
        return Err(AppError::bad_request(
            "invalid_bank_account",
            format!("Tài khoản sổ {gl} không phải tài khoản tiền gửi ngân hàng (112x)."),
        ));
    }
    if col::<i64>(&r, "active")? == 0 {
        return Err(AppError::bad_request(
            "invalid_bank_account",
            format!("Tài khoản sổ {gl} đã ngừng theo dõi."),
        ));
    }
    let child: Option<(i64,)> = sqlx::query_as(
        "SELECT 1 FROM account WHERE code <> ?1 AND substr(code, 1, length(?1)) = ?1 LIMIT 1",
    )
    .bind(gl)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    if child.is_some() {
        return Err(AppError::bad_request(
            "invalid_bank_account",
            format!(
                "Tài khoản sổ {gl} còn tài khoản con: chọn tài khoản chi tiết (lá) để sổ tiền gửi của các tài khoản ngân hàng không chồng nhau."
            ),
        ));
    }
    Ok(())
}

impl Db {
    pub(crate) async fn list_bank_accounts(
        &self,
        _actor: &Actor,
    ) -> Result<Vec<BankAccountRow>, AppError> {
        let mut r = self.read().await?;
        let rows = sqlx::query(crate::sqlsafe::sql(&[
            SELECT,
            " ORDER BY code COLLATE NOCASE",
        ]))
        .fetch_all(&mut *r)
        .await
        .map_err(db)?;
        rows.iter().map(row_bank).collect()
    }

    pub(crate) async fn add_bank_account(
        &self,
        actor: &Actor,
        input: &NewBankAccountInput,
    ) -> Result<BankAccountRow, AppError> {
        let code = clean_code(&input.code)?;
        let bank_name = clean_text("Tên ngân hàng", &input.bank_name, 200, true)?;
        let branch = clean_text("Chi nhánh", &input.branch, 200, false)?;
        let number = clean_number(&input.number)?;
        let holder = clean_text("Chủ tài khoản", &input.holder, 200, false)?;
        let note = clean_text("Ghi chú", &input.note, 500, false)?;
        let gl = input.gl_account.trim().to_owned();
        in_tx!(self, |tx| {
            let c = tx.c();
            let dup: Option<(i64,)> =
                sqlx::query_as("SELECT 1 FROM bank_account WHERE lower(code) = lower(?1)")
                    .bind(&code)
                    .fetch_optional(&mut *c)
                    .await
                    .map_err(db)?;
            if dup.is_some() {
                return Err(AppError::conflict(
                    "bank_account_exists",
                    format!("Mã {code} đã có trong danh mục tài khoản ngân hàng."),
                ));
            }
            check_gl(c, &gl).await?;
            let used: Option<(String,)> =
                sqlx::query_as("SELECT code FROM bank_account WHERE gl_account = ?1")
                    .bind(&gl)
                    .fetch_optional(&mut *c)
                    .await
                    .map_err(db)?;
            if let Some((other,)) = used {
                return Err(AppError::conflict(
                    "bank_account_gl_used",
                    format!("Tài khoản sổ {gl} đã gắn với tài khoản ngân hàng {other}."),
                ));
            }
            let id = BankAccountId::new();
            sqlx::query(
                "INSERT INTO bank_account (id, code, bank_name, branch, number, holder, gl_account, note, active) \
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,1)",
            )
            .bind(id.blob())
            .bind(&code)
            .bind(&bank_name)
            .bind(&branch)
            .bind(&number)
            .bind(&holder)
            .bind(&gl)
            .bind(&note)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "bank_account_added",
                &code,
                &format!("{bank_name} {number} → TK {gl}"),
            )
            .await?;
            load(c, id).await
        })
    }

    pub(crate) async fn update_bank_account(
        &self,
        actor: &Actor,
        id: BankAccountId,
        input: &UpdateBankAccountInput,
    ) -> Result<BankAccountRow, AppError> {
        let bank_name = clean_text("Tên ngân hàng", &input.bank_name, 200, true)?;
        let branch = clean_text("Chi nhánh", &input.branch, 200, false)?;
        let number = clean_number(&input.number)?;
        let holder = clean_text("Chủ tài khoản", &input.holder, 200, false)?;
        let note = clean_text("Ghi chú", &input.note, 500, false)?;
        in_tx!(self, |tx| {
            let c = tx.c();
            let before = load(c, id).await?;
            sqlx::query(
                "UPDATE bank_account SET bank_name = ?2, branch = ?3, number = ?4, holder = ?5, note = ?6 WHERE id = ?1",
            )
            .bind(id.blob())
            .bind(&bank_name)
            .bind(&branch)
            .bind(&number)
            .bind(&holder)
            .bind(&note)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "bank_account_updated",
                &before.code,
                &format!(
                    "{} {} → {bank_name} {number}",
                    before.bank_name, before.number
                ),
            )
            .await?;
            load(c, id).await
        })
    }

    pub(crate) async fn set_bank_account_active(
        &self,
        actor: &Actor,
        id: BankAccountId,
        active: bool,
    ) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let b = load(c, id).await?;
            sqlx::query("UPDATE bank_account SET active = ?2 WHERE id = ?1")
                .bind(id.blob())
                .bind(i64::from(active))
                .execute(&mut *c)
                .await
                .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                if active {
                    "bank_account_enabled"
                } else {
                    "bank_account_disabled"
                },
                &b.code,
                &b.number,
            )
            .await?;
            Ok::<(), AppError>(())
        })
    }
}

vab_app::bankacct_ops!(impl_port);

impl Db {
    pub fn bank_accounts(&self) -> vab_app::service::BankacctService<'_, Db> {
        vab_app::service::BankacctService::new(self)
    }
}
