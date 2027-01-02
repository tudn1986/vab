use crate::statements::{StatementResult, run_statement};
use crate::vat::invoice_list;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use time::Date;
use vab_app::AppError;
use vab_app::ledger_read::{CloseFacts, ClosingRead, LedgerRead, TaxRead};
use vab_catalog::Catalog;
use vab_domain::PeriodId;
use vab_domain::dates::format_date;
use vab_domain::permission::{Action, Actor, Function};

mod extra;

pub trait CloseSource: LedgerRead + TaxRead + ClosingRead {}
impl<T: LedgerRead + TaxRead + ClosingRead> CloseSource for T {}

#[derive(Clone, Copy, Debug, Serialize, utoipa::ToSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Block,
    Warn,
}

#[derive(Clone, Copy, Debug, Serialize, utoipa::ToSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Ok,
    Fail,
    Skip,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct PreCloseCheck {
    pub code: &'static str,
    pub name: &'static str,
    pub level: Level,
    pub outcome: Outcome,
    pub message: String,
    pub details: Vec<String>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct PreCloseReport {
    pub period_id: String,
    pub from: String,
    pub to: String,
    pub last_of_year: bool,
    pub checks: Vec<PreCloseCheck>,
    pub blocking: usize,
    pub warnings: usize,
}

const MAX_DETAILS: usize = 20;

fn check(
    code: &'static str,
    name: &'static str,
    level: Level,
    outcome: Outcome,
    message: impl Into<String>,
    mut details: Vec<String>,
) -> PreCloseCheck {
    details.truncate(MAX_DETAILS);
    PreCloseCheck {
        code,
        name,
        level,
        outcome,
        message: message.into(),
        details,
    }
}

fn pass(
    code: &'static str,
    name: &'static str,
    level: Level,
    msg: impl Into<String>,
) -> PreCloseCheck {
    check(code, name, level, Outcome::Ok, msg, vec![])
}

fn skip(
    code: &'static str,
    name: &'static str,
    level: Level,
    msg: impl Into<String>,
) -> PreCloseCheck {
    check(code, name, level, Outcome::Skip, msg, vec![])
}

fn vnd(n: i64) -> String {
    let s = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(ch);
    }
    if n < 0 { format!("-{out}") } else { out }
}

fn dmy(d: &str) -> String {
    match (d.get(8..10), d.get(5..7), d.get(0..4)) {
        (Some(dd), Some(mm), Some(yy)) => format!("{dd}/{mm}/{yy}"),
        _ => d.to_owned(),
    }
}

pub async fn pre_close_check<R: CloseSource>(
    db_: &R,
    actor: &Actor,
    cat: &Catalog,
    period: PeriodId,
) -> Result<PreCloseReport, AppError> {
    if !(actor.has(Function::PeriodLock, Action::USE) || actor.has(Function::Reports, Action::USE))
    {
        return Err(AppError::forbidden());
    }
    pre_close_run(db_, cat, period).await
}

pub async fn pre_close_run<R: CloseSource>(
    db_: &R,
    cat: &Catalog,
    period: PeriodId,
) -> Result<PreCloseReport, AppError> {
    let (p, fy) = db_.period_and_year(period).await?;
    let last_of_year = p.end == fy.end;
    let (from, to) = (p.start, p.end);
    let facts = db_.close_facts(from, to).await?;

    let mut checks = vec![
        pc01_integrity(db_).await?,
        pc02_pending(db_, from, to).await?,
        pc04_negative_cash(db_, from, to).await?,
        pc05_vat_book(db_, from, to).await?,
        pc06_non_cash(db_, from, to).await?,
        pc07_fx(db_, &facts, p.number, to).await?,
        pc08_carry(db_, last_of_year, fy.start, fy.end).await?,
        pc09_balance_sheet(db_, cat, from, to).await,
        pc10_profit(db_, cat, last_of_year, fy.start, to).await,
        pc11_cash_flow(db_, cat, from, to).await,
    ];
    checks.push(extra::pc12_package(db_, cat).await?);
    checks.extend(extra::all(&facts, from, to));
    let count = |level: Level| {
        checks
            .iter()
            .filter(|c| c.level == level && c.outcome == Outcome::Fail)
            .count()
    };
    let (blocking, warnings) = (count(Level::Block), count(Level::Warn));
    Ok(PreCloseReport {
        period_id: period.to_string(),
        from: format_date(from),
        to: format_date(to),
        last_of_year,
        checks,
        blocking,
        warnings,
    })
}

