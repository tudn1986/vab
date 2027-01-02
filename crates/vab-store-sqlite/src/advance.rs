use crate::codec::*;
use crate::invoice_lines::{TaxedLine, expand, over_cash_threshold};
use crate::posting::context_for;
use crate::stock::{bad, pks};
use crate::vouchers::{act_in_tx, save_in_tx, unpost_for_edit_in_tx};
use crate::{Db, audit, db, in_tx};
use sqlx::SqliteConnection;
use sqlx::sqlite::SqliteRow;
use std::collections::BTreeMap;
use time::Date;
use vab_app::AppError;
use vab_app::advance::*;
use vab_app::input::{VoucherInput, VoucherLineInput};
use vab_domain::permission::{Actor, Function};
use vab_domain::tax::TaxDirection;
use vab_domain::workflow::WorkflowAction;
use vab_domain::{ObjectId, VoucherId};

mod theo_so_du;

const OPENING: &str = "opening";
const OPENING_LABEL: &str = "Số dư đầu kỳ";
const SELECT: &str = "SELECT s.*, v.voucher_no, v.memo, o.code AS ocode, o.name AS oname, \
     d.voucher_no AS dno, d.voucher_type AS dtype FROM advance_settlement s \
     JOIN voucher v ON v.id = s.voucher_id JOIN accounting_object o ON o.id = s.employee_id \
     LEFT JOIN voucher d ON d.id = s.diff_voucher_id";

struct Row {
    id: i64,
    voucher: VoucherId,
    voucher_no: String,
    memo: String,
    employee: ObjectId,
    employee_code: String,
    employee_name: String,
    account: String,
    date: Date,
    applied: i64,
    spent: i64,
    input: AdvanceSettlementInput,
    diff: Option<(VoucherId, String, String, String)>,
    version: i64,
}

fn row_of(r: &SqliteRow) -> Result<Row, AppError> {
    let input: String = col(r, "input")?;
    let diff = opt_blob_id(r, "diff_voucher_id", VoucherId::from_uuid)?;
    Ok(Row {
        id: col(r, "id")?,
        voucher: get_voucher_id(r, "voucher_id")?,
        voucher_no: col(r, "voucher_no")?,
        memo: col(r, "memo")?,
        employee: get_object_id(r, "employee_id")?,
        employee_code: col(r, "ocode")?,
        employee_name: col(r, "oname")?,
        account: col(r, "advance_account")?,
        date: s2d(&col::<String>(r, "settle_date")?)?,
        applied: col(r, "applied")?,
        spent: col(r, "spent")?,
        input: serde_json::from_str(&input).map_err(AppError::internal)?,
        version: col(r, "version")?,
        diff: match diff {
            Some(d) => Some((
                d,
                col::<Option<String>>(r, "dno")?.unwrap_or_default(),
                col::<Option<String>>(r, "dtype")?.unwrap_or_default(),
                col::<Option<String>>(r, "diff_method")?.unwrap_or_default(),
            )),
            None => None,
        },
    })
}

async fn load_one(c: &mut SqliteConnection, id: i64) -> Result<Row, AppError> {
    let r = sqlx::query(crate::sqlsafe::sql(&[SELECT, " WHERE s.id = ?1"]))
        .bind(id)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?
        .ok_or_else(|| AppError::not_found("lần quyết toán tạm ứng"))?;
    row_of(&r)
}

fn ref_of(voucher: Option<&[u8]>) -> Result<String, AppError> {
    voucher.map_or_else(|| Ok(OPENING.to_owned()), |b| Ok(uuid_of(b)?.to_string()))
}

struct Source {
    source_ref: String,
    voucher_no: String,
    voucher_type: String,
    date: Date,
    memo: String,
    amount: i64,
    settled: i64,
    returned: i64,
}

impl Source {
    fn remaining(&self) -> i64 {
        self.amount - self.settled - self.returned
    }
}

type Sources = BTreeMap<(Vec<u8>, String), Vec<Source>>;

