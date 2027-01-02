use super::{CheckResult, Snapshot, StatementSource, grouped, under};
use std::collections::{BTreeMap, BTreeSet};
use time::Date;
use time::macros::date;
use vab_app::AppError;
use vab_app::ledger_read::LedgerRead;

type Row = (String, Option<String>, i64, i64);

pub(super) type LaiDaTra = BTreeMap<(String, String), i64>;

const TIEN: [&str; 3] = ["111", "112", "113"];
const CU: &str = "635CU";
const LAI: &str = "335LV";

#[derive(Default)]
pub(super) struct NhomTk {
    tdt: Vec<String>,
    di_vay: Vec<String>,
    lai_335: Vec<String>,
    dong_tien: bool,
}

fn ten_di_vay(name: &str) -> bool {
    let n = name.to_lowercase();
    ["đi vay", "lãi vay", "lãi tiền vay"]
        .iter()
        .any(|x| n.contains(x))
}

fn thuoc(code: &str, list: &[String]) -> bool {
    list.iter().any(|p| under(code, p))
}

fn goc<'a>(codes: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let sorted: BTreeSet<&str> = codes.collect();
    for c in sorted {
        if !thuoc(c, &out) {
            out.push(c.to_owned());
        }
    }
    out
}

impl NhomTk {
    pub(super) async fn load<R: LedgerRead>(ledger: &R, code: &str) -> Result<Self, AppError> {
        if !matches!(code, "B02" | "B03" | "B03G") {
            return Ok(Self::default());
        }
        let accounts = ledger.accounts().await?;
        let classes = ledger.account_term_classes().await?;
        let named = |base: &str| {
            goc(accounts
                .iter()
                .filter(|a| a.code != base && under(&a.code, base) && ten_di_vay(&a.name))
                .map(|a| a.code.as_str()))
        };
        let mut di_vay = named("635");
        if di_vay.is_empty() {
            di_vay = accounts
                .iter()
                .filter(|a| {
                    let n = a.name.to_lowercase();
                    a.code == "6351" && !n.contains("tỷ giá") && !n.contains("tỉ giá")
                })
                .map(|a| a.code.clone())
                .collect();
        }
        Ok(Self {
            tdt: goc(classes
                .iter()
                .filter(|(c, k)| k == "cash_eq" && under(c, "128"))
                .map(|(c, _)| c.as_str())),
            di_vay,
            lai_335: named("335"),
            dong_tien: code != "B02",
        })
    }

    fn tien(&self) -> impl Iterator<Item = &str> {
        TIEN.into_iter().chain(self.tdt.iter().map(String::as_str))
    }

    fn la_tien(&self, code: &str) -> bool {
        self.tien().any(|t| under(code, t))
    }

    fn la_di_vay(&self, code: &str) -> bool {
        if self.di_vay.is_empty() {
            under(code, "635")
        } else {
            code == "635" || code == CU || thuoc(code, &self.di_vay)
        }
    }