const N01: &str =
    "Toàn vẹn sổ cái (bút toán cân, số liên tục, số dư tổng hợp = chi tiết, chuỗi nhật ký)";

async fn pc01_integrity<R: CloseSource>(db_: &R) -> Result<PreCloseCheck, AppError> {
    let rep = db_.verify_books().await?;
    Ok(if rep.ok() {
        pass(
            "PC-01",
            N01,
            Level::Block,
            format!(
                "Đạt ({} bút toán, {} sự kiện nhật ký).",
                rep.entries, rep.audit_events
            ),
        )
    } else {
        check(
            "PC-01",
            N01,
            Level::Block,
            Outcome::Fail,
            format!(
                "Có {} điểm sai trong sổ: phải xử lý trước khi khóa kỳ.",
                rep.issues.len()
            ),
            rep.issues,
        )
    })
}

async fn pc02_pending<R: CloseSource>(
    db_: &R,
    from: Date,
    to: Date,
) -> Result<PreCloseCheck, AppError> {
    const NAME: &str = "Không còn chứng từ chưa ghi sổ trong kỳ";
    let rows = db_.pending_vouchers(from, to).await?;
    let mut details = Vec::new();
    for r in &rows {
        let label = match r.status.as_str() {
            "draft" => "nháp",
            "submitted" => "chờ duyệt",
            _ => "đã duyệt, chờ ghi sổ",
        };
        details.push(format!(
            "{} {} ngày {}: {label}",
            r.voucher_type,
            r.voucher_no,
            dmy(&r.posting_date),
        ));
    }
    Ok(if rows.is_empty() {
        pass("PC-02", NAME, Level::Warn, "Đạt.")
    } else {
        check(
            "PC-02",
            NAME,
            Level::Warn,
            Outcome::Fail,
            format!(
                "Còn {} chứng từ chưa ghi sổ trong kỳ; khóa kỳ xong sẽ không ghi sổ được nữa.",
                rows.len()
            ),
            details,
        )
    })
}

async fn pc04_negative_cash<R: CloseSource>(
    db_: &R,
    from: Date,
    to: Date,
) -> Result<PreCloseCheck, AppError> {
    const NAME: &str = "Quỹ và tiền gửi không âm tại mọi ngày trong kỳ";
    let rows = db_.cash_daily(to).await?;
    let (from_s, to_s) = (format_date(from), format_date(to));
    let mut details = Vec::new();
    let mut run: BTreeMap<String, i64> = BTreeMap::new();
    let mut flagged: HashSet<String> = HashSet::new();
    let mut seen_in_period: HashSet<String> = HashSet::new();
    for r in &rows {
        let (code, d, net) = (r.code.clone(), r.date.clone(), r.net);
        let bal = run.entry(code.clone()).or_insert(0);
        if d >= from_s
            && seen_in_period.insert(code.clone())
            && *bal < 0
            && flagged.insert(code.clone())
        {
            details.push(format!(
                "TK {code} âm {} từ trước đầu kỳ (chuyển sang từ kỳ trước)",
                vnd(-*bal)
            ));
        }
        *bal += net;
        if *bal < 0 && d >= from_s && d <= to_s && flagged.insert(code.clone()) {
            details.push(format!("TK {code} âm {} từ ngày {}", vnd(-*bal), dmy(&d)));
        }
    }
    for (code, bal) in &run {
        if *bal < 0 && !flagged.contains(code) {
            details.push(format!(
                "TK {code} âm {} suốt kỳ (số dư chuyển sang từ kỳ trước)",
                vnd(-*bal)
            ));
        }
    }
    Ok(if details.is_empty() {
        pass("PC-04", NAME, Level::Warn, "Đạt.")
    } else {
        check(
            "PC-04",
            NAME,
            Level::Warn,
            Outcome::Fail,
            format!(
                "{} tài khoản tiền có số dư Có trong kỳ (chi vượt tiền có hoặc ghi sai ngày).",
                details.len()
            ),
            details,
        )
    })
}

