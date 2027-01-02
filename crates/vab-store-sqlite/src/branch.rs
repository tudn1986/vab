use crate::codec::*;
use crate::{Db, audit, db, in_tx};
use sqlx::{Sqlite, SqliteConnection, Transaction};
use std::sync::Arc;
use vab_app::AppError;
use vab_app::branch::{BranchInput, BranchPick, BranchView, VoucherBranchView};
use vab_domain::VoucherId;
use vab_domain::permission::{Action, Actor, Function};

#[derive(Clone, Debug)]
pub struct BranchScope {
    pub code: String,
    ids: Arc<Vec<Vec<u8>>>,
}

impl BranchScope {
    pub(crate) fn holds(&self, id: &str) -> bool {
        uuid::Uuid::parse_str(id).is_ok_and(|u| self.ids.iter().any(|x| x == u.as_bytes()))
    }
}

fn bad(msg: impl Into<String>) -> AppError {
    AppError::bad_request("invalid_input", msg)
}

pub(crate) async fn apply_scope(
    tx: &mut Transaction<'static, Sqlite>,
    scope: Option<&BranchScope>,
    guarded: bool,
) -> Result<(), AppError> {
    if guarded && scope.is_none() {
        return Ok(());
    }
    sqlx::query("DROP VIEW IF EXISTS temp.ledger_entry")
        .execute(&mut **tx)
        .await
        .map_err(db)?;
    let Some(s) = scope else { return Ok(()) };
    sqlx::query("CREATE TEMP TABLE IF NOT EXISTS branch_scope (id BLOB PRIMARY KEY)")
        .execute(&mut **tx)
        .await
        .map_err(db)?;
    sqlx::query("DELETE FROM temp.branch_scope")
        .execute(&mut **tx)
        .await
        .map_err(db)?;
    for id in s.ids.iter() {
        sqlx::query("INSERT OR IGNORE INTO temp.branch_scope (id) VALUES (?1)")
            .bind(id)
            .execute(&mut **tx)
            .await
            .map_err(db)?;
    }
    sqlx::query(
        "CREATE TEMP VIEW ledger_entry AS SELECT e.* FROM main.ledger_entry e \
         LEFT JOIN main.voucher v ON v.id = e.voucher_id \
         WHERE COALESCE(v.branch_id, (SELECT b.id FROM main.branch b WHERE b.is_head = 1)) \
         IN (SELECT id FROM temp.branch_scope)",
    )
    .execute(&mut **tx)
    .await
    .map_err(db)?;
    Ok(())
}

const SELECT: &str = "SELECT b.id, b.code, b.name, COALESCE(p.code, '') AS pcode, b.is_head, b.independent, \
     b.tax_code, b.address, b.note, b.active, \
     (SELECT COUNT(*) FROM voucher v WHERE v.branch_id = b.id OR (b.is_head = 1 AND v.branch_id IS NULL)) AS n \
     FROM branch b LEFT JOIN branch p ON p.id = b.parent_id";

fn row(r: &sqlx::sqlite::SqliteRow) -> Result<BranchView, AppError> {
    let id: Vec<u8> = col(r, "id")?;
    Ok(BranchView {
        id: uuid::Uuid::from_slice(&id)
            .map_err(AppError::internal)?
            .to_string(),
        code: col(r, "code")?,
        name: col(r, "name")?,
        parent: col(r, "pcode")?,
        is_head: col::<i64>(r, "is_head")? != 0,
        independent: col::<i64>(r, "independent")? != 0,
        tax_code: col(r, "tax_code")?,
        address: col(r, "address")?,
        note: col(r, "note")?,
        active: col::<i64>(r, "active")? != 0,
        vouchers: col(r, "n")?,
        member: true,
    })
}

async fn all(c: &mut SqliteConnection) -> Result<Vec<BranchView>, AppError> {
    let sql = crate::sqlsafe::sql(&[SELECT, " ORDER BY b.is_head DESC, b.code"]);
    let rows = sqlx::query(sql).fetch_all(&mut *c).await.map_err(db)?;
    rows.iter().map(row).collect()
}

