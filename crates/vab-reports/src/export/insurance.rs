use super::*;

pub fn insurance_changes_xlsx(
    h: &Header,
    v: &vab_app::payroll::InsuranceChangeView,
) -> Result<Vec<u8>, AppError> {
    let mut wb = Workbook::new();
    let st = styles();
    let ws = wb.add_worksheet();
    ws.set_name("Bien-dong-BHXH").map_err(xe)?;
    let mut r = head(
        ws,
        &st,
        h,
        &[
            5.0, 10.0, 26.0, 14.0, 16.0, 18.0, 16.0, 16.0, 12.0, 12.0, 30.0, 30.0,
        ],
    )
    .map_err(xe)?;
    ws.write_string(
        4,
        0,
        format!(
            "{} — Tháng {} so với tháng {}",
            h.form,
            month_label(&v.month),
            month_label(&v.previous_month)
        ),
    )
    .map_err(xe)?;
    for w in &v.warnings {
        ws.write_string(5, 0, warning_vi(w)).map_err(xe)?;
    }
    headers(
        ws,
        &st,
        r,
        &[
            "STT",
            "Mã NV",
            "Họ và tên",
            "Mã số BHXH",
            "Số CCCD",
            "Loại biến động",
            "Mức lương đóng tháng trước",
            "Mức lương đóng tháng này",
            "BHTN tháng trước",
            "BHTN tháng này",
            "Lý do",
            "Ghi chú",
        ],
    )
    .map_err(xe)?;
    r += 1;
    let kind = |k: &str| match k {
        "increase" => "Tăng lao động",
        "decrease" => "Giảm lao động",
        _ => "Điều chỉnh mức đóng",
    };
    let yn = |b: bool| if b { "Có" } else { "Không" };
    for (i, x) in v.rows.iter().enumerate() {
        ws.write_money(r, 0, i64::try_from(i + 1).unwrap_or(0), &st.num)
            .map_err(xe)?;
        ws.write_string_with_format(r, 1, &x.code, &st.text)
            .map_err(xe)?;
        ws.write_string_with_format(r, 2, &x.name, &st.text)
            .map_err(xe)?;
        ws.write_string_with_format(r, 3, &x.bhxh_no, &st.text)
            .map_err(xe)?;
        ws.write_string_with_format(r, 4, &x.id_number, &st.text)
            .map_err(xe)?;
        ws.write_string_with_format(r, 5, kind(&x.kind), &st.text)
            .map_err(xe)?;
        ws.write_money(r, 6, x.from_salary, &st.num).map_err(xe)?;
        ws.write_money(r, 7, x.to_salary, &st.num).map_err(xe)?;
        ws.write_string_with_format(r, 8, yn(x.from_unemployment), &st.text)
            .map_err(xe)?;
        ws.write_string_with_format(r, 9, yn(x.to_unemployment), &st.text)
            .map_err(xe)?;
        ws.write_string_with_format(r, 10, &x.reason, &st.text)
            .map_err(xe)?;
        let note = x
            .warnings
            .iter()
            .map(|w| warning_vi(w))
            .collect::<Vec<_>>()
            .join("; ");
        ws.write_string_with_format(r, 11, note, &st.text)
            .map_err(xe)?;
        r += 1;
    }
    r += 1;
    let s = &v.summary;
    for (label, value) in [
        ("Tăng lao động", i64::from(s.increase)),
        ("Giảm lao động", i64::from(s.decrease)),
        ("Điều chỉnh mức đóng", i64::from(s.adjust)),
        (
            "Số người đóng bảo hiểm tháng trước",
            i64::from(s.insured_before),
        ),
        (
            "Số người đóng bảo hiểm tháng này",
            i64::from(s.insured_after),
        ),
        ("Quỹ lương đóng BHXH tháng trước", s.fund_before),
        ("Quỹ lương đóng BHXH tháng này", s.fund_after),
    ] {
        ws.write_string_with_format(r, 2, label, &st.text)
            .map_err(xe)?;
        ws.write_money(r, 3, value, &st.num_bold).map_err(xe)?;
        r += 1;
    }
    wb.save_to_buffer().map_err(xe)
}

