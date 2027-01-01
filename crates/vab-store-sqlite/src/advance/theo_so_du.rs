use super::*;

pub(super) async fn guard_by_balance(
    c: &mut SqliteConnection,
    id: VoucherId,
    label: &str,
) -> Result<(), AppError> {
    let rows = sqlx::query(
        "SELECT DISTINCT s.employee_id, s.advance_account, s.settle_date, v.voucher_no FROM ledger_entry e \
         JOIN ledger_line l ON l.entry_id = e.id JOIN account a ON a.id = l.account_id \
         JOIN advance_settlement s ON s.employee_id = l.object_id AND s.advance_account = a.code AND s.settle_date >= e.posting_date \
         JOIN voucher v ON v.id = s.voucher_id \
         WHERE e.voucher_id = ?1 AND e.voided = 0 AND e.kind <> 'reversal' AND a.code LIKE '141%' AND l.side = 'D' AND l.fc_currency IS NULL \
         AND s.applied > 0 AND NOT EXISTS (SELECT 1 FROM advance_settlement_item i WHERE i.settlement_id = s.id) \
         ORDER BY s.settle_date, v.voucher_no",
    )
    .bind(id.blob())
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let own = id.as_uuid().to_string();
    for r in &rows {
        let employee = get_object_id(r, "employee_id")?;
        let account: String = col(r, "advance_account")?;
        let date = s2d(&col::<String>(r, "settle_date")?)?;
        let no: String = col(r, "voucher_no")?;
        let all = sources(c, Some(employee), Some(date), None).await?;
        let list: &[Source] = all
            .get(&(employee.blob(), account))
            .map_or(&[], Vec::as_slice);
        let used: i64 = list.iter().map(|s| s.returned).sum();
        let others: i64 = list
            .iter()
            .filter(|s| s.source_ref != own)
            .map(|s| s.amount - s.settled)
            .sum();
        if used > others {
            return Err(AppError::conflict(
                "advance_settled",
                format!(
                    "Tạm ứng {label} đã được quyết toán theo số dư trên chứng từ {no}: bỏ chứng từ này thì tạm ứng đến ngày {} thiếu {} đồng so với số đã quyết toán, đã hoàn. Hãy bỏ quyết toán {no} trước (Tổng hợp › Quyết toán tạm ứng), sửa chứng từ tạm ứng rồi quyết toán lại.",
                    d2s(date),
                    used - others
                ),
            ));
        }
    }
    Ok(())
}
