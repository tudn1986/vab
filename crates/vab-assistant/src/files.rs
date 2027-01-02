use crate::mask::{ColumnKind, Masker};
use crate::sources::Sources;
use calamine::{Data, Reader};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::io::{Cursor, Read};
use vab_app::AppError;
use vab_reports::einvoice::{self, EInvoice};
use vab_reports::import::{self, Budget};

#[derive(Clone, Debug)]
pub struct Attachment {
    pub label: String,
    pub name: String,
    pub sha256: String,
    pub bytes: Vec<u8>,
}

pub const MAX_ROWS: u32 = 200;

const MAX_UNZIPPED: u64 = 200 * 1024 * 1024;
const MAX_PARTS: usize = 10_000;
const MAX_SHEETS: usize = 500;
const FORMATS_TOO_BIG: &str =
    "Phần định dạng của tệp quá lớn: chép riêng dữ liệu sang tệp mới rồi dùng tệp đó.";

struct PartLimit {
    tags: usize,
    token: usize,
}

fn part_limit(name: &str) -> PartLimit {
    if name.ends_with("styles.xml") {
        PartLimit {
            tags: 500_000,
            token: 4 * 1024,
        }
    } else if name.ends_with("sharedstrings.xml") {
        PartLimit {
            tags: 10_000_000,
            token: 1024 * 1024,
        }
    } else if name.ends_with("workbook.xml") || name.ends_with(".rels") {
        PartLimit {
            tags: 100_000,
            token: 1024 * 1024,
        }
    } else {
        PartLimit {
            tags: usize::MAX,
            token: 1024 * 1024,
        }
    }
}

pub fn check_workbook(bytes: &[u8]) -> Result<(), AppError> {
    let bad = |m: &str| AppError::bad_request("import_invalid", m);
    if bytes.starts_with(b"\xD0\xCF\x11\xE0") {
        return Err(bad(
            "Tệp là Excel đời cũ (.xls) hoặc có đặt mật khẩu. Mở bằng Excel, bỏ mật khẩu, lưu thành .xlsx rồi chọn lại.",
        ));
    }
    let not_excel = || bad("Tệp không phải Excel .xlsx hợp lệ.");
    let mut z = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| not_excel())?;
    if z.len() > MAX_PARTS {
        return Err(import::too_large("Gói .xlsx có quá nhiều phần."));
    }
    let too_big = || import::too_large("Tệp sau giải nén quá 200 MB.");
    let mut declared = 0u64;
    for i in 0..z.len() {
        declared = declared.saturating_add(z.by_index_raw(i).map_err(|_| not_excel())?.size());
    }
    if declared > MAX_UNZIPPED {
        return Err(too_big());
    }
    let mut read = 0u64;
    let mut buf = vec![0u8; 64 * 1024];
    for i in 0..z.len() {
        let mut f = z.by_index(i).map_err(|_| not_excel())?;
        let name = String::from_utf8_lossy(f.name_raw()).to_lowercase();
        if !(name.ends_with(".xml") || name.ends_with(".rels")) {
            continue;
        }
        let limit = part_limit(&name);
        let (mut tags, mut token, mut longest) = (0usize, 0usize, 0usize);
        loop {
            let n = f
                .read(&mut buf)
                .map_err(|_| bad("Tệp Excel bị hỏng: không giải nén được."))?;
            if n == 0 {
                break;
            }
            read += n as u64;
            if read > MAX_UNZIPPED {
                return Err(too_big());
            }
            let mut pieces = buf[..n].split(|b| *b == b'<');
            token += pieces.next().map_or(0, <[u8]>::len);
            longest = longest.max(token);
            for p in pieces {
                tags += 1;
                token = p.len();
                longest = longest.max(token);
            }
            if tags > limit.tags || longest > limit.token {
                return Err(import::too_large(if name.ends_with("styles.xml") {
                    FORMATS_TOO_BIG
                } else {
                    "Tệp có một ô hoặc một phần quá lớn."
                }));
            }
        }
        if name.ends_with("styles.xml") && tags.saturating_mul(longest) > 100 * 1024 * 1024 {
            return Err(import::too_large(FORMATS_TOO_BIG));
        }
    }
    Ok(())
}

