use super::*;

pub(super) fn month_label(m: &str) -> String {
    match m.split_once('-') {
        Some((y, mm)) => format!("{mm}/{y}"),
        None => m.to_owned(),
    }
}

pub(super) fn warning_vi(code: &str) -> &str {
    match code {
        "below_min_wage" => "Lương đóng bảo hiểm dưới mức tối thiểu vùng",
        "net_negative" => "Thực lĩnh âm",
        "advance_over_balance" => "Trừ tạm ứng vượt số dư TK 141",
        "attendance_differs" => "Bảng công khác số trên bảng lương",
        "contract_changed" => "Lương hợp đồng đã đổi sau khi lập bảng",
        "partial_month" => "Làm không đủ tháng, chưa có bảng công",
        "full_unpaid_leave" => "Nghỉ không lương cả tháng, chưa có bảng công",
        "insurance_manual" => "Bảo hiểm do kế toán nhập",
        "insurance_check" => "Không làm việc từ 14 ngày, kiểm lại việc đóng bảo hiểm",
        "suspended_maternity" => "Nghỉ thai sản từ 14 ngày làm việc: không tính bảo hiểm tháng này",
        "suspended_sick" => "Nghỉ ốm đau từ 14 ngày làm việc: không tính bảo hiểm tháng này",
        "suspended_unpaid" => "Nghỉ không lương từ 14 ngày làm việc: không tính bảo hiểm tháng này",
        "missing_bhxh_no" => "Chưa có mã số BHXH",
        "no_previous_run" => {
            "Chưa có bảng lương tháng trước nên mọi người đang đóng đều tính là tăng mới"
        }
        other => other,
    }
}

