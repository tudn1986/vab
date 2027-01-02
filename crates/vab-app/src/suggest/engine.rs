use super::tally::*;
use super::*;
use std::collections::HashMap;

fn factor(
    n: &NewLine,
    item: &str,
    cat: &Catalog,
    set: &[&PastLine],
) -> Result<Option<SuggestField>, String> {
    let Some(it) = cat.items.get(item) else {
        return Ok(None);
    };
    let (u, base) = (unit_key(&n.unit), unit_key(&it.unit));
    if u.is_empty() || u == base {
        return Ok(None);
    }
    let label = |k: f64| format!("1 {} = {} {}", n.unit.trim(), show_vn(k), it.unit);
    let mk = |k: f64, lab: &str, o: SuggestOption, note: String| {
        Some(SuggestField {
            field: "factor".into(),
            label: lab.into(),
            prefill: false,
            options: vec![SuggestOption {
                value: show_num(k),
                name: label(k),
                ..o
            }],
            note,
        })
    };
    if let Some((_, k)) = it.conversions.iter().find(|(x, _)| unit_key(x) == u) {
        return Ok(mk(
            *k,
            L_ONE,
            plain(
                "",
                String::new(),
                "catalog",
                "Quy đổi đã khai ở mã hàng".into(),
            ),
            String::new(),
        ));
    }
    let mut seen: Vec<(f64, BTreeSet<&str>, Vec<&PastLine>)> = Vec::new();
    for &p in set {
        if p.item.as_deref() != Some(item)
            || p.merged
            || p.split
            || p.qty <= 0.0
            || p.unseen.contains("factor")
        {
            continue;
        }
        let sq = if unit_key(&p.seller_unit) == u && p.seller_qty > 0.0 {
            p.seller_qty
        } else if p.seller_unit.is_empty() && unit_key(&p.unit) == u {
            p.qty
        } else {
            continue;
        };
        let k = round6(p.qty / sq);
        match seen
            .iter_mut()
            .find(|x| (x.0 - k).abs() < 1e-4 * k.max(1.0))
        {
            Some(x) => {
                x.1.insert(&p.voucher_id);
                x.2.push(p);
            }
            None => seen.push((k, BTreeSet::from([p.voucher_id.as_str()]), vec![p])),
        }
    }
    let none = format!(
        "Hóa đơn ghi đơn vị {}, mã hàng {item} tính theo {}: chưa có quy đổi.",
        n.unit.trim(),
        it.unit
    );
    seen.sort_by_key(|x| std::cmp::Reverse(x.1.len()));
    let total = seen
        .iter()
        .flat_map(|x| x.1.iter())
        .collect::<BTreeSet<_>>()
        .len();
    let Some((k, ids, ev)) = seen.first() else {
        return Err(none);
    };
    let (evidence, hidden) = evidence(ev);
    let o = SuggestOption {
        basis: "same_name".into(),
        count: ids.len(),
        total,
        why: format!(
            "Số lượng trên hóa đơn cũ so với số lượng trên phiếu, {}/{total} phiếu",
            ids.len()
        ),
        evidence,
        hidden,
        ..Default::default()
    };
    if seen.len() > 1 {
        return Ok(mk(
            *k,
            L_PICK,
            o,
            "Các lần trước quy đổi theo nhiều tỷ lệ.".into(),
        ));
    }
    Ok(match ids.len() {
        n if n >= MIN_VOUCHERS => mk(*k, L_ONE, o, String::new()),
        2 => mk(*k, L_REF, o, "Mới có 2 phiếu.".into()),
        _ => return Err(none),
    })
}

fn price_of(p: &PastLine, unit: &str) -> Option<f64> {
    if p.merged || p.split || p.foreign {
        return None;
    }
    if p.seller_price > 0.0 && (p.seller_unit.is_empty() || unit_key(&p.seller_unit) == unit) {
        return Some(p.seller_price);
    }
    (p.seller_name.is_empty() && p.unit_price > 0.0 && unit_key(&p.unit) == unit)
        .then_some(p.unit_price)
}

