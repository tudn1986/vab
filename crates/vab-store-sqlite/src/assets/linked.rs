use super::*;

pub(super) fn deal_trade(
    card: &Card,
    input: &AssetDisposeInput,
    deal: &AssetDisposeDeal,
    kind: Kind,
) -> Result<TradeInput, AppError> {
    let what = if kind == Kind::Sale {
        "tiền thu"
    } else {
        "chi phí thanh lý"
    };
    if deal.amount <= 0 {
        return Err(bad(format!("Số tiền {what} phải lớn hơn 0.")));
    }
    if deal.partner.trim().is_empty() {
        return Err(bad(format!(
            "Phải chọn đối tượng cho {what} (khách hàng với tiền thu, nhà cung cấp với chi phí)."
        )));
    }
    let default_account = if kind == Kind::Sale { "711" } else { "811" };
    let account = deal
        .account
        .as_deref()
        .map(str::trim)
        .filter(|a| !a.is_empty())
        .unwrap_or(default_account);
    let memo = format!(
        "{} {} {}: {}",
        if kind == Kind::Sale {
            "Thu từ thanh lý, nhượng bán"
        } else {
            "Chi phí thanh lý"
        },
        card.code,
        card.name,
        input.reason.trim()
    );
    Ok(TradeInput {
        invoice: deal.invoice.clone(),
        settlement: if deal.settlement.trim().is_empty() {
            "credit".into()
        } else {
            deal.settlement.trim().to_owned()
        },
        memo: memo.clone(),
        ..TradeInput::new(
            input.date,
            deal.partner.trim().to_owned(),
            vec![TradeLine {
                cogs_account: None,
                vat_account: None,
                lot_no: String::new(),
                expiry: None,
                antidumping_duty: None,
                antidumping_account: None,
                unreasonable: None,
                discount: None,
                original: None,
                import_duty: None,
                excise_duty: None,
                env_duty: None,
                import_vat_code: None,
                import_vat_amount: None,
                dims: Default::default(),
                description: if deal.description.trim().is_empty() {
                    memo.clone()
                } else {
                    deal.description.trim().to_owned()
                },
                item: None,
                warehouse: None,
                qty: None,
                unit: None,
                unit_price: None,
                amount: deal.amount,
                vat_code: deal.vat_code.clone(),
                account: Some(account.to_owned()),
                vat_amount: None,
                non_deductible: None,
                mode: None,
                stock_account: None,
                seller: None,
                filled: Vec::new(),
            }],
        )
    })
}

pub(super) async fn disposal_of(
    c: &mut SqliteConnection,
    id: i64,
    card: &Card,
    remaining: i64,
) -> Result<Option<AssetDisposal>, AppError> {
    let Some(date) = card.disposed_on.clone() else {
        return Ok(None);
    };
    let write_off_voucher_no = match &card.disposal_voucher {
        Some(b) => sqlx::query_scalar("SELECT voucher_no FROM voucher WHERE id = ?1")
            .bind(b)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?,
        None => None,
    };
    let rows: Vec<(String, Vec<u8>)> =
        sqlx::query_as("SELECT role, voucher_id FROM asset_disposal_doc WHERE asset_id = ?1")
            .bind(id)
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
    let (mut sale, mut expense) = (None, None);
    for (role, b) in rows {
        let t = trade_view(c, VoucherId::from_uuid(uuid_of(&b)?)).await?;
        let doc = AssetDisposalDoc {
            voucher_id: t.voucher_id,
            voucher_no: t.voucher_no,
            partner: t.partner,
            invoice_no: t.invoice_no,
            net_amount: t.net_amount,
            vat_amount: t.vat_amount,
            settlement: t.settlement,
        };
        if role == "sale" {
            sale = Some(doc);
        } else {
            expense = Some(doc);
        }
    }
    let result = sale.as_ref().map_or(0, |d| d.net_amount)
        - remaining
        - expense.as_ref().map_or(0, |d| d.net_amount);
    Ok(Some(AssetDisposal {
        date,
        write_off_voucher_no,
        remaining_value: remaining,
        sale,
        expense,
        result,
    }))
}

pub(super) type UpgradeRow = (
    i64,
    String,
    String,
    i64,
    i64,
    i64,
    String,
    Option<String>,
    String,
    String,
    String,
);

pub(super) type LastUpgrade = (i64, String, i64, Option<Vec<u8>>, i64, i64);

pub(super) async fn guard_not_upgraded(c: &mut SqliteConnection, id: i64) -> Result<(), AppError> {
    let n: i64 = sqlx::query_scalar(
        "SELECT (SELECT COUNT(*) FROM asset_upgrade WHERE asset_id = ?1) \
         + (SELECT COUNT(*) FROM asset_revalue WHERE asset_id = ?1) \
         + (SELECT COUNT(*) FROM asset_output WHERE asset_id = ?1)",
    )
    .bind(id)
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    if n > 0 {
        return Err(AppError::conflict(
            "asset_upgraded",
            "Thẻ đã nâng cấp, đánh giá lại hoặc có sản lượng nhập, không lập lại hoặc xóa được. Hãy hủy các lần nâng cấp, đánh giá lại và xóa sản lượng trước.",
        ));
    }
    Ok(())
}
