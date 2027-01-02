use crate::books::TrialBalance;
use crate::gtgt01::Gtgt01Form;
use crate::statements::StatementResult;
use crate::tndn03::Tndn03Form;
use serde::Serialize;
use std::fmt::Write as _;
use vab_app::AppError;

pub const REVIEW: &str = "DRAFT: tệp XML theo bố cục HTKK mà các tài liệu công khai mô tả (thẻ ct<mã chỉ tiêu>), mã tờ khai và phiên bản XML CHƯA đối chiếu lược đồ XSD của Tổng cục Thuế. Mở tệp bằng HTKK (Nhập tờ khai từ XML) hoặc iTaxViewer, đối chiếu từng chỉ tiêu với sổ sách rồi mới nộp. VAB không tự nộp tờ khai.";

pub const PL031A_REVIEW: &str = "DRAFT: phụ lục 03-1A/TNDN theo bố cục Thông tư 80/2021/TT-BTC mà các trang đăng lại mẫu mô tả, chưa đối chiếu bản gốc; số lấy từ B02 của năm. Kế toán trưởng / chuyên gia thuế duyệt trước khi dùng.";

pub const MA_TK_01GTGT: &str = "842";
pub const MA_TK_03TNDN: &str = "892";

#[derive(Clone, Debug)]
pub struct Taxpayer {
    pub tax_code: String,
    pub name: String,
    pub address: String,
    pub signer: String,
    pub date: time::Date,
}

#[derive(Clone, Copy, Debug)]
pub struct Times(pub u32);

pub fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&apos;"),
            c if (c as u32) < 0x20 && c != '\n' && c != '\t' => {}
            c => o.push(c),
        }
    }
    o
}

fn iso(d: time::Date) -> String {
    format!("{:04}-{:02}-{:02}", d.year(), u8::from(d.month()), d.day())
}

pub fn form_date(s: &str) -> Result<time::Date, AppError> {
    vab_domain::dates::parse_date(s)
        .map_err(|_| AppError::internal(format!("ngày kỳ khai không đọc được: {s}")))
}

fn vn(s: &str) -> Result<String, AppError> {
    let d = form_date(s)?;
    Ok(format!(
        "{:02}/{:02}/{:04}",
        d.day(),
        u8::from(d.month()),
        d.year()
    ))
}

fn period(kind: &str, from: &str) -> Result<(&'static str, String), AppError> {
    let d = form_date(from)?;
    let (m, y) = (u32::from(u8::from(d.month())), d.year());
    match kind {
        "month" => Ok(("M", format!("{m:02}/{y}"))),
        "quarter" => Ok(("Q", format!("{}/{y}", (m - 1) / 3 + 1))),
        "year" => Ok(("Y", format!("{y}"))),
        _ => Err(AppError::bad_request(
            "invalid_input",
            "Tờ khai XML chỉ lập cho kỳ tháng, quý (01/GTGT) hoặc năm (03/TNDN); chọn đúng từ ngày đầu kỳ đến ngày cuối kỳ.",
        )),
    }
}

struct Head<'a> {
    ma: &'a str,
    name: &'a str,
    note: &'a str,
    kind: &'a str,
    from: &'a str,
    to: &'a str,
}

fn open(p: &Taxpayer, t: Times, h: &Head) -> Result<String, AppError> {
    let (kieu, ky) = period(h.kind, h.from)?;
    let mut x = String::new();
    x.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    x.push_str("<HSoThueDTu xmlns=\"http://kekhaithue.gdt.gov.vn/TKhaiThue\">\n<HSoKhaiThue>\n<TTinChung>\n");
    x.push_str("<TTinDVu><maDVu>VAB</maDVu><tenDVu>VAB Kế toán</tenDVu><pbanDVu>0.3.0</pbanDVu><ttinNhaCCapDVu>VAB</ttinNhaCCapDVu></TTinDVu>\n");
    let _ = write!(
        x,
        "<TTinTKhaiThue>\n<TKhaiThue><maTKhai>{}</maTKhai><tenTKhai>{}</tenTKhai><moTaBMau>{}</moTaBMau><pbanTKhaiXML>DRAFT</pbanTKhaiXML><loaiTKhai>{}</loaiTKhai><soLan>{}</soLan>\n",
        h.ma,
        esc(h.name),
        esc(h.note),
        if t.0 == 0 { "C" } else { "B" },
        t.0
    );
    let _ = writeln!(
        x,
        "<KyKKhaiThue><kieuKy>{kieu}</kieuKy><kyKKhai>{ky}</kyKKhai><kyKKhaiTuNgay>{}</kyKKhaiTuNgay><kyKKhaiDenNgay>{}</kyKKhaiDenNgay></KyKKhaiThue>",
        vn(h.from)?,
        vn(h.to)?
    );
    let _ = writeln!(
        x,
        "<ngayLapTKhai>{d}</ngayLapTKhai><nguoiKy>{}</nguoiKy><ngayKy>{d}</ngayKy></TKhaiThue>",
        esc(&p.signer),
        d = iso(p.date)
    );
    let _ = write!(
        x,
        "<NNT><mst>{}</mst><tenNNT>{}</tenNNT><dchiNNT>{}</dchiNNT></NNT>\n</TTinTKhaiThue>\n</TTinChung>\n",
        esc(&p.tax_code),
        esc(&p.name),
        esc(&p.address)
    );
    Ok(x)
}

