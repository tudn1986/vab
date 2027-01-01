use crate::codec::*;
use crate::{Db, audit, db, in_tx};
use sqlx::SqliteConnection;
use std::collections::BTreeMap;
use vab_app::AppError;
use vab_app::catalog_ext::*;
use vab_app::stock::{StockItemView, WarehouseView};
use vab_domain::costing::CostMethod;
use vab_domain::permission::Actor;

mod invoices;
use invoices::{check_foreign_totals, invoice_currency, opening_invoices};

type Data = BTreeMap<String, String>;

fn bad(msg: impl Into<String>) -> AppError {
    AppError::bad_request("invalid_input", msg)
}

fn clean_code(s: &str, what: &str, max: usize) -> Result<String, AppError> {
    let t = s.trim();
    if t.is_empty()
        || t.chars().count() > max
        || t.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(bad(format!(
            "Mã {what} không hợp lệ: không được để trống, không chứa khoảng trắng, tối đa {max} ký tự."
        )));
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

fn clean_data(d: &Data) -> Result<Data, AppError> {
    if d.len() > 60 {
        return Err(bad("Tối đa 60 trường thông tin thêm."));
    }
    let mut out = Data::new();
    for (k, v) in d {
        let ok_key = !k.is_empty()
            && k.len() <= 40
            && k.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
        if !ok_key {
            return Err(bad(format!("Tên trường thông tin thêm không hợp lệ: {k}")));
        }
        let v = v.trim();
        if v.chars().count() > 2000 || v.chars().any(|c| c.is_control() && c != '\n') {
            return Err(bad(format!(
                "Trường {k}: tối đa 2000 ký tự, không có ký tự điều khiển."
            )));
        }
        if !v.is_empty() {
            out.insert(k.clone(), v.to_owned());
        }
    }
    Ok(out)
}

fn to_json(d: &Data) -> Result<String, AppError> {
    serde_json::to_string(d).map_err(|e| bad(e.to_string()))
}

fn from_json(s: &str) -> Data {
    serde_json::from_str(s).unwrap_or_default()
}

fn check_list(list: &str) -> Result<(), AppError> {
    if LIST_KINDS.iter().any(|(k, _)| *k == list) {
        Ok(())
    } else {
        Err(AppError::not_found("danh mục"))
    }
}

fn list_label(list: &str) -> &'static str {
    LIST_KINDS
        .iter()
        .find(|(k, _)| *k == list)
        .map(|(_, l)| *l)
        .unwrap_or("danh mục")
}

fn clean_date(label: &str, s: &str, required: bool) -> Result<String, AppError> {
    let t = s.trim();
    if t.is_empty() {
        return if required {
            Err(bad(format!("{label} là bắt buộc.")))
        } else {
            Ok(String::new())
        };
    }
    s2d(t).map_err(|_| bad(format!("{label} không hợp lệ (dạng YYYY-MM-DD): {t}")))?;
    Ok(t.to_owned())
}

fn row_list(r: &sqlx::sqlite::SqliteRow) -> Result<CatalogListRow, AppError> {
    Ok(CatalogListRow {
        list: col(r, "list")?,
        code: col(r, "code")?,
        name: col(r, "name")?,
        data: from_json(&col::<String>(r, "data")?),
        active: col::<i64>(r, "active")? != 0,
        updated_at: col(r, "updated_at")?,
    })
}

async fn load_list(
    c: &mut SqliteConnection,
    list: &str,
    code: &str,
) -> Result<CatalogListRow, AppError> {
    let r = sqlx::query(
        "SELECT list, code, name, data, active, updated_at FROM catalog_list WHERE list = ?1 AND lower(code) = lower(?2)",
    )
    .bind(list)
    .bind(code)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?
    .ok_or_else(|| AppError::not_found(list_label(list)))?;
    row_list(&r)
}

async fn load_ext(c: &mut SqliteConnection, kind: &str, key: &str) -> Result<ExtRow, AppError> {
    let r = sqlx::query(
        "SELECT kind, key, data, updated_at, updated_by FROM catalog_ext WHERE kind = ?1 AND key = ?2",
    )
    .bind(kind)
    .bind(key)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    Ok(match r {
        Some(r) => ExtRow {
            kind: col(&r, "kind")?,
            key: col(&r, "key")?,
            data: from_json(&col::<String>(&r, "data")?),
            updated_at: col(&r, "updated_at")?,
            updated_by: col(&r, "updated_by")?,
        },
        None => ExtRow {
            kind: kind.to_owned(),
            key: key.to_owned(),
            data: Data::new(),
            updated_at: String::new(),
            updated_by: String::new(),
        },
    })
}

