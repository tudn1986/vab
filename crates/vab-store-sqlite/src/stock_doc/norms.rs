use super::*;

async fn norm_of(c: &mut SqliteConnection, product: &str) -> Result<NormView, AppError> {
    let r: (Vec<u8>, String, String, String) =
        sqlx::query_as("SELECT id, code, name, unit FROM stock_item WHERE code = ?1")
            .bind(product)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?
            .ok_or_else(|| AppError::not_found("mặt hàng"))?;
    let rows: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT i.code, n.qty, n.note FROM item_norm n JOIN stock_item i ON i.id = n.component_id WHERE n.product_id = ?1 ORDER BY i.code",
    )
    .bind(&r.0)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    Ok(NormView {
        product: r.1,
        product_name: r.2,
        unit: r.3,
        lines: rows
            .into_iter()
            .map(|(component, qty, note)| NormLine {
                component,
                qty,
                note,
            })
            .collect(),
    })
}

impl Db {
    pub(crate) async fn item_norms(&self, _actor: &Actor) -> Result<Vec<NormView>, AppError> {
        let mut c = self.read().await?;
        let codes: Vec<String> = sqlx::query_scalar(
            "SELECT DISTINCT i.code FROM item_norm n JOIN stock_item i ON i.id = n.product_id ORDER BY i.code",
        )
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        let mut out = Vec::with_capacity(codes.len());
        for k in codes {
            out.push(norm_of(&mut c, &k).await?);
        }
        Ok(out)
    }

    pub(crate) async fn set_item_norm(
        &self,
        actor: &Actor,
        product: &str,
        input: &NormInput,
    ) -> Result<NormView, AppError> {
        if input.lines.len() > 300 {
            return Err(bad("Một định mức có tối đa 300 nguyên vật liệu."));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let p = item_by_code(c, product).await?;
            sqlx::query("DELETE FROM item_norm WHERE product_id = ?1")
                .bind(&p.id)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            let mut seen = std::collections::BTreeSet::new();
            for (i, l) in input.lines.iter().enumerate() {
                let n = i + 1;
                let m = item_by_code(c, &l.component).await.map_err(|_| {
                    bad(format!(
                        "Dòng {n}: mặt hàng {} không có hoặc đã ngừng theo dõi.",
                        l.component
                    ))
                })?;
                if m.id == p.id {
                    return Err(bad(format!(
                        "Dòng {n}: thành phẩm không thể là nguyên vật liệu của chính nó."
                    )));
                }
                if !seen.insert(m.code.clone()) {
                    return Err(bad(format!("Dòng {n}: {} khai hai lần.", m.code)));
                }
                let q = Decimal::from_str(l.qty.trim())
                    .ok()
                    .filter(|q| *q > Decimal::ZERO && q.scale() <= 8)
                    .ok_or_else(|| {
                        bad(format!(
                            "Dòng {n}: định mức phải lớn hơn 0 và có tối đa 8 chữ số thập phân."
                        ))
                    })?;
                sqlx::query(
                    "INSERT INTO item_norm (product_id, component_id, qty, note) VALUES (?1,?2,?3,?4)",
                )
                .bind(&p.id)
                .bind(&m.id)
                .bind(q.normalize().to_string())
                .bind(text(&l.note, "Ghi chú", 300)?)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            }
            audit::append(
                c,
                &actor.username,
                "item_norm_updated",
                &p.code,
                &input.lines.len().to_string(),
            )
            .await?;
            norm_of(c, &p.code).await
        })
    }
}