fn hold_reasons(
    i: &Input,
    n: &NewLine,
    strong: &[&PastLine],
    near: &[&PastLine],
    item: Option<&str>,
) -> Vec<String> {
    let mut h = Vec::new();
    let asset = |a: &str| ASSET_LIKE.iter().any(|x| a.starts_with(x));
    let acc: BTreeSet<&str> = strong
        .iter()
        .chain(near)
        .filter_map(|p| p.account.as_deref())
        .filter(|a| asset(a))
        .collect();
    let inv = item
        .and_then(|c| i.catalog.items.get(c))
        .map(|x| x.inventory_account.as_str())
        .filter(|a| asset(a));
    if let Some(a) = acc.iter().next().copied().or(inv) {
        h.push(if a.starts_with("21") {
            format!("Từng ghi TK {a}: xem có phải tài sản cố định không.")
        } else if a.starts_with("241") {
            format!("Từng ghi TK {a}: xem có phải chi phí xây dựng, mua sắm tài sản không.")
        } else {
            format!("Từng ghi TK {a}: xem có phải công cụ dụng cụ, chi phí phân bổ nhiều kỳ không.")
        });
    }
    let floor = i.cfg.asset_floor;
    if !i.foreign && floor > 0 && (n.amount - n.discount >= floor || n.unit_price >= floor as f64) {
        h.push(format!(
            "Tiền từ {} đồng: xem có phải tài sản cố định không.",
            group3(floor)
        ));
    }
    let mut last: Vec<&&PastLine> = strong.iter().collect();
    last.sort_by(|a, b| b.date.cmp(&a.date));
    if let Some(p) = last.iter().find(|p| !p.vat_code.is_empty())
        && !n.vat_code.is_empty()
        && p.vat_code != n.vat_code
    {
        h.push(format!(
            "Thuế suất hóa đơn này {}, lần trước {}.",
            vat_name(&n.vat_code),
            vat_name(&p.vat_code)
        ));
    }
    let u = unit_key(&n.unit);
    if !i.foreign
        && n.unit_price > 0.0
        && let Some((p, old)) = last.iter().find_map(|p| price_of(p, &u).map(|x| (p, x)))
    {
        let d = (n.unit_price - old) * 100.0 / old;
        if d.abs() > f64::from(i.cfg.price_pct) {
            h.push(format!(
                "Đơn giá {} {} phần trăm so với lần trước ({} ngày {}).",
                if d > 0.0 { "tăng" } else { "giảm" },
                show_vn(d.abs().round()),
                group3(old.round() as i64),
                vn_date(&p.date)
            ));
        }
    }
    h
}

fn vat_name(c: &str) -> String {
    match c {
        "KCT" => "không chịu thuế".into(),
        "KKKNT" => "không kê khai".into(),
        x => format!("{x}%"),
    }
}

fn group3(n: i64) -> String {
    let s = n.abs().to_string();
    let mut o = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            o.push('.');
        }
        o.push(c);
    }
    o
}

fn signs(n: &NewLine, key: &NameKey, i: &Input, in_catalog: bool) -> Vec<String> {
    let mut v = Vec::new();
    let u = unit_key(&n.unit);
    if in_catalog {
        v.push("Có trong danh mục: có thể là hàng nhập kho.".to_owned());
    } else if u.is_empty()
        || matches!(
            u.as_str(),
            "thang" | "ky" | "lan" | "goi" | "chuyen" | "dich vu" | "quy" | "nam"
        )
    {
        v.push("Có thể là dịch vụ, không qua kho.".to_owned());
    }
    let goods = i.lines.len() > 1;
    if goods
        && ["vanchuyen", "bocxep", "baohiem", "cuocvan"]
            .iter()
            .any(|w| key.full.contains(w))
    {
        v.push("Xem có tính vào giá trị hàng mua không.".to_owned());
    }
    v
}

