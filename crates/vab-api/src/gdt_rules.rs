use vab_app::AppError;
use vab_app::trade::EinvInboxRow;
use vab_reports::einvoice::{EInvLine, EInvoice};

pub(crate) fn refuse_draft(r: &EinvInboxRow) -> Result<(), AppError> {
    match r.invoice_status.as_str() {
        "4" => {
            return Err(AppError::conflict(
                "einv_replaced",
                "Hóa đơn này đã bị thay thế trên Cổng: không lập chứng từ. Lập theo hóa đơn thay thế; nếu đã ghi sổ thì cần xử lý lại.",
            ));
        }
        "6" => {
            return Err(AppError::conflict(
                "einv_cancelled",
                "Hóa đơn này đã bị hủy trên Cổng: không lập chứng từ. Nếu đã ghi sổ thì cần xử lý lại.",
            ));
        }
        _ => {}
    }
    if r.doc_kind == "delivery" {
        return Err(AppError::conflict(
            "einv_not_tax_invoice",
            "Phiếu xuất kho kiêm vận chuyển nội bộ (mẫu 6) không phải hóa đơn thuế: không lập chứng từ mua, bán từ phiếu này; chỉ dùng để đối chiếu kho.",
        ));
    }
    Ok(())
}

pub(crate) fn buyer_mismatch(buyer: &str, company: &str) -> bool {
    let ten = |s: &str| {
        s.chars()
            .filter(char::is_ascii_digit)
            .take(10)
            .collect::<String>()
    };
    let (b, c) = (ten(buyer), ten(company));
    b.len() == 10 && c.len() == 10 && b != c
}

pub(crate) fn lo103_warnings(
    r: &EinvInboxRow,
    inv: &EInvoice,
    purchase: bool,
    company_tax: &str,
    w: &mut Vec<String>,
) {
    match r.invoice_status.as_str() {
        "2" | "3" if inv.related.is_none() => w.insert(
            0,
            format!(
                "Trên Cổng đây là hóa đơn {} cho hóa đơn {} {}-{}: lập ở tab Trả lại, giảm giá hoặc hỏi kế toán trưởng, không nhập như hóa đơn mới.",
                if r.invoice_status == "2" { "thay thế" } else { "điều chỉnh" },
                r.rel_form_no,
                r.rel_series,
                r.rel_number
            ),
        ),
        "5" => w.insert(
            0,
            "Trên Cổng hóa đơn này đã bị điều chỉnh: xem hóa đơn điều chỉnh trước khi ghi sổ.".into(),
        ),
        _ => {}
    }
    if r.doc_kind == "sales" || inv.form_no.trim() == "2" {
        w.push(
            "Hóa đơn bán hàng (mẫu 2): không có thuế GTGT được khấu trừ. Nháp ghi thuế suất KCT, không phát sinh TK 1331; ghi kho hoặc chi phí theo tổng thanh toán."
                .into(),
        );
    }
    let cur = if inv.currency.trim().is_empty() {
        r.currency.trim()
    } else {
        inv.currency.trim()
    };
    if !cur.is_empty() && !cur.eq_ignore_ascii_case("VND") {
        w.insert(
            0,
            format!(
                "Hóa đơn ghi bằng {cur}{}: số tiền trên hóa đơn là nguyên tệ; chọn loại tiền và tỷ giá ở chứng từ trước khi cất.",
                if r.fx_rate.is_empty() { String::new() } else { format!(" (tỷ giá trên hóa đơn {})", r.fx_rate) }
            ),
        );
    }
    if purchase {
        let buyer = if inv.buyer_tax_code.is_empty() {
            r.buyer_tax_code.as_str()
        } else {
            inv.buyer_tax_code.as_str()
        };
        if buyer_mismatch(buyer, company_tax) {
            w.insert(
                0,
                format!(
                    "Mã số thuế người mua trên hóa đơn ({buyer}) khác mã số thuế của công ty ({company_tax}): hóa đơn có thể của đơn vị khác. Chưa rõ thì không lập chứng từ."
                ),
            );
        }
    }
}

fn shares(weights: &[i64], total: i64) -> Vec<i64> {
    let sum: i64 = weights.iter().sum();
    if sum <= 0 {
        return vec![0; weights.len()];
    }
    let mut out: Vec<i64> = weights
        .iter()
        .map(|w| (i128::from(*w) * i128::from(total) / i128::from(sum)) as i64)
        .collect();
    let rest = total - out.iter().sum::<i64>();
    if let Some(k) = (0..weights.len()).max_by_key(|&i| weights[i]) {
        out[k] += rest;
    }
    out
}