async fn sources(
    c: &mut SqliteConnection,
    employee: Option<ObjectId>,
    until: Option<Date>,
    skip: Option<i64>,
) -> Result<Sources, AppError> {
    let emp = employee.map(|e| e.blob());
    let end = until.map(d2s);
    let mut out: Sources = BTreeMap::new();
    let rows = sqlx::query(
        "SELECT l.object_id, a.code, CASE WHEN e.kind = 'opening' THEN NULL ELSE e.voucher_id END AS vid, \
         COALESCE(v.voucher_no, 'Số dư đầu kỳ') AS vno, COALESCE(v.voucher_type, '') AS vtype, \
         MIN(e.posting_date) AS pdate, COALESCE(v.memo, '') AS memo, SUM(l.amount) AS amt, MIN(e.entry_no) AS eno \
         FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
         LEFT JOIN voucher v ON v.id = e.voucher_id \
         WHERE e.voided = 0 AND a.code LIKE '141%' AND l.side = 'D' AND l.object_id IS NOT NULL AND l.fc_currency IS NULL \
         AND (e.kind = 'opening' OR (e.voucher_id IS NOT NULL AND e.kind <> 'reversal' AND v.reversed_by IS NULL)) \
         AND (?1 IS NULL OR l.object_id = ?1) AND (?2 IS NULL OR e.posting_date <= ?2) \
         AND NOT EXISTS (SELECT 1 FROM advance_settlement s WHERE s.voucher_id = e.voucher_id OR s.diff_voucher_id = e.voucher_id) \
         GROUP BY l.object_id, a.code, vid ORDER BY pdate, eno",
    )
    .bind(&emp)
    .bind(&end)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    for r in &rows {
        let vid: Option<Vec<u8>> = col(r, "vid")?;
        out.entry((col(r, "object_id")?, col(r, "code")?))
            .or_default()
            .push(Source {
                source_ref: ref_of(vid.as_deref())?,
                voucher_no: col(r, "vno")?,
                voucher_type: col(r, "vtype")?,
                date: s2d(&col::<String>(r, "pdate")?)?,
                memo: col(r, "memo")?,
                amount: col(r, "amt")?,
                settled: 0,
                returned: 0,
            });
    }
    let linked = sqlx::query(
        "SELECT s.employee_id, s.advance_account, i.source_ref, SUM(i.amount) AS amt FROM advance_settlement_item i \
         JOIN advance_settlement s ON s.id = i.settlement_id \
         WHERE (?1 IS NULL OR s.employee_id = ?1) AND (?2 IS NULL OR s.settle_date <= ?2) AND (?3 IS NULL OR s.id <> ?3) \
         GROUP BY s.employee_id, s.advance_account, i.source_ref",
    )
    .bind(&emp)
    .bind(&end)
    .bind(skip)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    for r in &linked {
        let key: (Vec<u8>, String) = (col(r, "employee_id")?, col(r, "advance_account")?);
        let source: String = col(r, "source_ref")?;
        if let Some(s) = out
            .get_mut(&key)
            .and_then(|v| v.iter_mut().find(|s| s.source_ref == source))
        {
            s.settled += col::<i64>(r, "amt")?;
        }
    }
    let mut pool: Vec<((Vec<u8>, String), i64)> = Vec::new();
    let credits = sqlx::query(
        "SELECT l.object_id, a.code, SUM(l.amount) AS amt FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id \
         JOIN account a ON a.id = l.account_id LEFT JOIN voucher v ON v.id = e.voucher_id \
         WHERE e.voided = 0 AND a.code LIKE '141%' AND l.side = 'C' AND l.object_id IS NOT NULL AND l.fc_currency IS NULL \
         AND e.kind <> 'reversal' AND v.reversed_by IS NULL \
         AND (?1 IS NULL OR l.object_id = ?1) AND (?2 IS NULL OR e.posting_date <= ?2) \
         AND NOT EXISTS (SELECT 1 FROM advance_settlement s WHERE s.voucher_id = e.voucher_id OR s.diff_voucher_id = e.voucher_id) \
         GROUP BY l.object_id, a.code",
    )
    .bind(&emp)
    .bind(&end)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    for r in &credits {
        pool.push(((col(r, "object_id")?, col(r, "code")?), col(r, "amt")?));
    }
    let by_balance = sqlx::query(
        "SELECT s.employee_id, s.advance_account, SUM(s.applied) AS amt FROM advance_settlement s \
         WHERE NOT EXISTS (SELECT 1 FROM advance_settlement_item i WHERE i.settlement_id = s.id) \
         AND (?1 IS NULL OR s.employee_id = ?1) AND (?2 IS NULL OR s.settle_date <= ?2) AND (?3 IS NULL OR s.id <> ?3) \
         GROUP BY s.employee_id, s.advance_account",
    )
    .bind(&emp)
    .bind(&end)
    .bind(skip)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    for r in &by_balance {
        pool.push((
            (col(r, "employee_id")?, col(r, "advance_account")?),
            col(r, "amt")?,
        ));
    }
    for (key, mut left) in pool {
        for s in out.get_mut(&key).into_iter().flatten() {
            let take = left.min(s.remaining()).max(0);
            s.returned += take;
            left -= take;
        }
    }
    Ok(out)
}

