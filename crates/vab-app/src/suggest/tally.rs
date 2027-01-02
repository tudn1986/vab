use super::*;

pub(super) const L_ONE: &str = "thong_nhat";
pub(super) const L_PICK: &str = "can_chon";
pub(super) const L_REF: &str = "tham_khao";
pub(super) const ASSET_LIKE: &[&str] = &["153", "242", "211", "213", "241"];

pub(super) struct Prep<'a> {
    pub(super) p: &'a PastLine,
    pub(super) key: NameKey,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Hit {
    Code,
    Name,
    Near,
    Branch,
    Other,
}

pub(super) type Get = fn(&PastLine) -> Option<&str>;

pub(super) fn dim(o: &Option<String>) -> Option<&str> {
    o.as_deref()
}
pub(super) fn g_item(p: &PastLine) -> Option<&str> {
    if p.merged { None } else { dim(&p.item) }
}
pub(super) fn g_mode(p: &PastLine) -> Option<&str> {
    if p.merged { None } else { dim(&p.mode) }
}
pub(super) fn g_wh(p: &PastLine) -> Option<&str> {
    if p.merged { None } else { dim(&p.warehouse) }
}
pub(super) fn g_acc(p: &PastLine) -> Option<&str> {
    if is_stock(p) { None } else { dim(&p.account) }
}
pub(super) fn g_dep(p: &PastLine) -> Option<&str> {
    dim(&p.department)
}
pub(super) fn g_exp(p: &PastLine) -> Option<&str> {
    dim(&p.expense_item)
}
pub(super) fn is_stock(p: &PastLine) -> bool {
    matches!(p.mode.as_deref(), Some("stock" | "transit"))
}

pub(super) fn lookup(cat: &Catalog, field: &str, v: &str) -> (String, bool) {
    let pick = |x: Option<&(String, bool)>| x.cloned().unwrap_or_default();
    match field {
        "item" => match (v, cat.items.get(v)) {
            ("", _) => ("Không có mã hàng".into(), true),
            (_, Some(i)) => (i.name.clone(), i.active),
            _ => (String::new(), false),
        },
        "mode" => (
            match v {
                "none" => "Không qua kho, không mã hàng",
                "direct" => "Dùng ngay, không qua kho",
                "transit" => "Hàng đi đường",
                _ => "Nhập kho",
            }
            .into(),
            true,
        ),
        "warehouse" => pick(cat.warehouses.get(v)),
        "account" => pick(cat.accounts.get(v)),
        k => pick(cat.dims.get(&(k.to_owned(), v.to_owned()))),
    }
}

pub(super) struct Tally<'a> {
    pub(super) value: String,
    pub(super) ids: BTreeSet<&'a str>,
    pub(super) last: &'a str,
    pub(super) ev: Vec<&'a PastLine>,
}

pub(super) struct Count<'a> {
    pub(super) values: Vec<Tally<'a>>,
    pub(super) total: usize,
    pub(super) blank: usize,
    pub(super) dead: Vec<String>,
    pub(super) recent: Vec<(&'a str, &'a str, String)>,
    pub(super) edited_recent: bool,
}

pub(super) fn count<'a>(
    cat: &Catalog,
    field: &str,
    set: &[&'a PastLine],
    get: Get,
    blank_is_value: bool,
) -> Count<'a> {
    let mut vals: Vec<Tally<'a>> = Vec::new();
    let mut all: BTreeSet<&str> = BTreeSet::new();
    let mut blanks: BTreeSet<&str> = BTreeSet::new();
    let mut dead: BTreeSet<String> = BTreeSet::new();
    let mut recent: Vec<(&'a str, &'a str, String)> = Vec::new();
    let mut edits: Vec<&'a str> = Vec::new();
    for &p in set {
        let Some(v) = get(p) else { continue };
        if p.unseen.contains(field) {
            continue;
        }
        all.insert(&p.voucher_id);
        if p.edited.contains(field) {
            edits.push(&p.date);
        }
        if v.is_empty() && !blank_is_value {
            blanks.insert(&p.voucher_id);
            continue;
        }
        if !lookup(cat, field, v).1 {
            dead.insert(v.to_owned());
            continue;
        }
        recent.push((&p.date, &p.voucher_id, v.to_owned()));
        match vals.iter_mut().find(|t| t.value == v) {
            Some(t) => {
                t.ids.insert(&p.voucher_id);
                t.last = t.last.max(&p.date);
                t.ev.push(p);
            }
            None => vals.push(Tally {
                value: v.to_owned(),
                ids: BTreeSet::from([p.voucher_id.as_str()]),
                last: &p.date,
                ev: vec![p],
            }),
        }
    }
    vals.sort_by(|a, b| {
        b.ids
            .len()
            .cmp(&a.ids.len())
            .then(b.last.cmp(a.last))
            .then(a.value.cmp(&b.value))
    });
    recent.sort_by(|a, b| b.0.cmp(a.0).then(b.1.cmp(a.1)));
    recent.dedup_by(|a, b| a.1 == b.1 && a.2 == b.2);
    let last_edit = edits.iter().max().copied().unwrap_or("");
    let edited_recent = !last_edit.is_empty()
        && recent
            .iter()
            .filter(|r| r.0 > last_edit)
            .map(|r| r.1)
            .collect::<BTreeSet<_>>()
            .len()
            < MIN_VOUCHERS;
    Count {
        values: vals,
        total: all.len(),
        blank: blanks.len(),
        dead: dead.into_iter().collect(),
        recent,
        edited_recent,
    }
}

