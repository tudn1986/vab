use crate::listing::fold;
use std::collections::BTreeSet;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NameKey {
    pub full: String,
    words: BTreeSet<String>,
    specs: BTreeSet<String>,
}

impl NameKey {
    pub fn is_empty(&self) -> bool {
        self.full.is_empty()
    }
    pub fn same(&self, o: &NameKey) -> bool {
        !self.full.is_empty() && self.full == o.full
    }
    pub fn spec_clash(&self, o: &NameKey) -> bool {
        !self.specs.is_empty() && !o.specs.is_empty() && self.specs != o.specs
    }
    pub fn overlap(&self, o: &NameKey) -> u32 {
        let n = self.words.len().max(o.words.len());
        if n == 0 {
            return 0;
        }
        let k = self.words.intersection(&o.words).count();
        (k * 100 / n) as u32
    }
    pub fn similar(&self, o: &NameKey, pct: u32) -> bool {
        !self.spec_clash(o) && (self.same(o) || self.overlap(o) >= pct)
    }
}

const PERIOD: &[&str] = &["thang", "ky", "quy", "nam", "tuan", "dot", "ngay", "lan"];
const SERVICE: &[&str] = &[
    "cuoc", "phi", "tien", "thue", "dich", "vu", "luong", "gia", "han",
];
const COMPANY: &[&[&str]] = &[
    &["cong", "ty"],
    &["cty"],
    &["tnhh"],
    &["cp"],
    &["co", "phan"],
    &["mtv"],
    &["mot", "thanh", "vien"],
    &["trach", "nhiem", "huu", "han"],
    &["chi", "nhanh"],
    &["tap", "doan"],
    &["tong"],
    &["doanh", "nghiep"],
    &["tu", "nhan"],
    &["dntn"],
    &["ho", "kinh", "doanh"],
];

fn tokens(s: &str) -> Vec<String> {
    fold(s)
        .split(|c: char| c.is_whitespace() || ",;:()[]{}\"'+*=&_|<>“”‘’\u{a0}".contains(c))
        .map(|t| t.trim_matches(|c: char| !c.is_alphanumeric()).to_owned())
        .filter(|t| !t.is_empty())
        .collect()
}

fn all_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

fn year(s: &str) -> bool {
    s.len() == 4 && all_digits(s) && s.starts_with("20")
}

fn date_like(t: &str, loose: bool) -> bool {
    let p: Vec<&str> = t.split(['/', '-', '.']).collect();
    if !p.iter().all(|x| all_digits(x)) {
        return false;
    }
    let small = |x: &str| x.len() <= 2 && x.parse::<u32>().is_ok_and(|v| (1..=31).contains(&v));
    match p.as_slice() {
        [a, b, c] => {
            (small(a) && small(b) && (year(c) || c.len() == 2)) || (year(a) && small(b) && small(c))
        }
        [a, b] => {
            (small(a) && a.parse::<u32>().is_ok_and(|v| v <= 12) && year(b))
                || (loose && small(a) && small(b))
        }
        _ => false,
    }
}

fn range_like(t: &str) -> bool {
    t.contains('/')
        && t.split_once('-')
            .is_some_and(|(a, b)| (date_like(a, true) || all_digits(a)) && date_like(b, true))
}

fn short_month(t: &str) -> Option<bool> {
    let r = t.strip_prefix('t')?;
    let (m, y) = match r.split_once(['/', '.', '-']) {
        Some((m, y)) => (m, Some(y)),
        None => (r, None),
    };
    let ok = all_digits(m) && m.len() <= 2 && m.parse::<u32>().is_ok_and(|v| (1..=12).contains(&v));
    match (ok, y) {
        (true, None) => Some(false),
        (true, Some(y)) if all_digits(y) && (y.len() == 2 || year(y)) => Some(true),
        _ => None,
    }
}

fn number_after_period(t: &str) -> bool {
    all_digits(t) && t.len() <= 4
        || date_like(t, true)
        || range_like(t)
        || matches!(t, "i" | "ii" | "iii" | "iv")
}

fn strip_periods(v: &[String]) -> Vec<String> {
    let service = v.iter().any(|t| SERVICE.contains(&t.as_str()));
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < v.len() {
        let t = v[i].as_str();
        let next = v.get(i + 1).map(String::as_str).unwrap_or("");
        let inv = if t == "hoa" && next == "don" {
            2
        } else if t == "hd" || t == "hddt" {
            1
        } else {
            0
        };
        if inv > 0 {
            let mut j = i + inv;
            if v.get(j).is_some_and(|x| x == "so") {
                j += 1;
            }
            if v.get(j)
                .is_some_and(|x| x.bytes().any(|b| b.is_ascii_digit()))
            {
                i = j + 1;
                continue;
            }
        }
        if PERIOD.contains(&t) && number_after_period(next) {
            i += 2;
            continue;
        }
        if matches!(t, "tu" | "den" | "va")
            && (PERIOD.contains(&next) || date_like(next, true) || range_like(next))
        {
            i += 1;
            if number_after_period(next) {
                i += 1;
            }
            continue;
        }
        if date_like(t, false) || range_like(t) || (year(t) && service) {
            i += 1;
            continue;
        }
        if let Some(with_year) = short_month(t)
            && (with_year || service)
        {
            i += 1;
            continue;
        }
        out.push(t.to_owned());
        i += 1;
    }
    out
}

