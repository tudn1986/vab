use crate::kk05::{Kk05Cell as Cell, Kk05Row as Row, cell_of};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use time::{Date, Month};
use vab_app::AppError;
use vab_app::payroll::{QttDependent, QttInputs, QttSum};
use vab_domain::dates::format_date;
use vab_domain::payroll::{Bracket, personal_tax_code, progressive_year};

pub const REVIEW: &str = "DRAFT: cấu trúc, mã chỉ tiêu và công thức theo mẫu 05/QTT-TNCN và các phụ lục 05-1, 05-2, 05-3/BK-QTT-TNCN kèm Thông tư 89/2026/TT-BTC (năm 2026 trở đi) và Thông tư 80/2021/TT-BTC (các năm trước) đăng lại trên mạng, CHƯA đối chiếu bản gốc; mã cột của phụ lục 05-2 và 05-3 mẫu 2026 chưa xác minh (dùng mã của mẫu 2021). Giả định cần chuyên gia thuế duyệt: (1) cá nhân ủy quyền quyết toán thay được kê đủ thu nhập cả năm vào 05-1, kể cả các tháng khấu trừ 10 % (thử việc), thu nhập tính thuế = thu nhập chịu thuế − giảm trừ gia cảnh − bảo hiểm; (2) thu nhập chịu thuế không gồm khoản miễn thuế khác trong bảng lương; (3) 'thuộc diện phải khấu trừ' là hàng kê khai có thuế đã khấu trừ lớn hơn 0; (4) số người giảm trừ gia cảnh là tổng số người phụ thuộc đã đăng ký có tháng giảm trừ trong năm; (5) thuế còn phải nộp hoặc nộp thừa tính gộp trên tổng các cá nhân ủy quyền sau khi trừ phần được miễn do còn phải nộp từ 50.000 đồng trở xuống; (6) năm 2026 dùng biểu thuế và mức giảm trừ của bộ tham số tháng ghi sổ cuối cùng. Chưa hỗ trợ (để 0 hoặc nhập tay): thu nhập miễn theo Hiệp định hoặc hợp đồng dầu khí, từ thiện nhân đạo khuyến học, quỹ hưu trí tự nguyện, thu nhập và thuế tại tổ chức trước khi điều chuyển, cá nhân nước ngoài dưới 12 tháng, khối miễn thuế nhân lực công nghệ của mẫu 2026, phí bảo hiểm của doanh nghiệp bảo hiểm nước ngoài. Kế toán trưởng / chuyên gia thuế phải duyệt trước khi dùng để kê khai.";

pub const RESPONSIBILITY: &str = "VAB chỉ hỗ trợ tổng hợp số liệu, người lập chịu trách nhiệm tính chính xác của số liệu báo cáo thuế.";

const SMALL_TAX: i64 = 50_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Version {
    Tt89,
    Tt80,
}

impl Version {
    pub fn code(self) -> &'static str {
        match self {
            Version::Tt89 => "tt89",
            Version::Tt80 => "tt80",
        }
    }
}

pub fn version_of(year: i32) -> Version {
    if year >= 2026 {
        Version::Tt89
    } else {
        Version::Tt80
    }
}

pub fn deadline_of(year: i32) -> Date {
    Date::from_calendar_date(year + 1, Month::March, 31).expect("the 31st of March exists")
}

fn bad(msg: impl Into<String>) -> AppError {
    AppError::bad_request("invalid_input", msg)
}

pub fn check_year(year: i32) -> Result<(), AppError> {
    if (2000..=2100).contains(&year) {
        Ok(())
    } else {
        Err(bad("Năm không hợp lệ."))
    }
}

pub fn manual_codes(v: Version) -> &'static [&'static str] {
    match v {
        Version::Tt89 => &["20", "25", "27", "28", "29", "36", "42", "43"],
        Version::Tt80 => &["21", "26", "27", "34"],
    }
}

pub type Manual = BTreeMap<String, i64>;

pub fn parse_manual(q: &HashMap<String, String>, year: i32) -> Result<Manual, AppError> {
    check_year(year)?;
    let mut out = Manual::new();
    for code in manual_codes(version_of(year)) {
        let Some(raw) = q.get(&format!("m{code}")) else {
            continue;
        };
        let raw = raw.trim();
        if raw.is_empty() {
            continue;
        }
        let v: i64 = raw
            .parse()
            .map_err(|_| bad(format!("Chỉ tiêu {code}: số không hợp lệ ({raw}).")))?;
        if v < 0 {
            return Err(bad(format!("Chỉ tiêu {code}: số không được âm.")));
        }
        out.insert((*code).to_owned(), v);
    }
    Ok(out)
}

