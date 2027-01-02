use super::*;

pub fn trial_balance_xlsx(h: &Header, tb: &TrialBalance) -> Result<Vec<u8>, AppError> {
    let mut wb = Workbook::new();
    let ws = wb.add_worksheet();
    let st = styles();
    ws.set_name("Cân đối số phát sinh").map_err(xe)?;
    let mut r = head(
        ws,
        &st,
        h,
        &[10.0, 40.0, 16.0, 16.0, 16.0, 16.0, 16.0, 16.0],
    )
    .map_err(xe)?;
    headers(
        ws,
        &st,
        r,
        &[
            "Số hiệu TK",
            "Tên tài khoản",
            "Dư đầu kỳ Nợ",
            "Dư đầu kỳ Có",
            "Phát sinh Nợ",
            "Phát sinh Có",
            "Dư cuối kỳ Nợ",
            "Dư cuối kỳ Có",
        ],
    )
    .map_err(xe)?;
    r += 1;
    for row in &tb.rows {
        ws.write_string_with_format(r, 0, &row.code, &st.text)
            .map_err(xe)?;
        ws.write_string_with_format(r, 1, &row.name, &st.text)
            .map_err(xe)?;
        let a = &row.amounts;
        for (i, v) in [
            a.open_debit,
            a.open_credit,
            a.period_debit,
            a.period_credit,
            a.close_debit,
            a.close_credit,
        ]
        .into_iter()
        .enumerate()
        {
            ws.write_money(r, u16::try_from(i + 2).unwrap_or(0), v, &st.num)
                .map_err(xe)?;
        }
        r += 1;
    }
    ws.write_string_with_format(r, 0, "", &st.text)
        .map_err(xe)?;
    ws.write_string_with_format(r, 1, "Cộng", &st.text)
        .map_err(xe)?;
    let t = &tb.totals;
    for (i, v) in [
        t.open_debit,
        t.open_credit,
        t.period_debit,
        t.period_credit,
        t.close_debit,
        t.close_credit,
    ]
    .into_iter()
    .enumerate()
    {
        ws.write_money(r, u16::try_from(i + 2).unwrap_or(0), v, &st.num_bold)
            .map_err(xe)?;
    }
    wb.save_to_buffer().map_err(xe)
}

pub fn journal_xlsx(h: &Header, j: &Journal) -> Result<Vec<u8>, AppError> {
    let mut wb = Workbook::new();
    let ws = wb.add_worksheet();
    let st = styles();
    ws.set_name("Nhật ký chung").map_err(xe)?;
    let mut r = head(ws, &st, h, &[8.0, 12.0, 14.0, 12.0, 40.0, 10.0, 16.0, 16.0]).map_err(xe)?;
    headers(
        ws,
        &st,
        r,
        &[
            "Số BT",
            "Ngày ghi sổ",
            "Số chứng từ",
            "Ngày chứng từ",
            "Diễn giải",
            "Tài khoản",
            "Số tiền Nợ",
            "Số tiền Có",
        ],
    )
    .map_err(xe)?;
    r += 1;
    for x in &j.rows {
        ws.write_money(r, 0, x.entry_no, &st.num).map_err(xe)?;
        ws.write_string_with_format(r, 1, &x.posting_date, &st.text)
            .map_err(xe)?;
        ws.write_string_with_format(r, 2, x.voucher_no.as_deref().unwrap_or(""), &st.text)
            .map_err(xe)?;
        ws.write_string_with_format(r, 3, x.voucher_date.as_deref().unwrap_or(""), &st.text)
            .map_err(xe)?;
        ws.write_string_with_format(r, 4, &x.memo, &st.text)
            .map_err(xe)?;
        ws.write_string_with_format(r, 5, &x.account_code, &st.text)
            .map_err(xe)?;
        ws.write_money(r, 6, x.debit, &st.num).map_err(xe)?;
        ws.write_money(r, 7, x.credit, &st.num).map_err(xe)?;
        r += 1;
    }
    ws.write_string_with_format(r, 4, "Cộng", &st.text)
        .map_err(xe)?;
    ws.write_money(r, 6, j.total_debit, &st.num_bold)
        .map_err(xe)?;
    ws.write_money(r, 7, j.total_credit, &st.num_bold)
        .map_err(xe)?;
    wb.save_to_buffer().map_err(xe)
}

