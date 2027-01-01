use super::*;

pub(super) fn flag(d: Option<&Data>) -> Option<bool> {
    match text(d).to_lowercase().as_str() {
        "x" | "1" | "có" | "co" | "yes" | "y" | "true" => Some(true),
        "" | "0" | "không" | "khong" | "no" | "n" | "false" => Some(false),
        _ => None,
    }
}

pub fn parse_assets(bytes: &[u8]) -> Result<Vec<vab_app::assets::NewAssetInput>, AppError> {
    let (mut out, mut errs) = (Vec::new(), Errors::default());
    let mut seen = std::collections::HashSet::new();
    for (n, r) in rows(bytes, 13)? {
        let code = text(r.first());
        if code.is_empty() || text(r.get(1)).is_empty() {
            errs.push(format!("Dòng {n}: mã thẻ và tên là bắt buộc."));
            continue;
        }
        if !seen.insert(code.clone()) {
            errs.push(format!("Dòng {n}: mã thẻ {code} bị trùng trong tệp."));
        }
        let kind = text(r.get(2)).to_lowercase();
        let cost = errs.number(n, "Nguyên giá", money(r.get(6), 0));
        let salvage = errs.number(n, "Giá trị thanh lý", money(r.get(7), 0));
        let life = errs.number(n, "Số tháng", whole(r.get(8)));
        let before = errs.number(n, "Đã khấu hao trước kỳ sổ", money(r.get(11), 0));
        let (Some(cost), Some(salvage), Some(life), Some(before)) = (cost, salvage, life, before)
        else {
            continue;
        };
        let Some(cost) = cost.filter(|v| *v > 0) else {
            errs.push(format!("Dòng {n}: nguyên giá phải là số nguyên dương."));
            continue;
        };
        let salvage = salvage.unwrap_or(0);
        if salvage < 0 {
            errs.push(format!(
                "Dòng {n}: giá trị thanh lý phải là số nguyên không âm."
            ));
            continue;
        }
        let Some(life) = life.filter(|v| *v > 0).and_then(|v| u32::try_from(v).ok()) else {
            errs.push(format!("Dòng {n}: số tháng phải là số nguyên dương."));
            continue;
        };
        let Some(in_service) = date_cell(r.get(9)) else {
            errs.push(format!(
                "Dòng {n}: ngày đưa vào sử dụng không hợp lệ (dùng dd/MM/yyyy)."
            ));
            continue;
        };
        if before.is_some_and(|v| v < 0) {
            errs.push(format!(
                "Dòng {n}: số đã khấu hao trước kỳ phải là số nguyên không âm."
            ));
            continue;
        }
        out.push(vab_app::assets::NewAssetInput {
            code,
            name: text(r.get(1)),
            kind,
            cost_account: text(r.get(3)),
            credit_account: text(r.get(4)),
            expense_account: text(r.get(5)),
            cost,
            salvage,
            life_months: life,
            in_service,
            start_rule: text(r.get(10)).to_lowercase(),
            depreciated_before: before,
            method: String::new(),
            total_units: 0,
            note: text(r.get(12)),
        });
    }
    if errs.is_empty() {
        Ok(out)
    } else {
        Err(fail(errs))
    }
}

pub(super) fn month_cell(d: Option<&Data>) -> Option<String> {
    let ym = |y: i32, m: u8| {
        ((1900..=2200).contains(&y) && (1..=12).contains(&m)).then(|| format!("{y:04}-{m:02}"))
    };
    if let Some(Data::String(s)) = d {
        let t = s.trim();
        if let Some((m, y)) = t.split_once('/')
            && !y.contains('/')
        {
            return ym(y.trim().parse().ok()?, m.trim().parse().ok()?);
        }
        if let Some((y, m)) = t.split_once('-')
            && m.len() == 2
        {
            return ym(y.trim().parse().ok()?, m.parse().ok()?);
        }
    }
    date_cell(d).and_then(|dt| ym(dt.year(), u8::from(dt.month())))
}