#[derive(Clone, Debug)]
pub(crate) struct DocLine {
    pub line: EInvLine,
    pub off: i64,
}

pub(crate) fn doc_lines(src: &[EInvLine]) -> (Vec<DocLine>, bool, Vec<String>) {
    let mut notes = Vec::new();
    let plain = |v: Vec<EInvLine>| {
        v.into_iter()
            .map(|line| DocLine { line, off: 0 })
            .collect::<Vec<_>>()
    };
    let pos: Vec<usize> = (0..src.len()).filter(|&i| src[i].amount > 0).collect();
    let neg: Vec<usize> = (0..src.len()).filter(|&i| src[i].amount < 0).collect();
    if neg.is_empty() {
        return (plain(src.to_vec()), false, notes);
    }
    if pos.is_empty() {
        let out = src
            .iter()
            .map(|l| EInvLine {
                amount: l.amount.abs(),
                vat_amount: l.vat_amount.map(i64::abs),
                ..l.clone()
            })
            .collect();
        notes.push(
            "Hóa đơn chỉ có dòng giảm: đây là hóa đơn điều chỉnh giảm hoặc trả lại; lập ở tab Trả lại, giảm giá, trỏ tới chứng từ của hóa đơn gốc."
                .into(),
        );
        return (plain(out), true, notes);
    }
    let mut out = plain(src.to_vec());
    let mut dropped = Vec::new();
    for &n in &neg {
        let d = &src[n];
        let same: Vec<usize> = pos
            .iter()
            .copied()
            .filter(|&i| src[i].vat_code == d.vat_code)
            .collect();
        let targets = if same.is_empty() { pos.clone() } else { same };
        let w: Vec<i64> = targets
            .iter()
            .map(|&i| out[i].line.amount - out[i].off)
            .collect();
        let base: i64 = w.iter().sum();
        if base <= 0 || -d.amount >= base {
            notes.push(format!(
                "Dòng giảm \"{}\" (tiền {}) không trừ được vào dòng hàng: nhập tay ở chứng từ.",
                d.description, d.amount
            ));
            dropped.push(n);
            continue;
        }
        for (k, s) in shares(&w, -d.amount).into_iter().enumerate() {
            out[targets[k]].off += s;
        }
        if let Some(v) = d.vat_amount.map(i64::abs).filter(|v| *v > 0)
            && targets.iter().all(|&i| out[i].line.vat_amount.is_some())
        {
            for (k, s) in shares(&w, v).into_iter().enumerate() {
                if let Some(x) = out[targets[k]].line.vat_amount.as_mut() {
                    *x -= s;
                }
            }
        }
        notes.push(format!(
            "Chiết khấu \"{}\" ({}) đã chia vào ô Chiết khấu của {} dòng hàng; thành tiền giữ đúng hóa đơn.",
            d.description,
            -d.amount,
            targets.len()
        ));
        dropped.push(n);
    }
    let out = out
        .into_iter()
        .enumerate()
        .filter(|(i, _)| !dropped.contains(i))
        .map(|(_, l)| l)
        .collect();
    (out, false, notes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::handlers_gdt::{default_status, upsert_of_list};
    use serde_json::Value;

    fn line(desc: &str, amount: i64, vat: &str, tax: Option<i64>) -> EInvLine {
        EInvLine {
            description: desc.into(),
            amount,
            vat_code: vat.into(),
            vat_amount: tax,
            unit_price: "1".into(),
            ..Default::default()
        }
    }

    #[test]
    fn list_rows_keep_invoice_status_kind_currency_buyer_and_original() {
        let v: Value = serde_json::from_str(
            r#"{"nbmst":"0101234567","nbten":"A","nmmst":"0199999999","khmshdon":6,"khhdon":"6K26NAA","shdon":7,
            "tdlap":"2026-11-05T00:00:00Z","tthai":3,"dvtte":"USD","tgia":25000,"khmshdgoc":"1","khhdgoc":"C26TAA",
            "shdgoc":"12","tdlhdgoc":"2026-11-01T00:00:00"}"#,
        )
        .unwrap();
        let u = upsert_of_list("purchase", "standard", "6", &v).unwrap();
        assert_eq!(
            (
                u.invoice_status.as_str(),
                u.doc_kind.as_str(),
                u.currency.as_str(),
                u.fx_rate.as_str()
            ),
            ("3", "delivery", "USD", "25000")
        );
        assert_eq!(u.buyer_tax_code, "0199999999");
        assert_eq!(u.gdt_status, "6");
        assert_eq!(
            (
                u.rel_nature.as_str(),
                u.rel_series.as_str(),
                u.rel_number.as_str(),
                u.rel_date.as_str()
            ),
            ("2", "C26TAA", "12", "2026-11-01")
        );
        let p = upsert_of_list(
            "purchase",
            "pos",
            "8",
            &serde_json::json!({"nbmst":"1","khhdon":"C26MAA","shdon":"1","khmshdon":"1"}),
        )
        .unwrap();
        assert_eq!((p.gdt_status.as_str(), p.doc_kind.as_str()), ("8", "vat"));
    }

    #[test]
    fn cash_register_invoices_default_to_status_8() {
        assert_eq!(default_status("pos", ""), "8");
        assert_eq!(default_status("standard", ""), "5");
        assert_eq!(default_status("standard", "6"), "6");
        assert_eq!(default_status("pos", "5"), "5");
    }

    #[test]
    fn replaced_cancelled_invoices_and_delivery_notes_are_not_drafted() {
        let mut r = EinvInboxRow {
            doc_kind: "vat".into(),
            invoice_status: "1".into(),
            ..Default::default()
        };
        assert!(refuse_draft(&r).is_ok());
        r.invoice_status = "4".into();
        assert_eq!(refuse_draft(&r).unwrap_err().code, "einv_replaced");
        r.invoice_status = "6".into();
        assert_eq!(refuse_draft(&r).unwrap_err().code, "einv_cancelled");
        r.invoice_status = "1".into();
        r.doc_kind = "delivery".into();
        assert_eq!(refuse_draft(&r).unwrap_err().code, "einv_not_tax_invoice");
        r.doc_kind = "sales".into();
        assert!(refuse_draft(&r).is_ok());
    }

    #[test]
    fn discount_lines_go_to_the_discount_cell_of_goods_lines_of_the_same_rate() {
        let (out, dec, notes) = doc_lines(&[
            line("A", 600_000, "10", Some(60_000)),
            line("B", 400_000, "10", Some(40_000)),
            line("C", 100_000, "8", Some(8_000)),
            line("CK", -100_000, "10", Some(-10_000)),
        ]);
        assert!(!dec);
        assert_eq!(
            out.iter()
                .map(|l| (l.line.amount, l.off))
                .collect::<Vec<_>>(),
            vec![(600_000, 60_000), (400_000, 40_000), (100_000, 0)]
        );
        assert_eq!(
            out.iter()
                .map(|l| l.line.vat_amount.unwrap())
                .collect::<Vec<_>>(),
            vec![54_000, 36_000, 8_000]
        );
        assert_eq!(
            (
                out[0].line.unit_price.as_str(),
                out[2].line.unit_price.as_str()
            ),
            ("1", "1"),
            "đơn giá giữ đúng hóa đơn"
        );
        assert_eq!(notes.len(), 1);
        let (out, _, _) = doc_lines(&[
            line("A", 100, "10", None),
            line("B", 200, "10", None),
            line("CK", -100, "10", None),
        ]);
        assert_eq!(out.iter().map(|l| l.line.amount - l.off).sum::<i64>(), 200);
    }

    #[test]
    fn a_decrease_invoice_becomes_a_decrease_draft() {
        let (out, dec, notes) = doc_lines(&[line("A", -500_000, "10", Some(-50_000))]);
        assert!(dec);
        assert_eq!(
            (out[0].line.amount, out[0].line.vat_amount),
            (500_000, Some(50_000))
        );
        assert_eq!(notes.len(), 1);
    }

    #[test]
    fn buyer_tax_code_is_compared_on_ten_digits() {
        assert!(buyer_mismatch("0188888888", "0199999999"));
        assert!(!buyer_mismatch("0199999999-001", "0199999999"));
        assert!(!buyer_mismatch("0199999999001", "0199999999"));
        assert!(!buyer_mismatch("", "0199999999"));
        assert!(!buyer_mismatch("0188888888", ""));
    }
}