async fn by_code(c: &mut SqliteConnection, code: &str) -> Result<Option<BranchView>, AppError> {
    let sql = crate::sqlsafe::sql(&[SELECT, " WHERE b.code = ?1 COLLATE NOCASE"]);
    let r = sqlx::query(sql)
        .bind(code.trim())
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?;
    r.as_ref().map(row).transpose()
}

async fn id_of(c: &mut SqliteConnection, code: &str) -> Result<Vec<u8>, AppError> {
    let r: Option<(Vec<u8>,)> =
        sqlx::query_as("SELECT id FROM branch WHERE code = ?1 COLLATE NOCASE")
            .bind(code.trim())
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
    r.map(|x| x.0)
        .ok_or_else(|| bad(format!("Không có chi nhánh mã {}.", code.trim())))
}

async fn subtree(c: &mut SqliteConnection, code: &str) -> Result<Vec<Vec<u8>>, AppError> {
    let rows: Vec<(Vec<u8>,)> = sqlx::query_as(
        "WITH RECURSIVE t(id) AS (SELECT id FROM branch WHERE code = ?1 COLLATE NOCASE \
         UNION SELECT b.id FROM branch b JOIN t ON b.parent_id = t.id) SELECT id FROM t",
    )
    .bind(code.trim())
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    Ok(rows.into_iter().map(|r| r.0).collect())
}

fn text(label: &str, s: &str, max: usize, required: bool) -> Result<String, AppError> {
    let t = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if required && t.is_empty() {
        return Err(bad(format!("{label} là bắt buộc.")));
    }
    if t.chars().count() > max || t.chars().any(char::is_control) {
        return Err(bad(format!("{label}: tối đa {max} ký tự.")));
    }
    Ok(t)
}

async fn voucher_view(
    c: &mut SqliteConnection,
    id: VoucherId,
) -> Result<VoucherBranchView, AppError> {
    let r = sqlx::query(
        "SELECT v.voucher_no, v.status, COALESCE(b.code, h.code) AS bcode, COALESCE(b.name, h.name) AS bname \
         FROM voucher v LEFT JOIN branch b ON b.id = v.branch_id \
         JOIN branch h ON h.is_head = 1 WHERE v.id = ?1",
    )
    .bind(id.blob())
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?
    .ok_or_else(|| AppError::not_found("chứng từ"))?;
    Ok(VoucherBranchView {
        voucher_id: id.as_uuid().to_string(),
        voucher_no: col(&r, "voucher_no")?,
        status: col(&r, "status")?,
        branch: col(&r, "bcode")?,
        branch_name: col(&r, "bname")?,
    })
}

async fn own_branches(
    c: &mut SqliteConnection,
    actor: &Actor,
) -> Result<Option<Vec<Vec<u8>>>, AppError> {
    if actor.is_data_admin {
        return Ok(None);
    }
    let all: Option<i64> = sqlx::query_scalar("SELECT all_branches FROM app_user WHERE id = ?1")
        .bind(actor.user_id.blob())
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?;
    if all != Some(0) {
        return Ok(None);
    }
    sqlx::query_scalar("SELECT branch_id FROM user_branch_access WHERE user_id = ?1")
        .bind(actor.user_id.blob())
        .fetch_all(&mut *c)
        .await
        .map(Some)
        .map_err(db)
}

async fn may_use(
    c: &mut SqliteConnection,
    actor: &Actor,
    code: Option<&str>,
) -> Result<(), AppError> {
    let Some(mine) = own_branches(c, actor).await? else {
        return Ok(());
    };
    let (id, code): (Vec<u8>, String) = sqlx::query_as(
        "SELECT id, code FROM branch WHERE CASE WHEN ?1 IS NULL THEN is_head = 1 ELSE code = ?1 COLLATE NOCASE END",
    )
    .bind(code.map(str::trim))
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    if mine.contains(&id) {
        return Ok(());
    }
    Err(crate::branch_guard::not_in(&code))
}