mod columns;
pub use columns::*;
mod edits;
pub use edits::*;
mod parts;
use parts::*;

fn ym(year: i32, month: u8) -> String {
    format!("{year:04}-{month:02}")
}

fn vn_month(m: &str) -> String {
    match m.split_once('-') {
        Some((y, mm)) => format!("{mm}/{y}"),
        None => m.to_owned(),
    }
}

fn clip(d: &QttDependent, year: i32) -> Option<(String, String)> {
    let (lo, hi) = (ym(year, 1), ym(year, 12));
    let from = if d.from_month.as_str() > lo.as_str() {
        d.from_month.clone()
    } else {
        lo
    };
    let to = match d.to_month.as_deref() {
        Some(t) if t < hi.as_str() => t.to_owned(),
        _ => hi,
    };
    (from <= to).then_some((from, to))
}

#[derive(Default)]
struct PerEmployee<'a> {
    prog: Option<&'a QttSum>,
    flat: Option<&'a QttSum>,
    non: Option<&'a QttSum>,
}

pub fn build(inp: &QttInputs, manual: &Manual) -> Result<QttForm, AppError> {
    let edits: Vec<Edit> = manual.iter().map(|(c, v)| Edit::cell(c, *v)).collect();
    make(inp, &edits, false)
}

pub fn build_with(inp: &QttInputs, edits: &[Edit]) -> Result<QttForm, AppError> {
    let mut form = make(inp, edits, true)?;
    if edits.is_empty() {
        return Ok(form);
    }
    form.base = make(inp, &[], true)?.base;
    let differ: Vec<&str> = form
        .rows
        .iter()
        .filter_map(|r| r.cell.as_ref())
        .filter(|c| c.overridden && form.base.get(&c.code) != Some(&c.amount))
        .map(|c| c.code.as_str())
        .collect();
    if !differ.is_empty() {
        form.warnings.push(format!(
            "Chỉ tiêu người lập đã sửa, khác số từ bảng lương: [{}].",
            differ.join("], [")
        ));
    }
    let rows = |n: usize, removed: usize, added: usize| n + removed + added;
    let (a, b, c) = (&form.appendix1, &form.appendix2, &form.appendix3);
    let changed = [
        (
            a.form,
            rows(
                a.original.len(),
                a.removed.len(),
                a.rows.iter().filter(|r| r.added).count(),
            ),
        ),
        (
            b.form,
            rows(
                b.original.len(),
                b.removed.len(),
                b.rows.iter().filter(|r| r.added).count(),
            ),
        ),
        (
            c.form,
            rows(
                c.original.len(),
                c.removed.len(),
                c.rows.iter().filter(|r| r.added).count(),
            ),
        ),
    ];
    for (form_code, n) in changed {
        if n > 0 {
            form.warnings.push(format!(
                "Bảng kê {form_code}: {n} dòng người lập đã sửa, thêm hoặc bỏ, khác số từ bảng lương."
            ));
        }
    }
    Ok(form)
}