pub fn payroll_xlsx(
    h: &Header,
    run: &vab_app::payroll::PayrollRunView,
) -> Result<Vec<u8>, AppError> {
    let mut wb = Workbook::new();
    let st = styles();
    let month = month_label(&run.month);
    let status = match run.status.as_str() {
        "draft" => "bảng nháp, chưa ghi sổ",
        "posted" => "đã ghi sổ",
        "cancelled" => "đã hủy",
        other => other,
    };
    {
        let ws = wb.add_worksheet();
        ws.set_name("Bang-thanh-toan-luong").map_err(xe)?;
        let mut r = head(
            ws,
            &st,
            h,
            &[
                5.0, 10.0, 26.0, 14.0, 14.0, 14.0, 15.0, 13.0, 12.0, 11.0, 11.0, 14.0, 15.0, 13.0,
                13.0, 13.0, 15.0, 18.0,
            ],
        )
        .map_err(xe)?;
        ws.write_string(4, 0, format!("{} — Tháng {month} ({status})", h.form))
            .map_err(xe)?;
        headers(
            ws,
            &st,
            r,
            &[
                "STT",
                "Mã NV",
                "Họ và tên",
                "Lương",
                "Thu nhập khác chịu thuế",
                "Thu nhập khác miễn thuế",
                "Tổng thu nhập",
                "BHXH (NLĐ)",
                "BHYT (NLĐ)",
                "BHTN (NLĐ)",
                "Đoàn phí",
                "Giảm trừ gia cảnh",
                "Thu nhập tính thuế",
                "Thuế TNCN",
                "Trừ tạm ứng",
                "Khấu trừ khác",
                "Thực lĩnh",
                "Ký nhận",
            ],
        )
        .map_err(xe)?;
        r += 1;
        for (i, l) in run.lines.iter().enumerate() {
            ws.write_money(r, 0, i64::try_from(i + 1).unwrap_or(0), &st.num)
                .map_err(xe)?;
            ws.write_string_with_format(r, 1, &l.code, &st.text)
                .map_err(xe)?;
            ws.write_string_with_format(r, 2, &l.name, &st.text)
                .map_err(xe)?;
            let values = [
                l.salary,
                l.taxable_other,
                l.exempt_other,
                l.gross,
                l.emp_bhxh,
                l.emp_bhyt,
                l.emp_bhtn,
                l.union_due,
                l.deduction,
                l.taxable,
                l.pit,
                l.advance,
                l.other_deduction,
                l.net,
            ];
            for (j, v) in values.iter().enumerate() {
                ws.write_money(r, u16::try_from(3 + j).unwrap_or(0), *v, &st.num)
                    .map_err(xe)?;
            }
            ws.write_string_with_format(r, 17, "", &st.text)
                .map_err(xe)?;
            r += 1;
        }
        let t = &run.totals;
        ws.write_string_with_format(r, 0, "", &st.text)
            .map_err(xe)?;
        ws.write_string_with_format(r, 1, "", &st.text)
            .map_err(xe)?;
        ws.write_string_with_format(r, 2, "Cộng", &st.text)
            .map_err(xe)?;
        let sum = |f: &dyn Fn(&vab_app::payroll::PayrollLineView) -> i64| -> i64 {
            run.lines.iter().map(f).sum()
        };
        let totals = [
            sum(&|l| l.salary),
            sum(&|l| l.taxable_other),
            sum(&|l| l.exempt_other),
            t.gross,
            t.emp_bhxh,
            t.emp_bhyt,
            t.emp_bhtn,
            t.union_due,
            sum(&|l| l.deduction),
            sum(&|l| l.taxable),
            t.pit,
            t.advance,
            t.other_deduction,
            t.net,
        ];
        for (j, v) in totals.iter().enumerate() {
            ws.write_money(r, u16::try_from(3 + j).unwrap_or(0), *v, &st.num_bold)
                .map_err(xe)?;
        }
        ws.write_string_with_format(r, 17, "", &st.text)
            .map_err(xe)?;
        if run.lines.iter().any(|l| !l.warnings.is_empty()) {
            r += 2;
            ws.write_string_with_format(r, 2, "Cảnh báo", &st.bold)
                .map_err(xe)?;
            for l in run.lines.iter().filter(|l| !l.warnings.is_empty()) {
                r += 1;
                let text: Vec<&str> = l.warnings.iter().map(|w| warning_vi(w)).collect();
                ws.write_string(r, 2, format!("{}: {}", l.code, text.join("; ")))
                    .map_err(xe)?;
            }
        }
    }
    {
        let ws = wb.add_worksheet();
        ws.set_name("Phan-don-vi").map_err(xe)?;
        let h2 = Header {
            title: "PHẦN CỦA ĐƠN VỊ VÀ TỔNG NỘP BẢO HIỂM".into(),
            ..h.clone()
        };
        let mut r = head(
            ws,
            &st,
            &h2,
            &[
                5.0, 10.0, 26.0, 15.0, 15.0, 13.0, 13.0, 13.0, 13.0, 15.0, 15.0,
            ],
        )
        .map_err(xe)?;
        ws.write_string(
            4,
            0,
            format!("Phần của đơn vị và tổng nộp bảo hiểm — Tháng {month} ({status})"),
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
                "Lương đóng BHXH, BHYT",
                "Lương đóng BHTN",
                "BHXH (đơn vị)",
                "TNLĐ-BNN (đơn vị)",
                "BHYT (đơn vị)",
                "BHTN (đơn vị)",
                "KPCĐ (đơn vị)",
                "Chi phí đơn vị",
            ],
        )
        .map_err(xe)?;
        r += 1;
        let mut tot = [0_i64; 8];
        for (i, l) in run.lines.iter().enumerate() {
            let cost = l.er_bhxh + l.er_tnld + l.er_bhyt + l.er_bhtn + l.er_kpcd;
            ws.write_money(r, 0, i64::try_from(i + 1).unwrap_or(0), &st.num)
                .map_err(xe)?;
            ws.write_string_with_format(r, 1, &l.code, &st.text)
                .map_err(xe)?;
            ws.write_string_with_format(r, 2, &l.name, &st.text)
                .map_err(xe)?;
            let values = [
                l.base_social,
                l.base_unemployment,
                l.er_bhxh,
                l.er_tnld,
                l.er_bhyt,
                l.er_bhtn,
                l.er_kpcd,
                cost,
            ];
            for (j, v) in values.iter().enumerate() {
                ws.write_money(r, u16::try_from(3 + j).unwrap_or(0), *v, &st.num)
                    .map_err(xe)?;
                tot[j] += *v;
            }
            r += 1;
        }
        ws.write_string_with_format(r, 0, "", &st.text)
            .map_err(xe)?;
        ws.write_string_with_format(r, 1, "", &st.text)
            .map_err(xe)?;
        ws.write_string_with_format(r, 2, "Cộng", &st.text)
            .map_err(xe)?;
        for (j, v) in tot.iter().enumerate() {
            ws.write_money(r, u16::try_from(3 + j).unwrap_or(0), *v, &st.num_bold)
                .map_err(xe)?;
        }
        let t = &run.totals;
        r += 2;
        ws.write_string_with_format(r, 2, "Tổng nộp trong tháng", &st.bold)
            .map_err(xe)?;
        for (label, amount) in [
            ("BHXH và TNLĐ-BNN", t.emp_bhxh + t.er_bhxh + t.er_tnld),
            ("BHYT", t.emp_bhyt + t.er_bhyt),
            ("BHTN", t.emp_bhtn + t.er_bhtn),
            ("Kinh phí công đoàn (đơn vị)", t.er_kpcd),
            ("Đoàn phí (người lao động)", t.union_due),
            ("Thuế TNCN đã khấu trừ", t.pit),
        ] {
            r += 1;
            ws.write_string_with_format(r, 2, label, &st.text)
                .map_err(xe)?;
            ws.write_money(r, 3, amount, &st.num).map_err(xe)?;
        }
    }
    {
        let ws = wb.add_worksheet();
        ws.set_name("Phieu-luong").map_err(xe)?;
        ws.set_column_width(0, 4.0).map_err(xe)?;
        ws.set_column_width(1, 44.0).map_err(xe)?;
        ws.set_column_width(2, 18.0).map_err(xe)?;
        let mut r = 0_u32;
        let mut breaks: Vec<u32> = Vec::new();
        for l in &run.lines {
            ws.write_string_with_format(r, 0, &h.company, &st.bold)
                .map_err(xe)?;
            r += 1;
            ws.write_string_with_format(r, 0, format!("PHIẾU LƯƠNG THÁNG {month}"), &st.bold)
                .map_err(xe)?;
            r += 1;
            ws.write_string(
                r,
                0,
                format!("Mã nhân viên: {} — Họ tên: {}", l.code, l.name),
            )
            .map_err(xe)?;
            r += 2;
            let mut line = |label: &str, amount: i64, bold: bool| -> Result<(), XlsxError> {
                let (t, v) = if bold {
                    (&st.bold, &st.num_bold)
                } else {
                    (&st.text, &st.num)
                };
                ws.write_string_with_format(r, 1, label, t)?;
                ws.write_money(r, 2, amount, v)?;
                r += 1;
                Ok(())
            };
            line("Lương", l.salary, false).map_err(xe)?;
            line("Thu nhập khác chịu thuế", l.taxable_other, false).map_err(xe)?;
            line("Thu nhập khác miễn thuế", l.exempt_other, false).map_err(xe)?;
            line("Tổng thu nhập", l.gross, true).map_err(xe)?;
            line("BHXH (người lao động)", -l.emp_bhxh, false).map_err(xe)?;
            line("BHYT (người lao động)", -l.emp_bhyt, false).map_err(xe)?;
            line("BHTN (người lao động)", -l.emp_bhtn, false).map_err(xe)?;
            line("Đoàn phí", -l.union_due, false).map_err(xe)?;
            line("Thuế TNCN", -l.pit, false).map_err(xe)?;
            line("Trừ tạm ứng", -l.advance, false).map_err(xe)?;
            line("Khấu trừ khác", -l.other_deduction, false).map_err(xe)?;
            line("Thực lĩnh", l.net, true).map_err(xe)?;
            r += 1;
            breaks.push(r);
            r += 1;
        }
        if !breaks.is_empty() {
            ws.set_page_breaks(&breaks).map_err(xe)?;
        }
    }
    wb.save_to_buffer().map_err(xe)
}
