use super::*;

pub const SHEET1: &str = "05-1";
pub const SHEET2: &str = "05-2";
pub const SHEET3: &str = "05-3";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    pub sheet: String,
    pub row_key: String,
    pub code: String,
    pub op: EditOp,
    pub value: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditOp {
    Set,
    Add,
    Remove,
}

impl EditOp {
    pub fn parse(s: &str) -> Option<EditOp> {
        Some(match s {
            "set" => EditOp::Set,
            "add" => EditOp::Add,
            "remove" => EditOp::Remove,
            _ => return None,
        })
    }
}

impl Edit {
    pub fn from_override(o: &vab_app::taxreturn::TaxOverride) -> Option<Edit> {
        Some(Edit {
            sheet: o.sheet.clone(),
            row_key: o.row_key.clone(),
            code: o.code.clone(),
            op: EditOp::parse(&o.op)?,
            value: o.value.clone(),
        })
    }

    pub fn cell(code: &str, amount: i64) -> Edit {
        Edit {
            sheet: String::new(),
            row_key: String::new(),
            code: code.to_owned(),
            op: EditOp::Set,
            value: amount.to_string(),
        }
    }
}

fn amount(what: &str, raw: &str) -> Result<i64, AppError> {
    raw.trim()
        .parse()
        .map_err(|_| bad(format!("{what}: số không hợp lệ ({raw}).")))
}

fn count(what: &str, raw: &str) -> Result<u32, AppError> {
    raw.trim()
        .parse()
        .map_err(|_| bad(format!("{what}: số không hợp lệ ({raw}).")))
}

fn flag(what: &str, raw: &str) -> Result<bool, AppError> {
    match raw.trim() {
        "1" | "true" => Ok(true),
        "0" | "false" | "" => Ok(false),
        _ => Err(bad(format!("{what}: chỉ nhận có hoặc không ({raw})."))),
    }
}

pub(super) trait EditRow: Clone {
    fn key(&self) -> &str;
    fn blank(key: &str) -> Self;
    fn set(&mut self, col: &str, what: &str, raw: &str) -> Result<bool, AppError>;
    fn cells(&self) -> Vec<Val>;
}

impl EditRow for Row1 {
    fn key(&self) -> &str {
        &self.key
    }
    fn blank(key: &str) -> Self {
        Row1 {
            key: key.to_owned(),
            added: true,
            authorized: true,
            ..Row1::default()
        }
    }
    fn set(&mut self, col: &str, what: &str, raw: &str) -> Result<bool, AppError> {
        match col {
            "name" => self.name = raw.to_owned(),
            "tax_code" => self.tax_code = raw.to_owned(),
            "id_number" => self.id_number = raw.to_owned(),
            "authorized" => self.authorized = flag(what, raw)?,
            "income" => self.income = amount(what, raw)?,
            "dta_exempt" => self.dta_exempt = amount(what, raw)?,
            "oil_exempt" => self.oil_exempt = amount(what, raw)?,
            "dependents" => self.dependents = count(what, raw)?,
            "deduction" => self.deduction = amount(what, raw)?,
            "charity" => self.charity = amount(what, raw)?,
            "insurance" => self.insurance = amount(what, raw)?,
            "pension" => self.pension = amount(what, raw)?,
            "taxable" => self.taxable = amount(what, raw)?,
            "withheld" => self.withheld = amount(what, raw)?,
            "tax_due" => self.tax_due = amount(what, raw)?,
            "overpaid" => self.overpaid = amount(what, raw)?,
            "payable" => self.payable = amount(what, raw)?,
            "small_exempt" => self.small_exempt = flag(what, raw)?,
            _ => return Ok(false),
        }
        Ok(true)
    }
    fn cells(&self) -> Vec<Val> {
        self.values()
    }
}

impl EditRow for Row2 {
    fn key(&self) -> &str {
        &self.key
    }
    fn blank(key: &str) -> Self {
        Row2 {
            key: key.to_owned(),
            added: true,
            ..Row2::default()
        }
    }
    fn set(&mut self, col: &str, what: &str, raw: &str) -> Result<bool, AppError> {
        match col {
            "name" => self.name = raw.to_owned(),
            "tax_code" => self.tax_code = raw.to_owned(),
            "id_number" => self.id_number = raw.to_owned(),
            "nonresident" => self.nonresident = flag(what, raw)?,
            "income" => self.income = amount(what, raw)?,
            "withheld" => self.withheld = amount(what, raw)?,
            _ => return Ok(false),
        }
        Ok(true)
    }
    fn cells(&self) -> Vec<Val> {
        self.values()
    }
}