fn close(mut x: String) -> String {
    x.push_str("</HSoKhaiThue>\n</HSoThueDTu>\n");
    x
}

fn tag(code: &str) -> String {
    format!(
        "ct{}",
        code.replace(|c: char| !c.is_ascii_alphanumeric(), "")
    )
}

pub fn gtgt01_xml(p: &Taxpayer, t: Times, f: &Gtgt01Form) -> Result<String, AppError> {
    let note = if f.form == "TT89" {
        "Ban hành kèm theo Thông tư số 89/2026/TT-BTC"
    } else {
        "Ban hành kèm theo Thông tư số 80/2021/TT-BTC"
    };
    let h = Head {
        ma: MA_TK_01GTGT,
        name: "Tờ khai thuế giá trị gia tăng (Mẫu số 01/GTGT)",
        note,
        kind: f.period_kind,
        from: &f.from,
        to: &f.to,
    };
    let mut x = open(p, t, &h)?;
    x.push_str("<CTieuTKhaiChinh>\n");
    for r in &f.rows {
        for c in [r.value.as_ref(), r.tax.as_ref()].into_iter().flatten() {
            if c.code.is_empty() {
                continue;
            }
            let n = tag(&c.code);
            let _ = writeln!(x, "<{n}>{}</{n}>", c.amount);
        }
    }
    x.push_str("</CTieuTKhaiChinh>\n");
    Ok(close(x))
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct Pl031aRow {
    pub code: String,
    pub label: String,
    pub formula: String,
    pub amount: i64,
    pub source: &'static str,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct Pl031a {
    pub year: i32,
    pub rows: Vec<Pl031aRow>,
    pub base: std::collections::BTreeMap<String, i64>,
    pub warnings: Vec<String>,
    pub review: String,
}

impl Pl031a {
    pub fn amount(&self, code: &str) -> i64 {
        self.rows
            .iter()
            .find(|r| r.code == code)
            .map_or(0, |r| r.amount)
    }
}

pub const PL031A_MANUAL: &[&str] = &["02", "07"];

pub fn pl031a(
    year: i32,
    b02: &StatementResult,
    tb: &TrialBalance,
    manual: &std::collections::BTreeMap<String, i64>,
) -> Pl031a {
    let mut out = pl031a_rows(year, b02, tb, manual);
    if !manual.is_empty() {
        out.base = pl031a_rows(year, b02, tb, &std::collections::BTreeMap::new()).base;
        let differ: Vec<&str> = out
            .rows
            .iter()
            .filter(|r| out.base.get(&r.code) != Some(&r.amount))
            .map(|r| r.code.as_str())
            .collect();
        if !differ.is_empty() {
            let line = format!(
                "Phụ lục 03-1A: chỉ tiêu khác số tổng hợp từ sổ do người lập sửa: [{}].",
                differ.join("], [")
            );
            out.warnings.push(line);
        }
    }
    out
}

fn pl031a_rows(
    year: i32,
    b02: &StatementResult,
    tb: &TrialBalance,
    manual: &std::collections::BTreeMap<String, i64>,
) -> Pl031a {
    let used = |code: &str, auto: i64| manual.get(code).copied().unwrap_or(auto);
    let b = |code: &str| {
        b02.rows
            .iter()
            .find(|r| r.code == code)
            .and_then(|r| r.values.first().copied())
            .unwrap_or(0)
    };
    let acc = |code: &str| {
        tb.rows
            .iter()
            .find(|r| r.code == code)
            .map(|r| r.amounts.period_debit)
    };
    let mut warnings = Vec::new();
    let mut rows: Vec<Pl031aRow> = Vec::new();
    let mut put = |code: &str, label: &str, formula: &str, amount: i64, source: &'static str| {
        rows.push(Pl031aRow {
            code: code.into(),
            label: label.into(),
            formula: formula.into(),
            amount: used(code, amount),
            source: if manual.contains_key(code) {
                "nhập tay"
            } else {
                source
            },
        })
    };
    let dnn = !b02.rows.iter().any(|r| r.code == "25") && b02.rows.iter().any(|r| r.code == "24");
    let v01 = used("01", b("01"));
    let v03 = used("03", b("02"));
    let (v04, v06, v05) = (acc("5211"), acc("5212"), acc("5213"));
    let split = v04.is_some() || v05.is_some() || v06.is_some();
    if v03 != 0 && !split && dnn {
        warnings.push("Theo TT 133 các khoản giảm trừ doanh thu ghi Nợ TK 511, sổ cái không tách chiết khấu thương mại, giảm giá, hàng bán bị trả lại nên [04], [05], [06] bằng 0; nhập [07] hoặc tách tay rồi lập lại.".into());
    } else if v03 != 0 && !split {
        warnings.push("TK 521 chưa mở chi tiết 5211 (chiết khấu thương mại), 5212 (hàng bán bị trả lại), 5213 (giảm giá hàng bán) nên [04], [05], [06] bằng 0; nhập [07] hoặc mở TK con rồi lập lại.".into());
    }
    let (v04, v05, v06) = (
        used("04", v04.unwrap_or(0)),
        used("05", v05.unwrap_or(0)),
        used("06", v06.unwrap_or(0)),
    );
    let v07 = used("07", (v03 - v04 - v05 - v06).max(0));
    if v04 + v05 + v06 + v07 != v03 {
        warnings.push(format!(
            "[04]+[05]+[06]+[07] = {} khác [03] = {} (các khoản giảm trừ theo B02).",
            v04 + v05 + v06 + v07,
            v03
        ));
    }
    put("01", "Doanh thu bán hàng hóa, dịch vụ", "", v01, "B02");
    put(
        "02",
        "Trong đó: Doanh thu bán hàng hóa, dịch vụ xuất khẩu",
        "",
        0,
        "nhập tay",
    );
    put(
        "03",
        "Các khoản giảm trừ doanh thu",
        "[03]=[04]+[05]+[06]+[07]",
        v03,
        "B02",
    );
    put("04", "Chiết khấu thương mại", "", v04, "sổ cái");
    put("05", "Giảm giá hàng bán", "", v05, "sổ cái");
    put("06", "Giá trị hàng bán bị trả lại", "", v06, "sổ cái");
    put(
        "07",
        "Thuế tiêu thụ đặc biệt, thuế xuất khẩu, thuế GTGT theo phương pháp trực tiếp phải nộp",
        "",
        v07,
        "công thức",
    );
    let v08 = used("08", if dnn { b("21") } else { b("22") + b("21") });
    if b("21") != 0 && !dnn {
        warnings.push(
            "Lãi/lỗ bán, thanh lý bất động sản đầu tư (B02 mã 21) được cộng vào [08].".into(),
        );
    }
    put("08", "Doanh thu hoạt động tài chính", "", v08, "B02");
    let (v10, v11, v12) = if dnn {
        let b24 = b("24");
        let selling = acc("6421").unwrap_or(0).clamp(0, b24.max(0));
        (b("11"), selling, b24 - selling)
    } else {
        (b("11"), b("25"), b("26"))
    };
    let (v10, v11, v12) = (used("10", v10), used("11", v11), used("12", v12));
    let v09 = used("09", v10 + v11 + v12);
    put(
        "09",
        "Chi phí sản xuất, kinh doanh hàng hóa, dịch vụ",
        "[09]=[10]+[11]+[12]",
        v09,
        "công thức",
    );
    put("10", "Giá vốn hàng bán", "", v10, "B02");
    put("11", "Chi phí bán hàng", "", v11, "B02");
    put("12", "Chi phí quản lý doanh nghiệp", "", v12, "B02");
    let (v13, v14) = if dnn {
        (b("22"), b("23"))
    } else {
        (b("23"), b("24"))
    };
    let v13 = used("13", v13);
    put("13", "Chi phí tài chính", "", v13, "B02");
    put(
        "14",
        "Trong đó: Chi phí lãi tiền vay dùng cho sản xuất, kinh doanh",
        "",
        v14,
        "B02",
    );
    let v15 = used("15", v01 - v03 + v08 - v09 - v13);
    put(
        "15",
        "Lợi nhuận thuần từ hoạt động kinh doanh",
        "[15]=[01]-[03]+[08]-[09]-[13]",
        v15,
        "công thức",
    );
    let (v16, v17) = (used("16", b("31")), used("17", b("32")));
    put("16", "Thu nhập khác", "", v16, "B02");
    put("17", "Chi phí khác", "", v17, "B02");
    let v18 = used("18", v16 - v17);
    put("18", "Lợi nhuận khác", "[18]=[16]-[17]", v18, "công thức");
    let v19 = used("19", v15 + v18);
    put(
        "19",
        "Tổng lợi nhuận kế toán trước thuế thu nhập doanh nghiệp",
        "[19]=[15]+[18]",
        v19,
        "công thức",
    );
    if v19 != b("50") {
        warnings.push(format!("[19] = {v19} khác B02 mã 50 = {}.", b("50")));
    }
    Pl031a {
        year,
        base: rows.iter().map(|r| (r.code.clone(), r.amount)).collect(),
        rows,
        warnings,
        review: crate::review::text(crate::review::TAX_PL031A).to_owned(),
    }
}