pub fn find<'a>(atts: &'a [Attachment], tep: &str) -> Result<&'a Attachment, String> {
    let t = tep.trim();
    atts.iter()
        .find(|a| a.label.eq_ignore_ascii_case(t))
        .or_else(|| atts.iter().find(|a| a.name == t))
        .or_else(|| atts.iter().find(|a| a.name.eq_ignore_ascii_case(t)))
        .ok_or_else(|| {
            format!(
                "Không có tệp \"{t}\". Các tệp: {}",
                atts.iter()
                    .map(|a| format!("{} ({})", a.label, a.name))
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        })
}

pub fn col_name(mut c: u32) -> String {
    let mut s = Vec::new();
    loop {
        s.push(b'A' + (c % 26) as u8);
        if c < 26 {
            break;
        }
        c = c / 26 - 1;
    }
    s.reverse();
    String::from_utf8(s).unwrap_or_default()
}

pub fn parse_number(s: &str) -> Option<i64> {
    let mut t: String = s
        .trim()
        .trim_end_matches("VND")
        .trim_end_matches(['đ', 'Đ'])
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    let mut neg = false;
    if t.starts_with('(') && t.ends_with(')') {
        neg = true;
        t = t[1..t.len() - 1].to_owned();
    }
    if let Some(r) = t.strip_prefix('-') {
        neg = !neg;
        t = r.to_owned();
    }
    if t.is_empty()
        || !t
            .chars()
            .all(|c| c.is_ascii_digit() || c == '.' || c == ',')
    {
        return None;
    }
    if !t.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let grouped = |t: &str, sep: char| {
        let parts: Vec<&str> = t.split(sep).collect();
        parts.len() > 1
            && (1..=3).contains(&parts[0].len())
            && parts[1..].iter().all(|p| p.len() == 3)
    };
    let (int, frac) = match (t.rfind('.'), t.rfind(',')) {
        (Some(d), Some(c)) => {
            let (dec, th) = if d > c { ('.', ',') } else { (',', '.') };
            let (i, f) = t.split_once(dec)?;
            (i.replace(th, ""), f.to_owned())
        }
        (Some(_), None) if grouped(&t, '.') => (t.replace('.', ""), String::new()),
        (None, Some(_)) if grouped(&t, ',') => (t.replace(',', ""), String::new()),
        (Some(_), None) => {
            let (i, f) = t.split_once('.')?;
            (i.to_owned(), f.to_owned())
        }
        (None, Some(_)) => {
            let (i, f) = t.split_once(',')?;
            (i.to_owned(), f.to_owned())
        }
        (None, None) => (t.clone(), String::new()),
    };
    if !frac.chars().all(|c| c == '0') || frac.contains(['.', ',']) || int.contains(['.', ',']) {
        return None;
    }
    let v: i64 = int.parse().ok()?;
    Some(if neg { -v } else { v })
}

fn excel_date(serial: f64) -> String {
    match time::Date::from_julian_day(2_415_019 + serial.floor() as i32) {
        Ok(d) => format!("{:04}-{:02}-{:02}", d.year(), u8::from(d.month()), d.day()),
        Err(_) => serial.to_string(),
    }
}

fn cell_value(c: &Data) -> Option<(Value, Option<i64>)> {
    Some(match c {
        Data::Empty => return None,
        Data::Int(i) => (json!(i), Some(*i)),
        Data::Float(f) => {
            if (f - f.round()).abs() < 1e-6 && f.abs() < 9e15 {
                let i = f.round() as i64;
                (json!(i), Some(i))
            } else if f.abs() < 9e15 {
                let i = f.round() as i64;
                (json!(format!("{f} (làm tròn: {i})")), Some(i))
            } else {
                (json!(f), None)
            }
        }
        Data::String(s) => {
            let t = s.trim();
            if t.is_empty() {
                return None;
            }
            (json!(t), parse_number(t))
        }
        Data::Bool(b) => (json!(b), None),
        Data::DateTime(d) => (json!(excel_date(d.as_f64())), None),
        Data::DateTimeIso(s) | Data::DurationIso(s) => (json!(s), None),
        Data::Error(e) => (json!(format!("#{e:?}")), None),
    })
}

fn mask_columns<'a, I: Iterator<Item = (u32, u32, &'a str)>>(
    cells: I,
) -> BTreeMap<u32, ColumnKind> {
    let mut m = BTreeMap::new();
    for (row, col, text) in cells {
        if row <= 15
            && let Some(k) = Masker::column_kind(text)
        {
            m.entry(col).or_insert(k);
        }
    }
    m
}

