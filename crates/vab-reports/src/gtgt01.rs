use crate::qtt05::Edit;
use crate::vat::summary_with;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use time::Date;
use vab_app::AppError;
use vab_app::ledger_read::{LedgerRead, NetCutoff, TaxRead};
use vab_domain::amortization::Month;
use vab_domain::dates::format_date;

mod carry;
use carry::carry_in;
pub use carry::chain_carry;

pub const REVIEW: &str = "DRAFT: cấu trúc, nhãn và công thức theo các trang đăng lại mẫu 01/GTGT (Thông tư 89/2026/TT-BTC cho kỳ từ 01/07/2026, Thông tư 80/2021/TT-BTC cho các kỳ trước), CHƯA đối chiếu bản gốc của Thông tư. Thuế suất 8% được gộp vào [32]/[33] cùng thuế suất 10%; hàng hóa, dịch vụ mua vào không chịu thuế (KCT) tính vào [23], mã KKKNT không đưa vào [23]/[24]; [41] là số dương (giá trị tuyệt đối khi kết quả âm); [22] lấy [43] của tờ khai kỳ trước đã lưu, chưa lưu thì tính chuỗi từ số dư đầu kỳ 133 qua các kỳ trước theo kỳ khai của từng năm (không có điều chỉnh/hoàn thuế đã khai), có thể nhập đè theo tờ khai đã nộp. Kế toán trưởng / chuyên gia thuế phải duyệt trước khi dùng để kê khai.";

pub const MANUAL_CODES: &[&str] = &[
    "22", "23a", "24a", "25", "32b", "34a", "37", "38", "39", "39a", "40b", "42",
];

pub type Manual = BTreeMap<String, i64>;

