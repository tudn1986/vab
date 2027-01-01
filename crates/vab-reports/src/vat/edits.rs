use super::*;
use crate::qtt05::{Edit, EditOp};
use std::collections::{BTreeMap, HashSet};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct InvoiceDeduction {
    pub valid_invoice: Option<bool>,
    pub non_cash: Option<bool>,
    pub deferred_contract: Option<bool>,
    pub deferred_due: Option<bool>,
    pub taxable_use: Option<String>,
    pub looked_up: Option<bool>,
    pub decision: String,
}

impl InvoiceDeduction {
    pub fn refused(&self) -> bool {
        self.decision == "no"
    }

    pub fn summary(&self) -> String {
        let yes = |v: Option<bool>| v.map(|b| if b { "có" } else { "không" });
        let mut out: Vec<String> = [
            ("hóa đơn hợp lệ", yes(self.valid_invoice)),
            ("thanh toán không dùng tiền mặt", yes(self.non_cash)),
            ("hợp đồng trả chậm", yes(self.deferred_contract)),
            ("đã đến hạn trả", yes(self.deferred_due)),
            ("đã tra cứu trên hệ thống thuế", yes(self.looked_up)),
        ]
        .into_iter()
        .filter_map(|(name, v)| v.map(|v| format!("{name}: {v}")))
        .collect();
        match self.taxable_use.as_deref() {
            Some("all") => out.push("dùng cho hoạt động chịu thuế: toàn bộ".to_owned()),
            Some("part") => out.push("dùng cho hoạt động chịu thuế: một phần".to_owned()),
            Some("none") => out.push("dùng cho hoạt động chịu thuế: không".to_owned()),
            _ => {}
        }
        out.join("; ")
    }
}

fn bad(what: &str, raw: &str, want: &str) -> AppError {
    AppError::bad_request("invalid_input", format!("{what}: {want} ({raw})."))
}

fn tick(what: &str, raw: &str) -> Result<Option<bool>, AppError> {
    match raw {
        "1" | "true" => Ok(Some(true)),
        "0" | "false" => Ok(Some(false)),
        "" => Ok(None),
        _ => Err(bad(what, raw, "chỉ nhận có, không hoặc để trống")),
    }
}

fn one_of(what: &str, raw: &str, allowed: &[&str]) -> Result<String, AppError> {
    if raw.is_empty() || allowed.contains(&raw) {
        Ok(raw.to_owned())
    } else {
        Err(bad(
            what,
            raw,
            &format!("chỉ nhận {} hoặc để trống", allowed.join(", ")),
        ))
    }
}

fn set(r: &mut InvoiceRow, col: &str, what: &str, raw: &str) -> Result<bool, AppError> {
    let raw = raw.trim();
    let money = || {
        raw.parse::<i64>()
            .map_err(|_| bad(what, raw, "số tiền không hợp lệ"))
    };
    let day = || {
        vab_domain::dates::parse_date(raw)
            .map(format_date)
            .map_err(|_| bad(what, raw, "ngày không hợp lệ"))
    };
    match col {
        "posting_date" => r.posting_date = day()?,
        "invoice_date" => r.invoice_date = day()?,
        "form_no" => raw.clone_into(&mut r.form_no),
        "series" => raw.clone_into(&mut r.series),
        "number" => raw.clone_into(&mut r.number),
        "party_tax_code" => raw.clone_into(&mut r.party_tax_code),
        "party_name" => raw.clone_into(&mut r.party_name),
        "vat_code" => raw.clone_into(&mut r.vat_code),
        "base" => r.base = money()?,
        "vat" => r.vat = money()?,
        _ => {
            let Some(d) = r.deduction.as_mut() else {
                return Ok(false);
            };
            match col {
                "valid_invoice" => d.valid_invoice = tick(what, raw)?,
                "non_cash" => d.non_cash = tick(what, raw)?,
                "deferred_contract" => d.deferred_contract = tick(what, raw)?,
                "deferred_due" => d.deferred_due = tick(what, raw)?,
                "looked_up" => d.looked_up = tick(what, raw)?,
                "taxable_use" => {
                    let v = one_of(what, raw, &["all", "part", "none"])?;
                    d.taxable_use = (!v.is_empty()).then_some(v);
                }
                "decision" => d.decision = one_of(what, raw, &["yes", "no"])?,
                _ => return Ok(false),
            }
        }
    }
    Ok(true)
}

