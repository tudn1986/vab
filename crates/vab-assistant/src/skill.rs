use crate::tools;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillMeta {
    pub name: String,
    pub description: String,
    #[serde(default)]
    pub license: String,
    #[serde(default)]
    pub compatibility: String,
    pub allowed_tools: Vec<String>,
    #[serde(default)]
    pub metadata: BTreeMap<String, String>,
}

impl SkillMeta {
    pub fn version(&self) -> String {
        self.metadata
            .get("vab-version")
            .filter(|v| !v.trim().is_empty())
            .cloned()
            .unwrap_or_else(|| "1.0.0".into())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedSkill {
    pub meta: SkillMeta,
    pub body: String,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct SkillCheck {
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

fn unquote(v: &str) -> String {
    let t = v.trim();
    if t.len() >= 2
        && ((t.starts_with('"') && t.ends_with('"')) || (t.starts_with('\'') && t.ends_with('\'')))
    {
        let inner = &t[1..t.len() - 1];
        if t.starts_with('"') {
            return inner.replace("\\\"", "\"").replace("\\n", "\n");
        }
        return inner.replace("''", "'");
    }
    t.to_owned()
}

fn indent_of(l: &str) -> usize {
    l.len() - l.trim_start().len()
}

fn split_front(text: &str) -> Result<(Vec<&str>, String), String> {
    let text = text.trim_start_matches('\u{feff}');
    let mut lines = text.lines();
    if lines.next().map(str::trim_end) != Some("---") {
        return Err("SKILL.md phải bắt đầu bằng dòng --- của phần đầu YAML.".into());
    }
    let mut front = Vec::new();
    let mut closed = false;
    for l in lines.by_ref() {
        if l.trim_end() == "---" {
            closed = true;
            break;
        }
        front.push(l);
    }
    if !closed {
        return Err("Phần đầu YAML của SKILL.md chưa có dòng --- kết thúc.".into());
    }
    let body: Vec<&str> = lines.collect();
    Ok((front, body.join("\n").trim_matches('\n').to_owned()))
}

#[derive(Debug)]
enum Y {
    S(String),
    L(Vec<String>),
    M(BTreeMap<String, String>),
}

fn parse_yaml(front: &[&str]) -> Result<BTreeMap<String, Y>, String> {
    let mut out = BTreeMap::new();
    let mut i = 0;
    while i < front.len() {
        let l = front[i];
        if l.trim().is_empty() || l.trim_start().starts_with('#') {
            i += 1;
            continue;
        }
        if indent_of(l) != 0 {
            return Err(format!(
                "Dòng {} của phần đầu thụt lề không đúng chỗ.",
                i + 2
            ));
        }
        let Some((k, v)) = l.split_once(':') else {
            return Err(format!("Dòng {} của phần đầu thiếu dấu hai chấm.", i + 2));
        };
        let key = k.trim().to_owned();
        let v = v.trim();
        i += 1;
        let mut child = Vec::new();
        while i < front.len() && (front[i].trim().is_empty() || indent_of(front[i]) > 0) {
            child.push(front[i]);
            i += 1;
        }
        while child.last().is_some_and(|c| c.trim().is_empty()) {
            child.pop();
        }
        let val = if v == ">" || v == ">-" || v == "|" || v == "|-" {
            let parts: Vec<&str> = child.iter().map(|c| c.trim()).collect();
            Y::S(if v.starts_with('|') {
                parts.join("\n")
            } else {
                parts
                    .join(" ")
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
            })
        } else if v.is_empty() && child.iter().any(|c| c.trim_start().starts_with("- ")) {
            Y::L(
                child
                    .iter()
                    .filter_map(|c| c.trim_start().strip_prefix("- "))
                    .map(unquote)
                    .collect(),
            )
        } else if v.is_empty() && !child.is_empty() {
            let mut m = BTreeMap::new();
            for c in &child {
                if c.trim().is_empty() {
                    continue;
                }
                let Some((ck, cv)) = c.split_once(':') else {
                    return Err(format!("Khóa con của {key} thiếu dấu hai chấm."));
                };
                m.insert(ck.trim().to_owned(), unquote(cv));
            }
            Y::M(m)
        } else if v.starts_with('[') && v.ends_with(']') {
            Y::L(
                v[1..v.len() - 1]
                    .split(',')
                    .map(unquote)
                    .filter(|s| !s.is_empty())
                    .collect(),
            )
        } else {
            let mut s = unquote(v);
            for c in &child {
                s.push(' ');
                s.push_str(c.trim());
            }
            Y::S(s.trim().to_owned())
        };
        if out.insert(key.clone(), val).is_some() {
            return Err(format!("Khóa {key} xuất hiện hai lần trong phần đầu."));
        }
    }
    Ok(out)
}

pub fn parse_skill_md(text: &str) -> Result<ParsedSkill, String> {
    let (front, body) = split_front(text)?;
    let y = parse_yaml(&front)?;
    let s = |k: &str| -> String {
        match y.get(k) {
            Some(Y::S(s)) => s.clone(),
            _ => String::new(),
        }
    };
    let allowed_tools = match y.get("allowed-tools") {
        Some(Y::S(s)) => s.split_whitespace().map(str::to_owned).collect(),
        Some(Y::L(l)) => l.clone(),
        _ => Vec::new(),
    };
    let metadata = match y.get("metadata") {
        Some(Y::M(m)) => m.clone(),
        _ => BTreeMap::new(),
    };
    Ok(ParsedSkill {
        meta: SkillMeta {
            name: s("name"),
            description: s("description"),
            license: s("license"),
            compatibility: s("compatibility"),
            allowed_tools,
            metadata,
        },
        body,
    })
}

pub fn valid_name(n: &str) -> bool {
    !n.is_empty()
        && n.len() <= 64
        && n.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !n.starts_with('-')
        && !n.ends_with('-')
        && !n.contains("--")
}

pub fn check(p: &ParsedSkill) -> SkillCheck {
    let mut c = SkillCheck::default();
    let m = &p.meta;
    if !valid_name(&m.name) {
        c.errors.push(format!(
            "Tên kỹ năng \"{}\" không hợp lệ: 1–64 ký tự chữ thường không dấu, số và gạch nối.",
            m.name
        ));
    }
    if m.description.trim().is_empty() {
        c.errors
            .push("Thiếu mô tả (description): trợ lý chọn kỹ năng theo mô tả này.".into());
    } else if m.description.chars().count() > 1024 {
        c.errors.push("Mô tả dài quá 1.024 ký tự.".into());
    }
    if m.compatibility.chars().count() > 500 {
        c.errors
            .push("Trường compatibility dài quá 500 ký tự.".into());
    }
    if m.allowed_tools.is_empty() {
        c.errors.push(
            "VAB bắt buộc khai báo allowed-tools: kỹ năng chỉ được dùng các công cụ đã liệt kê."
                .into(),
        );
    }
    for t in &m.allowed_tools {
        match tools::find(t) {
            None => c
                .errors
                .push(format!("Công cụ \"{t}\" không có trong VAB.")),
            Some(d) => {
                if d.drafts {
                    c.warnings
                        .push(format!("Được lập chứng từ nháp qua công cụ {t}."));
                }
                if d.payroll {
                    c.warnings.push(format!(
                        "Được đọc dữ liệu lương, nhân viên qua công cụ {t}."
                    ));
                }
            }
        }
    }
    let n = p.body.lines().count();
    if n >= 500 {
        c.errors.push(format!(
            "Thân SKILL.md có {n} dòng; chuẩn khuyên dưới 500 dòng, phần dài để trong references/."
        ));
    }
    if p.body.trim().is_empty() {
        c.errors
            .push("Thân SKILL.md trống: cần hướng dẫn các bước.".into());
    }
    c
}

fn yaml_str(s: &str) -> String {
    if s.is_empty()
        || s.contains(':')
        || s.contains('#')
        || s.starts_with(['"', '\'', '[', '{', '>', '|', '-', ' '])
    {
        format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
    } else {
        s.to_owned()
    }
}

pub fn render(meta: &SkillMeta, body: &str) -> String {
    let mut s = String::from("---\n");
    s.push_str(&format!("name: {}\n", meta.name));
    s.push_str(&format!(
        "description: {}\n",
        yaml_str(&meta.description.replace('\n', " "))
    ));
    if !meta.license.is_empty() {
        s.push_str(&format!("license: {}\n", yaml_str(&meta.license)));
    }
    if !meta.compatibility.is_empty() {
        s.push_str(&format!(
            "compatibility: {}\n",
            yaml_str(&meta.compatibility)
        ));
    }
    s.push_str(&format!(
        "allowed-tools: {}\n",
        meta.allowed_tools.join(" ")
    ));
    if !meta.metadata.is_empty() {
        s.push_str("metadata:\n");
        for (k, v) in &meta.metadata {
            s.push_str(&format!("  {k}: {}\n", yaml_str(v)));
        }
    }
    s.push_str("---\n\n");
    s.push_str(body.trim_matches('\n'));
    s.push('\n');
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: &str = "---\nname: bang-luong-excel\ndescription: >\n  Hạch toán bảng lương từ tệp Excel.\n  Dùng khi có tệp lương.\nlicense: Proprietary\nallowed-tools: doc_excel tim_nhan_vien lap_nhap_chung_tu\nmetadata:\n  vab-version: \"1.2.0\"\n  vab-che-do: nhap\n---\n\n# Bảng lương\n\n1. Đọc tệp.\n";

    #[test]
    fn parses_the_example_of_the_design() {
        let p = parse_skill_md(S).unwrap();
        assert_eq!(p.meta.name, "bang-luong-excel");
        assert_eq!(
            p.meta.description,
            "Hạch toán bảng lương từ tệp Excel. Dùng khi có tệp lương."
        );
        assert_eq!(p.meta.allowed_tools.len(), 3);
        assert_eq!(p.meta.version(), "1.2.0");
        assert!(p.body.starts_with("# Bảng lương"));
        let c = check(&p);
        assert!(c.errors.is_empty(), "{:?}", c.errors);
        assert!(c.warnings.iter().any(|w| w.contains("nháp")));
    }

    #[test]
    fn render_round_trips() {
        let p = parse_skill_md(S).unwrap();
        let again = parse_skill_md(&render(&p.meta, &p.body)).unwrap();
        assert_eq!(again, p);
    }

    #[test]
    fn list_form_and_errors() {
        let t = "---\nname: Bad_Name\ndescription: x\nallowed-tools:\n  - doc_excel\n  - chay_lenh\n---\nThân\n";
        let p = parse_skill_md(t).unwrap();
        assert_eq!(p.meta.allowed_tools, vec!["doc_excel", "chay_lenh"]);
        let c = check(&p);
        assert!(c.errors.iter().any(|e| e.contains("Bad_Name")));
        assert!(c.errors.iter().any(|e| e.contains("chay_lenh")));
        let none = parse_skill_md("---\nname: a\ndescription: b\n---\nx").unwrap();
        assert!(
            check(&none)
                .errors
                .iter()
                .any(|e| e.contains("allowed-tools"))
        );
        assert!(parse_skill_md("không có phần đầu").is_err());
    }

    #[test]
    fn names() {
        assert!(valid_name("hoa-don-mua-xml"));
        assert!(!valid_name("-a") && !valid_name("a--b") && !valid_name("A") && !valid_name(""));
    }
}