impl Db {
    pub async fn with_branch(&self, code: &str, children: bool) -> Result<Db, AppError> {
        let mut r = self.read().await?;
        let mut ids = subtree(&mut r, code).await?;
        if !children {
            ids = vec![id_of(&mut r, code).await?];
        }
        if ids.is_empty() {
            return Err(bad(format!("Không có chi nhánh mã {}.", code.trim())));
        }
        if !self.may_see(&id_of(&mut r, code).await?) {
            return Err(crate::branch_guard::not_in(&code.trim().to_uppercase()));
        }
        ids.retain(|id| self.may_see(id));
        let mut d = self.clone();
        d.scope = Some(BranchScope {
            code: code.trim().to_owned(),
            ids: Arc::new(ids),
        });
        Ok(d)
    }

    pub async fn with_branch_as(
        &self,
        actor: &Actor,
        code: &str,
        children: bool,
    ) -> Result<Db, AppError> {
        let mut d = self.with_branch(code, children).await?;
        let mut r = self.read().await?;
        may_use(&mut r, actor, Some(code)).await?;
        if let Some(mine) = own_branches(&mut r, actor).await?
            && let Some(s) = &mut d.scope
        {
            s.ids = Arc::new(s.ids.iter().filter(|b| mine.contains(b)).cloned().collect());
        }
        Ok(d)
    }

    pub fn branch_scope(&self) -> Option<&BranchScope> {
        self.scope.as_ref()
    }

    pub async fn list_branches(&self) -> Result<Vec<BranchView>, AppError> {
        let mut r = self.read().await?;
        let mut list = all(&mut r).await?;
        for b in &mut list {
            let id = uuid::Uuid::parse_str(&b.id).map_err(AppError::internal)?;
            b.member = self.may_see(id.as_bytes());
        }
        Ok(list)
    }

    pub async fn current_branch(&self, actor: &Actor) -> Result<BranchView, AppError> {
        let mut r = self.read().await?;
        let code: Option<(String,)> = sqlx::query_as(
            "SELECT b.code FROM user_branch u JOIN branch b ON b.id = u.branch_id WHERE u.user_id = ?1",
        )
        .bind(actor.user_id.blob())
        .fetch_optional(&mut *r)
        .await
        .map_err(db)?;
        let head: (String,) = sqlx::query_as("SELECT code FROM branch WHERE is_head = 1")
            .fetch_one(&mut *r)
            .await
            .map_err(db)?;
        let code = code.unwrap_or(head).0;
        by_code(&mut r, &code)
            .await?
            .ok_or_else(|| AppError::not_found("chi nhánh"))
    }

    pub async fn set_current_branch(
        &self,
        actor: &Actor,
        pick: &BranchPick,
    ) -> Result<BranchView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let b =
                if pick.branch.trim().is_empty() {
                    None
                } else {
                    Some(by_code(c, &pick.branch).await?.ok_or_else(|| {
                        bad(format!("Không có chi nhánh mã {}.", pick.branch.trim()))
                    })?)
                };
            if let Some(b) = b.as_ref().filter(|b| !b.active) {
                return Err(bad(format!("Chi nhánh {} đã ngừng theo dõi.", b.code)));
            }
            may_use(
                c,
                actor,
                b.as_ref().filter(|b| !b.is_head).map(|b| b.code.as_str()),
            )
            .await?;
            match b.filter(|b| !b.is_head) {
                None => {
                    sqlx::query("DELETE FROM user_branch WHERE user_id = ?1")
                        .bind(actor.user_id.blob())
                        .execute(&mut *c)
                        .await
                        .map_err(db)?;
                }
                Some(b) => {
                    let id = id_of(c, &b.code).await?;
                    sqlx::query(
                        "INSERT INTO user_branch (user_id, branch_id) VALUES (?1, ?2) \
                         ON CONFLICT (user_id) DO UPDATE SET branch_id = excluded.branch_id",
                    )
                    .bind(actor.user_id.blob())
                    .bind(id)
                    .execute(&mut *c)
                    .await
                    .map_err(db)?;
                }
            }
            Ok::<_, AppError>(())
        })?;
        self.current_branch(actor).await
    }
}

