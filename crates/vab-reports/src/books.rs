use serde::Serialize;
use std::collections::{BTreeMap, HashMap};
use time::Date;
use vab_app::AppError;
use vab_app::ledger_read::LedgerRead;
use vab_domain::dates::format_date;

#[derive(Clone, Copy, Debug, Default)]
pub struct BookOptions {
    pub include_voided: bool,
}

fn split(net: i64) -> (i64, i64) {
    if net >= 0 { (net, 0) } else { (0, -net) }
}

#[derive(Clone, Debug, Serialize, Default, PartialEq, Eq, utoipa::ToSchema)]
pub struct TbAmounts {
    pub open_debit: i64,
    pub open_credit: i64,
    pub period_debit: i64,
    pub period_credit: i64,
    pub close_debit: i64,
    pub close_credit: i64,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct TbRow {
    pub code: String,
    pub name: String,
    pub level: u8,
    #[serde(flatten)]
    pub amounts: TbAmounts,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct TrialBalance {
    pub from: String,
    pub to: String,
    pub rows: Vec<TbRow>,
    pub totals: TbAmounts,
    pub balanced: bool,
}

#[derive(Clone, Debug, Default)]
struct Own {
    open_net: i64,
    pd: i64,
    pc: i64,
    pairs: Option<TbAmounts>,
}

struct Node {
    code: String,
    name: String,
    level: u8,
    parent: Option<usize>,
    both_object: bool,
    own: Own,
}

pub async fn trial_balance<R: LedgerRead>(
    r: &R,
    from: Date,
    to: Date,
    max_level: Option<u8>,
    opt: BookOptions,
) -> Result<TrialBalance, AppError> {
    let accts = r.accounts().await?;
    let mut nodes: Vec<Node> = Vec::with_capacity(accts.len());
    let mut by_id: HashMap<vab_domain::AccountId, usize> = HashMap::new();
    for a in &accts {
        by_id.insert(a.id, nodes.len());
        nodes.push(Node {
            code: a.code.clone(),
            name: a.name.clone(),
            level: a.level,
            parent: None,
            both_object: a.both_object,
            own: Own::default(),
        });
    }
    for (i, a) in accts.iter().enumerate() {
        nodes[i].parent = a.parent.and_then(|p| by_id.get(&p).copied());
    }
    let (f, t) = (format_date(from), format_date(to));
    for m in r.account_movements(from, to, opt.include_voided).await? {
        if let Some(&i) = by_id.get(&m.account) {
            nodes[i].own.open_net = m.open_net;
            nodes[i].own.pd = m.debit;
            nodes[i].own.pc = m.credit;
        }
    }
    let mut pairs: HashMap<usize, TbAmounts> = HashMap::new();
    for m in r.object_movements(from, to, opt.include_voided).await? {
        let Some(&i) = by_id.get(&m.account) else {
            continue;
        };
        let (open, pd, pc) = (m.open_net, m.debit, m.credit);
        let (od, oc) = split(open);
        let (cd, cc) = split(open + pd - pc);
        let e = pairs.entry(i).or_default();
        e.open_debit += od;
        e.open_credit += oc;
        e.period_debit += pd;
        e.period_credit += pc;
        e.close_debit += cd;
        e.close_credit += cc;
    }
    for (i, p) in pairs {
        nodes[i].own.pairs = Some(p);
    }

    let n = nodes.len();
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (i, node) in nodes.iter().enumerate() {
        if let Some(p) = node.parent {
            children[p].push(i);
        }
    }
    fn amounts_of(own: &Own, both: bool) -> TbAmounts {
        if both && let Some(p) = &own.pairs {
            return p.clone();
        }
        let (od, oc) = split(own.open_net);
        let (cd, cc) = split(own.open_net + own.pd - own.pc);
        TbAmounts {
            open_debit: od,
            open_credit: oc,
            period_debit: own.pd,
            period_credit: own.pc,
            close_debit: cd,
            close_credit: cc,
        }
    }
    fn roll(
        i: usize,
        nodes: &[Node],
        children: &[Vec<usize>],
        memo: &mut HashMap<usize, (Own, TbAmounts, bool)>,
    ) -> (Own, TbAmounts, bool) {
        if let Some(m) = memo.get(&i) {
            return m.clone();
        }
        let mut net = Own {
            open_net: nodes[i].own.open_net,
            pd: nodes[i].own.pd,
            pc: nodes[i].own.pc,
            pairs: None,
        };
        let mut pair = amounts_of(&nodes[i].own, nodes[i].both_object);
        let mut has_both = nodes[i].both_object;
        for &ch in &children[i] {
            let (cn, cp, cb) = roll(ch, nodes, children, memo);
            net.open_net += cn.open_net;
            net.pd += cn.pd;
            net.pc += cn.pc;
            pair.open_debit += cp.open_debit;
            pair.open_credit += cp.open_credit;
            pair.period_debit += cp.period_debit;
            pair.period_credit += cp.period_credit;
            pair.close_debit += cp.close_debit;
            pair.close_credit += cp.close_credit;
            has_both |= cb;
        }
        let out_pair = if has_both {
            pair
        } else {
            amounts_of(&net, false)
        };
        let r = (net, out_pair, has_both);
        memo.insert(i, r.clone());
        r
    }
    let mut memo = HashMap::new();
    let mut out_rows = Vec::new();
    let mut totals = TbAmounts::default();
    for i in 0..n {
        let (_, a, _) = roll(i, &nodes, &children, &mut memo);
        if nodes[i].parent.is_none() {
            totals.open_debit += a.open_debit;
            totals.open_credit += a.open_credit;
            totals.period_debit += a.period_debit;
            totals.period_credit += a.period_credit;
            totals.close_debit += a.close_debit;
            totals.close_credit += a.close_credit;
        }
        if a == TbAmounts::default() || max_level.is_some_and(|m| nodes[i].level > m) {
            continue;
        }
        out_rows.push(TbRow {
            code: nodes[i].code.clone(),
            name: nodes[i].name.clone(),
            level: nodes[i].level,
            amounts: a,
        });
    }
    let balanced = totals.open_debit == totals.open_credit
        && totals.period_debit == totals.period_credit
        && totals.close_debit == totals.close_credit;
    Ok(TrialBalance {
        from: f,
        to: t,
        rows: out_rows,
        totals,
        balanced,
    })
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct JournalRow {
    pub entry_no: i64,
    pub posting_date: String,
    pub voucher_no: Option<String>,
    pub voucher_id: Option<String>,
    pub voucher_type: Option<String>,
    pub voucher_date: Option<String>,
    pub memo: String,
    pub account_code: String,
    pub debit: i64,
    pub credit: i64,
    pub kind: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct Journal {
    pub from: String,
    pub to: String,
    pub rows: Vec<JournalRow>,
    pub total_debit: i64,
    pub total_credit: i64,
    pub opening_rows: Vec<JournalRow>,
    pub opening_debit: i64,
    pub opening_credit: i64,
}

pub async fn general_journal<R: LedgerRead>(
    r: &R,
    from: Date,
    to: Date,
    opt: BookOptions,
) -> Result<Journal, AppError> {
    let lines = r.journal_lines(from, to, opt.include_voided).await?;
    let mut out = Vec::with_capacity(lines.len());
    let mut opening = Vec::new();
    let (mut td, mut tc, mut od, mut oc) = (0, 0, 0, 0);
    for l in lines {
        let (d, cr) = if l.debit_side {
            (l.amount, 0)
        } else {
            (0, l.amount)
        };
        let is_opening = l.kind == "opening";
        if is_opening {
            od += d;
            oc += cr;
        } else {
            td += d;
            tc += cr;
        }
        let row = JournalRow {
            entry_no: l.entry_no,
            posting_date: l.posting_date,
            voucher_no: l.voucher_no,
            voucher_id: l.voucher_id,
            voucher_type: l.voucher_type,
            voucher_date: l.voucher_date,
            memo: l.memo,
            account_code: l.account_code,
            debit: d,
            credit: cr,
            kind: l.kind,
        };
        if is_opening {
            opening.push(row);
        } else {
            out.push(row);
        }
    }
    Ok(Journal {
        from: format_date(from),
        to: format_date(to),
        rows: out,
        total_debit: td,
        total_credit: tc,
        opening_rows: opening,
        opening_debit: od,
        opening_credit: oc,
    })
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct LedgerRow {
    pub entry_no: i64,
    pub posting_date: String,
    pub voucher_no: Option<String>,
    pub voucher_id: Option<String>,
    pub voucher_type: Option<String>,
    pub memo: String,
    pub account_code: String,
    pub contra_code: Option<String>,
    pub debit: i64,
    pub credit: i64,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct LedgerBook {
    pub account: String,
    pub from: String,
    pub to: String,
    pub open_debit: i64,
    pub open_credit: i64,
    pub rows: Vec<LedgerRow>,
    pub period_debit: i64,
    pub period_credit: i64,
    pub close_debit: i64,
    pub close_credit: i64,
}

pub async fn general_ledger<R: LedgerRead>(
    r: &R,
    account: &str,
    from: Date,
    to: Date,
    opt: BookOptions,
) -> Result<LedgerBook, AppError> {
    let (f, t) = (format_date(from), format_date(to));
    let open = r.opening_net(account, from, to, opt.include_voided).await?;
    let lines = r
        .ledger_lines(account, from, to, opt.include_voided)
        .await?;
    let mut out = Vec::new();
    let (mut pd, mut pc) = (0, 0);
    for l in lines {
        let (d, cr) = if l.debit_side {
            (l.amount, 0)
        } else {
            (0, l.amount)
        };
        pd += d;
        pc += cr;
        out.push(LedgerRow {
            entry_no: l.entry_no,
            posting_date: l.posting_date,
            voucher_no: l.voucher_no,
            voucher_id: l.voucher_id,
            voucher_type: l.voucher_type,
            memo: l.memo,
            account_code: l.account_code,
            contra_code: l.contra_code,
            debit: d,
            credit: cr,
        });
    }
    let (od, oc) = split(open);
    let (cd, cc) = split(open + pd - pc);
    Ok(LedgerBook {
        account: account.to_owned(),
        from: f,
        to: t,
        open_debit: od,
        open_credit: oc,
        rows: out,
        period_debit: pd,
        period_credit: pc,
        close_debit: cd,
        close_credit: cc,
    })
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct DetailRow {
    pub entry_no: i64,
    pub posting_date: String,
    pub voucher_date: Option<String>,
    pub voucher_no: Option<String>,
    pub voucher_id: Option<String>,
    pub voucher_type: Option<String>,
    pub memo: String,
    pub account_code: String,
    pub contra_code: Option<String>,
    pub debit: i64,
    pub credit: i64,
    pub currency: Option<String>,
    pub original_debit: i64,
    pub original_credit: i64,
    pub rate: Option<String>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct ObjectBook {
    pub object_code: String,
    pub object_name: String,
    pub opening: i64,
    pub rows: Vec<DetailRow>,
    pub closing: i64,
    pub opening_fc: BTreeMap<String, i64>,
    pub closing_fc: BTreeMap<String, i64>,
    pub opening_fc_dong: BTreeMap<String, i64>,
}

pub async fn detail_ledger<R: LedgerRead>(
    r: &R,
    account: &str,
    object_code: Option<&str>,
    from: Date,
    to: Date,
    opt: BookOptions,
) -> Result<Vec<ObjectBook>, AppError> {
    let lines = r
        .object_lines(account, object_code, to, opt.include_voided)
        .await?;
    Ok(object_books(lines, from))
}

pub fn object_books(lines: Vec<vab_app::ledger_read::ObjectLine>, from: Date) -> Vec<ObjectBook> {
    let f = format_date(from);
    let mut books: BTreeMap<String, ObjectBook> = BTreeMap::new();
    for l in lines {
        let b = books
            .entry(l.object_code.clone())
            .or_insert_with(|| ObjectBook {
                object_code: l.object_code.clone(),
                object_name: l.object_name.clone(),
                opening: 0,
                rows: Vec::new(),
                closing: 0,
                opening_fc: BTreeMap::new(),
                closing_fc: BTreeMap::new(),
                opening_fc_dong: BTreeMap::new(),
            });
        let debit = l.debit_side;
        let signed = if debit { l.amount } else { -l.amount };
        let fc = l.fc_amount;
        let before = l.entry_kind == "opening" || l.posting_date < f;
        if before {
            b.opening += signed;
            if let Some(cu) = &l.fc_currency {
                *b.opening_fc.entry(cu.clone()).or_default() += if debit { fc } else { -fc };
                *b.opening_fc_dong.entry(cu.clone()).or_default() += signed;
            }
        } else {
            b.rows.push(DetailRow {
                entry_no: l.entry_no,
                posting_date: l.posting_date.clone(),
                voucher_date: l.voucher_date.clone(),
                voucher_no: l.voucher_no.clone(),
                voucher_id: l.voucher_id.clone(),
                voucher_type: l.voucher_type.clone(),
                memo: l.memo.clone(),
                account_code: l.account_code.clone(),
                contra_code: l.contra_code.clone(),
                debit: if debit { l.amount } else { 0 },
                credit: if debit { 0 } else { l.amount },
                currency: l.fc_currency.clone(),
                original_debit: if debit { fc } else { 0 },
                original_credit: if debit { 0 } else { fc },
                rate: l.fc_rate.clone(),
            });
        }
        b.closing += signed;
        if let Some(cu) = &l.fc_currency {
            *b.closing_fc.entry(cu.clone()).or_default() += if debit { fc } else { -fc };
        }
    }
    books.into_values().collect()
}
