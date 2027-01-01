use serde::{Deserialize, Serialize};
use time::Date;
use vab_domain::dates::serde_date;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ProductionLine {
    pub item: String,
    #[serde(default)]
    pub item_name: String,
    pub qty: String,
    #[serde(default)]
    pub coef: String,
    #[serde(default)]
    pub warehouse: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct ProductionOrderInput {
    #[serde(default)]
    pub code: String,
    pub name: String,
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-12-01")]
    pub date: Date,
    #[serde(default)]
    pub due_date: String,
    #[serde(default)]
    pub note: String,
    pub lines: Vec<ProductionLine>,
}

#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ProductionOrder {
    pub id: i64,
    pub dim_id: String,
    pub code: String,
    pub name: String,
    pub date: String,
    pub due_date: String,
    pub status: String,
    pub note: String,
    pub lines: Vec<ProductionLine>,
    pub opening_wip: i64,
    pub cost: i64,
    pub finished: i64,
    pub runs: i64,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct ProductionStatusInput {
    pub status: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct OpeningWipLine {
    pub kind: String,
    pub code: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub account: String,
    #[serde(default)]
    pub material: i64,
    #[serde(default)]
    pub labor: i64,
    #[serde(default)]
    pub machine: i64,
    #[serde(default)]
    pub overhead: i64,
}

impl OpeningWipLine {
    pub fn total(&self) -> i64 {
        [self.labor, self.machine, self.overhead]
            .iter()
            .fold(self.material, |t, n| t.saturating_add(*n))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct OpeningWipCheck {
    pub account: String,
    pub detail: i64,
    pub opening: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct OpeningWip {
    pub lines: Vec<OpeningWipLine>,
    pub checks: Vec<OpeningWipCheck>,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct OpeningWipInput {
    pub lines: Vec<OpeningWipLine>,
}

pub const WIP_KINDS: [&str; 3] = ["cost_object", "project", "contract"];

pub fn check_lines(lines: &[ProductionLine]) -> Option<String> {
    if lines.is_empty() {
        return Some("Lệnh sản xuất cần ít nhất một thành phẩm.".into());
    }
    if lines.len() > 200 {
        return Some("Lệnh sản xuất tối đa 200 thành phẩm.".into());
    }
    let mut seen = std::collections::HashSet::new();
    for (i, l) in lines.iter().enumerate() {
        let n = i + 1;
        if l.item.trim().is_empty() {
            return Some(format!("Dòng {n}: chưa chọn thành phẩm."));
        }
        if !seen.insert(l.item.trim().to_lowercase()) {
            return Some(format!(
                "Dòng {n}: thành phẩm {} đã có ở dòng trước.",
                l.item.trim()
            ));
        }
        if !positive(&l.qty) {
            return Some(format!(
                "Dòng {n}: số lượng phải là số lớn hơn 0, tối đa 4 chữ số lẻ."
            ));
        }
        if !l.coef.trim().is_empty() && !positive(&l.coef) {
            return Some(format!(
                "Dòng {n}: hệ số phải là số lớn hơn 0, tối đa 4 chữ số lẻ."
            ));
        }
    }
    None
}

fn positive(s: &str) -> bool {
    let s = s.trim();
    let mut parts = s.splitn(2, '.');
    let int = parts.next().unwrap_or("");
    let frac = parts.next().unwrap_or("");
    !int.is_empty()
        && int.bytes().all(|b| b.is_ascii_digit())
        && frac.len() <= 4
        && frac.bytes().all(|b| b.is_ascii_digit())
        && s.bytes().any(|b| (b'1'..=b'9').contains(&b))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l(item: &str, qty: &str, coef: &str) -> ProductionLine {
        ProductionLine {
            item: item.into(),
            qty: qty.into(),
            coef: coef.into(),
            ..Default::default()
        }
    }

    #[test]
    fn lines_are_checked() {
        assert!(check_lines(&[]).is_some());
        assert!(
            check_lines(&[l("A", "10", ""), l("a", "1", "")])
                .unwrap()
                .contains("đã có")
        );
        assert!(check_lines(&[l("A", "0", "")]).is_some());
        assert!(check_lines(&[l("A", "1.23456", "")]).is_some());
        assert!(check_lines(&[l("A", "-1", "")]).is_some());
        assert!(check_lines(&[l("A", "2", "0")]).is_some());
        assert_eq!(check_lines(&[l("A", "10", ""), l("B", "0.5", "1.2")]), None);
    }

    #[test]
    fn wip_total() {
        let w = OpeningWipLine {
            material: 1,
            labor: 2,
            machine: 3,
            overhead: 4,
            ..Default::default()
        };
        assert_eq!(w.total(), 10);
    }
}
