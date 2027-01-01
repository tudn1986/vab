use super::*;

async fn route_view(c: &mut SqliteConnection, id: i64) -> Result<StageRouteView, AppError> {
    let r: (String, String, String, i64) =
        sqlx::query_as("SELECT code, name, note, active FROM stage_route WHERE id = ?1")
            .bind(id)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?
            .ok_or_else(|| AppError::not_found("quy trình sản xuất"))?;
    let steps = steps_of(c, id).await?;
    Ok(StageRouteView {
        id,
        code: r.0,
        name: r.1,
        note: r.2,
        active: r.3 != 0,
        last_month: last_run(c, id).await?.map(|x| x.1).unwrap_or_default(),
        steps: steps
            .into_iter()
            .map(|s| StageStepView {
                id: s.id,
                seq: s.seq,
                name: s.name,
                cost_object: s.cost_object,
                cost_object_name: s.cost_object_name,
                item: s.item,
                material_at: if s.along { "along" } else { "start" }.to_owned(),
            })
            .collect(),
    })
}

struct Checked {
    name: String,
    dim: Vec<u8>,
    item: String,
    material_at: &'static str,
}

async fn check(
    c: &mut SqliteConnection,
    i: &StageRouteInput,
    route: Option<i64>,
) -> Result<Vec<Checked>, AppError> {
    if i.name.trim().is_empty() || i.name.trim().chars().count() > 200 {
        return Err(bad("Tên quy trình phải có, tối đa 200 ký tự."));
    }
    if i.steps.len() < 2 || i.steps.len() > 30 {
        return Err(bad("Quy trình cần từ 2 đến 30 công đoạn."));
    }
    let mut out: Vec<Checked> = Vec::with_capacity(i.steps.len());
    for (k, s) in i.steps.iter().enumerate() {
        let n = k + 1;
        let name = s.name.trim();
        if name.is_empty() || name.chars().count() > 200 {
            return Err(bad(format!("Công đoạn {n}: nhập tên, tối đa 200 ký tự.")));
        }
        let dim: Option<(Vec<u8>, i64)> = sqlx::query_as(
            "SELECT id, active FROM dimension_value WHERE kind = 'cost_object' AND LOWER(code) = LOWER(?1)",
        )
        .bind(s.cost_object.trim())
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?;
        let Some((dim, 1)) = dim else {
            return Err(bad(format!(
                "Công đoạn {n}: chọn đối tượng tập hợp chi phí đang theo dõi trong danh mục."
            )));
        };
        if out.iter().any(|x| x.dim == dim) {
            return Err(bad(format!(
                "Công đoạn {n}: đối tượng {} đã dùng cho công đoạn trước.",
                s.cost_object.trim()
            )));
        }
        let taken: i64 = sqlx::query_scalar(
            "SELECT (SELECT COUNT(*) FROM stage_step WHERE dim_id = ?1 AND (?2 IS NULL OR route_id <> ?2)) + \
             (SELECT COUNT(*) FROM jobcost_run WHERE dim_id = ?1 AND status = 'posted')",
        )
        .bind(&dim)
        .bind(route)
        .fetch_one(&mut *c)
        .await
        .map_err(db)?;
        if taken > 0 {
            return Err(AppError::conflict(
                "stage_object_taken",
                format!(
                    "Công đoạn {n}: đối tượng {} đã thuộc quy trình khác hoặc đã tính giá thành theo đối tượng.",
                    s.cost_object.trim()
                ),
            ));
        }
        let item = s.item.trim();
        let code: Option<String> = if item.is_empty() {
            Some(String::new())
        } else {
            sqlx::query_scalar("SELECT code FROM stock_item WHERE LOWER(code) = LOWER(?1)")
                .bind(item)
                .fetch_optional(&mut *c)
                .await
                .map_err(db)?
        };
        out.push(Checked {
            name: name.to_owned(),
            dim,
            item: code.ok_or_else(|| bad(format!("Công đoạn {n}: không có mặt hàng {item}.")))?,
            material_at: match s.material_at.trim() {
                "" | "start" => "start",
                "along" => "along",
                m => {
                    return Err(bad(format!(
                        "Công đoạn {n}: cách bỏ vật liệu không hợp lệ: {m}"
                    )));
                }
            },
        });
    }
    Ok(out)
}

async fn insert_steps(
    c: &mut SqliteConnection,
    route: i64,
    steps: &[Checked],
) -> Result<(), AppError> {
    for (k, s) in steps.iter().enumerate() {
        sqlx::query(
            "INSERT INTO stage_step (route_id, seq, name, dim_id, item, material_at) VALUES (?1,?2,?3,?4,?5,?6)",
        )
        .bind(route)
        .bind(i64::try_from(k + 1).map_err(AppError::internal)?)
        .bind(&s.name)
        .bind(&s.dim)
        .bind(&s.item)
        .bind(s.material_at)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    }
    Ok(())
}