fn line(i: &Input, idx: usize, key: &NameKey, prep: &[Prep]) -> SuggestLine {
    let n = &i.lines[idx];
    let cat = i.catalog;
    let mut out = SuggestLine {
        line_no: idx + 1,
        ..Default::default()
    };
    let u = unit_key(&n.unit);
    let mut sets: Vec<(Hit, &PastLine)> = Vec::new();
    let mut reused = false;
    for x in prep {
        let p = x.p;
        let both = !n.code.trim().is_empty() && !p.seller_code.trim().is_empty();
        let code = both && n.code.trim().eq_ignore_ascii_case(p.seller_code.trim());
        let same = key.same(&x.key);
        match p.seller {
            Seller::Same => {
                let pu = unit_key(&p.seller_unit);
                let unit_ok = u.is_empty() || pu.is_empty() || pu == u;
                let agree = same || (!key.spec_clash(&x.key) && key.overlap(&x.key) >= 50);
                if code && agree && unit_ok {
                    sets.push((Hit::Code, p));
                } else if same && !(both && !code) {
                    sets.push((Hit::Name, p));
                } else if key.similar(&x.key, 60) {
                    sets.push((Hit::Near, p));
                } else if code {
                    reused = true;
                }
            }
            Seller::Branch if key.similar(&x.key, 70) => sets.push((Hit::Branch, p)),
            Seller::Other if key.similar(&x.key, 70) => sets.push((Hit::Other, p)),
            _ => {}
        }
    }
    let of = |h: &[Hit]| -> Vec<&PastLine> {
        sets.iter()
            .filter(|s| h.contains(&s.0))
            .map(|s| s.1)
            .collect()
    };
    let strong = of(&[Hit::Code, Hit::Name]);
    let by_code: BTreeSet<*const PastLine> = sets
        .iter()
        .filter(|s| s.0 == Hit::Code)
        .map(|s| std::ptr::from_ref(s.1))
        .collect();
    let near = of(&[Hit::Near]);
    let own: Vec<&PastLine> = prep
        .iter()
        .map(|x| x.p)
        .filter(|p| p.seller == Seller::Same)
        .collect();
    let weak: Vec<(&str, Vec<&PastLine>)> = vec![
        ("similar", near.clone()),
        ("habit", own.clone()),
        ("branch", of(&[Hit::Branch])),
        ("other", of(&[Hit::Other])),
    ];
    let weak_first = |field: &str,
                      get: Get,
                      skip_habit: bool,
                      keep: &dyn Fn(&PastLine) -> bool|
     -> Option<SuggestField> {
        weak.iter()
            .filter(|(b, _)| !(skip_habit && *b == "habit"))
            .find_map(|(b, s)| {
                let s: Vec<&PastLine> = s.iter().copied().filter(|p| keep(p)).collect();
                weak_field(cat, field, &s, b, get)
            })
    };
    let mut fields: Vec<SuggestField> = Vec::new();

    let in_cat = |c: &str| cat.items.get(c).is_some_and(|x| x.active);
    let mut item = strong_field(cat, "item", &strong, &by_code, g_item);
    let service_only = item
        .as_ref()
        .is_some_and(|f| f.options.len() == 1 && f.options[0].value.is_empty());
    let mut listed = None;
    if item.is_none() && strong.iter().all(|p| g_item(p).is_none()) {
        item = weak_field(cat, "item", &near, "similar", g_item);
        if item.is_none() && in_cat(&n.map_item) {
            let o = plain(
                &n.map_item,
                cat.items[&n.map_item].name.clone(),
                "similar",
                "Ghi nhớ cũ của mã hàng này".into(),
            );
            item = Some(SuggestField {
                field: "item".into(),
                label: L_REF.into(),
                options: vec![o],
                ..Default::default()
            });
        }
        if item.is_none() {
            listed = catalog_match(cat, n, key);
            item = listed.clone();
        }
        if item.is_none() {
            item = weak_field(cat, "item", &of(&[Hit::Branch]), "branch", g_item)
                .or_else(|| weak_field(cat, "item", &of(&[Hit::Other]), "other", g_item));
        }
    }
    if service_only {
        item = None;
    }
    let item_now: Option<String> = match &n.given_item {
        Some(v) => Some(v.clone()).filter(|v| !v.is_empty()),
        None => one(&item).filter(|v| !v.is_empty()),
    };
    let item_open = n.given_item.is_none() && item.as_ref().is_some_and(|f| f.label == L_PICK);
    let has_item = |p: &PastLine| {
        item_now
            .as_deref()
            .is_none_or(|c| p.item.as_deref() == Some(c))
    };
    let same_item: Vec<&PastLine> = if item_now.is_some() {
        strong.iter().copied().filter(|p| has_item(p)).collect()
    } else {
        strong.clone()
    };

    let mode = strong_field(cat, "mode", &same_item, &by_code, g_mode);
    let mode_now = n.given_mode.clone().or_else(|| one(&mode)).or_else(|| {
        n.given_item
            .as_ref()
            .filter(|v| !v.is_empty())
            .map(|_| "stock".to_owned())
    });

    let mut unit_hold = String::new();
    let mut fac = None;
    if let Some(c) = item_now.as_deref() {
        let mut set = same_item.clone();
        set.extend(own.iter().copied().filter(|p| p.item.as_deref() == Some(c)));
        set.dedup_by(|a, b| std::ptr::eq(*a, *b));
        match factor(n, c, cat, &set) {
            Ok(f) => {
                if let Some(x) = f.as_ref().filter(|x| x.label != L_ONE) {
                    unit_hold = format!("{} Kiểm quy đổi đơn vị trước khi nhập kho.", x.note)
                        .trim()
                        .to_owned();
                }
                fac = f;
            }
            Err(e) => unit_hold = e,
        }
    }

    let stock_way = matches!(mode_now.as_deref(), Some("stock" | "transit"))
        || (mode_now.is_none() && item_now.is_some());
    let mut wh = None;
    if let Some(c) = item_now.as_deref().filter(|_| stock_way) {
        let set: Vec<&PastLine> = same_item.iter().copied().filter(|p| is_stock(p)).collect();
        wh = strong_field(cat, "warehouse", &set, &by_code, g_wh);
        if wh.is_none() {
            let set: Vec<&PastLine> = own
                .iter()
                .copied()
                .filter(|p| is_stock(p) && p.item.as_deref() == Some(c))
                .collect();
            wh = strong_field(cat, "warehouse", &set, &BTreeSet::new(), g_wh);
            if let Some(f) = wh.as_mut() {
                for o in &mut f.options {
                    o.basis = "item".into();
                    o.why = say("item", o.count, o.total, &[]);
                }
            }
        }
        if wh.is_none() {
            let d = cat.items[c].warehouse.clone();
            if !d.is_empty() && lookup(cat, "warehouse", &d).1 {
                let o = plain(
                    &d,
                    lookup(cat, "warehouse", &d).0,
                    "catalog",
                    "Kho khai ở mã hàng".into(),
                );
                wh = Some(SuggestField {
                    field: "warehouse".into(),
                    label: L_REF.into(),
                    options: vec![o],
                    ..Default::default()
                });
            }
        }
    }

    let mut account = None;
    if !stock_way && !item_open {
        account = strong_field(cat, "account", &same_item, &by_code, g_acc);
        if let Some(f) = account.as_mut() {
            ledger_conflict(cat, f, &same_item);
        }
        if account.is_none() && strong.iter().all(|p| g_acc(p).is_none_or(str::is_empty)) {
            account = weak_field(cat, "account", &near, "similar", g_acc);
            if account.is_none()
                && !n.map_account.is_empty()
                && lookup(cat, "account", &n.map_account).1
            {
                let o = plain(
                    &n.map_account,
                    lookup(cat, "account", &n.map_account).0,
                    "similar",
                    "Ghi nhớ cũ của mã hàng này".into(),
                );
                account = Some(SuggestField {
                    field: "account".into(),
                    label: L_REF.into(),
                    options: vec![o],
                    ..Default::default()
                });
            }
            if account.is_none() {
                account = weak_first("account", g_acc, false, &|_| true);
            }
            if account.is_none() {
                let d = if item_now.is_some() {
                    &cat.default_direct
                } else {
                    &cat.default_service
                };
                if lookup(cat, "account", d).1 {
                    let o = plain(
                        d,
                        lookup(cat, "account", d).0,
                        "default",
                        "TK ngầm định".into(),
                    );
                    account = Some(SuggestField {
                        field: "account".into(),
                        label: L_REF.into(),
                        options: vec![o],
                        ..Default::default()
                    });
                }
            }
        }
    }
    let acc_now = n
        .given_account
        .clone()
        .filter(|a| !a.is_empty())
        .or_else(|| one(&account));

    let with_acc = |s: &[&'_ PastLine]| -> bool {
        s.iter().any(|p| p.account.as_deref() == acc_now.as_deref())
    };
    let dim_field = |field: &str, get: Get| -> Option<SuggestField> {
        let mut set = same_item.clone();
        if let Some(a) = acc_now.as_deref().filter(|_| !stock_way) {
            if with_acc(&set) {
                set.retain(|p| p.account.as_deref() == Some(a));
            } else if n.given_account.is_some() {
                let s: Vec<&PastLine> = own
                    .iter()
                    .copied()
                    .filter(|p| p.account.as_deref() == Some(a))
                    .collect();
                return weak_field(cat, field, &s, "habit", get);
            }
        }
        if let Some(f) = strong_field(cat, field, &set, &by_code, get) {
            return Some(f);
        }
        if !set.is_empty() {
            return None;
        }
        weak_first(field, get, false, &|p| {
            stock_way || acc_now.is_none() || p.account.as_deref() == acc_now.as_deref()
        })
    };
    let dep = dim_field("department", g_dep);
    let exp = dim_field("expense_item", g_exp);

    out.holds = hold_reasons(i, n, &strong, &near, item_now.as_deref());
    if !unit_hold.is_empty() {
        out.notes.push(unit_hold.clone());
    }
    let fill = i.cfg.mode == "fill" && out.holds.is_empty();
    let mut push = |f: Option<SuggestField>, allowed: bool| {
        if let Some(mut f) = f {
            f.prefill = fill && allowed && f.label == L_ONE;
            fields.push(f);
        }
    };
    let wait = !item_open;
    let unit_ok = unit_hold.is_empty();
    push(item, unit_ok && n.given_item.is_none());
    push(mode, wait && unit_ok && n.given_mode.is_none());
    push(fac, unit_ok);
    push(wh, wait && unit_ok);
    push(account, wait && n.given_account.is_none());
    push(dep, wait);
    push(exp, wait);
    for (field, get) in [
        ("project", (|p: &PastLine| dim(&p.project)) as Get),
        ("contract", |p| dim(&p.contract)),
        ("cost_object", |p| dim(&p.cost_object)),
        ("statistic", |p| dim(&p.statistic)),
    ] {
        let latest = strong
            .iter()
            .filter(|p| get(p).is_some_and(|v| !v.is_empty()))
            .max_by(|a, b| a.date.cmp(&b.date));
        if let Some(mut f) = latest.and_then(|p| weak_field(cat, field, &[*p], "same_name", get)) {
            f.note = "Đổi theo từng việc, chỉ tham khảo.".into();
            f.options[0].why = "Phiếu gần nhất cùng hàng, dịch vụ".into();
            fields.push(f);
        }
    }
    if strong.is_empty() {
        out.notes.extend(signs(n, key, i, listed.is_some()));
        if near.is_empty() && fields.is_empty() {
            out.notes.push("Chưa có căn cứ.".into());
        }
    }
    if reused {
        out.notes.push(format!(
            "Mã {} của bên bán từng dùng cho tên hàng khác, không lấy làm căn cứ.",
            n.code.trim()
        ));
    }
    if let Some(p) = strong.iter().max_by(|a, b| a.date.cmp(&b.date))
        && p.non_deductible
    {
        out.notes
            .push("Lần gần nhất ghi thuế không được khấu trừ.".into());
    }
    if strong.iter().any(|p| p.split) {
        out.notes
            .push("Có lần dòng này được tách thành nhiều dòng trên phiếu.".into());
    }
    out.sources = sources(&strong, stock_way);
    out.fields = fields;
    out
}

