use super::*;

async fn ensure_empty(
    c: &mut SqliteConnection,
    item: Option<&str>,
    warehouse: Option<&str>,
) -> Result<(), AppError> {
    let rows: Vec<(String, String, String, String)> = sqlx::query_as(
        "SELECT i.code, w.code, m.kind, m.qty FROM stock_move m JOIN stock_item i ON i.id = m.item_id \
         JOIN warehouse w ON w.id = m.warehouse_id WHERE (?1 IS NULL OR i.code = ?1) AND (?2 IS NULL OR w.code = ?2)",
    )
    .bind(item)
    .bind(warehouse)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut left: BTreeMap<String, Decimal> = BTreeMap::new();
    for (i, w, kind, qty) in rows {
        let q = Decimal::from_str(&qty).map_err(AppError::internal)?;
        let place = if item.is_some() {
            format!("kho {w}")
        } else {
            i
        };
        *left.entry(place).or_default() += if is_outflow(&kind) { -q } else { q };
    }
    left.retain(|_, q| !q.is_zero());
    if left.is_empty() {
        return Ok(());
    }
    let mut shown: Vec<String> = left
        .iter()
        .take(5)
        .map(|(k, q)| format!("{k}: {}", q.normalize()))
        .collect();
    if left.len() > shown.len() {
        shown.push("…".into());
    }
    let shown = shown.join("; ");
    let msg = match (item, warehouse) {
        (Some(i), _) => format!(
            "Mặt hàng {i} còn tồn ({shown}). Ngừng theo dõi thì không xuất được số này nữa: hãy xuất hết, hoặc gộp sang mã khác, rồi ngừng."
        ),
        (_, w) => format!(
            "Kho {} còn hàng ({shown}). Hãy chuyển hoặc xuất hết hàng của kho này rồi ngừng theo dõi.",
            w.unwrap_or_default()
        ),
    };
    Err(AppError::conflict("has_dependents", msg))
}

impl Db {
    pub(crate) async fn add_warehouse(
        &self,
        actor: &Actor,
        input: &NewWarehouseInput,
    ) -> Result<WarehouseView, AppError> {
        let code = clean_code(&input.code, "kho")?;
        let name = input.name.trim().to_owned();
        if name.is_empty() {
            return Err(bad("Tên kho không được để trống."));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let dup: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM warehouse WHERE code = ?1")
                .bind(&code)
                .fetch_one(&mut *c)
                .await
                .map_err(db)?;
            if dup > 0 {
                return Err(AppError::conflict(
                    "code_exists",
                    format!("Mã kho {code} đã có."),
                ));
            }
            sqlx::query("INSERT INTO warehouse (id, code, name) VALUES (?1, ?2, ?3)")
                .bind(new_id())
                .bind(&code)
                .bind(&name)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            audit::append(c, &actor.username, "warehouse_added", &code, &name).await?;
            Ok::<WarehouseView, AppError>(WarehouseView {
                code: code.clone(),
                name: name.clone(),
                active: true,
            })
        })
    }

    pub(crate) async fn list_warehouses(
        &self,
        _actor: &Actor,
    ) -> Result<Vec<WarehouseView>, AppError> {
        let mut r = self.read().await?;
        let rows = sqlx::query("SELECT code, name, active FROM warehouse ORDER BY code")
            .fetch_all(&mut *r)
            .await
            .map_err(db)?;
        rows.iter()
            .map(|x| {
                Ok(WarehouseView {
                    code: col(x, "code")?,
                    name: col(x, "name")?,
                    active: col::<i64>(x, "active")? == 1,
                })
            })
            .collect()
    }

    pub(crate) async fn add_stock_item(
        &self,
        actor: &Actor,
        input: &NewStockItemInput,
    ) -> Result<StockItemView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            add_item_in_tx(c, actor, input).await
        })
    }

    pub(crate) async fn stock_items_import(
        &self,
        actor: &Actor,
        items: &[NewStockItemInput],
    ) -> Result<usize, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            for it in items {
                add_item_in_tx(c, actor, it).await?;
            }
            Ok::<usize, AppError>(items.len())
        })
    }

    pub(crate) async fn stock_openings_import(
        &self,
        actor: &Actor,
        rows: &[StockOpeningInput],
    ) -> Result<usize, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            for r in rows {
                opening_in_tx(c, actor, r).await?;
            }
            Ok::<usize, AppError>(rows.len())
        })
    }

    pub(crate) async fn set_warehouse_active(
        &self,
        actor: &Actor,
        code: &str,
        active: bool,
    ) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            if !active {
                ensure_empty(c, None, Some(code)).await?;
            }
            let r = sqlx::query("UPDATE warehouse SET active = ?2 WHERE code = ?1")
                .bind(code)
                .bind(i64::from(active))
                .execute(&mut *c)
                .await
                .map_err(db)?;
            if r.rows_affected() == 0 {
                return Err(AppError::not_found("kho"));
            }
            audit::append(
                c,
                &actor.username,
                if active {
                    "warehouse_activated"
                } else {
                    "warehouse_deactivated"
                },
                code,
                "",
            )
            .await?;
            Ok::<(), AppError>(())
        })
    }

    pub(crate) async fn set_stock_item_active(
        &self,
        actor: &Actor,
        code: &str,
        active: bool,
    ) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            if !active {
                ensure_empty(c, Some(code), None).await?;
            }
            let r = sqlx::query("UPDATE stock_item SET active = ?2 WHERE code = ?1")
                .bind(code)
                .bind(i64::from(active))
                .execute(&mut *c)
                .await
                .map_err(db)?;
            if r.rows_affected() == 0 {
                return Err(AppError::not_found("mặt hàng"));
            }
            audit::append(
                c,
                &actor.username,
                if active {
                    "stock_item_activated"
                } else {
                    "stock_item_deactivated"
                },
                code,
                "",
            )
            .await?;
            Ok::<(), AppError>(())
        })
    }

    pub(crate) async fn list_stock_items(
        &self,
        _actor: &Actor,
    ) -> Result<Vec<StockItemView>, AppError> {
        let mut r = self.read().await?;
        let rows = sqlx::query(
            "SELECT code, name, unit, method, inventory_account, cogs_account, active, \
             (SELECT m.inventory_account FROM stock_move m WHERE m.item_id = stock_item.id AND m.kind = 'receipt' ORDER BY m.id DESC LIMIT 1) AS last_receipt_account, \
             EXISTS (SELECT 1 FROM stock_move m WHERE m.item_id = stock_item.id) AS has_moves \
             FROM stock_item ORDER BY code",
        )
        .fetch_all(&mut *r)
        .await
        .map_err(db)?;
        rows.iter()
            .map(|x| {
                Ok(StockItemView {
                    code: col(x, "code")?,
                    name: col(x, "name")?,
                    unit: col(x, "unit")?,
                    method: col(x, "method")?,
                    inventory_account: col(x, "inventory_account")?,
                    last_receipt_account: col(x, "last_receipt_account")?,
                    has_moves: col::<i64>(x, "has_moves")? != 0,
                    cogs_account: col(x, "cogs_account")?,
                    active: col::<i64>(x, "active")? == 1,
                })
            })
            .collect()
    }
}
