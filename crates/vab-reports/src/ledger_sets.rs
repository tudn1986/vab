use crate::books::{BookOptions, LedgerBook, general_ledger};
use serde::Serialize;
use time::Date;
use vab_app::AppError;
use vab_app::ledger_read::LedgerRead;
use vab_domain::dates::format_date;

pub const S35_NOTE: &str = "DRAFT: Sổ chi tiết bán hàng (S35-DN) gom Sổ Cái các tài khoản 511 và 521. Doanh thu và giảm trừ không tính các dòng kết chuyển sang 911. Chưa tách theo mặt hàng vì sổ cái chưa lưu mặt hàng trên từng dòng. Chờ chuyên gia kế toán duyệt.";
pub const S36_NOTE: &str = "DRAFT: Sổ chi phí sản xuất, kinh doanh (S36-DN) gom Sổ Cái các tài khoản chi phí (mặc định 621, 622, 627, 154, 641, 642). Chi phí phát sinh không tính các dòng kết chuyển sang 911 hoặc 154. Riêng TK 154 không tính phần nhận từ các TK 621, 622, 623, 627 đã có trong sổ (đã cộng ở TK đó) và không trừ giá trị sản phẩm hoàn thành (155, 157, 632). Chờ chuyên gia kế toán duyệt.";

pub const S36_ACCOUNTS: [&str; 6] = ["621", "622", "627", "154", "641", "642"];
pub const S35_ACCOUNTS: [&str; 2] = ["511", "521"];

const MAX_ACCOUNTS: usize = 12;

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct SetSection {
    pub account: String,
    pub name: String,
    pub book: LedgerBook,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct SetSummary {
    pub label: String,
    pub amount: i64,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct LedgerSetBook {
    pub form: String,
    pub from: String,
    pub to: String,
    pub sections: Vec<SetSection>,
    pub summary: Vec<SetSummary>,
    pub note: String,
}

fn valid_account(a: &str) -> bool {
    (3..=8).contains(&a.len()) && a.bytes().all(|b| b.is_ascii_digit())
}

pub fn parse_accounts(list: &str) -> Result<Vec<String>, AppError> {
    let mut out: Vec<String> = Vec::new();
    for a in list.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        if !valid_account(a) {
            return Err(AppError::bad_request(
                "invalid_input",
                "Mã tài khoản phải gồm 3 đến 8 chữ số, cách nhau bằng dấu phẩy.",
            ));
        }
        if !out.iter().any(|x| x == a) {
            out.push(a.to_owned());
        }
    }
    if out.len() > MAX_ACCOUNTS {
        return Err(AppError::bad_request(
            "invalid_input",
            "Một sổ gom tối đa 12 tài khoản.",
        ));
    }
    Ok(out)
}

fn is_closing(contra: &Option<String>, prefixes: &[&str]) -> bool {
    contra
        .as_deref()
        .is_some_and(|c| prefixes.iter().any(|p| c.starts_with(p)))
}

fn net_debit(book: &LedgerBook, closing: &[&str]) -> i64 {
    book.rows
        .iter()
        .filter(|r| !is_closing(&r.contra_code, closing))
        .map(|r| r.debit - r.credit)
        .sum()
}

pub(crate) async fn sections<R: LedgerRead>(
    r: &R,
    accounts: &[String],
    from: Date,
    to: Date,
) -> Result<Vec<SetSection>, AppError> {
    let nodes = r.accounts().await?;
    let mut out = Vec::new();
    for a in accounts {
        let book = general_ledger(r, a, from, to, BookOptions::default()).await?;
        let empty = book.rows.is_empty() && book.open_debit == 0 && book.open_credit == 0;
        if empty {
            continue;
        }
        let name = nodes
            .iter()
            .find(|n| n.code == *a)
            .map(|n| n.name.clone())
            .unwrap_or_default();
        out.push(SetSection {
            account: a.clone(),
            name,
            book,
        });
    }
    Ok(out)
}

pub async fn sales_book<R: LedgerRead>(
    r: &R,
    from: Date,
    to: Date,
) -> Result<LedgerSetBook, AppError> {
    let accounts: Vec<String> = S35_ACCOUNTS.iter().map(|s| (*s).to_owned()).collect();
    let sections = sections(r, &accounts, from, to).await?;
    let mut revenue = 0i64;
    let mut deductions = 0i64;
    for s in &sections {
        let n = net_debit(&s.book, &["911"]);
        if s.account.starts_with("511") {
            revenue -= n;
        } else {
            deductions += n;
        }
    }
    Ok(LedgerSetBook {
        form: "S35-DN".to_owned(),
        from: format_date(from),
        to: format_date(to),
        sections,
        summary: vec![
            SetSummary {
                label: "Doanh thu bán hàng và cung cấp dịch vụ (511)".to_owned(),
                amount: revenue,
            },
            SetSummary {
                label: "Các khoản giảm trừ doanh thu (521)".to_owned(),
                amount: deductions,
            },
            SetSummary {
                label: "Doanh thu thuần".to_owned(),
                amount: revenue - deductions,
            },
        ],
        note: S35_NOTE.to_owned(),
    })
}

fn not_incurred<'a>(account: &str, list: &'a [String]) -> Vec<&'a str> {
    let mut out = vec!["911", "154"];
    if account.starts_with("154") {
        out.extend(["155", "157", "632"]);
        out.extend(list.iter().map(String::as_str).filter(|a| {
            ["621", "622", "623", "627"]
                .iter()
                .any(|p| a.starts_with(p))
        }));
    }
    out
}