fn sources(strong: &[&PastLine], stock: bool) -> Vec<String> {
    let ids = |f: &dyn Fn(&PastLine) -> bool| {
        strong
            .iter()
            .filter(|p| f(p))
            .map(|p| p.voucher_id.as_str())
            .collect::<BTreeSet<_>>()
            .len()
    };
    let all = ids(&|_| true);
    if all == 0 {
        return Vec::new();
    }
    let portal = ids(&|p| p.portal);
    let kept = ids(&|p| !p.portal && !p.seller_name.is_empty());
    let mut v = vec![if portal > 0 {
        format!("Cổng: {portal} hóa đơn cũ cùng hàng, dịch vụ đã nối với phiếu.")
    } else if kept > 0 {
        format!("Cổng: chưa mở hóa đơn cũ; {kept} phiếu có lưu tên gốc của bên bán.")
    } else {
        "Cổng: chưa đối chiếu hóa đơn cũ; so theo diễn giải trên phiếu.".to_owned()
    }];
    v.push(format!(
        "Phiếu: {all} phiếu cùng hàng, dịch vụ còn hiệu lực."
    ));
    if !stock {
        let moved: BTreeSet<&str> = strong
            .iter()
            .filter_map(|p| p.moved.as_ref())
            .map(|m| m.account.as_str())
            .collect();
        v.push(if moved.is_empty() {
            "Sổ: chưa thấy bút toán chuyển sang TK khác.".to_owned()
        } else {
            format!(
                "Sổ: có phiếu về sau đã chuyển sang TK {}.",
                moved.into_iter().collect::<Vec<_>>().join(", ")
            )
        });
    }
    v
}

