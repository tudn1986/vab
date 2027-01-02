use super::*;

async fn outputs_of(c: &mut SqliteConnection, card: &Card) -> Result<Vec<AssetOutput>, AppError> {
    let rows: Vec<(String, i64, String)> = sqlx::query_as(
        "SELECT month, units, note FROM asset_output WHERE asset_id = ?1 ORDER BY month",
    )
    .bind(card.id)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let posted: BTreeMap<String, i64> = sqlx::query_as::<_, (String, i64)>(
        "SELECT month, amount FROM asset_run WHERE asset_id = ?1",
    )
    .bind(card.id)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?
    .into_iter()
    .collect();
    let mut acc = card.before;
    let mut out = Vec::new();
    for (month, units, note) in rows {
        let hit = posted.get(&month);
        let amount = hit
            .copied()
            .unwrap_or_else(|| card.units_amount(acc, units));
        acc += amount;
        out.push(AssetOutput {
            month,
            units,
            amount,
            posted: hit.is_some(),
            note,
        });
    }
    Ok(out)
}

impl Db {
    pub(crate) async fn list_asset_output(
        &self,
        _actor: &Actor,
        id: i64,
    ) -> Result<Vec<AssetOutput>, AppError> {
        let mut r = self.read().await?;
        let card = card_by_id(&mut r, id).await?;
        outputs_of(&mut r, &card).await
    }

    pub(crate) async fn set_asset_output(
        &self,
        actor: &Actor,
        id: i64,
        input: &AssetOutputInput,
    ) -> Result<Vec<AssetOutput>, AppError> {
        let month = month_arg(&input.month)?;
        if input.units < 0 {
            return Err(bad("Sản lượng không được âm."));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let card = card_by_id(c, id).await?;
            if card.method != "units" {
                return Err(bad("Thẻ này không khấu hao theo sản lượng."));
            }
            if card.disposed_on.is_some() {
                return Err(AppError::conflict(
                    "asset_disposed",
                    "Thẻ đã thanh lý, không nhập sản lượng được.",
                ));
            }
            if month < card.first {
                return Err(bad(format!(
                    "Sản lượng chỉ nhập từ tháng {} (tháng bắt đầu khấu hao của thẻ).",
                    vn_month(card.first)
                )));
            }
            let posted: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM asset_run WHERE asset_id = ?1 AND month = ?2",
            )
            .bind(id)
            .bind(month.to_string())
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
            if posted > 0 {
                return Err(AppError::conflict(
                    "month_posted",
                    format!(
                        "Tháng {} đã chạy khấu hao. Hãy hủy tháng đó trước khi sửa sản lượng.",
                        vn_month(month)
                    ),
                ));
            }
            if input.units == 0 {
                sqlx::query("DELETE FROM asset_output WHERE asset_id = ?1 AND month = ?2")
                    .bind(id)
                    .bind(month.to_string())
                    .execute(&mut *c)
                    .await
                    .map_err(db)?;
            } else {
                sqlx::query(
                    "INSERT INTO asset_output (asset_id, month, units, note, created_by, created_at) \
                     VALUES (?1,?2,?3,?4,?5,?6) ON CONFLICT (asset_id, month) DO UPDATE SET \
                     units = excluded.units, note = excluded.note, created_by = excluded.created_by, \
                     created_at = excluded.created_at",
                )
                .bind(id)
                .bind(month.to_string())
                .bind(input.units)
                .bind(input.note.trim())
                .bind(&actor.username)
                .bind(t2s(now()))
                .execute(&mut *c)
                .await
                .map_err(db)?;
            }
            audit::append(
                c,
                &actor.username,
                "asset_output_set",
                &card.code,
                &format!("{} {}", month, input.units),
            )
            .await?;
            outputs_of(c, &card).await
        })
    }
}