pub(super) fn padded_code(d: Option<&Data>, width: usize, min_len: usize) -> String {
    let t = text(d);
    let numeric = matches!(d, Some(Data::Int(_) | Data::Float(_)));
    if numeric && t.len() >= min_len && t.len() < width && t.chars().all(|c| c.is_ascii_digit()) {
        format!("{t:0>width$}")
    } else {
        t
    }
}

pub fn parse_employees(bytes: &[u8]) -> Result<Vec<vab_app::payroll::EmployeeInput>, AppError> {
    let (mut out, mut errs) = (Vec::new(), Errors::default());
    let mut seen = std::collections::HashSet::new();
    let mut seen_bhxh = std::collections::HashSet::new();
    for (n, r) in rows(bytes, 13)? {
        let code = text(r.first());
        if code.is_empty() || text(r.get(1)).is_empty() {
            errs.push(format!("Dòng {n}: mã nhân viên và họ tên là bắt buộc."));
            continue;
        }
        if !seen.insert(code.clone()) {
            errs.push(format!("Dòng {n}: mã nhân viên {code} bị trùng trong tệp."));
        }
        let (Some(insured), Some(unemployment), Some(union_member)) =
            (flag(r.get(5)), flag(r.get(6)), flag(r.get(7)))
        else {
            errs.push(format!(
                "Dòng {n}: các cột đóng BHXH, BHTN, đoàn viên chỉ nhận x/1/có hoặc để trống."
            ));
            continue;
        };
        let base = errs.number(n, "Lương thường kỳ", money(r.get(8), 0));
        let insurance = errs.number(n, "Lương đóng bảo hiểm", money(r.get(9), 0));
        let (Some(base), Some(insurance)) = (base, insurance) else {
            continue;
        };
        let (base_salary, insurance_salary) = (base.unwrap_or(0), insurance.unwrap_or(0));
        if base_salary < 0 || insurance_salary < 0 {
            errs.push(format!("Dòng {n}: mức lương phải là số nguyên không âm."));
            continue;
        }
        let Some(start_date) = date_cell(r.get(10)) else {
            errs.push(format!(
                "Dòng {n}: ngày bắt đầu không hợp lệ (dùng dd/MM/yyyy)."
            ));
            continue;
        };
        let end_date = if text(r.get(11)).is_empty() {
            None
        } else {
            match date_cell(r.get(11)) {
                Some(d) => Some(d),
                None => {
                    errs.push(format!(
                        "Dòng {n}: ngày nghỉ việc không hợp lệ (dùng dd/MM/yyyy)."
                    ));
                    continue;
                }
            }
        };
        let bhxh_no = padded_code(r.get(13), 10, 8);
        let id_number = padded_code(r.get(14), 12, 10);
        if !bhxh_no.is_empty()
            && (bhxh_no.len() != 10 || !bhxh_no.chars().all(|c| c.is_ascii_digit()))
        {
            errs.push(format!(
                "Dòng {n}: mã số BHXH gồm đúng 10 chữ số (để trống nếu chưa có)."
            ));
            continue;
        }
        if id_number.chars().count() > 30
            || !id_number
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '/' | '.' | '_'))
        {
            errs.push(format!(
                "Dòng {n}: số CCCD/hộ chiếu chỉ gồm chữ, số và các dấu - / . _, tối đa 30 ký tự."
            ));
            continue;
        }
        if !bhxh_no.is_empty() && !seen_bhxh.insert(bhxh_no.clone()) {
            errs.push(format!(
                "Dòng {n}: mã số BHXH {bhxh_no} bị trùng trong tệp."
            ));
        }
        out.push(vab_app::payroll::EmployeeInput {
            code,
            name: text(r.get(1)),
            tax_code: text(r.get(2)),
            id_number,
            bhxh_no,
            group: text(r.get(3)).to_lowercase(),
            pit_mode: text(r.get(4)).to_lowercase(),
            insured,
            unemployment,
            union_member,
            base_salary,
            insurance_salary,
            start_date,
            end_date,
            note: text(r.get(12)),
        });
    }
    if errs.is_empty() {
        Ok(out)
    } else {
        Err(fail(errs))
    }
}

