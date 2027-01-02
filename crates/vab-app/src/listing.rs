use crate::AppError;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::cmp::Ordering;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColKind {
    Account,
    Category,
    Amount,
    Date,
    Text,
}

#[derive(Clone, Copy, Debug)]
pub struct ColDef {
    pub key: &'static str,
    pub kind: ColKind,
    pub line: bool,
    pub search: bool,
}

const fn c(key: &'static str, kind: ColKind, line: bool, search: bool) -> ColDef {
    ColDef {
        key,
        kind,
        line,
        search,
    }
}

use ColKind::*;

pub const VOUCHER_COLS: &[ColDef] = &[
    c("posting_date", Date, false, false),
    c("voucher_date", Date, false, false),
    c("voucher_no", Text, false, true),
    c("voucher_type", Category, false, false),
    c("memo", Text, false, true),
    c("status", Category, false, false),
    c("total", Amount, false, true),
    c("object_code", Category, false, true),
    c("object_name", Text, false, true),
    c("object_tax_code", Text, false, true),
    c("currency", Category, false, false),
    c("exchange_rate", Text, false, false),
    c("branch", Category, false, false),
    c("cash_item", Category, false, false),
    c("created_by", Category, false, false),
    c("created_at", Date, false, false),
    c("approved_by", Category, false, false),
    c("posted_by", Category, false, false),
    c("posted_at", Date, false, false),
    c("source", Category, false, false),
    c("debit_account", Account, true, false),
    c("credit_account", Account, true, false),
    c("amount", Amount, true, false),
    c("line_memo", Text, true, true),
    c("debit_object", Category, true, true),
    c("credit_object", Category, true, true),
    c("department", Category, true, false),
    c("expense_item", Category, true, false),
    c("project", Category, true, false),
    c("contract", Category, true, false),
    c("cost_object", Category, true, false),
    c("statistic", Category, true, false),
    c("fc_currency", Category, true, false),
    c("fc_original", Amount, true, false),
    c("fc_rate", Text, true, false),
    c("invoice_form", Text, true, false),
    c("invoice_series", Text, true, true),
    c("invoice_no", Text, true, true),
    c("invoice_date", Date, true, false),
    c("vat_code", Category, true, false),
    c("vat_amount", Amount, true, false),
    c("trade_invoice", Text, false, true),
    c("goods_amount", Amount, false, false),
    c("tax_amount", Amount, false, false),
    c("settlement", Category, false, false),
    c("doc_type", Category, false, false),
    c("buyer", Category, false, true),
    c("unseen_cells", Amount, false, false),
];

const SUM_COLS: &[&str] = &["total", "goods_amount", "tax_amount"];

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct GridCond {
    pub field: String,
    pub op: String,
    #[serde(default)]
    #[schema(value_type = Object)]
    pub value: Value,
}

