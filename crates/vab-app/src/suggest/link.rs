use super::*;
use std::collections::HashMap;

pub const NEAR_DAYS: i64 = 45;
pub const MAX_OLD: usize = 50;

#[derive(Clone, Debug, Default)]
pub struct PastVoucher {
    pub id: String,
    pub no: String,
    pub date: String,
    pub visible: bool,
    pub trade: bool,
    pub awaiting: bool,
    pub seller: Seller,
    pub invoices: Vec<(String, String)>,
    pub net: i64,
    pub gross: i64,
    pub head: Option<PastHead>,
    pub lines: Vec<PastLine>,
}

#[derive(Clone, Debug, Default)]
pub struct OldInvoice {
    pub series: String,
    pub number: String,
    pub date: String,
    pub gross: i64,
    pub void: bool,
    pub lines: Vec<OldLine>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize, utoipa::ToSchema)]
pub struct ConfirmedLink {
    pub series: String,
    pub number: String,
    pub voucher_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct MaybeLink {
    pub series: String,
    pub number: String,
    pub issue_date: String,
    pub gross_amount: i64,
    pub voucher_id: String,
    pub voucher_no: String,
    pub voucher_date: String,
    pub trade: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct PortalStats {
    pub invoices: usize,
    pub linked: usize,
    pub unbooked: usize,
    pub void: usize,
    pub lines: usize,
    pub paired: usize,
}

#[derive(Clone, Debug, Default)]
pub struct Linked {
    pub lines: Vec<PastLine>,
    pub maybe: Vec<MaybeLink>,
    pub stats: PortalStats,
}

pub fn inv_key(series: &str, number: &str) -> (String, String) {
    (
        series.trim().to_owned(),
        number.trim().trim_start_matches('0').to_owned(),
    )
}

fn days_apart(a: &str, b: &str) -> Option<i64> {
    let (a, b) = (
        vab_domain::dates::parse_date(a).ok()?,
        vab_domain::dates::parse_date(b).ok()?,
    );
    Some((a - b).whole_days().abs())
}

fn looks_like(v: &PastVoucher, gross: i64, date: &str) -> bool {
    v.visible
        && v.seller == Seller::Same
        && v.invoices.is_empty()
        && gross > 0
        && v.gross == gross
        && days_apart(&v.date, date).is_some_and(|d| d <= NEAR_DAYS)
}

pub fn link(
    vouchers: Vec<PastVoucher>,
    old: &[OldInvoice],
    confirmed: &[ConfirmedLink],
    seller: &str,
) -> Linked {
    let mut out = Linked {
        stats: PortalStats {
            invoices: old.len(),
            ..Default::default()
        },
        ..Default::default()
    };
    let mut by_inv: HashMap<(String, String), Vec<usize>> = HashMap::new();
    for (i, v) in vouchers
        .iter()
        .enumerate()
        .filter(|(_, v)| v.seller == Seller::Same)
    {
        for k in &v.invoices {
            by_inv.entry(k.clone()).or_default().push(i);
        }
    }
    let mut clusters: Vec<(Vec<usize>, BTreeSet<usize>)> = Vec::new();
    let mut dropped: BTreeSet<usize> = BTreeSet::new();
    for (n, o) in old.iter().enumerate() {
        let k = inv_key(&o.series, &o.number);
        let mut vs: BTreeSet<usize> = by_inv.get(&k).into_iter().flatten().copied().collect();
        if o.void {
            out.stats.void += 1;
            dropped.extend(vs);
            continue;
        }
        if vs.is_empty() {
            for c in confirmed
                .iter()
                .filter(|c| inv_key(&c.series, &c.number) == k)
            {
                vs.extend(
                    vouchers
                        .iter()
                        .position(|v| v.id == c.voucher_id && looks_like(v, o.gross, &o.date)),
                );
            }
        }
        if vs.is_empty() {
            out.stats.unbooked += 1;
            out.maybe.extend(
                vouchers
                    .iter()
                    .filter(|v| looks_like(v, o.gross, &o.date))
                    .take(3)
                    .map(|v| MaybeLink {
                        series: o.series.clone(),
                        number: o.number.clone(),
                        issue_date: o.date.clone(),
                        gross_amount: o.gross,
                        voucher_id: v.id.clone(),
                        voucher_no: v.no.clone(),
                        voucher_date: v.date.clone(),
                        trade: v.trade,
                    }),
            );
            continue;
        }
        out.stats.linked += 1;
        let mut c = (vec![n], vs);
        let mut keep = Vec::new();
        for x in clusters.drain(..) {
            if x.1.is_disjoint(&c.1) {
                keep.push(x);
            } else {
                c.0.extend(x.0);
                c.1.extend(x.1);
            }
        }
        keep.push(c);
        clusters = keep;
    }
    let mut vs: Vec<Option<PastVoucher>> = vouchers.into_iter().map(Some).collect();
    for d in dropped {
        vs[d] = None;
    }
    for (inv, set) in clusters {
        let lines: Vec<OldLine> = inv
            .iter()
            .flat_map(|&i| old[i].lines.iter().cloned())
            .collect();
        let past: Vec<PastLine> = set
            .iter()
            .filter_map(|&i| vs[i].take())
            .flat_map(|v| {
                let no = inv
                    .iter()
                    .map(|&i| old[i].number.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
                v.lines.into_iter().map(move |mut l| {
                    if l.invoice_no.is_empty() {
                        l.invoice_no = no.clone();
                    }
                    l
                })
            })
            .collect();
        let p = pair_lines(&lines, past, seller);
        out.stats.lines += p.total;
        out.stats.paired += p.matched;
        out.lines.extend(p.lines);
    }
    out.lines
        .extend(vs.into_iter().flatten().flat_map(|v| v.lines));
    out
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct RelatedVoucher {
    pub kind: String,
    pub voucher_id: String,
    pub voucher_no: String,
    pub date: String,
    pub amount: i64,
    pub trade: bool,
    pub reason: String,
}

pub fn related(vouchers: &[PastVoucher], net: i64, gross: i64, date: &str) -> Vec<RelatedVoucher> {
    let mk = |v: &PastVoucher, kind: &str| RelatedVoucher {
        kind: kind.into(),
        voucher_id: v.id.clone(),
        voucher_no: v.no.clone(),
        date: v.date.clone(),
        amount: v.gross,
        trade: v.trade,
        reason: String::new(),
    };
    let own = || {
        vouchers
            .iter()
            .filter(|v| v.seller == Seller::Same && v.visible)
    };
    let mut out: Vec<RelatedVoucher> = own()
        .filter(|v| v.awaiting && net > 0 && (v.net == net || v.gross == gross))
        .map(|v| mk(v, "awaiting"))
        .collect();
    out.extend(
        own()
            .filter(|v| !v.awaiting && looks_like(v, gross, date))
            .map(|v| mk(v, "maybe")),
    );
    out.sort_by(|a, b| a.kind.cmp(&b.kind).then(b.date.cmp(&a.date)));
    out.truncate(10);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn v(id: &str, inv: &[(&str, &str)], gross: i64, line: &str) -> PastVoucher {
        PastVoucher {
            id: id.into(),
            no: id.into(),
            date: "2026-10-10".into(),
            visible: true,
            invoices: inv.iter().map(|(a, b)| inv_key(a, b)).collect(),
            net: gross,
            gross,
            lines: vec![PastLine {
                voucher_id: id.into(),
                net: gross,
                desc: line.into(),
                account: Some("6427".into()),
                ..Default::default()
            }],
            ..Default::default()
        }
    }
    fn o(no: &str, gross: i64, name: &str) -> OldInvoice {
        OldInvoice {
            series: "C26TAA".into(),
            number: no.into(),
            date: "2026-10-01".into(),
            gross,
            void: false,
            lines: vec![OldLine {
                name: name.into(),
                net: gross,
                ..Default::default()
            }],
        }
    }

    #[test]
    fn invoices_link_by_series_and_number_without_leading_zeros() {
        let r = link(
            vec![v("a", &[("C26TAA", "00000118")], 100, "Chi phí")],
            &[o("118", 100, "Cáp mạng")],
            &[],
            "",
        );
        assert_eq!((r.stats.linked, r.stats.paired, r.stats.lines), (1, 1, 1));
        assert_eq!(
            (r.lines[0].seller_name.as_str(), r.lines[0].portal),
            ("Cáp mạng", true)
        );
    }

    #[test]
    fn one_invoice_on_two_vouchers_links_to_both() {
        let r = link(
            vec![
                v("a", &[("C26TAA", "1")], 60, "x"),
                v("b", &[("C26TAA", "1")], 40, "y"),
            ],
            &[o("1", 100, "Điện")],
            &[],
            "",
        );
        assert_eq!(
            r.lines
                .iter()
                .filter(|l| l.split && l.seller_name == "Điện")
                .count(),
            2
        );
    }

    #[test]
    fn a_voucher_without_a_number_waits_for_a_yes() {
        let vs = || vec![v("a", &[], 100, "Chi phí")];
        let old = [o("7", 100, "Cáp mạng")];
        let r = link(vs(), &old, &[], "");
        assert_eq!(
            (r.stats.unbooked, r.maybe.len(), r.lines[0].portal),
            (1, 1, false)
        );
        let yes = ConfirmedLink {
            series: "C26TAA".into(),
            number: "7".into(),
            voucher_id: "a".into(),
        };
        let r = link(vs(), &old, std::slice::from_ref(&yes), "");
        assert_eq!(
            (r.stats.linked, r.maybe.len(), r.lines[0].portal),
            (1, 0, true)
        );
        let r = link(vs(), &[o("7", 99, "Cáp mạng")], &[yes], "");
        assert_eq!(r.stats.linked, 0);
    }

    #[test]
    fn a_replaced_invoice_takes_its_voucher_out() {
        let mut x = o("1", 100, "Điện");
        x.void = true;
        let r = link(vec![v("a", &[("C26TAA", "1")], 100, "x")], &[x], &[], "");
        assert!(r.lines.is_empty() && r.stats.void == 1);
    }

    #[test]
    fn related_vouchers_need_the_same_amount_and_a_near_date() {
        let mut w = v("w", &[], 100, "x");
        w.awaiting = true;
        w.gross = 110;
        let vs = [
            v("a", &[], 110, "x"),
            v("b", &[], 111, "x"),
            v("c", &[("K", "1")], 110, "x"),
            w,
        ];
        let r = related(&vs, 100, 110, "2026-11-01");
        assert_eq!(
            r.iter()
                .map(|x| (x.kind.as_str(), x.voucher_no.as_str()))
                .collect::<Vec<_>>(),
            [("awaiting", "w"), ("maybe", "a")]
        );
        assert_eq!(
            related(&vs, 100, 110, "2027-01-01").len(),
            1,
            "chỉ còn phiếu chờ hóa đơn"
        );
    }
}
