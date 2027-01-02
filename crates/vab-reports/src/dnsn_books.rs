use crate::ledger_sets::{LedgerSetBook, SetSection, SetSummary, sections};
use time::Date;
use vab_app::AppError;
use vab_app::ledger_read::LedgerRead;
use vab_domain::dates::format_date;

pub struct DnsnForm {
    pub code: &'static str,
    pub name: &'static str,
    pub accounts: &'static [&'static str],
    kind: Kind,
}

#[derive(Clone, Copy)]
enum Kind {
    Revenue,
    RevenueExpense,
    Balances,
    Vat,
}

pub const DNSN_FORMS: [DnsnForm; 11] = [
    DnsnForm {
        code: "S1-DNSN",
        name: "Sổ doanh thu bán hàng hóa, dịch vụ (nộp thuế GTGT và TNDN theo tỷ lệ % trên doanh thu)",
        accounts: &["511"],
        kind: Kind::Revenue,
    },
    DnsnForm {
        code: "S2a-DNSN",
        name: "Sổ doanh thu bán hàng hóa, dịch vụ (thuế GTGT theo tỷ lệ %, TNDN theo thu nhập tính thuế)",
        accounts: &["511", "3331"],
        kind: Kind::Revenue,
    },
    DnsnForm {
        code: "S2b-DNSN",
        name: "Sổ chi tiết doanh thu, chi phí",
        accounts: &["511", "515", "711", "632", "635", "642", "811", "821"],
        kind: Kind::RevenueExpense,
    },
    DnsnForm {
        code: "S2c-DNSN",
        name: "Sổ chi tiết vật liệu, dụng cụ, sản phẩm, hàng hóa",
        accounts: &["152", "153", "154", "155", "156"],
        kind: Kind::Balances,
    },
    DnsnForm {
        code: "S2d-DNSN",
        name: "Sổ chi tiết tiền",
        accounts: &["111", "112"],
        kind: Kind::Balances,
    },
    DnsnForm {
        code: "S3a-DNSN",
        name: "Sổ doanh thu bán hàng hóa, dịch vụ (thuế GTGT khấu trừ, TNDN theo tỷ lệ % trên doanh thu)",
        accounts: &["511", "515", "711"],
        kind: Kind::Revenue,
    },
    DnsnForm {
        code: "S3b-DNSN",
        name: "Sổ theo dõi nghĩa vụ thuế GTGT",
        accounts: &["133", "3331"],
        kind: Kind::Vat,
    },
    DnsnForm {
        code: "S4a-DNSN",
        name: "Sổ chi tiết thanh toán công nợ",
        accounts: &["131", "331", "141", "138", "338"],
        kind: Kind::Balances,
    },
    DnsnForm {
        code: "S4b-DNSN",
        name: "Sổ tài sản cố định",
        accounts: &["211", "214"],
        kind: Kind::Balances,
    },
    DnsnForm {
        code: "S4c-DNSN",
        name: "Sổ theo dõi nghĩa vụ thuế khác",
        accounts: &[
            "3332", "3333", "3334", "3335", "3336", "3337", "3338", "3339",
        ],
        kind: Kind::Balances,
    },
    DnsnForm {
        code: "S4d-DNSN",
        name: "Sổ theo dõi vốn chủ sở hữu",
        accounts: &["411", "418", "421"],
        kind: Kind::Balances,
    },
];

pub const DNSN_NOTE: &str = "DRAFT: Sổ theo Thông tư 58/2026/TT-BTC gom Sổ Cái của nhóm tài khoản tương ứng (VAB vẫn ghi sổ kép theo hệ thống tài khoản TT 133 ở bên dưới). Doanh thu, chi phí không tính các dòng kết chuyển sang 911. Chờ chuyên gia kế toán duyệt cách trình bày.";

pub fn form(code: &str) -> Result<&'static DnsnForm, AppError> {
    DNSN_FORMS.iter().find(|f| f.code.eq_ignore_ascii_case(code)).ok_or_else(|| {
        AppError::bad_request("invalid_input", "Mẫu sổ phải là một trong S1-DNSN, S2a-DNSN, S2b-DNSN, S2c-DNSN, S2d-DNSN, S3a-DNSN, S3b-DNSN, S4a-DNSN, S4b-DNSN, S4c-DNSN, S4d-DNSN.")
    })
}