pub(super) fn evidence(ev: &[&PastLine]) -> (Vec<SuggestEvidence>, usize) {
    let mut v: Vec<&&PastLine> = ev.iter().collect();
    v.sort_by(|a, b| {
        b.date
            .cmp(&a.date)
            .then(b.voucher_no.cmp(&a.voucher_no))
            .then(a.line_no.cmp(&b.line_no))
    });
    let hidden: BTreeSet<&str> = v
        .iter()
        .filter(|p| !p.visible)
        .map(|p| p.voucher_id.as_str())
        .collect();
    let mut seen = BTreeSet::new();
    let out = v
        .into_iter()
        .filter(|p| p.visible && seen.insert(p.voucher_id.as_str()))
        .take(12)
        .map(|p| SuggestEvidence {
            voucher_id: p.voucher_id.clone(),
            voucher_no: p.voucher_no.clone(),
            date: p.date.clone(),
            line_no: p.line_no,
            description: p.desc.clone(),
            trade: p.trade,
            invoice_no: if p.portal {
                p.invoice_no.clone()
            } else {
                String::new()
            },
        })
        .collect();
    (out, hidden.len())
}

pub(super) fn say(basis: &str, n: usize, total: usize, ev: &[&PastLine]) -> String {
    let c = format!("{n}/{total} phiếu");
    match basis {
        "same_code" => format!("Cùng mã hàng của bên bán, {c}"),
        "same_name" => format!("Cùng tên hàng, dịch vụ, {c}"),
        "similar" => format!(
            "Tên gần giống: {}, {c}",
            ev.first().map(|p| p.shown_name()).unwrap_or("")
        ),
        "habit" => format!("Thói quen với nhà cung cấp này, {c}"),
        "branch" => format!("Đơn vị cùng 10 số đầu mã số thuế từng ghi, chỉ tham khảo, {c}"),
        "other" => format!(
            "Nhà cung cấp khác từng ghi, chỉ tham khảo{}, {c}",
            ev.iter()
                .find(|p| p.visible)
                .map(|p| format!(" ({})", p.seller_label))
                .unwrap_or_default()
        ),
        "item" => format!("Theo các lần mua cùng mã hàng, {c}"),
        _ => c,
    }
}

pub(super) fn options(cat: &Catalog, field: &str, c: &Count, basis: &str) -> Vec<SuggestOption> {
    c.values
        .iter()
        .take(6)
        .map(|t| {
            let (evidence, hidden) = evidence(&t.ev);
            let b = if basis == "strong" {
                "same_name"
            } else {
                basis
            };
            SuggestOption {
                name: lookup(cat, field, &t.value).0,
                value: t.value.clone(),
                basis: b.into(),
                count: t.ids.len(),
                total: c.total,
                last_date: t.last.to_owned(),
                why: say(b, t.ids.len(), c.total, &t.ev),
                evidence,
                hidden,
            }
        })
        .collect()
}