fn make(inp: &QttInputs, edits: &[Edit], all_editable: bool) -> Result<QttForm, AppError> {
    check_year(inp.year)?;
    let mut given = Manual::new();
    for e in edits.iter().filter(|e| e.sheet.is_empty()) {
        let v = e.value.trim().parse().map_err(|_| {
            bad(format!(
                "Chỉ tiêu {}: số không hợp lệ ({}).",
                e.code, e.value
            ))
        })?;
        given.insert(e.code.clone(), v);
    }
    let given = &given;
    let year = inp.year;
    let version = version_of(year);
    let mut warnings = Vec::new();

    let mut by_emp: BTreeMap<(&str, i64), PerEmployee> = BTreeMap::new();
    for s in &inp.sums {
        let e = by_emp.entry((s.code.as_str(), s.employee_id)).or_default();
        match s.pit_mode.as_str() {
            "progressive" => e.prog = Some(s),
            "flat" => e.flat = Some(s),
            _ => e.non = Some(s),
        }
    }
    let authorized: BTreeSet<i64> = inp.authorized.iter().copied().collect();

    let mut dep_of: BTreeMap<i64, Vec<&QttDependent>> = BTreeMap::new();
    for d in &inp.dependents {
        if clip(d, year).is_some() {
            dep_of.entry(d.employee_id).or_default().push(d);
        }
    }

    let mut rows1: Vec<Row1> = Vec::new();
    let mut rows2: Vec<Row2> = Vec::new();
    let mut no_tax_code = Vec::new();
    let mut auth_no_tax = Vec::new();
    let mut unconfirmed = Vec::new();
    let mut auth_ignored = Vec::new();

    for ((code, id), e) in &by_emp {
        let any = e.prog.or(e.flat).or(e.non).expect("at least one sum");
        if let Some(p) = e.prog {
            let wants = authorized.contains(id);
            let eligible = !personal_tax_code(&p.tax_code, &p.id_number).is_empty();
            let take_flat = wants && eligible;
            let flat = e.flat.filter(|_| take_flat);
            let income = p.income + flat.map_or(0, |x| x.income);
            let insurance = p.insurance + flat.map_or(0, |x| x.insurance);
            let year_of = inp.deduction_of(p);
            let withheld = p.withheld + flat.map_or(0, |x| x.withheld);
            if p.tax_code.is_empty() && p.id_number.is_empty() {
                no_tax_code.push((*code).to_owned());
            }
            if wants && !eligible {
                auth_no_tax.push((*code).to_owned());
            }
            if wants && !year_of.confirmed {
                unconfirmed.push((*code).to_owned());
            }
            let mut row = Row1 {
                key: id.to_string(),
                employee_id: *id,
                code: (*code).to_owned(),
                name: p.name.clone(),
                tax_code: p.tax_code.clone(),
                id_number: p.id_number.clone(),
                authorized: wants,
                months: p.months,
                own_months: year_of.months,
                confirmed: year_of.confirmed,
                income,
                deduction: year_of.amount,
                insurance,
                withheld,
                ..Row1::default()
            };
            derive(&mut row, None, &inp.brackets);
            rows1.push(row);
            if let Some(fl) = e.flat.filter(|_| !take_flat) {
                rows2.push(row2_of(fl, false));
            }
        } else {
            if authorized.contains(id) {
                auth_ignored.push((*code).to_owned());
            }
            if let Some(fl) = e.flat {
                rows2.push(row2_of(fl, false));
            }
        }
        if let Some(n) = e.non {
            rows2.push(row2_of(n, true));
        }
        if any.tax_code.is_empty() && any.id_number.is_empty() && e.prog.is_none() {
            no_tax_code.push((*code).to_owned());
        }
    }
    let mut rows3: Vec<Row3> = Vec::new();
    let mut dep_missing = 0usize;
    for r in &rows1 {
        for d in dep_of.get(&r.employee_id).into_iter().flatten() {
            let (from, to) = clip(d, year).expect("clipped above");
            if d.birth_date.is_empty() || (d.tax_code.is_empty() && d.id_number.is_empty()) {
                dep_missing += 1;
            }
            rows3.push(Row3 {
                key: format!("{}:{}:{}", r.employee_id, d.name, d.from_month),
                employee_code: r.code.clone(),
                employee_name: r.name.clone(),
                employee_tax_code: r.tax_code.clone(),
                name: d.name.clone(),
                birth_date: d.birth_date.clone(),
                tax_code: d.tax_code.clone(),
                id_type: d.id_type.clone(),
                id_number: d.id_number.clone(),
                relation: d.relation.clone(),
                from_month: vn_month(&from),
                to_month: vn_month(&to),
                ..Row3::default()
            });
        }
    }

    count_dependents(&mut rows1, &rows3, |_| false);
    let mut stale = Vec::new();
    let mut e3 = edit_rows(&rows3, SHEET3, edits, &mut stale)?;
    let mut e1 = edit_rows(&rows1, SHEET1, edits, &mut stale)?;
    let mut e2 = edit_rows(&rows2, SHEET2, edits, &mut stale)?;
    let touched = &e1.touched;
    count_dependents(&mut e1.rows, &e3.rows, |key| {
        touched.get(key).is_some_and(|t| t.contains("dependents"))
    });
    for r in &mut e1.rows {
        derive(r, e1.touched.get(&r.key), &inp.brackets);
    }
    number(e1.rows.iter_mut().map(|r| &mut r.stt));
    number(e2.rows.iter_mut().map(|r| &mut r.stt));
    number(e3.rows.iter_mut().map(|r| &mut r.stt));
    let mut f = Facts::of(&e1.rows, &e2.rows);
    f.apply(version, given);

    let net_of = |due: i64, withheld: i64, exempt: i64| due - withheld - exempt;
    let mut b = Builder {
        given,
        all_editable,
        rows: Vec::new(),
        off_formula: Vec::new(),
    };
    let (p, m) = ("person", "vnd");
    let (payable, overpaid);
    match version {
        Version::Tt80 => {
            b.calc("1", "Tổng số người lao động", "", "16", f.staff, p);
            b.calc(
                "",
                "Trong đó: Cá nhân cư trú có hợp đồng lao động",
                "",
                "17",
                f.contract,
                p,
            );
            b.calc(
                "2",
                "Tổng số cá nhân đã khấu trừ thuế",
                "[18]=[19]+[20]",
                "18",
                f.wh_res + f.wh_non,
                p,
            );
            b.calc("2.1", "Cá nhân cư trú", "", "19", f.wh_res, p);
            b.calc("2.2", "Cá nhân không cư trú", "", "20", f.wh_non, p);
            b.manual("3", "Tổng số cá nhân thuộc diện được miễn, giảm thuế theo Hiệp định tránh đánh thuế hai lần", "21", p);
            b.calc(
                "4",
                "Tổng số cá nhân giảm trừ gia cảnh",
                "",
                "22",
                f.dependents,
                p,
            );
            b.calc(
                "5",
                "Tổng thu nhập chịu thuế trả cho cá nhân",
                "[23]=[24]+[25]",
                "23",
                f.income_res + f.income_non,
                m,
            );
            b.calc("5.1", "Cá nhân cư trú", "", "24", f.income_res, m);
            b.calc("5.2", "Cá nhân không cư trú", "", "25", f.income_non, m);
            b.manual("5.3", "Trong đó: Tổng thu nhập chịu thuế từ phí mua bảo hiểm nhân thọ, bảo hiểm không bắt buộc khác của doanh nghiệp bảo hiểm không thành lập tại Việt Nam cho người lao động", "26", m);
            b.manual(
                "6",
                "Trong đó: Tổng thu nhập chịu thuế được miễn theo quy định của Hợp đồng dầu khí",
                "27",
                m,
            );
            b.calc(
                "7",
                "Tổng thu nhập chịu thuế trả cho cá nhân thuộc diện phải khấu trừ thuế",
                "[28]=[29]+[30]",
                "28",
                f.subj_res + f.subj_non,
                m,
            );
            b.calc("7.1", "Cá nhân cư trú", "", "29", f.subj_res, m);
            b.calc("7.2", "Cá nhân không cư trú", "", "30", f.subj_non, m);
            b.calc(
                "8",
                "Tổng số thuế thu nhập cá nhân đã khấu trừ",
                "[31]=[32]+[33]",
                "31",
                f.tax_res + f.tax_non,
                m,
            );
            b.calc("8.1", "Cá nhân cư trú", "", "32", f.tax_res, m);
            b.calc("8.2", "Cá nhân không cư trú", "", "33", f.tax_non, m);
            b.manual("8.3", "Trong đó: Tổng số thuế thu nhập cá nhân đã khấu trừ trên phí mua bảo hiểm nhân thọ, bảo hiểm không bắt buộc khác của doanh nghiệp bảo hiểm không thành lập tại Việt Nam", "34", m);
            b.calc(
                "9",
                "Tổng số cá nhân ủy quyền cho tổ chức, cá nhân trả thu nhập quyết toán thay",
                "",
                "35",
                f.auth_people,
                p,
            );
            b.calc(
                "10",
                "Tổng số thuế thu nhập cá nhân đã khấu trừ",
                "",
                "36",
                f.auth_withheld,
                m,
            );
            b.unsupported("", "Trong đó: Số thuế đã khấu trừ tại tổ chức trước khi điều chuyển (trường hợp có đánh dấu vào chỉ tiêu [04])", "37", m);
            b.calc(
                "11",
                "Tổng số thuế thu nhập cá nhân phải nộp",
                "",
                "38",
                f.auth_due,
                m,
            );
            b.calc("12", "Tổng số thuế thu nhập cá nhân được miễn do cá nhân có số thuế còn phải nộp sau ủy quyền quyết toán từ 50.000 đồng trở xuống", "", "39", f.auth_small, m);
            let net = net_of(f.auth_due, f.auth_withheld, f.auth_small);
            payable = net.max(0);
            overpaid = (-net).max(0);
            b.calc(
                "13",
                "Tổng số thuế thu nhập cá nhân còn phải nộp",
                "[40]=[38]-[36]-[39] nếu > 0",
                "40",
                payable,
                m,
            );
            b.calc(
                "14",
                "Tổng số thuế thu nhập cá nhân đã nộp thừa",
                "[41]=[38]-[36]-[39] nếu < 0",
                "41",
                overpaid,
                m,
            );
        }
        Version::Tt89 => {
            b.calc("1", "Tổng số người lao động", "", "15", f.staff, p);
            b.calc(
                "",
                "Trong đó: Cá nhân cư trú có hợp đồng lao động",
                "",
                "16",
                f.contract,
                p,
            );
            b.calc(
                "2",
                "Tổng số cá nhân đã khấu trừ thuế",
                "[17]=[18]+[19]",
                "17",
                f.wh_res + f.wh_non,
                p,
            );
            b.calc("2.1", "Cá nhân cư trú", "", "18", f.wh_res, p);
            b.calc("2.2", "Cá nhân không cư trú", "", "19", f.wh_non, p);
            b.manual(
                "3",
                "Số cá nhân thuộc diện được miễn, giảm theo Hiệp định tránh đánh thuế hai lần",
                "20",
                p,
            );
            b.calc(
                "4",
                "Số cá nhân giảm trừ gia cảnh",
                "",
                "21",
                f.dependents,
                p,
            );
            b.calc(
                "5",
                "Tổng thu nhập chịu thuế trả cho cá nhân",
                "[22]=[23]+[24]",
                "22",
                f.income_res + f.income_non,
                m,
            );
            b.calc("5.1", "Cá nhân cư trú", "", "23", f.income_res, m);
            b.calc("5.2", "Cá nhân không cư trú", "", "24", f.income_non, m);
            b.manual("5.3", "Trong đó: Tổng thu nhập chịu thuế từ phí mua bảo hiểm nhân thọ, bảo hiểm không bắt buộc khác của doanh nghiệp bảo hiểm không thành lập tại Việt Nam", "25", m);
            let oil = given.get("27").copied().unwrap_or(0);
            let sci = given.get("28").copied().unwrap_or(0);
            let start = given.get("29").copied().unwrap_or(0);
            b.calc(
                "6",
                "Tổng thu nhập được miễn trong kỳ",
                "[26]=[27]+[28]+[29]",
                "26",
                oil + sci + start,
                m,
            );
            b.manual("6.1", "Theo quy định của Hợp đồng dầu khí", "27", m);
            b.manual(
                "6.2",
                "Từ thực hiện nhiệm vụ khoa học, công nghệ và đổi mới sáng tạo",
                "28",
                m,
            );
            b.manual(
                "6.3",
                "Thu nhập của chuyên gia hỗ trợ khởi nghiệp sáng tạo",
                "29",
                m,
            );
            b.calc(
                "7",
                "Tổng thu nhập chịu thuế trả cho cá nhân thuộc diện phải khấu trừ thuế",
                "[30]=[31]+[32]",
                "30",
                f.subj_res + f.subj_non,
                m,
            );
            b.calc("7.1", "Cá nhân cư trú", "", "31", f.subj_res, m);
            b.calc("7.2", "Cá nhân không cư trú", "", "32", f.subj_non, m);
            b.calc(
                "8",
                "Tổng số thuế thu nhập cá nhân đã khấu trừ",
                "[33]=[34]+[35]",
                "33",
                f.tax_res + f.tax_non,
                m,
            );
            b.calc("8.1", "Cá nhân cư trú", "", "34", f.tax_res, m);
            b.calc("8.2", "Cá nhân không cư trú", "", "35", f.tax_non, m);
            b.manual("8.3", "Trong đó: Tổng số thuế thu nhập cá nhân đã khấu trừ trên phí mua bảo hiểm nhân thọ, bảo hiểm không bắt buộc khác của doanh nghiệp bảo hiểm không thành lập tại Việt Nam", "36", m);
            b.calc(
                "9",
                "Tổng số cá nhân ủy quyền cho tổ chức, cá nhân trả thu nhập quyết toán thay",
                "",
                "37",
                f.auth_people,
                p,
            );
            b.calc(
                "10",
                "Tổng số thuế thu nhập cá nhân đã khấu trừ",
                "",
                "38",
                f.auth_withheld,
                m,
            );
            b.unsupported("", "Trong đó: Thuế đã khấu trừ tại tổ chức trước khi điều chuyển (chỉ khai khi có đánh dấu chỉ tiêu [04])", "39", m);
            b.calc(
                "11",
                "Tổng số thuế thu nhập cá nhân phải nộp",
                "",
                "40",
                f.auth_due,
                m,
            );
            b.calc("12", "Thuế được miễn do cá nhân còn phải nộp sau ủy quyền quyết toán từ 50.000 đồng trở xuống", "", "41", f.auth_small, m);
            let digital = b.manual(
                "13",
                "Thuế được miễn của cá nhân là nhân lực công nghiệp công nghệ số chất lượng cao",
                "42",
                m,
            );
            let tech = b.manual(
                "14",
                "Thuế được miễn của cá nhân là nhân lực công nghệ cao",
                "43",
                m,
            );
            let net = net_of(f.auth_due, f.auth_withheld, f.auth_small + digital + tech);
            payable = net.max(0);
            overpaid = (-net).max(0);
            b.calc(
                "15",
                "Tổng số thuế thu nhập cá nhân còn phải nộp",
                "[44]=[40]-[38]-[41]-[42]-[43] nếu > 0",
                "44",
                payable,
                m,
            );
            b.calc(
                "16",
                "Tổng số thuế thu nhập cá nhân đã nộp thừa",
                "[45]=[40]-[38]-[41]-[42]-[43] nếu < 0",
                "45",
                overpaid,
                m,
            );
        }
    }

    if inp.posted_months.is_empty() {
        warnings.push(format!(
            "Năm {year} chưa có bảng lương nào được ghi sổ: tờ khai chưa có số liệu."
        ));
    } else {
        let missing: Vec<String> = (1..=12u8)
            .map(|mo| ym(year, mo))
            .filter(|mo| !inp.posted_months.contains(mo))
            .map(|mo| vn_month(&mo))
            .collect();
        if !missing.is_empty() {
            warnings.push(format!(
                "Các tháng chưa có bảng lương đã ghi sổ: {} (không được cộng vào tờ khai).",
                missing.join(", ")
            ));
        }
    }
    if !inp.draft_months.is_empty() {
        let list: Vec<String> = inp.draft_months.iter().map(|m| vn_month(m)).collect();
        warnings.push(format!(
            "Bảng lương còn ở trạng thái nháp, chưa ghi sổ nên không được cộng: {}.",
            list.join(", ")
        ));
    }
    if inp.params_changed {
        warnings.push(format!(
            "Năm có nhiều hơn một bộ tham số thuế: biểu thuế cả năm lấy theo bộ có hiệu lực từ {} (tháng ghi sổ cuối cùng).",
            inp.params_from
        ));
    }
    if !no_tax_code.is_empty() {
        no_tax_code.sort();
        no_tax_code.dedup();
        warnings.push(format!(
            "Người lao động chưa có mã số thuế hoặc số định danh cá nhân: {}.",
            no_tax_code.join(", ")
        ));
    }
    if !auth_no_tax.is_empty() {
        warnings.push(format!(
            "Đã đánh dấu ủy quyền nhưng chưa có mã số thuế hoặc số định danh cá nhân 12 số (chưa tính vào Phần II; bổ sung ở hồ sơ lương): {}.",
            auth_no_tax.join(", ")
        ));
    }
    if !auth_ignored.is_empty() {
        warnings.push(format!(
            "Đã đánh dấu ủy quyền nhưng không có tháng nào tính thuế theo biểu lũy tiến (không đủ điều kiện, bỏ qua): {}.",
            auth_ignored.join(", ")
        ));
    }
    if !unconfirmed.is_empty() {
        warnings.push(format!(
            "{} người ủy quyền chưa xác nhận số tháng giảm trừ bản thân, đang tạm tính theo bảng lương: {}. Hãy xác nhận ở màn Thuế TNCN.",
            unconfirmed.len(),
            unconfirmed.join(", ")
        ));
    }
    warnings.extend(deduction_warnings(inp));
    if !b.off_formula.is_empty() {
        let list: Vec<String> = b
            .off_formula
            .iter()
            .map(|(code, given, right)| {
                format!("[{code}] đang là {given}, theo công thức là {right}")
            })
            .collect();
        warnings.push(format!(
            "Chỉ tiêu người lập sửa khác kết quả công thức: {}.",
            list.join("; ")
        ));
    }
    let codes: BTreeSet<&str> = b
        .rows
        .iter()
        .filter_map(|r| r.cell.as_ref())
        .map(|c| c.code.as_str())
        .collect();
    stale.extend(
        given
            .keys()
            .filter(|c| !codes.contains(c.as_str()))
            .map(|c| format!("chỉ tiêu [{c}]")),
    );
    if !stale.is_empty() {
        stale.sort();
        stale.dedup();
        warnings.push(format!(
            "Số đã sửa không còn dòng hoặc ô để đặt vào nên không dùng: {}.",
            stale.join(", ")
        ));
    }
    if dep_missing > 0 {
        warnings.push(format!(
            "{dep_missing} người phụ thuộc thiếu ngày sinh hoặc mã số thuế / số giấy tờ (phụ lục 05-3 yêu cầu)."
        ));
    }
    warnings.push(
        "Chưa hỗ trợ và để 0 ở bảng kê: thu nhập miễn theo Hiệp định, hợp đồng dầu khí, từ thiện nhân đạo khuyến học, quỹ hưu trí tự nguyện, thu nhập và thuế tại tổ chức trước khi điều chuyển."
            .to_owned(),
    );

    let c1 = cols1(version);
    let t1 = totals_of(&c1, &e1.rows.iter().map(Row1::values).collect::<Vec<_>>());
    let c2 = cols2(version);
    let t2 = totals_of(&c2, &e2.rows.iter().map(Row2::values).collect::<Vec<_>>());
    let c3 = cols3();
    let t3 = totals_of(&c3, &e3.rows.iter().map(Row3::values).collect::<Vec<_>>());

    Ok(QttForm {
        year,
        version: version.code(),
        form: "05/QTT-TNCN",
        form_name: "Tờ khai quyết toán thuế thu nhập cá nhân (tổ chức, cá nhân trả thu nhập từ tiền lương, tiền công)",
        law: match version {
            Version::Tt89 => "Thông tư 89/2026/TT-BTC",
            Version::Tt80 => "Thông tư 80/2021/TT-BTC",
        },
        deadline: format_date(deadline_of(year)),
        base: b
            .rows
            .iter()
            .filter_map(|r| r.cell.as_ref())
            .map(|c| (c.code.clone(), c.amount))
            .collect(),
        rows: b.rows,
        appendix1: Appendix {
            form: "05-1/BK-QTT-TNCN",
            title: "Bảng kê chi tiết cá nhân thuộc diện tính thuế theo biểu lũy tiến từng phần",
            original: originals(&c1, &rows1, &e1.rows),
            removed: e1.removed,
            columns: c1,
            rows: e1.rows,
            totals: t1,
        },
        appendix2: Appendix {
            form: "05-2/BK-QTT-TNCN",
            title: "Bảng kê chi tiết cá nhân thuộc diện tính thuế theo thuế suất toàn phần",
            original: originals(&c2, &rows2, &e2.rows),
            removed: e2.removed,
            columns: c2,
            rows: e2.rows,
            totals: t2,
        },
        appendix3: Appendix {
            form: "05-3/BK-QTT-TNCN",
            title: "Bảng kê chi tiết người phụ thuộc giảm trừ gia cảnh",
            original: originals(&c3, &rows3, &e3.rows),
            removed: e3.removed,
            columns: c3,
            rows: e3.rows,
            totals: t3,
        },
        warnings,
        review: crate::review::text(crate::review::QTT05).to_owned(),
        responsibility: RESPONSIBILITY,
    })
}

#[cfg(test)]
mod tests;
