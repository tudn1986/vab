use serde::Serialize;
use std::collections::BTreeMap;
use time::Date;
use vab_app::notetext::{NoteFacts, NoteTextRow};

pub const REVIEW: &str = "DRAFT: bộ khung các mục I–IV và VIII theo mẫu B 09-DN của chế độ kế toán doanh nghiệp, nguồn thứ cấp, CHƯA đối chiếu Phụ lục của Thông tư 99/2025/TT-BTC. Chữ gợi ý chỉ dựa trên thiết lập của hệ thống và chưa phải chữ của báo cáo cho đến khi được lưu; kế toán trưởng phải xem lại và sửa cho đúng thực tế trước khi dùng. Các mục V–VII của mẫu là các bảng ở phần Số liệu.";

pub const SECTIONS: &[(&str, &str)] = &[
    ("I", "Đặc điểm hoạt động của doanh nghiệp"),
    ("I.1", "Hình thức sở hữu vốn"),
    ("I.2", "Lĩnh vực kinh doanh"),
    ("I.3", "Ngành nghề kinh doanh"),
    ("I.4", "Chu kỳ sản xuất, kinh doanh thông thường"),
    (
        "I.5",
        "Đặc điểm hoạt động của doanh nghiệp trong năm tài chính có ảnh hưởng đến báo cáo tài chính",
    ),
    (
        "I.6",
        "Cấu trúc doanh nghiệp (công ty con, công ty liên doanh, liên kết, đơn vị trực thuộc)",
    ),
    (
        "I.7",
        "Tuyên bố về khả năng so sánh thông tin trên báo cáo tài chính",
    ),
    ("I.8", "Số lượng nhân viên"),
    ("II", "Kỳ kế toán, đơn vị tiền tệ sử dụng trong kế toán"),
    ("II.1", "Kỳ kế toán năm"),
    ("II.2", "Đơn vị tiền tệ sử dụng trong kế toán"),
    ("III", "Chuẩn mực và chế độ kế toán áp dụng"),
    ("III.1", "Chế độ kế toán áp dụng"),
    (
        "III.2",
        "Tuyên bố về việc tuân thủ Chuẩn mực kế toán và Chế độ kế toán",
    ),
    ("IV", "Các chính sách kế toán áp dụng"),
    (
        "IV.1",
        "Nguyên tắc chuyển đổi báo cáo tài chính lập bằng ngoại tệ sang Đồng Việt Nam",
    ),
    ("IV.2", "Các loại tỷ giá hối đoái áp dụng trong kế toán"),
    (
        "IV.3",
        "Nguyên tắc xác định lãi suất thực tế dùng để chiết khấu dòng tiền",
    ),
    (
        "IV.4",
        "Nguyên tắc ghi nhận tiền và các khoản tương đương tiền",
    ),
    ("IV.5", "Nguyên tắc kế toán các khoản đầu tư tài chính"),
    ("IV.6", "Nguyên tắc kế toán nợ phải thu"),
    ("IV.7", "Nguyên tắc ghi nhận hàng tồn kho"),
    (
        "IV.8",
        "Nguyên tắc ghi nhận và khấu hao tài sản cố định, bất động sản đầu tư",
    ),
    ("IV.9", "Nguyên tắc kế toán chi phí trả trước"),
    ("IV.10", "Nguyên tắc kế toán nợ phải trả"),
    (
        "IV.11",
        "Nguyên tắc ghi nhận vay và nợ phải trả thuê tài chính",
    ),
    (
        "IV.12",
        "Nguyên tắc ghi nhận và vốn hóa các khoản chi phí đi vay",
    ),
    ("IV.13", "Nguyên tắc ghi nhận chi phí phải trả"),
    ("IV.14", "Nguyên tắc ghi nhận các khoản dự phòng phải trả"),
    ("IV.15", "Nguyên tắc ghi nhận vốn chủ sở hữu"),
    ("IV.16", "Nguyên tắc và phương pháp ghi nhận doanh thu"),
    ("IV.17", "Nguyên tắc kế toán các khoản giảm trừ doanh thu"),
    ("IV.18", "Nguyên tắc kế toán giá vốn hàng bán"),
    ("IV.19", "Nguyên tắc kế toán chi phí tài chính"),
    (
        "IV.20",
        "Nguyên tắc kế toán chi phí bán hàng, chi phí quản lý doanh nghiệp",
    ),
    (
        "IV.21",
        "Nguyên tắc và phương pháp ghi nhận chi phí thuế thu nhập doanh nghiệp hiện hành, hoãn lại",
    ),
    ("IV.22", "Các nguyên tắc và phương pháp kế toán khác"),
    ("VIII", "Những thông tin khác"),
    (
        "VIII.1",
        "Những khoản nợ tiềm tàng, khoản cam kết và những thông tin tài chính khác",
    ),
    (
        "VIII.2",
        "Những sự kiện phát sinh sau ngày kết thúc kỳ kế toán năm",
    ),
    ("VIII.3", "Thông tin về các bên liên quan"),
    (
        "VIII.4",
        "Trình bày tài sản, doanh thu, kết quả kinh doanh theo bộ phận",
    ),
    (
        "VIII.5",
        "Thông tin so sánh (những thay đổi về thông tin trong báo cáo tài chính của các niên độ kế toán trước)",
    ),
    ("VIII.6", "Thông tin về hoạt động liên tục"),
    ("VIII.7", "Những thông tin khác"),
];

