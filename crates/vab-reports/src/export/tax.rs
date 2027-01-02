use super::*;

pub fn gtgt01_xlsx(h: &Header, f: &crate::gtgt01::Gtgt01Form) -> Result<Vec<u8>, AppError> {
    let mut wb = Workbook::new();
    let ws = wb.add_worksheet();
    let st = styles();
    ws.set_name("01-GTGT").map_err(xe)?;
    let mut r = head(ws, &st, h, &[6.0, 78.0, 8.0, 20.0, 8.0, 20.0]).map_err(xe)?;
    ws.write_string(
        4,
        0,
        format!("{} — {} — {}", h.form, f.period_label, h.period),
    )
    .map_err(xe)?;
    ws.write_string(5, 0, &f.review).map_err(xe)?;
    headers(
        ws,
        &st,
        r,
        &[
            "STT",
            "Chỉ tiêu",
            "Mã",
            "Giá trị HHDV (chưa có thuế GTGT)",
            "Mã",
            "Số thuế GTGT",
        ],
    )
    .map_err(xe)?;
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
        for (col, cell) in [(2u16, &row.value), (4u16, &row.tax)] {
            let code = cell
                .as_ref()
                .filter(|c| !c.code.is_empty())
                .map_or_else(String::new, |c| format!("[{}]", c.code));
            ws.write_string_with_format(r, col, &code, &st.text)
                .map_err(xe)?;
            match cell {
                Some(c) if c.code == "21" => {
                    ws.write_string_with_format(
                        r,
                        col + 1,
                        if c.amount == 0 { "" } else { "X" },
                        &st.text,
                    )
                    .map_err(xe)?;
                }
                Some(c) => {
                    ws.write_money(r, col + 1, c.amount, &st.num).map_err(xe)?;
                }
                None => {
                    ws.write_string_with_format(r, col + 1, "", &st.text)
                        .map_err(xe)?;
                }
            }
        }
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
    ws.write_string_with_format(r + 2, 1, crate::qtt05::RESPONSIBILITY, &st.text)
        .map_err(xe)?;
    wb.save_to_buffer().map_err(xe)
}