    pub(super) async fn lai_da_tra<R: LedgerRead>(
        &self,
        ledger: &R,
        from: Date,
        to: Date,
    ) -> Result<LaiDaTra, AppError> {
        const DAU: Date = date!(1900 - 01 - 01);
        if !self.dong_tien {
            return Ok(BTreeMap::new());
        }
        struct Dong {
            code: String,
            contra: Option<String>,
            debit: bool,
            amount: i64,
            entry: i64,
            day: String,
        }
        let mut all: Vec<Dong> = Vec::new();
        for l in ledger.ledger_lines("335", DAU, to, false).await? {
            all.push(Dong {
                code: l.account_code,
                contra: l.contra_code,
                debit: l.debit_side,
                amount: l.amount,
                entry: l.entry_no,
                day: l.posting_date,
            });
        }
        if all.is_empty() {
            return Ok(BTreeMap::new());
        }
        type Khoa = (i64, String, Option<String>, bool, i64);
        type Nhom = (String, String);
        let mut objects: BTreeMap<Khoa, Vec<String>> = BTreeMap::new();
        let mut opening: BTreeMap<Nhom, i64> = BTreeMap::new();
        for b in ledger.opening_code_balances(DAU, to).await? {
            if under(&b.code, "335") {
                *opening.entry((b.code, String::new())).or_default() += b.net;
            }
        }
        for l in ledger.object_lines("335", None, to, false).await? {
            if l.entry_kind == "opening" {
                let net = if l.debit_side { l.amount } else { -l.amount };
                *opening
                    .entry((l.account_code.clone(), String::new()))
                    .or_default() -= net;
                *opening.entry((l.account_code, l.object_code)).or_default() += net;
            } else {
                objects
                    .entry((
                        l.entry_no,
                        l.account_code,
                        l.contra_code,
                        l.debit_side,
                        l.amount,
                    ))
                    .or_default()
                    .push(l.object_code);
            }
        }
        #[derive(Default)]
        struct Trich {
            lai: bool,
            khac: bool,
        }
        let mut nhom: BTreeMap<Nhom, Trich> = BTreeMap::new();
        let mut tra: BTreeMap<(Nhom, String), i64> = BTreeMap::new();
        let (d1, d2) = (
            vab_domain::dates::format_date(from),
            vab_domain::dates::format_date(to),
        );
        for d in all {
            let key = (d.entry, d.code.clone(), d.contra.clone(), d.debit, d.amount);
            let object = objects.get_mut(&key).and_then(Vec::pop).unwrap_or_default();
            let g = (d.code, object);
            match (&d.contra, d.debit) {
                (Some(c), true) if self.la_tien(c) => {
                    if d.day >= d1 && d.day <= d2 {
                        *tra.entry((g, c.clone())).or_default() += d.amount;
                    }
                }
                (Some(c), false) if self.la_tien(c) || under(c, "335") => {}
                (Some(c), false) if self.la_di_vay(c) => nhom.entry(g).or_default().lai = true,
                (_, false) => nhom.entry(g).or_default().khac = true,
                _ => {}
            }
        }
        let mut lai: LaiDaTra = BTreeMap::new();
        let mut tong: LaiDaTra = BTreeMap::new();
        for (((code, object), cash), amount) in tra {
            let g = (code.clone(), object);
            let la_lai = thuoc(&code, &self.lai_335)
                || (opening.get(&g).copied().unwrap_or(0) == 0
                    && nhom.get(&g).is_some_and(|t| t.lai && !t.khac));
            let k = (code, cash);
            *tong.entry(k.clone()).or_default() += amount;
            if la_lai {
                *lai.entry(k).or_default() += amount;
            }
        }
        let (mut muc04, mut khac): (LaiDaTra, LaiDaTra) = (BTreeMap::new(), BTreeMap::new());
        for t in ledger.cash_item_turnover(from, to).await? {
            if let Some(c) = t.contra.filter(|c| under(c, "335") && t.credit != 0) {
                let m = if t.b03 == "04" { &mut muc04 } else { &mut khac };
                *m.entry((c, t.code)).or_default() += t.credit;
            }
        }
        let of = |m: &LaiDaTra, k: &(String, String)| m.get(k).copied().unwrap_or(0);
        Ok(tong
            .iter()
            .map(|(k, n)| {
                let nhan = of(&lai, k).min(n - of(&khac, k)).max(of(&muc04, k));
                (k.clone(), nhan.min(*n))
            })
            .filter(|(_, n)| *n > 0)
            .collect())
    }

    pub(super) fn ap_dung(&self, s: &mut Snapshot, lai: &LaiDaTra) {
        if !self.di_vay.is_empty() {
            for rows in [&mut s.turnover, &mut s.fx, &mut s.disposal, &mut s.tagged] {
                for r in rows.iter_mut() {
                    if r.0 == "635" {
                        CU.clone_into(&mut r.0);
                    }
                    if r.1.as_deref() == Some("635") {
                        r.1 = Some(CU.to_owned());
                    }
                }
            }
        }
        if !self.dong_tien {
            return;
        }
        let mut rows = Vec::new();
        for (r, b) in std::mem::take(&mut s.tagged)
            .into_iter()
            .zip(std::mem::take(&mut s.tagged_b03))
        {
            if !r.1.as_deref().is_some_and(|c| self.la_tien(c)) {
                rows.push((r, b));
            }
        }
        for (mut r, b) in rows {
            if b == "04" && r.3 != 0 && r.1.as_deref().is_some_and(|c| under(c, "335")) {
                r.1 = Some(LAI.to_owned());
            }
            s.tagged.push(r);
            s.tagged_b03.push(b);
        }
        for ((code, cash), n) in lai {
            chuyen(&mut s.turnover, code, cash, *n, true);
            chuyen(&mut s.turnover, code, cash, *n, false);
        }
    }