pub async fn expense_book<R: LedgerRead>(
    r: &R,
    accounts: &[String],
    from: Date,
    to: Date,
) -> Result<LedgerSetBook, AppError> {
    let list: Vec<String> = if accounts.is_empty() {
        S36_ACCOUNTS.iter().map(|s| (*s).to_owned()).collect()
    } else {
        accounts.to_vec()
    };
    let sections = sections(r, &list, from, to).await?;
    let mut summary = Vec::new();
    let mut total = 0i64;
    for s in &sections {
        let n = net_debit(&s.book, &not_incurred(&s.account, &list));
        total += n;
        summary.push(SetSummary {
            label: if s.name.is_empty() {
                format!("Chi phí phát sinh TK {}", s.account)
            } else {
                format!("Chi phí phát sinh TK {} · {}", s.account, s.name)
            },
            amount: n,
        });
    }
    summary.push(SetSummary {
        label: "Cộng chi phí phát sinh trong kỳ".to_owned(),
        amount: total,
    });
    Ok(LedgerSetBook {
        form: "S36-DN".to_owned(),
        from: format_date(from),
        to: format_date(to),
        sections,
        summary,
        note: S36_NOTE.to_owned(),
    })
}

pub const JOURNAL_NOTE: &str = "DRAFT: Sổ Nhật ký chuyên dùng gom từ Sổ Cái theo bên Nợ hoặc bên Có của tài khoản tiền (111, 112), phải thu (131) hoặc phải trả (331); mỗi dòng ghi sổ là một dòng nhật ký, kèm tài khoản đối ứng. Chờ chuyên gia kế toán duyệt cách trình bày.";