pub(crate) async fn guard_settled(
    c: &mut SqliteConnection,
    id: VoucherId,
    label: &str,
) -> Result<(), AppError> {
    let by: Option<(String,)> = sqlx::query_as(
        "SELECT v.voucher_no FROM advance_settlement_item i JOIN advance_settlement s ON s.id = i.settlement_id \
         JOIN voucher v ON v.id = s.voucher_id WHERE i.source_ref = ?1 ORDER BY v.voucher_no LIMIT 1",
    )
    .bind(id.as_uuid().to_string())
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    match by {
        Some((no,)) => Err(AppError::conflict(
            "advance_settled",
            format!(
                "Lần tạm ứng {label} đã được quyết toán trên chứng từ {no}. Hãy bỏ quyết toán đó trước (Tổng hợp › Quyết toán tạm ứng)."
            ),
        )),
        None => theo_so_du::guard_by_balance(c, id, label).await,
    }
}

fn difference_state(r: &Row) -> &'static str {
    if r.applied == r.spent {
        "none"
    } else if r.diff.is_some() {
        "done"
    } else {
        "pending"
    }
}

async fn view_of(
    c: &mut SqliteConnection,
    r: Row,
    warnings: Vec<String>,
) -> Result<AdvanceSettlementView, AppError> {
    let rows = sqlx::query(
        "SELECT source_ref, amount FROM advance_settlement_item WHERE settlement_id = ?1",
    )
    .bind(r.id)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut items = Vec::with_capacity(rows.len());
    for x in &rows {
        let source_ref: String = col(x, "source_ref")?;
        let v: Option<(String, String)> = match uuid::Uuid::parse_str(&source_ref) {
            Ok(u) => sqlx::query_as("SELECT voucher_no, posting_date FROM voucher WHERE id = ?1")
                .bind(u.as_bytes().to_vec())
                .fetch_optional(&mut *c)
                .await
                .map_err(db)?,
            Err(_) => None,
        };
        let (voucher_no, date) = v.unwrap_or_else(|| (OPENING_LABEL.to_owned(), String::new()));
        items.push(AdvanceSettlementItem {
            source_ref,
            voucher_no,
            date,
            amount: col(x, "amount")?,
        });
    }
    items.sort_by(|a, b| (&a.date, &a.voucher_no).cmp(&(&b.date, &b.voucher_no)));
    let state = difference_state(&r).to_owned();
    let (did, dno, dtype, dmethod) = match r.diff {
        Some((id, no, ty, m)) => (Some(id.to_string()), Some(no), Some(ty), Some(m)),
        None => (None, None, None, None),
    };
    Ok(AdvanceSettlementView {
        id: r.id,
        voucher_id: r.voucher.to_string(),
        voucher_no: r.voucher_no,
        date: d2s(r.date),
        memo: r.memo,
        employee: r.employee.to_string(),
        employee_code: r.employee_code,
        employee_name: r.employee_name,
        advance_account: r.account,
        applied: r.applied,
        spent: r.spent,
        difference: r.applied - r.spent,
        difference_state: state,
        difference_method: dmethod,
        difference_voucher_id: did,
        difference_voucher_no: dno,
        difference_voucher_type: dtype,
        items,
        lines: r.input.lines,
        warnings,
        version: r.version,
    })
}