impl EditRow for Row3 {
    fn key(&self) -> &str {
        &self.key
    }
    fn blank(key: &str) -> Self {
        Row3 {
            key: key.to_owned(),
            added: true,
            ..Row3::default()
        }
    }
    fn set(&mut self, col: &str, _what: &str, raw: &str) -> Result<bool, AppError> {
        let slot = match col {
            "employee_name" => &mut self.employee_name,
            "employee_tax_code" => &mut self.employee_tax_code,
            "name" => &mut self.name,
            "birth_date" => &mut self.birth_date,
            "tax_code" => &mut self.tax_code,
            "id_type" => &mut self.id_type,
            "id_number" => &mut self.id_number,
            "relation" => &mut self.relation,
            "from_month" => &mut self.from_month,
            "to_month" => &mut self.to_month,
            _ => return Ok(false),
        };
        raw.clone_into(slot);
        Ok(true)
    }
    fn cells(&self) -> Vec<Val> {
        self.values()
    }
}

pub(super) struct Edited<T> {
    pub rows: Vec<T>,
    pub removed: Vec<T>,
    pub touched: BTreeMap<String, BTreeSet<String>>,
}

pub(super) fn edit_rows<T: EditRow>(
    base: &[T],
    sheet: &str,
    edits: &[Edit],
    stale: &mut Vec<String>,
) -> Result<Edited<T>, AppError> {
    let mut out = Edited {
        rows: base.to_vec(),
        removed: Vec::new(),
        touched: BTreeMap::new(),
    };
    let mine = || edits.iter().filter(|e| e.sheet == sheet);
    for e in mine().filter(|e| e.op == EditOp::Add) {
        if !e.row_key.is_empty() && !out.rows.iter().any(|r| r.key() == e.row_key) {
            out.rows.push(T::blank(&e.row_key));
        }
    }
    for e in mine().filter(|e| e.op != EditOp::Remove && !e.code.is_empty()) {
        let what = format!("Bảng kê {sheet}, cột {}", e.code);
        let known = match out.rows.iter_mut().find(|r| r.key() == e.row_key) {
            Some(r) => r.set(&e.code, &what, &e.value)?,
            None => false,
        };
        if known {
            out.touched
                .entry(e.row_key.clone())
                .or_default()
                .insert(e.code.clone());
        } else {
            stale.push(format!("{sheet} cột {}", e.code));
        }
    }
    for e in mine().filter(|e| e.op == EditOp::Remove) {
        match out.rows.iter().position(|r| r.key() == e.row_key) {
            Some(i) => out.removed.push(out.rows.remove(i)),
            None => stale.push(format!("{sheet} dòng đã bỏ")),
        }
    }
    Ok(out)
}

pub(super) fn originals<T: EditRow>(
    cols: &[Column],
    base: &[T],
    used: &[T],
) -> BTreeMap<String, BTreeMap<String, String>> {
    let mut out: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    for b in base {
        let Some(u) = used.iter().find(|u| u.key() == b.key()) else {
            continue;
        };
        for ((c, old), new) in cols.iter().zip(b.cells()).zip(u.cells()) {
            if old != new && c.key != "stt" {
                out.entry(b.key().to_owned()).or_default().insert(
                    c.key.to_owned(),
                    match old {
                        Val::Text(t) => t,
                        Val::Money(v) | Val::Count(v) => v.to_string(),
                        Val::Flag(f) => i64::from(f).to_string(),
                    },
                );
            }
        }
    }
    out
}

pub(super) fn derive(r: &mut Row1, touched: Option<&BTreeSet<String>>, brackets: &[Bracket]) {
    let kept = |c: &str| touched.is_some_and(|t| t.contains(c));
    r.eligible = !personal_tax_code(&r.tax_code, &r.id_number).is_empty();
    if !kept("taxable") {
        r.taxable = (r.income
            - r.dta_exempt
            - r.oil_exempt
            - r.deduction
            - r.charity
            - r.insurance
            - r.pension)
            .max(0);
    }
    let settles = r.settles();
    if !kept("tax_due") {
        r.tax_due = if settles {
            progressive_year(r.taxable, brackets)
        } else {
            0
        };
    }
    let balance = if settles { r.tax_due - r.withheld } else { 0 };
    if !kept("overpaid") {
        r.overpaid = (-balance).max(0);
    }
    if !kept("payable") {
        r.payable = balance.max(0);
    }
    if !kept("small_exempt") {
        r.small_exempt = r.payable > 0 && r.payable <= SMALL_TAX;
    }
}