fn strip_seller(v: Vec<String>, seller: &[String]) -> Vec<String> {
    let mut core = seller;
    while let Some(n) = COMPANY
        .iter()
        .find(|p| core.len() >= p.len() && core.iter().zip(p.iter()).all(|(a, b)| a == b))
        .map(|p| p.len())
    {
        core = &core[n..];
    }
    if core.is_empty() || (core.len() == 1 && core[0].len() < 5) || core.len() >= v.len() {
        return v;
    }
    match v
        .windows(core.len())
        .position(|w| w.iter().zip(core).all(|(a, b)| a == b))
    {
        Some(p) => {
            let mut o = v[..p].to_vec();
            o.extend_from_slice(&v[p + core.len()..]);
            o
        }
        None => v,
    }
}

pub fn name_key(name: &str, seller: &str) -> NameKey {
    let raw = tokens(name);
    let mut v = strip_seller(strip_periods(&raw), &tokens(seller));
    if v.is_empty() {
        v = raw;
    }
    let mut specs = BTreeSet::new();
    for t in &v {
        for run in t
            .split(|c: char| !c.is_ascii_digit())
            .filter(|r| !r.is_empty())
        {
            specs.insert(run.trim_start_matches('0').to_owned());
        }
    }
    NameKey {
        full: v.concat().chars().filter(|c| c.is_alphanumeric()).collect(),
        words: v.into_iter().collect(),
        specs,
    }
}

pub fn unit_key(u: &str) -> String {
    fold(u)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim_matches('.')
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn k(s: &str) -> NameKey {
        name_key(s, "Công ty TNHH Viễn thông Minh Họa")
    }

    #[test]
    fn the_period_does_not_change_the_name() {
        let a = k("Cước Internet tháng 12/2026");
        for s in [
            "Cước Internet tháng 11/2026",
            "CƯỚC INTERNET THÁNG 11",
            "Cuoc internet T11/2026",
            "Cước Internet T1",
            "Cước Internet kỳ 2 tháng 11 năm 2026",
            "Cước Internet từ ngày 01/11/2026 đến ngày 30/11/2026",
            "Cước Internet (01/11-30/11/2026)",
            "Cước Internet quý IV năm 2026",
            "Cước Internet 11/2026 theo".trim_end_matches(" theo"),
            "Cước Internet tháng 10, HĐ số 00000118",
            "Cước Internet Viễn thông Minh Họa tháng 9",
        ] {
            assert!(a.same(&k(s)), "{s}: {:?} / {:?}", k(s).full, a.full);
        }
        assert!(!a.same(&k("Cước điện thoại tháng 12/2026")));
    }

    #[test]
    fn specifications_are_kept() {
        assert!(!k("Cáp mạng CAT5").same(&k("Cáp mạng CAT6")));
        assert!(k("Cáp mạng CAT5").spec_clash(&k("Cáp mạng CAT6")));
        assert!(!k("Cáp mạng CAT5").similar(&k("Cáp mạng CAT6"), 60));
        assert!(k("Cáp mạng CAT 6 305m").same(&k("Cáp mạng CAT6 305 m")));
        assert!(!k("Bu lông M8x20").same(&k("Bu lông M8x25")));
        assert!(!k("Giấy A4 70gsm").same(&k("Giấy A3 70gsm")));
        assert!(
            !k("Bóng đèn T8").same(&k("Bóng đèn T5")),
            "T8 ở đây là loại bóng, không phải tháng 8"
        );
        assert!(!k("Bộ Office 2019").same(&k("Bộ Office 2021")));
        assert!(!k("Gói cước 12 tháng").same(&k("Gói cước 6 tháng")));
    }

    #[test]
    fn similar_names_need_enough_common_words() {
        let a = k("Lắp đặt mạng nội bộ văn phòng");
        assert!(a.similar(&k("Lắp đặt mạng văn phòng"), 60));
        assert!(!a.similar(&k("Lắp đặt điều hòa"), 60));
        assert_eq!(k("").overlap(&k("")), 0);
        assert!(!k("").same(&k("")));
    }

    #[test]
    fn a_name_made_only_of_a_period_stays() {
        assert!(!k("Tháng 12/2026").is_empty());
        assert_eq!(unit_key(" Thùng "), unit_key("thung"));
    }
}
