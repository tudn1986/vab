use quick_xml::Reader;
use quick_xml::events::Event;
use serde::Serialize;
use vab_app::AppError;
use vab_domain::dates::parse_date;

#[derive(Clone, Debug, Default, Serialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct EInvLine {
    pub description: String,
    pub item_code: String,
    pub unit: String,
    pub qty: String,
    pub unit_price: String,
    pub discount: Option<i64>,
    pub amount: i64,
    pub vat_code: String,
    pub vat_amount: Option<i64>,
}

#[derive(Clone, Debug, Default, Serialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct EInvoice {
    pub form_no: String,
    pub series: String,
    pub number: String,
    pub date: Option<String>,
    pub currency: String,
    pub seller_name: String,
    pub seller_tax_code: String,
    pub seller_address: String,
    pub buyer_name: String,
    pub buyer_tax_code: String,
    pub lines: Vec<EInvLine>,
    pub total_net: Option<i64>,
    pub total_vat: Option<i64>,
    pub total_gross: Option<i64>,
    pub related: Option<EInvRelated>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct EInvRelated {
    pub nature: String,
    pub form_no: String,
    pub series: String,
    pub number: String,
    pub date: Option<String>,
    pub note: String,
}

fn bad(msg: &str) -> AppError {
    AppError::bad_request("einvoice_invalid", msg)
}

fn money(s: &str) -> Option<i64> {
    let t = s.trim().replace([' ', ','], "");
    if t.is_empty() {
        return None;
    }
    let (int, frac) = t.split_once('.').unwrap_or((t.as_str(), ""));
    let int_digits = int.strip_prefix('-').unwrap_or(int);
    if int_digits.is_empty()
        || !int_digits.chars().all(|c| c.is_ascii_digit())
        || !frac.chars().all(|c| c.is_ascii_digit())
    {
        return None;
    }
    let v: i64 = int.parse().ok()?;
    let round_up = frac.chars().next().is_some_and(|c| c >= '5');
    Some(if round_up {
        if v < 0 { v - 1 } else { v + 1 }
    } else {
        v
    })
}

fn vat_code(raw: &str) -> Option<String> {
    let t = raw.trim().to_uppercase();
    match t.as_str() {
        "KCT" | "KKKNT" => return Some(t),
        _ => {}
    }
    let num = t.strip_suffix('%').unwrap_or(&t).trim();
    matches!(num, "10" | "8" | "5" | "0").then(|| num.to_owned())
}

fn norm_tax_code(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}