fn is_revenue(account: &str) -> bool {
    account.starts_with('5') || account.starts_with('7') || account.starts_with("333")
}

fn flows(s: &SetSection) -> (i64, i64) {
    let mut d = 0;
    let mut c = 0;
    for r in &s.book.rows {
        if r.contra_code
            .as_deref()
            .is_some_and(|x| x.starts_with("911"))
        {
            continue;
        }
        d += r.debit;
        c += r.credit;
    }
    (d, c)
}

fn label(s: &SetSection, what: &str) -> String {
    if s.name.is_empty() {
        format!("TK {} · {what}", s.account)
    } else {
        format!("TK {} {} · {what}", s.account, s.name)
    }
}

fn summarize(kind: Kind, secs: &[SetSection]) -> Vec<SetSummary> {
    let mut out = Vec::new();
    let item = |label: String, amount: i64| SetSummary { label, amount };
    match kind {
        Kind::Revenue => {
            let mut revenue = 0;
            for s in secs {
                let (d, c) = flows(s);
                let what = if s.account.starts_with("333") {
                    "Thuế GTGT đầu ra"
                } else {
                    "Doanh thu"
                };
                out.push(item(label(s, what), c - d));
                if !s.account.starts_with("333") {
                    revenue += c - d;
                }
            }
            out.push(item("Cộng doanh thu trong kỳ".to_owned(), revenue));
        }
        Kind::RevenueExpense => {
            let (mut revenue, mut expense) = (0, 0);
            for s in secs {
                let (d, c) = flows(s);
                if is_revenue(&s.account) {
                    revenue += c - d;
                    out.push(item(label(s, "Doanh thu, thu nhập"), c - d));
                } else {
                    expense += d - c;
                    out.push(item(label(s, "Chi phí"), d - c));
                }
            }
            out.push(item("Cộng doanh thu, thu nhập".to_owned(), revenue));
            out.push(item("Cộng chi phí".to_owned(), expense));
            out.push(item(
                "Chênh lệch doanh thu, thu nhập và chi phí".to_owned(),
                revenue - expense,
            ));
        }
        Kind::Balances => {
            for s in secs {
                let b = &s.book;
                out.push(item(label(s, "Số dư đầu kỳ"), b.open_debit - b.open_credit));
                out.push(item(label(s, "Phát sinh Nợ"), b.period_debit));
                out.push(item(label(s, "Phát sinh Có"), b.period_credit));
                out.push(item(
                    label(s, "Số dư cuối kỳ"),
                    b.close_debit - b.close_credit,
                ));
            }
        }
        Kind::Vat => {
            let (mut input, mut output, mut paid) = (0, 0, 0);
            for s in secs {
                if s.account.starts_with("133") {
                    input += s.book.period_debit;
                } else {
                    output += s.book.period_credit;
                    paid += s.book.period_debit;
                }
            }
            out.push(item(
                "Thuế GTGT đầu vào phát sinh (TK 133)".to_owned(),
                input,
            ));
            out.push(item(
                "Thuế GTGT đầu ra phát sinh (TK 3331)".to_owned(),
                output,
            ));
            out.push(item(
                "Thuế GTGT đã khấu trừ, đã nộp (Nợ TK 3331)".to_owned(),
                paid,
            ));
            out.push(item(
                "Thuế GTGT đầu ra trừ đầu vào trong kỳ".to_owned(),
                output - input,
            ));
        }
    }
    out
}

pub async fn dnsn_book<R: LedgerRead>(
    r: &R,
    code: &str,
    from: Date,
    to: Date,
) -> Result<LedgerSetBook, AppError> {
    let f = form(code)?;
    let list: Vec<String> = f.accounts.iter().map(|s| (*s).to_owned()).collect();
    let secs = sections(r, &list, from, to).await?;
    Ok(LedgerSetBook {
        form: f.code.to_owned(),
        from: format_date(from),
        to: format_date(to),
        summary: summarize(f.kind, &secs),
        sections: secs,
        note: format!("{} {}", f.name, DNSN_NOTE),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_form_is_found_and_unknown_ones_are_refused() {
        assert_eq!(DNSN_FORMS.len(), 11);
        assert_eq!(form("s2d-dnsn").unwrap().code, "S2d-DNSN");
        assert!(form("S99-DN").is_err());
        assert!(
            DNSN_FORMS
                .iter()
                .all(|f| !f.accounts.is_empty() && f.accounts.len() <= 12)
        );
    }
}
