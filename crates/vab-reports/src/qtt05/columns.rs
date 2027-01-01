use super::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Val {
    Text(String),
    Money(i64),
    Count(i64),
    Flag(bool),
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct Column {
    pub key: &'static str,
    pub code: String,
    pub label: &'static str,
    pub kind: &'static str,
}

pub(super) fn col(
    key: &'static str,
    code: &str,
    label: &'static str,
    kind: &'static str,
) -> Column {
    Column {
        key,
        code: code.to_owned(),
        label,
        kind,
    }
}

#[derive(Clone, Debug, Default, Serialize, utoipa::ToSchema)]
pub struct Row1 {
    pub key: String,
    pub added: bool,
    pub stt: u32,
    pub employee_id: i64,
    pub code: String,
    pub name: String,
    pub tax_code: String,
    pub id_number: String,
    pub authorized: bool,
    pub eligible: bool,
    pub months: u32,
    pub own_months: u32,
    pub confirmed: bool,
    pub income: i64,
    pub dta_exempt: i64,
    pub oil_exempt: i64,
    pub dependents: u32,
    pub deduction: i64,
    pub charity: i64,
    pub insurance: i64,
    pub pension: i64,
    pub taxable: i64,
    pub withheld: i64,
    pub tax_due: i64,
    pub overpaid: i64,
    pub payable: i64,
    pub small_exempt: bool,
}

#[derive(Clone, Debug, Default, Serialize, utoipa::ToSchema)]
pub struct Row2 {
    pub key: String,
    pub added: bool,
    pub stt: u32,
    pub employee_id: i64,
    pub code: String,
    pub name: String,
    pub tax_code: String,
    pub id_number: String,
    pub nonresident: bool,
    pub months: u32,
    pub income: i64,
    pub withheld: i64,
}

#[derive(Clone, Debug, Default, Serialize, utoipa::ToSchema)]
pub struct Row3 {
    pub key: String,
    pub added: bool,
    pub stt: u32,
    pub employee_code: String,
    pub employee_name: String,
    pub employee_tax_code: String,
    pub name: String,
    pub birth_date: String,
    pub tax_code: String,
    pub id_type: String,
    pub id_number: String,
    pub relation: String,
    pub from_month: String,
    pub to_month: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct Appendix<T> {
    pub form: &'static str,
    pub title: &'static str,
    pub columns: Vec<Column>,
    pub rows: Vec<T>,
    pub removed: Vec<T>,
    pub original: BTreeMap<String, BTreeMap<String, String>>,
    pub totals: BTreeMap<&'static str, i64>,
}

pub(super) fn totals_of(cols: &[Column], rows: &[Vec<Val>]) -> BTreeMap<&'static str, i64> {
    let mut out = BTreeMap::new();
    for (i, c) in cols.iter().enumerate() {
        if matches!(c.kind, "money" | "count") && c.key != "stt" {
            let sum = rows
                .iter()
                .map(|r| match r[i] {
                    Val::Money(v) | Val::Count(v) => v,
                    _ => 0,
                })
                .sum();
            out.insert(c.key, sum);
        }
    }
    out
}

impl Row1 {
    pub fn settles(&self) -> bool {
        self.authorized && self.eligible
    }

    pub fn values(&self) -> Vec<Val> {
        vec![
            Val::Count(i64::from(self.stt)),
            Val::Text(self.name.clone()),
            Val::Text(self.tax_code.clone()),
            Val::Text(self.id_number.clone()),
            Val::Flag(self.authorized),
            Val::Money(self.income),
            Val::Money(self.dta_exempt),
            Val::Money(self.oil_exempt),
            Val::Count(i64::from(self.dependents)),
            Val::Money(self.deduction),
            Val::Money(self.charity),
            Val::Money(self.insurance),
            Val::Money(self.pension),
            Val::Money(self.taxable),
            Val::Money(self.withheld),
            Val::Money(self.tax_due),
            Val::Money(self.overpaid),
            Val::Money(self.payable),
            Val::Flag(self.small_exempt),
        ]
    }
}

impl Row2 {
    pub fn values(&self) -> Vec<Val> {
        vec![
            Val::Count(i64::from(self.stt)),
            Val::Text(self.name.clone()),
            Val::Text(self.tax_code.clone()),
            Val::Text(self.id_number.clone()),
            Val::Flag(self.nonresident),
            Val::Money(self.income),
            Val::Money(self.withheld),
        ]
    }
}

impl Row3 {
    pub fn values(&self) -> Vec<Val> {
        vec![
            Val::Count(i64::from(self.stt)),
            Val::Text(self.employee_name.clone()),
            Val::Text(self.employee_tax_code.clone()),
            Val::Text(self.name.clone()),
            Val::Text(self.birth_date.clone()),
            Val::Text(self.tax_code.clone()),
            Val::Text(id_type_label(&self.id_type).to_owned()),
            Val::Text(self.id_number.clone()),
            Val::Text(self.relation.clone()),
            Val::Text(self.from_month.clone()),
            Val::Text(self.to_month.clone()),
        ]
    }
}

pub fn id_type_label(t: &str) -> &'static str {
    match t {
        "cccd" => "Căn cước công dân / số định danh cá nhân",
        "passport" => "Hộ chiếu",
        "birth_cert" => "Giấy khai sinh",
        _ => "",
    }
}