async fn upsert_ext(
    c: &mut SqliteConnection,
    actor: &Actor,
    kind: &str,
    key: &str,
    data: &Data,
) -> Result<ExtRow, AppError> {
    sqlx::query(
        "INSERT INTO catalog_ext (kind, key, data, updated_at, updated_by) VALUES (?1,?2,?3,?4,?5) \
         ON CONFLICT (kind, key) DO UPDATE SET data = excluded.data, updated_at = excluded.updated_at, updated_by = excluded.updated_by",
    )
    .bind(kind)
    .bind(key)
    .bind(to_json(data)?)
    .bind(t2s(now()))
    .bind(&actor.username)
    .execute(&mut *c)
    .await
    .map_err(db)?;
    audit::append(
        c,
        &actor.username,
        "catalog_ext_saved",
        &format!("{kind}:{key}"),
        &format!("{} trường", data.len()),
    )
    .await?;
    load_ext(c, kind, key).await
}

async fn check_postable(c: &mut SqliteConnection, code: &str, what: &str) -> Result<(), AppError> {
    let n: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM account a WHERE a.code = ?1 AND a.active = 1 \
         AND NOT EXISTS (SELECT 1 FROM account k WHERE k.parent_id = a.id)",
    )
    .bind(code)
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    if n == 0 {
        return Err(bad(format!(
            "Tài khoản {what} {code} không dùng để hạch toán được (không tồn tại, ngừng theo dõi hoặc còn tài khoản con)."
        )));
    }
    Ok(())
}

async fn company(c: &mut SqliteConnection) -> Result<CompanyView, AppError> {
    let p =
        sqlx::query("SELECT name, tax_code, address, version FROM company_profile WHERE id = 1")
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
    let s = sqlx::query(
        "SELECT regime, rule_package, fy_start_month, books_start_date, functional_currency, foreign_enabled, vat_method, vat_period \
         FROM accounting_settings WHERE id = 1",
    )
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    Ok(CompanyView {
        name: col(&p, "name")?,
        tax_code: col(&p, "tax_code")?,
        address: col(&p, "address")?,
        regime: col(&s, "regime")?,
        rule_package: col(&s, "rule_package")?,
        fy_start_month: col(&s, "fy_start_month")?,
        books_start_date: col(&s, "books_start_date")?,
        functional_currency: col(&s, "functional_currency")?,
        foreign_enabled: col::<i64>(&s, "foreign_enabled")? != 0,
        vat_method: col(&s, "vat_method")?,
        vat_period: crate::appsettings::vat_period_today(c, &col::<String>(&s, "vat_period")?)
            .await?,
        extra: load_ext(c, "company", "1").await?.data,
        version: col(&p, "version")?,
    })
}

impl Db {
    pub(crate) async fn list_catalog(
        &self,
        _actor: &Actor,
        list: &str,
    ) -> Result<Vec<CatalogListRow>, AppError> {
        check_list(list)?;
        let mut r = self.read().await?;
        let rows = sqlx::query(
            "SELECT list, code, name, data, active, updated_at FROM catalog_list WHERE list = ?1 ORDER BY code COLLATE NOCASE",
        )
        .bind(list)
        .fetch_all(&mut *r)
        .await
        .map_err(db)?;
        rows.iter().map(row_list).collect()
    }

