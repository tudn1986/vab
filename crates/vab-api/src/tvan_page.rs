use crate::gdt::b64;
use crate::tvan::{Doc, MAX_PDF, Match, key, mismatch, plain_no, scalar};
use crate::tvan_captcha::{Challenge, THAISON};
use serde_json::Value;
use std::collections::HashMap;
use std::io::Read;
use vab_app::AppError;

#[derive(Clone, Copy)]
pub(crate) struct Tag<'a> {
    name: &'a str,
    attrs: &'a str,
    pub(crate) inner: &'a str,
    pub(crate) from: usize,
    pub(crate) to: usize,
}

impl Tag<'_> {
    pub(crate) fn is(&self, name: &str) -> bool {
        local(self.name).eq_ignore_ascii_case(name)
    }
    pub(crate) fn attr(&self, name: &str) -> Option<String> {
        let mut s = self.attrs;
        loop {
            s = s.trim_start_matches(|c: char| c.is_whitespace() || c == '/');
            if s.is_empty() {
                return None;
            }
            let end = s
                .find(|c: char| c.is_whitespace() || c == '=')
                .unwrap_or(s.len());
            let k = &s[..end];
            s = s[end..].trim_start();
            let mut v = "";
            if let Some(r) = s.strip_prefix('=') {
                let r = r.trim_start();
                if let Some(q) = r.chars().next().filter(|c| matches!(c, '"' | '\'')) {
                    let r = &r[1..];
                    let e = r.find(q).unwrap_or(r.len());
                    v = &r[..e];
                    s = r.get(e + 1..).unwrap_or("");
                } else {
                    let e = r.find(char::is_whitespace).unwrap_or(r.len());
                    v = &r[..e];
                    s = &r[e..];
                }
            } else if k.is_empty() {
                return None;
            }
            if k.eq_ignore_ascii_case(name) {
                return Some(entities(v));
            }
        }
    }
    pub(crate) fn shown(&self) -> bool {
        self.attr("hidden").is_none()
            && !self
                .attr("style")
                .is_some_and(|s| s.to_lowercase().replace(' ', "").contains("display:none"))
    }
}

fn local(n: &str) -> &str {
    n.rsplit(':').next().unwrap_or(n)
}

const VOID: &[&str] = &["input", "br", "img", "hr", "meta", "link", "col"];

pub(crate) fn tags(src: &str) -> Vec<Tag<'_>> {
    struct Raw<'a> {
        name: &'a str,
        attrs: &'a str,
        at: usize,
        end: usize,
        close: bool,
        empty: bool,
    }
    let b = src.as_bytes();
    let mut raw = Vec::new();
    let mut i = 0;
    while let Some(p) = src[i..].find('<').map(|p| p + i) {
        if src[p..].starts_with("<!--") {
            match src[p..].find("-->") {
                Some(e) => i = p + e + 3,
                None => break,
            }
            continue;
        }
        let close = b.get(p + 1) == Some(&b'/');
        let ns = p + 1 + usize::from(close);
        let ne = ns
            + b[ns..]
                .iter()
                .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, b':' | b'_' | b'-' | b'.'))
                .count();
        if ne == ns {
            i = p + 1;
            continue;
        }
        let (mut q, mut e) = (0u8, ne);
        while e < b.len() && (q != 0 || b[e] != b'>') {
            match b[e] {
                c @ (b'"' | b'\'') if q == 0 => q = c,
                c if c == q => q = 0,
                _ => {}
            }
            e += 1;
        }
        if e >= b.len() {
            break;
        }
        let name = &src[ns..ne];
        let attrs = &src[ne..e];
        let empty = attrs.ends_with('/') || VOID.iter().any(|v| name.eq_ignore_ascii_case(v));
        raw.push(Raw {
            name,
            attrs,
            at: p,
            end: e + 1,
            close,
            empty,
        });
        i = e + 1;
        if !close
            && ["script", "style"]
                .iter()
                .any(|s| name.eq_ignore_ascii_case(s))
        {
            i = src[i..]
                .to_ascii_lowercase()
                .find(&format!("</{}", name.to_ascii_lowercase()))
                .map_or(src.len(), |x| i + x);
        }
        if raw.len() > 60_000 {
            break;
        }
    }
    let mut inner = vec![0usize; raw.len()];
    let mut to = vec![0usize; raw.len()];
    let mut open: Vec<usize> = Vec::new();
    for (n, r) in raw.iter().enumerate() {
        (inner[n], to[n]) = (r.end, r.end);
        if r.close {
            if let Some(k) = open
                .iter()
                .rposition(|&o| raw[o].name.eq_ignore_ascii_case(r.name))
            {
                (inner[open[k]], to[open[k]]) = (r.at, r.end);
                open.truncate(k);
            }
        } else if !r.empty {
            open.push(n);
        }
    }
    raw.iter()
        .enumerate()
        .filter(|(_, r)| !r.close)
        .map(|(n, r)| Tag {
            name: r.name,
            attrs: r.attrs,
            inner: &src[r.end..inner[n].max(r.end)],
            from: r.at,
            to: to[n],
        })
        .collect()
}

