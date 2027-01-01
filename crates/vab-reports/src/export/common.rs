use super::*;

#[derive(Clone, Debug)]
pub struct Header {
    pub company: String,
    pub address: String,
    pub tax_code: String,
    pub form: String,
    pub title: String,
    pub period: String,
}

pub(super) fn xe(e: XlsxError) -> AppError {
    AppError::internal(e)
}

pub(super) struct Styles {
    pub(super) bold: Format,
    pub(super) head: Format,
    pub(super) num: Format,
    pub(super) num_bold: Format,
    pub(super) text: Format,
}

pub(super) fn styles() -> Styles {
    let border = |f: Format| f.set_border(FormatBorder::Thin);
    Styles {
        bold: Format::new().set_bold(),
        head: border(
            Format::new()
                .set_bold()
                .set_align(FormatAlign::Center)
                .set_text_wrap(),
        ),
        num: border(Format::new().set_num_format("#,##0;(#,##0)")),
        num_bold: border(Format::new().set_bold().set_num_format("#,##0;(#,##0)")),
        text: border(Format::new()),
    }
}

pub(super) fn head(
    ws: &mut Worksheet,
    st: &Styles,
    h: &Header,
    widths: &[f64],
) -> Result<u32, XlsxError> {
    ws.write_string_with_format(0, 0, &h.company, &st.bold)?;
    ws.write_string(1, 0, &h.address)?;
    if !h.tax_code.is_empty() {
        ws.write_string(2, 0, format!("Mã số thuế: {}", h.tax_code))?;
    }
    ws.write_string_with_format(3, 0, &h.title, &st.bold)?;
    ws.write_string(4, 0, format!("{} — {}", h.form, h.period))?;
    for (i, w) in widths.iter().enumerate() {
        ws.set_column_width(u16::try_from(i).unwrap_or(0), *w)?;
    }
    Ok(6)
}

pub(super) fn headers(
    ws: &mut Worksheet,
    st: &Styles,
    row: u32,
    names: &[&str],
) -> Result<(), XlsxError> {
    for (i, n) in names.iter().enumerate() {
        ws.write_string_with_format(row, u16::try_from(i).unwrap_or(0), *n, &st.head)?;
    }
    Ok(())
}

const EXACT_LIMIT: u64 = 1 << 53;

pub(super) trait WriteMoney {
    fn write_money(
        &mut self,
        row: u32,
        col: u16,
        v: i64,
        format: &Format,
    ) -> Result<&mut Worksheet, XlsxError>;
}

impl WriteMoney for Worksheet {
    #[allow(clippy::cast_precision_loss)]
    fn write_money(
        &mut self,
        row: u32,
        col: u16,
        v: i64,
        format: &Format,
    ) -> Result<&mut Worksheet, XlsxError> {
        if v.unsigned_abs() <= EXACT_LIMIT {
            self.write_number_with_format(row, col, v as f64, format)
        } else {
            self.write_string_with_format(row, col, v.to_string(), format)
        }
    }
}

#[allow(clippy::cast_precision_loss)]
pub(super) fn rate_percent(bp: i64) -> f64 {
    bp as f64 / 100.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use calamine::{Data, Reader, Xlsx};
    use std::io::Cursor;

    fn first_cell(v: i64) -> Data {
        let mut wb = Workbook::new();
        let ws = wb.add_worksheet();
        let f = Format::new().set_num_format("#,##0");
        ws.write_money(0, 0, v, &f).unwrap();
        let bytes = wb.save_to_buffer().unwrap();
        let mut x: Xlsx<_> = Xlsx::new(Cursor::new(bytes)).unwrap();
        let name = x.sheet_names()[0].clone();
        x.worksheet_range(&name)
            .unwrap()
            .get((0, 0))
            .unwrap()
            .clone()
    }

    #[test]
    fn money_up_to_two_to_the_fifty_third_is_a_number_exactly() {
        let top = 1_i64 << 53;
        assert_eq!(first_cell(top), Data::Float(top as f64));
        assert_eq!(first_cell(-top), Data::Float(-(top as f64)));
        assert_eq!(first_cell(1_234_567_890), Data::Float(1_234_567_890.0));
        assert_eq!(first_cell(0), Data::Float(0.0));
    }

    #[test]
    fn money_beyond_the_limit_keeps_every_digit_as_text() {
        let v = (1_i64 << 53) + 1;
        assert_eq!(first_cell(v), Data::String("9007199254740993".into()));
        assert_eq!(
            first_cell(i64::MIN + 1),
            Data::String((i64::MIN + 1).to_string())
        );
        assert_eq!(first_cell(i64::MAX), Data::String(i64::MAX.to_string()));
    }
}