fn cells(r: &InvoiceRow) -> [(&'static str, String); 10] {
    [
        ("posting_date", r.posting_date.clone()),
        ("invoice_date", r.invoice_date.clone()),
        ("form_no", r.form_no.clone()),
        ("series", r.series.clone()),
        ("number", r.number.clone()),
        ("party_tax_code", r.party_tax_code.clone()),
        ("party_name", r.party_name.clone()),
        ("vat_code", r.vat_code.clone()),
        ("base", r.base.to_string()),
        ("vat", r.vat.to_string()),
    ]
}

pub(super) struct Edited {
    pub rows: Vec<InvoiceRow>,
    pub removed: Vec<InvoiceRow>,
    pub original: BTreeMap<String, BTreeMap<String, String>>,
    pub warnings: Vec<String>,
}

pub(super) fn apply(
    base: Vec<InvoiceRow>,
    sheet: &str,
    edits: &[Edit],
) -> Result<Edited, AppError> {
    let mine = || edits.iter().filter(|e| e.sheet == sheet);
    let name = if sheet == "input" {
        "mua vào"
    } else {
        "bán ra"
    };
    let mut out = Edited {
        rows: base.clone(),
        removed: Vec::new(),
        original: BTreeMap::new(),
        warnings: Vec::new(),
    };
    let mut stale: Vec<String> = Vec::new();
    for e in mine().filter(|e| e.op == EditOp::Add) {
        if !e.row_key.is_empty() && !out.rows.iter().any(|r| r.key == e.row_key) {
            out.rows.push(InvoiceRow {
                key: e.row_key.clone(),
                added: true,
                deduction: (sheet == "input").then(InvoiceDeduction::default),
                ..InvoiceRow::default()
            });
        }
    }
    for e in mine().filter(|e| e.op != EditOp::Remove && !e.code.is_empty()) {
        let what = format!("Bảng kê {name}, cột {}", e.code);
        let known = match out.rows.iter_mut().find(|r| r.key == e.row_key) {
            Some(r) => set(r, &e.code, &what, &e.value)?,
            None => false,
        };
        if !known {
            stale.push(format!("cột {}", e.code));
        }
    }
    for e in mine().filter(|e| e.op == EditOp::Remove) {
        match out.rows.iter().position(|r| r.key == e.row_key) {
            Some(i) => out.removed.push(out.rows.remove(i)),
            None => stale.push("dòng đã bỏ".to_owned()),
        }
    }
    for b in &base {
        let Some(u) = out.rows.iter().find(|u| u.key == b.key) else {
            continue;
        };
        for ((col, old), (_, new)) in cells(b).into_iter().zip(cells(u)) {
            if old != new {
                out.original
                    .entry(b.key.clone())
                    .or_default()
                    .insert(col.to_owned(), old);
            }
        }
    }
    let changed =
        out.original.len() + out.removed.len() + out.rows.iter().filter(|r| r.added).count();
    if changed > 0 {
        out.warnings.push(format!(
            "Bảng kê {name}: {changed} dòng người lập đã sửa, thêm hoặc bỏ, khác số từ hóa đơn đã ghi sổ."
        ));
    }
    if !stale.is_empty() {
        stale.sort();
        stale.dedup();
        out.warnings.push(format!(
            "Bảng kê {name}: số đã sửa không còn dòng hoặc ô để đặt vào nên không dùng: {}.",
            stale.join(", ")
        ));
    }
    Ok(out)
}

fn invoice_id(r: &InvoiceRow) -> (&str, &str, &str) {
    (&r.party_tax_code, &r.series, &r.number)
}

pub(super) fn deduction_warnings(
    rows: &[InvoiceRow],
    threshold: i64,
    cash: &HashSet<String>,
) -> Vec<String> {
    let mut gross: BTreeMap<(&str, &str, &str), i64> = BTreeMap::new();
    for r in rows {
        *gross.entry(invoice_id(r)).or_default() += r.base + r.vat;
    }
    let mut out = Vec::new();
    for r in rows {
        let Some(d) = r.deduction.as_ref().filter(|d| d.decision == "yes") else {
            continue;
        };
        let total = gross.get(&invoice_id(r)).copied().unwrap_or(0);
        let mut why: Vec<&str> = Vec::new();
        if d.valid_invoice == Some(false) {
            why.push("chưa có hóa đơn hoặc chứng từ nộp thuế hợp lệ");
        }
        let not_due = d.deferred_contract == Some(true) && d.deferred_due == Some(false);
        if threshold > 0 && total >= threshold && !not_due {
            if d.non_cash == Some(false) {
                why.push("chưa có chứng từ thanh toán không dùng tiền mặt");
            } else if cash.contains(&r.voucher_no) {
                why.push("chứng từ ghi trả bằng tiền mặt");
            }
        }
        if d.deferred_contract == Some(false) {
            why.push("mua trả chậm chưa có hợp đồng");
        }
        match d.taxable_use.as_deref() {
            Some("none") => why.push("không dùng cho hoạt động chịu thuế"),
            Some("part") => why.push("chỉ dùng một phần cho hoạt động chịu thuế"),
            _ => {}
        }
        if !why.is_empty() {
            out.push(format!(
                "Hóa đơn {} {} đang chọn Được khấu trừ nhưng {}. Kế toán kiểm tra lại quyết định.",
                r.series,
                r.number,
                why.join("; ")
            ));
        }
    }
    out
}
