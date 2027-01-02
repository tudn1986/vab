use serde::Serialize;
use time::Date;
use vab_app::AppError;
use vab_app::ledger_read::{LedgerRead, NetCutoff, TaxRead};
use vab_domain::dates::format_date;

mod edits;
use crate::qtt05::Edit;
pub use edits::InvoiceDeduction;

pub const S61_REVIEW: &str = "DRAFT: cột của S61-DN lấy từ mẫu đăng lại trên mạng, chưa đối chiếu Phụ lục III của Thông tư 99/2025/TT-BTC; chuyên gia thuế phải duyệt.";

pub const S61_NOT_APPLICABLE: &str = "Lưu ý: S61-DN là sổ của người nộp thuế GTGT theo phương pháp TRỰC TIẾP. Dữ liệu này dùng phương pháp KHẤU TRỪ nên sổ chỉ mang tính tham khảo (cột 2 chỉ gồm thuế đầu ra, cột 1 chỉ gồm tiền nộp thuế qua tiền mặt/ngân hàng); thuế đầu vào được khấu trừ xem ở Bảng kê đầu vào.";

#[derive(Clone, Debug, Default, Serialize, utoipa::ToSchema)]
pub struct InvoiceRow {
    pub key: String,
    pub added: bool,
    pub posting_date: String,
    pub voucher_no: String,
    pub voucher_id: Option<String>,
    pub invoice_date: String,
    pub form_no: String,
    pub series: String,
    pub number: String,
    pub party_tax_code: String,
    pub party_name: String,
    pub vat_code: String,
    pub base: i64,
    pub vat: i64,
    pub deduction: Option<InvoiceDeduction>,
}

#[derive(Clone, Debug, Serialize, Default, PartialEq, Eq, utoipa::ToSchema)]
pub struct InvoiceRateTotal {
    pub vat_code: String,
    pub count: usize,
    pub base: i64,
    pub vat: i64,
}

#[derive(Clone, Debug, Serialize, Default, utoipa::ToSchema)]
pub struct InvoiceList {
    pub direction: String,
    pub from: String,
    pub to: String,
    pub rows: Vec<InvoiceRow>,
    pub rates: Vec<InvoiceRateTotal>,
    pub total_base: i64,
    pub total_vat: i64,
    pub ledger_vat: i64,
    pub difference: i64,
    pub deductible_vat: i64,
    pub removed: Vec<InvoiceRow>,
    pub original: std::collections::BTreeMap<String, std::collections::BTreeMap<String, String>>,
    pub source_base: i64,
    pub source_vat: i64,
    pub warnings: Vec<String>,
}

pub fn rate_order(code: &str) -> (u8, u32, String) {
    match code {
        "KKKNT" => (0, 0, String::new()),
        "KCT" => (0, 1, String::new()),
        "" => (3, 0, String::new()),
        c => c
            .parse()
            .map_or_else(|_| (2, 0, c.to_owned()), |n: u32| (1, n, String::new())),
    }
}

fn rate_totals(rows: &[InvoiceRow]) -> Vec<InvoiceRateTotal> {
    let mut m: std::collections::BTreeMap<(u8, u32, String), InvoiceRateTotal> =
        std::collections::BTreeMap::new();
    for r in rows {
        let t = m
            .entry(rate_order(&r.vat_code))
            .or_insert_with(|| InvoiceRateTotal {
                vat_code: r.vat_code.clone(),
                ..Default::default()
            });
        t.count += 1;
        t.base += r.base;
        t.vat += r.vat;
    }
    m.into_values().collect()
}