struct Prepared {
    account: String,
    voucher: VoucherInput,
    applied: i64,
    spent: i64,
    warnings: Vec<String>,
}

async fn check_expense_account(
    c: &mut SqliteConnection,
    code: &str,
    no: usize,
) -> Result<(), AppError> {
    for (p, why) in [
        ("111", "tiền nộp lại ghi ở phần xử lý chênh lệch"),
        ("112", "tiền nộp lại ghi ở phần xử lý chênh lệch"),
        ("113", "tiền nộp lại ghi ở phần xử lý chênh lệch"),
        ("141", "không quyết toán tạm ứng vào chính TK tạm ứng"),
        ("133", "thuế GTGT nhập ở cột thuế của dòng chi"),
        ("911", "TK này chỉ dùng khi kết chuyển"),
    ] {
        if code.starts_with(p) {
            let msg = format!("TK {code} ít dùng cho khoản chi: {why}.");
            crate::pairs::soft::class(c, no, "debit", crate::pairs::soft::Side::Debit, code, msg)
                .await?;
        }
    }
    Ok(())
}

async fn prepare(
    c: &mut SqliteConnection,
    i: &AdvanceSettlementInput,
    skip: Option<i64>,
) -> Result<Prepared, AppError> {
    let account = match i.advance_account.trim() {
        "" => "141".to_owned(),
        a => a.to_owned(),
    };
    if !account.starts_with("141") {
        return Err(bad(format!(
            "TK tạm ứng phải là 141, không phải {account}."
        )));
    }
    crate::assets::account_ok(c, &account, "tạm ứng", &["asset"]).await?;
    if i.lines.is_empty() {
        return Err(bad("Quyết toán cần ít nhất một khoản chi."));
    }
    let known: Option<(String, String)> =
        sqlx::query_as("SELECT code, name FROM accounting_object WHERE id = ?1")
            .bind(i.employee.blob())
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
    let Some((_, employee_name)) = known else {
        return Err(bad("Chưa chọn nhân viên tạm ứng."));
    };
    let rules = context_for(c, i.date, None).await?.tax;
    let mut accounts = Vec::with_capacity(i.lines.len());
    for (k, l) in i.lines.iter().enumerate() {
        let a = match l.debit_account.trim() {
            "" => {
                crate::pairs::soft::missing(
                    c,
                    k + 1,
                    "debit",
                    crate::pairs::soft::Side::Debit,
                    Some(&account),
                    "TK chi phí",
                )
                .await?
            }
            a => a.to_owned(),
        };
        check_expense_account(c, &a, k + 1).await?;
        accounts.push(a);
    }
    let taxed: Vec<TaxedLine<'_>> = i
        .lines
        .iter()
        .enumerate()
        .map(|(k, l)| {
            let debit = accounts[k].as_str();
            TaxedLine {
                no: k + 1,
                debit,
                credit: &account,
                debit_object: l.debit_object,
                credit_object: Some(i.employee),
                amount: l.amount,
                memo: l.memo.trim(),
                dims: l.dims,
                vat_code: l.vat_code.as_deref(),
                vat_amount: l.vat_amount,
                vat_account: if debit.starts_with("21") || debit.starts_with("241") {
                    "1332"
                } else {
                    "1331"
                },
                non_deductible: l.non_deductible,
                invoice: l.invoice.as_ref(),
            }
        })
        .collect();
    let lines: Vec<VoucherLineInput> = expand(&taxed, TaxDirection::Input, &rules)?;
    let spent = lines
        .iter()
        .try_fold(0i64, |s, l| s.checked_add(l.amount.unwrap_or(0)))
        .ok_or_else(|| bad("Tổng số chi quá lớn."))?;
    let open = sources(c, Some(i.employee), None, skip).await?;
    let mine: &[Source] = open
        .get(&(i.employee.blob(), account.clone()))
        .map_or(&[], Vec::as_slice);
    let applied = if i.items.is_empty() {
        let left: i64 = mine
            .iter()
            .filter(|s| s.date <= i.date)
            .map(Source::remaining)
            .sum();
        let applied = i.applied.unwrap_or(left);
        if applied < 0 || applied > left {
            return Err(bad(format!(
                "Số tạm ứng đem quyết toán {applied} vượt số tạm ứng còn lại của {employee_name} đến ngày quyết toán ({left})."
            )));
        }
        applied
    } else {
        let mut seen = std::collections::BTreeSet::new();
        let mut sum = 0i64;
        for x in &i.items {
            let s = mine
                .iter()
                .find(|s| s.source_ref == x.source_ref)
                .ok_or_else(|| bad("Có lần tạm ứng không thuộc nhân viên này hoặc không còn trên sổ. Hãy tải lại."))?;
            if !seen.insert(x.source_ref.as_str()) {
                return Err(bad(format!(
                    "Lần tạm ứng {} được chọn hai lần.",
                    s.voucher_no
                )));
            }
            if s.date > i.date {
                return Err(bad(format!(
                    "Lần tạm ứng {} ngày {} sau ngày quyết toán.",
                    s.voucher_no,
                    d2s(s.date)
                )));
            }
            if x.amount <= 0 || x.amount > s.remaining() {
                return Err(bad(format!(
                    "Lần tạm ứng {}: số quyết toán phải từ 1 đến {} (phần còn lại).",
                    s.voucher_no,
                    s.remaining()
                )));
            }
            sum += x.amount;
        }
        sum
    };
    let memo = match i.memo.trim() {
        "" => format!("Quyết toán tạm ứng {employee_name}"),
        m => m.to_owned(),
    };
    let warnings = over_cash_threshold(&lines, rules.non_cash_threshold)
        .into_iter()
        .map(|(no, total)| {
            format!(
                "Hóa đơn số {no} tổng {total} đồng, từ mức phải thanh toán không dùng tiền mặt: nhân viên trả bằng tiền mặt thì thuế GTGT và chi phí có thể không được chấp nhận."
            )
        })
        .collect();
    let mut voucher = pks(i.date, memo, lines);
    voucher.object_id = Some(i.employee);
    voucher.voucher_no = i
        .voucher_no
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    Ok(Prepared {
        account,
        voucher,
        applied,
        spent,
        warnings,
    })
}