pub fn ledger_xlsx(h: &Header, l: &LedgerBook) -> Result<Vec<u8>, AppError> {
    let mut wb = Workbook::new();
    let ws = wb.add_worksheet();
    let st = styles();
    ws.set_name("Sổ Cái").map_err(xe)?;
    let mut r = head(ws, &st, h, &[8.0, 12.0, 14.0, 40.0, 10.0, 10.0, 16.0, 16.0]).map_err(xe)?;
    headers(
        ws,
        &st,
        r,
        &[
            "Số BT",
            "Ngày ghi sổ",
            "Số chứng từ",
            "Diễn giải",
            "Tài khoản",
            "TK đối ứng",
            "Số tiền Nợ",
            "Số tiền Có",
        ],
    )
    .map_err(xe)?;
    r += 1;
    ws.write_string_with_format(r, 3, "Số dư đầu kỳ", &st.text)
        .map_err(xe)?;
    ws.write_money(r, 6, l.open_debit, &st.num).map_err(xe)?;
    ws.write_money(r, 7, l.open_credit, &st.num).map_err(xe)?;
    r += 1;
    for x in &l.rows {
        ws.write_money(r, 0, x.entry_no, &st.num).map_err(xe)?;
        ws.write_string_with_format(r, 1, &x.posting_date, &st.text)
            .map_err(xe)?;
        ws.write_string_with_format(r, 2, x.voucher_no.as_deref().unwrap_or(""), &st.text)
            .map_err(xe)?;
        ws.write_string_with_format(r, 3, &x.memo, &st.text)
            .map_err(xe)?;
        ws.write_string_with_format(r, 4, &x.account_code, &st.text)
            .map_err(xe)?;
        ws.write_string_with_format(r, 5, x.contra_code.as_deref().unwrap_or(""), &st.text)
            .map_err(xe)?;
        ws.write_money(r, 6, x.debit, &st.num).map_err(xe)?;
        ws.write_money(r, 7, x.credit, &st.num).map_err(xe)?;
        r += 1;
    }
    for (label, d, c) in [
        ("Cộng phát sinh", l.period_debit, l.period_credit),
        ("Số dư cuối kỳ", l.close_debit, l.close_credit),
    ] {
        ws.write_string_with_format(r, 3, label, &st.text)
            .map_err(xe)?;
        ws.write_money(r, 6, d, &st.num_bold).map_err(xe)?;
        ws.write_money(r, 7, c, &st.num_bold).map_err(xe)?;
        r += 1;
    }
    wb.save_to_buffer().map_err(xe)
}