fn ledger_conflict(cat: &Catalog, f: &mut SuggestField, set: &[&PastLine]) {
    let moved: Vec<&&PastLine> = set.iter().filter(|p| p.moved.is_some()).collect();
    let Some(m) = moved
        .iter()
        .max_by(|a, b| a.date.cmp(&b.date))
        .and_then(|p| p.moved.clone())
    else {
        return;
    };
    let n = moved
        .iter()
        .map(|p| p.voucher_id.as_str())
        .collect::<BTreeSet<_>>()
        .len();
    f.label = L_PICK.into();
    let (name, ok) = lookup(cat, "account", &m.account);
    let why = format!(
        "Sổ: {n} phiếu về sau chuyển sang TK {}{}.",
        m.account,
        if m.voucher_no.is_empty() {
            String::new()
        } else {
            format!(" ở {}", m.voucher_no)
        }
    );
    if ok && !f.options.iter().any(|o| o.value == m.account) {
        f.options.push(SuggestOption {
            count: n,
            ..plain(&m.account, name, "ledger", why.clone())
        });
    }
    f.note = format!("{} {why}", f.note).trim().to_owned();
}

fn catalog_match(cat: &Catalog, n: &NewLine, key: &NameKey) -> Option<SuggestField> {
    let mk = |v: Vec<SuggestOption>| {
        (!v.is_empty()).then(|| SuggestField {
            field: "item".into(),
            label: L_REF.into(),
            options: v,
            ..Default::default()
        })
    };
    let exact = "Có trong danh mục, chưa từng mua của nhà cung cấp này";
    let active = || cat.items.iter().filter(|(_, i)| i.active);
    let code = n.code.trim();
    if !code.is_empty()
        && let Some((c, i)) = active().find(|(c, _)| c.eq_ignore_ascii_case(code))
    {
        return mk(vec![plain(c, i.name.clone(), "catalog", exact.into())]);
    }
    let keys: Vec<(&String, &CatItem, NameKey)> = active()
        .map(|(c, i)| (c, i, name_key(&i.name, "")))
        .collect();
    let same: Vec<SuggestOption> = keys
        .iter()
        .filter(|x| x.2.same(key))
        .take(3)
        .map(|(c, i, _)| plain(c, i.name.clone(), "catalog", exact.into()))
        .collect();
    if !same.is_empty() {
        return mk(same);
    }
    let mut near: Vec<(u32, &String, &CatItem)> = keys
        .iter()
        .filter(|x| x.2.similar(key, 70))
        .map(|(c, i, k)| (k.overlap(key), *c, *i))
        .collect();
    near.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(b.1)));
    mk(near
        .into_iter()
        .take(3)
        .map(|(_, c, i)| {
            plain(
                c,
                i.name.clone(),
                "catalog",
                "Tên gần giống trong danh mục hàng".into(),
            )
        })
        .collect())
}