async fn write_items(
    c: &mut SqliteConnection,
    id: i64,
    items: &[AdvanceItemInput],
) -> Result<(), AppError> {
    sqlx::query("DELETE FROM advance_settlement_item WHERE settlement_id = ?1")
        .bind(id)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    for x in items {
        sqlx::query("INSERT INTO advance_settlement_item (settlement_id, source_ref, amount) VALUES (?1,?2,?3)")
            .bind(id)
            .bind(&x.source_ref)
            .bind(x.amount)
            .execute(&mut *c)
            .await
            .map_err(db)?;
    }
    Ok(())
}

fn stored(i: &AdvanceSettlementInput) -> Result<String, AppError> {
    serde_json::to_string(&AdvanceSettlementInput {
        voucher_no: None,
        difference: None,
        expected_version: None,
        ..i.clone()
    })
    .map_err(AppError::internal)
}

async fn post_difference(
    c: &mut SqliteConnection,
    actor: &Actor,
    r: &Row,
    i: &AdvanceDifferenceInput,
) -> Result<(), AppError> {
    let diff = r.applied - r.spent;
    if diff == 0 {
        return Err(bad("Lần quyết toán này không có chênh lệch."));
    }
    if r.diff.is_some() {
        return Err(AppError::conflict(
            "advance_difference_done",
            "Chênh lệch của lần quyết toán này đã được xử lý.",
        ));
    }
    let account = i.account.trim();
    let (prefix, kind, back, out) = match i.method.as_str() {
        "cash" => ("111", "asset", "PT", "PC"),
        "bank" => ("112", "asset", "BC", "BN"),
        "salary" => ("334", "liability", "PKT", "PKT"),
        _ => {
            return Err(bad(
                "Cách xử lý chênh lệch phải là tiền mặt, tiền gửi hoặc trừ lương.",
            ));
        }
    };
    if !account.starts_with(prefix) {
        return Err(bad(format!(
            "TK xử lý chênh lệch phải thuộc {prefix}, không phải {account}."
        )));
    }
    crate::assets::account_ok(c, account, "xử lý chênh lệch", &[kind]).await?;
    let date = match i.date.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(s) => s2d(s)?,
        None => r.date,
    };
    if date < r.date {
        return Err(bad(
            "Ngày xử lý chênh lệch không được trước ngày quyết toán.",
        ));
    }
    let other = (i.method == "salary").then_some(r.employee);
    let mut line = VoucherLineInput {
        amount: Some(diff.abs()),
        ..VoucherLineInput::default()
    };
    let memo = if diff > 0 {
        line.debit_code = Some(account.to_owned());
        line.debit_object = other;
        line.credit_code = Some(r.account.clone());
        line.credit_object = Some(r.employee);
        format!(
            "Thu lại tạm ứng thừa của {} (quyết toán {})",
            r.employee_name, r.voucher_no
        )
    } else {
        line.debit_code = Some(r.account.clone());
        line.debit_object = Some(r.employee);
        line.credit_code = Some(account.to_owned());
        line.credit_object = other;
        format!(
            "Chi thêm phần vượt tạm ứng cho {} (quyết toán {})",
            r.employee_name, r.voucher_no
        )
    };
    line.memo.clone_from(&memo);
    let mut v = pks(date, memo, vec![line]);
    v.voucher_type = if diff > 0 { back } else { out }.to_owned();
    v.object_id = Some(r.employee);
    let saved = save_in_tx(c, actor, None, &v, None).await?;
    act_in_tx(
        c,
        actor,
        saved.voucher.id,
        WorkflowAction::SelfPost,
        "",
        None,
    )
    .await?;
    sqlx::query(
        "UPDATE advance_settlement SET diff_voucher_id = ?2, diff_method = ?3, version = version + 1 WHERE id = ?1",
    )
    .bind(r.id)
    .bind(saved.voucher.id.blob())
    .bind(&i.method)
    .execute(&mut *c)
    .await
    .map_err(db)?;
    audit::append(
        c,
        &actor.username,
        "advance_difference_posted",
        &r.voucher_no,
        saved.voucher.voucher_no.as_str(),
    )
    .await?;
    Ok(())
}