impl Db {
    pub(crate) async fn save_branch(
        &self,
        actor: &Actor,
        input: &BranchInput,
    ) -> Result<BranchView, AppError> {
        let code = input.code.trim().to_owned();
        if code.is_empty()
            || code.chars().count() > 20
            || code.chars().any(|c| c.is_whitespace() || c.is_control())
        {
            return Err(bad(
                "Mã chi nhánh không được để trống, không chứa khoảng trắng, tối đa 20 ký tự.",
            ));
        }
        let name = text("Tên chi nhánh", &input.name, 200, true)?;
        let tax = text("Mã số thuế", &input.tax_code, 20, false)?;
        let addr = text("Địa chỉ", &input.address, 300, false)?;
        let note = text("Ghi chú", &input.note, 500, false)?;
        in_tx!(self, |tx| {
            let c = tx.c();
            let same = by_code(c, &code).await?;
            let cur = match input.id.as_deref().filter(|s| !s.trim().is_empty()) {
                Some(id) => Some(
                    all(c)
                        .await?
                        .into_iter()
                        .find(|b| b.id == id.trim())
                        .ok_or_else(|| AppError::not_found("chi nhánh"))?,
                ),
                None => None,
            };
            if let Some(s) = &same
                && cur.as_ref().is_none_or(|c| c.id != s.id)
            {
                return Err(AppError::conflict(
                    "branch_exists",
                    format!("Mã chi nhánh {code} đã có."),
                ));
            }
            let head = cur.as_ref().is_some_and(|c| c.is_head);
            if head && !input.active {
                return Err(bad("Không ngừng theo dõi trụ sở chính."));
            }
            let parent: Option<Vec<u8>> = if head {
                None
            } else {
                let pcode = if input.parent.trim().is_empty() {
                    let h: (String,) = sqlx::query_as("SELECT code FROM branch WHERE is_head = 1")
                        .fetch_one(&mut *c)
                        .await
                        .map_err(db)?;
                    h.0
                } else {
                    input.parent.trim().to_owned()
                };
                if let Some(cur) = &cur
                    && subtree(c, &cur.code)
                        .await?
                        .contains(&id_of(c, &pcode).await?)
                {
                    return Err(bad(
                        "Chi nhánh cấp trên không được là chính nó hoặc một chi nhánh trực thuộc nó.",
                    ));
                }
                Some(id_of(c, &pcode).await?)
            };
            let id = match &cur {
                Some(b) => uuid::Uuid::parse_str(&b.id)
                    .map_err(AppError::internal)?
                    .as_bytes()
                    .to_vec(),
                None => uuid::Uuid::now_v7().as_bytes().to_vec(),
            };
            if cur.is_some() {
                sqlx::query(
                    "UPDATE branch SET code = ?2, name = ?3, parent_id = ?4, independent = ?5, tax_code = ?6, \
                     address = ?7, note = ?8, active = ?9 WHERE id = ?1",
                )
                .bind(&id)
                .bind(&code)
                .bind(&name)
                .bind(&parent)
                .bind(i64::from(input.independent))
                .bind(&tax)
                .bind(&addr)
                .bind(&note)
                .bind(i64::from(input.active))
                .execute(&mut *c)
                .await
                .map_err(db)?;
            } else {
                sqlx::query(
                    "INSERT INTO branch (id, code, name, parent_id, is_head, independent, tax_code, address, note, active) \
                     VALUES (?1, ?2, ?3, ?4, 0, ?5, ?6, ?7, ?8, ?9)",
                )
                .bind(&id)
                .bind(&code)
                .bind(&name)
                .bind(&parent)
                .bind(i64::from(input.independent))
                .bind(&tax)
                .bind(&addr)
                .bind(&note)
                .bind(i64::from(input.active))
                .execute(&mut *c)
                .await
                .map_err(db)?;
            }
            audit::append(
                c,
                &actor.username,
                if cur.is_some() {
                    "branch_updated"
                } else {
                    "branch_created"
                },
                &code,
                &name,
            )
            .await?;
            by_code(c, &code)
                .await?
                .ok_or_else(|| AppError::not_found("chi nhánh"))
        })
    }