pub(crate) fn entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(p) = rest.find('&') {
        out.push_str(&rest[..p]);
        rest = &rest[p..];
        let known = rest.find(';').filter(|e| *e <= 10).and_then(|e| {
            let n = &rest[1..e];
            let c = match n {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" => Some(' '),
                _ => n.strip_prefix('#').and_then(|d| {
                    match d.strip_prefix(['x', 'X']) {
                        Some(h) => u32::from_str_radix(h, 16).ok(),
                        None => d.parse().ok(),
                    }
                    .and_then(char::from_u32)
                }),
            };
            c.map(|c| (c, e + 1))
        });
        match known {
            Some((c, n)) => {
                out.push(c);
                rest = &rest[n..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

pub(crate) fn text(s: &str) -> String {
    let mut plain = String::with_capacity(s.len());
    let mut in_tag = false;
    for c in s.replace("<![CDATA[", "").replace("]]>", "").chars() {
        match c {
            '<' => {
                in_tag = true;
                plain.push(' ');
            }
            '>' if in_tag => in_tag = false,
            c if !in_tag => plain.push(c),
            _ => {}
        }
    }
    entities(&plain)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub(crate) fn by_id(all: &[Tag<'_>], id: &str) -> Option<String> {
    all.iter()
        .filter(|t| {
            ["id", "name"]
                .iter()
                .any(|a| t.attr(a).is_some_and(|v| v.eq_ignore_ascii_case(id)))
        })
        .map(|t| {
            t.attr("value")
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| text(t.inner))
        })
        .find(|v| !v.is_empty())
}

pub(crate) const VNPT_HOME: &str = "/HomeNoLogin/SearchByFkey";

pub(crate) const PLX_FORM: &str = "/SearchInvoicebycode/Index";
pub(crate) fn plx_form(html: &str) -> Option<String> {
    let all = tags(html);
    let f = all.iter().find(|t| {
        t.is("form")
            && t.attr("id")
                .is_some_and(|i| i.eq_ignore_ascii_case("SearchformByfkey"))
    })?;
    by_id(&tags(f.inner), "__RequestVerificationToken")
}

pub(crate) fn pdf_in_json(v: &Value, depth: usize) -> Option<Vec<u8>> {
    if depth > 6 {
        return None;
    }
    match v {
        Value::String(s) if s.len() > 20 => {
            let b = unb64(s.split_once("base64,").map_or(s.as_str(), |x| x.1))
                .filter(|b| b.len() <= MAX_PDF)?;
            if b.starts_with(b"PK") {
                pdf_in_zip(&b, "")
            } else {
                b.starts_with(b"%PDF-").then_some(b)
            }
        }
        Value::Object(m) => m.values().find_map(|x| pdf_in_json(x, depth + 1)),
        Value::Array(a) => a.iter().find_map(|x| pdf_in_json(x, depth + 1)),
        _ => None,
    }
}

pub(crate) fn vnpt_form(html: &str) -> Option<(&'static str, String)> {
    let all = tags(html);
    let f = all.iter().find(|t| {
        t.is("form")
            && t.attr("id")
                .is_some_and(|i| i.eq_ignore_ascii_case("Searchform"))
    });
    let home = f
        .and_then(|t| t.attr("action"))
        .map_or_else(|| html.contains(VNPT_HOME), |a| a.contains(VNPT_HOME));
    let token = f
        .and_then(|t| by_id(&tags(t.inner), "__RequestVerificationToken"))
        .or_else(|| by_id(&all, "__RequestVerificationToken"))?;
    Some((if home { VNPT_HOME } else { "/Portal/Index" }, token))
}

pub(crate) fn thaison_form(html: &str) -> Option<(String, String)> {
    let all = tags(html);
    let f = all
        .iter()
        .filter(|t| t.is("form"))
        .map(|t| tags(t.inner))
        .find(|f| {
            f.iter()
                .any(|t| t.attr("name").as_deref() == Some("MaNhanHoaDon"))
        })?;
    let token = by_id(&f, "CaptchaDeText")?;
    let src = f
        .iter()
        .find(|t| t.is("img") && t.attr("id").as_deref() == Some("CaptchaImage"))?
        .attr("src")?;
    (src.starts_with('/') && !src.starts_with("//")).then_some((token, src))
}

pub(crate) fn thaison_links(html: &str, code: &str) -> Vec<String> {
    let plain = entities(html);
    let mut out: Vec<String> = Vec::new();
    for start in ["/tra-cuu/xem-hoa-don?", "/tra-cuu/tai-hoa-don-dien-tu?"] {
        for (at, _) in plain.match_indices(start) {
            let rest = &plain[at..];
            let end = rest.find(|c: char| {
                c.is_whitespace()
                    || matches!(c, '"' | '\'' | '`' | '<' | '>' | '#' | '{' | '$' | '\\')
            });
            if end.is_some_and(|e| rest[e..].starts_with(['{', '$', '\\'])) {
                continue;
            }
            let link = &rest[..end.unwrap_or(rest.len())];
            let q: HashMap<String, String> =
                reqwest::Url::parse(&format!("https://{THAISON}{link}"))
                    .map(|u| {
                        u.query_pairs()
                            .map(|(k, v)| (k.to_lowercase(), v.into_owned()))
                            .collect()
                    })
                    .unwrap_or_default();
            let ok = if start.contains("xem") {
                q.get("code").is_some_and(|c| c == code)
            } else {
                q.get("format")
                    .is_some_and(|f| f.eq_ignore_ascii_case("pdf"))
            };
            if ok && !out.iter().any(|x| x == link) {
                out.push(link.to_owned());
            }
        }
    }
    out.truncate(3);
    out
}

pub(crate) fn cut(html: &str, drop: impl Fn(&Tag<'_>) -> bool) -> String {
    let (mut out, mut at) = (String::with_capacity(html.len()), 0);
    for t in tags(html).iter().filter(|t| drop(t)) {
        if t.from >= at {
            out.push_str(&html[at..t.from]);
            at = t.to;
        }
    }
    out.push_str(&html[at..]);
    out
}

pub(crate) fn visible(html: &str) -> String {
    text(&cut(html, |t| t.is("script") || t.is("style")))
}

pub(crate) fn said_wrong(says: &str) -> bool {
    let s = key(says);
    [
        "ma xac thuc khong",
        "ma xac nhan khong",
        "ma kiem tra khong",
        "sai ma xac",
        "sai ma kiem tra",
        "sai ma cap",
        "dung ma cap",
        "captcha khong",
        "capcha khong",
    ]
    .iter()
    .any(|w| s.contains(w))
}

fn has_tax_code(seen: &str, tight: &str, want: &str) -> bool {
    let w = want.trim().to_uppercase();
    let words: Vec<String> = seen
        .split(|c: char| !(c.is_alphanumeric() || c == '-'))
        .map(|t| t.trim_matches('-').to_uppercase())
        .collect();
    if words.contains(&w) {
        return true;
    }
    let root = w.split('-').next().unwrap_or(&w);
    tight.contains(&w)
        && !words.iter().any(|t| {
            t.strip_prefix(root)
                .is_some_and(|rest| rest.starts_with('-'))
        })
}

pub(crate) fn check_text(name: &str, d: &Doc<'_>, html: &str) -> Result<Match, AppError> {
    let seen = visible(html);
    let tight: String = seen
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_uppercase();
    let judge = |source: &str, found: &dyn Fn(&str) -> bool| match source.trim() {
        "" => Ok(false),
        s if found(s) => Ok(true),
        _ => Err(mismatch(name)),
    };
    let number = |s: &str| {
        let n = plain_no(s);
        !n.is_empty()
            && (seen
                .split(|c: char| !c.is_ascii_alphanumeric())
                .any(|w| plain_no(w) == n)
                || tight.contains(&format!("{n:0>7}")))
    };
    Ok(Match {
        seller: judge(d.seller_tax_code, &|s| has_tax_code(&seen, &tight, s))?,
        series: judge(d.series, &|s| tight.contains(&s.to_uppercase()))?,
        number: judge(d.number, &number)?,
    })
}

pub(crate) fn js_args(src: &str, func: &str, ok: impl Fn(&[&str]) -> bool) -> Option<Vec<String>> {
    for (at, _) in src.match_indices(func) {
        if src[..at]
            .chars()
            .next_back()
            .is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '$')
        {
            continue;
        }
        let rest = src[at + func.len()..].trim_start();
        let Some(body) = rest.strip_prefix('(').and_then(|r| balanced(r, ')')) else {
            continue;
        };
        let args = split(body);
        if ok(&args) {
            return Some(args.into_iter().map(str::to_owned).collect());
        }
    }
    None
}

pub(crate) fn balanced(s: &str, end: char) -> Option<&str> {
    walk(s, |i, c, depth| (depth == 0 && c == end).then_some(&s[..i]))
}

pub(crate) fn split(s: &str) -> Vec<&str> {
    let mut cuts = vec![0];
    walk(s, |i, c, depth| {
        if depth == 0 && c == ',' {
            cuts.push(i + 1);
        }
        None::<()>
    });
    let ends = cuts.iter().skip(1).map(|c| c - 1).chain([s.len()]);
    cuts.iter()
        .zip(ends)
        .map(|(a, b)| s[*a..b].trim())
        .collect()
}

pub(crate) fn walk<T>(s: &str, mut f: impl FnMut(usize, char, usize) -> Option<T>) -> Option<T> {
    let (mut depth, mut quote, mut skip) = (0usize, None, false);
    for (i, c) in s.char_indices() {
        if let Some(q) = quote {
            match c {
                _ if skip => skip = false,
                '\\' => skip = true,
                c if c == q => quote = None,
                _ => {}
            }
            continue;
        }
        if matches!(c, '"' | '\'' | '`') {
            quote = Some(c);
            continue;
        }
        if let Some(x) = f(i, c, depth) {
            return Some(x);
        }
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = depth.checked_sub(1)?,
            _ => {}
        }
    }
    None
}

pub(crate) fn literal(s: &str) -> Option<String> {
    let q = s.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    let mut it = s.strip_prefix(q)?.strip_suffix(q)?.chars();
    let mut out = String::new();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next()? {
            'n' => out.push('\n'),
            't' => out.push('\t'),
            'r' => out.push('\r'),
            'u' => out.push(char::from_u32(
                u32::from_str_radix(&it.by_ref().take(4).collect::<String>(), 16).ok()?,
            )?),
            c => out.push(c),
        }
    }
    Some(out)
}

pub(crate) fn quoted<const N: usize>(html: &str, func: &str) -> Option<[String; N]> {
    let read = |src: &str| {
        let a = js_args(src, func, |a| {
            a.len() >= N
                && a[..N]
                    .iter()
                    .all(|x| literal(x).is_some_and(|v| !v.is_empty()))
        })?;
        let v: Vec<String> = a[..N]
            .iter()
            .filter_map(|x| literal(x))
            .map(|v| entities(&v))
            .collect();
        v.try_into().ok()
    };
    read(html).or_else(|| read(&entities(html)))
}

pub(crate) struct Easy {
    pub(crate) html: String,
    pub(crate) token: String,
    pub(crate) rows: usize,
    pub(crate) plain: bool,
}

pub(crate) fn easy_result(page: &str) -> Option<Easy> {
    let v: Value = serde_json::from_str(
        &tags(page)
            .iter()
            .find(|t| t.attr("id").as_deref() == Some("InvData"))?
            .attr("value")?,
    )
    .ok()?;
    let html = v["str"]
        .as_str()
        .filter(|s| s.contains("VATTEMP"))?
        .to_owned();
    let args = js_args(page, "showInv", |a| {
        a.len() >= 2 && a[0].replace(char::is_whitespace, "") == "data.str"
    })?;
    let token = literal(args.last()?).filter(|t| {
        (20..=2048).contains(&t.len())
            && !t.contains(|c: char| c.is_whitespace() || matches!(c, '<' | '>'))
    })?;
    let model = page.match_indices("model").find_map(|(at, _)| {
        let r = page[at + 5..]
            .trim_start()
            .strip_prefix('=')?
            .trim_start()
            .strip_prefix('{')?;
        balanced(r, '}').map(split)
    });
    let prop = |k: &str| {
        model
            .iter()
            .flatten()
            .find_map(|p| {
                p.split_once(':')
                    .filter(|(n, _)| n.trim().trim_matches(['"', '\'']) == k)
            })
            .map(|(_, v)| v.trim())
    };
    let per = v["rowPerPage"]
        .as_u64()
        .or_else(|| args.get(8).filter(|_| args.len() >= 11)?.parse().ok())
        .unwrap_or(0);
    let by_rows = prop("IsAutoRow") != Some("true") || prop("IsRowPerPage") == Some("true");
    Some(Easy {
        html,
        token,
        rows: if by_rows {
            usize::try_from(per).unwrap_or(0)
        } else {
            0
        },
        plain: prop("toolbarType")
            .and_then(literal)
            .is_some_and(|t| t.eq_ignore_ascii_case("DA_LIEU")),
    })
}

pub(crate) fn easy_pages(e: &Easy) -> String {
    let class = |t: &Tag<'_>, c: &str| {
        t.attr("class")
            .is_some_and(|v| v.split_whitespace().any(|x| x == c))
    };
    let html = cut(&e.html, |t| {
        ["script", "iframe", "object", "embed", "link"]
            .iter()
            .any(|n| t.is(n))
            || class(t, "pagination")
            || class(t, "modal-footer")
    });
    let all = tags(&html);
    let Some(body) = all.iter().find(|t| t.is("tbody")) else {
        return html;
    };
    let start = body.inner.as_ptr() as usize - html.as_ptr() as usize;
    let mut rows: Vec<(usize, usize)> = Vec::new();
    for t in tags(body.inner) {
        if t.is("tr") && rows.last().is_none_or(|r| t.from >= r.1) {
            rows.push((t.from, t.to));
        }
    }
    if e.rows == 0 || rows.len() <= e.rows {
        return html;
    }
    let page = |n: usize| {
        let (mut mid, mut at) = (String::new(), 0);
        for (k, r) in rows.iter().enumerate() {
            mid.push_str(&body.inner[at..r.0]);
            if k / e.rows == n {
                mid.push_str(&body.inner[r.0..r.1]);
            }
            at = r.1;
        }
        format!(
            "{}{mid}{}{}",
            &html[..start],
            &body.inner[at..],
            &html[start + body.inner.len()..]
        )
    };
    (0..rows.len().div_ceil(e.rows))
        .map(page)
        .collect::<Vec<_>>()
        .join("<p style='page-break-before: always'></p>")
}

pub(crate) fn pdf_in_zip(bytes: &[u8], file: &str) -> Option<Vec<u8>> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes))
        .ok()
        .filter(|z| z.len() <= 100)?;
    let names: Vec<String> = zip
        .file_names()
        .filter_map(Result::ok)
        .filter(|n| n.to_lowercase().ends_with(".pdf"))
        .map(|n| n.into_owned())
        .collect();
    let stem = file.to_lowercase().trim_end_matches(".zip").to_owned();
    let pick = names
        .iter()
        .find(|n| n.to_lowercase().trim_end_matches(".pdf").ends_with(&stem))
        .or_else(|| names.iter().find(|n| n.to_lowercase().contains("hoadon")))
        .or_else(|| names.first())?;
    let mut out = Vec::new();
    zip.by_name(pick)
        .ok()?
        .take(MAX_PDF as u64 + 1)
        .read_to_end(&mut out)
        .ok()?;
    (out.len() <= MAX_PDF && out.starts_with(b"%PDF-")).then_some(out)
}

