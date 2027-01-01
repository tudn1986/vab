use std::collections::{BTreeMap, BTreeSet, HashMap};
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum FormulaError {
    #[error("công thức sai ở vị trí {pos}: {msg}")]
    Syntax { pos: usize, msg: String },
    #[error("chỉ tiêu [{0}] không tồn tại")]
    UnknownRef(String),
    #[error("công thức tham chiếu vòng quanh qua [{0}]")]
    Cycle(String),
    #[error("tràn số khi tính chỉ tiêu [{0}]")]
    Overflow(String),
    #[error("lỗi lấy số liệu: {0}")]
    Source(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Func {
    DuNo,
    DuCo,
    DuNoChiTiet,
    DuCoChiTiet,
    DuNoChiTietDH,
    DuCoChiTietDH,
    DuNoTDT,
    PsNo,
    PsCo,
    PsNoDGTG,
    PsCoDGTG,
    PsNoTL,
    PsCoTL,
    MucThuChi,
    KqChuaKetChuyen,
}

impl Func {
    pub fn name(self) -> &'static str {
        match self {
            Func::DuNo => "DuNo",
            Func::DuCo => "DuCo",
            Func::DuNoChiTiet => "DuNoChiTiet",
            Func::DuCoChiTiet => "DuCoChiTiet",
            Func::DuNoChiTietDH => "DuNoChiTietDH",
            Func::DuCoChiTietDH => "DuCoChiTietDH",
            Func::DuNoTDT => "DuNoTDT",
            Func::PsNo => "PsNo",
            Func::PsCo => "PsCo",
            Func::PsNoDGTG => "PsNoDGTG",
            Func::PsCoDGTG => "PsCoDGTG",
            Func::PsNoTL => "PsNoTL",
            Func::PsCoTL => "PsCoTL",
            Func::MucThuChi => "MucThuChi",
            Func::KqChuaKetChuyen => "KqChuaKetChuyen",
        }
    }
    fn parse(s: &str) -> Option<Func> {
        Some(match s {
            "DuNo" => Func::DuNo,
            "DuCo" => Func::DuCo,
            "DuNoChiTiet" => Func::DuNoChiTiet,
            "DuCoChiTiet" => Func::DuCoChiTiet,
            "DuNoChiTietDH" => Func::DuNoChiTietDH,
            "DuCoChiTietDH" => Func::DuCoChiTietDH,
            "DuNoTDT" => Func::DuNoTDT,
            "PsNoDGTG" => Func::PsNoDGTG,
            "PsCoDGTG" => Func::PsCoDGTG,
            "PsNoTL" => Func::PsNoTL,
            "PsCoTL" => Func::PsCoTL,
            "MucThuChi" => Func::MucThuChi,
            "PsNo" => Func::PsNo,
            "PsCo" => Func::PsCo,
            "KqChuaKetChuyen" => Func::KqChuaKetChuyen,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CallKey {
    pub func: Func,
    pub account: String,
    pub exclude: Vec<String>,
    pub only: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Expr {
    Num(i64),
    Ref(String),
    Call(CallKey),
    Neg(Box<Expr>),
    Add(Box<Expr>, Box<Expr>),
    Sub(Box<Expr>, Box<Expr>),
    Mul(Box<Expr>, Box<Expr>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Formula {
    expr: Expr,
}

pub trait Source {
    fn call(&self, key: &CallKey) -> Result<i64, FormulaError>;
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(i64),
    Ident(String),
    Plus,
    Minus,
    Star,
    LParen,
    RParen,
    LBrack,
    RBrack,
    Comma,
    Colon,
    Bar,
}

fn lex(src: &str) -> Result<Vec<(usize, Tok)>, FormulaError> {
    let mut out = Vec::new();
    let chars: Vec<(usize, char)> = src.char_indices().collect();
    let mut i = 0;
    while i < chars.len() {
        let (pos, ch) = chars[i];
        let simple = |t: Tok| (pos, t);
        match ch {
            c if c.is_whitespace() => {}
            '+' => out.push(simple(Tok::Plus)),
            '-' => out.push(simple(Tok::Minus)),
            '*' => out.push(simple(Tok::Star)),
            '(' => out.push(simple(Tok::LParen)),
            ')' => out.push(simple(Tok::RParen)),
            '[' => out.push(simple(Tok::LBrack)),
            ']' => out.push(simple(Tok::RBrack)),
            ',' => out.push(simple(Tok::Comma)),
            ':' => out.push(simple(Tok::Colon)),
            '|' => out.push(simple(Tok::Bar)),
            c if c.is_ascii_alphanumeric() || c == '_' => {
                let start = i;
                while i + 1 < chars.len()
                    && (chars[i + 1].1.is_ascii_alphanumeric() || chars[i + 1].1 == '_')
                {
                    i += 1;
                }
                let text: String = chars[start..=i].iter().map(|x| x.1).collect();
                if text.chars().all(|c| c.is_ascii_digit())
                    && text.len() <= 15
                    && !is_account_context(&out)
                {
                    out.push((
                        pos,
                        Tok::Num(text.parse().map_err(|_| FormulaError::Syntax {
                            pos,
                            msg: "số quá lớn".into(),
                        })?),
                    ));
                } else {
                    out.push((pos, Tok::Ident(text)));
                }
            }
            other => {
                return Err(FormulaError::Syntax {
                    pos,
                    msg: format!("ký tự không hợp lệ {other:?}"),
                });
            }
        }
        i += 1;
    }
    Ok(out)
}

fn is_account_context(prev: &[(usize, Tok)]) -> bool {
    matches!(
        prev.last().map(|x| &x.1),
        Some(Tok::LBrack | Tok::Colon | Tok::Bar)
    ) || (matches!(prev.last().map(|x| &x.1), Some(Tok::LParen | Tok::Comma)) && in_call(prev))
}

fn in_call(prev: &[(usize, Tok)]) -> bool {
    let mut depth = 0i32;
    for (idx, (_, t)) in prev.iter().enumerate().rev() {
        match t {
            Tok::RParen => depth += 1,
            Tok::LParen => {
                if depth == 0 {
                    return idx > 0 && matches!(prev[idx - 1].1, Tok::Ident(_));
                }
                depth -= 1;
            }
            _ => {}
        }
    }
    false
}

struct P {
    toks: Vec<(usize, Tok)>,
    i: usize,
    end: usize,
    depth: usize,
}

impl P {
    fn pos(&self) -> usize {
        self.toks.get(self.i).map_or(self.end, |t| t.0)
    }
    fn err<T>(&self, msg: &str) -> Result<T, FormulaError> {
        Err(FormulaError::Syntax {
            pos: self.pos(),
            msg: msg.into(),
        })
    }
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.i).map(|t| &t.1)
    }
    fn eat(&mut self, t: &Tok) -> bool {
        if self.peek() == Some(t) {
            self.i += 1;
            true
        } else {
            false
        }
    }
    fn expr(&mut self) -> Result<Expr, FormulaError> {
        let mut l = self.term()?;
        loop {
            if self.eat(&Tok::Plus) {
                l = Expr::Add(Box::new(l), Box::new(self.term()?));
            } else if self.eat(&Tok::Minus) {
                l = Expr::Sub(Box::new(l), Box::new(self.term()?));
            } else {
                return Ok(l);
            }
        }
    }
    fn term(&mut self) -> Result<Expr, FormulaError> {
        let mut l = self.unary()?;
        while self.eat(&Tok::Star) {
            l = Expr::Mul(Box::new(l), Box::new(self.unary()?));
        }
        Ok(l)
    }
    fn unary(&mut self) -> Result<Expr, FormulaError> {
        self.depth += 1;
        if self.depth > 64 {
            return self.err("công thức lồng quá sâu");
        }
        let r = if self.eat(&Tok::Minus) {
            Ok(Expr::Neg(Box::new(self.unary()?)))
        } else {
            self.primary()
        };
        self.depth -= 1;
        r
    }
    fn primary(&mut self) -> Result<Expr, FormulaError> {
        match self.toks.get(self.i).cloned() {
            Some((_, Tok::Num(n))) => {
                self.i += 1;
                Ok(Expr::Num(n))
            }
            Some((_, Tok::LParen)) => {
                self.i += 1;
                let e = self.expr()?;
                if !self.eat(&Tok::RParen) {
                    return self.err("thiếu dấu )");
                }
                Ok(e)
            }
            Some((_, Tok::LBrack)) => {
                self.i += 1;
                let code = match self.toks.get(self.i).cloned() {
                    Some((_, Tok::Ident(s))) => s,
                    Some((_, Tok::Num(n))) => n.to_string(),
                    _ => return self.err("thiếu mã chỉ tiêu trong [ ]"),
                };
                self.i += 1;
                if !self.eat(&Tok::RBrack) {
                    return self.err("thiếu dấu ]");
                }
                Ok(Expr::Ref(code))
            }
            Some((pos, Tok::Ident(name))) => {
                self.i += 1;
                let func = Func::parse(&name).ok_or(FormulaError::Syntax {
                    pos,
                    msg: format!("hàm không có: {name}"),
                })?;
                if !self.eat(&Tok::LParen) {
                    return self.err("thiếu dấu ( sau tên hàm");
                }
                let mut account = String::new();
                let mut exclude = Vec::new();
                let mut only = Vec::new();
                if !self.eat(&Tok::RParen) {
                    loop {
                        match self.toks.get(self.i).cloned() {
                            Some((_, Tok::Ident(s))) if s == "doi_ung_tru" || s == "doi_ung" => {
                                self.i += 1;
                                if !self.eat(&Tok::Colon) {
                                    return self.err(&format!("thiếu dấu : sau {s}"));
                                }
                                loop {
                                    let list = if s == "doi_ung" {
                                        &mut only
                                    } else {
                                        &mut exclude
                                    };
                                    match self.toks.get(self.i).cloned() {
                                        Some((_, Tok::Ident(a))) => list.push(a),
                                        Some((_, Tok::Num(n))) => list.push(n.to_string()),
                                        _ => return self.err("thiếu số hiệu tài khoản đối ứng"),
                                    }
                                    self.i += 1;
                                    if !self.eat(&Tok::Bar) {
                                        break;
                                    }
                                }
                            }
                            Some((_, Tok::Ident(a))) => {
                                self.i += 1;
                                if !account.is_empty() {
                                    return self.err("chỉ nhận một tài khoản");
                                }
                                account = a;
                            }
                            Some((_, Tok::Num(n))) => {
                                self.i += 1;
                                if !account.is_empty() {
                                    return self.err("chỉ nhận một tài khoản");
                                }
                                account = n.to_string();
                            }
                            _ => return self.err("thiếu đối số"),
                        }
                        if self.eat(&Tok::Comma) {
                            continue;
                        }
                        if self.eat(&Tok::RParen) {
                            break;
                        }
                        return self.err("thiếu dấu , hoặc )");
                    }
                }
                let needs_account = func != Func::KqChuaKetChuyen;
                if needs_account && account.is_empty() {
                    return Err(FormulaError::Syntax {
                        pos,
                        msg: format!("{name} cần số hiệu tài khoản"),
                    });
                }
                if !needs_account && !account.is_empty() {
                    return Err(FormulaError::Syntax {
                        pos,
                        msg: format!("{name}() không có đối số"),
                    });
                }
                if (!exclude.is_empty() || !only.is_empty())
                    && !matches!(
                        func,
                        Func::PsNo
                            | Func::PsCo
                            | Func::PsNoDGTG
                            | Func::PsCoDGTG
                            | Func::PsNoTL
                            | Func::PsCoTL
                    )
                {
                    return Err(FormulaError::Syntax {
                        pos,
                        msg: "doi_ung_tru, doi_ung chỉ dùng cho PsNo, PsCo, PsNoDGTG, PsCoDGTG, PsNoTL, PsCoTL".into(),
                    });
                }
                if !exclude.is_empty() && !only.is_empty() {
                    return Err(FormulaError::Syntax {
                        pos,
                        msg: "không dùng đồng thời doi_ung_tru và doi_ung".into(),
                    });
                }
                exclude.sort();
                exclude.dedup();
                only.sort();
                only.dedup();
                Ok(Expr::Call(CallKey {
                    func,
                    account,
                    exclude,
                    only,
                }))
            }
            _ => self.err("thiếu toán hạng"),
        }
    }
}

impl Formula {
    pub fn parse(src: &str) -> Result<Formula, FormulaError> {
        let toks = lex(src)?;
        let mut p = P {
            toks,
            i: 0,
            end: src.len(),
            depth: 0,
        };
        let expr = p.expr()?;
        if p.i != p.toks.len() {
            return p.err("thừa ký tự sau công thức");
        }
        Ok(Formula { expr })
    }

    pub fn refs(&self) -> Vec<String> {
        fn walk(e: &Expr, out: &mut Vec<String>) {
            match e {
                Expr::Ref(r) => out.push(r.clone()),
                Expr::Neg(a) => walk(a, out),
                Expr::Add(a, b) | Expr::Sub(a, b) | Expr::Mul(a, b) => {
                    walk(a, out);
                    walk(b, out);
                }
                Expr::Num(_) | Expr::Call(_) => {}
            }
        }
        let mut v = Vec::new();
        walk(&self.expr, &mut v);
        v
    }

    pub fn calls(&self) -> Vec<CallKey> {
        fn walk(e: &Expr, out: &mut Vec<CallKey>) {
            match e {
                Expr::Call(c) => out.push(c.clone()),
                Expr::Neg(a) => walk(a, out),
                Expr::Add(a, b) | Expr::Sub(a, b) | Expr::Mul(a, b) => {
                    walk(a, out);
                    walk(b, out);
                }
                Expr::Num(_) | Expr::Ref(_) => {}
            }
        }
        let mut v = Vec::new();
        walk(&self.expr, &mut v);
        v
    }

    fn eval(
        &self,
        code: &str,
        src: &dyn Source,
        done: &BTreeMap<String, i64>,
    ) -> Result<i64, FormulaError> {
        fn go(
            e: &Expr,
            code: &str,
            src: &dyn Source,
            done: &BTreeMap<String, i64>,
        ) -> Result<i64, FormulaError> {
            let ov = || FormulaError::Overflow(code.to_owned());
            Ok(match e {
                Expr::Num(n) => *n,
                Expr::Ref(r) => *done
                    .get(r)
                    .ok_or_else(|| FormulaError::UnknownRef(r.clone()))?,
                Expr::Call(k) => src.call(k)?,
                Expr::Neg(a) => go(a, code, src, done)?.checked_neg().ok_or_else(ov)?,
                Expr::Add(a, b) => go(a, code, src, done)?
                    .checked_add(go(b, code, src, done)?)
                    .ok_or_else(ov)?,
                Expr::Sub(a, b) => go(a, code, src, done)?
                    .checked_sub(go(b, code, src, done)?)
                    .ok_or_else(ov)?,
                Expr::Mul(a, b) => go(a, code, src, done)?
                    .checked_mul(go(b, code, src, done)?)
                    .ok_or_else(ov)?,
            })
        }
        go(&self.expr, code, src, done)
    }
}

pub fn order(indicators: &[(String, Formula)]) -> Result<Vec<usize>, FormulaError> {
    let index: HashMap<&str, usize> = indicators
        .iter()
        .enumerate()
        .map(|(i, (c, _))| (c.as_str(), i))
        .collect();
    let mut state = vec![0u8; indicators.len()];
    let mut out = Vec::with_capacity(indicators.len());
    fn visit(
        i: usize,
        ind: &[(String, Formula)],
        index: &HashMap<&str, usize>,
        state: &mut [u8],
        out: &mut Vec<usize>,
    ) -> Result<(), FormulaError> {
        match state[i] {
            2 => return Ok(()),
            1 => return Err(FormulaError::Cycle(ind[i].0.clone())),
            _ => {}
        }
        state[i] = 1;
        for r in ind[i].1.refs() {
            let j = *index
                .get(r.as_str())
                .ok_or_else(|| FormulaError::UnknownRef(r.clone()))?;
            visit(j, ind, index, state, out)?;
        }
        state[i] = 2;
        out.push(i);
        Ok(())
    }
    for i in 0..indicators.len() {
        visit(i, indicators, &index, &mut state, &mut out)?;
    }
    Ok(out)
}

pub fn evaluate(
    indicators: &[(String, Formula)],
    src: &dyn Source,
) -> Result<BTreeMap<String, i64>, FormulaError> {
    let mut done = BTreeMap::new();
    for i in order(indicators)? {
        let v = indicators[i].1.eval(&indicators[i].0, src, &done)?;
        done.insert(indicators[i].0.clone(), v);
    }
    Ok(done)
}

pub fn needed_calls(indicators: &[(String, Formula)]) -> BTreeSet<CallKey> {
    indicators.iter().flat_map(|(_, f)| f.calls()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixed(HashMap<CallKey, i64>);
    impl Source for Fixed {
        fn call(&self, k: &CallKey) -> Result<i64, FormulaError> {
            Ok(self.0.get(k).copied().unwrap_or(0))
        }
    }

    fn key(f: Func, a: &str) -> CallKey {
        CallKey {
            func: f,
            account: a.into(),
            exclude: vec![],
            only: vec![],
        }
    }

    fn ind(list: &[(&str, &str)]) -> Vec<(String, Formula)> {
        list.iter()
            .map(|(c, f)| ((*c).to_owned(), Formula::parse(f).unwrap()))
            .collect()
    }

    #[test]
    fn arithmetic_and_precedence() {
        let src = Fixed(HashMap::new());
        let v = evaluate(
            &ind(&[
                ("a", "1 + 2 * 3"),
                ("b", "(1 + 2) * 3"),
                ("c", "-4 + 10 - 3"),
                ("d", "--5"),
            ]),
            &src,
        )
        .unwrap();
        assert_eq!((v["a"], v["b"], v["c"], v["d"]), (7, 9, 3, 5));
    }

    #[test]
    fn doi_ung_keeps_only_the_listed_contra_accounts() {
        let mut m = HashMap::new();
        m.insert(
            CallKey {
                func: Func::PsNo,
                account: "111".into(),
                exclude: vec![],
                only: vec!["131".into(), "511".into()],
            },
            4_000,
        );
        let v = evaluate(
            &ind(&[
                ("a", "PsNo(111, doi_ung: 511|131)"),
                ("b", "-PsNo(111, doi_ung: 131|511)"),
            ]),
            &Fixed(m),
        )
        .unwrap();
        assert_eq!((v["a"], v["b"]), (4_000, -4_000));
        assert!(Formula::parse("PsNo(111, doi_ung: 131, doi_ung_tru: 511)").is_err());
        assert!(Formula::parse("DuNo(111, doi_ung: 131)").is_err());
    }

    #[test]
    fn functions_and_refs() {
        let mut m = HashMap::new();
        m.insert(key(Func::DuNo, "111"), 500);
        m.insert(key(Func::DuNo, "112"), 700);
        m.insert(key(Func::DuCo, "214"), 200);
        m.insert(
            CallKey {
                func: Func::PsCo,
                account: "511".into(),
                exclude: vec!["521".into(), "911".into()],
                only: vec![],
            },
            9_000,
        );
        let src = Fixed(m);
        let v = evaluate(
            &ind(&[
                ("110", "DuNo(111) + DuNo(112)"),
                ("210", "[110] - DuCo(214)"),
                ("01", "PsCo(511, doi_ung_tru: 911|521)"),
                ("02", "PsCo(511, doi_ung_tru: 521|911) * 1"),
            ]),
            &src,
        )
        .unwrap();
        assert_eq!(v["110"], 1_200);
        assert_eq!(v["210"], 1_000);
        assert_eq!(v["01"], 9_000);
        assert_eq!(
            v["02"], 9_000,
            "order of the excluded accounts does not matter"
        );
    }

    #[test]
    fn refs_may_come_before_their_definition() {
        let v = evaluate(
            &ind(&[("10", "[20] + 1"), ("20", "5")]),
            &Fixed(HashMap::new()),
        )
        .unwrap();
        assert_eq!(v["10"], 6);
    }

    #[test]
    fn cycles_and_unknown_refs_are_reported() {
        assert!(matches!(
            evaluate(&ind(&[("a", "[b]"), ("b", "[a]")]), &Fixed(HashMap::new())),
            Err(FormulaError::Cycle(_))
        ));
        assert!(matches!(
            evaluate(&ind(&[("a", "[a] + 1")]), &Fixed(HashMap::new())),
            Err(FormulaError::Cycle(_))
        ));
        assert!(matches!(
            evaluate(&ind(&[("a", "[zz]")]), &Fixed(HashMap::new())),
            Err(FormulaError::UnknownRef(_))
        ));
    }

    #[test]
    fn syntax_errors_carry_a_position() {
        for bad in [
            "",
            "1 +",
            "DuNo()",
            "DuNo(111",
            "Foo(111)",
            "DuNo(111, 112)",
            "KqChuaKetChuyen(111)",
            "DuNo(111, doi_ung_tru: 911)",
            "[",
            "[10",
            "1 2",
            ")",
            "a $ b",
            "PsNo(511, doi_ung_tru: )",
        ] {
            let e = Formula::parse(bad);
            assert!(
                matches!(e, Err(FormulaError::Syntax { .. })),
                "{bad:?} should be a syntax error, got {e:?}"
            );
        }
    }

    #[test]
    fn overflow_is_an_error_not_a_panic() {
        let f = ind(&[("a", "999999999999999 * 999999999999999 * 999999999999999")]);
        assert!(matches!(
            evaluate(&f, &Fixed(HashMap::new())),
            Err(FormulaError::Overflow(_))
        ));
    }

    #[test]
    fn needed_calls_are_collected_once() {
        let f = ind(&[
            ("a", "DuNo(111) + DuNo(111)"),
            ("b", "KqChuaKetChuyen() + PsNo(632)"),
        ]);
        assert_eq!(needed_calls(&f).len(), 3);
    }

    proptest::proptest! {
        #[test]
        fn parser_never_panics(s in ".{0,60}") {
            let _ = Formula::parse(&s);
        }

        #[test]
        fn parser_never_panics_on_formula_like_text(s in "[A-Za-z0-9_+*()\\[\\],:| -]{0,80}") {
            let _ = Formula::parse(&s);
        }
    }
}
