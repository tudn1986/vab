use super::*;

pub(crate) fn key(name: &str) -> String {
    let t: String = fold(name)
        .chars()
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .map(|c| if c.is_ascii_alphanumeric() { c } else { ' ' })
        .collect();
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(crate) fn scalar(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.trim().to_owned()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
    .filter(|s| !s.is_empty())
}

pub(super) fn collect(v: &Value, depth: usize, out: &mut Vec<(String, String)>) {
    if depth > 6 {
        return;
    }
    match v {
        Value::Array(a) => a.iter().for_each(|x| collect(x, depth + 1, out)),
        Value::Object(m) => {
            let get = |ks: &[&str]| ks.iter().find_map(|k| m.get(*k).and_then(scalar));
            if let (Some(n), Some(d)) = (
                get(&["ttruong", "ten", "name", "key"]),
                get(&["dlieu", "value", "giatri"]),
            ) {
                out.push((key(&n), d));
            }
            for (k, x) in m {
                if k == "hdhhdvu" {
                    continue;
                }
                if let Some(d) = scalar(x) {
                    out.push((key(k), d));
                } else {
                    collect(x, depth + 1, out);
                }
            }
        }
        _ => {}
    }
}

pub(super) fn fields(d: &Doc<'_>) -> Vec<(String, String)> {
    let mut out = Vec::new();
    if let Some(v) = d.detail {
        collect(v, 0, &mut out);
    }
    if let Some(x) = d.xml {
        let (head, tail) = match (x.find("<DSHHDVu"), x.find("</DSHHDVu")) {
            (Some(a), Some(b)) if a < b => (&x[..a], &x[b..]),
            _ => (x, ""),
        };
        for part in [head, tail] {
            for t in tags(part) {
                if t.is("MSTTCGP") {
                    out.push(("msttcgp".into(), text(t.inner)));
                } else if t.is("Fkey") {
                    out.push(("fkey".into(), text(t.inner)));
                } else if t.is("TTin") {
                    let one = |n: &str| {
                        tags(t.inner)
                            .into_iter()
                            .find(|c| c.is(n))
                            .map(|c| text(c.inner))
                            .unwrap_or_default()
                    };
                    out.push((key(&one("TTruong")), one("DLieu")));
                }
            }
        }
    }
    out.retain(|(n, v)| !n.is_empty() && !v.is_empty());
    out
}

pub(super) fn others(d: &Doc<'_>) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut add = |n: &str, v: &str| {
        let (n, v) = (n.trim(), v.trim());
        let short =
            !n.is_empty() && (4..=64).contains(&v.chars().count()) && n.chars().count() <= 60;
        if short
            && !v.chars().any(char::is_control)
            && out.len() < 12
            && !out.iter().any(|x| x.1 == v)
        {
            out.push((n.to_owned(), v.to_owned()));
        }
    };
    for k in ["cttkhac", "ttkhac", "nbttkhac", "ttttkhac"] {
        for x in d.detail.and_then(|v| v[k].as_array()).into_iter().flatten() {
            if let (Some(n), Some(v)) = (scalar(&x["ttruong"]), scalar(&x["dlieu"])) {
                add(&n, &v);
            }
        }
    }
    if let Some(x) = d.xml {
        let goods = x
            .find("<DSHHDVu")
            .zip(x.find("</DSHHDVu"))
            .filter(|(a, b)| a < b);
        for part in goods.map_or([x, ""], |(a, b)| [&x[..a], &x[b..]]) {
            for t in tags(part).iter().filter(|t| t.is("TTin")) {
                let one = |n: &str| {
                    tags(t.inner)
                        .into_iter()
                        .find(|c| c.is(n))
                        .map(|c| text(c.inner))
                        .unwrap_or_default()
                };
                add(&one("TTruong"), &one("DLieu"));
            }
        }
    }
    out
}

pub(super) fn named(f: &[(String, String)], names: &[&str]) -> Option<String> {
    names
        .iter()
        .find_map(|n| f.iter().find(|(k, _)| k == n))
        .map(|(_, v)| v.clone())
}

pub(super) fn tax10(s: &str) -> &str {
    s.trim().split('-').next().unwrap_or("")
}

pub(super) fn link_host(link: &str) -> Option<String> {
    Url::parse(link)
        .ok()?
        .host_str()
        .map(str::to_ascii_lowercase)
}

pub(super) fn evn_page(seller: &str) -> &'static str {
    match tax10(seller) {
        "0100100417" => "https://cskh.npc.com.vn/",
        "0400101394" => "https://cskh.cpc.vn/",
        "0300942001" => "https://cskh.evnspc.vn/",
        "0101114537" => "https://evnhanoi.vn/",
        "0300951119" => "https://cskh.evnhcmc.vn/",
        _ => "https://www.evn.com.vn/",
    }
}