async fn pc05_vat_book<R: CloseSource>(
    db_: &R,
    from: Date,
    to: Date,
) -> Result<PreCloseCheck, AppError> {
    const NAME: &str = "Bảng kê hóa đơn khớp phát sinh thuế GTGT (133, 3331) của kỳ";
    let offsets = db_.vat_offset_by_posting(from, to).await?;
    let mut details = Vec::new();
    for (dir, label) in [("input", "đầu vào (133)"), ("output", "đầu ra (3331)")] {
        let l = invoice_list(db_, dir, from, to).await?;
        let diff = l.difference - offsets;
        if diff != 0 {
            details.push(format!(
                "Thuế {label}: bảng kê {} đồng, sổ cái {} đồng (chưa kể khấu trừ cuối kỳ {} đồng), lệch {} đồng",
                vnd(l.total_vat),
                vnd(l.ledger_vat),
                vnd(offsets),
                vnd(diff)
            ));
        }
    }
    Ok(if details.is_empty() {
        pass("PC-05", NAME, Level::Warn, "Đạt.")
    } else {
        check(
            "PC-05",
            NAME,
            Level::Warn,
            Outcome::Fail,
            "Có bút toán thuế không có hóa đơn đi kèm (hoặc hóa đơn chưa ghi thuế vào sổ). Điều chỉnh, trả lại hàng chưa vào bảng kê cũng hiện ở đây.",
            details,
        )
    })
}

struct PayItem {
    amount: i64,
    voucher_no: String,
    cash: bool,
}

fn cash_paid_fifo(items: &[PayItem], out: &mut HashMap<String, i64>) {
    let mut open: VecDeque<(String, i64)> = VecDeque::new();
    let (mut adv_cash, mut adv_other) = (0i64, 0i64);
    for it in items {
        if it.amount > 0 {
            let paid = out.entry(it.voucher_no.clone()).or_insert(0);
            let mut rest = it.amount;
            let c = adv_cash.min(rest);
            adv_cash -= c;
            rest -= c;
            *paid += c;
            let o = adv_other.min(rest);
            adv_other -= o;
            rest -= o;
            if rest > 0 {
                open.push_back((it.voucher_no.clone(), rest));
            }
        } else if it.amount < 0 {
            let mut need = -it.amount;
            while need > 0 {
                let Some(front) = open.front_mut() else { break };
                let take = front.1.min(need);
                front.1 -= take;
                need -= take;
                if it.cash {
                    *out.entry(front.0.clone()).or_insert(0) += take;
                }
                if front.1 == 0 {
                    open.pop_front();
                }
            }
            if need > 0 {
                if it.cash {
                    adv_cash += need;
                } else {
                    adv_other += need;
                }
            }
        }
    }
}

