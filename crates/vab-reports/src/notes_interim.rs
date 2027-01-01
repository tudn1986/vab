use crate::notes::{self, NoteTable, Snap};
use crate::notes_text;
use serde::Serialize;
use std::collections::BTreeMap;
use time::Date;
use vab_app::AppError;
use vab_app::ledger_read::{LedgerRead, NoteSource};
use vab_app::notetext::{NoteFacts, NoteTextRow};
use vab_domain::dates::format_date;
use vab_domain::permission::Actor;

pub const REVIEW: &str = "DRAFT: bộ khung các mục I–IV và VI.1–VI.10 của mẫu B 09a-DN theo bản sao thứ cấp của phụ lục Thông tư 99/2025/TT-BTC (mẫu đánh số I, II, III, IV rồi VI, không có mục V); CHƯA đối chiếu văn bản gốc. Chữ gợi ý chỉ dựa trên thiết lập của hệ thống và chữ đã soạn ở thuyết minh năm, chưa phải chữ của báo cáo cho đến khi được lưu. Các bảng của mục VI.3, VI.5 và VI.6 lấy từ sổ cái (VI.5, VI.6 phân loại theo tài khoản đối ứng, chưa có số lượng cổ phiếu và giá phát hành). Các mục VI.6 (công ty cổ phần) và VI.7 (công ty niêm yết) chỉ áp dụng cho đối tượng tương ứng. Kế toán trưởng phải duyệt trước khi dùng.";

pub struct Sec {
    pub code: &'static str,
    pub title: &'static str,
    pub item: bool,
    pub hint: &'static str,
    pub applies: &'static str,
}

const fn sec(
    code: &'static str,
    title: &'static str,
    item: bool,
    hint: &'static str,
    applies: &'static str,
) -> Sec {
    Sec {
        code,
        title,
        item,
        hint,
        applies,
    }
}