#[derive(Clone, Debug, Default)]
pub struct GridQuery {
    pub types: Vec<String>,
    pub from: Option<String>,
    pub to: Option<String>,
    pub status: Option<String>,
    pub q: Option<String>,
    pub purpose: Option<String>,
    pub filters: Vec<GridCond>,
    pub sort: Vec<(String, bool)>,
    pub line_grain: bool,
    pub limit: usize,
    pub offset: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct GridTotals {
    pub posted_receipt: i64,
    pub posted_payment: i64,
    pub posted_other: i64,
    pub unposted_receipt: i64,
    pub unposted_payment: i64,
    pub unposted_other: i64,
    pub unposted_count: i64,
    pub cancelled_count: i64,
    pub sums: BTreeMap<String, i64>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct GridPage {
    #[schema(value_type = Vec<Object>)]
    pub rows: Vec<Value>,
    pub total: i64,
    pub vouchers: i64,
    pub lines: i64,
    pub totals: GridTotals,
    pub status_counts: BTreeMap<String, i64>,
}

#[derive(Clone, Debug, Default)]
pub struct GridRec {
    pub head: Map<String, Value>,
    pub lines: Vec<Map<String, Value>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct ViewTemplateView {
    pub id: i64,
    pub screen: String,
    pub name: String,
    pub scope: String,
    pub mine: bool,
    pub owner_name: String,
    pub content: String,
    pub version: i64,
    pub book_form: bool,
    pub updated_by: String,
    pub updated_at: String,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct ViewTemplateInput {
    pub screen: String,
    pub name: String,
    pub scope: String,
    pub content: String,
    #[serde(default)]
    pub book_form: bool,
    #[serde(default)]
    pub version: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct ViewTemplateVersion {
    pub version: i64,
    pub name: String,
    pub content: String,
    pub book_form: bool,
    pub changed_by: String,
    pub changed_at: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ViewDefaultInput {
    pub screen: String,
    pub key: String,
}

pub fn fold(s: &str) -> String {
    s.chars().map(fold_char).collect::<String>()
}

fn fold_char(ch: char) -> char {
    const GROUPS: &[(&str, char)] = &[
        ("àáảãạăằắẳẵặâầấẩẫậÀÁẢÃẠĂẰẮẲẴẶÂẦẤẨẪẬ", 'a'),
        ("èéẻẽẹêềếểễệÈÉẺẼẸÊỀẾỂỄỆ", 'e'),
        ("ìíỉĩịÌÍỈĨỊ", 'i'),
        ("òóỏõọôồốổỗộơờớởỡợÒÓỎÕỌÔỒỐỔỖỘƠỜỚỞỠỢ", 'o'),
        ("ùúủũụưừứửữựÙÚỦŨỤƯỪỨỬỮỰ", 'u'),
        ("ỳýỷỹỵỲÝỶỸỴ", 'y'),
        ("đĐ", 'd'),
    ];
    for (set, to) in GROUPS {
        if set.contains(ch) {
            return *to;
        }
    }
    ch.to_lowercase().next().unwrap_or(ch)
}

fn col(key: &str) -> Result<&'static ColDef, AppError> {
    VOUCHER_COLS.iter().find(|c| c.key == key).ok_or_else(|| {
        AppError::bad_request(
            "invalid_input",
            format!("Cột không có trong danh sách: {key}."),
        )
    })
}

pub fn validate(q: &GridQuery) -> Result<(), AppError> {
    if q.purpose
        .as_deref()
        .is_some_and(|p| !crate::ports::PURPOSES.contains(&p))
    {
        return Err(AppError::bad_request(
            "invalid_input",
            "Loại nghiệp vụ không có trong danh sách.",
        ));
    }
    if q.sort.len() > 3 {
        return Err(AppError::bad_request(
            "invalid_input",
            "Sắp xếp tối đa ba cấp.",
        ));
    }
    for (k, _) in &q.sort {
        col(k)?;
    }
    if q.filters.len() > 20 {
        return Err(AppError::bad_request(
            "invalid_input",
            "Tối đa 20 điều kiện lọc.",
        ));
    }
    for f in &q.filters {
        let d = col(&f.field)?;
        let ok: &[&str] = match d.kind {
            Account => &["prefix", "in", "not_in", "empty", "not_empty"],
            Category => &["in", "not_in", "empty", "not_empty"],
            Amount => &["eq", "gte", "lte", "between", "zero", "nonzero"],
            Date => &["before", "after", "on", "between"],
            Text => &["contains", "not_contains", "starts", "empty", "not_empty"],
        };
        if !ok.contains(&f.op.as_str()) {
            return Err(AppError::bad_request(
                "invalid_input",
                format!("Điều kiện {} không dùng được cho cột {}.", f.op, f.field),
            ));
        }
    }
    Ok(())
}

fn text_of(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(x) => x.to_string(),
    }
}

fn num_of(v: Option<&Value>) -> i64 {
    match v {
        Some(Value::Number(n)) => n.as_i64().unwrap_or(0),
        Some(Value::String(s)) => s.replace(['.', ','], "").trim().parse().unwrap_or(0),
        _ => 0,
    }
}

fn values(v: &Value) -> Vec<String> {
    match v {
        Value::Array(a) => a.iter().map(|x| text_of(Some(x))).collect(),
        Value::Null => Vec::new(),
        x => vec![text_of(Some(x))],
    }
}

fn nums(v: &Value) -> Vec<i64> {
    match v {
        Value::Array(a) => a.iter().map(|x| num_of(Some(x))).collect(),
        x => vec![num_of(Some(x))],
    }
}

fn test(m: &Map<String, Value>, d: &ColDef, f: &GridCond) -> bool {
    let raw = m.get(d.key);
    match d.kind {
        Account => {
            let v = text_of(raw);
            let vs = values(&f.value);
            match f.op.as_str() {
                "prefix" => vs.iter().any(|p| !p.is_empty() && v.starts_with(p.trim())),
                "in" => vs.iter().any(|p| p.trim() == v),
                "not_in" => !vs.iter().any(|p| !p.is_empty() && v.starts_with(p.trim())),
                "empty" => v.is_empty(),
                _ => !v.is_empty(),
            }
        }
        Category => {
            let v = text_of(raw).to_lowercase();
            let vs: Vec<String> = values(&f.value)
                .iter()
                .map(|x| x.trim().to_lowercase())
                .collect();
            match f.op.as_str() {
                "in" => vs.contains(&v),
                "not_in" => !vs.contains(&v),
                "empty" => v.is_empty(),
                _ => !v.is_empty(),
            }
        }
        Amount => {
            let v = num_of(raw);
            let ns = nums(&f.value);
            let a = ns.first().copied().unwrap_or(0);
            match f.op.as_str() {
                "eq" => v == a,
                "gte" => v >= a,
                "lte" => v <= a,
                "between" => v >= a && v <= ns.get(1).copied().unwrap_or(i64::MAX),
                "zero" => v == 0,
                _ => v != 0,
            }
        }
        Date => {
            let v: String = text_of(raw).chars().take(10).collect();
            let vs = values(&f.value);
            let a = vs.first().cloned().unwrap_or_default();
            if v.is_empty() {
                return false;
            }
            match f.op.as_str() {
                "before" => v < a,
                "after" => v > a,
                "on" => v == a,
                _ => v >= a && vs.get(1).is_none_or(|b| b.is_empty() || v <= *b),
            }
        }
        Text => {
            let v = fold(&text_of(raw));
            let a = fold(values(&f.value).first().map(String::as_str).unwrap_or(""));
            match f.op.as_str() {
                "contains" => v.contains(&a),
                "not_contains" => !v.contains(&a),
                "starts" => v.starts_with(&a),
                "empty" => v.trim().is_empty(),
                _ => !v.trim().is_empty(),
            }
        }
    }
}

fn haystack(head: &Map<String, Value>, lines: &[&Map<String, Value>]) -> String {
    let mut s = String::new();
    for d in VOUCHER_COLS.iter().filter(|d| d.search) {
        let maps: Vec<&Map<String, Value>> = if d.line { lines.to_vec() } else { vec![head] };
        for m in maps {
            let t = text_of(m.get(d.key));
            if !t.is_empty() {
                s.push_str(&fold(&t));
                s.push('\u{1}');
            }
        }
    }
    s
}

fn matches_q(hay: &str, q: &str) -> bool {
    let words: Vec<String> = q.split_whitespace().map(fold).collect();
    words.iter().all(|w| {
        if hay.contains(w.as_str()) {
            return true;
        }
        let digits: String = w.chars().filter(|c| *c != '.' && *c != ',').collect();
        !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()) && hay.contains(&digits)
    })
}

fn aggregate(r: &GridRec) -> Map<String, Value> {
    let mut m = r.head.clone();
    for d in VOUCHER_COLS.iter().filter(|d| d.line) {
        if d.kind == Amount {
            let s: i64 = r.lines.iter().map(|l| num_of(l.get(d.key))).sum();
            m.insert(d.key.into(), Value::from(s));
        } else {
            let mut seen: Vec<String> = Vec::new();
            for l in &r.lines {
                let t = text_of(l.get(d.key));
                if !t.is_empty() && !seen.contains(&t) {
                    seen.push(t);
                }
            }
            m.insert(d.key.into(), Value::from(seen.join(", ")));
        }
    }
    m
}

fn cmp_val(a: Option<&Value>, b: Option<&Value>, kind: ColKind) -> Ordering {
    if kind == Amount {
        return num_of(a).cmp(&num_of(b));
    }
    let (x, y) = (text_of(a), text_of(b));
    match (x.is_empty(), y.is_empty()) {
        (true, false) => return Ordering::Greater,
        (false, true) => return Ordering::Less,
        _ => {}
    }
    fold(&x).cmp(&fold(&y)).then_with(|| x.cmp(&y))
}

fn sort_rows(rows: &mut [Map<String, Value>], sort: &[(String, bool)]) {
    let keys: Vec<(&'static ColDef, bool)> = if sort.is_empty() {
        vec![
            (col("posting_date").expect("cột ngày"), false),
            (col("voucher_no").expect("cột số"), false),
        ]
    } else {
        sort.iter()
            .filter_map(|(k, asc)| col(k).ok().map(|d| (d, *asc)))
            .collect()
    };
    rows.sort_by(|a, b| {
        for (d, asc) in &keys {
            let o = cmp_val(a.get(d.key), b.get(d.key), d.kind);
            let o = if *asc { o } else { o.reverse() };
            if o != Ordering::Equal {
                return o;
            }
        }
        text_of(b.get("posting_date"))
            .cmp(&text_of(a.get("posting_date")))
            .then_with(|| text_of(b.get("voucher_no")).cmp(&text_of(a.get("voucher_no"))))
            .then_with(|| num_of(a.get("line_no")).cmp(&num_of(b.get("line_no"))))
    });
}

fn is_void(head: &Map<String, Value>) -> bool {
    text_of(head.get("status")) == "cancelled"
        || head
            .get("reversed")
            .and_then(Value::as_bool)
            .unwrap_or(false)
}

impl GridTotals {
    fn add(&mut self, status: &str, voucher_type: &str, void: bool, count: i64, amount: i64) {
        if void {
            self.cancelled_count += count;
            return;
        }
        let posted = status == "posted";
        if !posted {
            self.unposted_count += count;
        }
        let slot = match (posted, voucher_type) {
            (true, "PT" | "BC") => &mut self.posted_receipt,
            (true, "PC" | "BN") => &mut self.posted_payment,
            (true, _) => &mut self.posted_other,
            (false, "PT" | "BC") => &mut self.unposted_receipt,
            (false, "PC" | "BN") => &mut self.unposted_payment,
            (false, _) => &mut self.unposted_other,
        };
        *slot += amount;
    }
}

fn status_of(q: &GridQuery) -> Option<&str> {
    q.status
        .as_deref()
        .filter(|s| !s.is_empty() && *s != "cancelled")
}

fn in_tab(want: Option<&str>, st: &str) -> bool {
    want.is_none_or(|w| w == st || (w == "waiting" && st != "posted" && st != "cancelled"))
}

#[derive(Clone, Debug)]
pub struct GridGroup {
    pub status: String,
    pub voucher_type: String,
    pub reversed: bool,
    pub vouchers: i64,
    pub lines: i64,
    pub total: i64,
}

const PAGE_SORTS: &[&str] = &[
    "posting_date",
    "voucher_date",
    "voucher_no",
    "voucher_type",
    "status",
    "total",
    "created_at",
];

pub fn pageable(q: &GridQuery) -> bool {
    !q.line_grain
        && q.purpose.is_none()
        && q.filters.is_empty()
        && q.q.as_deref().is_none_or(|s| s.trim().is_empty())
        && q.sort.iter().all(|(k, _)| PAGE_SORTS.contains(&k.as_str()))
}

pub fn tab(q: &GridQuery) -> Option<&str> {
    status_of(q)
}

pub fn page(recs: &[GridRec], groups: &[GridGroup], q: &GridQuery) -> GridPage {
    let mut out: Vec<Map<String, Value>> = recs.iter().map(aggregate).collect();
    sort_rows(&mut out, &q.sort);
    let mut p = GridPage {
        rows: out.into_iter().map(Value::Object).collect(),
        total: 0,
        vouchers: 0,
        lines: 0,
        totals: GridTotals::default(),
        status_counts: BTreeMap::new(),
    };
    for g in groups {
        *p.status_counts.entry(g.status.clone()).or_default() += g.vouchers;
        if !in_tab(status_of(q), &g.status) {
            continue;
        }
        p.vouchers += g.vouchers;
        p.lines += g.lines;
        p.totals
            .add(&g.status, &g.voucher_type, g.reversed, g.vouchers, g.total);
        if !g.reversed {
            *p.totals.sums.entry("total".to_owned()).or_default() += g.total;
        }
    }
    p.total = p.vouchers;
    p
}

pub fn run(recs: Vec<GridRec>, q: &GridQuery) -> Result<GridPage, AppError> {
    validate(q)?;
    let conds: Vec<(&'static ColDef, &GridCond)> = q
        .filters
        .iter()
        .map(|f| col(&f.field).map(|d| (d, f)))
        .collect::<Result<_, _>>()?;
    let qtext = q.q.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let status = status_of(q);
    let mut status_counts: BTreeMap<String, i64> = BTreeMap::new();
    let mut totals = GridTotals::default();
    let mut out: Vec<Map<String, Value>> = Vec::new();
    let (mut vouchers, mut lines_n) = (0i64, 0i64);
    for r in &recs {
        if !conds
            .iter()
            .filter(|(d, _)| !d.line)
            .all(|(d, f)| test(&r.head, d, f))
        {
            continue;
        }
        let line_conds: Vec<&(&ColDef, &GridCond)> = conds.iter().filter(|(d, _)| d.line).collect();
        let good: Vec<&Map<String, Value>> = if q.line_grain {
            r.lines
                .iter()
                .filter(|l| line_conds.iter().all(|(d, f)| test(l, d, f)))
                .collect()
        } else if line_conds
            .iter()
            .all(|(d, f)| r.lines.iter().any(|l| test(l, d, f)))
        {
            r.lines.iter().collect()
        } else {
            Vec::new()
        };
        if !line_conds.is_empty() && good.is_empty() {
            continue;
        }
        let good: Vec<&Map<String, Value>> = match qtext {
            None => good,
            Some(t) if q.line_grain => good
                .into_iter()
                .filter(|l| matches_q(&haystack(&r.head, &[l]), t))
                .collect(),
            Some(t) => {
                if matches_q(&haystack(&r.head, &good), t) {
                    good
                } else {
                    continue;
                }
            }
        };
        if q.line_grain && good.is_empty() {
            continue;
        }
        let raw = text_of(r.head.get("status"));
        let st = if raw == "draft"
            && r.head
                .get("unposted")
                .and_then(Value::as_bool)
                .unwrap_or(false)
        {
            "unposted".to_owned()
        } else {
            raw
        };
        *status_counts.entry(st.clone()).or_default() += 1;
        if !in_tab(status, &st) {
            continue;
        }
        vouchers += 1;
        let amount: i64 = if q.line_grain {
            good.iter().map(|l| num_of(l.get("amount"))).sum()
        } else {
            num_of(r.head.get("total"))
        };
        let extra: Vec<(&str, i64)> = SUM_COLS
            .iter()
            .filter(|k| **k != "total" && r.head.contains_key(**k))
            .map(|k| (*k, num_of(r.head.get(*k))))
            .collect();
        let has_total = r.head.contains_key("total").then_some(amount);
        totals.add(
            &st,
            &text_of(r.head.get("voucher_type")),
            is_void(&r.head),
            1,
            amount,
        );
        if !is_void(&r.head) {
            for (k, v) in has_total.map(|a| ("total", a)).into_iter().chain(extra) {
                *totals.sums.entry(k.to_owned()).or_default() += v;
            }
        }
        if q.line_grain {
            for l in good {
                let mut m = r.head.clone();
                for (k, v) in l {
                    m.insert(k.clone(), v.clone());
                }
                out.push(m);
                lines_n += 1;
            }
        } else {
            lines_n += r.lines.len() as i64;
            out.push(aggregate(r));
        }
    }
    sort_rows(&mut out, &q.sort);
    let total = out.len() as i64;
    let limit = q.limit.clamp(1, 5000);
    let rows: Vec<Value> = out
        .into_iter()
        .skip(q.offset)
        .take(limit)
        .map(Value::Object)
        .collect();
    Ok(GridPage {
        rows,
        total,
        vouchers,
        lines: lines_n,
        totals,
        status_counts,
    })
}

pub fn purpose_match(rec: &GridRec, purpose: &str) -> bool {
    let group = |l: &Map<String, Value>, k: &str| {
        l.get(k)
            .and_then(Value::as_str)
            .map(|s| s.chars().take(3).collect::<String>())
            .unwrap_or_default()
    };
    let cash = |s: &str| matches!(s, "111" | "112" | "113");
    let pairs: Vec<(String, String)> = rec
        .lines
        .iter()
        .map(|l| (group(l, "debit_account"), group(l, "credit_account")))
        .collect();
    match purpose {
        "transfer" => !pairs.is_empty() && pairs.iter().all(|(d, c)| cash(d) && cash(c)),
        "customer_receipt" => pairs.iter().any(|(d, c)| cash(d) && c == "131"),
        "supplier_payment" => pairs.iter().any(|(d, c)| d == "331" && cash(c)),
        _ => false,
    }
}

pub fn parse_query(p: &std::collections::HashMap<String, String>) -> Result<GridQuery, AppError> {
    let get = |k: &str| {
        p.get(k)
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
    };
    let types = get("types")
        .map(|s| {
            s.split(',')
                .map(|t| t.trim().to_owned())
                .filter(|t| !t.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let sort = get("sort")
        .map(|s| {
            s.split(',')
                .filter(|x| !x.trim().is_empty())
                .map(|x| {
                    let mut it = x.split(':');
                    let k = it.next().unwrap_or("").trim().to_owned();
                    let asc = it.next().map(str::trim) != Some("desc");
                    (k, asc)
                })
                .collect()
        })
        .unwrap_or_default();
    let filters: Vec<GridCond> = match get("filter") {
        None => Vec::new(),
        Some(s) => serde_json::from_str(&s).map_err(|_| {
            AppError::bad_request(
                "invalid_input",
                "Bộ lọc không đúng dạng (mảng điều kiện JSON).",
            )
        })?,
    };
    let grain = get("grain");
    if grain
        .as_deref()
        .is_some_and(|g| g != "voucher" && g != "line")
    {
        return Err(AppError::bad_request(
            "invalid_input",
            "Cách xem là voucher hoặc line.",
        ));
    }
    let q = GridQuery {
        types,
        from: get("from"),
        to: get("to"),
        status: get("status"),
        q: get("q"),
        purpose: get("purpose"),
        filters,
        sort,
        line_grain: grain.as_deref() == Some("line"),
        limit: get("limit").and_then(|s| s.parse().ok()).unwrap_or(50),
        offset: get("offset").and_then(|s| s.parse().ok()).unwrap_or(0),
    };
    validate(&q)?;
    Ok(q)
}

#[cfg(test)]
mod tests;
