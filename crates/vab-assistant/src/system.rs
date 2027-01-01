use crate::package::PluginManifest;
use crate::skill::{self, ParsedSkill};

pub const PLUGIN_NAME: &str = "ke-toan-co-ban-tt99";
pub const PLUGIN_VERSION: &str = "1.0.0";

macro_rules! sk {
    ($n:literal) => {
        (
            $n,
            include_str!(concat!(
                "system/ke-toan-co-ban-tt99/skills/",
                $n,
                "/SKILL.md"
            )),
        )
    };
}

pub const SKILLS: &[(&str, &str)] = &[
    sk!("hoa-don-mua-xml"),
    sk!("hoa-don-ban-xml"),
    sk!("bang-luong-excel"),
    sk!("bhxh-c12ts"),
    sk!("sao-ke-ngan-hang"),
    sk!("ra-soat-cuoi-thang"),
    sk!("giai-thich-so-lieu"),
];

pub const README: &str = "# Kế toán cơ bản TT99\n\nBảy kỹ năng đi kèm VAB: nhập hóa đơn mua vào và bán ra từ XML, \
hạch toán bảng lương Excel, đối chiếu C12-TS, hạch toán sao kê ngân hàng, rà soát cuối tháng và giải thích số liệu.\n\
Kỹ năng chỉ lập bản xem trước và chứng từ nháp; chứng từ do người dùng duyệt và ghi sổ.\n";

pub fn manifest() -> PluginManifest {
    let mut tools: Vec<String> = Vec::new();
    for (_, md) in SKILLS {
        if let Ok(p) = skill::parse_skill_md(md) {
            for t in p.meta.allowed_tools {
                if !tools.contains(&t) {
                    tools.push(t);
                }
            }
        }
    }
    PluginManifest {
        name: PLUGIN_NAME.into(),
        version: PLUGIN_VERSION.into(),
        vab: ">=0.3.0".into(),
        description: "Kế toán cơ bản theo Thông tư 99: hóa đơn, lương, bảo hiểm, ngân hàng, rà soát, giải thích số liệu."
            .into(),
        tools,
    }
}

pub fn parsed() -> Vec<(&'static str, &'static str, ParsedSkill)> {
    SKILLS
        .iter()
        .map(|(n, md)| {
            (
                *n,
                *md,
                skill::parse_skill_md(md).expect("system skill parses"),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::package::{Package, export_plugin, read_package};
    use std::collections::BTreeMap;

    #[test]
    fn system_skills_pass_checks_and_round_trip_as_plugin() {
        for (n, _, p) in parsed() {
            let c = skill::check(&p);
            assert!(c.errors.is_empty(), "{n}: {:?}", c.errors);
            assert_eq!(p.meta.name, n);
            assert_eq!(p.meta.version(), "1.0.0", "{n}");
        }
        let skills: Vec<_> = SKILLS
            .iter()
            .map(|(n, md)| (n.to_string(), md.to_string(), BTreeMap::new()))
            .collect();
        let zip = export_plugin(&manifest(), README, &skills).unwrap();
        match read_package(&zip).unwrap() {
            Package::Plugin {
                manifest: m,
                skills,
                errors,
                ..
            } => {
                assert!(errors.is_empty(), "{errors:?}");
                assert_eq!(m.name, PLUGIN_NAME);
                assert_eq!(skills.len(), 7);
                for s in skills {
                    assert!(s.check.errors.is_empty(), "{:?}", s.check.errors);
                    assert!(
                        s.check
                            .warnings
                            .iter()
                            .all(|w| !w.contains("chưa khai báo"))
                    );
                }
            }
            Package::Skill(_) => panic!("expected plugin"),
        }
    }
}