fn habits(i: &Input) -> Vec<SuggestHabit> {
    let mut out = Vec::new();
    let mut add = |field: &str, vals: Vec<(&str, &str)>, name: &dyn Fn(&str) -> String| {
        let ids: BTreeSet<&str> = vals.iter().map(|v| v.0).collect();
        let mut m: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
        for (id, v) in &vals {
            if !v.is_empty() {
                m.entry(v).or_default().insert(id);
            }
        }
        if let Some((v, s)) = m
            .into_iter()
            .max_by(|a, b| a.1.len().cmp(&b.1.len()).then(b.0.cmp(a.0)))
        {
            out.push(SuggestHabit {
                field: field.into(),
                value: v.into(),
                name: name(v),
                count: s.len(),
                total: ids.len(),
            });
        }
    };
    let h = i.heads;
    let own: Vec<&PastLine> = i.past.iter().filter(|p| p.seller == Seller::Same).collect();
    let acc = |v: &str| lookup(i.catalog, "account", v).0;
    let blank = |_: &str| String::new();
    add(
        "doc_type",
        h.iter()
            .map(|x| (x.voucher_id.as_str(), x.doc_type.as_str()))
            .collect(),
        &blank,
    );
    add(
        "settlement",
        h.iter()
            .map(|x| (x.voucher_id.as_str(), x.settlement.as_str()))
            .collect(),
        &blank,
    );
    add(
        "settlement_account",
        h.iter()
            .map(|x| (x.voucher_id.as_str(), x.settlement_account.as_str()))
            .collect(),
        &acc,
    );
    let vat = |x: &PastHead| {
        if x.non_deductible {
            "không khấu trừ".to_owned()
        } else {
            x.vat_account.clone()
        }
    };
    let vats: Vec<(String, String)> = h.iter().map(|x| (x.voucher_id.clone(), vat(x))).collect();
    add(
        "vat",
        vats.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect(),
        &acc,
    );
    let line = |get: Get| -> Vec<(&str, &str)> {
        own.iter()
            .filter_map(|p| get(p).map(|v| (p.voucher_id.as_str(), v)))
            .collect()
    };
    let nm = |f: &'static str| move |v: &str| lookup(i.catalog, f, v).0;
    add(
        "warehouse",
        line(|p| if is_stock(p) { dim(&p.warehouse) } else { None }),
        &nm("warehouse"),
    );
    add("department", line(g_dep), &nm("department"));
    add("expense_item", line(g_exp), &nm("expense_item"));
    add("project", line(|p| dim(&p.project)), &nm("project"));
    add("contract", line(|p| dim(&p.contract)), &nm("contract"));
    add(
        "buyer",
        h.iter()
            .map(|x| (x.voucher_id.as_str(), x.buyer.as_str()))
            .collect(),
        &blank,
    );
    out
}