pub const SECTIONS: &[Sec] = &[
    sec("I", "Đặc điểm hoạt động của doanh nghiệp", false, "", ""),
    sec(
        "I.1",
        "Hình thức sở hữu vốn",
        true,
        "Công ty TNHH, công ty cổ phần, doanh nghiệp có vốn đầu tư nước ngoài, doanh nghiệp nhà nước...",
        "",
    ),
    sec(
        "I.2",
        "Lĩnh vực kinh doanh",
        true,
        "Sản xuất, thương mại, dịch vụ...",
        "",
    ),
    sec(
        "I.3",
        "Ngành nghề kinh doanh",
        true,
        "Các ngành nghề kinh doanh chính theo đăng ký.",
        "",
    ),
    sec(
        "I.4",
        "Đặc điểm hoạt động kinh doanh trong kỳ có ảnh hưởng đến báo cáo tài chính",
        true,
        "Những đặc điểm của kỳ này ảnh hưởng đến số liệu của báo cáo.",
        "",
    ),
    sec(
        "II",
        "Kỳ kế toán, đơn vị tiền tệ sử dụng trong kế toán",
        false,
        "",
        "",
    ),
    sec(
        "II.1",
        "Kỳ kế toán năm",
        true,
        "Ngày bắt đầu và ngày kết thúc kỳ kế toán năm.",
        "",
    ),
    sec("II.2", "Đơn vị tiền tệ sử dụng trong kế toán", true, "", ""),
    sec("III", "Chuẩn mực và chế độ kế toán áp dụng", false, "", ""),
    sec("III.1", "Chế độ kế toán áp dụng", true, "", ""),
    sec(
        "III.2",
        "Tuyên bố về việc tuân thủ Chuẩn mực kế toán Việt Nam và Chế độ kế toán",
        true,
        "",
        "",
    ),
    sec("III.3", "Hình thức kế toán áp dụng", true, "", ""),
    sec(
        "IV",
        "Các chính sách kế toán áp dụng",
        true,
        "Báo cáo giữa niên độ áp dụng các chính sách kế toán như báo cáo tài chính năm gần nhất; nếu có thay đổi thì mô tả và nêu ảnh hưởng.",
        "",
    ),
    sec(
        "VI",
        "Các sự kiện hoặc giao dịch trọng yếu trong kỳ kế toán giữa niên độ",
        false,
        "",
        "",
    ),
    sec(
        "VI.1",
        "Giải thích về tính thời vụ hoặc tính chu kỳ của các hoạt động kinh doanh trong kỳ",
        true,
        "",
        "",
    ),
    sec(
        "VI.2",
        "Tính chất và giá trị của các khoản mục ảnh hưởng đến tài sản, nợ phải trả, vốn chủ sở hữu, lợi nhuận thuần hoặc luồng tiền mà các khoản mục này không bình thường do tính chất, quy mô hoặc tác động của chúng",
        true,
        "",
        "",
    ),
    sec(
        "VI.3",
        "Biến động nguồn vốn chủ sở hữu và giá trị lũy kế đến ngày lập báo cáo, có so sánh cùng kỳ năm trước",
        true,
        "Bảng số liệu bên dưới lấy từ sổ cái; nhập thêm chữ giải thích nếu cần.",
        "",
    ),
    sec(
        "VI.4",
        "Tính chất và giá trị của các thay đổi trong ước tính kế toán đã báo cáo ở kỳ trước hoặc các niên độ trước, nếu ảnh hưởng trọng yếu đến kỳ này",
        true,
        "",
        "",
    ),
    sec(
        "VI.5",
        "Phát hành, mua lại và hoàn trả chứng khoán nợ và chứng khoán vốn",
        true,
        "Bảng số liệu bên dưới lấy từ sổ cái (số tiền); nhập thêm số lượng cổ phiếu, giá phát hành, lãi suất, kỳ hạn bằng chữ.",
        "",
    ),
    sec(
        "VI.6",
        "Cổ tức đã trả (tổng số hoặc trên mỗi cổ phần) của cổ phiếu phổ thông và cổ phiếu ưu đãi",
        true,
        "Bảng số liệu bên dưới lấy từ sổ cái (số tiền); nhập thêm cổ tức trên mỗi cổ phần và theo loại cổ phiếu bằng chữ.",
        "Chỉ áp dụng cho công ty cổ phần.",
    ),
    sec(
        "VI.7",
        "Doanh thu và kết quả kinh doanh theo bộ phận (lĩnh vực kinh doanh hoặc khu vực địa lý)",
        true,
        "",
        "Chỉ áp dụng cho công ty niêm yết.",
    ),
    sec(
        "VI.8",
        "Các sự kiện trọng yếu phát sinh sau ngày kết thúc kỳ kế toán giữa niên độ chưa được phản ánh trong báo cáo",
        true,
        "",
        "",
    ),
    sec(
        "VI.9",
        "Thay đổi trong các khoản nợ tiềm tàng hoặc tài sản tiềm tàng kể từ ngày kết thúc kỳ kế toán năm gần nhất",
        true,
        "",
        "",
    ),
    sec("VI.10", "Các thông tin khác", true, "", ""),
];

pub fn is_item(code: &str) -> bool {
    SECTIONS.iter().any(|s| s.code == code && s.item)
}

fn annual_code(code: &str) -> Option<&'static str> {
    match code {
        "I.1" => Some("I.1"),
        "I.2" => Some("I.2"),
        "I.3" => Some("I.3"),
        "I.4" => Some("I.5"),
        _ => None,
    }
}

fn dmy(d: Date) -> String {
    format!("{:02}/{:02}/{}", d.day(), u8::from(d.month()), d.year())
}