pub(crate) fn deep(v: &Value, names: &[&str], depth: usize) -> Option<String> {
    if depth > 6 {
        return None;
    }
    match v {
        Value::Object(m) => m
            .iter()
            .find_map(|(k, x)| {
                names
                    .iter()
                    .any(|n| k.eq_ignore_ascii_case(n))
                    .then(|| scalar(x))
                    .flatten()
            })
            .or_else(|| m.values().find_map(|x| deep(x, names, depth + 1))),
        Value::Array(a) => a.iter().find_map(|x| deep(x, names, depth + 1)),
        _ => None,
    }
}

pub(crate) fn png_size(b: &[u8]) -> Option<(u32, u32)> {
    let n = |a: usize| Some(u32::from_be_bytes(b.get(a..a + 4)?.try_into().ok()?));
    let (w, h) = b
        .starts_with(b"\x89PNG\r\n\x1a\n")
        .then_some((n(16)?, n(20)?))?;
    ((1..=4000).contains(&w) && (1..=4000).contains(&h)).then_some((w, h))
}

pub(crate) fn letters(b: &[u8]) -> Option<Challenge> {
    let mime = if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        "png"
    } else if b.starts_with(&[0xff, 0xd8, 0xff]) {
        "jpeg"
    } else if b.starts_with(b"GIF8") {
        "gif"
    } else {
        return None;
    };
    Some(Challenge {
        kind: "text",
        image: format!("data:image/{mime};base64,{}", b64(b)),
        ..Default::default()
    })
}

pub(crate) fn unb64(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() / 4 * 3);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in s
        .bytes()
        .filter(|c| !c.is_ascii_whitespace())
        .take_while(|c| *c != b'=')
    {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(u8::try_from((acc >> bits) & 0xff).ok()?);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests;
