use super::*;

fn role_name(role: &str) -> &'static str {
    match role {
        "customer" => "Khách hàng",
        "supplier" => "Nhà cung cấp",
        "employee" => "Nhân viên",
        _ => "Đơn vị nội bộ",
    }
}

pub(crate) async fn partner_by_code(
    c: &mut SqliteConnection,
    code: &str,
    role: &str,
) -> Result<Partner, AppError> {
    let r = sqlx::query(
        "SELECT o.id, o.name, o.tax_code, o.address, \
         (EXISTS (SELECT 1 FROM object_role r WHERE r.object_id = o.id AND r.role = ?2 AND r.active = 1) \
          OR (o.kind = ?2 AND NOT EXISTS (SELECT 1 FROM object_role r WHERE r.object_id = o.id))) AS has_role \
         FROM accounting_object o WHERE o.code = ?1 AND o.active = 1",
    )
    .bind(code.trim())
    .bind(role)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?
    .ok_or_else(|| AppError::not_found("đối tượng"))?;
    let has_role: i64 = col(&r, "has_role")?;
    if has_role == 0 {
        return Err(AppError::conflict(
            "object_role_missing",
            format!(
                "Đối tượng {} chưa có vai trò {}. Thêm vai trò ở Danh mục đối tượng.",
                code.trim(),
                role_name(role)
            ),
        ));
    }
    let b: Vec<u8> = col(&r, "id")?;
    Ok(Partner {
        id: ObjectId::from_uuid(uuid_of(&b)?),
        name: col(&r, "name")?,
        tax_code: col(&r, "tax_code")?,
        address: col(&r, "address")?,
    })
}
