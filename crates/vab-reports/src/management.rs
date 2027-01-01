use crate::dimension::UNASSIGNED;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};
use time::{Date, Month};
use vab_app::AppError;
use vab_app::ledger_read::LedgerRead;
use vab_domain::DimKind;
use vab_domain::dates::{
    first_of_next_month, format_date, month_end, month_start, report_date, year_before,
    year_before_end,
};

const MAX_MONTHS: usize = 24;
const MAX_CROSS: usize = 60;

pub const PNL_NOTE: &str = "DRAFT: Kết quả kinh doanh quản trị theo tháng, tính từ sổ cái đã ghi (không kể bút toán đầu kỳ, kết chuyển và chứng từ hủy): doanh thu 511, giảm trừ 521, giá vốn 632, doanh thu tài chính 515, chi phí tài chính 635, chi phí bán hàng 641, chi phí quản lý 642, thu nhập khác 711, chi phí khác 811, thuế TNDN 821. Tỷ suất tính trên doanh thu thuần. Giá vốn 632 chỉ có khi đã tính giá vốn trong Kho.";
pub const COMPARE_NOTE: &str = "DRAFT: So sánh số phát sinh (không kể bút toán đầu kỳ, kết chuyển) của hai kỳ theo tài khoản; cơ cấu là tỷ trọng của từng tài khoản trong tổng kỳ này. Chờ chuyên gia kế toán duyệt.";
pub const TWOWAY_NOTE: &str = "DRAFT: Công nợ hai chiều của đối tác vừa là khách hàng (TK 131) vừa là nhà cung cấp (TK 331). Phải thu là số dư Nợ 131, phải trả là số dư Có 331; chênh lệch dương nghĩa là đối tác còn nợ ta sau khi bù trừ. Chưa ghi sổ bù trừ.";
pub const CROSS_NOTE: &str = "DRAFT: Bảng chéo hai chiều phân tích: mỗi ô là phát sinh thuần của các tài khoản được chọn cho một cặp giá trị chiều. Dòng gắn nhãn \"(Chưa gắn)\" là các dòng sổ chưa mang giá trị của chiều đó, để cộng khớp với sổ cái.";

fn starts(code: &str, prefixes: &[&str]) -> bool {
    prefixes.iter().any(|p| code.starts_with(p))
}

fn check_range(from: Date, to: Date) -> Result<(), AppError> {
    report_date(from)?;
    report_date(to)?;
    check_order(from, to)
}

fn check_order(from: Date, to: Date) -> Result<(), AppError> {
    if from > to {
        return Err(AppError::bad_request(
            "invalid_input",
            "Ngày bắt đầu phải trước hoặc bằng ngày kết thúc.",
        ));
    }
    Ok(())
}

