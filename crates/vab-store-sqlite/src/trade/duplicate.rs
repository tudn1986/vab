use super::*;
use vab_domain::tax::TaxWarning;

const MAX_REASON: usize = 500;

pub(super) async fn replayed(
    c: &mut SqliteConnection,
    actor: &Actor,
    request_id: &str,
) -> Result<Option<VoucherId>, AppError> {
    let found: Option<(Vec<u8>, i64)> = sqlx::query_as(
        "SELECT v.id, EXISTS (SELECT 1 FROM trade_doc t WHERE t.voucher_id = v.id) FROM voucher v \
         WHERE v.request_id IN (?1, ?2) AND v.created_by = ?3",
    )
    .bind(request_id)
    .bind(format!("{}:{request_id}", actor.user_id))
    .bind(actor.user_id.as_uuid().as_bytes().to_vec())
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    match found {
        None => Ok(None),
        Some((id, 1)) => Ok(Some(VoucherId::from_uuid(uuid_of(&id)?))),
        Some(_) => Err(AppError::conflict(
            "idempotency_mismatch",
            "Yêu cầu này đã gửi trước đó với nội dung khác. Tải lại chứng từ rồi sửa tiếp.",
        )),
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Duplicate {
    pub(crate) voucher_id: VoucherId,
    pub(crate) voucher_no: String,
}

type Candidate = (Vec<u8>, String, String, String, String, String, String);

fn number_key(s: &str) -> &str {
    s.trim().trim_start_matches('0')
}

fn series_key(s: &str) -> String {
    s.split_whitespace().collect::<String>().to_uppercase()
}

fn tax_key(s: &str) -> String {
    s.chars().filter(char::is_ascii_digit).take(10).collect()
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn find_duplicate_invoice(
    c: &mut SqliteConnection,
    direction: TaxDirection,
    tax_code: &str,
    party_name: &str,
    form_no: &str,
    series: &str,
    number: &str,
    except: Option<VoucherId>,
) -> Result<Option<Duplicate>, AppError> {
    let number = number_key(number);
    if number.is_empty() {
        return Ok(None);
    }
    let output = direction == TaxDirection::Output;
    let except = except
        .map(|v| v.as_uuid().as_bytes().to_vec())
        .unwrap_or_default();
    let rows: Vec<Candidate> = sqlx::query_as(
        "SELECT v.id, v.voucher_no, COALESCE(i.form_no, ''), COALESCE(i.series, ''), COALESCE(i.number, ''), \
                COALESCE(i.party_tax_code, ''), COALESCE(i.party_name, '') \
         FROM invoice_line i JOIN voucher v ON v.id = i.voucher_id \
         WHERE i.role = 'goods' AND i.direction = ?1 AND ltrim(trim(i.number), '0') = ?2 \
           AND v.status = 'posted' AND v.reversed_by IS NULL AND v.id <> ?3 \
         UNION ALL \
         SELECT v.id, v.voucher_no, r.form_no, r.series, r.number, r.seller_tax_code, o.name \
         FROM invoice_receipt r JOIN voucher v ON v.id = r.voucher_id JOIN accounting_object o ON o.id = r.partner_id \
         WHERE ?1 = 'input' AND ltrim(trim(r.number), '0') = ?2 \
           AND v.status = 'posted' AND v.reversed_by IS NULL AND v.id <> ?3 \
         UNION ALL \
         SELECT v.id, v.voucher_no, '', '', t.invoice_no, o.tax_code, o.name \
         FROM trade_doc t JOIN voucher v ON v.id = t.voucher_id JOIN accounting_object o ON o.id = t.partner_id \
         WHERE t.kind = ?4 AND t.invoice_no <> '' AND instr(t.invoice_no, ?2) > 0 \
           AND v.status = 'posted' AND v.reversed_by IS NULL AND v.id <> ?3 \
         UNION ALL \
         SELECT v.id, v.voucher_no, COALESCE(json_extract(p.input, '$.invoice.form_no'), ''), \
                COALESCE(json_extract(p.input, '$.invoice.series'), ''), \
                COALESCE(json_extract(p.input, '$.invoice.number'), ''), o.tax_code, o.name \
         FROM purchase_cost p JOIN voucher v ON v.id = p.voucher_id JOIN accounting_object o ON o.id = p.partner_id \
         WHERE ?1 = 'input' AND p.invoice_no <> '' \
           AND ltrim(trim(json_extract(p.input, '$.invoice.number')), '0') = ?2 \
           AND v.status = 'posted' AND v.reversed_by IS NULL AND v.id <> ?3",
    )
    .bind(if output { "output" } else { "input" })
    .bind(number)
    .bind(&except)
    .bind(if output { "sale" } else { "purchase" })
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let (want_form, want_series) = (series_key(form_no), series_key(series));
    let want_tax = tax_key(tax_code);
    for (id, voucher_no, mut form, mut ser, mut num, tax, name) in rows {
        if form.is_empty() && ser.is_empty() {
            let parts: Vec<String> = num.split_whitespace().map(str::to_owned).collect();
            let [first, middle @ .., last] = parts.as_slice() else {
                continue;
            };
            (form, ser, num) = (first.clone(), middle.concat(), last.clone());
        }
        let same_party = output
            || if want_tax.is_empty() {
                tax_key(&tax).is_empty() && name.trim() == party_name.trim()
            } else {
                tax_key(&tax) == want_tax
            };
        if same_party
            && number_key(&num) == number
            && series_key(&ser) == want_series
            && series_key(&form) == want_form
        {
            return Ok(Some(Duplicate {
                voucher_id: VoucherId::from_uuid(uuid_of(&id)?),
                voucher_no,
            }));
        }
    }
    Ok(None)
}

pub(super) async fn check_duplicates(
    c: &mut SqliteConnection,
    kind: Kind,
    input: &TradeInput,
    partner: &Partner,
    except: Option<VoucherId>,
) -> Result<(Vec<TaxWarning>, String), AppError> {
    let mut invoices = Vec::new();
    if let Some(inv) = &input.invoice {
        invoices.push((inv, partner.tax_code.clone(), partner.name.clone()));
    }
    for cost in &input.costs {
        let Some(inv) = &cost.invoice else { continue };
        match cost
            .partner
            .as_deref()
            .map(str::trim)
            .filter(|p| !p.is_empty())
        {
            None => invoices.push((inv, partner.tax_code.clone(), partner.name.clone())),
            Some(code) => {
                let other = partner_by_code(c, code, "supplier").await?;
                invoices.push((inv, other.tax_code, other.name));
            }
        }
    }
    let reason = input.accept_duplicate.as_deref().map_or("", str::trim);
    if reason.chars().count() > MAX_REASON {
        return Err(bad(format!(
            "Lý do ghi hóa đơn trùng dài quá {MAX_REASON} ký tự."
        )));
    }
    let mut warnings = Vec::new();
    for (inv, tax_code, name) in invoices {
        let Some(found) = find_duplicate_invoice(
            c,
            kind.direction(),
            &tax_code,
            &name,
            &inv.form_no,
            &inv.series,
            &inv.number,
            except,
        )
        .await?
        else {
            continue;
        };
        let (series, number, no) = (inv.series.trim(), inv.number.trim(), &found.voucher_no);
        let message = match kind {
            Kind::Sale => format!("Hóa đơn {series} số {number} đã có trên chứng từ {no}."),
            Kind::Purchase => {
                format!("Hóa đơn {series} số {number} của MST {tax_code} đã có trên chứng từ {no}.")
            }
        };
        if kind == Kind::Sale || reason.is_empty() {
            let next = if kind == Kind::Sale {
                "Kiểm tra lại số hóa đơn."
            } else {
                "Mở chứng từ đó để kiểm tra; nếu vẫn cần ghi, xác nhận và nhập lý do."
            };
            return Err(
                AppError::conflict("invoice_duplicate", format!("{message} {next}")).with_details(
                    serde_json::json!({
                        "voucher_id": found.voucher_id.to_string(),
                        "voucher_no": found.voucher_no,
                        "can_accept": kind == Kind::Purchase,
                    }),
                ),
            );
        }
        warnings.push(TaxWarning {
            code: "invoice_duplicate",
            message,
        });
    }
    let accepted = if warnings.is_empty() {
        String::new()
    } else {
        format!("Ghi hóa đơn trùng, lý do: {reason}")
    };
    Ok((warnings, accepted))
}

pub(super) fn carry_acceptance(old: &TradeInput, new: &TradeInput) -> TradeInput {
    let key = |t: &TradeInput| {
        t.invoice.as_ref().map(|i| {
            (
                t.partner.trim().to_owned(),
                series_key(&i.form_no),
                series_key(&i.series),
                number_key(&i.number).to_owned(),
            )
        })
    };
    let mut out = new.clone();
    if key(old) == key(new) {
        if out.accept_duplicate.is_none() {
            out.accept_duplicate.clone_from(&old.accept_duplicate);
        }
    } else if out.accept_duplicate == old.accept_duplicate {
        out.accept_duplicate = None;
    }
    out
}