pub(super) fn vi_date(d: &str) -> String {
    let mut it = d.splitn(3, '-');
    match (it.next(), it.next(), it.next()) {
        (Some(y), Some(m), Some(day)) if y.len() == 4 => format!("{day}/{m}/{y}"),
        _ => d.to_owned(),
    }
}

pub fn leaves_xlsx(
    h: &Header,
    leaves: &[vab_app::payroll::LeaveView],
) -> Result<Vec<u8>, AppError> {
    let mut wb = Workbook::new();
    let st = styles();
    let yn = |b: bool| if b { "Có" } else { "Không" };
    {
        let ws = wb.add_worksheet();
        ws.set_name("So-nghi-dai-ngay").map_err(xe)?;
        let mut r = head(
            ws,
            &st,
            h,
            &[5.0, 10.0, 26.0, 14.0, 12.0, 12.0, 14.0, 32.0, 30.0, 40.0],
        )
        .map_err(xe)?;
        headers(
            ws,
            &st,
            r,
            &[
                "STT",
                "Mã NV",
                "Họ và tên",
                "Loại nghỉ",
                "Từ ngày",
                "Đến ngày",
                "Số ngày làm việc nghỉ",
                "Tháng tạm dừng đóng bảo hiểm",
                "Ghi chú",
                "Cảnh báo",
            ],
        )
        .map_err(xe)?;
        r += 1;
        for (i, x) in leaves.iter().enumerate() {
            let days: u32 = x.months.iter().map(|m| m.working_days).sum();
            let suspended = x
                .months
                .iter()
                .filter(|m| m.suspended)
                .map(|m| month_label(&m.month))
                .collect::<Vec<_>>()
                .join(", ");
            ws.write_money(r, 0, i64::try_from(i + 1).unwrap_or(0), &st.num)
                .map_err(xe)?;
            ws.write_string_with_format(r, 1, &x.code, &st.text)
                .map_err(xe)?;
            ws.write_string_with_format(r, 2, &x.name, &st.text)
                .map_err(xe)?;
            ws.write_string_with_format(r, 3, &x.kind_label, &st.text)
                .map_err(xe)?;
            ws.write_string_with_format(r, 4, vi_date(&x.from_date), &st.text)
                .map_err(xe)?;
            ws.write_string_with_format(r, 5, vi_date(&x.to_date), &st.text)
                .map_err(xe)?;
            ws.write_money(r, 6, i64::from(days), &st.num).map_err(xe)?;
            ws.write_string_with_format(r, 7, suspended, &st.text)
                .map_err(xe)?;
            ws.write_string_with_format(r, 8, &x.note, &st.text)
                .map_err(xe)?;
            let warn = x
                .warnings
                .iter()
                .map(|w| leave_warning_vi(w))
                .collect::<Vec<_>>()
                .join("; ");
            ws.write_string_with_format(r, 9, warn, &st.text)
                .map_err(xe)?;
            r += 1;
        }
    }
    {
        let ws = wb.add_worksheet();
        ws.set_name("Theo-thang").map_err(xe)?;
        let mut r = head(
            ws,
            &st,
            h,
            &[10.0, 26.0, 14.0, 10.0, 16.0, 16.0, 16.0, 16.0, 16.0],
        )
        .map_err(xe)?;
        headers(
            ws,
            &st,
            r,
            &[
                "Mã NV",
                "Họ và tên",
                "Loại nghỉ",
                "Tháng",
                "Ngày làm việc nghỉ (đợt này)",
                "Tổng ngày nghỉ trong tháng",
                "Tạm dừng đóng bảo hiểm",
                "Bảng lương tháng",
                "Đã áp dụng vào dòng lương",
            ],
        )
        .map_err(xe)?;
        r += 1;
        for x in leaves {
            for m in &x.months {
                ws.write_string_with_format(r, 0, &x.code, &st.text)
                    .map_err(xe)?;
                ws.write_string_with_format(r, 1, &x.name, &st.text)
                    .map_err(xe)?;
                ws.write_string_with_format(r, 2, &x.kind_label, &st.text)
                    .map_err(xe)?;
                ws.write_string_with_format(r, 3, month_label(&m.month), &st.text)
                    .map_err(xe)?;
                ws.write_money(r, 4, i64::from(m.working_days), &st.num)
                    .map_err(xe)?;
                ws.write_money(r, 5, i64::from(m.total_days), &st.num)
                    .map_err(xe)?;
                ws.write_string_with_format(r, 6, yn(m.suspended), &st.text)
                    .map_err(xe)?;
                let run = match m.run_status.as_deref() {
                    Some("posted") => "Đã ghi sổ",
                    Some(_) => "Nháp",
                    None => "Chưa lập",
                };
                ws.write_string_with_format(r, 7, run, &st.text)
                    .map_err(xe)?;
                let applied = m.applied.map_or("—", yn);
                ws.write_string_with_format(r, 8, applied, &st.text)
                    .map_err(xe)?;
                r += 1;
            }
        }
    }
    wb.save_to_buffer().map_err(xe)
}

