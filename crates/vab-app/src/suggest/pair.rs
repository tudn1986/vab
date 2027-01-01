use super::{PastLine, name_key};

#[derive(Clone, Debug, Default)]
pub struct OldLine {
    pub code: String,
    pub name: String,
    pub unit: String,
    pub qty: f64,
    pub unit_price: f64,
    pub net: i64,
    pub vat_code: String,
}

#[derive(Clone, Debug, Default)]
pub struct Paired {
    pub lines: Vec<PastLine>,
    pub matched: usize,
    pub total: usize,
}

fn vat_ok(o: &OldLine, p: &PastLine) -> bool {
    p.vat_code.is_empty() || o.vat_code.is_empty() || p.vat_code == o.vat_code
}

fn attach(p: &mut PastLine, o: &OldLine) {
    if p.seller_name.is_empty() {
        p.seller_code = o.code.clone();
        p.seller_name = o.name.clone();
        p.seller_unit = o.unit.clone();
        p.seller_qty = o.qty;
        p.seller_price = o.unit_price;
    }
    p.portal = true;
}

fn score(o: &OldLine, p: &PastLine, seller: &str) -> u32 {
    let (a, b) = (name_key(&o.name, seller), name_key(p.shown_name(), seller));
    let mut s = if a.same(&b) { 1000 } else { a.overlap(&b) * 5 };
    if o.qty > 0.0 && p.qty > 0.0 && (o.qty - p.qty).abs() < 1e-6 {
        s += 100;
    }
    s
}

pub fn pair_lines(old: &[OldLine], vouchers: Vec<PastLine>, seller: &str) -> Paired {
    let mut v = vouchers;
    let mut old_used = vec![false; old.len()];
    let mut used = vec![false; v.len()];
    let mut cand: Vec<(u32, usize, usize)> = Vec::new();
    for (i, o) in old.iter().enumerate() {
        for (j, p) in v.iter().enumerate() {
            if o.net == p.net && o.net > 0 && vat_ok(o, p) {
                cand.push((score(o, p, seller), i, j));
            }
        }
    }
    cand.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    for (_, i, j) in cand {
        if !old_used[i] && !used[j] {
            old_used[i] = true;
            used[j] = true;
            attach(&mut v[j], &old[i]);
        }
    }
    let mut extra = Vec::new();
    for j in 0..v.len() {
        if used[j] {
            continue;
        }
        let group: Vec<usize> = (0..old.len())
            .filter(|&i| !old_used[i] && vat_ok(&old[i], &v[j]))
            .collect();
        let all: Vec<usize> = (0..old.len()).filter(|&i| !old_used[i]).collect();
        let pick = [group, all]
            .into_iter()
            .find(|g| g.len() > 1 && g.iter().map(|&i| old[i].net).sum::<i64>() == v[j].net);
        if let Some(g) = pick {
            used[j] = true;
            for (k, &i) in g.iter().enumerate() {
                old_used[i] = true;
                let mut c = v[j].clone();
                c.merged = true;
                c.seller_name.clear();
                attach(&mut c, &old[i]);
                if k == 0 {
                    v[j] = c;
                } else {
                    extra.push(c);
                }
            }
        }
    }
    for i in 0..old.len() {
        if old_used[i] {
            continue;
        }
        let g: Vec<usize> = (0..v.len())
            .filter(|&j| !used[j] && vat_ok(&old[i], &v[j]))
            .collect();
        if g.len() > 1 && g.iter().map(|&j| v[j].net).sum::<i64>() == old[i].net {
            old_used[i] = true;
            for j in g {
                used[j] = true;
                attach(&mut v[j], &old[i]);
                v[j].split = true;
                v[j].seller_qty = 0.0;
            }
        }
    }
    v.extend(extra);
    Paired {
        matched: old_used.iter().filter(|x| **x).count(),
        total: old.len(),
        lines: v,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn o(name: &str, net: i64, qty: f64) -> OldLine {
        OldLine {
            name: name.into(),
            net,
            qty,
            vat_code: "10".into(),
            unit: "thùng".into(),
            ..Default::default()
        }
    }
    fn p(desc: &str, net: i64, acc: &str) -> PastLine {
        PastLine {
            voucher_id: "v".into(),
            desc: desc.into(),
            net,
            account: Some(acc.into()),
            vat_code: "10".into(),
            ..Default::default()
        }
    }

    #[test]
    fn equal_amounts_are_told_apart_by_name() {
        let r = pair_lines(
            &[o("Cáp mạng", 100, 1.0), o("Đầu bấm", 100, 5.0)],
            vec![p("dau bam", 100, "6427"), p("cap mang", 100, "242")],
            "",
        );
        assert_eq!(r.matched, 2);
        assert_eq!(
            (
                r.lines[0].seller_name.as_str(),
                r.lines[1].seller_name.as_str()
            ),
            ("Đầu bấm", "Cáp mạng")
        );
    }

    #[test]
    fn a_merged_voucher_line_gives_only_the_account_to_each_invoice_line() {
        let r = pair_lines(
            &[o("A1", 60, 1.0), o("B1", 40, 1.0)],
            vec![p("Mua đồ", 100, "6427")],
            "",
        );
        assert_eq!((r.matched, r.lines.len()), (2, 2));
        assert!(r.lines.iter().all(|l| l.merged && l.portal));
        assert_eq!(r.lines[1].seller_name, "B1");
    }

    #[test]
    fn a_split_invoice_line_keeps_both_ways() {
        let r = pair_lines(
            &[o("Điện", 100, 9.0)],
            vec![p("Điện VP", 60, "6427"), p("Điện BH", 40, "6417")],
            "",
        );
        assert_eq!(r.matched, 1);
        assert!(r.lines.iter().all(|l| l.split && l.seller_name == "Điện"));
    }

    #[test]
    fn nothing_is_guessed_when_amounts_do_not_meet() {
        let r = pair_lines(&[o("Điện", 100, 9.0)], vec![p("Điện VP", 61, "6427")], "");
        assert_eq!(r.matched, 0);
        assert!(!r.lines[0].portal && r.lines[0].seller_name.is_empty());
    }
}