pub(super) fn changed(c: &Count, ev: &[&PastLine]) -> Option<String> {
    let r = &c.recent;
    if c.values.len() < 2 || r.len() < 3 || r[0].1 == r[1].1 || r[0].2 != r[1].2 || r[2].2 == r[0].2
    {
        return None;
    }
    let v = &r[0].2;
    let first = r.iter().take_while(|x| x.2 == *v).last()?;
    let p = ev.iter().find(|p| p.voucher_id == first.1)?;
    Some(if p.visible {
        format!(
            "Đã đổi cách ghi từ phiếu {} ngày {}.",
            p.voucher_no,
            vn_date(&p.date)
        )
    } else {
        format!("Đã đổi cách ghi từ ngày {}.", vn_date(&p.date))
    })
}

pub(super) fn vn_date(d: &str) -> String {
    match d.split('-').collect::<Vec<_>>().as_slice() {
        [y, m, d] => format!("{d}/{m}/{y}"),
        _ => d.to_owned(),
    }
}

pub(super) fn strong_field(
    cat: &Catalog,
    field: &str,
    set: &[&PastLine],
    hits: &BTreeSet<*const PastLine>,
    get: Get,
) -> Option<SuggestField> {
    let blank_is_value = field == "item";
    let c = count(cat, field, set, get, blank_is_value);
    let mut f = SuggestField {
        field: field.into(),
        ..Default::default()
    };
    if c.values.is_empty() {
        if c.dead.is_empty() {
            return None;
        }
        f.label = L_REF.into();
        f.note = format!(
            "Các lần trước ghi {}, nay đã ngừng theo dõi hoặc đã mở chi tiết.",
            c.dead.join(", ")
        );
        return Some(f);
    }
    f.options = options(cat, field, &c, "strong");
    for (o, t) in f.options.iter_mut().zip(&c.values) {
        if t.ev
            .iter()
            .any(|p| hits.contains(&std::ptr::from_ref::<PastLine>(p)))
        {
            o.basis = "same_code".into();
            o.why = say("same_code", o.count, o.total, &[]);
        }
    }
    let mut notes = Vec::new();
    if !c.dead.is_empty() {
        notes.push(format!(
            "Có phiếu ghi {}, nay đã ngừng theo dõi hoặc đã mở chi tiết.",
            c.dead.join(", ")
        ));
    }
    if c.values.len() > 1 {
        f.label = L_PICK.into();
        notes.extend(changed(&c, set));
    } else if c.values[0].ids.len() < MIN_VOUCHERS {
        f.label = L_REF.into();
        notes.push(format!("Mới có {} phiếu.", c.values[0].ids.len()));
    } else if c.blank > 0 || !c.dead.is_empty() {
        f.label = L_REF.into();
        if c.blank > 0 {
            notes.push(format!("{} phiếu để trống ô này.", c.blank));
        }
    } else if c.edited_recent {
        f.label = L_PICK.into();
        notes.push("Lần gần đây kế toán đã sửa ô này sau khi VAB điền.".into());
    } else {
        f.label = L_ONE.into();
    }
    f.note = notes.join(" ");
    Some(f)
}

pub(super) fn weak_field(
    cat: &Catalog,
    field: &str,
    set: &[&PastLine],
    basis: &str,
    get: Get,
) -> Option<SuggestField> {
    let c = count(cat, field, set, get, false);
    if c.values.is_empty() {
        return None;
    }
    let mut opts = options(cat, field, &c, basis);
    opts.truncate(3);
    let note = if c.total < MIN_VOUCHERS {
        format!("Mới có {} phiếu.", c.total)
    } else {
        String::new()
    };
    Some(SuggestField {
        field: field.into(),
        label: L_REF.into(),
        prefill: false,
        options: opts,
        note,
    })
}

pub(super) fn plain(value: &str, name: String, basis: &str, why: String) -> SuggestOption {
    SuggestOption {
        value: value.into(),
        name,
        basis: basis.into(),
        why,
        ..Default::default()
    }
}

pub(super) fn one(f: &Option<SuggestField>) -> Option<String> {
    f.as_ref()
        .filter(|f| f.label == L_ONE)
        .and_then(|f| f.options.first())
        .map(|o| o.value.clone())
}

pub(super) fn round6(x: f64) -> f64 {
    (x * 1e6).round() / 1e6
}

pub(super) fn show_num(x: f64) -> String {
    let s = format!("{:.6}", round6(x));
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

pub(super) fn show_vn(x: f64) -> String {
    show_num(x).replace('.', ",")
}