pub fn statement_xlsx(h: &Header, s: &StatementResult) -> Result<Vec<u8>, AppError> {
    let mut wb = Workbook::new();
    let ws = wb.add_worksheet();
    let st = styles();
    ws.set_name(&s.code).map_err(xe)?;
    let mut r = head(ws, &st, h, &[10.0, 60.0, 20.0, 20.0]).map_err(xe)?;
    ws.write_string(
        5,
        0,
        format!(
            "Gói quy tắc {} {} — {}",
            s.rule_package, s.rule_package_version, s.review_status
        ),
    )
    .map_err(xe)?;
    if let Some(note) = &s.simulated {
        ws.write_string_with_format(r, 0, note, &Format::new().set_bold())
            .map_err(xe)?;
        r += 1;
    }
    let mut names: Vec<&str> = vec!["Mã số", "Chỉ tiêu"];
    names.extend(s.columns.iter().map(String::as_str));
    headers(ws, &st, r, &names).map_err(xe)?;
    r += 1;
    for row in s.rows.iter().filter(|x| !x.hidden) {
        let f = if row.level <= 1 {
            &st.num_bold
        } else {
            &st.num
        };
        ws.write_string_with_format(r, 0, &row.code, &st.text)
            .map_err(xe)?;
        let mut name_format = Format::new()
            .set_border(FormatBorder::Thin)
            .set_indent(row.level.saturating_sub(1));
        if row.level <= 1 {
            name_format = name_format.set_bold();
        }
        ws.write_string_with_format(r, 1, &row.name, &name_format)
            .map_err(xe)?;
        for (i, v) in row.values.iter().enumerate() {
            ws.write_money(r, u16::try_from(i + 2).unwrap_or(0), *v, f)
                .map_err(xe)?;
        }
        r += 1;
    }
    wb.save_to_buffer().map_err(xe)
}

pub fn invoice_list_xlsx(h: &Header, l: &crate::vat::InvoiceList) -> Result<Vec<u8>, AppError> {
    let mut wb = Workbook::new();
    let ws = wb.add_worksheet();
    let st = styles();
    ws.set_name(if l.direction == "input" {
        "Bang ke dau vao"
    } else {
        "Bang ke dau ra"
    })
    .map_err(xe)?;
    let mut r = head(
        ws,
        &st,
        h,
        &[
            12.0, 14.0, 12.0, 8.0, 10.0, 12.0, 14.0, 30.0, 8.0, 16.0, 16.0,
        ],
    )
    .map_err(xe)?;
    headers(
        ws,
        &st,
        r,
        &[
            "Ngày ghi sổ",
            "Số chứng từ",
            "Ngày hóa đơn",
            "Mẫu số",
            "Ký hiệu",
            "Số hóa đơn",
            "MST",
            "Tên bên kia",
            "Thuế suất",
            "Giá chưa thuế",
            "Thuế GTGT",
        ],
    )
    .map_err(xe)?;
    r += 1;
    for x in &l.rows {
        for (i, v) in [
            &x.posting_date,
            &x.voucher_no,
            &x.invoice_date,
            &x.form_no,
            &x.series,
            &x.number,
            &x.party_tax_code,
            &x.party_name,
            &x.vat_code,
        ]
        .into_iter()
        .enumerate()
        {
            ws.write_string_with_format(r, u16::try_from(i).unwrap_or(0), v, &st.text)
                .map_err(xe)?;
        }
        ws.write_money(r, 9, x.base, &st.num).map_err(xe)?;
        ws.write_money(r, 10, x.vat, &st.num).map_err(xe)?;
        r += 1;
    }
    ws.write_string_with_format(r, 7, "Cộng", &st.text)
        .map_err(xe)?;
    ws.write_money(r, 9, l.total_base, &st.num_bold)
        .map_err(xe)?;
    ws.write_money(r, 10, l.total_vat, &st.num_bold)
        .map_err(xe)?;
    r += 1;
    ws.write_string_with_format(r, 7, "Phát sinh TK thuế trên sổ cái", &st.text)
        .map_err(xe)?;
    ws.write_money(r, 10, l.ledger_vat, &st.num).map_err(xe)?;
    r += 1;
    ws.write_string_with_format(r, 7, "Chênh lệch (bảng kê - sổ cái)", &st.text)
        .map_err(xe)?;
    ws.write_money(r, 10, l.difference, &st.num_bold)
        .map_err(xe)?;
    let ticked = |x: &crate::vat::InvoiceRow| {
        x.deduction
            .clone()
            .filter(|d| *d != crate::vat::InvoiceDeduction::default())
    };
    if l.rows.iter().any(|x| ticked(x).is_some()) {
        let top = 6u32;
        ws.write_string_with_format(top, 11, "Kế toán quyết định", &st.head)
            .map_err(xe)?;
        ws.write_string_with_format(top, 12, "Điều kiện đã xét", &st.head)
            .map_err(xe)?;
        ws.set_column_width(11, 22.0).map_err(xe)?;
        ws.set_column_width(12, 70.0).map_err(xe)?;
        for (i, x) in l.rows.iter().enumerate() {
            let Some(d) = ticked(x) else { continue };
            let row = top + 1 + u32::try_from(i).unwrap_or(0);
            let decision = match d.decision.as_str() {
                "yes" => "Được khấu trừ",
                "no" => "Không được khấu trừ",
                _ => "Chưa xét",
            };
            ws.write_string_with_format(row, 11, decision, &st.text)
                .map_err(xe)?;
            ws.write_string_with_format(row, 12, d.summary(), &st.text)
                .map_err(xe)?;
        }
    }
    if !l.removed.is_empty() {
        r += 2;
        ws.write_string_with_format(r, 1, "Dòng đã bỏ (không cộng vào bảng kê)", &st.bold)
            .map_err(xe)?;
        for x in &l.removed {
            r += 1;
            for (i, v) in [(1u16, &x.voucher_no), (5, &x.number), (7, &x.party_name)] {
                ws.write_string_with_format(r, i, v, &st.text).map_err(xe)?;
            }
            ws.write_money(r, 9, x.base, &st.num).map_err(xe)?;
            ws.write_money(r, 10, x.vat, &st.num).map_err(xe)?;
        }
    }
    for w in &l.warnings {
        r += 1;
        ws.write_string(r, 0, w).map_err(xe)?;
    }
    ws.write_string_with_format(r + 2, 0, crate::qtt05::RESPONSIBILITY, &st.text)
        .map_err(xe)?;
    wb.save_to_buffer().map_err(xe)
}