async fn drop_difference(
    c: &mut SqliteConnection,
    actor: &Actor,
    r: &Row,
    reason: &str,
) -> Result<(), AppError> {
    let Some((vid, no, _, _)) = &r.diff else {
        return Err(bad("Lần quyết toán này chưa có chứng từ chênh lệch."));
    };
    sqlx::query(
        "UPDATE advance_settlement SET diff_voucher_id = NULL, diff_method = NULL, version = version + 1 WHERE id = ?1",
    )
    .bind(r.id)
    .execute(&mut *c)
    .await
    .map_err(db)?;
    act_in_tx(c, actor, *vid, WorkflowAction::Cancel, reason, None).await?;
    audit::append(
        c,
        &actor.username,
        "advance_difference_cancelled",
        &r.voucher_no,
        no,
    )
    .await?;
    Ok(())
}

impl Db {
    pub(crate) async fn advance_open(
        &self,
        _actor: &Actor,
        as_of: Date,
    ) -> Result<AdvanceOpenView, AppError> {
        let mut r = self.read().await?;
        let c = &mut *r;
        let all = sources(c, None, Some(as_of), None).await?;
        let mut items = Vec::new();
        let mut employees = Vec::new();
        let rows = sqlx::query(
            "SELECT l.object_id, o.code AS ocode, o.name AS oname, a.code AS acode, \
             SUM(CASE WHEN l.side = 'D' THEN l.amount ELSE -l.amount END) AS bal, \
             (SELECT COUNT(*) FROM advance_settlement s WHERE s.employee_id = l.object_id AND s.advance_account = a.code \
              AND s.applied <> s.spent AND s.diff_voucher_id IS NULL AND s.settle_date <= ?1) AS pend \
             FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
             JOIN accounting_object o ON o.id = l.object_id \
             WHERE e.voided = 0 AND a.code LIKE '141%' AND e.posting_date <= ?1 \
             GROUP BY l.object_id, a.code ORDER BY o.code, a.code",
        )
        .bind(d2s(as_of))
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        for x in &rows {
            let object: Vec<u8> = col(x, "object_id")?;
            let id = uuid_of(&object)?.to_string();
            let account: String = col(x, "acode")?;
            let code: String = col(x, "ocode")?;
            let name: String = col(x, "oname")?;
            let mut oldest = None;
            for s in all.get(&(object, account.clone())).into_iter().flatten() {
                if s.remaining() <= 0 {
                    continue;
                }
                oldest.get_or_insert_with(|| d2s(s.date));
                items.push(AdvanceOpenItem {
                    source_ref: s.source_ref.clone(),
                    voucher_no: s.voucher_no.clone(),
                    voucher_type: s.voucher_type.clone(),
                    date: d2s(s.date),
                    memo: s.memo.clone(),
                    employee: id.clone(),
                    employee_code: code.clone(),
                    employee_name: name.clone(),
                    account: account.clone(),
                    amount: s.amount,
                    settled: s.settled,
                    returned: s.returned,
                    remaining: s.remaining(),
                });
            }
            let balance: i64 = col(x, "bal")?;
            let pending: i64 = col(x, "pend")?;
            if balance == 0 && oldest.is_none() && pending == 0 {
                continue;
            }
            employees.push(AdvanceEmployee {
                employee: id,
                code,
                name,
                account,
                balance,
                oldest,
                pending_differences: u32::try_from(pending).unwrap_or(0),
            });
        }
        Ok(AdvanceOpenView {
            as_of: d2s(as_of),
            employees,
            items,
        })
    }