fn doc_type(i: &Input, lines: &[SuggestLine]) -> Option<SuggestField> {
    let mut modes = Vec::new();
    let mut n = usize::MAX;
    for (l, s) in i.lines.iter().zip(lines) {
        if let Some(m) = &l.given_mode {
            modes.push(m.clone());
            continue;
        }
        let f = s
            .fields
            .iter()
            .find(|f| f.field == "mode")
            .filter(|f| f.label == L_ONE)?;
        n = n.min(f.options[0].count);
        modes.push(f.options[0].value.clone());
    }
    if modes.is_empty() || n == usize::MAX {
        return None;
    }
    let any = |m: &str| modes.iter().any(|x| x == m);
    let (v, name) = if any("stock") || any("transit") {
        if any("direct") {
            return None;
        }
        ("domestic_stock", "Mua hàng trong nước nhập kho")
    } else if any("direct") {
        ("domestic_direct", "Mua hàng trong nước không qua kho")
    } else {
        ("service", "Mua dịch vụ")
    };
    let o = SuggestOption {
        count: n,
        total: n,
        ..plain(
            v,
            name.into(),
            "same_name",
            "Theo cách ghi thống nhất của các dòng".into(),
        )
    };
    Some(SuggestField {
        field: "doc_type".into(),
        label: L_ONE.into(),
        prefill: i.cfg.mode == "fill",
        options: vec![o],
        note: String::new(),
    })
}

pub fn suggest(i: &Input) -> SuggestResult {
    if i.cfg.mode == "off" {
        return SuggestResult::default();
    }
    let mut memo: HashMap<(&str, &str), NameKey> = HashMap::new();
    let prep: Vec<Prep> = i
        .past
        .iter()
        .filter(|p| i.cfg.others || p.seller != Seller::Other)
        .map(|p| {
            let who = if p.seller == Seller::Same {
                i.seller_name
            } else {
                p.seller_label.as_str()
            };
            let name = p.shown_name();
            let key = memo
                .entry((name, who))
                .or_insert_with(|| name_key(name, who))
                .clone();
            Prep { p, key }
        })
        .collect();
    let keys: Vec<NameKey> = i
        .lines
        .iter()
        .map(|l| name_key(&l.name, i.seller_name))
        .collect();
    let mut groups: Vec<(String, String)> = Vec::new();
    let mut lines = Vec::with_capacity(i.lines.len());
    for (k, n) in i.lines.iter().enumerate() {
        let mut l = line(i, k, &keys[k], &prep);
        let g = (keys[k].full.clone(), unit_key(&n.unit));
        l.group = match groups.iter().position(|x| *x == g) {
            Some(p) => p + 1,
            None => {
                groups.push(g);
                groups.len()
            }
        };
        lines.push(l);
    }
    let vouchers = i
        .past
        .iter()
        .filter(|p| p.seller == Seller::Same)
        .map(|p| p.voucher_id.as_str())
        .collect::<BTreeSet<_>>()
        .len();
    SuggestResult {
        doc_type: doc_type(i, &lines),
        habits: habits(i),
        lines,
        vouchers,
    }
}

#[cfg(test)]
#[path = "engine_tests.rs"]
mod tests;
