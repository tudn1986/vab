use super::*;
use serde::Deserialize;

const MAX_COLUMNS: usize = 60;
const MAX_ROWS: usize = 100_000;

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct TableColumn {
    pub label: String,
    #[serde(default)]
    pub numeric: bool,
    #[serde(default)]
    pub width: f64,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct TableRow {
    pub cells: Vec<String>,
    #[serde(default)]
    pub strong: bool,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct TableExport {
    #[serde(default)]
    pub form: String,
    pub title: String,
    #[serde(default)]
    pub period: String,
    pub columns: Vec<TableColumn>,
    pub rows: Vec<TableRow>,
    #[serde(default)]
    pub notes: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NumCell {
    Money(i64),
    Number(f64),
    Percent(f64),
}

pub fn parse_vi_number(text: &str) -> Option<NumCell> {
    let t = text.trim();
    if t.is_empty() {
        return None;
    }
    let (neg, body) = if let Some(inner) = t.strip_prefix('(').and_then(|x| x.strip_suffix(')')) {
        (true, inner)
    } else if let Some(rest) = t.strip_prefix('-').or_else(|| t.strip_prefix('−')) {
        (true, rest)
    } else {
        (false, t)
    };
    let (percent, digits) = match body.trim().strip_suffix('%') {
        Some(d) => (true, d.trim()),
        None => (false, body.trim()),
    };
    if digits.is_empty()
        || !digits
            .bytes()
            .all(|b| b.is_ascii_digit() || b == b'.' || b == b',')
    {
        return None;
    }
    if !digits.bytes().any(|b| b.is_ascii_digit()) || digits.matches(',').count() > 1 {
        return None;
    }
    let plain = digits.replace('.', "").replace(',', ".");
    if !percent && !plain.contains('.') {
        let v: i64 = plain.parse().ok()?;
        return Some(NumCell::Money(if neg { -v } else { v }));
    }
    let v: f64 = plain.parse().ok()?;
    let v = if neg { -v } else { v };
    Some(if percent {
        NumCell::Percent(v / 100.0)
    } else {
        NumCell::Number(v)
    })
}

fn width_of(c: &TableColumn) -> f64 {
    if c.width > 0.0 {
        c.width.clamp(6.0, 70.0)
    } else if c.numeric {
        16.0
    } else {
        40.0
    }
}

pub fn table_xlsx(h: &Header, t: &TableExport) -> Result<Vec<u8>, AppError> {
    if t.columns.is_empty() || t.columns.len() > MAX_COLUMNS {
        return Err(AppError::bad_request(
            "invalid_input",
            format!("Bảng xuất cần từ 1 đến {MAX_COLUMNS} cột."),
        ));
    }
    if t.rows.len() > MAX_ROWS {
        return Err(AppError::bad_request(
            "invalid_input",
            format!("Bảng xuất tối đa {MAX_ROWS} dòng."),
        ));
    }
    if t.rows.iter().any(|r| r.cells.len() != t.columns.len()) {
        return Err(AppError::bad_request(
            "invalid_input",
            "Mỗi dòng phải có đủ một ô cho mỗi cột.",
        ));
    }
    let mut wb = Workbook::new();
    let ws = wb.add_worksheet();
    let st = styles();
    ws.set_name("Báo cáo").map_err(xe)?;
    let border = |f: Format| f.set_border(FormatBorder::Thin);
    let text_bold = border(Format::new().set_bold());
    let qty = border(Format::new().set_num_format("#,##0.00##;(#,##0.00##)"));
    let qty_bold = border(
        Format::new()
            .set_bold()
            .set_num_format("#,##0.00##;(#,##0.00##)"),
    );
    let pct = border(Format::new().set_num_format("0.00%;-0.00%"));
    let pct_bold = border(Format::new().set_bold().set_num_format("0.00%;-0.00%"));
    let widths: Vec<f64> = t.columns.iter().map(width_of).collect();
    let mut r = head(ws, &st, h, &widths).map_err(xe)?;
    let names: Vec<&str> = t.columns.iter().map(|c| c.label.as_str()).collect();
    headers(ws, &st, r, &names).map_err(xe)?;
    ws.set_freeze_panes(r + 1, 0).map_err(xe)?;
    r += 1;
    for row in &t.rows {
        for (i, (cell, col)) in row.cells.iter().zip(&t.columns).enumerate() {
            let c = u16::try_from(i).unwrap_or(0);
            let parsed = if col.numeric {
                parse_vi_number(cell)
            } else {
                None
            };
            match parsed {
                Some(NumCell::Money(v)) => {
                    let f = if row.strong { &st.num_bold } else { &st.num };
                    ws.write_money(r, c, v, f).map_err(xe)?;
                }
                Some(NumCell::Number(v)) => {
                    let f = if row.strong { &qty_bold } else { &qty };
                    ws.write_number_with_format(r, c, v, f).map_err(xe)?;
                }
                Some(NumCell::Percent(v)) => {
                    let f = if row.strong { &pct_bold } else { &pct };
                    ws.write_number_with_format(r, c, v, f).map_err(xe)?;
                }
                None => {
                    let f = if row.strong { &text_bold } else { &st.text };
                    ws.write_string_with_format(r, c, cell, f).map_err(xe)?;
                }
            }
        }
        r += 1;
    }
    r += 1;
    for n in t.notes.iter().filter(|n| !n.trim().is_empty()) {
        ws.write_string(r, 0, n).map_err(xe)?;
        r += 1;
    }
    wb.save_to_buffer().map_err(xe)
}

#[cfg(test)]
mod tests {
    use super::*;
    use calamine::{Data, Reader, Xlsx};
    use std::io::Cursor;

    #[test]
    fn vietnamese_numbers_become_numbers() {
        assert_eq!(
            parse_vi_number("1.234.567"),
            Some(NumCell::Money(1_234_567))
        );
        assert_eq!(parse_vi_number("(1.234)"), Some(NumCell::Money(-1234)));
        assert_eq!(parse_vi_number("-1.500"), Some(NumCell::Money(-1500)));
        assert_eq!(parse_vi_number("1.234,5"), Some(NumCell::Number(1234.5)));
        assert_eq!(parse_vi_number("12,34%"), Some(NumCell::Percent(0.1234)));
        assert_eq!(parse_vi_number("100%"), Some(NumCell::Percent(1.0)));
        assert_eq!(parse_vi_number("0"), Some(NumCell::Money(0)));
    }

    #[test]
    fn text_and_blank_stay_text() {
        for s in [
            "",
            "  ",
            "Quá hạn",
            "PT0001",
            "01/02/2026",
            "1,2,3",
            ".",
            "%",
            "12 kg",
        ] {
            assert_eq!(parse_vi_number(s), None, "{s:?}");
        }
    }

    fn sample() -> TableExport {
        let col = |label: &str, numeric: bool| TableColumn {
            label: label.to_owned(),
            numeric,
            width: 0.0,
        };
        let row = |cells: &[&str], strong: bool| TableRow {
            cells: cells.iter().map(|s| (*s).to_owned()).collect(),
            strong,
        };
        TableExport {
            form: "Mẫu số S10-DN".to_owned(),
            title: "SỔ CHI TIẾT".to_owned(),
            period: "Từ ngày 01/01/2026 đến ngày 31/01/2026".to_owned(),
            columns: vec![
                col("Diễn giải", false),
                col("Số tiền", true),
                col("Tỷ lệ", true),
            ],
            rows: vec![
                row(&["Tiền hàng", "1.000.000", "12,50%"], false),
                row(&["Cộng", "(250)", ""], true),
            ],
            notes: vec!["DRAFT".to_owned()],
        }
    }

    fn header() -> Header {
        Header {
            company: "Công ty A".to_owned(),
            address: "Hà Nội".to_owned(),
            tax_code: "0100000000".to_owned(),
            form: "Mẫu số S10-DN".to_owned(),
            title: "SỔ CHI TIẾT".to_owned(),
            period: "Từ ngày 01/01/2026 đến ngày 31/01/2026".to_owned(),
        }
    }

    #[test]
    fn the_file_holds_numbers_percent_and_notes() {
        let bytes = table_xlsx(&header(), &sample()).expect("xlsx");
        let mut x: Xlsx<_> = Xlsx::new(Cursor::new(bytes)).expect("open");
        let name = x.sheet_names()[0].clone();
        let range = x.worksheet_range(&name).expect("range");
        assert_eq!(range.get((6, 0)), Some(&Data::String("Diễn giải".into())));
        assert_eq!(range.get((7, 1)), Some(&Data::Float(1_000_000.0)));
        assert_eq!(range.get((7, 2)), Some(&Data::Float(0.125)));
        assert_eq!(range.get((8, 1)), Some(&Data::Float(-250.0)));
        assert_eq!(range.get((10, 0)), Some(&Data::String("DRAFT".into())));
    }

    #[test]
    fn a_ragged_or_empty_table_is_refused() {
        let mut t = sample();
        t.rows[0].cells.pop();
        assert!(table_xlsx(&header(), &t).is_err());
        let mut t = sample();
        t.columns.clear();
        t.rows.clear();
        assert!(table_xlsx(&header(), &t).is_err());
    }
}