pub fn read_excel(
    a: &Attachment,
    sheet: Option<&str>,
    from: Option<u32>,
    to: Option<u32>,
    m: &Masker,
    src: &mut Sources,
) -> Result<Value, String> {
    let say = |e: AppError| format!("Tệp {}: {}", a.name, e.message_vi);
    check_workbook(&a.bytes).map_err(say)?;
    let mut wb = import::open_xlsx(&a.bytes).map_err(say)?;
    let mut budget = Budget::new();
    let names = wb.sheet_names().to_vec();
    let Some(sheet) = sheet.filter(|s| !s.trim().is_empty()) else {
        if names.len() > MAX_SHEETS {
            return Err(format!(
                "Tệp {} có {} trang tính, tối đa {MAX_SHEETS}. Tách tệp rồi gửi lại.",
                a.name,
                names.len()
            ));
        }
        let mut info = Vec::new();
        for n in &names {
            let mut rows = 0;
            import::scan_sheet(&mut wb, n, &mut budget, |r, _, _| {
                rows = rows.max(r + 1);
                Ok(())
            })
            .map_err(say)?;
            info.push(json!({ "trang": n, "so_dong": rows }));
        }
        return Ok(json!({ "tep": a.label, "ten_tep": a.name, "cac_trang": info }));
    };
    let name = names
        .iter()
        .find(|n| n.as_str() == sheet)
        .or_else(|| names.iter().find(|n| n.eq_ignore_ascii_case(sheet)))
        .ok_or_else(|| {
            format!(
                "Tệp {} không có trang \"{sheet}\". Các trang: {}",
                a.label,
                names.join(", ")
            )
        })?
        .clone();
    let from = from.unwrap_or(1).max(1);
    let to = to
        .unwrap_or(u32::MAX)
        .min(from.saturating_add(MAX_ROWS - 1));
    let mut kept: BTreeMap<u32, BTreeMap<u32, Data>> = BTreeMap::new();
    let (mut last, mut chars) = (0, 0usize);
    import::scan_sheet(&mut wb, &name, &mut budget, |r, c, v| {
        let rn = r + 1;
        last = last.max(rn);
        if rn <= 15 || (from..=to).contains(&rn) {
            let v: Data = v.into();
            if let Data::String(s) = &v {
                chars += s.len();
            }
            if chars > 20 * 1024 * 1024 {
                return Err(import::too_large("Đoạn được đọc có quá nhiều chữ."));
            }
            kept.entry(rn).or_default().insert(c, v);
        }
        Ok(())
    })
    .map_err(say)?;
    let masked = mask_columns(kept.range(..=15).flat_map(|(rn, row)| {
        row.iter().filter_map(|(c, v)| match v {
            Data::String(s) => Some((*rn, *c, s.as_str())),
            _ => None,
        })
    }));
    let mut rows = Vec::new();
    for (&rn, row) in kept.range(from..=to.max(from)) {
        let mut o = Map::new();
        for (&col, c) in row {
            let Some((v, num)) = cell_value(c) else {
                continue;
            };
            let addr = format!("{}{}", col_name(col), rn);
            let in_header = rn <= 15 && Masker::column_kind(v.as_str().unwrap_or("")).is_some();
            let v = match (masked.get(&col), in_header) {
                (Some(k), false) if m.enabled => {
                    json!(
                        m.mask_cell(
                            *k,
                            &v.as_str()
                                .map(str::to_owned)
                                .unwrap_or_else(|| v.to_string())
                        )
                    )
                }
                _ => {
                    if let Some(n) = num {
                        src.put(
                            &format!("{}:{name}!{addr}", a.label),
                            Some(&format!("{name}!{addr}")),
                            n,
                        );
                    }
                    match v {
                        Value::String(s) => json!(m.mask_text(&s)),
                        other => other,
                    }
                }
            };
            o.insert(col_name(col), v);
        }
        if !o.is_empty() {
            rows.push(json!({ "dong": rn, "o": o }));
        }
    }
    Ok(json!({
        "tep": a.label, "trang": name, "tu_dong": from, "den_dong": to.min(last), "dong_cuoi": last,
        "con_tiep": to < last, "cac_dong": rows,
        "ghi_chu": "Trích nguồn số tiền bằng địa chỉ ô, ví dụ ".to_owned() + &format!("{name}!H{from}")
    }))
}

