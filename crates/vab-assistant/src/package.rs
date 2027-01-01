use crate::skill::{self, ParsedSkill, SkillCheck};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use vab_app::AppError;

const MAX_ENTRIES: usize = 500;
const MAX_TOTAL: usize = 20 * 1024 * 1024;

fn bad(m: impl Into<String>) -> AppError {
    AppError::bad_request("ai_package", m)
}

pub fn read_zip(bytes: &[u8]) -> Result<BTreeMap<String, Vec<u8>>, AppError> {
    if !bytes.starts_with(b"PK") {
        return Err(bad("Tệp không phải gói .zip."));
    }
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes))
        .map_err(|_| bad("Không đọc được gói .zip."))?;
    if z.len() > MAX_ENTRIES {
        return Err(bad("Gói có quá nhiều tệp."));
    }
    let mut out = BTreeMap::new();
    let mut total = 0usize;
    for i in 0..z.len() {
        let mut f = z
            .by_index(i)
            .map_err(|_| bad("Gói .zip bị hỏng hoặc có tệp mã hóa."))?;
        let name = f
            .name()
            .unwrap_or_else(|_| String::from_utf8_lossy(f.name_raw()))
            .replace('\\', "/");
        if f.is_dir() {
            continue;
        }
        if name.contains("..") || name.starts_with('/') || name.contains(':') {
            return Err(bad(format!("Đường dẫn không an toàn trong gói: {name}")));
        }
        if name.starts_with("__MACOSX/") || name.ends_with(".DS_Store") {
            continue;
        }
        let mut buf = Vec::new();
        (&mut f)
            .take((MAX_TOTAL - total + 1) as u64)
            .read_to_end(&mut buf)
            .map_err(|_| bad("Không giải nén được gói."))?;
        total += buf.len();
        if total > MAX_TOTAL {
            return Err(bad("Gói giải nén lớn quá 20 MB."));
        }
        out.insert(name, buf);
    }
    Ok(out)
}

pub fn write_zip(files: &BTreeMap<String, Vec<u8>>) -> Result<Vec<u8>, AppError> {
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opt = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (p, b) in files {
        z.start_file(p.as_str(), opt).map_err(AppError::internal)?;
        z.write_all(b).map_err(AppError::internal)?;
    }
    Ok(z.finish().map_err(AppError::internal)?.into_inner())
}

#[derive(Clone, Debug)]
pub struct SkillPackage {
    pub parsed: ParsedSkill,
    pub skill_md: String,
    pub files: BTreeMap<String, Vec<u8>>,
    pub check: SkillCheck,
}