pub(super) fn mst(s: &str) -> Option<&str> {
    let s = s.trim();
    ((10..=14).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit() || b == b'-'))
        .then_some(s)
}

pub(crate) fn easy_host(seller: &str, link: &str) -> Option<String> {
    let s = mst(seller)?;
    let own = format!("{s}hd.easyinvoice.vn");
    Some(
        link_host(link)
            .filter(|h| *h == own || *h == format!("{s}hd.easyinvoice.com.vn"))
            .unwrap_or(own),
    )
}

pub(crate) fn vnpt_hosts(seller: &str, link: &str) -> Vec<String> {
    if let Some(h) = link_host(link).filter(|h| Provider::Vnpt.allows("", h)) {
        return vec![h];
    }
    let mut v: Vec<String> = mst(seller)
        .map(|s| format!("{s}-tt78.vnpt-invoice.com.vn"))
        .into_iter()
        .collect();
    v.push("portaltool-miennam.vnpt-invoice.com.vn".into());
    v
}

pub fn info_with(d: &Doc<'_>, typed: &str, replace: bool) -> TvanInfo {
    let f = fields(d);
    let tax = named(&f, &["msttcgp"]).unwrap_or_default();
    let tax_num = tax10(&tax);
    let by_name = || {
        named(&f, &["ngcnhat"]).filter(|n| tax_num.is_empty() && n.to_lowercase().contains("misa"))
    };
    let link = named(&f, LINK_NAMES)
        .filter(|l| {
            Url::parse(l)
                .is_ok_and(|u| matches!(u.scheme(), "https" | "http") && u.host_str().is_some())
        })
        .unwrap_or_default();
    let seller = named(&f, &["nbten"]).unwrap_or_default();
    let plx = key(&seller).contains("petrolimex") || link_host(&link).as_deref() == Some(PLX);
    let known = KNOWN
        .iter()
        .find(|k| plx && k.how == Some(Provider::Plx))
        .or_else(|| {
            (!tax_num.is_empty())
                .then(|| KNOWN.iter().find(|k| !k.tax.is_empty() && k.tax == tax_num))
                .flatten()
        })
        .or_else(|| by_name().and_then(|_| KNOWN.first()));
    let typed = typed.trim();
    let found = named(&f, CODE_NAMES).unwrap_or_default();
    let code = if !typed.is_empty() && (replace || found.is_empty()) {
        typed.to_owned()
    } else {
        found
    };
    let provider = known.and_then(|k| k.how);
    TvanInfo {
        why: why_of(known, &code, d),
        name: known.map(|k| k.name.to_owned()).unwrap_or_default(),
        pdf: provider.is_some(),
        captcha: provider.is_some_and(Provider::captcha),
        tax_code: tax.clone(),
        others: if code.is_empty() {
            others(d)
        } else {
            Vec::new()
        },
        need: known.map(|k| k.need.to_owned()).unwrap_or_default(),
        page: match provider {
            Some(Provider::EasyInvoice) => easy_host(d.seller_tax_code, &link)
                .map(|h| format!("https://{h}/Search/Index"))
                .unwrap_or_default(),
            Some(Provider::Vnpt) => format!(
                "https://{}/",
                vnpt_hosts(d.seller_tax_code, &link).swap_remove(0)
            ),
            _ if tax10(&tax) == FPT && !code.is_empty() => {
                format!(
                    "https://tracuuhoadon.fpt.com.vn/search.html?{}",
                    form(&[("mst", d.seller_tax_code.trim()), ("sec", &code)])
                )
            }
            _ if tax10(&tax) == EVN => evn_page(d.seller_tax_code).to_owned(),
            _ => known.map(|k| k.page.to_owned()).unwrap_or_default(),
        },
        lookup_code: code,
        link,
        provider,
    }
}

pub(super) fn why_of(known: Option<&Known>, code: &str, d: &Doc<'_>) -> &'static str {
    let Some(k) = known else {
        return UNKNOWN;
    };
    let by_xml =
        k.how == Some(Provider::Ehoadon) && d.xml.is_some_and(|x| xml_reference(x).is_ok());
    if code.is_empty() && !by_xml {
        return if d.xml.is_some() || d.pos {
            NO_CODE
        } else {
            NEED_XML
        };
    }
    k.why
}

pub(crate) fn plain_no(s: &str) -> &str {
    let t = s.trim();
    if t.bytes().all(|c| c.is_ascii_digit()) {
        let r = t.trim_start_matches('0');
        if r.is_empty() && !t.is_empty() {
            "0"
        } else {
            r
        }
    } else {
        t
    }
}