fn split_csv(line: &str, sep: char) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut q = false;
    let mut it = line.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '"' if q && it.peek() == Some(&'"') => {
                cur.push('"');
                it.next();
            }
            '"' => q = !q,
            c if c == sep && !q => out.push(std::mem::take(&mut cur)),
            c => cur.push(c),
        }
    }
    out.push(cur);
    out
}

pub fn read_csv(
    a: &Attachment,
    from: Option<u32>,
    to: Option<u32>,
    m: &Masker,
    src: &mut Sources,
) -> Result<Value, String> {
    let text = String::from_utf8_lossy(&a.bytes)
        .trim_start_matches('\u{feff}')
        .to_owned();
    let lines: Vec<&str> = text.lines().collect();
    let first = lines.first().copied().unwrap_or("");
    let sep = [';', '\t', ',']
        .into_iter()
        .max_by_key(|s| first.matches(*s).count())
        .unwrap_or(',');
    if lines.len() > import::MAX_ROWS as usize + 1
        || lines.iter().any(|l| {
            l.matches(sep).count() >= import::MAX_COLS as usize
                && split_csv(l, sep).len() > import::MAX_COLS as usize
        })
    {
        return Err(import::too_large("").message_vi);
    }
    let head: Vec<Vec<String>> = lines.iter().take(15).map(|l| split_csv(l, sep)).collect();
    let masked = mask_columns(head.iter().enumerate().flat_map(|(i, r)| {
        r.iter()
            .enumerate()
            .map(move |(j, s)| (i as u32 + 1, j as u32, s.as_str()))
    }));
    let from = from.unwrap_or(1).max(1);
    let to = to
        .unwrap_or(u32::MAX)
        .min(from.saturating_add(MAX_ROWS - 1));
    let mut rows = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        let rn = i as u32 + 1;
        if rn < from || rn > to {
            continue;
        }
        let mut o = Map::new();
        for (j, s) in split_csv(l, sep).iter().enumerate() {
            let s = s.trim();
            if s.is_empty() {
                continue;
            }
            let col = j as u32;
            let addr = format!("{}{}", col_name(col), rn);
            let is_header = Masker::column_kind(s).is_some();
            let v = match masked.get(&col) {
                Some(k) if m.enabled && !is_header => m.mask_cell(*k, s),
                _ => {
                    if let Some(n) = parse_number(s) {
                        src.put(
                            &format!("{}:csv!{addr}", a.label),
                            Some(&format!("csv!{addr}")),
                            n,
                        );
                    }
                    m.mask_text(s)
                }
            };
            o.insert(col_name(col), json!(v));
        }
        if !o.is_empty() {
            rows.push(json!({ "dong": rn, "o": o }));
        }
    }
    let last = lines.len() as u32;
    Ok(
        json!({ "tep": a.label, "trang": "csv", "tu_dong": from, "den_dong": to.min(last), "dong_cuoi": last,
        "con_tiep": to < last, "cac_dong": rows }),
    )
}

pub fn invoices(a: &Attachment) -> Result<Vec<(String, EInvoice)>, String> {
    let xmls: Vec<(String, Vec<u8>)> = if a.bytes.starts_with(b"PK") {
        crate::package::read_zip(&a.bytes)
            .map_err(|e| e.message_vi)?
            .into_iter()
            .filter(|(k, _)| k.to_lowercase().ends_with(".xml"))
            .collect()
    } else {
        vec![(a.name.clone(), a.bytes.clone())]
    };
    let mut out = Vec::new();
    for (n, b) in xmls {
        match einvoice::parse(&b) {
            Ok(inv) => out.push((n, inv)),
            Err(e) => return Err(format!("{n}: {}", e.message_vi)),
        }
    }
    if out.is_empty() {
        return Err(format!("Tệp {} không có hóa đơn XML.", a.name));
    }
    Ok(out)
}