    pub(crate) async fn add_catalog(
        &self,
        actor: &Actor,
        list: &str,
        input: &CatalogListInput,
    ) -> Result<CatalogListRow, AppError> {
        check_list(list)?;
        let label = list_label(list);
        let code = clean_code(&input.code, label, 30)?;
        let name = clean_text("Tên", &input.name, 200, true)?;
        let data = clean_data(&input.data)?;
        let list = list.to_owned();
        in_tx!(self, |tx| {
            let c = tx.c();
            let dup: Option<(i64,)> = sqlx::query_as(
                "SELECT 1 FROM catalog_list WHERE list = ?1 AND lower(code) = lower(?2)",
            )
            .bind(&list)
            .bind(&code)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
            if dup.is_some() {
                return Err(AppError::conflict(
                    "code_exists",
                    format!("Mã {code} đã có trong danh mục {label}."),
                ));
            }
            sqlx::query(
                "INSERT INTO catalog_list (list, code, name, data, active, updated_at) VALUES (?1,?2,?3,?4,1,?5)",
            )
            .bind(&list)
            .bind(&code)
            .bind(&name)
            .bind(to_json(&data)?)
            .bind(t2s(now()))
            .execute(&mut *c)
            .await
            .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "catalog_item_added",
                &format!("{list}:{code}"),
                &name,
            )
            .await?;
            load_list(c, &list, &code).await
        })
    }

    pub(crate) async fn update_catalog(
        &self,
        actor: &Actor,
        list: &str,
        code: &str,
        input: &CatalogListUpdate,
    ) -> Result<CatalogListRow, AppError> {
        check_list(list)?;
        let name = clean_text("Tên", &input.name, 200, true)?;
        let data = clean_data(&input.data)?;
        let (list, code) = (list.to_owned(), code.to_owned());
        in_tx!(self, |tx| {
            let c = tx.c();
            let before = load_list(c, &list, &code).await?;
            sqlx::query(
                "UPDATE catalog_list SET name = ?3, data = ?4, active = ?5, updated_at = ?6 WHERE list = ?1 AND code = ?2",
            )
            .bind(&list)
            .bind(&before.code)
            .bind(&name)
            .bind(to_json(&data)?)
            .bind(i64::from(input.active))
            .bind(t2s(now()))
            .execute(&mut *c)
            .await
            .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "catalog_item_updated",
                &format!("{list}:{}", before.code),
                &format!("{} → {name}", before.name),
            )
            .await?;
            load_list(c, &list, &before.code).await
        })
    }

    pub(crate) async fn delete_catalog(
        &self,
        actor: &Actor,
        list: &str,
        code: &str,
    ) -> Result<(), AppError> {
        check_list(list)?;
        let (list, code) = (list.to_owned(), code.to_owned());
        in_tx!(self, |tx| {
            let c = tx.c();
            let before = load_list(c, &list, &code).await?;
            sqlx::query("DELETE FROM catalog_list WHERE list = ?1 AND code = ?2")
                .bind(&list)
                .bind(&before.code)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "catalog_item_deleted",
                &format!("{list}:{}", before.code),
                &before.name,
            )
            .await?;
            Ok::<(), AppError>(())
        })
    }

    pub(crate) async fn list_ext(
        &self,
        _actor: &Actor,
        kind: &str,
    ) -> Result<Vec<ExtRow>, AppError> {
        if !EXT_KINDS.contains(&kind) {
            return Err(AppError::not_found("loại thông tin"));
        }
        let mut r = self.read().await?;
        let rows = sqlx::query(
            "SELECT kind, key, data, updated_at, updated_by FROM catalog_ext WHERE kind = ?1 ORDER BY key",
        )
        .bind(kind)
        .fetch_all(&mut *r)
        .await
        .map_err(db)?;
        rows.iter()
            .map(|r| {
                Ok(ExtRow {
                    kind: col(r, "kind")?,
                    key: col(r, "key")?,
                    data: from_json(&col::<String>(r, "data")?),
                    updated_at: col(r, "updated_at")?,
                    updated_by: col(r, "updated_by")?,
                })
            })
            .collect()
    }

    pub(crate) async fn put_object_ext(
        &self,
        actor: &Actor,
        key: &str,
        input: &ExtInput,
    ) -> Result<ExtRow, AppError> {
        let data = clean_data(&input.data)?;
        let key = key.to_owned();
        in_tx!(self, |tx| {
            let c = tx.c();
            let code: Option<(String,)> =
                sqlx::query_as("SELECT code FROM accounting_object WHERE code = ?1")
                    .bind(&key)
                    .fetch_optional(&mut *c)
                    .await
                    .map_err(db)?;
            let Some((code,)) = code else {
                return Err(AppError::not_found("đối tượng"));
            };
            upsert_ext(c, actor, "object", &code, &data).await
        })
    }

    pub(crate) async fn put_account_ext(
        &self,
        actor: &Actor,
        key: &str,
        input: &ExtInput,
    ) -> Result<ExtRow, AppError> {
        let data = clean_data(&input.data)?;
        let key = key.to_owned();
        in_tx!(self, |tx| {
            let c = tx.c();
            let code: Option<(String,)> =
                sqlx::query_as("SELECT code FROM account WHERE code = ?1")
                    .bind(&key)
                    .fetch_optional(&mut *c)
                    .await
                    .map_err(db)?;
            let Some((code,)) = code else {
                return Err(AppError::not_found("tài khoản"));
            };
            upsert_ext(c, actor, "account", &code, &data).await
        })
    }

    pub(crate) async fn put_asset_ext(
        &self,
        actor: &Actor,
        key: &str,
        input: &ExtInput,
    ) -> Result<ExtRow, AppError> {
        let data = clean_data(&input.data)?;
        let key = key.to_owned();
        in_tx!(self, |tx| {
            let c = tx.c();
            let code: Option<(String,)> = sqlx::query_as("SELECT code FROM asset WHERE code = ?1")
                .bind(&key)
                .fetch_optional(&mut *c)
                .await
                .map_err(db)?;
            let Some((code,)) = code else {
                return Err(AppError::not_found("thẻ tài sản"));
            };
            upsert_ext(c, actor, "asset", &code, &data).await
        })
    }

    pub(crate) async fn put_stock_ext(
        &self,
        actor: &Actor,
        kind: &str,
        key: &str,
        input: &ExtInput,
    ) -> Result<ExtRow, AppError> {
        let table = match kind {
            "item" => "stock_item",
            "warehouse" => "warehouse",
            _ => return Err(AppError::not_found("loại thông tin")),
        };
        let data = clean_data(&input.data)?;
        let (kind, key) = (kind.to_owned(), key.to_owned());
        in_tx!(self, |tx| {
            let c = tx.c();
            let found: Option<(String,)> = sqlx::query_as(crate::sqlsafe::sql(&[
                "SELECT code FROM ",
                table,
                " WHERE code = ?1",
            ]))
            .bind(&key)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
            let Some((code,)) = found else {
                return Err(AppError::not_found(if kind == "item" {
                    "mặt hàng"
                } else {
                    "kho"
                }));
            };
            upsert_ext(c, actor, &kind, &code, &data).await
        })
    }

    pub(crate) async fn data_rev(&self, _actor: &Actor) -> Result<DataRev, AppError> {
        let mut r = self.read().await?;
        let rev: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(seq), 0) FROM audit_event")
            .fetch_one(&mut *r)
            .await
            .map_err(db)?;
        Ok(DataRev { rev })
    }

    pub(crate) async fn get_company(&self, _actor: &Actor) -> Result<CompanyView, AppError> {
        let mut r = self.read().await?;
        company(&mut r).await
    }

    pub(crate) async fn update_company(
        &self,
        actor: &Actor,
        input: &CompanyInput,
    ) -> Result<CompanyView, AppError> {
        let name = clean_text("Tên doanh nghiệp", &input.name, 300, true)?;
        let address = clean_text("Địa chỉ", &input.address, 500, false)?;
        let tax_code = input.tax_code.trim().to_owned();
        let ok_tax = tax_code.is_empty()
            || (tax_code.len() <= 14 && tax_code.chars().all(|c| c.is_ascii_digit() || c == '-'));
        if !ok_tax {
            return Err(bad(
                "Mã số thuế chỉ gồm chữ số và dấu -, tối đa 14 ký tự (10 số hoặc 10 số-3 số).",
            ));
        }
        let extra = clean_data(&input.extra)?;
        in_tx!(self, |tx| {
            let c = tx.c();
            let before = company(c).await?;
            if input.expected_version.is_some_and(|v| v != before.version) {
                return Err(AppError::conflict(
                    "version_conflict",
                    "Thông tin doanh nghiệp vừa được người khác sửa. Tải bản mới rồi sửa tiếp.",
                ));
            }
            sqlx::query(
                "UPDATE company_profile SET name = ?1, tax_code = ?2, address = ?3, version = version + 1 WHERE id = 1",
            )
            .bind(&name)
            .bind(&tax_code)
            .bind(&address)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "company_updated",
                &tax_code,
                &format!("{} → {name}", before.name),
            )
            .await?;
            upsert_ext(c, actor, "company", "1", &extra).await?;
            if let Some(on) = input.foreign_enabled
                && on != before.foreign_enabled
            {
                if !on {
                    let used: i64 = sqlx::query_scalar(
                            "SELECT (SELECT COUNT(*) FROM voucher_line WHERE fc_currency IS NOT NULL) + \
                             (SELECT COUNT(*) FROM ledger_line WHERE fc_currency IS NOT NULL)",
                        )
                        .fetch_one(&mut *c)
                        .await
                        .map_err(db)?;
                    if used > 0 {
                        return Err(AppError::conflict(
                            "foreign_in_use",
                            "Đã có chứng từ hoặc số dư ngoại tệ nên không tắt được tùy chọn có phát sinh ngoại tệ.",
                        ));
                    }
                }
                sqlx::query("UPDATE accounting_settings SET foreign_enabled = ?1 WHERE id = 1")
                    .bind(i64::from(on))
                    .execute(&mut *c)
                    .await
                    .map_err(db)?;
                audit::append(
                    c,
                    &actor.username,
                    "foreign_enabled_changed",
                    "accounting_settings",
                    if on { "bật" } else { "tắt" },
                )
                .await?;
            }
            company(c).await
        })
    }

    pub(crate) async fn list_number_rules(
        &self,
        _actor: &Actor,
    ) -> Result<Vec<NumberRuleView>, AppError> {
        let mut r = self.read().await?;
        let rules = sqlx::query(
            "SELECT id, code, name, pattern, reset, start_value, active FROM number_rule ORDER BY code",
        )
        .fetch_all(&mut *r)
        .await
        .map_err(db)?;
        let mut out = Vec::with_capacity(rules.len());
        for x in &rules {
            let id: Vec<u8> = col(x, "id")?;
            let uses = sqlx::query_as::<_, (String, String)>(
                "SELECT voucher_type, name FROM voucher_type_numbering WHERE rule_id = ?1 ORDER BY voucher_type",
            )
            .bind(&id)
            .fetch_all(&mut *r)
            .await
            .map_err(db)?;
            let counters = sqlx::query_as::<_, (String, i64)>(
                "SELECT bucket, next_value FROM number_counter WHERE rule_id = ?1 ORDER BY bucket",
            )
            .bind(&id)
            .fetch_all(&mut *r)
            .await
            .map_err(db)?;
            out.push(NumberRuleView {
                code: col(x, "code")?,
                name: col(x, "name")?,
                pattern: col(x, "pattern")?,
                reset: col(x, "reset")?,
                start_value: col(x, "start_value")?,
                active: col::<i64>(x, "active")? != 0,
                voucher_types: uses
                    .into_iter()
                    .map(|(voucher_type, name)| NumberRuleUse { voucher_type, name })
                    .collect(),
                counters: counters
                    .into_iter()
                    .map(|(bucket, next_value)| NumberRuleCounter { bucket, next_value })
                    .collect(),
            });
        }
        Ok(out)
    }

    pub(crate) async fn update_stock_item(
        &self,
        actor: &Actor,
        code: &str,
        input: &UpdateStockItemInput,
    ) -> Result<StockItemView, AppError> {
        let name = clean_text("Tên mặt hàng", &input.name, 300, true)?;
        let unit = clean_text("Đơn vị tính", &input.unit, 50, true)?;
        let method = CostMethod::parse(&input.method)?;
        let inv = input.inventory_account.trim().to_owned();
        let cogs = input.cogs_account.trim().to_owned();
        let code = code.to_owned();
        in_tx!(self, |tx| {
            let c = tx.c();
            let row =
                sqlx::query("SELECT id, method, unit, active FROM stock_item WHERE code = ?1")
                    .bind(&code)
                    .fetch_optional(&mut *c)
                    .await
                    .map_err(db)?
                    .ok_or_else(|| AppError::not_found("mặt hàng"))?;
            let id: Vec<u8> = col(&row, "id")?;
            let old_method: String = col(&row, "method")?;
            let old_unit: String = col(&row, "unit")?;
            let active = col::<i64>(&row, "active")? != 0;
            crate::stock::check_inventory_account(c, &inv).await?;
            check_postable(c, &cogs, "giá vốn").await?;
            let moves: i64 =
                sqlx::query_scalar("SELECT COUNT(*) FROM stock_move WHERE item_id = ?1")
                    .bind(&id)
                    .fetch_one(&mut *c)
                    .await
                    .map_err(db)?;
            if old_method != method.as_str() && moves > 0 {
                return Err(AppError::conflict(
                    "item_has_moves",
                    format!(
                        "Mặt hàng {code} đã có {moves} dòng sổ kho, không đổi được phương pháp tính giá. Tạo mã hàng mới nếu cần đổi."
                    ),
                ));
            }
            if old_unit != unit && moves > 0 {
                return Err(AppError::conflict(
                    "item_has_moves",
                    format!(
                        "Mặt hàng {code} đã có {moves} dòng sổ kho theo đơn vị tính {old_unit}, không đổi được đơn vị tính. Tạo mã hàng mới nếu cần đổi."
                    ),
                ));
            }
            sqlx::query(
                "UPDATE stock_item SET name = ?2, unit = ?3, method = ?4, inventory_account = ?5, cogs_account = ?6 WHERE id = ?1",
            )
            .bind(&id)
            .bind(&name)
            .bind(&unit)
            .bind(method.as_str())
            .bind(&inv)
            .bind(&cogs)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "stock_item_updated",
                &code,
                &format!("{name}; {unit}; {}; TK {inv}/{cogs}", method.as_str()),
            )
            .await?;
            Ok::<StockItemView, AppError>(StockItemView {
                code: code.clone(),
                name: name.clone(),
                unit: unit.clone(),
                method: method.as_str().into(),
                inventory_account: inv.clone(),
                last_receipt_account: None,
                has_moves: moves > 0,
                cogs_account: cogs.clone(),
                active,
            })
        })
    }

    pub(crate) async fn update_warehouse(
        &self,
        actor: &Actor,
        code: &str,
        input: &UpdateWarehouseInput,
    ) -> Result<WarehouseView, AppError> {
        let name = clean_text("Tên kho", &input.name, 200, true)?;
        let code = code.to_owned();
        in_tx!(self, |tx| {
            let c = tx.c();
            let row: Option<(String, i64)> =
                sqlx::query_as("SELECT name, active FROM warehouse WHERE code = ?1")
                    .bind(&code)
                    .fetch_optional(&mut *c)
                    .await
                    .map_err(db)?;
            let Some((old, active)) = row else {
                return Err(AppError::not_found("kho"));
            };
            sqlx::query("UPDATE warehouse SET name = ?2 WHERE code = ?1")
                .bind(&code)
                .bind(&name)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "warehouse_updated",
                &code,
                &format!("{old} → {name}"),
            )
            .await?;
            Ok::<WarehouseView, AppError>(WarehouseView {
                code: code.clone(),
                name: name.clone(),
                active: active != 0,
            })
        })
    }

    pub(crate) async fn list_opening_invoices(
        &self,
        _actor: &Actor,
    ) -> Result<Vec<OpeningInvoiceRow>, AppError> {
        let mut r = self.read().await?;
        opening_invoices(&mut r).await
    }

    pub(crate) async fn save_opening_invoices(
        &self,
        actor: &Actor,
        input: &OpeningInvoicesInput,
    ) -> Result<Vec<OpeningInvoiceRow>, AppError> {
        let account = input.account.trim().to_owned();
        if input.lines.len() > 5000 {
            return Err(bad("Tối đa 5000 hóa đơn mỗi lần lưu."));
        }
        let mut lines = Vec::with_capacity(input.lines.len());
        for (i, l) in input.lines.iter().enumerate() {
            let n = i + 1;
            let obj = l.object_code.trim().to_owned();
            if obj.is_empty() {
                return Err(bad(format!("Dòng {n}: chưa chọn đối tượng.")));
            }
            let no = clean_text(&format!("Dòng {n}: số hóa đơn"), &l.invoice_no, 50, true)?;
            let date = clean_date(&format!("Dòng {n}: ngày hóa đơn"), &l.invoice_date, true)?;
            let due = clean_date(&format!("Dòng {n}: hạn thanh toán"), &l.due_date, false)?;
            if !due.is_empty() && due < date {
                return Err(bad(format!("Dòng {n}: hạn thanh toán trước ngày hóa đơn.")));
            }
            let foreign = invoice_currency(n, l)?;
            if l.amount <= 0 {
                return Err(bad(format!("Dòng {n}: số còn nợ phải lớn hơn 0.")));
            }
            let note = clean_text(&format!("Dòng {n}: ghi chú"), &l.note, 500, false)?;
            lines.push((obj, no, date, due, l.amount, note, foreign));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let acc: Option<(Option<String>,)> =
                sqlx::query_as("SELECT object_kind FROM account WHERE code = ?1")
                    .bind(&account)
                    .fetch_optional(&mut *c)
                    .await
                    .map_err(db)?;
            match acc {
                None => return Err(bad(format!("Tài khoản {account} không có."))),
                Some((None,)) => {
                    return Err(bad(format!(
                        "Tài khoản {account} không theo dõi theo đối tượng, không nhập công nợ theo hóa đơn được."
                    )));
                }
                _ => {}
            }
            check_postable(c, &account, "công nợ").await?;
            let start = crate::load::settings(c).await?.books_start_date;
            crate::load::ensure_period_open(c, start).await?;
            let start = d2s(start);
            for (i, (obj, _, date, _, _, _, _)) in lines.iter().enumerate() {
                let found: Option<(i64,)> =
                    sqlx::query_as("SELECT 1 FROM accounting_object WHERE code = ?1")
                        .bind(obj)
                        .fetch_optional(&mut *c)
                        .await
                        .map_err(db)?;
                if found.is_none() {
                    return Err(bad(format!("Dòng {}: không có đối tượng {obj}.", i + 1)));
                }
                if *date > start {
                    return Err(bad(format!(
                        "Dòng {}: hóa đơn đầu kỳ phải có ngày không sau ngày bắt đầu sổ ({start}).",
                        i + 1
                    )));
                }
            }
            let owed_side = if account.starts_with('1') { "D" } else { "C" };
            check_foreign_totals(c, &account, &lines).await?;
            let dong: Vec<(String, i64)> = sqlx::query_as(
                "SELECT o.code, SUM(CASE l.side WHEN ?2 THEN l.amount ELSE 0 END) \
                 FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
                 JOIN accounting_object o ON o.id = l.object_id \
                 WHERE a.code = ?1 AND e.kind = 'opening' AND e.voided = 0 AND l.fc_currency IS NULL GROUP BY o.code",
            )
            .bind(&account)
            .bind(owed_side)
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
            let owed: std::collections::BTreeMap<String, i64> = dong.into_iter().collect();
            let mut sums: std::collections::BTreeMap<&str, i64> = std::collections::BTreeMap::new();
            for (obj, _, _, _, amount, _, foreign) in &lines {
                if foreign.is_none() {
                    *sums.entry(obj.as_str()).or_default() += amount;
                }
            }
            let over: Vec<String> = sums
                .iter()
                .filter_map(|(obj, total)| {
                    let have = owed.get(*obj).copied().unwrap_or(0);
                    (*total > have).then(|| format!("{obj}: hóa đơn {total}, số dư đầu kỳ {have}"))
                })
                .collect();
            if !over.is_empty() {
                let more = if over.len() > 5 {
                    format!(" và {} đối tượng khác", over.len() - 5)
                } else {
                    String::new()
                };
                return Err(bad(format!(
                    "Tổng hóa đơn đầu kỳ vượt số dư đầu kỳ trên TK {account}: {}{more}. Nhập số dư đầu kỳ của đối tượng trước, hoặc sửa số tiền hóa đơn.",
                    over.iter().take(5).cloned().collect::<Vec<_>>().join("; ")
                )));
            }
            let removed = sqlx::query("DELETE FROM opening_invoice WHERE account = ?1")
                .bind(&account)
                .execute(&mut *c)
                .await
                .map_err(db)?
                .rows_affected();
            for (obj, no, date, due, amount, note, foreign) in &lines {
                sqlx::query(
                    "INSERT INTO opening_invoice (account, object_code, invoice_no, invoice_date, due_date, amount, note, \
                     fc_currency, fc_original, fc_rate) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
                )
                .bind(&account)
                .bind(obj)
                .bind(no)
                .bind(date)
                .bind(due)
                .bind(amount)
                .bind(note)
                .bind(foreign.as_ref().map(|x| x.0.as_str()))
                .bind(foreign.as_ref().map(|x| x.1))
                .bind(foreign.as_ref().map(|x| x.2.as_str()))
                .execute(&mut *c)
                .await
                .map_err(db)?;
            }
            let total: i64 = lines.iter().map(|l| l.4).sum();
            audit::append(
                c,
                &actor.username,
                "opening_invoices_saved",
                &account,
                &format!(
                    "{} hóa đơn, tổng {total} (thay {removed} dòng cũ)",
                    lines.len()
                ),
            )
            .await?;
            opening_invoices(c).await
        })
    }
}

vab_app::catalog_ext_ops!(impl_port);

impl Db {
    pub fn catalog_ext(&self) -> vab_app::service::CatalogExtService<'_, Db> {
        vab_app::service::CatalogExtService::new(self)
    }
}
