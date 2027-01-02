use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Rates,
    Objects,
    Opening,
    StockItems,
    StockOpening,
    Assets,
    Employees,
    Vouchers,
    BankStatement,
    Dependents,
    Attendance,
    Leaves,
}

impl Kind {
    pub fn parse(s: &str) -> Option<Kind> {
        match s {
            "rates" => Some(Kind::Rates),
            "objects" => Some(Kind::Objects),
            "opening" => Some(Kind::Opening),
            "stock-items" => Some(Kind::StockItems),
            "stock-opening" => Some(Kind::StockOpening),
            "assets" => Some(Kind::Assets),
            "employees" => Some(Kind::Employees),
            "vouchers" => Some(Kind::Vouchers),
            "bank-statement" => Some(Kind::BankStatement),
            "dependents" => Some(Kind::Dependents),
            "attendance" => Some(Kind::Attendance),
            "leaves" => Some(Kind::Leaves),
            _ => None,
        }
    }

    pub fn headers(self) -> &'static [&'static str] {
        match self {
            Kind::Rates => &["Tiền tệ", "Ngày (dd/MM/yyyy)", "Tỷ giá"],
            Kind::Objects => &[
                "Mã",
                "Tên",
                "Loại (customer/supplier/employee/other)",
                "Mã số thuế",
                "Địa chỉ",
            ],
            Kind::Opening => &[
                "Tài khoản",
                "Bên (Nợ/Có)",
                "Số tiền",
                "Mã đối tượng",
                "Tiền tệ",
                "Nguyên tệ (số tiền ngoại tệ, được có số lẻ, ví dụ 1250,50)",
                "Tỷ giá",
            ],
            Kind::StockItems => &[
                "Mã hàng",
                "Tên",
                "Đơn vị tính",
                "Phương pháp (moving_average/period_average/fifo)",
                "TK kho (vd 156)",
                "TK giá vốn (vd 632)",
            ],
            Kind::StockOpening => &[
                "Mã hàng",
                "Mã kho",
                "Ngày (dd/MM/yyyy)",
                "Số lượng",
                "Giá trị (đồng)",
            ],
            Kind::Assets => &[
                "Mã thẻ",
                "Tên",
                "Loại (fixed/prepaid)",
                "TK nguyên giá (211…, 242)",
                "TK hao mòn/phân bổ (bỏ trống = theo TK nguyên giá)",
                "TK chi phí (6274, 6424…)",
                "Nguyên giá (đồng)",
                "Giá trị thanh lý (đồng)",
                "Số tháng sử dụng/phân bổ",
                "Ngày đưa vào sử dụng (dd/MM/yyyy)",
                "Bắt đầu (next_month/same_month)",
                "Đã khấu hao trước kỳ sổ (bỏ trống = tự tính)",
                "Ghi chú",
            ],
            Kind::BankStatement => &[
                "Ngày giao dịch (dd/MM/yyyy)",
                "Diễn giải",
                "Số tham chiếu",
                "Tiền vào (ghi có tại ngân hàng)",
                "Tiền ra (ghi nợ tại ngân hàng)",
            ],
            Kind::Vouchers => &[
                "Loại chứng từ (PKT, PT, PC, BN, BC…; bỏ trống = PKT)",
                "Số chứng từ (các dòng cùng số thành một chứng từ)",
                "Ngày chứng từ (dd/MM/yyyy)",
                "Diễn giải chung",
                "TK Nợ",
                "TK Có",
                "Số tiền (đồng)",
                "Mã đối tượng bên Nợ",
                "Mã đối tượng bên Có",
                "Diễn giải dòng",
            ],
            Kind::Dependents => &[
                "Mã nhân viên",
                "Họ tên người phụ thuộc",
                "Quan hệ (con, vợ, chồng, bố, mẹ…)",
                "Mã số thuế (nếu có)",
                "Từ tháng (MM/yyyy)",
                "Đến tháng (MM/yyyy, bỏ trống = còn tính)",
            ],
            Kind::Attendance => &[
                "Tháng (MM/yyyy)",
                "Mã nhân viên",
                "Ngày công chuẩn của tháng",
                "Ngày đi làm thực tế",
                "Ngày nghỉ vẫn hưởng lương",
                "Giờ làm thêm ngày thường",
                "Giờ làm thêm ngày nghỉ",
                "Giờ làm thêm ngày lễ",
                "Giờ làm việc ban đêm",
                "Thu nhập khác chịu thuế (đồng)",
                "Thu nhập khác miễn thuế (đồng)",
                "Ghi chú",
            ],
            Kind::Leaves => &[
                "Mã nhân viên",
                "Loại nghỉ (thai sản, ốm đau, không lương)",
                "Từ ngày (dd/MM/yyyy)",
                "Đến ngày (dd/MM/yyyy)",
                "Ghi chú",
            ],
            Kind::Employees => &[
                "Mã nhân viên",
                "Họ tên",
                "Mã số thuế cá nhân",
                "Nhóm chi phí (direct/production/selling/admin)",
                "Cách tính thuế (progressive/flat/nonresident)",
                "Đóng BHXH, BHYT (x = có)",
                "Đóng BHTN (x = có)",
                "Đoàn viên (x = có)",
                "Lương thường kỳ (đồng)",
                "Lương đóng bảo hiểm (đồng)",
                "Ngày bắt đầu (dd/MM/yyyy)",
                "Ngày nghỉ việc (dd/MM/yyyy)",
                "Ghi chú",
                "Mã số BHXH (10 chữ số, để trống nếu chưa có)",
                "Số CCCD/hộ chiếu (để trống nếu chưa có)",
            ],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RateRow {
    pub row: usize,
    pub currency: String,
    pub date: Date,
    pub rate: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObjectRow {
    pub code: String,
    pub name: String,
    pub kind: String,
    pub tax_code: String,
    pub address: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct ParsedObjects {
    pub rows: Vec<ObjectRow>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpeningRow {
    pub row: usize,
    pub account: String,
    pub debit: bool,
    pub amount: i64,
    pub object: Option<String>,
    pub currency: Option<String>,
    pub original: Option<String>,
    pub rate: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StockItemRow {
    pub code: String,
    pub name: String,
    pub unit: String,
    pub method: String,
    pub inventory_account: String,
    pub cogs_account: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StockOpeningRow {
    pub row: usize,
    pub item: String,
    pub warehouse: String,
    pub date: Date,
    pub qty: String,
    pub amount: i64,
    pub grouped: Option<String>,
}

pub fn template(kind: Kind) -> Result<Vec<u8>, AppError> {
    let mut wb = Workbook::new();
    let ws = wb.add_worksheet();
    let bold = Format::new().set_bold();
    for (i, h) in kind.headers().iter().enumerate() {
        let col = u16::try_from(i).unwrap_or(0);
        ws.write_string_with_format(0, col, *h, &bold)
            .map_err(AppError::internal)?;
        ws.set_column_width(col, 24.0).map_err(AppError::internal)?;
    }
    wb.save_to_buffer().map_err(AppError::internal)
}

pub const MAX_ROWS: u32 = 100_000;
pub const MAX_COLS: u32 = 200;
const MAX_CELLS: usize = 2_000_000;
const MAX_TEXT: usize = 100 * 1024 * 1024;
const READ_TIME: Duration = Duration::from_secs(60);

pub fn too_large(hint: &str) -> AppError {
    let m = "Tệp vượt mức cho phép: tối đa 100.000 dòng và 200 cột. Chia tệp rồi nhập lại.";
    AppError::bad_request(
        "import_too_large",
        if hint.is_empty() {
            m.to_owned()
        } else {
            format!("{m} {hint}")
        },
    )
}

fn unreadable(m: &str) -> AppError {
    AppError::bad_request("import_invalid", m)
}

fn address(row: u32, col: u32) -> String {
    let (mut c, mut s) = (col, String::new());
    loop {
        s.insert(0, char::from(b'A' + (c % 26) as u8));
        if c < 26 {
            return format!("{s}{}", u64::from(row) + 1);
        }
        c = c / 26 - 1;
    }
}

pub struct Budget {
    cells: usize,
    until: Instant,
}

impl Budget {
    pub fn new() -> Budget {
        Budget {
            cells: 0,
            until: Instant::now() + READ_TIME,
        }
    }
}

impl Default for Budget {
    fn default() -> Self {
        Self::new()
    }
}

pub fn open_xlsx(bytes: &[u8]) -> Result<Xlsx<Cursor<&[u8]>>, AppError> {
    open_workbook_from_rs(Cursor::new(bytes))
        .map_err(|_| unreadable("Tệp không phải Excel .xlsx hợp lệ."))
}

pub fn scan_sheet<'a>(
    wb: &'a mut Xlsx<Cursor<&[u8]>>,
    name: &str,
    budget: &mut Budget,
    mut each: impl FnMut(u32, u32, DataRef<'a>) -> Result<(), AppError>,
) -> Result<(), AppError> {
    let broken = || unreadable(&format!("Không đọc được trang tính {name}."));
    let mut cells = match wb.worksheet_cells_reader(name) {
        Ok(c) => c,
        Err(XlsxError::NotAWorksheet(_)) => return Ok(()),
        Err(_) => return Err(broken()),
    };
    while let Some(cell) = cells.next_cell().map_err(|_| broken())? {
        let (row, col) = cell.get_position();
        let v = cell.get_value();
        let blank = match v {
            DataRef::Empty => true,
            DataRef::SharedString(s) => s.len() <= 64 && s.trim().is_empty(),
            DataRef::String(s) => s.len() <= 64 && s.trim().is_empty(),
            _ => false,
        };
        if blank {
            continue;
        }
        if row > MAX_ROWS || col >= MAX_COLS {
            return Err(too_large(&format!(
                "Trang {name} có dữ liệu ở ô {}; nếu là ô thừa thì xóa các dòng, cột đó.",
                address(row, col)
            )));
        }
        budget.cells += 1;
        if budget.cells > MAX_CELLS {
            return Err(too_large("Tệp có quá 2 triệu ô dữ liệu."));
        }
        if budget.cells.is_multiple_of(1024) && Instant::now() > budget.until {
            return Err(too_large("Đọc tệp quá 60 giây chưa xong."));
        }
        each(row, col, v.clone())?;
    }
    Ok(())
}

pub(super) struct Row {
    pub number: usize,
    cells: Vec<(usize, Data)>,
}

impl Row {
    pub fn get(&self, col: usize) -> Option<&Data> {
        let i = self.cells.binary_search_by_key(&col, |c| c.0).ok()?;
        Some(&self.cells[i].1)
    }
    pub fn first(&self) -> Option<&Data> {
        self.get(0)
    }
    pub fn cells(&self) -> impl Iterator<Item = (usize, &Data)> {
        self.cells.iter().map(|(c, d)| (*c, d))
    }
}

pub(super) fn sheet(bytes: &[u8]) -> Result<Vec<Row>, AppError> {
    let mut wb = open_xlsx(bytes)?;
    let name = wb
        .sheet_names()
        .first()
        .cloned()
        .ok_or_else(|| unreadable("Tệp Excel không có trang tính nào."))?;
    let mut rows: BTreeMap<u32, Vec<(usize, Data)>> = BTreeMap::new();
    let mut text = 0usize;
    scan_sheet(&mut wb, &name, &mut Budget::new(), |row, col, v| {
        text += match &v {
            DataRef::SharedString(s) => s.len(),
            DataRef::String(s) | DataRef::DateTimeIso(s) | DataRef::DurationIso(s) => s.len(),
            _ => 0,
        };
        if text > MAX_TEXT {
            return Err(too_large("Tệp có quá nhiều chữ."));
        }
        rows.entry(row).or_default().push((col as usize, v.into()));
        Ok(())
    })?;
    let left = rows
        .values()
        .flat_map(|r| r.iter().map(|c| c.0))
        .min()
        .unwrap_or(0);
    Ok(rows
        .into_iter()
        .map(|(n, mut cells)| {
            cells.reverse();
            cells.sort_by_key(|c| c.0);
            cells.dedup_by_key(|c| c.0);
            for c in &mut cells {
                c.0 -= left;
            }
            Row {
                number: n as usize + 1,
                cells,
            }
        })
        .collect())
}

pub(super) fn text(d: Option<&Data>) -> String {
    match d {
        None | Some(Data::Empty) => String::new(),
        Some(Data::String(s)) => s.trim().to_owned(),
        Some(Data::Float(f)) if f.fract() == 0.0 && f.abs() < 1e15 => format!("{}", *f as i64),
        Some(Data::Float(f)) => f.to_string(),
        Some(Data::Int(i)) => i.to_string(),
        Some(other) => other.to_string().trim().to_owned(),
    }
}

enum Shape {
    Plain {
        int: String,
        frac: String,
    },
    OneMark {
        mark: char,
        int: String,
        tail: String,
    },
}

fn split_number(raw: &str) -> Option<(bool, Shape)> {
    let t = raw.trim();
    let (neg, t) = match t.strip_prefix('(').and_then(|x| x.strip_suffix(')')) {
        Some(x) => (true, x.trim()),
        None => match t.strip_prefix('-') {
            Some(x) => (true, x.trim()),
            None => (false, t),
        },
    };
    let t: String = t
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .collect();
    if t.len() > 40 {
        return None;
    }
    let marks: Vec<char> = t.chars().filter(|c| !c.is_ascii_digit()).collect();
    let parts: Vec<&str> = t.split(|c: char| !c.is_ascii_digit()).collect();
    if parts.iter().any(|p| p.is_empty()) || marks.iter().any(|m| !matches!(m, '.' | ',' | ' ')) {
        return None;
    }
    let grouped = |p: &[&str]| {
        (1..=3).contains(&p[0].len())
            && !p[0].starts_with('0')
            && p[1..].iter().all(|x| x.len() == 3)
    };
    let plain = |int: String, frac: &str| {
        Some((
            neg,
            Shape::Plain {
                int,
                frac: frac.to_owned(),
            },
        ))
    };
    let (Some(&first), Some(&last)) = (marks.first(), marks.last()) else {
        return plain(t, "");
    };
    let n = parts.len();
    if marks.iter().all(|m| *m == first) {
        if n == 2 && first != ' ' {
            if grouped(&parts) {
                return Some((
                    neg,
                    Shape::OneMark {
                        mark: first,
                        int: parts[0].to_owned(),
                        tail: parts[1].to_owned(),
                    },
                ));
            }
            return plain(parts[0].to_owned(), parts[1]);
        }
        return grouped(&parts).then(|| plain(parts.concat(), ""))?;
    }
    let head = &marks[..n - 2];
    (last != ' ' && head.iter().all(|m| *m == first) && first != last && grouped(&parts[..n - 1]))
        .then(|| plain(parts[..n - 1].concat(), parts[n - 1]))?
}

fn quote(d: Option<&Data>) -> String {
    let t = text(d);
    let short: String = t.chars().take(40).collect();
    if short.len() < t.len() {
        format!("“{short}…”")
    } else {
        format!("“{short}”")
    }
}

fn unsure(d: Option<&Data>, int: &str, tail: &str) -> String {
    let frac = tail.trim_end_matches('0');
    let small = if frac.is_empty() {
        int.to_owned()
    } else {
        format!("{int},{frac}")
    };
    format!(
        "{} có thể là {int}{tail} hoặc {small}. Ghi lại một trong hai cách này, hoặc để ô kiểu số.",
        quote(d)
    )
}

fn whole_with(d: Option<&Data>, minor: u8, hint: &str) -> Result<Option<i64>, String> {
    let bad = || format!("không đọc được {}. {hint}", quote(d));
    let unit = 10i64.checked_pow(u32::from(minor)).ok_or_else(bad)?;
    let v = match d {
        None | Some(Data::Empty) => return Ok(None),
        Some(Data::Int(i)) => i.checked_mul(unit),
        Some(Data::Float(f)) if minor == 0 => {
            (f.fract() == 0.0 && f.abs() < 9.0e15).then_some(*f as i64)
        }
        Some(Data::Float(f)) => {
            let v = f * unit as f64;
            let r = v.round();
            ((v - r).abs() < 1e-6 * v.abs().max(1.0) && r.abs() < 9.0e15).then_some(r as i64)
        }
        Some(Data::String(s)) if s.trim().is_empty() => return Ok(None),
        Some(Data::String(s)) => {
            let (neg, shape) = split_number(s).ok_or_else(bad)?;
            let (int, frac) = match shape {
                Shape::OneMark { int, tail, .. } if minor >= 3 => {
                    return Err(unsure(d, &int, &tail));
                }
                Shape::OneMark { int, tail, .. } => (int + &tail, String::new()),
                Shape::Plain { int, frac } => (int, frac),
            };
            let places = usize::from(minor);
            if minor == 0 {
                if frac.len() > 2 || frac.bytes().any(|b| b != b'0') {
                    return Err(bad());
                }
            } else if frac.len() > places {
                return Err(bad());
            }
            let frac: i64 = if minor == 0 {
                0
            } else {
                format!("{frac:0<places$}").parse().map_err(|_| bad())?
            };
            int.parse::<i64>()
                .ok()
                .and_then(|w| w.checked_mul(unit)?.checked_add(frac))
                .map(|v| if neg { -v } else { v })
        }
        Some(_) => None,
    };
    v.map(Some).ok_or_else(bad)
}

pub(super) fn money(d: Option<&Data>, minor: u8) -> Result<Option<i64>, String> {
    if minor == 0 {
        whole_with(d, 0, "Tiền đồng không có phần lẻ.")
    } else {
        whole_with(d, minor, &format!("Loại tiền này có tối đa {minor} số lẻ."))
    }
}

pub(super) fn whole(d: Option<&Data>) -> Result<Option<i64>, String> {
    whole_with(d, 0, "Cột này phải là số nguyên.")
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Dot {
    Thousands,
    Refuse,
}

pub(super) fn decimal(d: Option<&Data>, dot: Dot) -> Result<Option<String>, String> {
    let bad = || format!("không đọc được {}.", quote(d));
    match d {
        None | Some(Data::Empty) => Ok(None),
        Some(Data::Int(i)) => Ok(Some(i.to_string())),
        Some(Data::Float(f)) if f.is_finite() => Ok(Some(f.to_string())),
        Some(Data::String(s)) if s.trim().is_empty() => Ok(None),
        Some(Data::String(s)) => {
            let (neg, shape) = split_number(s).ok_or_else(bad)?;
            let t = match shape {
                Shape::Plain { int, frac } if frac.is_empty() => int,
                Shape::Plain { int, frac } => format!("{int}.{frac}"),
                Shape::OneMark { mark, int, tail } => {
                    if mark == ',' || dot == Dot::Refuse {
                        return Err(unsure(d, &int, &tail));
                    }
                    int + &tail
                }
            };
            Ok(Some(if neg { format!("-{t}") } else { t }))
        }
        Some(_) => Err(bad()),
    }
}

pub(super) fn qty(d: Option<&Data>) -> Result<Option<(String, Option<String>)>, String> {
    let Some(t) = decimal(d, Dot::Thousands)? else {
        return Ok(None);
    };
    if t.split_once('.').is_some_and(|(_, f)| f.len() > 4) {
        return Err(format!(
            "không đọc được {}. Số lượng có tối đa 4 chữ số thập phân.",
            quote(d)
        ));
    }
    let grouped = match d {
        Some(Data::String(s)) => {
            matches!(split_number(s), Some((_, Shape::OneMark { .. }))).then(|| s.trim().to_owned())
        }
        _ => None,
    };
    Ok(Some((t, grouped)))
}

pub(super) fn date_cell(d: Option<&Data>) -> Option<Date> {
    match d? {
        Data::Float(f) => excel_serial(*f),
        Data::Int(i) => excel_serial(*i as f64),
        Data::DateTime(dt) => excel_serial(dt.as_f64()),
        Data::String(s) => {
            let t = s.trim();
            if let Some((d, rest)) = t.split_once('/') {
                let (m, y) = rest.split_once('/')?;
                let iso = format!("{y}-{:0>2}-{:0>2}", m.trim(), d.trim());
                parse_date(&iso).ok()
            } else {
                parse_date(t).ok()
            }
        }
        Data::DateTimeIso(s) => parse_date(s.get(..10)?).ok(),
        _ => None,
    }
}

pub(super) fn excel_serial(serial: f64) -> Option<Date> {
    if !(1.0..2_958_466.0).contains(&serial) {
        return None;
    }
    let base = Date::from_calendar_date(1899, time::Month::December, 30).ok()?;
    base.checked_add(time::Duration::days(serial.floor() as i64))
}

pub(super) fn rows(bytes: &[u8], width: usize) -> Result<Vec<(usize, Row)>, AppError> {
    let mut all = sheet(bytes)?;
    if all.len() < 2 {
        return Err(unreadable(
            "Tệp không có dòng dữ liệu nào (dòng 1 là tiêu đề).",
        ));
    }
    let used = all
        .iter()
        .flat_map(|r| r.cells().last())
        .map(|c| c.0 + 1)
        .max();
    if used.unwrap_or(0) < width.min(2) {
        return Err(unreadable("Dòng tiêu đề thiếu cột. Hãy tải tệp mẫu."));
    }
    all.remove(0);
    Ok(all.into_iter().map(|r| (r.number, r)).collect())
}

#[derive(Default)]
pub(super) struct Errors {
    list: Vec<String>,
    bad_number: bool,
}

impl Errors {
    pub fn push(&mut self, e: String) {
        self.list.push(e);
    }
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }
    pub fn number<T>(&mut self, n: usize, column: &str, r: Result<T, String>) -> Option<T> {
        r.map_err(|e| {
            self.bad_number = true;
            self.list.push(format!("Dòng {n}, cột {column}: {e}"));
        })
        .ok()
    }
}

const LISTED: usize = 1000;

pub(super) fn fail(errors: Errors) -> AppError {
    let n = errors.list.len();
    let mut list = errors.list;
    list.truncate(LISTED);
    let first = list.iter().take(5).cloned().collect::<Vec<_>>().join(" ");
    if n > LISTED {
        list.push(format!("Còn {} lỗi nữa chưa liệt kê.", n - LISTED));
    }
    AppError::bad_request(
        if errors.bad_number {
            "import_bad_number"
        } else {
            "import_invalid"
        },
        format!("Tệp có {n} lỗi, chưa ghi gì. {first}"),
    )
    .with_details(serde_json::json!({ "errors": list }))
}