pub(super) fn leave_warning_vi(code: &str) -> &str {
    match code {
        "run_out_of_date" => "Bảng lương nháp chưa phản ánh đợt nghỉ: cần tính lại",
        "posted_run_differs" => "Bảng lương đã ghi sổ khác với sổ nghỉ (không tự đổi)",
        other => other,
    }
}

pub fn advances_xlsx(
    h: &Header,
    v: &vab_app::payroll::AdvanceRegister,
) -> Result<Vec<u8>, AppError> {
    let mut wb = Workbook::new();
    let st = styles();
    let ws = wb.add_worksheet();
    ws.set_name("So-tam-ung").map_err(xe)?;
    let mut r = head(ws, &st, h, &[5.0, 10.0, 26.0, 18.0, 16.0, 20.0, 12.0, 14.0]).map_err(xe)?;
    headers(
        ws,
        &st,
        r,
        &[
            "STT",
            "Mã NV",
            "Họ và tên",
            "Số dư TK 141",
            "Tạm ứng gần nhất",
            "Tạm ứng cũ nhất chưa thanh toán",
            "Số ngày",
            &format!("Quá hạn (> {} ngày)", v.overdue_days),
        ],
    )
    .map_err(xe)?;
    r += 1;
    for (i, x) in v.rows.iter().enumerate() {
        ws.write_money(r, 0, i64::try_from(i + 1).unwrap_or(0), &st.num)
            .map_err(xe)?;
        ws.write_string_with_format(r, 1, &x.code, &st.text)
            .map_err(xe)?;
        ws.write_string_with_format(r, 2, &x.name, &st.text)
            .map_err(xe)?;
        ws.write_money(r, 3, x.balance, &st.num).map_err(xe)?;
        ws.write_string_with_format(
            r,
            4,
            x.last_date.as_deref().map(vi_date).unwrap_or_default(),
            &st.text,
        )
        .map_err(xe)?;
        ws.write_string_with_format(
            r,
            5,
            x.oldest_date.as_deref().map(vi_date).unwrap_or_default(),
            &st.text,
        )
        .map_err(xe)?;
        match x.age_days {
            Some(d) => ws.write_money(r, 6, d, &st.num).map_err(xe)?,
            None => ws
                .write_string_with_format(r, 6, "", &st.text)
                .map_err(xe)?,
        };
        ws.write_string_with_format(r, 7, if x.overdue { "Quá hạn" } else { "" }, &st.text)
            .map_err(xe)?;
        r += 1;
    }
    r += 1;
    for (label, value) in [
        ("Tổng số dư tạm ứng", v.total),
        ("Trong đó quá hạn", v.overdue_total),
    ] {
        ws.write_string_with_format(r, 2, label, &st.text)
            .map_err(xe)?;
        ws.write_money(r, 3, value, &st.num_bold).map_err(xe)?;
        r += 1;
    }
    wb.save_to_buffer().map_err(xe)
}