pub fn suggest(
    f: &NoteFacts,
    from: Date,
    to: Date,
    annual: &BTreeMap<String, String>,
) -> BTreeMap<&'static str, String> {
    let m = f.fy_start_month.max(1);
    let year = vab_domain::period::fiscal_year_code_for(to, m);
    let base = notes_text::suggest(f, year);
    let mut s: BTreeMap<&'static str, String> = BTreeMap::new();
    for code in ["II.2", "III.1", "III.2"] {
        if let Some(t) = base.get(code) {
            s.insert(code_static(code), t.clone());
        }
    }
    if let Some(t) = base.get("II.1") {
        s.insert(
            "II.1",
            format!(
                "{t} Báo cáo tài chính giữa niên độ này lập cho kỳ kế toán từ ngày {} đến ngày {}.",
                dmy(from),
                dmy(to)
            ),
        );
    }
    s.insert(
        "III.3",
        "Doanh nghiệp áp dụng hình thức kế toán trên máy vi tính; sổ kế toán được lập từ phần mềm kế toán theo hình thức Nhật ký chung.".to_owned(),
    );
    s.insert(
        "IV",
        "Báo cáo tài chính giữa niên độ áp dụng các chính sách kế toán như báo cáo tài chính năm gần nhất. Nếu có thay đổi, mô tả thay đổi và nêu ảnh hưởng tại đây.".to_owned(),
    );
    for sec in SECTIONS.iter().filter(|s| s.item) {
        if s.contains_key(sec.code) {
            continue;
        }
        if let Some(a) = annual_code(sec.code).and_then(|c| annual.get(c))
            && !a.trim().is_empty()
        {
            s.insert(sec.code, a.trim().to_owned());
        }
    }
    s
}

fn code_static(code: &str) -> &'static str {
    SECTIONS
        .iter()
        .find(|s| s.code == code)
        .map_or("", |s| s.code)
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct InterimItem {
    pub code: String,
    pub level: u8,
    pub title: String,
    pub kind: &'static str,
    pub hint: String,
    pub applies: String,
    pub text: String,
    pub suggestion: String,
    pub status: &'static str,
    pub updated_by: String,
    pub updated_at: String,
}