pub fn parse(bytes: &[u8]) -> Result<EInvoice, AppError> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| bad("Tệp hóa đơn phải là XML mã hóa UTF-8."))?
        .trim_start_matches('\u{feff}');
    let mut rd = Reader::from_str(text);
    let mut path: Vec<String> = Vec::new();
    let mut buf = String::new();
    let mut inv = EInvoice::default();
    let mut line: Option<(EInvLine, String)> = None;
    let mut root_ok = false;
    let (mut net, mut vat, mut gross): (Option<i64>, Option<i64>, Option<i64>) = (None, None, None);
    loop {
        let ev = rd
            .read_event()
            .map_err(|_| bad("Tệp không phải XML hợp lệ."))?;
        match ev {
            Event::Start(e) => {
                let name = e.local_name().as_ref().to_owned();
                if path.is_empty() {
                    root_ok = name == "HDon";
                    if !root_ok {
                        return Err(bad(
                            "Không phải hóa đơn điện tử của Tổng cục Thuế (thiếu thẻ gốc HDon).",
                        ));
                    }
                }
                if name == "HHDVu" {
                    line = Some((EInvLine::default(), String::new()));
                }
                path.push(name);
                buf.clear();
            }
            Event::Text(t) => buf.push_str(&t.xml10_content()),
            Event::GeneralRef(r) => {
                if let Ok(Some(ch)) = r.resolve_char_ref() {
                    buf.push(ch);
                } else {
                    match r.xml10_content().as_ref() {
                        "amp" => buf.push('&'),
                        "lt" => buf.push('<'),
                        "gt" => buf.push('>'),
                        "quot" => buf.push('"'),
                        "apos" => buf.push('\''),
                        _ => {}
                    }
                }
            }
            Event::CData(c) => buf.push_str(&c.xml10_content()),
            Event::End(_) => {
                let leaf = path.pop().unwrap_or_default();
                let parent = path.last().map(String::as_str).unwrap_or("");
                let v = buf.trim().to_owned();
                buf.clear();
                if v.is_empty() && leaf != "HHDVu" {
                    continue;
                }
                match (parent, leaf.as_str()) {
                    ("TTChung", "KHMSHDon") => inv.form_no = v,
                    ("TTChung", "KHHDon") => inv.series = v,
                    ("TTChung", "SHDon") => inv.number = v,
                    ("TTChung", "NLap") => inv.date = parse_date(&v).ok().map(|d| d.to_string()),
                    ("TTChung", "DVTTe") => inv.currency = v,
                    ("NBan", "Ten") => inv.seller_name = v,
                    ("NBan", "MST") => inv.seller_tax_code = norm_tax_code(&v),
                    ("NBan", "DChi") => inv.seller_address = v,
                    ("NMua", "Ten") => inv.buyer_name = v,
                    ("NMua", "MST") => inv.buyer_tax_code = norm_tax_code(&v),
                    ("TTHDLQuan", f) => {
                        let r = inv.related.get_or_insert_with(EInvRelated::default);
                        match f {
                            "TCHDon" => r.nature = v,
                            "KHMSHDCLQuan" => r.form_no = v,
                            "KHHDCLQuan" => r.series = v,
                            "SHDCLQuan" => r.number = v,
                            "NLHDCLQuan" => r.date = parse_date(&v).ok().map(|d| d.to_string()),
                            "GChu" => r.note = v,
                            _ => {}
                        }
                    }
                    ("HHDVu", f) => {
                        if let Some((l, tchat)) = line.as_mut() {
                            match f {
                                "THHDVu" => l.description = v,
                                "MHHDVu" => l.item_code = v,
                                "DVTinh" => l.unit = v,
                                "SLuong" => l.qty = v,
                                "DGia" => l.unit_price = v,
                                "STCKhau" => l.discount = money(&v),
                                "TChat" => *tchat = v,
                                "ThTien" => l.amount = money(&v).unwrap_or(0),
                                "TSuat" => match vat_code(&v) {
                                    Some(c) => l.vat_code = c,
                                    None => inv.warnings.push(format!(
                                        "Thuế suất \"{v}\" của dòng \"{}\" không có trong gói thuế suất; hãy chọn tay.",
                                        l.description
                                    )),
                                },
                                "TThue" => l.vat_amount = money(&v),
                                _ => {}
                            }
                        }
                    }
                    ("DSHHDVu", "HHDVu") => {}
                    ("TToan", "TgTCThue") => net = money(&v),
                    ("TToan", "TgTThue") => vat = money(&v),
                    ("TToan", "TgTTTBSo") => gross = money(&v),
                    _ => {}
                }
                if leaf == "HHDVu"
                    && let Some((mut l, tchat)) = line.take()
                {
                    match tchat.as_str() {
                        "4" => {}
                        "3" => {
                            l.amount = -l.amount.abs();
                            inv.warnings.push(format!(
                                "Dòng chiết khấu \"{}\" được ghi âm; kiểm lại trước khi ghi sổ.",
                                l.description
                            ));
                            inv.lines.push(l);
                        }
                        _ => inv.lines.push(l),
                    }
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if !root_ok {
        return Err(bad("Tệp XML rỗng hoặc không phải hóa đơn điện tử."));
    }
    inv.total_net = net;
    inv.total_vat = vat;
    inv.total_gross = gross;
    finish(inv)
}

fn finish(mut inv: EInvoice) -> Result<EInvoice, AppError> {
    if inv.number.is_empty() || inv.series.is_empty() {
        inv.warnings
            .push("Thiếu số hoặc ký hiệu hóa đơn trong tệp.".into());
    }
    if inv.date.is_none() {
        inv.warnings.push("Thiếu hoặc sai ngày lập hóa đơn.".into());
    }
    if inv.lines.is_empty() {
        return Err(bad("Hóa đơn không có dòng hàng hóa, dịch vụ nào."));
    }
    let sum: i64 = inv.lines.iter().map(|l| l.amount).sum();
    if let Some(n) = inv.total_net
        && n != sum
    {
        inv.warnings.push(format!(
            "Tổng tiền hàng các dòng ({sum}) khác tổng ghi trên hóa đơn ({n})."
        ));
    }
    if let (Some(t), true) = (
        inv.total_vat,
        inv.lines.iter().all(|l| l.vat_amount.is_some()),
    ) {
        let s: i64 = inv.lines.iter().filter_map(|l| l.vat_amount).sum();
        if s != t {
            inv.warnings.push(format!(
                "Tổng thuế các dòng ({s}) khác tổng thuế ghi trên hóa đơn ({t})."
            ));
        }
    }
    if !inv.currency.is_empty() && !inv.currency.eq_ignore_ascii_case("VND") {
        inv.warnings.push(format!(
            "Hóa đơn bằng {}; VAB nhập số tiền như trên hóa đơn, hãy quy đổi sang đồng trước khi ghi sổ.",
            inv.currency
        ));
    }
    Ok(inv)
}

fn jstr(v: Option<&serde_json::Value>) -> String {
    match v {
        Some(serde_json::Value::String(s)) => s.trim().to_owned(),
        Some(serde_json::Value::Number(n)) => {
            if let Some(i) = n.as_i64() {
                i.to_string()
            } else if let Some(f) = n.as_f64() {
                let t = format!("{f:.4}");
                t.trim_end_matches('0').trim_end_matches('.').to_owned()
            } else {
                String::new()
            }
        }
        _ => String::new(),
    }
}

fn jmoney(v: Option<&serde_json::Value>) -> Option<i64> {
    match v {
        Some(serde_json::Value::Number(n)) => {
            n.as_i64().or_else(|| n.as_f64().map(|f| f.round() as i64))
        }
        Some(serde_json::Value::String(s)) => money(s),
        _ => None,
    }
}

fn jvat(l: &serde_json::Value) -> Option<String> {
    if let Some(s) = l.get("ltsuat").and_then(|x| x.as_str())
        && let Some(c) = vat_code(s)
    {
        return Some(c);
    }
    match l.get("tsuat") {
        Some(serde_json::Value::String(s)) => vat_code(s),
        Some(serde_json::Value::Number(n)) => {
            let f = n.as_f64()?;
            let pct = if f > 0.0 && f < 1.0 { f * 100.0 } else { f };
            vat_code(&format!("{}", pct.round() as i64))
        }
        _ => None,
    }
}

pub fn from_gdt_json(v: &serde_json::Value) -> Result<EInvoice, AppError> {
    let root = v.get("data").filter(|d| d.is_object()).unwrap_or(v);
    let lines = root
        .get("hdhhdvu")
        .and_then(|x| x.as_array())
        .ok_or_else(|| bad("Chi tiết hóa đơn của Cổng không có danh sách dòng hàng (hdhhdvu)."))?;
    let mut inv = EInvoice {
        form_no: jstr(root.get("khmshdon")),
        series: jstr(root.get("khhdon")),
        number: jstr(root.get("shdon")),
        currency: jstr(root.get("dvtte")),
        seller_name: jstr(root.get("nbten")),
        seller_tax_code: norm_tax_code(&jstr(root.get("nbmst"))),
        seller_address: jstr(root.get("nbdchi")),
        buyer_name: jstr(root.get("nmten")),
        buyer_tax_code: norm_tax_code(&jstr(root.get("nmmst"))),
        ..Default::default()
    };
    let d = jstr(root.get("nlap").or_else(|| root.get("tdlap")));
    inv.date = d
        .get(..10)
        .and_then(|x| parse_date(x).ok())
        .map(|d| d.to_string());
    inv.total_net = jmoney(root.get("tgtcthue"));
    inv.total_vat = jmoney(root.get("tgtthue"));
    inv.total_gross = jmoney(root.get("tgtttbso"));
    for l in lines {
        let tchat = jstr(l.get("tchat"));
        let mut line = EInvLine {
            description: jstr(l.get("ten")),
            item_code: jstr(l.get("mhhdvu")),
            unit: jstr(l.get("dvtinh")),
            qty: jstr(l.get("sluong")),
            unit_price: jstr(l.get("dgia")),
            discount: jmoney(l.get("stckhau")),
            amount: jmoney(l.get("thtien")).unwrap_or(0),
            vat_amount: jmoney(l.get("tthue")),
            ..Default::default()
        };
        match jvat(l) {
            Some(c) => line.vat_code = c,
            None => inv.warnings.push(format!(
                "Thuế suất của dòng \"{}\" không có trong gói thuế suất; hãy chọn tay.",
                line.description
            )),
        }
        match tchat.as_str() {
            "4" => {}
            "3" => {
                line.amount = -line.amount.abs();
                inv.warnings.push(format!(
                    "Dòng chiết khấu \"{}\" được ghi âm; kiểm lại trước khi ghi sổ.",
                    line.description
                ));
                inv.lines.push(line);
            }
            _ => inv.lines.push(line),
        }
    }
    inv.warnings.push(
        "Số liệu lấy từ chi tiết JSON của Cổng, không phải tệp XML gốc có chữ ký số: đối chiếu với hóa đơn trước khi ghi sổ."
            .into(),
    );
    finish(inv)
}

#[cfg(test)]
mod tests_lo98 {
    use super::*;

    #[test]
    fn reads_related_invoice_item_code_unit_price_and_discount() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<HDon><DLHDon><TTChung><KHMSHDon>1</KHMSHDon><KHHDon>C26TAA</KHHDon><SHDon>9</SHDon><NLap>2026-03-05</NLap><DVTTe>VND</DVTTe>
<TTHDLQuan><TCHDon>2</TCHDon><KHMSHDCLQuan>1</KHMSHDCLQuan><KHHDCLQuan>C26TAA</KHHDCLQuan><SHDCLQuan>5</SHDCLQuan><NLHDCLQuan>2026-03-01</NLHDCLQuan></TTHDLQuan></TTChung>
<NDHDon><NBan><Ten>A</Ten><MST>0101234567</MST></NBan><NMua><Ten>B</Ten><MST>0109999999</MST></NMua>
<DSHHDVu><HHDVu><TChat>1</TChat><MHHDVu>TH01</MHHDVu><THHDVu>Thép</THHDVu><DVTinh>kg</DVTinh><SLuong>100</SLuong><DGia>10000.5</DGia><STCKhau>500</STCKhau><ThTien>1000000</ThTien><TSuat>10%</TSuat></HHDVu></DSHHDVu>
<TToan><TgTCThue>1000000</TgTCThue></TToan></NDHDon></DLHDon></HDon>"#;
        let i = parse(xml.as_bytes()).unwrap();
        let r = i.related.clone().unwrap();
        assert_eq!(
            (r.nature.as_str(), r.series.as_str(), r.number.as_str()),
            ("2", "C26TAA", "5")
        );
        assert_eq!(r.date.as_deref(), Some("2026-03-01"));
        assert_eq!(i.lines[0].item_code, "TH01");
        assert_eq!(i.lines[0].unit_price, "10000.5");
        assert_eq!(i.lines[0].discount, Some(500));
    }

    #[test]
    fn builds_an_invoice_from_the_gdt_detail_json() {
        let v: serde_json::Value = serde_json::from_str(
            r#"{"nbmst":"0101234567","nbten":"Cty A","nmmst":"0109999999","nmten":"Cty B","khmshdon":1,"khhdon":"C26TAA","shdon":123,
            "tdlap":"2026-03-05T00:00:00Z","dvtte":"VND","tgtcthue":1200000,"tgtthue":116000,"tgtttbso":1316000,
            "hdhhdvu":[{"tchat":1,"ten":"Thép tấm","mhhdvu":"T1","dvtinh":"kg","sluong":100.0,"dgia":10000,"thtien":1000000,"tsuat":10,"tthue":100000},
                       {"tchat":1,"ten":"Vận chuyển","thtien":200000,"ltsuat":"8%","tthue":16000}]}"#,
        )
        .unwrap();
        let i = from_gdt_json(&v).unwrap();
        assert_eq!(
            (i.form_no.as_str(), i.series.as_str(), i.number.as_str()),
            ("1", "C26TAA", "123")
        );
        assert_eq!(i.date.as_deref(), Some("2026-03-05"));
        assert_eq!(
            (i.lines[0].qty.as_str(), i.lines[0].vat_code.as_str()),
            ("100", "10")
        );
        assert_eq!(i.lines[1].vat_code, "8");
        assert_eq!(i.total_gross, Some(1_316_000));
        assert!(i.warnings.iter().any(|w| w.contains("JSON")));
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<HDon><DLHDon Id="data"><TTChung><PBan>2.0.0</PBan><THDon>Hóa đơn giá trị gia tăng</THDon><KHMSHDon>1</KHMSHDon><KHHDon>C26TAA</KHHDon><SHDon>123</SHDon><NLap>2026-03-05</NLap><DVTTe>VND</DVTTe><TGia>1</TGia></TTChung>
<NDHDon><NBan><Ten>Công ty A &amp; B</Ten><MST>0101234567</MST><DChi>Hà Nội</DChi></NBan><NMua><Ten>Cty ABC</Ten><MST>0109999999</MST></NMua>
<DSHHDVu>
<HHDVu><TChat>1</TChat><STT>1</STT><THHDVu>Thép tấm</THHDVu><DVTinh>kg</DVTinh><SLuong>100</SLuong><DGia>10000</DGia><ThTien>1000000</ThTien><TSuat>10%</TSuat><TThue>100000</TThue></HHDVu>
<HHDVu><TChat>1</TChat><STT>2</STT><THHDVu>Vận chuyển</THHDVu><ThTien>200000.00</ThTien><TSuat>8%</TSuat><TThue>16000</TThue></HHDVu>
</DSHHDVu>
<TToan><TgTCThue>1200000</TgTCThue><TgTThue>116000</TgTThue><TgTTTBSo>1316000</TgTTTBSo></TToan></NDHDon></DLHDon></HDon>"#;

    #[test]
    fn reads_the_header_parties_lines_and_totals() {
        let i = parse(SAMPLE.as_bytes()).unwrap();
        assert_eq!(
            (i.form_no.as_str(), i.series.as_str(), i.number.as_str()),
            ("1", "C26TAA", "123")
        );
        assert_eq!(i.date.clone().unwrap(), "2026-03-05");
        assert_eq!(i.seller_name, "Công ty A & B");
        assert_eq!(i.seller_tax_code, "0101234567");
        assert_eq!(i.lines.len(), 2);
        assert_eq!(
            (
                i.lines[0].amount,
                i.lines[0].vat_code.as_str(),
                i.lines[0].qty.as_str()
            ),
            (1_000_000, "10", "100")
        );
        assert_eq!(
            (i.lines[1].amount, i.lines[1].vat_code.as_str()),
            (200_000, "8")
        );
        assert_eq!(
            (i.total_net, i.total_vat, i.total_gross),
            (Some(1_200_000), Some(116_000), Some(1_316_000))
        );
        assert!(i.warnings.is_empty(), "{:?}", i.warnings);
    }

    #[test]
    fn warns_on_mismatched_totals_and_unknown_rates_and_rejects_other_xml() {
        let bad_total = SAMPLE.replace("<TgTCThue>1200000", "<TgTCThue>1300000");
        let i = parse(bad_total.as_bytes()).unwrap();
        assert_eq!(i.warnings.len(), 1);
        let odd_rate = SAMPLE.replace("<TSuat>8%</TSuat>", "<TSuat>KHAC:3.5%</TSuat>");
        let i = parse(odd_rate.as_bytes()).unwrap();
        assert!(i.warnings.iter().any(|w| w.contains("KHAC:3.5%")));
        assert_eq!(i.lines[1].vat_code, "");
        assert!(parse(b"<Other><A/></Other>").is_err());
        assert!(parse(b"not xml at all").is_err());
        assert!(parse(b"<HDon><DLHDon/></HDon>").is_err());
    }

    #[test]
    fn money_and_vat_codes() {
        assert_eq!(money("1.234"), Some(1));
        assert_eq!(money("1234567"), Some(1_234_567));
        assert_eq!(money("1,234,567.00"), Some(1_234_567));
        assert_eq!(money("abc"), None);
        assert_eq!(vat_code("10%").as_deref(), Some("10"));
        assert_eq!(vat_code("KCT").as_deref(), Some("KCT"));
        assert_eq!(vat_code("KHAC:5%"), None);
    }
}
