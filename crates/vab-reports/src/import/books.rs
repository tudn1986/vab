use super::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JournalRow {
    pub row: usize,
    pub voucher_type: String,
    pub number: String,
    pub date: Date,
    pub memo: String,
    pub debit: Option<String>,
    pub credit: Option<String>,
    pub amount: i64,
    pub debit_object: Option<String>,
    pub credit_object: Option<String>,
    pub line_memo: String,
}

pub fn parse_vouchers(bytes: &[u8]) -> Result<Vec<JournalRow>, AppError> {
    let (mut out, mut errs) = (Vec::new(), Errors::default());
    for (n, r) in rows(bytes, 10)? {
        let number = text(r.get(1));
        if number.is_empty() {
            errs.push(format!("Dòng {n}: thiếu số chứng từ."));
            continue;
        }
        let Some(date) = date_cell(r.get(2)) else {
            errs.push(format!(
                "Dòng {n}: ngày chứng từ không hợp lệ (dùng dd/MM/yyyy)."
            ));
            continue;
        };
        let opt = |i: usize| Some(text(r.get(i))).filter(|s| !s.is_empty());
        let (debit, credit) = (opt(4), opt(5));
        if debit.is_none() && credit.is_none() {
            errs.push(format!("Dòng {n}: phải có TK Nợ hoặc TK Có."));
            continue;
        }
        let Some(amount) = errs.number(n, "Số tiền", money(r.get(6), 0)) else {
            continue;
        };
        let Some(amount) = amount.filter(|a| *a > 0) else {
            errs.push(format!("Dòng {n}: số tiền phải là số nguyên dương."));
            continue;
        };
        let vt = text(r.first()).to_uppercase();
        out.push(JournalRow {
            row: n,
            voucher_type: if vt.is_empty() { "PKT".into() } else { vt },
            number,
            date,
            memo: text(r.get(3)),
            debit,
            credit,
            amount,
            debit_object: opt(7),
            credit_object: opt(8),
            line_memo: text(r.get(9)),
        });
    }
    if errs.is_empty() {
        Ok(out)
    } else {
        Err(fail(errs))
    }
}

pub fn parse_bank_statement(
    bytes: &[u8],
    minor: u8,
) -> Result<Vec<vab_app::bank::BankLineInput>, AppError> {
    let (mut out, mut errs) = (Vec::new(), Errors::default());
    for (n, r) in rows(bytes, 5)? {
        let Some(date) = date_cell(r.first()) else {
            errs.push(format!(
                "Dòng {n}: ngày giao dịch không hợp lệ (dùng dd/MM/yyyy)."
            ));
            continue;
        };
        let inn = errs.number(n, "Tiền vào", money(r.get(3), minor));
        let outt = errs.number(n, "Tiền ra", money(r.get(4), minor));
        let (Some(inn), Some(outt)) = (inn, outt) else {
            continue;
        };
        let (inn, outt) = (inn.unwrap_or(0), outt.unwrap_or(0));
        let amount = match (inn, outt) {
            (a, 0) if a > 0 => a,
            (0, b) if b > 0 => -b,
            _ => {
                errs.push(format!(
                    "Dòng {n}: mỗi dòng phải có đúng một trong hai cột tiền vào, tiền ra (lớn hơn 0)."
                ));
                continue;
            }
        };
        out.push(vab_app::bank::BankLineInput {
            date,
            description: text(r.get(1)),
            reference: text(r.get(2)),
            amount,
        });
    }
    if errs.is_empty() {
        Ok(out)
    } else {
        Err(fail(errs))
    }
}
