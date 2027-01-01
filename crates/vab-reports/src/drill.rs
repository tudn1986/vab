use serde::Serialize;
use vab_app::drill::DetailQuery;
use vab_app::ledger_read::ObjectLine;
use vab_domain::dates::format_date;

#[derive(Clone, Debug, Serialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct DetailLineRow {
    pub entry_no: i64,
    pub posting_date: String,
    pub voucher_no: Option<String>,
    pub voucher_id: Option<String>,
    pub voucher_type: Option<String>,
    pub memo: String,
    pub account_code: String,
    pub contra_code: Option<String>,
    pub object_code: String,
    pub object_name: String,
    pub debit: i64,
    pub credit: i64,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct DetailReport {
    pub from: String,
    pub to: String,
    pub turnover_only: bool,
    pub opening: i64,
    pub rows: Vec<DetailLineRow>,
    pub debit: i64,
    pub credit: i64,
    pub closing: i64,
}

pub fn detail_report(q: &DetailQuery, lines: Vec<ObjectLine>) -> DetailReport {
    let from = format_date(q.from);
    let mut out = DetailReport {
        from: from.clone(),
        to: format_date(q.to),
        turnover_only: q.turnover_only,
        opening: 0,
        rows: Vec::new(),
        debit: 0,
        credit: 0,
        closing: 0,
    };
    for l in lines {
        let signed = if l.debit_side { l.amount } else { -l.amount };
        if !q.turnover_only && (l.entry_kind == "opening" || l.posting_date < from) {
            out.opening += signed;
            continue;
        }
        let (debit, credit) = if l.debit_side {
            (l.amount, 0)
        } else {
            (0, l.amount)
        };
        out.debit += debit;
        out.credit += credit;
        out.rows.push(DetailLineRow {
            entry_no: l.entry_no,
            posting_date: l.posting_date,
            voucher_no: l.voucher_no,
            voucher_id: l.voucher_id,
            voucher_type: l.voucher_type,
            memo: l.memo,
            account_code: l.account_code,
            contra_code: l.contra_code,
            object_code: l.object_code,
            object_name: l.object_name,
            debit,
            credit,
        });
    }
    out.closing = out.opening + out.debit - out.credit;
    out
}
