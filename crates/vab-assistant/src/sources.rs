use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Default)]
pub struct Sources {
    map: BTreeMap<String, i64>,
    ambiguous: BTreeSet<String>,
    calc_seq: u32,
}

fn norm(k: &str) -> String {
    k.trim().trim_matches(['\'', '"', '`']).to_owned()
}

impl Sources {
    pub fn put(&mut self, key: &str, alias: Option<&str>, v: i64) {
        self.map.insert(norm(key), v);
        if let Some(a) = alias {
            let a = norm(a);
            if self.ambiguous.contains(&a) {
                return;
            }
            match self.map.get(&a) {
                Some(old) if *old != v => {
                    self.map.remove(&a);
                    self.ambiguous.insert(a);
                }
                _ => {
                    self.map.insert(a, v);
                }
            }
        }
    }

    pub fn get(&self, key: &str) -> Result<i64, String> {
        let k = norm(key);
        if let Some(v) = self.map.get(&k) {
            return Ok(*v);
        }
        if self.ambiguous.contains(&k) {
            return Err(format!(
                "Nguồn \"{k}\" có ở nhiều tệp: ghi kèm nhãn tệp, ví dụ T1:{k}."
            ));
        }
        let lk = k.to_lowercase();
        let hits: Vec<_> = self
            .map
            .iter()
            .filter(|(m, _)| m.to_lowercase() == lk)
            .collect();
        match hits.as_slice() {
            [(_, v)] => Ok(**v),
            _ => Err(format!(
                "Nguồn \"{k}\" chưa được đọc trong lượt này (đọc ô của tệp hoặc dùng công cụ tính trước)."
            )),
        }
    }

    pub fn next_calc(&mut self) -> String {
        self.calc_seq += 1;
        format!("KQ{}", self.calc_seq)
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aliases_and_ambiguity() {
        let mut s = Sources::default();
        s.put("T1:Luong!H45", Some("Luong!H45"), 100);
        assert_eq!(s.get("Luong!H45"), Ok(100));
        assert_eq!(s.get("luong!h45"), Ok(100));
        s.put("T2:Luong!H45", Some("Luong!H45"), 200);
        assert!(s.get("Luong!H45").unwrap_err().contains("nhiều tệp"));
        assert_eq!(s.get("T2:Luong!H45"), Ok(200));
        assert!(s.get("X!A1").is_err());
        assert_eq!(s.next_calc(), "KQ1");
    }
}