async fn source_rows<R: TaxRead>(
    db_: &R,
    direction: &str,
    from: Date,
    to: Date,
) -> Result<Vec<InvoiceRow>, AppError> {
    if !matches!(direction, "input" | "output") {
        return Err(AppError::bad_request(
            "invalid_input",
            "Loại bảng kê phải là input hoặc output.",
        ));
    }
    let mut seen: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    Ok(db_
        .invoice_rows(direction, from, to)
        .await?
        .into_iter()
        .map(|r| {
            let base = format!(
                "{}|{}|{}|{}|{}|{}",
                r.voucher_id.as_deref().unwrap_or(&r.voucher_no),
                r.form_no,
                r.series,
                r.number,
                r.party_tax_code,
                r.vat_code
            );
            let n = seen.entry(base.clone()).or_default();
            *n += 1;
            InvoiceRow {
                key: if *n == 1 { base } else { format!("{base}#{n}") },
                added: false,
                posting_date: r.posting_date,
                voucher_no: r.voucher_no,
                voucher_id: r.voucher_id,
                invoice_date: r.invoice_date,
                form_no: r.form_no,
                series: r.series,
                number: r.number,
                party_tax_code: r.party_tax_code,
                party_name: r.party_name,
                vat_code: r.vat_code,
                base: r.base,
                vat: r.vat,
                deduction: (direction == "input").then(InvoiceDeduction::default),
            }
        })
        .collect())
}

pub async fn invoice_list<R: TaxRead>(
    db_: &R,
    direction: &str,
    from: Date,
    to: Date,
) -> Result<InvoiceList, AppError> {
    edited_list(db_, direction, from, to, &[]).await
}

pub async fn invoice_list_with<R: LedgerRead + TaxRead>(
    db_: &R,
    direction: &str,
    from: Date,
    to: Date,
    edits: &[Edit],
) -> Result<InvoiceList, AppError> {
    let mut out = edited_list(db_, direction, from, to, edits).await?;
    let decided = |r: &InvoiceRow| r.deduction.as_ref().is_some_and(|d| d.decision == "yes");
    if out.rows.iter().any(decided) {
        let threshold = db_.report_settings().await?.non_cash_threshold;
        let cash = db_
            .direct_cash_vouchers(from, to)
            .await?
            .into_iter()
            .collect();
        out.warnings
            .extend(edits::deduction_warnings(&out.rows, threshold, &cash));
    }
    if !edits.is_empty() && out.difference != 0 {
        out.warnings.push(format!(
            "Thuế trên bảng kê {} khác phát sinh trên sổ cái {}: kiểm tra trước khi kê khai.",
            out.total_vat, out.ledger_vat
        ));
    }
    Ok(out)
}

async fn edited_list<R: TaxRead>(
    db_: &R,
    direction: &str,
    from: Date,
    to: Date,
    edits: &[Edit],
) -> Result<InvoiceList, AppError> {
    let source = source_rows(db_, direction, from, to).await?;
    let sum = |rows: &[InvoiceRow]| rows.iter().fold((0, 0), |a, r| (a.0 + r.base, a.1 + r.vat));
    let (source_base, source_vat) = sum(&source);
    let edited = edits::apply(source, direction, edits)?;
    let (total_base, total_vat) = sum(&edited.rows);
    let (prefix, sign) = if direction == "input" {
        ("133", 1)
    } else {
        ("3331", -1)
    };
    let ledger_vat = sign * db_.vat_ledger_net(prefix, from, to).await?;
    Ok(InvoiceList {
        direction: direction.to_owned(),
        from: format_date(from),
        to: format_date(to),
        rates: rate_totals(&edited.rows),
        total_base,
        total_vat,
        ledger_vat,
        difference: total_vat - ledger_vat,
        deductible_vat: if direction == "input" {
            total_vat - refused_vat(&edited.rows)
        } else {
            0
        },
        rows: edited.rows,
        removed: edited.removed,
        original: edited.original,
        source_base,
        source_vat,
        warnings: edited.warnings,
    })
}