async fn pc06_non_cash<R: CloseSource>(
    db_: &R,
    from: Date,
    to: Date,
) -> Result<PreCloseCheck, AppError> {
    const NAME: &str =
        "Hóa đơn mua từ ngưỡng không thanh toán bằng tiền mặt (điều kiện khấu trừ GTGT)";
    let threshold = db_.report_settings().await?.non_cash_threshold;
    if threshold <= 0 {
        return Ok(skip(
            "PC-06",
            NAME,
            Level::Warn,
            "Chưa đặt ngưỡng thanh toán không dùng tiền mặt.",
        ));
    }
    let mut big: BTreeMap<String, (i64, String, String)> = BTreeMap::new();
    for r in &invoice_list(db_, "input", from, to).await?.rows {
        let gross = r.base + r.vat;
        if gross >= threshold && big.get(&r.voucher_no).is_none_or(|e| gross > e.0) {
            let number = format!("{} {}", r.series, r.number).trim().to_owned();
            big.insert(
                r.voucher_no.clone(),
                (gross, r.posting_date.clone(), number),
            );
        }
    }
    if big.is_empty() {
        return Ok(pass(
            "PC-06",
            NAME,
            Level::Warn,
            format!("Không có hóa đơn mua từ {} đồng trong kỳ.", vnd(threshold)),
        ));
    }

    let mut by_supplier: BTreeMap<String, Vec<PayItem>> = BTreeMap::new();
    for r in db_.payable_lines(to).await? {
        by_supplier.entry(r.object).or_default().push(PayItem {
            amount: if r.credit { r.amount } else { -r.amount },
            voucher_no: r.voucher_no,
            cash: r.cash,
        });
    }
    let mut paid_cash: HashMap<String, i64> = HashMap::new();
    let mut on_331: HashSet<String> = HashSet::new();
    for items in by_supplier.values() {
        on_331.extend(
            items
                .iter()
                .filter(|x| x.amount > 0)
                .map(|x| x.voucher_no.clone()),
        );
        cash_paid_fifo(items, &mut paid_cash);
    }
    let direct_cash: HashSet<String> = db_
        .direct_cash_vouchers(from, to)
        .await?
        .into_iter()
        .collect();

    let mut details = Vec::new();
    for (vno, (gross, date, number)) in &big {
        let cash = if on_331.contains(vno) {
            paid_cash.get(vno).copied().unwrap_or(0)
        } else if direct_cash.contains(vno) {
            *gross
        } else {
            0
        };
        if cash > 0 {
            details.push(format!(
                "Chứng từ {vno} (hóa đơn {number}, ngày {}): {} đồng, đã trả bằng tiền mặt {} đồng",
                dmy(date),
                vnd(*gross),
                vnd(cash.min(*gross))
            ));
        }
    }
    Ok(if details.is_empty() {
        pass(
            "PC-06",
            NAME,
            Level::Warn,
            format!(
                "Đạt: {} hóa đơn từ {} đồng chưa thấy trả bằng tiền mặt.",
                big.len(),
                vnd(threshold)
            ),
        )
    } else {
        check(
            "PC-06",
            NAME,
            Level::Warn,
            Outcome::Fail,
            format!(
                "{} hóa đơn từ {} đồng có phần trả bằng tiền mặt, thuế GTGT đầu vào có thể không được khấu trừ (chuyên gia thuế xác nhận). Sổ không ghi phiếu chi nào trả hóa đơn nào nên tiền trả được trừ vào khoản cũ nhất của nhà cung cấp trước.",
                details.len(),
                vnd(threshold)
            ),
            details,
        )
    })
}

async fn pc07_fx<R: CloseSource>(
    db_: &R,
    facts: &CloseFacts,
    number: u8,
    to: Date,
) -> Result<PreCloseCheck, AppError> {
    const NAME: &str = "Đã đánh giá lại các khoản mục tiền tệ gốc ngoại tệ (kỳ cuối quý)";
    let enabled = db_.report_settings().await?.foreign_enabled;
    if !enabled {
        return Ok(skip(
            "PC-07",
            NAME,
            Level::Warn,
            "Dữ liệu không dùng ngoại tệ.",
        ));
    }
    if !number.is_multiple_of(3) {
        return Ok(skip("PC-07", NAME, Level::Warn, "Không phải kỳ cuối quý."));
    }
    let (n, gain, loss) = db_.fx_pending(to).await?;
    let day = format_date(to);
    let stale: Vec<String> = facts
        .fx_rate_days
        .iter()
        .filter(|(_, d)| d.as_deref() != Some(day.as_str()))
        .map(|(cur, d)| match d {
            Some(d) => format!(
                "{cur}: tỷ giá đang dùng là của ngày {}, chưa có tỷ giá ngày {}",
                dmy(d),
                dmy(&day)
            ),
            None => format!("{cur}: chưa có tỷ giá nào đến ngày {}", dmy(&day)),
        })
        .collect();
    let skipped = db_.fx_skipped_notes(to).await?;
    Ok(if n == 0 && stale.is_empty() {
        let message = if skipped.is_empty() {
            "Đạt.".to_owned()
        } else {
            format!("Đạt. Có {} khoản cố ý không đánh giá lại.", skipped.len())
        };
        let mut c = pass("PC-07", NAME, Level::Warn, &message);
        c.details = skipped;
        c
    } else if n == 0 {
        check(
            "PC-07",
            NAME,
            Level::Warn,
            Outcome::Fail,
            format!(
                "Tỷ giá dùng để đánh giá lại không phải tỷ giá ngày {}. Nhập tỷ giá ngày cuối kỳ rồi đánh giá lại.",
                dmy(&day)
            ),
            stale,
        )
    } else {
        check(
            "PC-07",
            NAME,
            Level::Warn,
            Outcome::Fail,
            format!(
                "Còn {n} khoản chưa đánh giá lại tại {} (lãi {} đồng, lỗ {} đồng). Vào Tổng hợp ▸ Đánh giá lại ngoại tệ.",
                dmy(&format_date(to)),
                vnd(gain),
                vnd(loss)
            ),
            stale.into_iter().chain(skipped).collect(),
        )
    })
}