pub fn kk05_xlsx(h: &Header, f: &crate::kk05::Kk05Form) -> Result<Vec<u8>, AppError> {
    let mut wb = Workbook::new();
    let st = styles();
    {
        let ws = wb.add_worksheet();
        ws.set_name("05-KK-TNCN").map_err(xe)?;
        let mut r = head(ws, &st, h, &[8.0, 88.0, 8.0, 22.0]).map_err(xe)?;
        ws.write_string(
            4,
            0,
            format!("{} — {} — Hạn nộp {}", h.form, f.period_label, f.deadline),
        )
        .map_err(xe)?;
        ws.write_string(5, 0, &f.review).map_err(xe)?;
        headers(ws, &st, r, &["STT", "Chỉ tiêu", "Mã", "Số người / Số tiền"]).map_err(xe)?;
        r += 1;
        for row in &f.rows {
            let label = if row.formula.is_empty() {
                row.label.clone()
            } else {
                format!("{} ({})", row.label, row.formula)
            };
            ws.write_string_with_format(r, 0, &row.stt, &st.text)
                .map_err(xe)?;
            ws.write_string_with_format(r, 1, &label, &st.text)
                .map_err(xe)?;
            if let Some(c) = &row.cell {
                ws.write_string_with_format(r, 2, format!("[{}]", c.code), &st.text)
                    .map_err(xe)?;
                ws.write_money(r, 3, c.amount, &st.num).map_err(xe)?;
            }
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
        ws.write_string_with_format(r + 2, 1, crate::qtt05::RESPONSIBILITY, &st.text)
            .map_err(xe)?;
    }
    {
        let ws = wb.add_worksheet();
        ws.set_name("Bang-ke-nguoi-lao-dong").map_err(xe)?;
        let names = [
            "Mã",
            "Họ tên",
            "Mã số thuế",
            "Chế độ khấu trừ",
            "Số tháng",
            "Thu nhập chịu thuế",
            "Thu nhập được miễn",
            "Bảo hiểm bắt buộc",
            "Giảm trừ gia cảnh",
            "Thu nhập tính thuế",
            "Thuế đã khấu trừ",
            "Thuộc diện khấu trừ",
        ];
        ws.write_string_with_format(
            0,
            0,
            format!(
                "Bảng đối chiếu người lao động — {} (không phải phụ lục của Thông tư)",
                f.period_label
            ),
            &st.bold,
        )
        .map_err(xe)?;
        for (i, w) in [
            10.0, 28.0, 16.0, 16.0, 9.0, 18.0, 18.0, 18.0, 18.0, 18.0, 18.0, 12.0,
        ]
        .iter()
        .enumerate()
        {
            ws.set_column_width(u16::try_from(i).unwrap_or(0), *w)
                .map_err(xe)?;
        }
        headers(ws, &st, 2, &names).map_err(xe)?;
        let mut r = 3;
        let mut sum = [0i64; 6];
        for p in &f.people {
            let mode = match p.pit_mode.as_str() {
                "progressive" => "Cư trú, biểu lũy tiến",
                "flat" => "Cư trú, 10 %",
                _ => "Không cư trú, 20 %",
            };
            for (c, v) in [&p.code, &p.name, &p.tax_code].iter().enumerate() {
                ws.write_string_with_format(r, u16::try_from(c).unwrap_or(0), v.as_str(), &st.text)
                    .map_err(xe)?;
            }
            ws.write_string_with_format(r, 3, mode, &st.text)
                .map_err(xe)?;
            ws.write_number_with_format(r, 4, f64::from(p.months), &st.num)
                .map_err(xe)?;
            let vals = [
                p.income,
                p.exempt,
                p.insurance,
                p.deduction,
                p.taxable,
                p.withheld,
            ];
            for (i, v) in vals.iter().enumerate() {
                ws.write_money(r, u16::try_from(5 + i).unwrap_or(5), *v, &st.num)
                    .map_err(xe)?;
                sum[i] += v;
            }
            ws.write_string_with_format(r, 11, if p.in_scope { "X" } else { "" }, &st.text)
                .map_err(xe)?;
            r += 1;
        }
        ws.write_string_with_format(r, 1, "Cộng", &st.bold)
            .map_err(xe)?;
        for (i, v) in sum.iter().enumerate() {
            ws.write_money(r, u16::try_from(5 + i).unwrap_or(5), *v, &st.num_bold)
                .map_err(xe)?;
        }
    }
    wb.save_to_buffer().map_err(xe)
}

pub(super) fn qtt05_appendix_sheet<T>(
    wb: &mut Workbook,
    st: &Styles,
    name: &str,
    year: i32,
    a: &crate::qtt05::Appendix<T>,
    values: impl Fn(&T) -> Vec<crate::qtt05::Val>,
) -> Result<(), XlsxError> {
    use crate::qtt05::Val;
    let ws = wb.add_worksheet();
    ws.set_name(name)?;
    ws.write_string_with_format(
        0,
        0,
        format!("{} — Phụ lục bảng kê {} — Năm {year}", a.title, a.form),
        &st.bold,
    )?;
    let names: Vec<String> = a
        .columns
        .iter()
        .map(|c| {
            if c.code.is_empty() {
                c.label.to_owned()
            } else {
                format!("{} [{}]", c.label, c.code)
            }
        })
        .collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    headers(ws, st, 2, &refs)?;
    for (i, c) in a.columns.iter().enumerate() {
        let w = match c.kind {
            "money" => 18.0,
            "flag" | "count" => 12.0,
            _ => 26.0,
        };
        ws.set_column_width(u16::try_from(i).unwrap_or(0), w)?;
    }
    let line = |ws: &mut Worksheet, r: u32, row: &T| -> Result<(), XlsxError> {
        for (i, v) in values(row).iter().enumerate() {
            let c = u16::try_from(i).unwrap_or(0);
            match v {
                Val::Text(t) => ws.write_string_with_format(r, c, t, &st.text)?,
                Val::Money(m) | Val::Count(m) => ws.write_money(r, c, *m, &st.num)?,
                Val::Flag(b) => {
                    ws.write_string_with_format(r, c, if *b { "X" } else { "" }, &st.text)?
                }
            };
        }
        Ok(())
    };
    let mut r = 3;
    for row in &a.rows {
        line(ws, r, row)?;
        r += 1;
    }
    if !a.rows.is_empty() && !a.totals.is_empty() {
        ws.write_string_with_format(r, 1, "Cộng", &st.bold)?;
        for (i, c) in a.columns.iter().enumerate() {
            if let Some(v) = a.totals.get(c.key) {
                ws.write_money(r, u16::try_from(i).unwrap_or(0), *v, &st.num_bold)?;
            }
        }
    }
    if !a.removed.is_empty() {
        r += 2;
        ws.write_string_with_format(r, 1, "Dòng đã bỏ (không cộng vào bảng kê)", &st.bold)?;
        for row in &a.removed {
            r += 1;
            line(ws, r, row)?;
        }
    }
    ws.write_string_with_format(r + 2, 1, crate::qtt05::RESPONSIBILITY, &st.text)?;
    Ok(())
}

pub fn qtt05_xlsx(h: &Header, f: &crate::qtt05::QttForm) -> Result<Vec<u8>, AppError> {
    let mut wb = Workbook::new();
    let st = styles();
    {
        let ws = wb.add_worksheet();
        ws.set_name("05-QTT-TNCN").map_err(xe)?;
        let mut r = head(ws, &st, h, &[8.0, 88.0, 8.0, 22.0]).map_err(xe)?;
        ws.write_string(
            4,
            0,
            format!("{} — Năm {} — Hạn nộp {}", h.form, f.year, f.deadline),
        )
        .map_err(xe)?;
        ws.write_string(5, 0, &f.review).map_err(xe)?;
        headers(ws, &st, r, &["STT", "Chỉ tiêu", "Mã", "Số người / Số tiền"]).map_err(xe)?;
        r += 1;
        for row in &f.rows {
            let label = if row.formula.is_empty() {
                row.label.clone()
            } else {
                format!("{} ({})", row.label, row.formula)
            };
            ws.write_string_with_format(r, 0, &row.stt, &st.text)
                .map_err(xe)?;
            ws.write_string_with_format(r, 1, &label, &st.text)
                .map_err(xe)?;
            if let Some(c) = &row.cell {
                ws.write_string_with_format(r, 2, format!("[{}]", c.code), &st.text)
                    .map_err(xe)?;
                ws.write_money(r, 3, c.amount, &st.num).map_err(xe)?;
            }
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
        ws.write_string_with_format(r + 2, 1, crate::qtt05::RESPONSIBILITY, &st.text)
            .map_err(xe)?;
    }
    qtt05_appendix_sheet(
        &mut wb,
        &st,
        "05-1-BK-QTT-TNCN",
        f.year,
        &f.appendix1,
        |r| r.values(),
    )
    .map_err(xe)?;
    qtt05_appendix_sheet(
        &mut wb,
        &st,
        "05-2-BK-QTT-TNCN",
        f.year,
        &f.appendix2,
        |r| r.values(),
    )
    .map_err(xe)?;
    qtt05_appendix_sheet(
        &mut wb,
        &st,
        "05-3-BK-QTT-TNCN",
        f.year,
        &f.appendix3,
        |r| r.values(),
    )
    .map_err(xe)?;
    wb.save_to_buffer().map_err(xe)
}