    pub(super) fn dich(&self, src: &str) -> String {
        let mut out = String::new();
        let mut rest = src;
        while let Some(open) = rest.find('(') {
            let head = &rest[..open];
            let at = head
                .rfind(|c: char| !c.is_ascii_alphanumeric())
                .map_or(0, |i| i + 1);
            let (Some(len), false) = (rest[open..].find(')'), at == open) else {
                out.push_str(&rest[..=open]);
                rest = &rest[open + 1..];
                continue;
            };
            out.push_str(&head[..at]);
            out.push_str(&self.ham(&head[at..], &rest[open + 1..open + len]));
            rest = &rest[open + len + 1..];
        }
        out.push_str(rest);
        out
    }

    fn ham(&self, name: &str, args: &str) -> String {
        let (mut account, mut filter) = (String::new(), None);
        for a in args.split(',') {
            match a.split_once(':') {
                Some((k, list)) => filter = Some((k.trim(), self.danh_sach(list))),
                None => a.trim().clone_into(&mut account),
            }
        }
        let accounts: Vec<&str> = match account.as_str() {
            "TIEN" => self.tien().collect(),
            "TDT" => self.tdt.iter().map(String::as_str).collect(),
            "CPDV" => self.di_vay.iter().map(String::as_str).collect(),
            "635CU" => vec![self.cu()],
            a => vec![a],
        };
        let call = |acc: &str, k: &str, list: &[String]| {
            if list.is_empty() {
                format!("{name}({acc})")
            } else {
                format!("{name}({acc}, {k}: {})", list.join("|"))
            }
        };
        let mut parts = Vec::new();
        for acc in accounts {
            match &filter {
                Some(("doi_ung", list)) => {
                    let tru: Vec<String> = if account == "TIEN" {
                        self.tdt
                            .iter()
                            .filter(|t| list.iter().any(|x| under(t, x)))
                            .cloned()
                            .collect()
                    } else {
                        Vec::new()
                    };
                    let giu: Vec<String> = list
                        .iter()
                        .filter(|x| account != "TIEN" || !thuoc(x, &self.tdt))
                        .cloned()
                        .collect();
                    if !giu.is_empty() {
                        parts.push(format!("+ {}", call(acc, "doi_ung", &giu)));
                        let tru: Vec<String> = tru
                            .into_iter()
                            .filter(|t| giu.iter().any(|x| under(t, x)))
                            .collect();
                        if !tru.is_empty() {
                            parts.push(format!("- {}", call(acc, "doi_ung", &tru)));
                        }
                    }
                }
                Some((k, list)) => parts.push(format!("+ {}", call(acc, k, list))),
                None => parts.push(format!("+ {}", call(acc, "", &[]))),
            }
        }
        match parts.as_slice() {
            [] => "0".to_owned(),
            [one] => one.trim_start_matches("+ ").to_owned(),
            _ => format!("({})", parts.join(" ").trim_start_matches("+ ")),
        }
    }

    fn cu(&self) -> &'static str {
        if self.di_vay.is_empty() { "635" } else { CU }
    }

    fn danh_sach(&self, list: &str) -> Vec<String> {
        let mut out = Vec::new();
        for x in list.split('|').map(str::trim) {
            match x {
                "TIEN" => out.extend(self.tien().map(str::to_owned)),
                "TDT" => out.extend(self.tdt.iter().cloned()),
                "CPDV" => out.extend(self.di_vay.iter().cloned()),
                "635CU" => out.push(self.cu().to_owned()),
                _ => out.push(x.to_owned()),
            }
        }
        out
    }

    pub(super) fn canh_bao(&self, code: &str, snaps: &[Snapshot]) -> Option<CheckResult> {
        let s = snaps
            .first()
            .filter(|_| code == "B02" && self.di_vay.is_empty())?;
        let left: i64 = s
            .turnover
            .iter()
            .filter(|r| {
                under(&r.0, "635")
                    && r.1
                        .as_deref()
                        .is_some_and(|c| TIEN.iter().any(|t| under(c, t)))
            })
            .map(|r| r.2 - r.3)
            .sum();
        (left != 0).then(|| CheckResult {
            name: format!(
                "Dòng Chi phí đi vay chưa có {} đồng đã chi thẳng bằng tiền từ TK 635. Nếu trong đó có lãi vay, mở TK 6351 Chi phí đi vay (sau khi kết chuyển, lúc 635 hết số dư) rồi ghi lãi vay vào đó",
                grouped(left)
            ),
            left,
            right: 0,
            ok: false,
        })
    }
}

