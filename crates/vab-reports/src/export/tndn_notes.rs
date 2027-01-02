use super::*;

pub fn tndn03_xlsx(h: &Header, f: &crate::tndn03::Tndn03Form) -> Result<Vec<u8>, AppError> {
    let mut wb = Workbook::new();
    let ws = wb.add_worksheet();
    let st = styles();
    ws.set_name("03-TNDN").map_err(xe)?;
    let mut r = head(ws, &st, h, &[8.0, 84.0, 8.0, 22.0, 18.0, 18.0]).map_err(xe)?;
    ws.write_string(4, 0, format!("{} — Năm {} — {}", h.form, f.year, h.period))
        .map_err(xe)?;
    ws.write_string(5, 0, &f.review).map_err(xe)?;
    headers(ws, &st, r, &["STT", "Chỉ tiêu", "Mã", "Số tiền"]).map_err(xe)?;
    r += 1;
    for row in &f.rows {
        let label = if row.formula.is_empty() {
            row.label.clone()
        } else {
            format!("{} ({})", row.label, row.formula)
        };
        let fmt = if row.kind == "heading" {
            &st.head
        } else {
            &st.text
        };
        ws.write_string_with_format(r, 0, &row.stt, fmt)
            .map_err(xe)?;
        ws.write_string_with_format(r, 1, &label, fmt).map_err(xe)?;
        if let Some(c) = &row.cell {
            ws.write_string_with_format(r, 2, format!("[{}]", c.code), &st.text)
                .map_err(xe)?;
            if c.unit == "bp" {
                ws.write_number(r, 3, rate_percent(c.amount)).map_err(xe)?;
            } else {
                ws.write_money(r, 3, c.amount, &st.num).map_err(xe)?;
            }
        }
        r += 1;
    }
    r += 1;
    ws.write_string_with_format(
        r,
        1,
        "Phụ lục 03-2/TNDN: chuyển lỗ (lỗ được chuyển tối đa 5 năm liên tục)",
        &st.bold,
    )
    .map_err(xe)?;
    r += 1;
    headers(
        ws,
        &st,
        r,
        &[
            "",
            "Năm phát sinh lỗ",
            "",
            "Số lỗ",
            "Đã bù các năm trước",
            "Bù trong năm quyết toán",
        ],
    )
    .map_err(xe)?;
    ws.write_string_with_format(r, 6, "Còn lại", &st.head)
        .map_err(xe)?;
    ws.write_string_with_format(r, 7, "Năm cuối được chuyển", &st.head)
        .map_err(xe)?;
    r += 1;
    for l in &f.losses {
        ws.write_string_with_format(r, 1, l.year.to_string(), &st.text)
            .map_err(xe)?;
        ws.write_money(r, 3, l.amount, &st.num).map_err(xe)?;
        ws.write_money(r, 4, l.used_before, &st.num).map_err(xe)?;
        ws.write_money(r, 5, l.used_now, &st.num).map_err(xe)?;
        ws.write_money(r, 6, l.remaining, &st.num).map_err(xe)?;
        ws.write_number(r, 7, f64::from(l.last_year)).map_err(xe)?;
        r += 1;
    }
    if !f.warnings.is_empty() {
        r += 1;
        ws.write_string_with_format(r, 1, "Lưu ý khi lập tờ khai", &st.bold)
            .map_err(xe)?;
        for w in &f.warnings {
            r += 1;
            ws.write_string(r, 1, w).map_err(xe)?;
        }
    }
    if !f.removed_losses.is_empty() {
        r += 1;
        ws.write_string_with_format(r, 1, "Năm lỗ người lập đã bỏ khỏi phụ lục", &st.bold)
            .map_err(xe)?;
        for l in &f.removed_losses {
            r += 1;
            ws.write_string_with_format(r, 1, l.year.to_string(), &st.text)
                .map_err(xe)?;
            ws.write_money(r, 3, l.amount, &st.num).map_err(xe)?;
        }
    }
    ws.write_string_with_format(r + 2, 1, crate::qtt05::RESPONSIBILITY, &st.text)
        .map_err(xe)?;
    wb.save_to_buffer().map_err(xe)
}