pub fn is_item(code: &str) -> bool {
    SECTIONS.iter().any(|(c, _)| *c == code) && code.contains('.')
}

fn dmy(d: Date) -> String {
    format!("{:02}/{:02}/{}", d.day(), u8::from(d.month()), d.year())
}

pub fn fiscal_range(month: u8, year: i32) -> Option<(Date, Date)> {
    let m = time::Month::try_from(month).ok()?;
    let start = Date::from_calendar_date(year, m, 1).ok()?;
    let next = Date::from_calendar_date(year + 1, m, 1).ok()?;
    Some((start, next.previous_day()?))
}

fn method_label(m: &str) -> &str {
    match m {
        "moving_average" => "bình quân gia quyền liên tục (tính sau mỗi lần nhập)",
        "period_average" => "bình quân gia quyền cuối kỳ",
        "fifo" => "nhập trước, xuất trước",
        "specific" => "thực tế đích danh",
        other => other,
    }
}

pub fn suggest(f: &NoteFacts, year: i32) -> BTreeMap<&'static str, String> {
    let mut s = BTreeMap::new();
    if let Some((start, end)) = fiscal_range(f.fy_start_month.max(1), year) {
        let mut t = format!(
            "Kỳ kế toán năm bắt đầu từ ngày {} và kết thúc vào ngày {}.",
            dmy(start),
            dmy(end)
        );
        if let Ok(books) = vab_domain::dates::parse_date(&f.books_start_date)
            && books > start
            && books <= end
        {
            t.push_str(&format!(
                " Năm đầu tiên ghi sổ trên VAB từ ngày {}.",
                dmy(books)
            ));
        }
        s.insert("II.1", t);
    }
    s.insert(
        "II.2",
        if f.functional_currency == "VND" {
            "Đơn vị tiền tệ sử dụng trong kế toán là Đồng Việt Nam (VND).".to_owned()
        } else {
            format!(
                "Đơn vị tiền tệ sử dụng trong kế toán là {}.",
                f.functional_currency
            )
        },
    );
    s.insert(
        "III.1",
        match f.regime.as_str() {
            "TT99" => "Doanh nghiệp áp dụng Chế độ kế toán doanh nghiệp theo Thông tư số 99/2025/TT-BTC của Bộ Tài chính.".to_owned(),
            "TT133" => "Doanh nghiệp áp dụng Chế độ kế toán doanh nghiệp nhỏ và vừa theo Thông tư số 133/2016/TT-BTC của Bộ Tài chính (sửa đổi, bổ sung bởi Thông tư số 46/2025/TT-BTC).".to_owned(),
            "TT58" => "Doanh nghiệp áp dụng Chế độ kế toán doanh nghiệp siêu nhỏ theo Thông tư số 58/2026/TT-BTC của Bộ Tài chính.".to_owned(),
            other => format!("Chế độ kế toán áp dụng: {other}."),
        },
    );
    s.insert(
        "III.2",
        "Báo cáo tài chính được lập và trình bày phù hợp với các Chuẩn mực kế toán Việt Nam và Chế độ kế toán doanh nghiệp nêu trên.".to_owned(),
    );
    s.insert(
        "IV.2",
        if f.foreign_enabled {
            "Các nghiệp vụ phát sinh bằng ngoại tệ được quy đổi sang Đồng Việt Nam theo tỷ giá tại ngày phát sinh; cuối kỳ các khoản mục tiền tệ có gốc ngoại tệ được đánh giá lại theo tỷ giá cuối kỳ, chênh lệch được ghi vào doanh thu hoặc chi phí tài chính.".to_owned()
        } else {
            "Doanh nghiệp không có nghiệp vụ phát sinh bằng ngoại tệ.".to_owned()
        },
    );
    if !f.stock_methods.is_empty() {
        let list: Vec<&str> = f.stock_methods.iter().map(|m| method_label(m)).collect();
        s.insert(
            "IV.7",
            format!(
                "Hàng tồn kho được theo dõi theo phương pháp kê khai thường xuyên; giá xuất kho được tính theo phương pháp {}.",
                list.join("; ")
            ),
        );
    }
    if f.fixed_assets > 0 {
        s.insert(
            "IV.8",
            "Tài sản cố định được ghi nhận theo nguyên giá và khấu hao theo phương pháp đường thẳng, trích hàng tháng theo thời gian sử dụng ước tính của từng tài sản.".to_owned(),
        );
    }
    let period = if f.vat_period == "quarter" {
        "quý"
    } else {
        "tháng"
    };
    s.insert(
        "IV.22",
        if f.vat_method == "direct" {
            format!("Doanh nghiệp tính thuế giá trị gia tăng theo phương pháp trực tiếp trên giá trị gia tăng; kê khai theo {period}.")
        } else {
            format!("Doanh nghiệp tính thuế giá trị gia tăng theo phương pháp khấu trừ; kê khai theo {period}.")
        },
    );
    s
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct NoteTextItem {
    pub code: String,
    pub level: u8,
    pub title: String,
    pub kind: &'static str,
    pub text: String,
    pub suggestion: String,
    pub status: &'static str,
    pub updated_by: String,
    pub updated_at: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct NoteCompany {
    pub name: String,
    pub tax_code: String,
    pub address: String,
    pub signers: vab_app::signers::ReportSigners,
}

impl NoteCompany {
    pub fn from_facts(f: &NoteFacts) -> Self {
        Self {
            name: f.name.clone(),
            tax_code: f.tax_code.clone(),
            address: f.address.clone(),
            signers: vab_app::signers::ReportSigners {
                director_title: f.signers.director_title_or_default().to_owned(),
                ..f.signers.clone()
            },
        }
    }
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct NoteTextForm {
    pub year: i32,
    pub company: NoteCompany,
    pub items: Vec<NoteTextItem>,
    pub saved: usize,
    pub total: usize,
    pub review: String,
}

pub fn build(year: i32, facts: &NoteFacts, saved: &[NoteTextRow]) -> NoteTextForm {
    let sug = suggest(facts, year);
    let by: BTreeMap<&str, &NoteTextRow> = saved.iter().map(|r| (r.section.as_str(), r)).collect();
    let mut items = Vec::with_capacity(SECTIONS.len());
    let (mut n_saved, mut total) = (0, 0);
    for (code, title) in SECTIONS {
        if !code.contains('.') {
            items.push(NoteTextItem {
                code: (*code).to_owned(),
                level: 1,
                title: (*title).to_owned(),
                kind: "heading",
                text: String::new(),
                suggestion: String::new(),
                status: "",
                updated_by: String::new(),
                updated_at: String::new(),
            });
            continue;
        }
        total += 1;
        let row = by.get(code).filter(|r| !r.body.trim().is_empty());
        let suggestion = sug.get(code).cloned().unwrap_or_default();
        let status = if row.is_some() {
            n_saved += 1;
            "saved"
        } else if suggestion.is_empty() {
            "empty"
        } else {
            "suggested"
        };
        items.push(NoteTextItem {
            code: (*code).to_owned(),
            level: 2,
            title: (*title).to_owned(),
            kind: "item",
            text: row.map(|r| r.body.clone()).unwrap_or_default(),
            suggestion,
            status,
            updated_by: row.map(|r| r.updated_by.clone()).unwrap_or_default(),
            updated_at: row.map(|r| r.updated_at.clone()).unwrap_or_default(),
        });
    }
    NoteTextForm {
        year,
        company: NoteCompany::from_facts(facts),
        items,
        saved: n_saved,
        total,
        review: crate::review::text(crate::review::NOTES_TEXT_B09).to_owned(),
    }
}

impl NoteTextItem {
    pub fn export_text(&self) -> String {
        match self.status {
            "saved" => self.text.clone(),
            "suggested" => format!("[Gợi ý, chưa lưu] {}", self.suggestion),
            _ => String::new(),
        }
    }
}