impl InterimItem {
    pub fn export_text(&self) -> String {
        match self.status {
            "saved" => self.text.clone(),
            "suggested" => format!("[Gợi ý, chưa lưu] {}", self.suggestion),
            _ => String::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct InterimNotesForm {
    pub company: crate::notes_text::NoteCompany,
    pub from: String,
    pub to: String,
    pub year_start: String,
    pub items: Vec<InterimItem>,
    pub saved: usize,
    pub total: usize,
    pub equity: Vec<NoteTable>,
    pub securities: Vec<NoteTable>,
    pub warnings: Vec<String>,
    pub review: String,
}

#[allow(clippy::too_many_arguments)]
pub fn build_form(
    from: Date,
    to: Date,
    year_start: Date,
    facts: &NoteFacts,
    saved: &[NoteTextRow],
    annual: &BTreeMap<String, String>,
    equity: Vec<NoteTable>,
) -> InterimNotesForm {
    let sug = suggest(facts, from, to, annual);
    let by: BTreeMap<&str, &NoteTextRow> = saved.iter().map(|r| (r.section.as_str(), r)).collect();
    let mut items = Vec::with_capacity(SECTIONS.len());
    let (mut n_saved, mut total) = (0, 0);
    for s in SECTIONS {
        let mut it = InterimItem {
            code: s.code.to_owned(),
            level: if s.item { 2 } else { 1 },
            title: s.title.to_owned(),
            kind: if s.item { "item" } else { "heading" },
            hint: s.hint.to_owned(),
            applies: s.applies.to_owned(),
            text: String::new(),
            suggestion: String::new(),
            status: "",
            updated_by: String::new(),
            updated_at: String::new(),
        };
        if s.item {
            total += 1;
            let row = by.get(s.code).filter(|r| !r.body.trim().is_empty());
            it.suggestion = sug.get(s.code).cloned().unwrap_or_default();
            it.status = if row.is_some() {
                n_saved += 1;
                "saved"
            } else if it.suggestion.is_empty() {
                "empty"
            } else {
                "suggested"
            };
            if let Some(r) = row {
                it.text.clone_from(&r.body);
                it.updated_by.clone_from(&r.updated_by);
                it.updated_at.clone_from(&r.updated_at);
            }
        }
        items.push(it);
    }
    let mut warnings = Vec::new();
    if Some(to)
        == year_start
            .replace_year(year_start.year() + 1)
            .ok()
            .and_then(Date::previous_day)
    {
        warnings.push(
            "Kỳ này kết thúc đúng cuối năm tài chính: báo cáo tài chính năm dùng thuyết minh B 09-DN, không dùng B 09a-DN."
                .to_owned(),
        );
    }
    InterimNotesForm {
        company: crate::notes_text::NoteCompany::from_facts(facts),
        from: format_date(from),
        to: format_date(to),
        year_start: format_date(year_start),
        items,
        saved: n_saved,
        total,
        equity,
        securities: Vec::new(),
        warnings,
        review: crate::review::text(crate::review::NOTES_B09A).to_owned(),
    }
}

async fn equity_table<R: LedgerRead>(
    ledger: &R,
    from: Date,
    to: Date,
    id: &'static str,
    title: &'static str,
    report_to: Date,
) -> Result<NoteTable, AppError> {
    let cur = notes::snapshot(ledger, from, to, report_to).await?;
    let f = notes::build_form(from, to, &cur, &Snap::default(), &[]);
    let t = f
        .tables
        .into_iter()
        .find(|t| t.id == "N13")
        .ok_or_else(|| AppError::internal("thiếu bảng N13 của thuyết minh"))?;
    Ok(NoteTable { id, title, ..t })
}

pub async fn equity_tables<R: LedgerRead>(
    ledger: &R,
    year_start: Date,
    to: Date,
) -> Result<Vec<NoteTable>, AppError> {
    Ok(vec![
        equity_table(
            ledger,
            year_start,
            to,
            "VI.3-nay",
            "Biến động vốn chủ sở hữu lũy kế từ đầu năm đến cuối kỳ (năm nay)",
            to,
        )
        .await?,
        equity_table(
            ledger,
            notes::shift_back(year_start),
            notes::shift_back(to),
            "VI.3-truoc",
            "Biến động vốn chủ sở hữu lũy kế cùng kỳ năm trước",
            to,
        )
        .await?,
    ])
}

pub async fn check_period<R: LedgerRead>(
    ledger: &R,
    from: Date,
    to: Date,
) -> Result<Date, AppError> {
    let year_start = crate::statements::fiscal_year_start(ledger, to).await?;
    if from > to || from < year_start {
        return Err(AppError::bad_request(
            "invalid_input",
            format!(
                "Thuyết minh giữa niên độ: kỳ phải nằm trong năm tài chính chứa ngày kết thúc (bắt đầu {}) và ngày bắt đầu không sau ngày kết thúc.",
                format_date(year_start)
            ),
        ));
    }
    Ok(year_start)
}

pub async fn build<R: LedgerRead + NoteSource>(
    ledger: &R,
    actor: &Actor,
    from: Date,
    to: Date,
) -> Result<InterimNotesForm, AppError> {
    let year_start = check_period(ledger, from, to).await?;
    let facts = ledger.note_facts(actor).await?;
    let saved = ledger
        .list_interim_note_texts(actor, &format_date(to))
        .await?;
    let year = vab_domain::period::fiscal_year_code_for(to, facts.fy_start_month.max(1));
    let mut annual = BTreeMap::new();
    for y in [year - 1, year] {
        for r in ledger.list_note_texts(actor, y).await? {
            if !r.body.trim().is_empty() {
                annual.insert(r.section, r.body);
            }
        }
    }
    let equity = equity_tables(ledger, year_start, to).await?;
    let mut form = build_form(from, to, year_start, &facts, &saved, &annual, equity);
    form.securities =
        crate::notes_securities::securities_tables(ledger, year_start, from, to).await?;
    Ok(form)
}
