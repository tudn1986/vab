use super::*;
use crate::cashbook::CashBook;
use vab_app::cashcount::CashCountView;

pub fn cash_book_xlsx(h: &Header, d: &CashBook) -> Result<Vec<u8>, AppError> {
    let mut wb = Workbook::new();
    let ws = wb.add_worksheet();
    let st = styles();
    ws.set_name("Sổ quỹ").map_err(xe)?;
    let mut r = head(ws, &st, h, &[8.0, 12.0, 14.0, 40.0, 10.0, 16.0, 16.0, 16.0]).map_err(xe)?;
    ws.write_string_with_format(
        r,
        0,
        format!("Sổ quỹ tiền mặt, TK {}", d.gl_account),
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
            "Thu",
            "Chi",
            "Tồn quỹ",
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
    ws.write_money(r, 5, d.total_receipt, &st.num_bold)
        .map_err(xe)?;
    ws.write_money(r, 6, d.total_payment, &st.num_bold)
        .map_err(xe)?;
    r += 1;
    ws.write_string_with_format(r, 3, "Số dư cuối kỳ", &st.bold)
        .map_err(xe)?;
    ws.write_money(r, 7, d.closing, &st.num_bold).map_err(xe)?;
    let ws2 = wb.add_worksheet();
    ws2.set_name("Ton-quy-cuoi-ngay").map_err(xe)?;
    let mut r2 = head(ws2, &st, h, &[14.0, 16.0, 16.0, 16.0]).map_err(xe)?;
    headers(ws2, &st, r2, &["Ngày", "Thu", "Chi", "Tồn quỹ cuối ngày"]).map_err(xe)?;
    r2 += 1;
    for x in &d.days {
        ws2.write_string_with_format(r2, 0, &x.date, &st.text)
            .map_err(xe)?;
        ws2.write_money(r2, 1, x.receipt, &st.num).map_err(xe)?;
        ws2.write_money(r2, 2, x.payment, &st.num).map_err(xe)?;
        ws2.write_money(r2, 3, x.closing, &st.num).map_err(xe)?;
        r2 += 1;
    }
    wb.save_to_buffer().map_err(xe)
}

pub fn cash_count_xlsx(h: &Header, v: &CashCountView) -> Result<Vec<u8>, AppError> {
    let mut wb = Workbook::new();
    let ws = wb.add_worksheet();
    let st = styles();
    ws.set_name("Bien-ban-kiem-ke-quy").map_err(xe)?;
    let mut r = head(ws, &st, h, &[18.0, 14.0, 20.0, 40.0]).map_err(xe)?;
    let status = match v.status.as_str() {
        "draft" => "bản nháp, chưa chốt",
        "confirmed" => "đã chốt",
        _ => "đã hủy",
    };
    for line in [
        format!("Biên bản kiểm kê quỹ số {} ({status})", v.count_no),
        format!("Ngày kiểm kê: {} — tài khoản quỹ {}", v.date, v.gl_account),
    ] {
        ws.write_string_with_format(r, 0, line, &st.bold)
            .map_err(xe)?;
        r += 1;
    }
    headers(ws, &st, r, &["Mệnh giá", "Số tờ", "Thành tiền", ""]).map_err(xe)?;
    r += 1;
    for d in &v.denominations {
        ws.write_money(r, 0, d.denom, &st.num).map_err(xe)?;
        ws.write_money(r, 1, d.qty, &st.num).map_err(xe)?;
        ws.write_money(r, 2, d.denom * d.qty, &st.num).map_err(xe)?;
        r += 1;
    }
    if v.other_amount != 0 {
        ws.write_string_with_format(r, 0, "Không kê mệnh giá", &st.text)
            .map_err(xe)?;
        ws.write_money(r, 2, v.other_amount, &st.num).map_err(xe)?;
        r += 1;
    }
    for (label, amount) in [
        ("Tổng số tiền đếm được", v.counted),
        ("Số dư theo sổ quỹ", v.book_balance),
        ("Chênh lệch (thừa +, thiếu −)", v.difference),
    ] {
        ws.write_string_with_format(r, 0, label, &st.bold)
            .map_err(xe)?;
        ws.write_money(r, 2, amount, &st.num_bold).map_err(xe)?;
        r += 1;
    }
    for (label, text) in [
        ("Nguyên nhân chênh lệch", &v.explanation),
        ("Hướng xử lý", &v.resolution),
        ("Chứng từ ghi sổ", &v.voucher_no.clone().unwrap_or_default()),
    ] {
        if !text.is_empty() {
            ws.write_string_with_format(r, 0, label, &st.bold)
                .map_err(xe)?;
            ws.write_string_with_format(r, 1, text, &st.text)
                .map_err(xe)?;
            r += 1;
        }
    }
    for (label, name) in [
        ("Người kiểm kê", &v.counter),
        ("Thủ quỹ", &v.treasurer),
        ("Kế toán", &v.accountant),
    ] {
        ws.write_string_with_format(r, 0, label, &st.bold)
            .map_err(xe)?;
        ws.write_string_with_format(r, 1, name, &st.text)
            .map_err(xe)?;
        r += 1;
    }
    wb.save_to_buffer().map_err(xe)
}