pub async fn special_journal<R: LedgerRead>(
    r: &R,
    kind: &str,
    from: Date,
    to: Date,
) -> Result<LedgerSetBook, AppError> {
    let (form, accounts, debit_side): (&str, &[&str], bool) = match kind {
        "receipts" => ("S03a1-DN", &["111", "112"], true),
        "payments" => ("S03a2-DN", &["111", "112"], false),
        "purchases" => ("S03a3-DN", &["331"], false),
        "sales" => ("S03a4-DN", &["131"], true),
        _ => {
            return Err(AppError::bad_request(
                "invalid_input",
                "Loại nhật ký phải là receipts, payments, purchases hoặc sales.",
            ));
        }
    };
    let list: Vec<String> = accounts.iter().map(|s| (*s).to_owned()).collect();
    let mut out: Vec<SetSection> = Vec::new();
    let mut summary = Vec::new();
    let mut total = 0i64;
    for sec in sections(r, &list, from, to).await? {
        let rows: Vec<_> = sec
            .book
            .rows
            .iter()
            .filter(|x| {
                if debit_side {
                    x.debit > 0
                } else {
                    x.credit > 0
                }
            })
            .cloned()
            .collect();
        if rows.is_empty() {
            continue;
        }
        let pd: i64 = rows.iter().map(|x| x.debit).sum();
        let pc: i64 = rows.iter().map(|x| x.credit).sum();
        let amount = if debit_side { pd } else { pc };
        total += amount;
        summary.push(SetSummary {
            label: if sec.name.is_empty() {
                format!("Cộng TK {}", sec.account)
            } else {
                format!("Cộng TK {} · {}", sec.account, sec.name)
            },
            amount,
        });
        out.push(SetSection {
            account: sec.account.clone(),
            name: sec.name.clone(),
            book: LedgerBook {
                account: sec.book.account.clone(),
                from: sec.book.from.clone(),
                to: sec.book.to.clone(),
                open_debit: 0,
                open_credit: 0,
                rows,
                period_debit: pd,
                period_credit: pc,
                close_debit: pd,
                close_credit: pc,
            },
        });
    }
    summary.push(SetSummary {
        label: "Cộng phát sinh trong kỳ".to_owned(),
        amount: total,
    });
    Ok(LedgerSetBook {
        form: form.to_owned(),
        from: format_date(from),
        to: format_date(to),
        sections: out,
        summary,
        note: JOURNAL_NOTE.to_owned(),
    })
}

pub const CASH_NOTE: &str = "DRAFT: Sổ kế toán chi tiết quỹ tiền mặt (S07a-DN) là Sổ Cái tài khoản 111 theo từng dòng ghi sổ, kèm tài khoản đối ứng; số dư tính cả bút toán đầu kỳ. Khác Sổ quỹ tiền mặt (S07-DN) ở chỗ liệt kê theo dòng nhật ký chứ không theo phiếu thu, phiếu chi. Chờ chuyên gia kế toán duyệt cách trình bày.";

pub async fn cash_detail<R: LedgerRead>(
    r: &R,
    from: Date,
    to: Date,
) -> Result<LedgerSetBook, AppError> {
    let list = vec!["111".to_owned()];
    let sections = sections(r, &list, from, to).await?;
    let mut summary = Vec::new();
    for s in &sections {
        let open = s.book.open_debit - s.book.open_credit;
        let close = s.book.close_debit - s.book.close_credit;
        summary.push(SetSummary {
            label: format!("TK {} · Số dư đầu kỳ", s.account),
            amount: open,
        });
        summary.push(SetSummary {
            label: format!("TK {} · Thu trong kỳ (phát sinh Nợ)", s.account),
            amount: s.book.period_debit,
        });
        summary.push(SetSummary {
            label: format!("TK {} · Chi trong kỳ (phát sinh Có)", s.account),
            amount: s.book.period_credit,
        });
        summary.push(SetSummary {
            label: format!("TK {} · Số dư cuối kỳ", s.account),
            amount: close,
        });
    }
    Ok(LedgerSetBook {
        form: "S07a-DN".to_owned(),
        from: format_date(from),
        to: format_date(to),
        sections,
        summary,
        note: CASH_NOTE.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_lists_are_checked() {
        assert_eq!(parse_accounts("621, 622,621").unwrap(), vec!["621", "622"]);
        assert!(parse_accounts("62a").is_err());
        assert!(parse_accounts("62").is_err());
        assert!(parse_accounts("").unwrap().is_empty());
    }

    #[test]
    fn rep_011_154_leaves_out_only_the_cost_accounts_of_the_same_book() {
        let list = |a: &[&str]| -> Vec<String> { a.iter().map(|s| (*s).to_owned()).collect() };
        let all = list(&S36_ACCOUNTS);
        assert_eq!(not_incurred("621", &all), ["911", "154"]);
        assert_eq!(
            not_incurred("154", &all),
            ["911", "154", "155", "157", "632", "621", "622", "627"]
        );
        assert_eq!(
            not_incurred("154", &list(&["154"])),
            ["911", "154", "155", "157", "632"]
        );
    }

    #[test]
    fn closing_lines_are_recognised_by_contra_prefix() {
        assert!(is_closing(&Some("9111".to_owned()), &["911"]));
        assert!(!is_closing(&Some("1111".to_owned()), &["911"]));
        assert!(!is_closing(&None, &["911"]));
    }
}