pub(super) fn write_note_tables(
    ws: &mut Worksheet,
    st: &Styles,
    mut r: u32,
    tables: &[crate::notes::NoteTable],
) -> Result<u32, XlsxError> {
    for t in tables {
        r += 1;
        ws.write_string_with_format(r, 0, format!("{} — {}", t.id, t.title), &st.bold)?;
        r += 1;
        ws.write_string(r, 0, t.hint)?;
        r += 1;
        let mut names = vec!["Chỉ tiêu", "Tài khoản"];
        names.extend(t.columns.iter().map(|c| c.label));
        headers(ws, st, r, &names)?;
        r += 1;
        for row in &t.rows {
            let (text, num) = match row.kind {
                "heading" | "total" => (&st.head, &st.num_bold),
                _ => (&st.text, &st.num),
            };
            ws.write_string_with_format(r, 0, &row.label, text)?;
            ws.write_string_with_format(r, 1, &row.account, &st.text)?;
            for (i, cell) in row.cells.iter().enumerate() {
                let col = u16::try_from(i + 2).unwrap_or(2);
                match cell {
                    Some(v) => {
                        ws.write_money(r, col, *v, num)?;
                    }
                    None => {
                        ws.write_string_with_format(r, col, "", &st.text)?;
                    }
                }
            }
            r += 1;
        }
    }
    Ok(r)
}

pub fn interim_notes_xlsx(
    h: &Header,
    f: &crate::notes_interim::InterimNotesForm,
) -> Result<Vec<u8>, AppError> {
    let mut wb = Workbook::new();
    let st = styles();
    let ws = wb.add_worksheet();
    ws.set_name("B09a-Phan-chu").map_err(xe)?;
    let wrap = Format::new().set_text_wrap().set_border(FormatBorder::Thin);
    let mut r = head(ws, &st, h, &[10.0, 60.0, 110.0]).map_err(xe)?;
    ws.write_string(5, 0, &f.review).map_err(xe)?;
    ws.write_string_with_format(
        r,
        0,
        format!("Kỳ báo cáo từ {} đến {}", f.from, f.to),
        &st.bold,
    )
    .map_err(xe)?;
    r += 1;
    headers(ws, &st, r, &["Mục", "Tên mục", "Nội dung"]).map_err(xe)?;
    r += 1;
    for it in &f.items {
        let fmt = if it.kind == "heading" {
            &st.head
        } else {
            &st.text
        };
        ws.write_string_with_format(r, 0, &it.code, fmt)
            .map_err(xe)?;
        let title = if it.applies.is_empty() {
            it.title.clone()
        } else {
            format!("{} ({})", it.title, it.applies)
        };
        ws.write_string_with_format(r, 1, title, fmt).map_err(xe)?;
        ws.write_string_with_format(r, 2, it.export_text(), &wrap)
            .map_err(xe)?;
        r += 1;
    }
    for w in &f.warnings {
        r += 1;
        ws.write_string(r, 0, w).map_err(xe)?;
    }
    let ws = wb.add_worksheet();
    ws.set_name("B09a-VI3-VCSH").map_err(xe)?;
    let r = head(ws, &st, h, &[70.0, 14.0, 20.0, 20.0, 20.0, 20.0]).map_err(xe)?;
    ws.write_string(5, 0, &f.review).map_err(xe)?;
    write_note_tables(ws, &st, r, &f.equity).map_err(xe)?;
    let ws = wb.add_worksheet();
    ws.set_name("B09a-VI5-VI6-CK").map_err(xe)?;
    let r = head(ws, &st, h, &[70.0, 30.0, 20.0, 20.0]).map_err(xe)?;
    ws.write_string(5, 0, &f.review).map_err(xe)?;
    write_note_tables(ws, &st, r, &f.securities).map_err(xe)?;
    wb.save_to_buffer().map_err(xe)
}