pub fn parse_manual(q: &HashMap<String, String>) -> Result<Manual, AppError> {
    let mut out = Manual::new();
    for code in MANUAL_CODES {
        let Some(raw) = q.get(&format!("m{code}")) else {
            continue;
        };
        let raw = raw.trim();
        if raw.is_empty() {
            continue;
        }
        let v: i64 = raw.parse().map_err(|_| {
            AppError::bad_request(
                "invalid_input",
                format!("Chỉ tiêu [{code}]: số tiền không hợp lệ ({raw})."),
            )
        })?;
        if v < 0 {
            return Err(AppError::bad_request(
                "invalid_input",
                format!("Chỉ tiêu [{code}]: số tiền không được âm."),
            ));
        }
        out.insert((*code).to_owned(), v);
    }
    Ok(out)
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct Gtgt01Cell {
    pub code: String,
    pub amount: i64,
    pub source: &'static str,
    pub editable: bool,
    pub overridden: bool,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct Gtgt01Row {
    pub stt: String,
    pub label: String,
    pub kind: &'static str,
    pub formula: String,
    pub value: Option<Gtgt01Cell>,
    pub tax: Option<Gtgt01Cell>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct Gtgt01Form {
    pub from: String,
    pub to: String,
    pub form: &'static str,
    pub form_name: &'static str,
    pub period_kind: &'static str,
    pub period_label: String,
    pub rows: Vec<Gtgt01Row>,
    pub base: BTreeMap<String, i64>,
    pub warnings: Vec<String>,
    pub review: String,
}

impl Gtgt01Form {
    pub fn cells(&self) -> impl Iterator<Item = &Gtgt01Cell> {
        self.rows
            .iter()
            .flat_map(|r| [r.value.as_ref(), r.tax.as_ref()])
            .flatten()
            .filter(|c| !c.code.is_empty())
    }

    pub fn amount(&self, code: &str) -> Option<i64> {
        self.cells().find(|c| c.code == code).map(|c| c.amount)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PeriodKind {
    Month,
    Quarter,
    Custom,
}

impl PeriodKind {
    fn name(self) -> &'static str {
        match self {
            PeriodKind::Month => "month",
            PeriodKind::Quarter => "quarter",
            PeriodKind::Custom => "custom",
        }
    }
}

pub fn period_kind(from: Date, to: Date) -> PeriodKind {
    if from.day() != 1 {
        return PeriodKind::Custom;
    }
    let first = Month::of(from);
    if to == first.last_day() {
        return PeriodKind::Month;
    }
    if (from.month() as u8 - 1).is_multiple_of(3) && to == first.plus(2).last_day() {
        return PeriodKind::Quarter;
    }
    PeriodKind::Custom
}

fn tt89_start() -> Date {
    Date::from_calendar_date(2026, time::Month::July, 1).expect("valid date")
}

fn period_label(kind: PeriodKind, from: Date, to: Date) -> String {
    match kind {
        PeriodKind::Month => format!("Tháng {:02}/{}", from.month() as u8, from.year()),
        PeriodKind::Quarter => format!("Quý {}/{}", (from.month() as u8 - 1) / 3 + 1, from.year()),
        PeriodKind::Custom => format!("Từ {} đến {}", format_date(from), format_date(to)),
    }
}

fn money(v: i64) -> String {
    let digits = v.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(ch);
    }
    if v < 0 { format!("-{out}") } else { out }
}

struct Cells<'a> {
    given: &'a Manual,
    all: bool,
    used: BTreeSet<&'static str>,
    off_formula: Vec<(&'static str, i64, i64)>,
}

impl Cells<'_> {
    fn put(&mut self, code: &'static str, auto: i64, source: &'static str) -> Gtgt01Cell {
        let editable = self.all || MANUAL_CODES.contains(&code);
        let given = self.given.get(code).copied().filter(|_| editable);
        if editable {
            self.used.insert(code);
        }
        if let Some(v) = given
            && self.all
            && source == "công thức"
            && v != auto
        {
            self.off_formula.push((code, v, auto));
        }
        Gtgt01Cell {
            code: code.to_owned(),
            amount: given.unwrap_or(auto),
            source: if given.is_some() {
                "nhập tay"
            } else {
                source
            },
            editable,
            overridden: given.is_some(),
        }
    }
}

fn memo(amount: i64) -> Gtgt01Cell {
    Gtgt01Cell {
        code: String::new(),
        amount,
        source: "hóa đơn",
        editable: false,
        overridden: false,
    }
}

fn over_limit(code: &str, v: i64, limit: &str, max: i64, kept: bool) -> String {
    let what = if kept {
        "kiểm tra lại".to_owned()
    } else {
        format!("lấy bằng [{limit}]")
    };
    format!(
        "[{code}] ({}) vượt [{limit}] ({}): {what}.",
        money(v),
        money(max)
    )
}

pub async fn build<R: LedgerRead + TaxRead>(
    db_: &R,
    from: Date,
    to: Date,
    manual: &Manual,
) -> Result<Gtgt01Form, AppError> {
    let mut form = make(db_, from, to, manual, &[], false).await?;
    if !manual.is_empty() {
        form.base = make(db_, from, to, &Manual::new(), &[], false).await?.base;
    }
    Ok(form)
}

pub async fn build_with<R: LedgerRead + TaxRead>(
    db_: &R,
    from: Date,
    to: Date,
    edits: &[Edit],
) -> Result<Gtgt01Form, AppError> {
    let mut given = Manual::new();
    for e in edits.iter().filter(|e| e.sheet.is_empty()) {
        let v = e.value.trim().parse().map_err(|_| {
            AppError::bad_request(
                "invalid_input",
                format!("Chỉ tiêu [{}]: số tiền không hợp lệ ({}).", e.code, e.value),
            )
        })?;
        given.insert(e.code.clone(), v);
    }
    let mut form = make(db_, from, to, &given, edits, true).await?;
    if edits.is_empty() {
        return Ok(form);
    }
    form.base = make(db_, from, to, &Manual::new(), &[], true).await?.base;
    let differ: Vec<&str> = form
        .cells()
        .filter(|c| form.base.get(&c.code) != Some(&c.amount))
        .map(|c| c.code.as_str())
        .collect();
    if !differ.is_empty() {
        let line = format!(
            "Chỉ tiêu khác số tổng hợp từ sổ do người lập sửa: [{}].",
            differ.join("], [")
        );
        form.warnings.push(line);
    }
    Ok(form)
}

#[allow(clippy::too_many_lines)]
async fn make<R: LedgerRead + TaxRead>(
    db_: &R,
    from: Date,
    to: Date,
    manual: &Manual,
    edits: &[Edit],
    all: bool,
) -> Result<Gtgt01Form, AppError> {
    let s = summary_with(db_, from, to, edits).await?;
    let new = from >= tt89_start();
    let kind = period_kind(from, to);
    let mut warnings: Vec<String> = Vec::new();
    if from < tt89_start() && to >= tt89_start() {
        warnings.push(
            "Kỳ vắt qua ngày 01/07/2026: tờ khai chỉ dùng được cho kỳ trọn vẹn trước hoặc sau ngày này (đang dùng mẫu theo ngày bắt đầu kỳ)."
                .into(),
        );
    }
    if kind == PeriodKind::Custom {
        warnings.push(
            "Kỳ tùy chọn (không phải tháng hoặc quý trọn vẹn): [22] lấy theo số dư nợ 133 trên sổ cái trước kỳ."
                .into(),
        );
    }

    let (mut o26, mut o29, mut o30, mut v31, mut o32, mut v33, mut o32a) = (0, 0, 0, 0, 0, 0, 0);
    let (mut i23, mut i24) = (0i64, 0i64);
    let (mut base8, mut vat8) = (0i64, 0i64);
    let (mut skipped_in_base, mut skipped_in_n) = (0i64, 0usize);
    for r in &s.rows {
        match r.vat_code.as_str() {
            "KCT" => {
                o26 += r.output_base;
                i23 += r.input_base;
            }
            "KKKNT" => {
                o32a += r.output_base;
                skipped_in_base += r.input_base;
                skipped_in_n += usize::from(r.input_base != 0);
            }
            "0" | "5" | "8" | "10" => {
                match r.vat_code.as_str() {
                    "0" => o29 += r.output_base,
                    "5" => {
                        o30 += r.output_base;
                        v31 += r.output_vat;
                    }
                    code => {
                        o32 += r.output_base;
                        v33 += r.output_vat;
                        if code == "8" {
                            base8 += r.output_base;
                            vat8 += r.output_vat;
                        }
                    }
                }
                i23 += r.input_base;
                i24 += r.input_vat;
            }
            other => {
                if r.output_base != 0 || r.output_vat != 0 || r.input_base != 0 || r.input_vat != 0
                {
                    let name = if other.is_empty() {
                        "(không có mã thuế suất)"
                    } else {
                        other
                    };
                    warnings.push(format!(
                        "Mã thuế suất {name} chưa ánh xạ vào tờ khai, bị bỏ qua: đầu ra {} / thuế {}, đầu vào {} / thuế {}.",
                        money(r.output_base),
                        money(r.output_vat),
                        money(r.input_base),
                        money(r.input_vat)
                    ));
                }
            }
        }
    }
    if skipped_in_n > 0 {
        warnings.push(format!(
            "Hàng hóa, dịch vụ mua vào không kê khai, tính nộp thuế (mã KKKNT) trị giá {} không đưa vào [23]/[24].",
            money(skipped_in_base)
        ));
    }

    let mut f = Cells {
        given: manual,
        all,
        used: BTreeSet::new(),
        off_formula: Vec::new(),
    };
    let c21 = f.put("21", i64::from(s.rows.is_empty()), "hóa đơn");
    let carry = carry_in(db_, from, kind).await?;
    let c22 = f.put("22", carry.value, carry.source);
    if !c22.overridden {
        warnings.extend(carry.note);
        if carry.value != carry.ledger {
            warnings.push(format!(
                "[22] lấy từ {} là {} nhưng số dư nợ 133 trên sổ cái trước kỳ là {}: kiểm tra việc bù trừ cuối kỳ (Nợ 3331/Có 133), các điều chỉnh [37]/[38] hoặc hoàn thuế của kỳ trước; nếu tờ khai kỳ trước đã nộp có số [43] khác thì nhập đè vào [22].",
                carry.source,
                money(carry.value),
                money(carry.ledger)
            ));
        }
    }
    let c23 = f.put("23", i23, "hóa đơn");
    let c24 = f.put("24", i24, "hóa đơn");
    let (a23, a24) = (c23.amount, c24.amount);
    let c23a = f.put("23a", 0, "nhập tay");
    let c24a = f.put("24a", 0, "nhập tay");
    let c25 = f.put("25", a24 - s.input_vat_refused, "công thức");
    if s.input_vat_refused != 0 {
        warnings.push(format!(
            "Kế toán chọn Không được khấu trừ {} thuế đầu vào: [25] đã trừ phần này. TK 133 trên sổ cái không đổi; cần giảm thì lập chứng từ chuyển vào chi phí hoặc giá trị hàng mua.",
            money(s.input_vat_refused)
        ));
    }
    if c25.amount > a24 {
        warnings.push(format!(
            "[25] ({}) lớn hơn [24] ({}): thuế được khấu trừ không thể vượt thuế đầu vào.",
            money(c25.amount),
            money(a24)
        ));
    }
    if c23a.amount > a23 || c24a.amount > a24 {
        warnings.push("[23a]/[24a] (hàng nhập khẩu) lớn hơn [23]/[24] (tổng mua vào).".into());
    }
    let c26 = f.put("26", o26, "hóa đơn");
    let c29 = f.put("29", o29, "hóa đơn");
    let c30 = f.put("30", o30, "hóa đơn");
    let c31 = f.put("31", v31, "hóa đơn");
    let c32 = f.put("32", o32, "hóa đơn");
    let c33 = f.put("33", v33, "hóa đơn");
    let c32a = f.put("32a", o32a, "hóa đơn");
    let c32b = new.then(|| f.put("32b", 0, "nhập tay"));
    let c34a = new.then(|| f.put("34a", 0, "nhập tay"));
    let c39 = f.put(if new { "39a" } else { "39" }, 0, "nhập tay");
    let extra = |c: &Option<Gtgt01Cell>| c.as_ref().map_or(0, |c| c.amount);
    let c27 = f.put(
        "27",
        c29.amount + c30.amount + c32.amount + c32a.amount - extra(&c32b),
        "công thức",
    );
    let c28 = f.put("28", c31.amount + c33.amount, "công thức");
    let c34 = f.put("34", c26.amount + c27.amount + extra(&c34a), "công thức");
    let c35 = f.put("35", c28.amount, "công thức");
    let c36 = f.put("36", c35.amount - c25.amount, "công thức");
    let c37 = f.put("37", 0, "nhập tay");
    let c38 = f.put("38", 0, "nhập tay");
    let x = c36.amount - c22.amount + c37.amount - c38.amount - c39.amount;
    let c40a = f.put("40a", x.max(0), "công thức");
    let mut c40b = f.put("40b", 0, "nhập tay");
    if c40b.amount > c40a.amount {
        warnings.push(over_limit("40b", c40b.amount, "40a", c40a.amount, all));
        if !all {
            c40b.amount = c40a.amount;
        }
    }
    let c40 = f.put("40", c40a.amount - c40b.amount, "công thức");
    let c41 = f.put("41", (-x).max(0), "công thức");
    let mut c42 = f.put("42", 0, "nhập tay");
    if c42.amount > c41.amount {
        warnings.push(over_limit("42", c42.amount, "41", c41.amount, all));
        if !all {
            c42.amount = c41.amount;
        }
    }
    let c43 = f.put("43", c41.amount - c42.amount, "công thức");
    for k in manual.keys() {
        if !f.used.contains(k.as_str()) {
            warnings.push(format!("Chỉ tiêu [{k}] không có trong mẫu này, bỏ qua."));
        }
    }
    if !f.off_formula.is_empty() {
        let list: Vec<String> = f
            .off_formula
            .iter()
            .map(|(code, given, right)| {
                format!(
                    "[{code}] đang là {}, theo công thức là {}",
                    money(*given),
                    money(*right)
                )
            })
            .collect();
        warnings.push(format!(
            "Chỉ tiêu người lập sửa khác kết quả công thức: {}.",
            list.join("; ")
        ));
    }

    let mut rows: Vec<Gtgt01Row> = Vec::new();
    let mut push = |stt: &str,
                    label: &str,
                    kind: &'static str,
                    formula: &str,
                    value: Option<Gtgt01Cell>,
                    tax: Option<Gtgt01Cell>| {
        rows.push(Gtgt01Row {
            stt: stt.to_owned(),
            label: label.to_owned(),
            kind,
            formula: formula.to_owned(),
            value,
            tax,
        });
    };
    push(
        "A",
        "Không phát sinh hoạt động mua, bán trong kỳ",
        "flag",
        "",
        Some(c21),
        None,
    );
    push(
        "B",
        "Thuế giá trị gia tăng còn được khấu trừ kỳ trước chuyển sang",
        "line",
        "",
        None,
        Some(c22),
    );
    push(
        "C",
        "Kê khai thuế giá trị gia tăng phải nộp ngân sách nhà nước",
        "heading",
        "",
        None,
        None,
    );
    push(
        "I",
        "Hàng hóa, dịch vụ mua vào trong kỳ",
        "heading",
        "",
        None,
        None,
    );
    push(
        "1",
        "Giá trị và thuế giá trị gia tăng của hàng hóa, dịch vụ mua vào",
        "line",
        "",
        Some(c23),
        Some(c24),
    );
    push(
        "",
        "Trong đó: hàng hóa nhập khẩu",
        "line",
        "",
        Some(c23a),
        Some(c24a),
    );
    push(
        "2",
        if new {
            "Thuế giá trị gia tăng của hàng hóa, dịch vụ mua vào được khấu trừ kỳ này"
        } else {
            "Tổng số thuế giá trị gia tăng được khấu trừ kỳ này"
        },
        "line",
        "",
        None,
        Some(c25),
    );
    push(
        "II",
        "Hàng hóa, dịch vụ bán ra trong kỳ",
        "heading",
        "",
        None,
        None,
    );
    push(
        "1",
        "Hàng hóa, dịch vụ bán ra không chịu thuế giá trị gia tăng",
        "line",
        "",
        Some(c26),
        None,
    );
    push(
        "2",
        "Hàng hóa, dịch vụ bán ra chịu thuế giá trị gia tăng",
        "line",
        if new {
            "[27]=[29]+[30]+[32]+[32a]-[32b]; [28]=[31]+[33]"
        } else {
            "[27]=[29]+[30]+[32]+[32a]; [28]=[31]+[33]"
        },
        Some(c27),
        Some(c28),
    );
    push(
        "a",
        "Hàng hóa, dịch vụ bán ra chịu thuế suất 0%",
        "line",
        "",
        Some(c29),
        None,
    );
    push(
        "b",
        "Hàng hóa, dịch vụ bán ra chịu thuế suất 5%",
        "line",
        "",
        Some(c30),
        Some(c31),
    );
    push(
        "c",
        "Hàng hóa, dịch vụ bán ra chịu thuế suất 10%",
        "line",
        "",
        Some(c32),
        Some(c33),
    );
    if base8 != 0 || vat8 != 0 {
        push(
            "",
            "Trong đó: chịu thuế suất 8% (đã gộp vào [32]/[33])",
            "memo",
            "",
            Some(memo(base8)),
            Some(memo(vat8)),
        );
    }
    push(
        "d",
        if new {
            "Hàng hóa, dịch vụ bán ra không kê khai tính nộp thuế"
        } else {
            "Hàng hóa, dịch vụ bán ra không tính thuế"
        },
        "line",
        "",
        Some(c32a),
        None,
    );
    if new {
        push(
            "e",
            "Hàng hóa, dịch vụ bán ra không tính vào giá tính thuế giá trị gia tăng",
            "line",
            "",
            c32b,
            None,
        );
        push(
            "3",
            "Hàng hóa, dịch vụ bán ra không thuộc phạm vi điều chỉnh của pháp luật thuế giá trị gia tăng",
            "line",
            "",
            c34a,
            None,
        );
    }
    push(
        if new { "4" } else { "3" },
        "Tổng doanh thu và thuế giá trị gia tăng của hàng hóa, dịch vụ bán ra",
        "line",
        if new {
            "[34]=[26]+[27]+[34a]; [35]=[28]"
        } else {
            "[34]=[26]+[27]; [35]=[28]"
        },
        Some(c34),
        Some(c35),
    );
    push(
        "III",
        "Thuế giá trị gia tăng phát sinh trong kỳ",
        "line",
        "[36]=[35]-[25]",
        None,
        Some(c36),
    );
    push(
        "IV",
        "Điều chỉnh tăng, giảm thuế giá trị gia tăng còn được khấu trừ của các kỳ trước",
        "heading",
        "",
        None,
        None,
    );
    push("1", "Điều chỉnh giảm", "line", "", None, Some(c37));
    push("2", "Điều chỉnh tăng", "line", "", None, Some(c38));
    push(
        "V",
        if new {
            "Thuế giá trị gia tăng nhận bàn giao được khấu trừ trong kỳ"
        } else {
            "Thuế giá trị gia tăng đã nộp ở địa phương khác của hoạt động kinh doanh xây dựng, lắp đặt, bán hàng, bất động sản ngoại tỉnh"
        },
        "line",
        "",
        None,
        Some(c39),
    );
    push(
        "VI",
        "Xác định nghĩa vụ thuế giá trị gia tăng phải nộp trong kỳ",
        "heading",
        "",
        None,
        None,
    );
    let x_formula = if new {
        "[36]-[22]+[37]-[38]-[39a]"
    } else {
        "[36]-[22]+[37]-[38]-[39]"
    };
    push(
        "1",
        "Thuế giá trị gia tăng phải nộp của hoạt động sản xuất kinh doanh trong kỳ",
        "line",
        &format!("[40a]=({x_formula}) ≥ 0"),
        None,
        Some(c40a),
    );
    push(
        "2",
        "Thuế giá trị gia tăng mua vào của dự án đầu tư được bù trừ với thuế giá trị gia tăng còn phải nộp của hoạt động sản xuất kinh doanh cùng kỳ tính thuế",
        "line",
        "[40b] ≤ [40a]",
        None,
        Some(c40b),
    );
    push(
        "3",
        "Thuế giá trị gia tăng còn phải nộp trong kỳ",
        "line",
        "[40]=[40a]-[40b]",
        None,
        Some(c40),
    );
    push(
        "4",
        "Thuế giá trị gia tăng chưa khấu trừ hết kỳ này",
        "line",
        &format!("[41]=-({x_formula}) khi kết quả < 0"),
        None,
        Some(c41),
    );
    push(
        "4.1",
        if new {
            "Thuế giá trị gia tăng đề nghị hoàn"
        } else {
            "Tổng số thuế giá trị gia tăng đề nghị hoàn"
        },
        "line",
        "[42] ≤ [41]",
        None,
        Some(c42),
    );
    push(
        "4.2",
        "Thuế giá trị gia tăng còn được khấu trừ chuyển kỳ sau",
        "line",
        "[43]=[41]-[42]",
        None,
        Some(c43),
    );

    let mut form = Gtgt01Form {
        from: format_date(from),
        to: format_date(to),
        form: if new { "TT89" } else { "TT80" },
        form_name: if new {
            "Mẫu số 01/GTGT (Thông tư 89/2026/TT-BTC)"
        } else {
            "Mẫu số 01/GTGT (Thông tư 80/2021/TT-BTC)"
        },
        period_kind: kind.name(),
        period_label: period_label(kind, from, to),
        rows,
        base: BTreeMap::new(),
        warnings,
        review: crate::review::text(crate::review::GTGT01).to_owned(),
    };
    form.base = form.cells().map(|c| (c.code.clone(), c.amount)).collect();
    Ok(form)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn money_groups_thousands() {
        assert_eq!(money(0), "0");
        assert_eq!(money(999), "999");
        assert_eq!(money(1_000), "1.000");
        assert_eq!(money(200_000), "200.000");
        assert_eq!(money(-1_234_567), "-1.234.567");
    }

    #[test]
    fn period_kinds() {
        let d = |y, m, day| {
            Date::from_calendar_date(y, time::Month::try_from(m).unwrap(), day).unwrap()
        };
        assert_eq!(
            period_kind(d(2026, 7, 1), d(2026, 7, 31)),
            PeriodKind::Month
        );
        assert_eq!(
            period_kind(d(2026, 7, 1), d(2026, 9, 30)),
            PeriodKind::Quarter
        );
        assert_eq!(
            period_kind(d(2026, 2, 1), d(2026, 4, 30)),
            PeriodKind::Custom
        );
        assert_eq!(
            period_kind(d(2026, 7, 2), d(2026, 7, 31)),
            PeriodKind::Custom
        );
        assert_eq!(
            period_kind(d(2026, 2, 1), d(2026, 2, 28)),
            PeriodKind::Month
        );
        assert_eq!(
            period_kind(d(2026, 1, 1), d(2026, 12, 31)),
            PeriodKind::Custom
        );
    }

    #[test]
    fn manual_parsing_checks_values() {
        let mut q = HashMap::new();
        q.insert("m37".to_owned(), "1500".to_owned());
        q.insert("m38".to_owned(), "  ".to_owned());
        q.insert("other".to_owned(), "x".to_owned());
        let m = parse_manual(&q).unwrap();
        assert_eq!(m.get("37"), Some(&1500));
        assert!(!m.contains_key("38"));
        q.insert("m42".to_owned(), "-1".to_owned());
        assert!(parse_manual(&q).is_err());
        q.insert("m42".to_owned(), "abc".to_owned());
        assert!(parse_manual(&q).is_err());
    }
}
