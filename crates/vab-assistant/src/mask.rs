#[derive(Clone, Debug, Default)]
pub struct Person {
    pub code: String,
    pub name: String,
    pub ids: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Masker {
    pub enabled: bool,
    people: Vec<Person>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnKind {
    Name,
    Secret,
}

fn fold(s: &str) -> String {
    s.to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

impl Masker {
    pub fn new(enabled: bool, mut people: Vec<Person>) -> Self {
        people.retain(|p| !p.code.is_empty());
        people.sort_by_key(|p| std::cmp::Reverse(p.name.chars().count()));
        Masker { enabled, people }
    }

    pub fn column_kind(header: &str) -> Option<ColumnKind> {
        let h = fold(header);
        let name = [
            "họ tên",
            "họ và tên",
            "tên nhân viên",
            "tên người lao động",
            "tên nlđ",
        ];
        let secret = [
            "cccd",
            "cmnd",
            "căn cước",
            "chứng minh",
            "số định danh",
            "hộ chiếu",
            "số tài khoản",
            "stk",
            "tài khoản ngân hàng",
            "tk ngân hàng",
            "số tk",
        ];
        if name.iter().any(|k| h.contains(k)) {
            Some(ColumnKind::Name)
        } else if secret.iter().any(|k| h.contains(k)) {
            Some(ColumnKind::Secret)
        } else {
            None
        }
    }

    pub fn mask_cell(&self, kind: ColumnKind, value: &str) -> String {
        if !self.enabled || value.trim().is_empty() {
            return value.to_owned();
        }
        match kind {
            ColumnKind::Name => {
                let v = fold(value);
                self.people
                    .iter()
                    .find(|p| fold(&p.name) == v)
                    .map(|p| format!("[NV {}]", p.code))
                    .unwrap_or_else(|| "[tên đã che]".into())
            }
            ColumnKind::Secret => HIDDEN.into(),
        }
    }

    pub fn mask_text(&self, s: &str) -> String {
        if !self.enabled {
            return s.to_owned();
        }
        let mut out = s.to_owned();
        for p in &self.people {
            for id in p.ids.iter().filter(|x| x.len() >= 6) {
                out = replace_id(&out, id, &format!("[NV {}]", p.code));
            }
            if p.name.chars().count() >= 5 {
                out = replace_ci(&out, &p.name, &format!("[NV {}]", p.code));
            }
        }
        mask_digit_runs(&out)
    }
}

impl Masker {
    pub fn mask_ids(&self, v: &mut serde_json::Value) {
        use serde_json::Value;
        if !self.enabled {
            return;
        }
        match v {
            Value::String(s) => {
                for id in self.people.iter().flat_map(|p| &p.ids) {
                    if id.len() >= 6 {
                        *s = replace_id(s, id, HIDDEN);
                    }
                }
            }
            Value::Array(a) => a.iter_mut().for_each(|x| self.mask_ids(x)),
            Value::Object(o) => o.values_mut().for_each(|x| self.mask_ids(x)),
            _ => {}
        }
    }
}

pub const HIDDEN: &str = "[số đã che]";

fn replace_id(text: &str, id: &str, with: &str) -> String {
    let want: Vec<char> = id.chars().filter(char::is_ascii_alphanumeric).collect();
    if want.is_empty() {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    let gap = |c: char| matches!(c, ' ' | '.' | '-' | '\u{a0}');
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let starts = i == 0 || !chars[i - 1].is_ascii_digit();
        let (mut j, mut k) = (i, 0);
        while starts && k < want.len() && j < chars.len() {
            if chars[j].eq_ignore_ascii_case(&want[k]) {
                k += 1;
            } else if k == 0 || !gap(chars[j]) {
                break;
            }
            j += 1;
        }
        let whole = chars.get(j).is_none_or(|c| !c.is_ascii_digit());
        if k == want.len() && whole {
            out.push_str(with);
            i = j;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

fn replace_ci(hay: &str, needle: &str, with: &str) -> String {
    let lh = hay.to_lowercase();
    let ln = needle.to_lowercase();
    if lh.len() != hay.len() || ln.is_empty() {
        return hay.replace(needle, with);
    }
    let mut out = String::new();
    let mut i = 0;
    while let Some(pos) = lh[i..].find(&ln) {
        out.push_str(&hay[i..i + pos]);
        out.push_str(with);
        i += pos + ln.len();
    }
    out.push_str(&hay[i..]);
    out
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Lead {
    Id,
    Account,
    None,
}

fn lead_kind(before: &str) -> Lead {
    let mut t = before.to_lowercase();
    let trim = |t: &mut String| {
        while t.ends_with(|c: char| c.is_whitespace() || ":.-#/=(".contains(c)) {
            t.pop();
        }
    };
    trim(&mut t);
    for w in ["số", "so", "no", "number"] {
        if t.ends_with(w) && t[..t.len() - w.len()].ends_with(|c: char| !c.is_alphanumeric()) {
            t.truncate(t.len() - w.len());
            trim(&mut t);
            break;
        }
    }
    let ends_word = |k: &str| {
        t.ends_with(k)
            && t[..t.len() - k.len()]
                .chars()
                .next_back()
                .is_none_or(|c| !c.is_alphanumeric())
    };
    let id = [
        "cccd",
        "cmnd",
        "căn cước",
        "can cuoc",
        "định danh",
        "dinh danh",
        "hộ chiếu",
        "ho chieu",
        "passport",
    ];
    let acct = [
        "stk",
        "tk",
        "tài khoản",
        "tai khoan",
        "account",
        "acct",
        "a/c",
        "acc",
    ];
    if id.iter().any(|k| ends_word(k)) {
        Lead::Id
    } else if acct.iter().any(|k| ends_word(k)) {
        Lead::Account
    } else {
        Lead::None
    }
}

fn mask_digit_runs(s: &str) -> String {
    let cs: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < cs.len() {
        if cs[i].is_ascii_digit() && (i == 0 || !cs[i - 1].is_alphanumeric()) {
            let mut j = i;
            while j < cs.len() && cs[j].is_ascii_digit() {
                j += 1;
            }
            let standalone =
                j == cs.len() || !(cs[j].is_alphanumeric() || cs[j] == '.' || cs[j] == ',');
            let n = j - i;
            let tail: String = {
                let v: Vec<char> = out.chars().rev().take(32).collect();
                v.into_iter().rev().collect()
            };
            let lead = lead_kind(&tail);
            let hide = standalone
                && ((n == 12 && cs[i] == '0')
                    || (lead == Lead::Id && (9..=12).contains(&n))
                    || (lead == Lead::Account && (8..=19).contains(&n)));
            if hide {
                out.push_str("[số đã che]");
            } else {
                out.extend(&cs[i..j]);
            }
            i = j;
        } else {
            out.push(cs[i]);
            i += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_names_ids_and_columns() {
        let m = Masker::new(
            true,
            vec![Person {
                code: "NV01".into(),
                name: "Nguyễn Văn An".into(),
                ids: vec!["079200001234".into()],
            }],
        );
        assert_eq!(m.mask_text("Lương Nguyễn Văn An"), "Lương [NV NV01]");
        assert_eq!(m.mask_text("CCCD 079200001234"), "CCCD [NV NV01]");
        assert_eq!(
            m.mask_text("CMND 123456789 MST 0101234567"),
            "CMND [số đã che] MST 0101234567"
        );
        assert_eq!(Masker::column_kind("Họ và tên"), Some(ColumnKind::Name));
        assert_eq!(
            Masker::column_kind("Số tài khoản"),
            Some(ColumnKind::Secret)
        );
        assert_eq!(Masker::column_kind("Lương cơ bản"), None);
        assert_eq!(m.mask_cell(ColumnKind::Name, "nguyễn văn an"), "[NV NV01]");
        assert_eq!(m.mask_cell(ColumnKind::Name, "Trần B"), "[tên đã che]");
        assert_eq!(
            m.mask_text("Thu tien hang 150000000"),
            "Thu tien hang 150000000"
        );
        assert_eq!(
            m.mask_text("650000000000 Chuyen tien"),
            "650000000000 Chuyen tien"
        );
        assert_eq!(m.mask_text("CCCD: 001203004567"), "CCCD: [số đã che]");
        assert_eq!(m.mask_text("ma 001203004567 nop"), "ma [số đã che] nop");
        assert_eq!(
            m.mask_text("CK den STK 0123456789012 tu ACB"),
            "CK den STK [số đã che] tu ACB"
        );
        assert_eq!(
            m.mask_text("tai khoan so 19036666888011"),
            "tai khoan so [số đã che]"
        );
        assert_eq!(m.mask_text("No TK 6427 Co TK 335"), "No TK 6427 Co TK 335");
        assert_eq!(m.mask_text("Số tiền 1.500.000"), "Số tiền 1.500.000");
        let one = Masker::new(
            true,
            vec![Person {
                code: "NV09".into(),
                name: String::new(),
                ids: vec!["8000000017".into()],
            }],
        );
        assert_eq!(one.mask_text("MST 8000 000 017."), "MST [NV NV09].");
        assert_eq!(one.mask_text("180000000175"), "180000000175");
        let mut v = serde_json::json!({ "a": ["8000000017", 5], "b": { "c": "0101234567" } });
        one.mask_ids(&mut v);
        assert_eq!(
            v,
            serde_json::json!({ "a": [HIDDEN, 5], "b": { "c": "0101234567" } })
        );
        let off = Masker::new(false, vec![]);
        assert_eq!(off.mask_text("123456789"), "123456789");
    }
}
