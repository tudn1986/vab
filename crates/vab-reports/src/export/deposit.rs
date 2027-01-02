use super::*;
use crate::deposit::{DepositBook, DepositSummary};

pub fn deposit_book_xlsx(h: &Header, d: &DepositBook) -> Result<Vec<u8>, AppError> {
    let mut wb = Workbook::new();
    let ws = wb.add_worksheet();
    let st = styles();
    ws.set_name("Sổ tiền gửi").map_err(xe)?;
    let mut r = head(ws, &st, h, &[8.0, 12.0, 14.0, 40.0, 10.0, 16.0, 16.0, 16.0]).map_err(xe)?;
    let a = &d.bank_account;
    ws.write_string_with_format(
        r,
        0,
        format!(
            "Tài khoản ngân hàng {} — {} {}{} (TK sổ {})",
            a.code,
            a.bank_name,
            a.number,
            if a.branch.is_empty() {
                String::new()
            } else {
                format!(", {}", a.branch)
            },
            a.gl_account
        ),
        &st.text,
    )
    .map_err(xe)?;
    r += 1;
    headers(
        ws,
        &st,
        r,
        &[
            "Số BT",
            "Ngày ghi sổ",
            "Số chứng từ",
            "Diễn giải",
            "TK đối ứng",
            "Gửi vào",
            "Rút ra",
            "Còn lại",
        ],
    )
    .map_err(xe)?;
    r += 1;
    ws.write_string_with_format(r, 3, "Số dư đầu kỳ", &st.text)
        .map_err(xe)?;
    ws.write_money(r, 7, d.opening, &st.num).map_err(xe)?;
    r += 1;
    for x in &d.rows {
        ws.write_money(r, 0, x.entry_no, &st.num).map_err(xe)?;
        ws.write_string_with_format(r, 1, &x.posting_date, &st.text)
            .map_err(xe)?;
        ws.write_string_with_format(r, 2, x.voucher_no.as_deref().unwrap_or(""), &st.text)
            .map_err(xe)?;
        ws.write_string_with_format(r, 3, &x.memo, &st.text)
            .map_err(xe)?;
        ws.write_string_with_format(r, 4, x.contra_code.as_deref().unwrap_or(""), &st.text)
            .map_err(xe)?;
        ws.write_money(r, 5, x.debit, &st.num).map_err(xe)?;
        ws.write_money(r, 6, x.credit, &st.num).map_err(xe)?;
        ws.write_money(r, 7, x.balance, &st.num).map_err(xe)?;
        r += 1;
    }
    ws.write_string_with_format(r, 3, "Cộng phát sinh", &st.bold)
        .map_err(xe)?;
    ws.write_money(r, 5, d.total_debit, &st.num_bold)
        .map_err(xe)?;
    ws.write_money(r, 6, d.total_credit, &st.num_bold)
        .map_err(xe)?;
    r += 1;
    ws.write_string_with_format(r, 3, "Số dư cuối kỳ", &st.bold)
        .map_err(xe)?;
    ws.write_money(r, 7, d.closing, &st.num_bold).map_err(xe)?;
    wb.save_to_buffer().map_err(xe)
}

pub fn deposit_summary_xlsx(h: &Header, d: &DepositSummary) -> Result<Vec<u8>, AppError> {
    let mut wb = Workbook::new();
    let ws = wb.add_worksheet();
    let st = styles();
    ws.set_name("Tiền gửi ngân hàng").map_err(xe)?;
    let mut r = head(
        ws,
        &st,
        h,
        &[14.0, 30.0, 22.0, 10.0, 16.0, 16.0, 16.0, 16.0],
    )
    .map_err(xe)?;
    headers(
        ws,
        &st,
        r,
        &[
            "Mã",
            "Ngân hàng",
            "Số tài khoản",
            "TK sổ",
            "Đầu kỳ",
            "Gửi vào",
            "Rút ra",
            "Cuối kỳ",
        ],
    )
    .map_err(xe)?;
    r += 1;
    for x in &d.rows {
        ws.write_string_with_format(r, 0, &x.code, &st.text)
            .map_err(xe)?;
        ws.write_string_with_format(r, 1, &x.bank_name, &st.text)
            .map_err(xe)?;
        ws.write_string_with_format(r, 2, &x.number, &st.text)
            .map_err(xe)?;
        ws.write_string_with_format(r, 3, &x.gl_account, &st.text)
            .map_err(xe)?;
        ws.write_money(r, 4, x.opening, &st.num).map_err(xe)?;
        ws.write_money(r, 5, x.debit, &st.num).map_err(xe)?;
        ws.write_money(r, 6, x.credit, &st.num).map_err(xe)?;
        ws.write_money(r, 7, x.closing, &st.num).map_err(xe)?;
        r += 1;
    }
    for (label, v, bold) in [
        (
            "Chưa gắn tài khoản ngân hàng (các TK 112 còn lại)",
            &d.rest,
            false,
        ),
        ("Cộng TK 112 theo sổ cái", &d.total, true),
    ] {
        let (t, n) = if bold {
            (&st.bold, &st.num_bold)
        } else {
            (&st.text, &st.num)
        };
        ws.write_string_with_format(r, 1, label, t).map_err(xe)?;
        ws.write_money(r, 4, v.opening, n).map_err(xe)?;
        ws.write_money(r, 5, v.debit, n).map_err(xe)?;
        ws.write_money(r, 6, v.credit, n).map_err(xe)?;
        ws.write_money(r, 7, v.closing, n).map_err(xe)?;
        r += 1;
    }
    wb.save_to_buffer().map_err(xe)
}