pub(super) fn hien(mut s: StatementSource) -> StatementSource {
    let doi = |c: &mut String| match c.as_str() {
        CU => "635".clone_into(c),
        LAI => "335".clone_into(c),
        _ => {}
    };
    doi(&mut s.account);
    s.exclude.iter_mut().chain(&mut s.only).for_each(doi);
    s
}

fn chuyen(rows: &mut Vec<Row>, code: &str, cash: &str, n: i64, ben_335: bool) {
    let mut left = n;
    let mut add: Vec<Row> = Vec::new();
    for r in rows.iter_mut() {
        let (a, b) = if ben_335 { (code, cash) } else { (cash, code) };
        if left == 0 || r.0 != a || r.1.as_deref() != Some(b) {
            continue;
        }
        let side = if ben_335 { &mut r.2 } else { &mut r.3 };
        let m = left.min(*side);
        if m <= 0 {
            continue;
        }
        *side -= m;
        left -= m;
        add.push(if ben_335 {
            (LAI.to_owned(), Some(cash.to_owned()), m, 0)
        } else {
            (cash.to_owned(), Some(LAI.to_owned()), 0, m)
        });
    }
    rows.extend(add);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(tdt: &[&str], di_vay: &[&str]) -> NhomTk {
        let v = |x: &[&str]| x.iter().map(|s| (*s).to_owned()).collect();
        NhomTk {
            tdt: v(tdt),
            di_vay: v(di_vay),
            lai_335: Vec::new(),
            dong_tien: true,
        }
    }

    #[test]
    fn a_group_becomes_the_accounts_of_the_books() {
        let plain = n(&[], &[]);
        assert_eq!(
            plain.dich("-(PsCo(TIEN, doi_ung: 128)) + [20]"),
            "-((PsCo(111, doi_ung: 128) + PsCo(112, doi_ung: 128) + PsCo(113, doi_ung: 128))) + [20]"
        );
        assert_eq!(
            plain.dich("DuNo(TDT) + PsNo(CPDV, doi_ung_tru: 911)"),
            "0 + 0"
        );
        assert_eq!(
            plain.dich("PsNo(635CU, doi_ung: 335)"),
            "PsNo(635, doi_ung: 335)"
        );
        assert_eq!(plain.dich("PsNo(111) * (2 + 3)"), "PsNo(111) * (2 + 3)");
        assert_eq!(plain.dich("KqChuaKetChuyen()"), "KqChuaKetChuyen()");
    }

    #[test]
    fn cash_equivalents_are_not_a_contra_account_of_cash() {
        let e = n(&["1281"], &["6351"]);
        assert!(
            e.dich("PsNo(TIEN, doi_ung: 128|515)")
                .contains("PsNo(1281, doi_ung: 128|515) - PsNo(1281, doi_ung: 1281)")
        );
        assert_eq!(e.dich("PsNo(TIEN, doi_ung: 1281)"), "0");
        assert_eq!(
            e.dich("PsNo(335, doi_ung: 635CU|CPDV)"),
            "PsNo(335, doi_ung: 635CU|6351)"
        );
        assert_eq!(e.dich("PsNo(TDT)"), "PsNo(1281)");
    }

    #[test]
    fn every_translated_formula_still_parses() {
        use crate::formula::Formula;
        for (tdt, dv) in [(vec![], vec![]), (vec!["1281", "12881"], vec!["6351"])] {
            let e = n(&tdt, &dv);
            for f in [
                "PsNo(TIEN) - PsCo(TIEN)",
                "-(PsCo(TIEN, doi_ung: 635CU|CPDV|335LV)) + MucThuChi(04)",
                "PsNo(CPDV, doi_ung_tru: 911|635)",
                "-(PsNo(335LV, doi_ung: TIEN))",
            ] {
                let t = e.dich(f);
                assert!(Formula::parse(&t).is_ok(), "{f} -> {t}");
            }
        }
    }
}