pub fn dimension_xlsx(h: &Header, d: &DimensionReport) -> Result<Vec<u8>, AppError> {
    let mut wb = Workbook::new();
    let ws = wb.add_worksheet();
    let st = styles();
    ws.set_name("Theo chiều").map_err(xe)?;
    let mut r = head(ws, &st, h, &[14.0, 36.0, 12.0, 36.0, 16.0, 16.0]).map_err(xe)?;
    headers(
        ws,
        &st,
        r,
        &[
            &d.kind_label,
            "Tên",
            "Tài khoản",
            "Tên tài khoản",
            "Phát sinh Nợ",
            "Phát sinh Có",
        ],
    )
    .map_err(xe)?;
    r += 1;
    for g in &d.groups {
        for x in &g.rows {
            ws.write_string_with_format(r, 0, &g.code, &st.text)
                .map_err(xe)?;
            ws.write_string_with_format(r, 1, &g.name, &st.text)
                .map_err(xe)?;
            ws.write_string_with_format(r, 2, &x.account_code, &st.text)
                .map_err(xe)?;
            ws.write_string_with_format(r, 3, &x.account_name, &st.text)
                .map_err(xe)?;
            ws.write_money(r, 4, x.debit, &st.num).map_err(xe)?;
            ws.write_money(r, 5, x.credit, &st.num).map_err(xe)?;
            r += 1;
        }
        ws.write_string_with_format(r, 1, format!("Cộng {}", g.name), &st.bold)
            .map_err(xe)?;
        ws.write_money(r, 4, g.debit, &st.num_bold).map_err(xe)?;
        ws.write_money(r, 5, g.credit, &st.num_bold).map_err(xe)?;
        r += 1;
    }
    ws.write_string_with_format(r, 1, "Tổng cộng", &st.bold)
        .map_err(xe)?;
    ws.write_money(r, 4, d.total_debit, &st.num_bold)
        .map_err(xe)?;
    ws.write_money(r, 5, d.total_credit, &st.num_bold)
        .map_err(xe)?;
    wb.save_to_buffer().map_err(xe)
}