async fn pc08_carry<R: CloseSource>(
    db_: &R,
    last: bool,
    fy_start: Date,
    fy_end: Date,
) -> Result<PreCloseCheck, AppError> {
    const NAME: &str = "Kết chuyển lãi lỗ xong (kỳ cuối năm): số dư các TK loại 5–8 đã về 0";
    if !last {
        return Ok(skip(
            "PC-08",
            NAME,
            Level::Block,
            "Không phải kỳ cuối năm tài chính.",
        ));
    }
    let n = db_.closing_pending(fy_start, fy_end).await?;
    let left = db_
        .prefix_net("911", vab_app::ledger_read::NetCutoff::UpTo(fy_end))
        .await?;
    Ok(if n == 0 && left == 0 {
        pass("PC-08", NAME, Level::Block, "Đạt.")
    } else if n == 0 {
        check(
            "PC-08",
            NAME,
            Level::Block,
            Outcome::Fail,
            format!(
                "TK 911 còn số dư {} {} đồng lũy kế đến {}. Kết chuyển hết sang TK 421 trước khi khóa kỳ cuối năm.",
                if left > 0 { "Nợ" } else { "Có" },
                vnd(left.abs()),
                dmy(&format_date(fy_end))
            ),
            vec![],
        )
    } else {
        check(
            "PC-08",
            NAME,
            Level::Block,
            Outcome::Fail,
            format!(
                "Còn {n} dòng kết chuyển chưa ghi. Ghi kết chuyển (Kỳ và cuối kỳ) trước khi khóa kỳ cuối năm."
            ),
            vec![],
        )
    })
}

fn statement_value(r: &StatementResult, code: &str) -> i64 {
    r.rows
        .iter()
        .find(|x| x.code == code)
        .and_then(|x| x.values.first().copied())
        .unwrap_or(0)
}

fn not_run(code: &'static str, name: &'static str, e: &AppError) -> PreCloseCheck {
    skip(
        code,
        name,
        Level::Warn,
        format!("Không chạy được: {}", e.message_vi),
    )
}

async fn pc09_balance_sheet<R: CloseSource>(
    db_: &R,
    cat: &Catalog,
    from: Date,
    to: Date,
) -> PreCloseCheck {
    const NAME: &str = "B01: Tổng tài sản = Tổng nguồn vốn";
    match run_statement(db_, cat, "B01", from, to).await {
        Err(e) => not_run("PC-09", NAME, &e),
        Ok(r) => {
            let bad: Vec<String> = r
                .checks
                .iter()
                .filter(|c| !c.ok)
                .map(|c| format!("{}: {} ≠ {}", c.name, vnd(c.left), vnd(c.right)))
                .collect();
            if bad.is_empty() {
                pass("PC-09", NAME, Level::Warn, "Đạt.")
            } else {
                check(
                    "PC-09",
                    NAME,
                    Level::Warn,
                    Outcome::Fail,
                    "B01 không cân (kiểm tra số dư Có của tài khoản tài sản, số dư Nợ của nguồn vốn).",
                    bad,
                )
            }
        }
    }
}