pub fn read_invoices(a: &Attachment, src: &mut Sources) -> Result<Value, String> {
    let mut list = Vec::new();
    for (i, (n, inv)) in invoices(a)?.into_iter().enumerate() {
        let k = format!("HD{}", i + 1);
        for (f, v) in [
            ("tong_tien_hang", inv.total_net),
            ("tien_thue", inv.total_vat),
            ("tong_thanh_toan", inv.total_gross),
        ] {
            if let Some(v) = v {
                src.put(
                    &format!("{}:{k}.{f}", a.label),
                    Some(&format!("{k}.{f}")),
                    v,
                );
            }
        }
        let lines: Vec<Value> = inv
            .lines
            .iter()
            .enumerate()
            .map(|(j, l)| {
                src.put(&format!("{}:{k}.dong{}", a.label, j + 1), None, l.amount);
                json!({ "dong": j + 1, "ten": l.description, "ma_hang": l.item_code, "dvt": l.unit,
                    "so_luong": l.qty, "don_gia": l.unit_price, "thanh_tien": l.amount,
                    "thue_suat": l.vat_code, "tien_thue": l.vat_amount })
            })
            .collect();
        list.push(json!({
            "ma": k, "tep_con": n, "mau_so": inv.form_no, "ky_hieu": inv.series, "so": inv.number, "ngay": inv.date,
            "ben_ban": inv.seller_name, "mst_ben_ban": inv.seller_tax_code, "ben_mua": inv.buyer_name,
            "mst_ben_mua": inv.buyer_tax_code, "tong_tien_hang": inv.total_net, "tien_thue": inv.total_vat,
            "tong_thanh_toan": inv.total_gross, "cac_dong": lines, "canh_bao": inv.warnings,
        }));
    }
    Ok(json!({ "tep": a.label, "hoa_don": list,
        "ghi_chu": "Nguồn số tiền: T1:HD1.tong_thanh_toan, T1:HD1.dong2…" }))
}