    pub(crate) async fn list_advance_settlements(
        &self,
        _actor: &Actor,
        from: Option<Date>,
        to: Option<Date>,
    ) -> Result<Vec<AdvanceSettlementView>, AppError> {
        let mut r = self.read().await?;
        let c = &mut *r;
        let rows = sqlx::query(crate::sqlsafe::sql(&[
            SELECT,
            " WHERE (?1 IS NULL OR s.settle_date >= ?1) AND (?2 IS NULL OR s.settle_date <= ?2) ORDER BY s.settle_date DESC, s.id DESC",
        ]))
        .bind(from.map(d2s))
        .bind(to.map(d2s))
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        let mut out = Vec::with_capacity(rows.len());
        for x in &rows {
            out.push(view_of(c, row_of(x)?, Vec::new()).await?);
        }
        Ok(out)
    }

    pub(crate) async fn advance_settlement(
        &self,
        _actor: &Actor,
        id: i64,
    ) -> Result<AdvanceSettlementView, AppError> {
        let mut r = self.read().await?;
        let c = &mut *r;
        let x = load_one(c, id).await?;
        view_of(c, x, Vec::new()).await
    }

    pub(crate) async fn create_advance_settlement(
        &self,
        actor: &Actor,
        input: &AdvanceSettlementInput,
    ) -> Result<AdvanceSettlementView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let p = prepare(c, input, None).await?;
            let saved = save_in_tx(c, actor, None, &p.voucher, None).await?;
            act_in_tx(
                c,
                actor,
                saved.voucher.id,
                WorkflowAction::SelfPost,
                "",
                None,
            )
            .await?;
            let id = sqlx::query(
                "INSERT INTO advance_settlement (voucher_id, employee_id, advance_account, settle_date, applied, spent, input, created_by, created_at) \
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            )
            .bind(saved.voucher.id.blob())
            .bind(input.employee.blob())
            .bind(&p.account)
            .bind(d2s(input.date))
            .bind(p.applied)
            .bind(p.spent)
            .bind(stored(input)?)
            .bind(&actor.username)
            .bind(t2s(now()))
            .execute(&mut *c)
            .await
            .map_err(db)?
            .last_insert_rowid();
            write_items(c, id, &input.items).await?;
            audit::append(
                c,
                &actor.username,
                "advance_settled",
                saved.voucher.voucher_no.as_str(),
                &format!("{} / {}", p.applied, p.spent),
            )
            .await?;
            if let Some(d) = &input.difference {
                let r = load_one(c, id).await?;
                if r.applied != r.spent {
                    post_difference(c, actor, &r, d).await?;
                }
            }
            let mut warnings: Vec<String> = saved.warnings.into_iter().map(|w| w.message).collect();
            warnings.extend(p.warnings);
            let r = load_one(c, id).await?;
            view_of(c, r, warnings).await
        })
    }

    pub(crate) async fn update_advance_settlement(
        &self,
        actor: &Actor,
        id: i64,
        input: &AdvanceSettlementInput,
    ) -> Result<AdvanceSettlementView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let old = load_one(c, id).await?;
            crate::loans::check_version(
                c,
                "advance_%",
                &old.voucher_no,
                "Quyết toán",
                old.version,
                input.expected_version,
            )
            .await?;
            if let Some((_, no, _, _)) = &old.diff {
                return Err(AppError::conflict(
                    "advance_difference_done",
                    format!(
                        "Chênh lệch đã xử lý trên chứng từ {no}. Hãy bỏ chứng từ đó trước khi sửa quyết toán."
                    ),
                ));
            }
            unpost_for_edit_in_tx(
                c,
                actor,
                old.voucher,
                Function::GeneralJournal,
                "Sửa quyết toán tạm ứng",
            )
            .await?;
            let mut p = prepare(c, input, Some(id)).await?;
            p.voucher.voucher_no.get_or_insert(old.voucher_no.clone());
            let saved = save_in_tx(c, actor, Some(old.voucher), &p.voucher, None).await?;
            act_in_tx(c, actor, old.voucher, WorkflowAction::SelfPost, "", None).await?;
            sqlx::query(
                "UPDATE advance_settlement SET employee_id=?2, advance_account=?3, settle_date=?4, applied=?5, spent=?6, input=?7, version=version+1 WHERE id=?1",
            )
            .bind(id)
            .bind(input.employee.blob())
            .bind(&p.account)
            .bind(d2s(input.date))
            .bind(p.applied)
            .bind(p.spent)
            .bind(stored(input)?)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            write_items(c, id, &input.items).await?;
            audit::append(
                c,
                &actor.username,
                "advance_settlement_updated",
                saved.voucher.voucher_no.as_str(),
                &format!("{} / {}", p.applied, p.spent),
            )
            .await?;
            if let Some(d) = &input.difference {
                let r = load_one(c, id).await?;
                if r.applied != r.spent {
                    post_difference(c, actor, &r, d).await?;
                }
            }
            let mut warnings: Vec<String> = saved.warnings.into_iter().map(|w| w.message).collect();
            warnings.extend(p.warnings);
            let r = load_one(c, id).await?;
            view_of(c, r, warnings).await
        })
    }

    pub(crate) async fn settle_advance_difference(
        &self,
        actor: &Actor,
        id: i64,
        input: &AdvanceDifferenceInput,
    ) -> Result<AdvanceSettlementView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let r = load_one(c, id).await?;
            post_difference(c, actor, &r, input).await?;
            let r = load_one(c, id).await?;
            view_of(c, r, Vec::new()).await
        })
    }

    pub(crate) async fn cancel_advance_difference(
        &self,
        actor: &Actor,
        id: i64,
        input: &ReasonInput,
    ) -> Result<AdvanceSettlementView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let r = load_one(c, id).await?;
            drop_difference(c, actor, &r, &input.reason).await?;
            let r = load_one(c, id).await?;
            view_of(c, r, Vec::new()).await
        })
    }

    pub(crate) async fn cancel_advance_settlement(
        &self,
        actor: &Actor,
        id: i64,
        input: &ReasonInput,
    ) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let r = load_one(c, id).await?;
            if r.diff.is_some() {
                drop_difference(c, actor, &r, &input.reason).await?;
            }
            sqlx::query("DELETE FROM advance_settlement WHERE id = ?1")
                .bind(id)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            act_in_tx(
                c,
                actor,
                r.voucher,
                WorkflowAction::Cancel,
                &input.reason,
                None,
            )
            .await?;
            audit::append(
                c,
                &actor.username,
                "advance_settlement_cancelled",
                &r.voucher_no,
                input.reason.trim(),
            )
            .await?;
            Ok::<(), AppError>(())
        })
    }
}

vab_app::advance_ops!(impl_port);

impl Db {
    pub fn advance(&self) -> vab_app::service::AdvanceService<'_, Db> {
        vab_app::service::AdvanceService::new(self)
    }
}