pub fn parse_dependents(
    bytes: &[u8],
) -> Result<Vec<vab_app::payroll::DependentImportRow>, AppError> {
    let (mut out, mut errs) = (Vec::new(), Errors::default());
    let mut seen = std::collections::HashSet::new();
    for (n, r) in rows(bytes, 6)? {
        let code = text(r.first());
        let name = text(r.get(1));
        if code.is_empty() || name.is_empty() {
            errs.push(format!(
                "Dòng {n}: mã nhân viên và họ tên người phụ thuộc là bắt buộc."
            ));
            continue;
        }
        let Some(from_month) = month_cell(r.get(4)) else {
            errs.push(format!(
                "Dòng {n}: tháng bắt đầu không hợp lệ (dùng MM/yyyy, ví dụ 03/2026)."
            ));
            continue;
        };
        let to_month = if text(r.get(5)).is_empty() {
            None
        } else {
            match month_cell(r.get(5)) {
                Some(m) => Some(m),
                None => {
                    errs.push(format!(
                        "Dòng {n}: tháng kết thúc không hợp lệ (dùng MM/yyyy)."
                    ));
                    continue;
                }
            }
        };
        if !seen.insert((code.clone(), name.clone(), from_month.clone())) {
            errs.push(format!(
                "Dòng {n}: {code} có hai dòng cùng người phụ thuộc {name} và cùng tháng bắt đầu."
            ));
        }
        out.push(vab_app::payroll::DependentImportRow {
            employee_code: code,
            dependent: vab_app::payroll::DependentInput {
                name,
                relation: text(r.get(2)),
                tax_code: text(r.get(3)),
                birth_date: String::new(),
                id_type: String::new(),
                id_number: String::new(),
                from_month,
                to_month,
            },
        });
    }
    if errs.is_empty() {
        Ok(out)
    } else {
        Err(fail(errs))
    }
}

pub fn parse_attendance(
    bytes: &[u8],
) -> Result<Vec<vab_app::payroll::AttendanceImportRow>, AppError> {
    let (mut out, mut errs) = (Vec::new(), Errors::default());
    let mut seen = std::collections::HashSet::new();
    for (n, r) in rows(bytes, 12)? {
        let code = text(r.get(1));
        if code.is_empty() {
            errs.push(format!("Dòng {n}: thiếu mã nhân viên."));
            continue;
        }
        let Some(month) = month_cell(r.first()) else {
            errs.push(format!(
                "Dòng {n}: tháng không hợp lệ (dùng MM/yyyy, ví dụ 03/2026)."
            ));
            continue;
        };
        if !seen.insert((month.clone(), code.clone())) {
            errs.push(format!(
                "Dòng {n}: {code} bị trùng trong tệp ở tháng {month}."
            ));
        }
        let mut bad_cell = false;
        let mut amt = |i: usize, what: &str, required: bool| -> String {
            let Some(v) = errs.number(n, what, decimal(r.get(i), Dot::Refuse)) else {
                bad_cell = true;
                return String::new();
            };
            match v {
                None if !required => String::new(),
                Some(t) if !t.starts_with('-') => t,
                _ => {
                    errs.push(format!(
                        "Dòng {n}: {what} phải là số không âm{}.",
                        if required {
                            " và không được để trống"
                        } else {
                            ""
                        }
                    ));
                    bad_cell = true;
                    String::new()
                }
            }
        };
        let std_days = amt(2, "ngày công chuẩn", true);
        let worked_days = amt(3, "ngày đi làm", true);
        let paid_leave_days = amt(4, "ngày nghỉ hưởng lương", false);
        let ot_weekday_hours = amt(5, "giờ làm thêm ngày thường", false);
        let ot_rest_hours = amt(6, "giờ làm thêm ngày nghỉ", false);
        let ot_holiday_hours = amt(7, "giờ làm thêm ngày lễ", false);
        let night_hours = amt(8, "giờ làm đêm", false);
        let taxable = errs.number(n, "Thu nhập khác chịu thuế", money(r.get(9), 0));
        let exempt = errs.number(n, "Thu nhập khác miễn thuế", money(r.get(10), 0));
        let (Some(taxable), Some(exempt)) = (taxable, exempt) else {
            continue;
        };
        let (extra_taxable, extra_exempt) = (taxable.unwrap_or(0), exempt.unwrap_or(0));
        if extra_taxable < 0 || extra_exempt < 0 {
            errs.push(format!(
                "Dòng {n}: thu nhập khác phải là số nguyên không âm."
            ));
            continue;
        }
        if bad_cell {
            continue;
        }
        out.push(vab_app::payroll::AttendanceImportRow {
            employee_code: code,
            attendance: vab_app::payroll::AttendanceInput {
                month,
                employee_id: 0,
                std_days,
                worked_days,
                paid_leave_days,
                ot_weekday_hours,
                ot_rest_hours,
                ot_holiday_hours,
                night_hours,
                extra_taxable,
                extra_exempt,
                note: text(r.get(11)),
            },
        });
    }
    if errs.is_empty() {
        Ok(out)
    } else {
        Err(fail(errs))
    }
}