pub fn read_pdf(a: &Attachment, m: &Masker) -> Value {
    let text = crate::pdf::text_of(&a.bytes);
    if text.trim().chars().filter(|c| c.is_alphanumeric()).count() < 20 {
        return json!({ "tep": a.label, "loi": "PDF không có lớp chữ đọc được (có thể là ảnh quét). VAB không nhận dạng ảnh." });
    }
    let t: String = text.chars().take(20_000).collect();
    json!({ "tep": a.label, "noi_dung": m.mask_text(&t), "bi_cat": text.chars().count() > 20_000,
        "ghi_chu": "Số trong PDF không dùng làm nguồn số tiền." })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fractional_cells_round_to_dong() {
        let (v, n) = cell_value(&Data::Float(987_654.24)).unwrap();
        assert_eq!(n, Some(987_654));
        assert!(v.as_str().unwrap().contains("làm tròn: 987654"), "{v}");
        assert_eq!(cell_value(&Data::Float(10.5)).unwrap().1, Some(11));
        assert_eq!(cell_value(&Data::Float(-10.5)).unwrap().1, Some(-11));
        assert_eq!(
            cell_value(&Data::Float(1500000.0)).unwrap(),
            (json!(1_500_000), Some(1_500_000))
        );
    }

    #[test]
    fn numbers() {
        assert_eq!(parse_number("1.234.567"), Some(1_234_567));
        assert_eq!(parse_number("1,234,567"), Some(1_234_567));
        assert_eq!(parse_number("1234567.00"), Some(1_234_567));
        assert_eq!(parse_number("1.234.567,00"), Some(1_234_567));
        assert_eq!(parse_number("(5.000)"), Some(-5000));
        assert_eq!(parse_number("12,5"), None);
        assert_eq!(parse_number("abc"), None);
        assert_eq!(parse_number("100 đ"), Some(100));
        assert_eq!(col_name(0), "A");
        assert_eq!(col_name(25), "Z");
        assert_eq!(col_name(26), "AA");
        assert_eq!(excel_date(46022.0), "2025-12-31");
    }

    #[test]
    fn csv_cells_have_addresses_and_secrets_are_masked() {
        let a = Attachment {
            label: "T1".into(),
            name: "saoke.csv".into(),
            sha256: String::new(),
            bytes: "Ngày;Số tài khoản;Nội dung;Số tiền\n2026-12-01;0123456789;\"Thu tiền; KH A\";1.500.000\n".as_bytes().to_vec(),
        };
        let mut s = Sources::default();
        let v = read_csv(&a, None, None, &Masker::new(true, vec![]), &mut s).unwrap();
        let row = &v["cac_dong"][1]["o"];
        assert_eq!(row["B"], "[số đã che]");
        assert_eq!(row["C"], "Thu tiền; KH A");
        assert_eq!(s.get("csv!D2"), Ok(1_500_000));
        assert_eq!(s.get("T1:csv!D2"), Ok(1_500_000));
        assert!(s.get("csv!B2").is_err());
    }

    fn xlsx(parts: &[(&str, &str, &str)]) -> Attachment {
        use std::io::{Read, Write};
        let base = vab_reports::import::template(vab_reports::import::Kind::Rates).unwrap();
        let mut z = zip::ZipArchive::new(Cursor::new(base)).unwrap();
        let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let opt = zip::write::SimpleFileOptions::default();
        for i in 0..z.len() {
            let mut f = z.by_index(i).unwrap();
            let name = f.name().unwrap().to_string();
            let mut t = String::new();
            f.read_to_string(&mut t).unwrap();
            for (part, from, to) in parts {
                if *part == name {
                    t = t.replace(from, to);
                }
            }
            out.start_file(name.as_str(), opt).unwrap();
            out.write_all(t.as_bytes()).unwrap();
        }
        Attachment {
            label: "T1".into(),
            name: "t.xlsx".into(),
            sha256: String::new(),
            bytes: out.finish().unwrap().into_inner(),
        }
    }

    const SHEET: &str = "xl/worksheets/sheet1.xml";

    fn read(a: &Attachment, sheet: Option<&str>) -> Result<Value, String> {
        let m = Masker::new(true, vec![]);
        read_excel(a, sheet, None, None, &m, &mut Sources::default())
    }

    #[test]
    fn sec_006_far_cells_and_too_many_sheets_are_refused() {
        let far = xlsx(&[(
            SHEET,
            "</sheetData>",
            "<row r=\"1048576\"><c r=\"XFD1048576\"><v>1</v></c></row></sheetData>",
        )]);
        for sheet in [None, Some("Sheet1")] {
            let e = read(&far, sheet).unwrap_err();
            assert!(e.contains("100.000 dòng và 200 cột"), "{e}");
        }
        let wb = "xl/workbook.xml";
        let one = "<sheet name=\"Sheet1\" sheetId=\"1\" r:id=\"rId1\"/>";
        let many: String = (0..600)
            .map(|i| format!("<sheet name=\"S{i}\" sheetId=\"{}\" r:id=\"rId1\"/>", i + 1))
            .collect();
        let e = read(&xlsx(&[(wb, one, &many)]), None).unwrap_err();
        assert!(e.contains("trang tính"), "{e}");
    }

    #[test]
    fn sec_006_a_normal_workbook_reads_as_before() {
        let a = xlsx(&[(
            SHEET,
            "</sheetData>",
            "<row r=\"3\"><c r=\"C3\"><v>1500000</v></c><c r=\"E3\" t=\"inlineStr\"><is><t>1.500</t></is></c></row></sheetData>",
        )]);
        let v = read(&a, None).unwrap();
        assert_eq!(v["cac_trang"], json!([{ "trang": "Sheet1", "so_dong": 3 }]));
        let v = read(&a, Some("sheet1")).unwrap();
        assert_eq!(v["dong_cuoi"], 3);
        assert_eq!(v["con_tiep"], false);
        assert_eq!(v["cac_dong"][0]["o"]["A"], "Tiền tệ");
        assert_eq!(
            v["cac_dong"][1],
            json!({ "dong": 3, "o": { "C": 1_500_000, "E": "1.500" } })
        );
    }

    #[test]
    fn sec_006_old_xls_is_refused_with_advice() {
        let mut bytes = b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1".to_vec();
        bytes.resize(4096, 0);
        let a = Attachment {
            label: "T1".into(),
            name: "saoke.xls".into(),
            sha256: String::new(),
            bytes,
        };
        let e = read(&a, None).unwrap_err();
        assert!(e.contains(".xlsx"), "{e}");
    }

    #[test]
    fn sec_006_csv_has_the_same_limits() {
        let csv = |text: String| Attachment {
            label: "T1".into(),
            name: "t.csv".into(),
            sha256: String::new(),
            bytes: text.into_bytes(),
        };
        let m = Masker::new(true, vec![]);
        let go = |a: &Attachment| read_csv(a, Some(99_999), None, &m, &mut Sources::default());
        for text in [format!("a{}\n", ";".repeat(200)), "a;b\n".repeat(100_002)] {
            let e = go(&csv(text)).unwrap_err();
            assert!(e.contains("100.000 dòng và 200 cột"), "{e}");
        }
        let v = go(&csv("a;b\n".repeat(100_001))).unwrap();
        assert_eq!(v["dong_cuoi"], 100_001);
        assert_eq!(v["cac_dong"].as_array().unwrap().len(), 3);
        assert_eq!(v["cac_dong"][0]["dong"], 99_999);
    }
}