fn refused_vat(rows: &[InvoiceRow]) -> i64 {
    rows.iter()
        .filter(|r| r.deduction.as_ref().is_some_and(InvoiceDeduction::refused))
        .map(|r| r.vat)
        .sum()
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct S61Row {
    pub voucher_no: String,
    pub voucher_id: Option<String>,
    pub voucher_type: Option<String>,
    pub date: String,
    pub memo: String,
    pub paid: i64,
    pub payable: i64,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct S61Book {
    pub review_status: String,
    pub vat_method: String,
    pub applicability_note: Option<&'static str>,
    pub from: String,
    pub to: String,
    pub opening: i64,
    pub rows: Vec<S61Row>,
    pub total_paid: i64,
    pub total_payable: i64,
    pub closing: i64,
}

pub async fn s61_book<R: LedgerRead + TaxRead>(
    db_: &R,
    from: Date,
    to: Date,
) -> Result<S61Book, AppError> {
    let opening = db_.s61_opening(from, to).await?;
    let mut rows = Vec::new();
    for r in invoice_list(db_, "output", from, to).await?.rows {
        rows.push(S61Row {
            voucher_no: r.voucher_no,
            voucher_id: r.voucher_id,
            voucher_type: None,
            date: r.posting_date,
            memo: format!(
                "Hóa đơn {} {} số {} - {}",
                r.form_no, r.series, r.number, r.party_name
            ),
            paid: 0,
            payable: r.vat,
        });
    }
    for p in db_.s61_payments(from, to).await? {
        rows.push(S61Row {
            voucher_no: p.voucher_no,
            voucher_id: p.voucher_id,
            voucher_type: p.voucher_type,
            date: p.date,
            memo: p.memo,
            paid: p.amount,
            payable: 0,
        });
    }
    rows.sort_by(|a, b| {
        (a.date.as_str(), a.voucher_no.as_str()).cmp(&(b.date.as_str(), b.voucher_no.as_str()))
    });
    let (total_paid, total_payable) = rows
        .iter()
        .fold((0, 0), |a, r| (a.0 + r.paid, a.1 + r.payable));
    let method = db_.report_settings().await?.vat_method;
    Ok(S61Book {
        review_status: crate::review::text(crate::review::VAT_S61).to_owned(),
        applicability_note: (method != "direct").then_some(S61_NOT_APPLICABLE),
        vat_method: method,
        from: format_date(from),
        to: format_date(to),
        opening,
        total_paid,
        total_payable,
        closing: opening + total_payable - total_paid,
        rows,
    })
}

pub const SUMMARY_REVIEW: &str = "DRAFT: bảng tổng hợp lấy số theo hóa đơn đã ghi sổ, các chứng từ trả lại/giảm giá (trade_adjust_doc) và sổ cái; chưa ánh xạ sang các chỉ tiêu của tờ khai 01/GTGT (xem báo cáo riêng `return_01gtgt`, tờ khai có mã chỉ tiêu và công thức, cũng DRAFT). Chuyên gia thuế duyệt cách tính và ánh xạ.";

#[derive(Clone, Debug, Serialize, Default, PartialEq, Eq, utoipa::ToSchema)]
pub struct RateRow {
    pub vat_code: String,
    pub output_base: i64,
    pub output_vat: i64,
    pub input_base: i64,
    pub input_vat: i64,
}

#[derive(Clone, Debug, Serialize, Default, utoipa::ToSchema)]
pub struct VatSummary {
    pub from: String,
    pub to: String,
    pub rows: Vec<RateRow>,
    pub output_base: i64,
    pub output_vat: i64,
    pub input_base: i64,
    pub input_vat: i64,
    pub output_returns_discounts_base: i64,
    pub output_returns_discounts_vat: i64,
    pub input_returns_discounts_base: i64,
    pub input_returns_discounts_vat: i64,
    pub input_vat_refused: i64,
    pub source_rows: Vec<RateRow>,
    pub carried_in: i64,
    pub deductible: i64,
    pub payable: i64,
    pub carry_forward: i64,
    pub offset_in_period: i64,
    pub ledger_payable: i64,
    pub ledger_deductible: i64,
    pub review: String,
}

pub async fn summary<R: TaxRead>(db_: &R, from: Date, to: Date) -> Result<VatSummary, AppError> {
    summary_with(db_, from, to, &[]).await
}

pub async fn summary_with<R: TaxRead>(
    db_: &R,
    from: Date,
    to: Date,
    edits: &[Edit],
) -> Result<VatSummary, AppError> {
    if from > to {
        return Err(AppError::bad_request(
            "invalid_input",
            "Ngày bắt đầu phải trước hoặc bằng ngày kết thúc.",
        ));
    }
    let mut out = VatSummary {
        from: format_date(from),
        to: format_date(to),
        review: crate::review::text(crate::review::VAT_SUMMARY).to_owned(),
        ..Default::default()
    };
    fn rate_index(out: &mut VatSummary, code: String) -> usize {
        match out.rows.iter().position(|r| r.vat_code == code) {
            Some(i) => i,
            None => {
                out.rows.push(RateRow {
                    vat_code: code,
                    ..Default::default()
                });
                out.rows.len() - 1
            }
        }
    }
    for l in db_.vat_by_rate(from, to).await? {
        let idx = rate_index(&mut out, l.key);
        let r = &mut out.rows[idx];
        if l.kind == "output" {
            r.output_base += l.base;
            r.output_vat += l.vat;
            out.output_base += l.base;
            out.output_vat += l.vat;
        } else {
            r.input_base += l.base;
            r.input_vat += l.vat;
            out.input_base += l.base;
            out.input_vat += l.vat;
        }
    }
    for l in db_.vat_adjust_by_rate(from, to).await? {
        let idx = rate_index(&mut out, l.key);
        let (base, vat) = (l.base, l.vat);
        let r = &mut out.rows[idx];
        if l.kind.starts_with("sale_") {
            r.output_base -= base;
            r.output_vat -= vat;
            out.output_base -= base;
            out.output_vat -= vat;
            out.output_returns_discounts_base += base;
            out.output_returns_discounts_vat += vat;
        } else {
            r.input_base -= base;
            r.input_vat -= vat;
            out.input_base -= base;
            out.input_vat -= vat;
            out.input_returns_discounts_base += base;
            out.input_returns_discounts_vat += vat;
        }
    }
    let source = out.rows.clone();
    for direction in ["input", "output"] {
        if !edits.iter().any(|e| e.sheet == direction) {
            continue;
        }
        let list = edited_list(db_, direction, from, to, edits).await?;
        let mut changes = source_rows(db_, direction, from, to).await?;
        for r in &mut changes {
            (r.base, r.vat) = (-r.base, -r.vat);
        }
        if direction == "input" {
            out.input_vat_refused = refused_vat(&list.rows);
        }
        changes.extend(list.rows);
        for x in rate_totals(&changes) {
            if x.base == 0 && x.vat == 0 {
                continue;
            }
            let idx = rate_index(&mut out, x.vat_code);
            let r = &mut out.rows[idx];
            if direction == "output" {
                r.output_base += x.base;
                r.output_vat += x.vat;
                out.output_base += x.base;
                out.output_vat += x.vat;
            } else {
                r.input_base += x.base;
                r.input_vat += x.vat;
                out.input_base += x.base;
                out.input_vat += x.vat;
            }
        }
    }
    if out.rows != source {
        out.source_rows = source;
    }
    out.carried_in = db_
        .prefix_net("133", NetCutoff::OpeningOrBefore(from))
        .await?;
    out.ledger_deductible = db_.prefix_net("133", NetCutoff::UpTo(to)).await?;
    out.ledger_payable = -db_.prefix_net("3331", NetCutoff::UpTo(to)).await?;
    out.deductible = out.carried_in + out.input_vat - out.input_vat_refused;
    out.payable = (out.output_vat - out.deductible).max(0);
    out.carry_forward = (out.deductible - out.output_vat).max(0);
    out.offset_in_period = db_.vat_offset_by_end(from, to).await?;
    Ok(out)
}