pub(super) fn leave_kind(cell: &str) -> Option<&'static str> {
    let t = cell.trim().to_lowercase();
    let t = t
        .strip_prefix("nghỉ ")
        .or_else(|| t.strip_prefix("nghi "))
        .unwrap_or(&t)
        .trim();
    match t {
        "maternity" | "thai sản" | "thai san" => Some("maternity"),
        "sick" | "ốm đau" | "om dau" => Some("sick"),
        "unpaid" | "không lương" | "khong luong" => Some("unpaid"),
        _ => None,
    }
}

pub fn parse_leaves(bytes: &[u8]) -> Result<Vec<vab_app::payroll::LeaveImportRow>, AppError> {
    let (mut out, mut errs) = (
        Vec::<vab_app::payroll::LeaveImportRow>::new(),
        Errors::default(),
    );
    let mut taken: std::collections::HashMap<String, BTreeMap<Date, (Date, usize)>> =
        std::collections::HashMap::new();
    for (n, r) in rows(bytes, 5)? {
        let code = text(r.first());
        if code.is_empty() {
            errs.push(format!("Dòng {n}: thiếu mã nhân viên."));
            continue;
        }
        let Some(kind) = leave_kind(&text(r.get(1))) else {
            errs.push(format!(
                "Dòng {n}: loại nghỉ \"{}\" không hợp lệ (dùng thai sản, ốm đau hoặc không lương).",
                text(r.get(1))
            ));
            continue;
        };
        let (Some(from), Some(to)) = (date_cell(r.get(2)), date_cell(r.get(3))) else {
            errs.push(format!(
                "Dòng {n}: ngày bắt đầu hoặc ngày kết thúc không hợp lệ (dùng dd/MM/yyyy)."
            ));
            continue;
        };
        if to < from {
            errs.push(format!(
                "Dòng {n}: ngày kết thúc nghỉ không được trước ngày bắt đầu."
            ));
            continue;
        }
        if (to - from).whole_days() > 1100 {
            errs.push(format!("Dòng {n}: một đợt nghỉ dài tối đa 1100 ngày."));
            continue;
        }
        let note = text(r.get(4));
        if note.chars().count() > 200 {
            errs.push(format!("Dòng {n}: ghi chú tối đa 200 ký tự."));
            continue;
        }
        let mine = taken.entry(code.clone()).or_default();
        if let Some((_, (end, row))) = mine.range(..=to).next_back()
            && *end >= from
        {
            errs.push(format!(
                "Dòng {n}: {code} có đợt nghỉ trùng thời gian với dòng {row} của tệp."
            ));
            continue;
        }
        mine.insert(from, (to, n));
        out.push(vab_app::payroll::LeaveImportRow {
            row: n,
            employee_code: code,
            leave: vab_app::payroll::LeaveInput {
                employee_id: 0,
                kind: kind.to_owned(),
                from_date: from,
                to_date: to,
                note,
            },
        });
    }
    if errs.is_empty() {
        Ok(out)
    } else {
        Err(fail(errs))
    }
}
