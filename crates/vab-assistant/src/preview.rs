use crate::files::{self, Attachment};
use crate::mask::Masker;
use crate::sources::Sources;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Check {
    pub code: String,
    pub ok: bool,
    pub note: String,
    pub blocking: bool,
}

impl Check {
    pub fn new(code: &str, ok: bool, note: impl Into<String>, blocking: bool) -> Check {
        Check {
            code: code.into(),
            ok,
            note: note.into(),
            blocking,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PreviewLine {
    pub debit: String,
    pub credit: String,
    pub amount: i64,
    pub source: String,
    pub memo: String,
    pub debit_object: String,
    pub credit_object: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PreviewVoucher {
    pub voucher_type: String,
    pub date: String,
    pub memo: String,
    pub object: String,
    pub lines: Vec<PreviewLine>,
    pub total: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PreviewInvoice {
    pub direction: String,
    pub file_label: String,
    pub file_sha256: String,
    pub part: String,
    pub series: String,
    pub number: String,
    pub date: String,
    pub seller: String,
    pub seller_tax_code: String,
    pub buyer: String,
    pub buyer_tax_code: String,
    pub net: Option<i64>,
    pub vat: Option<i64>,
    pub gross: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Preview {
    pub kind: String,
    pub title: String,
    pub vouchers: Vec<PreviewVoucher>,
    pub invoices: Vec<PreviewInvoice>,
    pub checks: Vec<Check>,
    pub file_sha: Vec<String>,
    pub skill: String,
    pub preview_only: bool,
}

impl Preview {
    pub fn blocked(&self) -> bool {
        self.preview_only || self.checks.iter().any(|c| c.blocking && !c.ok)
    }
}

pub const VOUCHER_TYPES: &[&str] = &["PKT", "PT", "PC", "BC", "BN"];

pub fn norm_date(s: &str) -> Result<String, String> {
    let t = s.trim();
    let ok = |y: &str, m: &str, d: &str| -> Result<String, String> {
        let bad = || format!("Ngày \"{t}\" không hợp lệ.");
        let y: i32 = y.parse().map_err(|_| bad())?;
        let m: u8 = m.parse().map_err(|_| bad())?;
        let d: u8 = d.parse().map_err(|_| bad())?;
        let month = time::Month::try_from(m).map_err(|_| bad())?;
        time::Date::from_calendar_date(y, month, d).map_err(|_| bad())?;
        Ok(format!("{y:04}-{m:02}-{d:02}"))
    };
    let p: Vec<&str> = t.split(['-', '/']).collect();
    match p.as_slice() {
        [y, m, d] if y.len() == 4 => ok(y, m, d),
        [d, m, y] if y.len() == 4 => ok(y, m, d),
        _ => Err(format!("Ngày \"{t}\" phải dạng YYYY-MM-DD.")),
    }
}

fn s(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or("").trim().to_owned()
}

pub fn build_voucher(
    input: &Value,
    forced_type: Option<&str>,
    src: &Sources,
    m: &Masker,
) -> Result<(PreviewVoucher, Vec<Check>), String> {
    let vt = forced_type
        .map(str::to_owned)
        .unwrap_or_else(|| s(input, "loai").to_uppercase());
    if !VOUCHER_TYPES.contains(&vt.as_str()) {
        return Err(format!(
            "Loại chứng từ \"{vt}\" không lập được; dùng một trong {VOUCHER_TYPES:?}."
        ));
    }
    let date = norm_date(&s(input, "ngay"))?;
    let memo = m.mask_text(&s(input, "dien_giai"));
    if memo.is_empty() {
        return Err("Cần diễn giải chứng từ.".into());
    }
    let rows = input["dong"].as_array().cloned().unwrap_or_default();
    if rows.is_empty() {
        return Err("Chứng từ cần ít nhất một dòng.".into());
    }
    if rows.len() > 200 {
        return Err("Một chứng từ tối đa 200 dòng.".into());
    }
    let mut lines = Vec::new();
    let mut errs = Vec::new();
    for (i, r) in rows.iter().enumerate() {
        let src_key = s(r, "nguon");
        if src_key.is_empty() {
            errs.push(format!("Dòng {}: thiếu nguồn số tiền.", i + 1));
            continue;
        }
        let amount = match src.get(&src_key) {
            Ok(a) => a,
            Err(e) => {
                errs.push(format!("Dòng {}: {e}", i + 1));
                continue;
            }
        };
        if let Some(given) = r["so_tien"].as_i64()
            && given != amount
        {
            errs.push(format!(
                "Dòng {}: số tiền ghi {given} khác số của nguồn {src_key} ({amount}); VAB chỉ dùng số của nguồn.",
                i + 1
            ));
            continue;
        }
        if amount == 0 {
            continue;
        }
        if amount < 0 {
            errs.push(format!(
                "Dòng {}: số tiền âm ({amount}); đổi bên Nợ, Có.",
                i + 1
            ));
            continue;
        }
        let (no, co) = (s(r, "no"), s(r, "co"));
        if no.is_empty() || co.is_empty() {
            errs.push(format!("Dòng {}: cần cả tài khoản Nợ và Có.", i + 1));
            continue;
        }
        lines.push(PreviewLine {
            debit: no,
            credit: co,
            amount,
            source: src_key,
            memo: m.mask_text(&s(r, "dien_giai")),
            debit_object: s(r, "doi_tuong_no"),
            credit_object: s(r, "doi_tuong_co"),
        });
    }
    if !errs.is_empty() {
        return Err(errs.join(" "));
    }
    if lines.is_empty() {
        return Err("Mọi dòng đều bằng 0: không có gì để lập.".into());
    }
    let total: i64 = lines.iter().map(|l| l.amount).sum();
    let mut checks = vec![Check::new(
        "nguon",
        true,
        format!(
            "{} dòng, mỗi số tiền lần được về ô nguồn hoặc kết quả tính.",
            lines.len()
        ),
        true,
    )];
    let tn = s(input, "tong_nguon");
    if !tn.is_empty() {
        match src.get(&tn) {
            Ok(t) if t == total => checks.push(Check::new(
                "tong",
                true,
                format!("Tổng {total} khớp {tn}."),
                true,
            )),
            Ok(t) => checks.push(Check::new(
                "tong",
                false,
                format!(
                    "Tổng các dòng {total} khác {tn} = {t} (chênh {}).",
                    total - t
                ),
                true,
            )),
            Err(e) => return Err(e),
        }
    }
    Ok((
        PreviewVoucher {
            voucher_type: vt,
            date,
            memo,
            object: s(input, "doi_tuong"),
            lines,
            total,
        },
        checks,
    ))
}

pub fn build_bank(input: &Value, src: &Sources, m: &Masker) -> Result<Vec<PreviewVoucher>, String> {
    let bank = s(input, "tk_ngan_hang");
    if bank.is_empty() {
        return Err("Cần tài khoản tiền gửi (tk_ngan_hang), ví dụ 1121.".into());
    }
    let items = input["chung_tu"].as_array().cloned().unwrap_or_default();
    if items.is_empty() {
        return Err("Cần ít nhất một dòng sao kê trong chung_tu.".into());
    }
    let mut out = Vec::new();
    let mut errs = Vec::new();
    for (i, it) in items.iter().enumerate() {
        let thu = match s(it, "chieu").as_str() {
            "thu" => true,
            "chi" => false,
            x => {
                errs.push(format!(
                    "Dòng {}: chiều \"{x}\" phải là thu hoặc chi.",
                    i + 1
                ));
                continue;
            }
        };
        let other = s(it, "tk_doi_ung");
        let obj = s(it, "doi_tuong");
        let line = serde_json::json!({
            "no": if thu { bank.clone() } else { other.clone() },
            "co": if thu { other.clone() } else { bank.clone() },
            "nguon": s(it, "nguon"),
            "dien_giai": s(it, "dien_giai"),
            "doi_tuong_no": if thu { "" } else { obj.as_str() },
            "doi_tuong_co": if thu { obj.as_str() } else { "" },
        });
        let one = serde_json::json!({
            "ngay": s(it, "ngay"), "dien_giai": s(it, "dien_giai"), "doi_tuong": obj, "dong": [line],
        });
        match build_voucher(&one, Some(if thu { "BC" } else { "BN" }), src, m) {
            Ok((v, _)) => out.push(v),
            Err(e) => errs.push(format!("Dòng {}: {e}", i + 1)),
        }
    }
    if !errs.is_empty() {
        return Err(errs.join(" "));
    }
    Ok(out)
}

pub fn build_invoices(a: &Attachment, direction: &str) -> Result<Vec<PreviewInvoice>, String> {
    Ok(files::invoices(a)?
        .into_iter()
        .map(|(part, inv)| PreviewInvoice {
            direction: direction.into(),
            file_label: a.label.clone(),
            file_sha256: a.sha256.clone(),
            part,
            series: inv.series,
            number: inv.number,
            date: inv.date.unwrap_or_default(),
            seller: inv.seller_name,
            seller_tax_code: inv.seller_tax_code,
            buyer: inv.buyer_name,
            buyer_tax_code: inv.buyer_tax_code,
            net: inv.total_net,
            vat: inv.total_vat,
            gross: inv.total_gross,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn amounts_come_from_sources_only() {
        let mut src = Sources::default();
        src.put("T1:L!H1", Some("L!H1"), 1000);
        src.put("T1:L!H2", Some("L!H2"), 500);
        src.put("T1:L!H3", Some("L!H3"), 1500);
        let m = Masker::new(true, vec![]);
        let inp = json!({"loai":"PKT","ngay":"31/12/2026","dien_giai":"Lương","tong_nguon":"L!H3",
            "dong":[{"no":"622","co":"334","nguon":"L!H1"},{"no":"6421","co":"334","nguon":"L!H2"}]});
        let (v, c) = build_voucher(&inp, None, &src, &m).unwrap();
        assert_eq!(v.date, "2026-12-31");
        assert_eq!(v.total, 1500);
        assert!(c.iter().all(|x| x.ok));
        let bad = json!({"loai":"PKT","ngay":"2026-12-31","dien_giai":"x","dong":[{"no":"622","co":"334","nguon":"L!H9"}]});
        assert!(build_voucher(&bad, None, &src, &m).is_err());
        let lie = json!({"loai":"PKT","ngay":"2026-12-31","dien_giai":"x","dong":[{"no":"622","co":"334","nguon":"L!H1","so_tien":999}]});
        assert!(
            build_voucher(&lie, None, &src, &m)
                .unwrap_err()
                .contains("khác")
        );
        let off = json!({"loai":"PKT","ngay":"2026-12-31","dien_giai":"x","tong_nguon":"L!H1",
            "dong":[{"no":"622","co":"334","nguon":"L!H3"}]});
        let (_, c) = build_voucher(&off, None, &src, &m).unwrap();
        assert!(c.iter().any(|x| x.code == "tong" && !x.ok));
        let p = Preview {
            checks: c,
            ..Default::default()
        };
        assert!(p.blocked());
        let bank = json!({"tk_ngan_hang":"1121","chung_tu":[{"chieu":"thu","ngay":"2026-12-01","nguon":"L!H1","tk_doi_ung":"131","doi_tuong":"KH01","dien_giai":"Thu"}]});
        let b = build_bank(&bank, &src, &m).unwrap();
        assert_eq!(b[0].voucher_type, "BC");
        assert_eq!(b[0].lines[0].debit, "1121");
        assert_eq!(b[0].lines[0].credit_object, "KH01");
        assert!(norm_date("2026-02-30").is_err());
    }
}