pub(super) fn cols1(v: Version) -> Vec<Column> {
    let c = |old: &'static str, new: &'static str| -> &'static str {
        match v {
            Version::Tt80 => old,
            Version::Tt89 => new,
        }
    };
    vec![
        col("stt", "06", "STT", "count"),
        col("name", "07", "Họ và tên", "text"),
        col("tax_code", "08", "Mã số thuế", "text"),
        col(
            "id_number",
            "09",
            "Số định danh cá nhân / hộ chiếu (khi chưa có MST)",
            "text",
        ),
        col(
            "authorized",
            "10",
            "Cá nhân ủy quyền quyết toán thay",
            "flag",
        ),
        col("income", "12", "Tổng thu nhập chịu thuế", "money"),
        col(
            "dta_exempt",
            c("14", "13"),
            "Trong đó: thu nhập chịu thuế được miễn theo Hiệp định",
            "money",
        ),
        col(
            "oil_exempt",
            c("15", "14"),
            "Trong đó: thu nhập chịu thuế được miễn theo Hợp đồng dầu khí",
            "money",
        ),
        col(
            "dependents",
            c("16", "15"),
            "Số người phụ thuộc tính giảm trừ",
            "count",
        ),
        col(
            "deduction",
            c("17", "16"),
            "Tổng số tiền giảm trừ gia cảnh",
            "money",
        ),
        col(
            "charity",
            c("18", "17"),
            "Từ thiện, nhân đạo, khuyến học",
            "money",
        ),
        col("insurance", c("19", "18"), "Bảo hiểm được trừ", "money"),
        col(
            "pension",
            c("20", "19"),
            "Quỹ hưu trí tự nguyện được trừ",
            "money",
        ),
        col("taxable", c("21", "20"), "Thu nhập tính thuế", "money"),
        col(
            "withheld",
            c("22", "21"),
            "Tổng số thuế thu nhập cá nhân đã khấu trừ",
            "money",
        ),
        col(
            "tax_due",
            c("24", "22"),
            "Tổng số thuế phải nộp (kết quả quyết toán)",
            "money",
        ),
        col("overpaid", c("25", "23"), "Số thuế đã nộp thừa", "money"),
        col("payable", c("26", "24"), "Số thuế còn phải nộp", "money"),
        col(
            "small_exempt",
            c("27", "25"),
            "Được miễn do số thuế còn phải nộp từ 50.000 đồng trở xuống",
            "flag",
        ),
    ]
}

pub(super) fn cols2(v: Version) -> Vec<Column> {
    let c = |code: &'static str| -> &'static str {
        match v {
            Version::Tt80 => code,
            Version::Tt89 => "",
        }
    };
    vec![
        col("stt", c("06"), "STT", "count"),
        col("name", c("07"), "Họ và tên", "text"),
        col("tax_code", c("08"), "Mã số thuế", "text"),
        col(
            "id_number",
            c("09"),
            "Số định danh cá nhân / hộ chiếu (khi chưa có MST)",
            "text",
        ),
        col("nonresident", c("10"), "Cá nhân không cư trú", "flag"),
        col("income", c("11"), "Tổng thu nhập chịu thuế", "money"),
        col(
            "withheld",
            c("15"),
            "Tổng số thuế thu nhập cá nhân đã khấu trừ",
            "money",
        ),
    ]
}

pub(super) fn cols3() -> Vec<Column> {
    vec![
        col("stt", "06", "STT", "count"),
        col(
            "employee_name",
            "07",
            "Họ tên người nộp thuế (người lao động)",
            "text",
        ),
        col(
            "employee_tax_code",
            "08",
            "Mã số thuế của người lao động",
            "text",
        ),
        col("name", "09", "Họ và tên người phụ thuộc", "text"),
        col("birth_date", "10", "Ngày sinh", "text"),
        col("tax_code", "11", "Mã số thuế của người phụ thuộc", "text"),
        col("id_type", "12", "Loại giấy tờ", "text"),
        col("id_number", "13", "Số giấy tờ", "text"),
        col("relation", "14", "Quan hệ với người nộp thuế", "text"),
        col(
            "from_month",
            "15",
            "Thời gian tính giảm trừ: từ tháng",
            "text",
        ),
        col(
            "to_month",
            "16",
            "Thời gian tính giảm trừ: đến tháng",
            "text",
        ),
    ]
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct QttForm {
    pub year: i32,
    pub version: &'static str,
    pub form: &'static str,
    pub form_name: &'static str,
    pub law: &'static str,
    pub deadline: String,
    pub rows: Vec<Row>,
    pub base: BTreeMap<String, i64>,
    pub appendix1: Appendix<Row1>,
    pub appendix2: Appendix<Row2>,
    pub appendix3: Appendix<Row3>,
    pub warnings: Vec<String>,
    pub review: String,
    pub responsibility: &'static str,
}

impl QttForm {
    pub fn amount(&self, code: &str) -> Option<i64> {
        self.rows
            .iter()
            .filter_map(|r| r.cell.as_ref())
            .find(|c| c.code == code)
            .map(|c| c.amount)
    }
}