    pub(crate) async fn delete_branch(&self, actor: &Actor, code: &str) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let b = by_code(c, code)
                .await?
                .ok_or_else(|| AppError::not_found("chi nhánh"))?;
            if b.is_head {
                return Err(bad("Không xóa trụ sở chính."));
            }
            if b.vouchers > 0 {
                return Err(AppError::conflict(
                    "branch_in_use",
                    format!(
                        "Chi nhánh {} đã có {} chứng từ; hãy ngừng theo dõi thay vì xóa.",
                        b.code, b.vouchers
                    ),
                ));
            }
            let id = id_of(c, &b.code).await?;
            let kids: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM branch WHERE parent_id = ?1")
                .bind(&id)
                .fetch_one(&mut *c)
                .await
                .map_err(db)?;
            if kids.0 > 0 {
                return Err(AppError::conflict(
                    "branch_in_use",
                    format!("Chi nhánh {} còn đơn vị trực thuộc.", b.code),
                ));
            }
            sqlx::query("DELETE FROM user_branch WHERE branch_id = ?1")
                .bind(&id)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            sqlx::query("DELETE FROM branch WHERE id = ?1")
                .bind(&id)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            audit::append(c, &actor.username, "branch_deleted", &b.code, &b.name).await?;
            Ok::<_, AppError>(())
        })
    }

    pub(crate) async fn voucher_branch(
        &self,
        _actor: &Actor,
        id: VoucherId,
    ) -> Result<VoucherBranchView, AppError> {
        let mut r = self.read().await?;
        voucher_view(&mut r, id).await
    }

    pub(crate) async fn voucher_branch_extra(
        &self,
        _actor: &Actor,
        id: VoucherId,
    ) -> Result<Vec<(Function, Action)>, AppError> {
        Ok(vec![(self.voucher_function(id).await?, Action::USE)])
    }

    pub(crate) async fn set_voucher_branch_extra(
        &self,
        _actor: &Actor,
        id: VoucherId,
        _pick: &BranchPick,
    ) -> Result<Vec<(Function, Action)>, AppError> {
        Ok(vec![(self.voucher_function(id).await?, Action::EDIT)])
    }

    pub(crate) async fn set_voucher_branch(
        &self,
        actor: &Actor,
        id: VoucherId,
        pick: &BranchPick,
    ) -> Result<VoucherBranchView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let (v, _, _) = crate::vouchers::load_voucher(c, id).await?;
            crate::cash_item::may_change(
                &v,
                actor,
                "voucher_posted",
                "Chứng từ đã ghi sổ; bỏ ghi sổ trước khi đổi chi nhánh.",
            )?;
            let cur = voucher_view(c, id).await?;
            may_use(c, actor, Some(&cur.branch)).await?;
            let b = if pick.branch.trim().is_empty() {
                None
            } else {
                let b = by_code(c, &pick.branch)
                    .await?
                    .ok_or_else(|| bad(format!("Không có chi nhánh mã {}.", pick.branch.trim())))?;
                if !b.active {
                    return Err(bad(format!("Chi nhánh {} đã ngừng theo dõi.", b.code)));
                }
                (!b.is_head).then_some(b)
            };
            may_use(c, actor, b.as_ref().map(|b| b.code.as_str())).await?;
            let bid = match &b {
                Some(b) => Some(id_of(c, &b.code).await?),
                None => None,
            };
            sqlx::query(
                "UPDATE voucher SET branch_id = ?2, version = version + 1 WHERE id = ?1 AND branch_id IS NOT ?2",
            )
                .bind(id.blob())
                .bind(&bid)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            let v = voucher_view(c, id).await?;
            audit::append(
                c,
                &actor.username,
                "voucher_branch_changed",
                &v.voucher_no,
                &format!("{} → {}", cur.branch, v.branch),
            )
            .await?;
            Ok::<_, AppError>(v)
        })
    }
}

vab_app::branch_ops!(impl_port);

impl Db {
    pub fn branch(&self) -> vab_app::service::BranchService<'_, Db> {
        vab_app::service::BranchService::new(self)
    }
}