pub fn skill_from_dir(
    dir_name: Option<&str>,
    files: &BTreeMap<String, Vec<u8>>,
) -> Result<SkillPackage, AppError> {
    let md = files
        .get("SKILL.md")
        .ok_or_else(|| bad("Gói kỹ năng thiếu tệp SKILL.md."))?;
    let text =
        String::from_utf8(md.clone()).map_err(|_| bad("SKILL.md không phải văn bản UTF-8."))?;
    let parsed = skill::parse_skill_md(&text).map_err(bad)?;
    let mut check = skill::check(&parsed);
    if let Some(d) = dir_name
        && d != parsed.meta.name
    {
        check.errors.push(format!(
            "Tên thư mục \"{d}\" phải trùng tên kỹ năng \"{}\".",
            parsed.meta.name
        ));
    }
    let mut extra = BTreeMap::new();
    for (p, b) in files {
        if p == "SKILL.md" {
            continue;
        }
        let lower = p.to_lowercase();
        if lower.starts_with("scripts/") {
            check.errors.push(
                "Gói có thư mục scripts/: VAB không chạy mã trong kỹ năng nên từ chối gói này."
                    .into(),
            );
            continue;
        }
        if let Some(r) = lower.strip_prefix("references/") {
            if !r.ends_with(".md") {
                check
                    .errors
                    .push(format!("references/ chỉ nhận tệp .md: {p}"));
                continue;
            }
            if std::str::from_utf8(b).is_err() {
                check.errors.push(format!("{p} không phải văn bản UTF-8."));
                continue;
            }
        } else if let Some(a) = lower.strip_prefix("assets/") {
            if !(a.ends_with(".json") || a.ends_with(".csv") || a.ends_with(".xlsx")) {
                check
                    .errors
                    .push(format!("assets/ chỉ nhận .json, .csv, .xlsx: {p}"));
                continue;
            }
        } else if lower == "license" || lower == "license.txt" || lower == "readme.md" {
        } else {
            check
                .errors
                .push(format!("Tệp không thuộc cấu trúc kỹ năng: {p}"));
            continue;
        }
        extra.insert(p.clone(), b.clone());
    }
    check.errors.dedup();
    Ok(SkillPackage {
        parsed,
        skill_md: text,
        files: extra,
        check,
    })
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct PluginManifest {
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub vab: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub tools: Vec<String>,
}

pub enum Package {
    Skill(Box<SkillPackage>),
    Plugin {
        manifest: PluginManifest,
        readme: String,
        skills: Vec<SkillPackage>,
        errors: Vec<String>,
    },
}

fn strip_common_root(
    files: BTreeMap<String, Vec<u8>>,
) -> (Option<String>, BTreeMap<String, Vec<u8>>) {
    let roots: std::collections::BTreeSet<&str> = files
        .keys()
        .map(|k| k.split('/').next().unwrap_or(""))
        .collect();
    if roots.len() == 1 && files.keys().all(|k| k.contains('/')) {
        let root = roots.into_iter().next().unwrap_or("").to_owned();
        let pre = format!("{root}/");
        let inner = files
            .into_iter()
            .map(|(k, v)| (k[pre.len()..].to_owned(), v))
            .collect();
        (Some(root), inner)
    } else {
        (None, files)
    }
}

pub fn read_package(bytes: &[u8]) -> Result<Package, AppError> {
    let all = read_zip(bytes)?;
    let (root, files) = if all.contains_key("SKILL.md") || all.contains_key("vab-plugin.json") {
        (None, all)
    } else {
        strip_common_root(all)
    };
    if let Some(m) = files.get("vab-plugin.json") {
        let manifest: PluginManifest = serde_json::from_slice(m)
            .map_err(|e| bad(format!("vab-plugin.json không hợp lệ: {e}")))?;
        let mut errors = Vec::new();
        if !skill::valid_name(&manifest.name) {
            errors.push(format!("Tên plugin \"{}\" không hợp lệ.", manifest.name));
        }
        if manifest.version.trim().is_empty() {
            errors.push("vab-plugin.json thiếu version.".into());
        }
        for t in &manifest.tools {
            if crate::tools::find(t).is_none() {
                errors.push(format!("Plugin cần công cụ \"{t}\" mà VAB không có."));
            }
        }
        let readme = files
            .get("README.md")
            .map(|b| String::from_utf8_lossy(b).into_owned())
            .unwrap_or_default();
        let mut groups: BTreeMap<String, BTreeMap<String, Vec<u8>>> = BTreeMap::new();
        for (p, b) in &files {
            if p == "vab-plugin.json" || p == "README.md" || p == "LICENSE" {
                continue;
            }
            match p.strip_prefix("skills/").and_then(|r| r.split_once('/')) {
                Some((dir, rest)) => {
                    groups
                        .entry(dir.to_owned())
                        .or_default()
                        .insert(rest.to_owned(), b.clone());
                }
                None => errors.push(format!("Tệp ngoài skills/ trong plugin: {p}")),
            }
        }
        if groups.is_empty() {
            errors.push("Plugin không có kỹ năng nào trong skills/.".into());
        }
        let mut skills = Vec::new();
        for (dir, fs) in &groups {
            let mut s = skill_from_dir(Some(dir), fs)?;
            for t in &s.parsed.meta.allowed_tools {
                if !manifest.tools.is_empty() && !manifest.tools.contains(t) {
                    s.check.warnings.push(format!(
                        "Kỹ năng dùng công cụ {t} chưa khai báo trong vab-plugin.json."
                    ));
                }
            }
            skills.push(s);
        }
        return Ok(Package::Plugin {
            manifest,
            readme,
            skills,
            errors,
        });
    }
    Ok(Package::Skill(Box::new(skill_from_dir(
        root.as_deref(),
        &files,
    )?)))
}

pub fn export_skill(
    name: &str,
    skill_md: &str,
    files: &BTreeMap<String, Vec<u8>>,
) -> Result<Vec<u8>, AppError> {
    let mut all = BTreeMap::new();
    all.insert(format!("{name}/SKILL.md"), skill_md.as_bytes().to_vec());
    for (p, b) in files {
        all.insert(format!("{name}/{p}"), b.clone());
    }
    write_zip(&all)
}

type SkillEntry = (String, String, BTreeMap<String, Vec<u8>>);

pub fn export_plugin(
    manifest: &PluginManifest,
    readme: &str,
    skills: &[SkillEntry],
) -> Result<Vec<u8>, AppError> {
    let mut all = BTreeMap::new();
    all.insert(
        "vab-plugin.json".to_owned(),
        serde_json::to_vec_pretty(manifest).map_err(AppError::internal)?,
    );
    if !readme.is_empty() {
        all.insert("README.md".to_owned(), readme.as_bytes().to_vec());
    }
    for (name, md, files) in skills {
        all.insert(format!("skills/{name}/SKILL.md"), md.as_bytes().to_vec());
        for (p, b) in files {
            all.insert(format!("skills/{name}/{p}"), b.clone());
        }
    }
    write_zip(&all)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MD: &str =
        "---\nname: thu-nghiem\ndescription: Thử\nallowed-tools: doc_excel\n---\nBước 1.\n";

    fn zip_of(items: &[(&str, &str)]) -> Vec<u8> {
        let m = items
            .iter()
            .map(|(k, v)| (k.to_string(), v.as_bytes().to_vec()))
            .collect();
        write_zip(&m).unwrap()
    }

    #[test]
    fn skill_package_round_trip_and_scripts_are_refused() {
        let z = zip_of(&[
            ("thu-nghiem/SKILL.md", MD),
            ("thu-nghiem/references/a.md", "# A"),
        ]);
        let Package::Skill(s) = read_package(&z).unwrap() else {
            panic!()
        };
        assert!(s.check.errors.is_empty(), "{:?}", s.check.errors);
        assert_eq!(s.files.len(), 1);
        let again = export_skill("thu-nghiem", &s.skill_md, &s.files).unwrap();
        let Package::Skill(s2) = read_package(&again).unwrap() else {
            panic!()
        };
        assert_eq!(s2.parsed, s.parsed);

        let z = zip_of(&[("SKILL.md", MD), ("scripts/run.py", "print(1)")]);
        let Package::Skill(s) = read_package(&z).unwrap() else {
            panic!()
        };
        assert!(s.check.errors.iter().any(|e| e.contains("scripts/")));
        let z = zip_of(&[("SKILL.md", MD), ("references/x.html", "<b>")]);
        let Package::Skill(s) = read_package(&z).unwrap() else {
            panic!()
        };
        assert!(!s.check.errors.is_empty());
        let z = zip_of(&[("khac/SKILL.md", MD)]);
        let Package::Skill(s) = read_package(&z).unwrap() else {
            panic!()
        };
        assert!(s.check.errors.iter().any(|e| e.contains("thư mục")));
        assert!(read_zip(&zip_of(&[("../x", "a")])).is_err());
    }

    #[test]
    fn plugin_package() {
        let m = r#"{"name":"thu","version":"1.0.0","vab":">=0.3.0","tools":["doc_excel"]}"#;
        let z = zip_of(&[
            ("vab-plugin.json", m),
            ("README.md", "x"),
            ("skills/thu-nghiem/SKILL.md", MD),
        ]);
        let Package::Plugin {
            manifest,
            skills,
            errors,
            ..
        } = read_package(&z).unwrap()
        else {
            panic!()
        };
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(manifest.name, "thu");
        assert_eq!(skills.len(), 1);
        let out = export_plugin(
            &manifest,
            "x",
            &[("thu-nghiem".into(), MD.into(), BTreeMap::new())],
        )
        .unwrap();
        assert!(matches!(
            read_package(&out).unwrap(),
            Package::Plugin { .. }
        ));
    }
}