async fn pc10_profit<R: CloseSource>(
    db_: &R,
    cat: &Catalog,
    last: bool,
    fy_start: Date,
    to: Date,
) -> PreCloseCheck {
    const NAME: &str = "B02: lợi nhuận sau thuế của năm = số kết chuyển vào TK 4212";
    if !last {
        return skip(
            "PC-10",
            NAME,
            Level::Warn,
            "Không phải kỳ cuối năm tài chính.",
        );
    }
    let carried = db_
        .closing_profit(fy_start, to)
        .await
        .map(|p| (p.entries, p.net));
    let (n, net) = match carried {
        Ok(x) => x,
        Err(e) => return not_run("PC-10", NAME, &e),
    };
    if n == 0 {
        return skip(
            "PC-10",
            NAME,
            Level::Warn,
            "Chưa có bút toán kết chuyển trong năm.",
        );
    }
    match run_statement(db_, cat, "B02", fy_start, to).await {
        Err(e) => not_run("PC-10", NAME, &e),
        Ok(r) => {
            let code = cat.statement("B02").map_or("60", |d| d.profit_code());
            let profit = statement_value(&r, code);
            if profit == net {
                pass(
                    "PC-10",
                    NAME,
                    Level::Warn,
                    format!("Đạt: {} đồng.", vnd(profit)),
                )
            } else {
                check(
                    "PC-10",
                    NAME,
                    Level::Warn,
                    Outcome::Fail,
                    format!(
                        "B02 ra {} đồng, kết chuyển vào 4212 là {} đồng: có tài khoản kết quả ngoài các chỉ tiêu của B02 hoặc kết chuyển chưa đủ.",
                        vnd(profit),
                        vnd(net)
                    ),
                    vec![],
                )
            }
        }
    }
}

fn cash_flow_issues(b03: &StatementResult, b01: &StatementResult) -> Vec<String> {
    let mut issues: Vec<String> = b03
        .checks
        .iter()
        .filter(|c| !c.ok)
        .map(|c| format!("{}: chưa phân loại {} đồng", c.name, vnd(c.left)))
        .collect();
    let (end03, end01) = (statement_value(b03, "70"), statement_value(b01, "110"));
    if end03 != end01 {
        issues.push(format!(
            "Tiền cuối kỳ trên B03 {} đồng, trên B01 {} đồng",
            vnd(end03),
            vnd(end01)
        ));
    }
    issues
}

async fn pc11_cash_flow<R: CloseSource>(
    db_: &R,
    cat: &Catalog,
    from: Date,
    to: Date,
) -> PreCloseCheck {
    const NAME: &str =
        "B03: mọi dòng tiền đã phân loại, tiền cuối kỳ khớp B01 (ít nhất một phương pháp)";
    if cat.statement("B03").is_none() {
        return skip(
            "PC-11",
            NAME,
            Level::Warn,
            "Chế độ kế toán này không lập báo cáo lưu chuyển tiền tệ.",
        );
    }
    let b01 = match run_statement(db_, cat, "B01", from, to).await {
        Ok(r) => r,
        Err(e) => return not_run("PC-11", NAME, &e),
    };
    let mut good: Vec<&str> = Vec::new();
    let mut details: Vec<String> = Vec::new();
    for (code, label) in [("B03", "trực tiếp"), ("B03G", "gián tiếp")] {
        let r = match run_statement(db_, cat, code, from, to).await {
            Ok(r) => r,
            Err(e) => return not_run("PC-11", NAME, &e),
        };
        let issues = cash_flow_issues(&r, &b01);
        if issues.is_empty() {
            good.push(label);
        } else {
            details.extend(
                issues
                    .into_iter()
                    .map(|d| format!("Phương pháp {label}: {d}")),
            );
        }
    }
    if good.is_empty() {
        check(
            "PC-11",
            NAME,
            Level::Warn,
            Outcome::Fail,
            "B03: cả hai phương pháp đều còn dòng tiền chưa phân loại hoặc lệch B01.",
            details,
        )
    } else {
        pass(
            "PC-11",
            NAME,
            Level::Warn,
            format!("Đạt: phương pháp {}.", good.join(" và ")),
        )
    }
}
