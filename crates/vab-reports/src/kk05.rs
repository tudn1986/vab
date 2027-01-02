use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use time::{Date, Month};
use vab_app::AppError;
use vab_app::payroll::{PitReturnInputs, PitReturnPerson};
use vab_domain::dates::{format_date, last_of_month};
use vab_domain::payroll::share;

pub const REVIEW: &str = "DRAFT: cấu trúc, mã chỉ tiêu và công thức theo mẫu 05/KK-TNCN kèm Thông tư 89/2026/TT-BTC (kỳ từ 01/7/2026, chỉ khai theo quý) và mẫu Thông tư 80/2021/TT-BTC sửa bởi Thông tư 40/2025/TT-BTC (kỳ trước đó) đăng lại trên mạng, CHƯA đối chiếu bản gốc và chưa có hướng dẫn ghi từng chỉ tiêu của mẫu 2026. Giả định cần chuyên gia thuế duyệt: (1) thu nhập chịu thuế (mẫu 2026: [20]–[22], [29]–[31]) gồm cả thu nhập được miễn đã trả; mẫu 2021 chỉ tính lương và thu nhập chịu thuế khác; (2) 'thuộc diện phải khấu trừ' là người có thuế đã khấu trừ lớn hơn 0 trong kỳ, cộng thu nhập của cả kỳ; (3) 'cư trú có hợp đồng lao động' là người khấu trừ theo biểu lũy tiến; người cư trú không hợp đồng khấu trừ 10 % và không cư trú khấu trừ 20 % theo thiết lập của người lao động; (4) toàn bộ thu nhập được miễn trong bảng lương (ăn giữa ca trong mức, phần làm thêm giờ được miễn...) xếp vào [28] 'miễn khác' trừ phần người dùng gán sang [25]–[27]; (5) thu nhập từ phí bảo hiểm của doanh nghiệp bảo hiểm nước ngoài [23] (mẫu 2026) hoặc [24] (mẫu 2021), thuế được miễn [36] và thu nhập theo hợp đồng dầu khí là ô nhập tay vì bảng lương không có. Chưa có: phụ lục 05-1/PBT-KK-TNCN (phân bổ thuế cho đơn vị phụ thuộc ở tỉnh khác), các chỉ tiêu con của [36], bảng kê người phụ thuộc; mã số thuế người lao động chưa kiểm tra. Kế toán trưởng / chuyên gia thuế phải duyệt trước khi dùng để kê khai.";

fn switch_date() -> Date {
    Date::from_calendar_date(2026, Month::July, 1).expect("valid date")
}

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PeriodKind {
    Month,
    Quarter,
}

fn bad(msg: impl Into<String>) -> AppError {
    AppError::bad_request("invalid_input", msg)
}

pub fn period_of(from: Date, to: Date) -> Result<(Version, PeriodKind), AppError> {
    let ok_end = to == last_of_month(to.year(), to.month());
    if from.day() != 1 || !ok_end {
        return Err(bad(
            "Kỳ tờ khai 05/KK-TNCN phải là một tháng hoặc một quý dương lịch (từ ngày 1 đến cuối tháng).",
        ));
    }
    let months = (to.year() - from.year()) * 12 + i32::from(u8::from(to.month()))
        - i32::from(u8::from(from.month()))
        + 1;
    let kind = match months {
        1 => PeriodKind::Month,
        3 if (u8::from(from.month()) - 1).is_multiple_of(3) => PeriodKind::Quarter,
        _ => {
            return Err(bad(
                "Kỳ tờ khai 05/KK-TNCN phải là một tháng hoặc một quý dương lịch (quý bắt đầu tháng 1, 4, 7 hoặc 10).",
            ));
        }
    };
    if from >= switch_date() {
        if kind == PeriodKind::Month {
            return Err(bad(
                "Từ 01/7/2026 thu nhập từ tiền lương, tiền công chỉ khai thuế TNCN theo quý (Thông tư 89/2026/TT-BTC, Điều 22): hãy chọn cả quý.",
            ));
        }
        Ok((Version::Tt89, kind))
    } else if to < switch_date() {
        Ok((Version::Tt80, kind))
    } else {
        Err(bad("Kỳ khai không được vắt qua ngày 01/7/2026."))
    }
}

