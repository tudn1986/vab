use super::*;
use vab_domain::tax::TaxWarning;

impl Db {
    pub(crate) async fn partner_offset(
        &self,
        actor: &Actor,
        input: &OffsetInput,
        request_id: Option<&str>,
    ) -> Result<crate::VoucherView, AppError> {
        let currency = input
            .currency
            .as_deref()
            .map(|s| s.trim().to_uppercase())
            .filter(|s| !s.is_empty() && s != "VND");
        let original =
            match &currency {
                Some(code) => Some(input.original.filter(|o| *o > 0).ok_or_else(|| {
                    bad(format!("Bù trừ bằng {code} cần số nguyên tệ lớn hơn 0."))
                })?),
                None => {
                    if input.original.is_some() {
                        return Err(bad("Đã nhập số nguyên tệ: chọn loại tiền bù trừ."));
                    }
                    if input.amount <= 0 {
                        return Err(bad("Số tiền bù trừ phải lớn hơn 0."));
                    }
                    None
                }
            };
        in_tx!(self, |tx| {
            let c = tx.c();
            let cust = partner_by_code(c, &input.customer, "customer").await?;
            let supp = partner_by_code(c, &input.supplier, "supplier").await?;
            let reason = input.three_party_reason.trim();
            let same = same_entity(&cust.tax_code, &supp.tax_code);
            if same == Some(false) && reason.is_empty() {
                return Err(AppError::bad_request(
                    "reason_required",
                    format!(
                        "{} (MST {}) và {} (MST {}) không cùng mã số thuế. Kiểm tra lại hai đối tượng; nếu cấn trừ ba bên thì nhập số biên bản hoặc lý do rồi ghi lại.",
                        cust.name,
                        cust.tax_code.trim(),
                        supp.name,
                        supp.tax_code.trim()
                    ),
                ));
            }
            let ar = settle_pick(
                c,
                Kind::Sale,
                "credit",
                input.receivable_account.as_deref(),
                None,
            )
            .await?;
            let ap = settle_pick(
                c,
                Kind::Purchase,
                "credit",
                input.payable_account.as_deref(),
                None,
            )
            .await?;
            if !ar.starts_with("131") || !ap.starts_with("331") {
                return Err(bad("Bù trừ công nợ chỉ dùng tài khoản thuộc 331 và 131."));
            }
            if let (Some(code), Some(original)) = (&currency, original) {
                let receivable = fc_balance(c, &ar, &input.customer, code, input.date).await?;
                let payable = -fc_balance(c, &ap, &input.supplier, code, input.date).await?;
                if original > receivable || original > payable {
                    return Err(AppError::conflict(
                        "offset_exceeds_balance",
                        format!(
                            "Số bù trừ {original} {code} (đơn vị nhỏ nhất) vượt số dư: phải thu {receivable}, phải trả {payable}."
                        ),
                    ));
                }
            } else {
                let receivable = balance(c, &ar, &input.customer, input.date).await?;
                let payable = -balance(c, &ap, &input.supplier, input.date).await?;
                if input.amount > receivable || input.amount > payable {
                    return Err(AppError::conflict(
                        "offset_exceeds_balance",
                        format!(
                            "Số bù trừ {} vượt số dư: phải thu {receivable}, phải trả {payable}.",
                            input.amount
                        ),
                    ));
                }
            }
            let line = VoucherLineInput {
                debit_code: Some(ap),
                credit_code: Some(ar),
                amount: currency.is_none().then_some(input.amount),
                original,
                debit_object: Some(supp.id),
                credit_object: Some(cust.id),
                memo: input.memo.clone(),
                ..Default::default()
            };
            let memo = if input.memo.trim().is_empty() {
                format!("Bù trừ công nợ {} và {}", cust.name, supp.name)
            } else {
                input.memo.clone()
            };
            let mut vinput = pks(input.date, memo, vec![line]);
            if currency.is_some() {
                vinput.currency = currency.clone();
                vinput.exchange_rate = input.exchange_rate.clone();
            }
            let saved = save_in_tx(c, actor, None, &vinput, request_id).await?;
            if saved.voucher.status == VoucherStatus::Posted {
                return Ok(saved);
            }
            let mut v = act_in_tx(
                c,
                actor,
                saved.voucher.id,
                WorkflowAction::SelfPost,
                "",
                None,
            )
            .await?;
            audit::append(
                c,
                &actor.username,
                "partner_offset",
                &input.customer,
                &input.supplier,
            )
            .await?;
            match same {
                Some(false) => {
                    audit::append(
                        c,
                        &actor.username,
                        "partner_offset_other_tax_code",
                        &format!("{}/{}", input.customer.trim(), input.supplier.trim()),
                        &format!(
                            "{}: MST {} và {}, số {}, lý do: {reason}",
                            v.voucher.voucher_no,
                            cust.tax_code.trim(),
                            supp.tax_code.trim(),
                            match (&currency, original) {
                                (Some(code), Some(o)) => format!("{o} {code}"),
                                _ => input.amount.to_string(),
                            }
                        ),
                    )
                    .await?;
                }
                None => v.warnings.push(TaxWarning {
                    code: "offset_tax_code_unknown",
                    message: format!(
                        "Chưa đủ mã số thuế của {} và {} để kiểm hai mã có cùng một pháp nhân. Kiểm tra lại, hoặc bổ sung mã số thuế ở danh mục đối tượng.",
                        cust.name, supp.name
                    ),
                }),
                Some(true) => {}
            }
            Ok::<crate::VoucherView, AppError>(v)
        })
    }
}

fn same_entity(a: &str, b: &str) -> Option<bool> {
    let key = |s: &str| {
        let digits: String = s.chars().filter(char::is_ascii_digit).collect();
        match digits.len() {
            0 => None,
            13 => Some(digits[..10].to_owned()),
            _ => Some(digits),
        }
    };
    Some(key(a)? == key(b)?)
}

async fn balance(
    c: &mut SqliteConnection,
    account: &str,
    partner: &str,
    date: Date,
) -> Result<i64, AppError> {
    sqlx::query_scalar(
        "SELECT COALESCE(SUM(CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END), 0) \
         FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
         JOIN accounting_object o ON o.id = l.object_id \
         WHERE a.code = ?1 AND o.code = ?2 AND e.voided = 0 AND e.posting_date <= ?3",
    )
    .bind(account)
    .bind(partner.trim())
    .bind(d2s(date))
    .fetch_one(&mut *c)
    .await
    .map_err(db)
}

async fn fc_balance(
    c: &mut SqliteConnection,
    account: &str,
    partner: &str,
    currency: &str,
    date: Date,
) -> Result<i64, AppError> {
    sqlx::query_scalar(
        "SELECT COALESCE(SUM(CASE l.side WHEN 'D' THEN l.fc_original ELSE -l.fc_original END), 0) \
         FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
         JOIN accounting_object o ON o.id = l.object_id \
         WHERE a.code = ?1 AND o.code = ?2 AND l.fc_currency = ?3 AND e.voided = 0 AND e.posting_date <= ?4",
    )
    .bind(account)
    .bind(partner.trim())
    .bind(currency)
    .bind(d2s(date))
    .fetch_one(&mut *c)
    .await
    .map_err(db)
}