pub fn notes_xlsx(
    h: &Header,
    f: &crate::notes::NotesForm,
    text: Option<&crate::notes_text::NoteTextForm>,
) -> Result<Vec<u8>, AppError> {
    let mut wb = Workbook::new();
    let ws = wb.add_worksheet();
    let st = styles();
    ws.set_name("B09-DN").map_err(xe)?;
    let mut r = head(ws, &st, h, &[70.0, 14.0, 20.0, 20.0, 20.0, 20.0]).map_err(xe)?;
    ws.write_string(5, 0, &f.review).map_err(xe)?;
    r = write_note_tables(ws, &st, r, &f.tables).map_err(xe)?;
    if !f.warnings.is_empty() {
        r += 1;
        ws.write_string_with_format(r, 0, "Lưu ý", &st.bold)
            .map_err(xe)?;
        for w in &f.warnings {
            r += 1;
            ws.write_string(r, 0, w).map_err(xe)?;
        }
    }
    if let Some(t) = text {
        let ws = wb.add_worksheet();
        ws.set_name("B09-Phan-chu").map_err(xe)?;
        let wrap = Format::new().set_text_wrap().set_border(FormatBorder::Thin);
        let mut r = head(ws, &st, h, &[10.0, 60.0, 110.0]).map_err(xe)?;
        ws.write_string(5, 0, &t.review).map_err(xe)?;
        ws.write_string_with_format(
            r,
            0,
            format!("Phần chữ của thuyết minh — năm {}", t.year),
            &st.bold,
        )
        .map_err(xe)?;
        r += 1;
        headers(ws, &st, r, &["Mục", "Tên mục", "Nội dung"]).map_err(xe)?;
        r += 1;
        for it in &t.items {
            let fmt = if it.kind == "heading" {
                &st.head
            } else {
                &st.text
            };
            ws.write_string_with_format(r, 0, &it.code, fmt)
                .map_err(xe)?;
            ws.write_string_with_format(r, 1, &it.title, fmt)
                .map_err(xe)?;
            ws.write_string_with_format(r, 2, it.export_text(), &wrap)
                .map_err(xe)?;
            r += 1;
        }
    }
    wb.save_to_buffer().map_err(xe)
}

pub fn s61_xlsx(h: &Header, b: &crate::vat::S61Book) -> Result<Vec<u8>, AppError> {
    let mut wb = Workbook::new();
    let ws = wb.add_worksheet();
    let st = styles();
    ws.set_name("S61-DN").map_err(xe)?;
    let mut r = head(ws, &st, h, &[16.0, 12.0, 50.0, 18.0, 18.0]).map_err(xe)?;
    ws.write_string(5, 0, &b.review_status).map_err(xe)?;
    if let Some(note) = b.applicability_note {
        ws.write_string_with_format(4, 0, note, &st.bold)
            .map_err(xe)?;
    }
    headers(
        ws,
        &st,
        r,
        &[
            "A: Số hiệu chứng từ",
            "B: Ngày tháng",
            "C: Diễn giải",
            "1: Số thuế GTGT đã nộp",
            "2: Số thuế GTGT phải nộp",
        ],
    )
    .map_err(xe)?;
    r += 1;
    ws.write_string_with_format(r, 2, "Số dư đầu kỳ", &st.text)
        .map_err(xe)?;
    ws.write_money(r, 4, b.opening, &st.num).map_err(xe)?;
    r += 1;
    for x in &b.rows {
        ws.write_string_with_format(r, 0, &x.voucher_no, &st.text)
            .map_err(xe)?;
        ws.write_string_with_format(r, 1, &x.date, &st.text)
            .map_err(xe)?;
        ws.write_string_with_format(r, 2, &x.memo, &st.text)
            .map_err(xe)?;
        ws.write_money(r, 3, x.paid, &st.num).map_err(xe)?;
        ws.write_money(r, 4, x.payable, &st.num).map_err(xe)?;
        r += 1;
    }
    ws.write_string_with_format(r, 2, "Cộng số phát sinh trong kỳ", &st.text)
        .map_err(xe)?;
    ws.write_money(r, 3, b.total_paid, &st.num_bold)
        .map_err(xe)?;
    ws.write_money(r, 4, b.total_payable, &st.num_bold)
        .map_err(xe)?;
    r += 1;
    ws.write_string_with_format(r, 2, "Số dư cuối kỳ", &st.text)
        .map_err(xe)?;
    ws.write_money(r, 4, b.closing, &st.num_bold).map_err(xe)?;
    wb.save_to_buffer().map_err(xe)
}