pub fn deadline_of(to: Date, kind: PeriodKind) -> Date {
    let next = vab_domain::dates::first_of_next_month(to);
    match kind {
        PeriodKind::Quarter => last_of_month(next.year(), next.month()),
        PeriodKind::Month => Date::from_calendar_date(next.year(), next.month(), 20)
            .expect("the twentieth exists in every month"),
    }
}

pub fn manual_codes(v: Version) -> &'static [&'static str] {
    match v {
        Version::Tt89 => &["23", "25", "26", "27", "28", "36"],
        Version::Tt80 => &["24", "25"],
    }
}

pub type Manual = BTreeMap<String, i64>;

pub fn parse_manual(q: &HashMap<String, String>, from: Date, to: Date) -> Result<Manual, AppError> {
    let (version, _) = period_of(from, to)?;
    let mut out = Manual::new();
    for code in manual_codes(version) {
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

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct Kk05Cell {
    pub code: String,
    pub amount: i64,
    pub unit: &'static str,
    pub source: &'static str,
    pub editable: bool,
    pub overridden: bool,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct Kk05Row {
    pub stt: String,
    pub label: String,
    pub kind: &'static str,
    pub formula: String,
    pub cell: Option<Kk05Cell>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct Person {
    pub code: String,
    pub name: String,
    pub tax_code: String,
    pub resident: bool,
    pub pit_mode: String,
    pub months: u32,
    pub income: i64,
    pub exempt: i64,
    pub insurance: i64,
    pub deduction: i64,
    pub taxable: i64,
    pub withheld: i64,
    pub in_scope: bool,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct Kk05Form {
    pub from: String,
    pub to: String,
    pub period_label: String,
    pub period_kind: &'static str,
    pub version: &'static str,
    pub form: &'static str,
    pub form_name: &'static str,
    pub law: &'static str,
    pub deadline: String,
    pub rows: Vec<Kk05Row>,
    pub people: Vec<Person>,
    pub base: BTreeMap<String, i64>,
    pub warnings: Vec<String>,
    pub review: String,
}

impl Kk05Form {
    pub fn amount(&self, code: &str) -> Option<i64> {
        self.rows
            .iter()
            .filter_map(|r| r.cell.as_ref())
            .find(|c| c.code == code)
            .map(|c| c.amount)
    }
}

#[derive(Default)]
struct Side {
    withheld_people: i64,
    income: i64,
    exempt: i64,
    income_wh: i64,
    exempt_wh: i64,
    taxable_wh: i64,
    tax: i64,
}

#[derive(Default)]
struct Totals {
    people: i64,
    contract: i64,
    res: Side,
    non: Side,
    exempt: i64,
}

fn resident(mode: &str) -> bool {
    mode != "nonresident"
}

fn totals(people: &[PitReturnPerson]) -> (Totals, Vec<Person>) {
    let mut by_emp: BTreeMap<&str, Vec<&PitReturnPerson>> = BTreeMap::new();
    for p in people {
        by_emp.entry(p.code.as_str()).or_default().push(p);
    }
    let mut t = Totals::default();
    let mut out = Vec::new();
    for rows in by_emp.values() {
        if rows.iter().any(|p| p.income + p.exempt > 0) {
            t.people += 1;
        }
        if rows
            .iter()
            .any(|p| p.pit_mode == "progressive" && p.income + p.exempt > 0)
        {
            t.contract += 1;
        }
        let tax_of = |res: bool| -> i64 {
            rows.iter()
                .filter(|p| resident(&p.pit_mode) == res)
                .map(|p| p.withheld)
                .sum()
        };
        for res in [true, false] {
            let side = if res { &mut t.res } else { &mut t.non };
            let tax = tax_of(res);
            if tax > 0 {
                side.withheld_people += 1;
            }
            for p in rows.iter().filter(|p| resident(&p.pit_mode) == res) {
                side.income += p.income;
                side.exempt += p.exempt;
                side.tax += p.withheld;
                if tax > 0 {
                    side.income_wh += p.income;
                    side.exempt_wh += p.exempt;
                    side.taxable_wh += p.taxable;
                }
                t.exempt += p.exempt;
                out.push(Person {
                    code: p.code.clone(),
                    name: p.name.clone(),
                    tax_code: p.tax_code.clone(),
                    resident: res,
                    pit_mode: p.pit_mode.clone(),
                    months: p.months,
                    income: p.income,
                    exempt: p.exempt,
                    insurance: p.insurance,
                    deduction: p.deduction,
                    taxable: p.taxable,
                    withheld: p.withheld,
                    in_scope: tax > 0,
                });
            }
        }
    }
    (t, out)
}

pub(crate) fn cell_of(
    code: &str,
    amount: i64,
    unit: &'static str,
    source: &'static str,
) -> Kk05Cell {
    Kk05Cell {
        code: code.to_owned(),
        amount,
        unit,
        source,
        editable: false,
        overridden: false,
    }
}

struct Builder<'a> {
    manual: &'a Manual,
    all: bool,
    rows: Vec<Kk05Row>,
    off_formula: Vec<(String, i64, i64)>,
}

impl Builder<'_> {
    fn push(&mut self, stt: &str, label: &str, formula: &str, cell: Kk05Cell) {
        self.rows.push(Kk05Row {
            stt: stt.to_owned(),
            label: label.to_owned(),
            kind: "line",
            formula: formula.to_owned(),
            cell: Some(cell),
        });
    }

    fn value(&self, code: &str, auto: i64) -> i64 {
        if self.all {
            self.manual.get(code).copied().unwrap_or(auto)
        } else {
            auto
        }
    }

    fn computed(
        &mut self,
        code: &str,
        auto: i64,
        unit: &'static str,
        source: &'static str,
    ) -> Kk05Cell {
        let amount = self.value(code, auto);
        let mut cell = cell_of(code, amount, unit, source);
        if self.all {
            cell.editable = true;
            if self.manual.contains_key(code) {
                cell.overridden = true;
                cell.source = "nhập tay";
                if source == "công thức" && amount != auto {
                    self.off_formula.push((code.to_owned(), amount, auto));
                }
            }
        }
        cell
    }

    fn calc(
        &mut self,
        stt: &str,
        label: &str,
        formula: &str,
        code: &str,
        amount: i64,
        unit: &'static str,
    ) {
        let source = if formula.is_empty() {
            "bảng lương"
        } else {
            "công thức"
        };
        let cell = self.computed(code, amount, unit, source);
        self.push(stt, label, formula, cell);
    }

    fn manual_cell(
        &mut self,
        stt: &str,
        label: &str,
        code: &str,
        auto: i64,
        auto_source: &'static str,
    ) -> i64 {
        let given = self.manual.get(code).copied();
        let amount = given.unwrap_or(auto);
        let mut cell = cell_of(
            code,
            amount,
            "vnd",
            if given.is_some() {
                "nhập tay"
            } else {
                auto_source
            },
        );
        cell.editable = true;
        cell.overridden = given.is_some();
        self.push(stt, label, "", cell);
        amount
    }
}

fn period_label(from: Date, kind: PeriodKind) -> String {
    match kind {
        PeriodKind::Month => format!("Tháng {:02}/{}", u8::from(from.month()), from.year()),
        PeriodKind::Quarter => format!(
            "Quý {}/{}",
            (u8::from(from.month()) - 1) / 3 + 1,
            from.year()
        ),
    }
}

fn months_of(from: Date, to: Date) -> Vec<String> {
    let mut out = Vec::new();
    let (mut y, mut m) = (from.year(), u8::from(from.month()));
    while (y, m) <= (to.year(), u8::from(to.month())) {
        out.push(format!("{y:04}-{m:02}"));
        if m == 12 {
            y += 1;
            m = 1;
        } else {
            m += 1;
        }
    }
    out
}

pub fn build(
    inp: &PitReturnInputs,
    from: Date,
    to: Date,
    manual: &Manual,
) -> Result<Kk05Form, AppError> {
    let mut form = make(inp, from, to, manual, false)?;
    if !manual.is_empty() {
        form.base = make(inp, from, to, &Manual::new(), false)?.base;
    }
    Ok(form)
}

pub fn build_with(
    inp: &PitReturnInputs,
    from: Date,
    to: Date,
    manual: &Manual,
) -> Result<Kk05Form, AppError> {
    let mut form = make(inp, from, to, manual, true)?;
    if manual.is_empty() {
        return Ok(form);
    }
    form.base = make(inp, from, to, &Manual::new(), true)?.base;
    let differ: Vec<&str> = form
        .rows
        .iter()
        .filter_map(|r| r.cell.as_ref())
        .filter(|c| form.base.get(&c.code) != Some(&c.amount))
        .map(|c| c.code.as_str())
        .collect();
    if !differ.is_empty() {
        let line = format!(
            "Chỉ tiêu khác số tổng hợp từ bảng lương do người lập sửa: [{}].",
            differ.join("], [")
        );
        form.warnings.push(line);
    }
    Ok(form)
}

#[allow(clippy::too_many_lines)]
fn make(
    inp: &PitReturnInputs,
    from: Date,
    to: Date,
    manual: &Manual,
    all: bool,
) -> Result<Kk05Form, AppError> {
    let (version, kind) = period_of(from, to)?;
    let (t, people) = totals(&inp.people);
    let mut b = Builder {
        manual,
        all,
        rows: Vec::new(),
        off_formula: Vec::new(),
    };
    let mut warnings = Vec::new();

    let people_n = "person";
    match version {
        Version::Tt89 => {
            b.calc("1", "Tổng số người lao động", "", "15", t.people, people_n);
            b.calc(
                "",
                "Trong đó: Cá nhân cư trú có hợp đồng lao động",
                "",
                "16",
                t.contract,
                people_n,
            );
            let wh = b.value("18", t.res.withheld_people) + b.value("19", t.non.withheld_people);
            b.calc(
                "2",
                "Tổng số cá nhân đã khấu trừ thuế",
                "[17]=[18]+[19]",
                "17",
                wh,
                people_n,
            );
            b.calc(
                "2.1",
                "Cá nhân cư trú",
                "",
                "18",
                t.res.withheld_people,
                people_n,
            );
            b.calc(
                "2.2",
                "Cá nhân không cư trú",
                "",
                "19",
                t.non.withheld_people,
                people_n,
            );
            let res_all = t.res.income + t.res.exempt;
            let non_all = t.non.income + t.non.exempt;
            b.calc(
                "3",
                "Tổng thu nhập chịu thuế trả cho cá nhân",
                "[20]=[21]+[22]",
                "20",
                b.value("21", res_all) + b.value("22", non_all),
                "vnd",
            );
            b.calc("3.1", "Cá nhân cư trú", "", "21", res_all, "vnd");
            b.calc("3.2", "Cá nhân không cư trú", "", "22", non_all, "vnd");
            b.manual_cell(
                "3.3",
                "Trong đó: Tổng thu nhập chịu thuế từ tiền phí mua bảo hiểm nhân thọ, bảo hiểm không bắt buộc khác của doanh nghiệp bảo hiểm không thành lập tại Việt Nam cho người lao động",
                "23",
                0,
                "nhập tay",
            );
            let given: i64 = ["25", "26", "27"]
                .iter()
                .map(|c| manual.get(*c).copied().unwrap_or(0))
                .sum();
            let rest = (t.exempt - given).max(0);
            if given > t.exempt {
                warnings.push(format!(
                    "Các khoản miễn nhập tay [25]+[26]+[27] ({given}) vượt tổng thu nhập được miễn trong bảng lương ({}): [28] đặt bằng 0.",
                    t.exempt
                ));
            }
            let at = b.rows.len();
            let c25 = b.manual_cell(
                "4.1",
                "Theo quy định của Hợp đồng dầu khí",
                "25",
                0,
                "nhập tay",
            );
            let c26 = b.manual_cell(
                "4.2",
                "Từ thực hiện nhiệm vụ khoa học, công nghệ và đổi mới sáng tạo",
                "26",
                0,
                "nhập tay",
            );
            let c27 = b.manual_cell(
                "4.3",
                "Thu nhập của chuyên gia hỗ trợ khởi nghiệp sáng tạo theo quy định",
                "27",
                0,
                "nhập tay",
            );
            let c28 = b.manual_cell("4.4", "Thu nhập được miễn khác", "28", rest, "bảng lương");
            let total_exempt = c25 + c26 + c27 + c28;
            let c24 = b.computed("24", total_exempt, "vnd", "công thức");
            let head = Kk05Row {
                stt: "4".to_owned(),
                label: "Tổng thu nhập được miễn trong kỳ".to_owned(),
                kind: "line",
                formula: "[24]=[25]+[26]+[27]+[28]".to_owned(),
                cell: Some(c24),
            };
            b.rows.insert(at, head);
            let res_wh = t.res.income_wh + t.res.exempt_wh;
            let non_wh = t.non.income_wh + t.non.exempt_wh;
            b.calc(
                "5",
                "Tổng thu nhập chịu thuế trả cho cá nhân thuộc diện phải khấu trừ thuế",
                "[29]=[30]+[31]",
                "29",
                b.value("30", res_wh) + b.value("31", non_wh),
                "vnd",
            );
            b.calc("5.1", "Cá nhân cư trú", "", "30", res_wh, "vnd");
            b.calc("5.2", "Cá nhân không cư trú", "", "31", non_wh, "vnd");
            b.calc(
                "6",
                "Thu nhập tính thuế",
                "[32]=[33]+[34]",
                "32",
                b.value("33", t.res.taxable_wh) + b.value("34", t.non.taxable_wh),
                "vnd",
            );
            b.calc("6.1", "Cá nhân cư trú", "", "33", t.res.taxable_wh, "vnd");
            b.calc(
                "6.2",
                "Cá nhân không cư trú",
                "",
                "34",
                t.non.taxable_wh,
                "vnd",
            );
            b.calc(
                "7",
                "Số thuế thu nhập cá nhân phải khấu trừ trong kỳ",
                "",
                "35",
                t.res.tax + t.non.tax,
                "vnd",
            );
            b.manual_cell("8", "Số thuế được miễn trong kỳ", "36", 0, "nhập tay");
        }
        Version::Tt80 => {
            b.calc("1", "Tổng số người lao động", "", "16", t.people, people_n);
            b.calc(
                "",
                "Trong đó: Cá nhân cư trú có hợp đồng lao động",
                "",
                "17",
                t.contract,
                people_n,
            );
            let wh = b.value("19", t.res.withheld_people) + b.value("20", t.non.withheld_people);
            b.calc(
                "2",
                "Tổng số cá nhân đã khấu trừ thuế",
                "[18]=[19]+[20]",
                "18",
                wh,
                people_n,
            );
            b.calc(
                "2.1",
                "Cá nhân cư trú",
                "",
                "19",
                t.res.withheld_people,
                people_n,
            );
            b.calc(
                "2.2",
                "Cá nhân không cư trú",
                "",
                "20",
                t.non.withheld_people,
                people_n,
            );
            b.calc(
                "3",
                "Tổng thu nhập chịu thuế (TNCT) trả cho cá nhân",
                "[21]=[22]+[23]",
                "21",
                b.value("22", t.res.income) + b.value("23", t.non.income),
                "vnd",
            );
            b.calc("3.1", "Cá nhân cư trú", "", "22", t.res.income, "vnd");
            b.calc("3.2", "Cá nhân không cư trú", "", "23", t.non.income, "vnd");
            let premium = b.manual_cell(
                "3.3",
                "Trong đó: Tổng TNCT từ tiền phí mua bảo hiểm nhân thọ, bảo hiểm không bắt buộc khác của doanh nghiệp bảo hiểm không thành lập tại Việt Nam cho người lao động",
                "24",
                0,
                "nhập tay",
            );
            b.manual_cell(
                "4",
                "Tổng TNCT được miễn theo quy định của Hợp đồng dầu khí",
                "25",
                0,
                "nhập tay",
            );
            b.calc(
                "5",
                "Tổng TNCT trả cho cá nhân thuộc diện phải khấu trừ thuế",
                "[26]=[27]+[28]",
                "26",
                b.value("27", t.res.income_wh) + b.value("28", t.non.income_wh),
                "vnd",
            );
            b.calc("5.1", "Cá nhân cư trú", "", "27", t.res.income_wh, "vnd");
            b.calc(
                "5.2",
                "Cá nhân không cư trú",
                "",
                "28",
                t.non.income_wh,
                "vnd",
            );
            b.calc(
                "6",
                "Tổng số thuế thu nhập cá nhân đã khấu trừ",
                "[29]=[30]+[31]",
                "29",
                b.value("30", t.res.tax) + b.value("31", t.non.tax),
                "vnd",
            );
            b.calc("6.1", "Cá nhân cư trú", "", "30", t.res.tax, "vnd");
            b.calc("6.2", "Cá nhân không cư trú", "", "31", t.non.tax, "vnd");
            b.calc(
                "6.3",
                "Trong đó: Tổng số thuế TNCN đã khấu trừ trên tiền phí mua bảo hiểm",
                "[32]=[24]×10%",
                "32",
                share(premium, 1000),
                "vnd",
            );
            if premium > 0 {
                warnings.push("Thuế khấu trừ trên phí bảo hiểm [32] không có trong bảng lương: nếu đã khấu trừ, số thuế này chưa nằm trong [29]–[31] (cộng thủ công vào bản kê khai chính thức).".to_owned());
            }
        }
    }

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

    let have: BTreeSet<&str> = inp.runs.iter().map(|(m, _)| m.as_str()).collect();
    let posted: BTreeSet<&str> = inp
        .runs
        .iter()
        .filter(|(_, s)| s == "posted")
        .map(|(m, _)| m.as_str())
        .collect();
    for m in months_of(from, to) {
        if !have.contains(m.as_str()) {
            warnings.push(format!(
                "Tháng {m} chưa có bảng lương: số liệu của tháng này bằng 0 trong tờ khai."
            ));
        } else if !posted.contains(m.as_str()) {
            warnings.push(format!(
                "Bảng lương tháng {m} còn là bản nháp nên chưa tính vào tờ khai: hãy ghi sổ bảng lương."
            ));
        }
    }
    if posted.is_empty() {
        warnings.push("Kỳ này không có bảng lương đã ghi sổ nào: các chỉ tiêu từ bảng lương đều bằng 0. Nếu có trả thu nhập từ tiền lương, tiền công trong kỳ thì vẫn phải nộp tờ khai (kể cả khi thuế khấu trừ bằng 0).".to_owned());
    }
    let no_tax_code = people
        .iter()
        .filter(|p| p.in_scope && p.tax_code.trim().is_empty())
        .map(|p| p.code.as_str())
        .collect::<BTreeSet<_>>()
        .len();
    if no_tax_code > 0 {
        warnings.push(format!(
            "{no_tax_code} người bị khấu trừ thuế chưa có mã số thuế (hoặc số định danh) trong danh mục đối tượng."
        ));
    }
    warnings.push("Nếu có đơn vị hạch toán phụ thuộc ở tỉnh khác nơi đặt trụ sở thì phải lập thêm phụ lục 05-1/PBT-KK-TNCN: chưa có trong chương trình.".to_owned());

    let (form_name, law) = match version {
        Version::Tt89 => (
            "Mẫu số 05/KK-TNCN (Thông tư 89/2026/TT-BTC)",
            "Thông tư 89/2026/TT-BTC, Điều 22: khai theo quý, kể cả khi không phát sinh khấu trừ",
        ),
        Version::Tt80 => (
            "Mẫu số 05/KK-TNCN (Thông tư 80/2021/TT-BTC, sửa bởi Thông tư 40/2025/TT-BTC)",
            "Thông tư 80/2021/TT-BTC: khai theo tháng hoặc quý (kỳ trước 01/7/2026)",
        ),
    };
    Ok(Kk05Form {
        from: format_date(from),
        to: format_date(to),
        period_label: period_label(from, kind),
        period_kind: match kind {
            PeriodKind::Month => "month",
            PeriodKind::Quarter => "quarter",
        },
        version: version.code(),
        form: "05/KK-TNCN",
        form_name,
        law,
        deadline: format_date(deadline_of(to, kind)),
        base: b
            .rows
            .iter()
            .filter_map(|r| r.cell.as_ref())
            .map(|c| (c.code.clone(), c.amount))
            .collect(),
        rows: b.rows,
        people,
        warnings,
        review: crate::review::text(crate::review::KK05).to_owned(),
    })
}

#[cfg(test)]
mod tests;