async fn has_runs(c: &mut SqliteConnection, route: i64) -> Result<bool, AppError> {
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM stage_run WHERE route_id = ?1")
        .bind(route)
        .fetch_one(&mut *c)
        .await
        .map_err(db)?;
    Ok(n > 0)
}

impl Db {
    pub(crate) async fn list_stage_routes(
        &self,
        _actor: &Actor,
    ) -> Result<Vec<StageRouteView>, AppError> {
        let mut c = self.read().await?;
        let ids: Vec<i64> =
            sqlx::query_scalar("SELECT id FROM stage_route ORDER BY active DESC, code")
                .fetch_all(&mut *c)
                .await
                .map_err(db)?;
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            out.push(route_view(&mut c, id).await?);
        }
        Ok(out)
    }

    pub(crate) async fn create_stage_route(
        &self,
        actor: &Actor,
        input: &StageRouteInput,
    ) -> Result<StageRouteView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let code = input.code.trim();
            if code.is_empty() || code.chars().count() > 20 || code.chars().any(char::is_whitespace)
            {
                return Err(bad(
                    "Mã quy trình phải có, tối đa 20 ký tự, không có khoảng trắng.",
                ));
            }
            let steps = check(c, input, None).await?;
            let taken: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM stage_route WHERE code = ?1")
                .bind(code)
                .fetch_one(&mut *c)
                .await
                .map_err(db)?;
            if taken > 0 {
                return Err(AppError::conflict(
                    "duplicate_code",
                    format!("Đã có quy trình {code}."),
                ));
            }
            let id = sqlx::query(
                "INSERT INTO stage_route (code, name, note, active, created_by, created_at) VALUES (?1,?2,?3,?4,?5,?6)",
            )
            .bind(code)
            .bind(input.name.trim())
            .bind(input.note.trim())
            .bind(i64::from(input.active))
            .bind(&actor.username)
            .bind(t2s(now()))
            .execute(&mut *c)
            .await
            .map_err(db)?
            .last_insert_rowid();
            insert_steps(c, id, &steps).await?;
            audit::append(c, &actor.username, "stage_route_created", code, "").await?;
            route_view(c, id).await
        })
    }

    pub(crate) async fn update_stage_route(
        &self,
        actor: &Actor,
        id: i64,
        input: &StageRouteInput,
    ) -> Result<StageRouteView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let old = route_view(c, id).await?;
            let steps = check(c, input, Some(id)).await?;
            if has_runs(c, id).await? {
                let cur = steps_of(c, id).await?;
                let same =
                    cur.len() == steps.len() && cur.iter().zip(&steps).all(|(a, b)| a.dim == b.dim);
                if !same {
                    return Err(AppError::conflict(
                        "stage_route_in_use",
                        "Quy trình đã tính giá thành nên không đổi được số công đoạn, thứ tự và đối tượng tập hợp chi phí. Hãy lập quy trình mới.",
                    ));
                }
                for (a, b) in cur.iter().zip(&steps) {
                    sqlx::query("UPDATE stage_step SET name = ?2, item = ?3, material_at = ?4 WHERE id = ?1")
                        .bind(a.id)
                        .bind(&b.name)
                        .bind(&b.item)
                        .bind(b.material_at)
                        .execute(&mut *c)
                        .await
                        .map_err(db)?;
                }
            } else {
                sqlx::query("DELETE FROM stage_step WHERE route_id = ?1")
                    .bind(id)
                    .execute(&mut *c)
                    .await
                    .map_err(db)?;
                insert_steps(c, id, &steps).await?;
            }
            sqlx::query("UPDATE stage_route SET name = ?2, note = ?3, active = ?4 WHERE id = ?1")
                .bind(id)
                .bind(input.name.trim())
                .bind(input.note.trim())
                .bind(i64::from(input.active))
                .execute(&mut *c)
                .await
                .map_err(db)?;
            audit::append(c, &actor.username, "stage_route_updated", &old.code, "").await?;
            route_view(c, id).await
        })
    }

    pub(crate) async fn delete_stage_route(&self, actor: &Actor, id: i64) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let old = route_view(c, id).await?;
            if has_runs(c, id).await? {
                return Err(AppError::conflict(
                    "stage_route_in_use",
                    "Quy trình đã tính giá thành nên không xóa được. Bỏ dấu Đang theo dõi nếu không dùng nữa.",
                ));
            }
            for sql in [
                "DELETE FROM stage_step WHERE route_id = ?1",
                "DELETE FROM stage_route WHERE id = ?1",
            ] {
                sqlx::query(sql)
                    .bind(id)
                    .execute(&mut *c)
                    .await
                    .map_err(db)?;
            }
            audit::append(c, &actor.username, "stage_route_deleted", &old.code, "").await?;
            Ok(())
        })
    }
}