fn bp(part: i64, whole: i64) -> i64 {
    if whole == 0 {
        0
    } else {
        i64::try_from(i128::from(part) * 10_000 / i128::from(whole)).unwrap_or(0)
    }
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct PnlRow {
    pub code: String,
    pub label: String,
    pub values: Vec<i64>,
    pub total: i64,
    pub strong: bool,
    pub percent: bool,
    pub accounts: Vec<String>,
    pub credit: bool,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct MonthlyPnl {
    pub from: String,
    pub to: String,
    pub months: Vec<String>,
    pub rows: Vec<PnlRow>,
    pub note: String,
}

type Cells = [i64; 10];

fn month_cells(turnover: &[vab_app::ledger_read::CodeTurnover]) -> Cells {
    let mut c = [0i64; 10];
    for t in turnover {
        let credit_net = t.credit - t.debit;
        let debit_net = t.debit - t.credit;
        if starts(&t.code, &["511"]) {
            c[0] += credit_net;
        } else if starts(&t.code, &["521"]) {
            c[1] += debit_net;
        } else if starts(&t.code, &["632"]) {
            c[2] += debit_net;
        } else if starts(&t.code, &["515"]) {
            c[3] += credit_net;
        } else if starts(&t.code, &["635"]) {
            c[4] += debit_net;
        } else if starts(&t.code, &["641"]) {
            c[5] += debit_net;
        } else if starts(&t.code, &["642"]) {
            c[6] += debit_net;
        } else if starts(&t.code, &["711"]) {
            c[7] += credit_net;
        } else if starts(&t.code, &["811"]) {
            c[8] += debit_net;
        } else if starts(&t.code, &["821"]) {
            c[9] += debit_net;
        }
    }
    c
}

const GROSS: [&str; 3] = ["511", "521", "632"];
const OPERATING: [&str; 7] = ["511", "521", "632", "515", "635", "641", "642"];
const BEFORE_TAX: [&str; 9] = [
    "511", "521", "632", "515", "635", "641", "642", "711", "811",
];
const AFTER_TAX: [&str; 10] = [
    "511", "521", "632", "515", "635", "641", "642", "711", "811", "821",
];

fn amount_row(
    code: &str,
    label: &str,
    strong: bool,
    accounts: &[&str],
    cells: &[Cells],
    f: impl Fn(&Cells) -> i64,
) -> PnlRow {
    let values: Vec<i64> = cells.iter().map(&f).collect();
    let total = values.iter().sum();
    PnlRow {
        code: code.to_owned(),
        label: label.to_owned(),
        values,
        total,
        strong,
        percent: false,
        accounts: accounts.iter().map(|a| (*a).to_owned()).collect(),
        credit: accounts.iter().any(|a| ["511", "515", "711"].contains(a)),
    }
}

pub async fn monthly_pnl<R: LedgerRead>(
    r: &R,
    from: Date,
    to: Date,
) -> Result<MonthlyPnl, AppError> {
    check_range(from, to)?;
    let mut months = Vec::new();
    let mut cells: Vec<Cells> = Vec::new();
    let mut cur = month_start(from);
    while cur <= to {
        if months.len() >= MAX_MONTHS {
            return Err(AppError::bad_request(
                "invalid_input",
                format!("Báo cáo theo tháng tối đa {MAX_MONTHS} tháng."),
            ));
        }
        let end = month_end(cur);
        let lo = if cur < from { from } else { cur };
        let hi = if end > to { to } else { end };
        let turnover = r.code_turnover(lo, hi).await?;
        months.push(format!("{:04}-{:02}", cur.year(), u8::from(cur.month())));
        cells.push(month_cells(&turnover));
        cur = first_of_next_month(cur);
    }
    let net = |c: &Cells| c[0] - c[1];
    let gross = |c: &Cells| c[0] - c[1] - c[2];
    let operating = |c: &Cells| gross(c) + c[3] - c[4] - c[5] - c[6];
    let other = |c: &Cells| c[7] - c[8];
    let before_tax = |c: &Cells| operating(c) + other(c);

    let gross_row = amount_row(
        "20",
        "Lợi nhuận gộp về bán hàng và cung cấp dịch vụ",
        true,
        &GROSS,
        &cells,
        gross,
    );
    let net_row = amount_row(
        "10",
        "Doanh thu thuần về bán hàng và cung cấp dịch vụ",
        true,
        &GROSS[..2],
        &cells,
        net,
    );
    let margin = PnlRow {
        code: "20%".to_owned(),
        label: "Tỷ suất lãi gộp trên doanh thu thuần (%)".to_owned(),
        values: gross_row
            .values
            .iter()
            .zip(&net_row.values)
            .map(|(g, n)| bp(*g, *n))
            .collect(),
        total: bp(gross_row.total, net_row.total),
        strong: false,
        percent: true,
        accounts: Vec::new(),
        credit: true,
    };
    let rows = vec![
        amount_row(
            "01",
            "Doanh thu bán hàng và cung cấp dịch vụ (TK 511)",
            false,
            &["511"],
            &cells,
            |c| c[0],
        ),
        amount_row(
            "02",
            "Các khoản giảm trừ doanh thu (TK 521)",
            false,
            &["521"],
            &cells,
            |c| c[1],
        ),
        net_row,
        amount_row(
            "11",
            "Giá vốn hàng bán (TK 632)",
            false,
            &["632"],
            &cells,
            |c| c[2],
        ),
        gross_row,
        margin,
        amount_row(
            "21",
            "Doanh thu hoạt động tài chính (TK 515)",
            false,
            &["515"],
            &cells,
            |c| c[3],
        ),
        amount_row(
            "22",
            "Chi phí tài chính (TK 635)",
            false,
            &["635"],
            &cells,
            |c| c[4],
        ),
        amount_row(
            "25",
            "Chi phí bán hàng (TK 641)",
            false,
            &["641"],
            &cells,
            |c| c[5],
        ),
        amount_row(
            "26",
            "Chi phí quản lý doanh nghiệp (TK 642)",
            false,
            &["642"],
            &cells,
            |c| c[6],
        ),
        amount_row(
            "30",
            "Lợi nhuận thuần từ hoạt động kinh doanh",
            true,
            &OPERATING,
            &cells,
            operating,
        ),
        amount_row(
            "31",
            "Thu nhập khác (TK 711)",
            false,
            &["711"],
            &cells,
            |c| c[7],
        ),
        amount_row(
            "32",
            "Chi phí khác (TK 811)",
            false,
            &["811"],
            &cells,
            |c| c[8],
        ),
        amount_row(
            "40",
            "Lợi nhuận khác",
            false,
            &["711", "811"],
            &cells,
            other,
        ),
        amount_row(
            "50",
            "Tổng lợi nhuận kế toán trước thuế",
            true,
            &BEFORE_TAX,
            &cells,
            before_tax,
        ),
        amount_row(
            "51",
            "Chi phí thuế thu nhập doanh nghiệp (TK 821)",
            false,
            &["821"],
            &cells,
            |c| c[9],
        ),
        amount_row(
            "60",
            "Lợi nhuận sau thuế thu nhập doanh nghiệp",
            true,
            &AFTER_TAX,
            &cells,
            |c| before_tax(c) - c[9],
        ),
    ];
    Ok(MonthlyPnl {
        from: format_date(from),
        to: format_date(to),
        months,
        rows,
        note: PNL_NOTE.to_owned(),
    })
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct CompareRow {
    pub code: String,
    pub name: String,
    pub current: i64,
    pub previous: i64,
    pub change: i64,
    pub change_bp: Option<i64>,
    pub share_bp: i64,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct Compare {
    pub from: String,
    pub to: String,
    pub prev_from: String,
    pub prev_to: String,
    pub prefix: String,
    pub side: String,
    pub rows: Vec<CompareRow>,
    pub total: CompareRow,
    pub note: String,
}

fn back_months(first: Date, n: i32) -> Option<Date> {
    let total = first.year() * 12 + i32::from(u8::from(first.month())) - 1 - n;
    let m = Month::try_from(u8::try_from(total.rem_euclid(12)).ok()? + 1).ok()?;
    Date::from_calendar_date(total.div_euclid(12), m, 1).ok()
}

pub fn previous_range(mode: &str, from: Date, to: Date) -> Result<(Date, Date), AppError> {
    check_range(from, to)?;
    let early = || AppError::bad_request("invalid_input", "Ngày bắt đầu quá sớm.");
    match mode {
        "prev" => {
            let prev_to = from.previous_day().ok_or_else(early)?;
            if from.day() == 1 && month_end(to) == to {
                let span = (to.year() - from.year()) * 12 + i32::from(u8::from(to.month()))
                    - i32::from(u8::from(from.month()))
                    + 1;
                return Ok((back_months(from, span).ok_or_else(early)?, prev_to));
            }
            Ok((prev_to - (to - from), prev_to))
        }
        "year" => Ok((year_before(from), year_before_end(to))),
        _ => Err(AppError::bad_request(
            "invalid_input",
            "Kỳ so sánh phải là prev (kỳ liền trước) hoặc year (cùng kỳ năm trước).",
        )),
    }
}

fn group_turnover(
    turnover: &[vab_app::ledger_read::CodeTurnover],
    prefix: &str,
    level: usize,
    debit_side: bool,
) -> BTreeMap<String, i64> {
    let mut out: BTreeMap<String, i64> = BTreeMap::new();
    for t in turnover {
        if !t.code.starts_with(prefix) {
            continue;
        }
        let key: String = t.code.chars().take(level.max(prefix.len())).collect();
        let v = if debit_side {
            t.debit - t.credit
        } else {
            t.credit - t.debit
        };
        *out.entry(key).or_default() += v;
    }
    out
}

pub async fn compare<R: LedgerRead>(
    r: &R,
    prefix: &str,
    level: usize,
    side: &str,
    (from, to): (Date, Date),
    (prev_from, prev_to): (Date, Date),
) -> Result<Compare, AppError> {
    check_range(from, to)?;
    check_order(prev_from, prev_to)?;
    if prefix.is_empty() || !prefix.bytes().all(|b| b.is_ascii_digit()) || prefix.len() > 8 {
        return Err(AppError::bad_request(
            "invalid_input",
            "Tiền tố tài khoản phải gồm 1 đến 8 chữ số.",
        ));
    }
    let debit_side = match side {
        "debit" => true,
        "credit" => false,
        _ => {
            return Err(AppError::bad_request(
                "invalid_input",
                "Bên tính số dương phải là debit hoặc credit.",
            ));
        }
    };
    let level = level.clamp(1, 8);
    let cur = group_turnover(&r.code_turnover(from, to).await?, prefix, level, debit_side);
    let prev = group_turnover(
        &r.code_turnover(prev_from, prev_to).await?,
        prefix,
        level,
        debit_side,
    );
    let names: HashMap<String, String> = r.account_names().await?.into_iter().collect();
    let mut codes: Vec<&String> = cur.keys().chain(prev.keys()).collect();
    codes.sort();
    codes.dedup();
    let total_cur: i64 = cur.values().sum();
    let total_prev: i64 = prev.values().sum();
    let mk = |code: &str, name: String, c: i64, p: i64| CompareRow {
        code: code.to_owned(),
        name,
        current: c,
        previous: p,
        change: c - p,
        change_bp: if p == 0 {
            None
        } else {
            Some(bp(c - p, p.abs()))
        },
        share_bp: bp(c, total_cur),
    };
    let rows: Vec<CompareRow> = codes
        .into_iter()
        .map(|code| {
            let c = cur.get(code).copied().unwrap_or(0);
            let p = prev.get(code).copied().unwrap_or(0);
            mk(code, names.get(code).cloned().unwrap_or_default(), c, p)
        })
        .filter(|row| row.current != 0 || row.previous != 0)
        .collect();
    let mut total = mk("", "Cộng".to_owned(), total_cur, total_prev);
    total.share_bp = if total_cur == 0 { 0 } else { 10_000 };
    Ok(Compare {
        from: format_date(from),
        to: format_date(to),
        prev_from: format_date(prev_from),
        prev_to: format_date(prev_to),
        prefix: prefix.to_owned(),
        side: side.to_owned(),
        rows,
        total,
        note: COMPARE_NOTE.to_owned(),
    })
}

#[derive(Clone, Debug, Serialize, Default, utoipa::ToSchema)]
pub struct TwoWayRow {
    pub object_code: String,
    pub object_name: String,
    pub receivable_open: i64,
    pub payable_open: i64,
    pub receivable_close: i64,
    pub payable_close: i64,
    pub net_close: i64,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct TwoWay {
    pub from: String,
    pub to: String,
    pub rows: Vec<TwoWayRow>,
    pub total: TwoWayRow,
    pub note: String,
}

pub async fn two_way<R: LedgerRead>(
    r: &R,
    from: Date,
    to: Date,
    only_both: bool,
) -> Result<TwoWay, AppError> {
    check_range(from, to)?;
    let mut map: BTreeMap<String, (TwoWayRow, bool, bool)> = BTreeMap::new();
    for b in r.partner_balances(from, to).await? {
        if b.object_code.is_empty() || (b.open == 0 && b.close == 0) {
            continue;
        }
        let e = map.entry(b.object_code.clone()).or_insert_with(|| {
            (
                TwoWayRow {
                    object_code: b.object_code.clone(),
                    object_name: b.object_name.clone(),
                    ..TwoWayRow::default()
                },
                false,
                false,
            )
        });
        if b.account == "131" {
            e.0.receivable_open = b.open;
            e.0.receivable_close = b.close;
            e.1 = true;
        } else if b.account == "331" {
            e.0.payable_open = -b.open;
            e.0.payable_close = -b.close;
            e.2 = true;
        }
    }
    let mut rows: Vec<TwoWayRow> = map
        .into_values()
        .filter(|(_, has_ar, has_ap)| if only_both { *has_ar && *has_ap } else { true })
        .map(|(mut row, _, _)| {
            row.net_close = row.receivable_close - row.payable_close;
            row
        })
        .collect();
    rows.sort_by(|a, b| {
        b.net_close
            .abs()
            .cmp(&a.net_close.abs())
            .then(a.object_code.cmp(&b.object_code))
    });
    let mut total = TwoWayRow {
        object_name: "Cộng".to_owned(),
        ..TwoWayRow::default()
    };
    for row in &rows {
        total.receivable_open += row.receivable_open;
        total.payable_open += row.payable_open;
        total.receivable_close += row.receivable_close;
        total.payable_close += row.payable_close;
        total.net_close += row.net_close;
    }
    Ok(TwoWay {
        from: format_date(from),
        to: format_date(to),
        rows,
        total,
        note: TWOWAY_NOTE.to_owned(),
    })
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct CrossHead {
    pub code: String,
    pub name: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct CrossRow {
    pub code: String,
    pub name: String,
    pub cells: Vec<i64>,
    pub total: i64,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct Cross {
    pub row_kind: DimKind,
    pub row_label: String,
    pub col_kind: DimKind,
    pub col_label: String,
    pub from: String,
    pub to: String,
    pub prefix: String,
    pub side: String,
    pub cols: Vec<CrossHead>,
    pub rows: Vec<CrossRow>,
    pub col_totals: Vec<i64>,
    pub total: i64,
    pub note: String,
}

fn head_name(code: &str, name: &str) -> String {
    if code.is_empty() {
        UNASSIGNED.to_owned()
    } else {
        name.to_owned()
    }
}

pub async fn cross<R: LedgerRead>(
    r: &R,
    row_kind: DimKind,
    col_kind: DimKind,
    prefix: &str,
    side: &str,
    from: Date,
    to: Date,
) -> Result<Cross, AppError> {
    check_range(from, to)?;
    if row_kind == col_kind {
        return Err(AppError::bad_request(
            "invalid_dimension",
            "Hai chiều của bảng chéo phải khác nhau.",
        ));
    }
    if !prefix.bytes().all(|b| b.is_ascii_digit()) || prefix.len() > 8 {
        return Err(AppError::bad_request(
            "invalid_input",
            "Tiền tố tài khoản chỉ gồm chữ số, tối đa 8 ký tự.",
        ));
    }
    let debit_side = match side {
        "debit" => true,
        "credit" => false,
        _ => {
            return Err(AppError::bad_request(
                "invalid_input",
                "Bên tính số dương phải là debit hoặc credit.",
            ));
        }
    };
    let data = r
        .dimension_cross(row_kind, col_kind, prefix, from, to)
        .await?;
    let mut cols: Vec<CrossHead> = Vec::new();
    let mut rows: Vec<CrossHead> = Vec::new();
    for d in &data {
        if !cols.iter().any(|c| c.code == d.col_code) {
            cols.push(CrossHead {
                code: d.col_code.clone(),
                name: head_name(&d.col_code, &d.col_name),
            });
        }
        if !rows.iter().any(|c| c.code == d.row_code) {
            rows.push(CrossHead {
                code: d.row_code.clone(),
                name: head_name(&d.row_code, &d.row_name),
            });
        }
    }
    let order = |a: &CrossHead, b: &CrossHead| {
        a.code
            .is_empty()
            .cmp(&b.code.is_empty())
            .then(a.code.cmp(&b.code))
    };
    cols.sort_by(order);
    rows.sort_by(order);
    if cols.len() > MAX_CROSS || rows.len() > MAX_CROSS {
        return Err(AppError::bad_request(
            "invalid_input",
            format!(
                "Bảng chéo tối đa {MAX_CROSS} dòng và {MAX_CROSS} cột; hãy thu hẹp khoảng ngày hoặc tài khoản."
            ),
        ));
    }
    let mut out: Vec<CrossRow> = rows
        .iter()
        .map(|h| CrossRow {
            code: h.code.clone(),
            name: h.name.clone(),
            cells: vec![0; cols.len()],
            total: 0,
        })
        .collect();
    let mut col_totals = vec![0i64; cols.len()];
    for d in &data {
        let v = if debit_side {
            d.debit - d.credit
        } else {
            d.credit - d.debit
        };
        let (Some(ri), Some(ci)) = (
            rows.iter().position(|h| h.code == d.row_code),
            cols.iter().position(|h| h.code == d.col_code),
        ) else {
            continue;
        };
        out[ri].cells[ci] += v;
        out[ri].total += v;
        col_totals[ci] += v;
    }
    let total = out.iter().map(|x| x.total).sum();
    Ok(Cross {
        row_kind,
        row_label: row_kind.label().to_owned(),
        col_kind,
        col_label: col_kind.label().to_owned(),
        from: format_date(from),
        to: format_date(to),
        prefix: prefix.to_owned(),
        side: side.to_owned(),
        cols,
        rows: out,
        col_totals,
        total,
        note: CROSS_NOTE.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u8, day: u8) -> Date {
        Date::from_calendar_date(y, Month::try_from(m).expect("month"), day).expect("date")
    }

    #[test]
    fn basis_points_round_down_and_guard_zero() {
        assert_eq!(bp(25, 100), 2_500);
        assert_eq!(bp(1, 3), 3_333);
        assert_eq!(bp(5, 0), 0);
        assert_eq!(bp(-50, 200), -2_500);
    }

    #[test]
    fn previous_range_has_the_same_length_and_year_shift_handles_leap_day() {
        let (pf, pt) = previous_range("prev", d(2026, 4, 1), d(2026, 6, 30)).expect("prev");
        assert_eq!((pf, pt), (d(2026, 1, 1), d(2026, 3, 31)));
        let (pf, pt) = previous_range("prev", d(2026, 1, 1), d(2026, 1, 31)).expect("prev");
        assert_eq!((pf, pt), (d(2025, 12, 1), d(2025, 12, 31)));
        let (pf, pt) = previous_range("prev", d(2026, 4, 5), d(2026, 4, 14)).expect("prev");
        assert_eq!((pf, pt), (d(2026, 3, 26), d(2026, 4, 4)));
        let (yf, yt) = previous_range("year", d(2028, 2, 29), d(2028, 3, 31)).expect("year");
        assert_eq!((yf, yt), (d(2027, 2, 28), d(2027, 3, 31)));
        assert!(previous_range("none", d(2026, 1, 1), d(2026, 1, 31)).is_err());
    }

    #[test]
    fn api_001_a_far_period_is_refused_not_a_panic() {
        for mode in ["prev", "year"] {
            assert!(previous_range(mode, d(1, 1, 1), d(9999, 12, 31)).is_err());
            assert!(previous_range(mode, d(2100, 12, 1), d(2101, 1, 1)).is_err());
            assert!(previous_range(mode, d(1900, 1, 1), d(2100, 12, 31)).is_ok());
        }
    }

    #[test]
    fn month_cells_split_accounts_and_signs() {
        use vab_app::ledger_read::CodeTurnover;
        let t = |code: &str, debit: i64, credit: i64| CodeTurnover {
            code: code.to_owned(),
            contra: None,
            debit,
            credit,
        };
        let c = month_cells(&[
            t("5111", 0, 1_000),
            t("5211", 100, 0),
            t("632", 600, 0),
            t("6421", 50, 0),
            t("8211", 20, 0),
            t("1111", 9, 9),
        ]);
        assert_eq!((c[0], c[1], c[2], c[6], c[9]), (1_000, 100, 600, 50, 20));
    }

    #[test]
    fn group_turnover_keeps_the_requested_digits_and_side() {
        use vab_app::ledger_read::CodeTurnover;
        let t = |code: &str, debit: i64, credit: i64| CodeTurnover {
            code: code.to_owned(),
            contra: None,
            debit,
            credit,
        };
        let g = group_turnover(
            &[t("6421", 30, 0), t("6422", 20, 5), t("5111", 0, 9)],
            "6",
            3,
            true,
        );
        assert_eq!(g.get("642"), Some(&45));
        assert_eq!(g.len(), 1);
    }
}