fn pct(bp: i64) -> String {
    if bp % 100 == 0 {
        format!("{}", bp / 100)
    } else {
        format!("{}.{:02}", bp / 100, (bp % 100).abs())
    }
}

pub fn tndn03_xml(p: &Taxpayer, t: Times, f: &Tndn03Form, pl: &Pl031a) -> Result<String, AppError> {
    let h = Head {
        ma: MA_TK_03TNDN,
        name: "Tờ khai quyết toán thuế thu nhập doanh nghiệp (Mẫu số 03/TNDN)",
        note: "Ban hành kèm theo Thông tư số 80/2021/TT-BTC",
        kind: "year",
        from: &f.from,
        to: &f.to,
    };
    let mut x = open(p, t, &h)?;
    x.push_str("<CTieuTKhaiChinh>\n");
    for c in f.rows.iter().filter_map(|r| r.cell.as_ref()) {
        let n = tag(&c.code);
        let v = if c.unit == "bp" {
            pct(c.amount)
        } else {
            c.amount.to_string()
        };
        let _ = writeln!(x, "<{n}>{v}</{n}>");
    }
    x.push_str("</CTieuTKhaiChinh>\n<PLuc>\n<PL_03_1A>\n");
    for r in &pl.rows {
        let n = tag(&r.code);
        let _ = writeln!(x, "<{n}>{}</{n}>", r.amount);
    }
    x.push_str("</PL_03_1A>\n<PL_03_2A>\n");
    for l in &f.losses {
        let _ = writeln!(
            x,
            "<ChuyenLo><namPhatSinh>{}</namPhatSinh><soLoPhatSinh>{}</soLoPhatSinh><soLoDaChuyen>{}</soLoDaChuyen><soLoChuyenKyNay>{}</soLoChuyenKyNay><soLoConLai>{}</soLoConLai></ChuyenLo>",
            l.year, l.amount, l.used_before, l.used_now, l.remaining
        );
    }
    x.push_str("</PL_03_2A>\n</PLuc>\n");
    Ok(close(x))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_and_reads_periods() {
        assert_eq!(esc("A&B <\"x\">"), "A&amp;B &lt;&quot;x&quot;&gt;");
        assert_eq!(
            period("month", "2026-03-01").unwrap(),
            ("M", "03/2026".into())
        );
        assert_eq!(
            period("quarter", "2026-07-01").unwrap(),
            ("Q", "3/2026".into())
        );
        assert_eq!(period("year", "2026-01-01").unwrap(), ("Y", "2026".into()));
        assert!(period("custom", "2026-03-05").is_err());
        assert_eq!(vn("2026-03-05").unwrap(), "05/03/2026");
        assert_eq!(tag("23a"), "ct23a");
        assert_eq!(pct(2000), "20");
        assert_eq!(pct(1750), "17.50");
    }
}
