use super::{code_map, count_entries, fmt_money};
use crate::closing_opening_view::opening_version;
use crate::codec::*;
use crate::load;
use crate::posting::{context_for, load_entry, post_draft, void_pair};
use crate::{audit, db};
use sqlx::SqliteConnection;
use std::collections::{BTreeMap, HashSet};
use vab_app::AppError;
use vab_app::closing::{OpeningAffected, OpeningRemoved, OpeningResult};
use vab_app::input::{OpeningLineInput, OpeningSaveInput};
use vab_domain::permission::{Action, Actor, Function};
use vab_domain::posting::{
    OpeningLine, OpeningOptions, build_opening_with, build_reversal, check_period,
};
use vab_domain::*;

pub(crate) const BALANCING_MEMO: &str = "Chênh lệch số dư đầu kỳ (chờ xử lý)";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Scope {
    All,
    Accounts,
    Objects,
}

type Key = (AccountId, Option<ObjectId>, Option<CurrencyCode>);

fn key_of(l: &OpeningLine) -> Key {
    (
        l.account_id,
        l.object_id,
        l.foreign.as_ref().map(|f| f.currency),
    )
}

async fn opening_in_force(
    c: &mut SqliteConnection,
) -> Result<(Vec<OpeningLine>, Vec<OpeningLine>, Vec<i64>), AppError> {
    let rows = sqlx::query(
        "SELECT e.entry_no AS entry_no, l.account_id AS account_id, l.side AS side, l.amount AS amount, \
         l.object_id AS object_id, l.memo AS memo, l.fc_currency AS fc_currency, l.fc_original AS fc_original, \
         l.fc_rate AS fc_rate \
         FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id \
         WHERE e.kind = 'opening' AND e.voided = 0 ORDER BY e.entry_no, l.line_no",
    )
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let (mut entered, mut balancing, mut nos) = (Vec::new(), Vec::new(), Vec::new());
    for r in &rows {
        let no: i64 = col(r, "entry_no")?;
        if !nos.contains(&no) {
            nos.push(no);
        }
        let side: String = col(r, "side")?;
        let obj: Option<Vec<u8>> = col(r, "object_id")?;
        let fc_currency: Option<String> = col(r, "fc_currency")?;
        let fc_original: Option<i64> = col(r, "fc_original")?;
        let fc_rate: Option<String> = col(r, "fc_rate")?;
        let foreign = match (fc_currency, fc_original, fc_rate) {
            (Some(cur), Some(orig), Some(rate)) => Some(ForeignPart {
                currency: CurrencyCode::new(&cur)?,
                original: Money::line_amount(orig)?,
                rate: ExchangeRate::parse(&rate)?,
                manual: false,
                advance: false,
            }),
            _ => None,
        };
        let memo: String = col(r, "memo")?;
        let line = OpeningLine {
            account_id: get_account_id(r, "account_id")?,
            side: if side == "D" {
                Side::Debit
            } else {
                Side::Credit
            },
            amount: Money::line_amount(col::<i64>(r, "amount")?)?,
            object_id: match obj {
                Some(b) => Some(ObjectId::from_uuid(uuid_of(&b)?)),
                None => None,
            },
            foreign,
            memo: memo.clone(),
        };
        if memo == BALANCING_MEMO {
            balancing.push(line);
        } else {
            entered.push(line);
        }
    }
    Ok((entered, balancing, nos))
}

pub(crate) async fn has_postings(c: &mut SqliteConnection) -> Result<bool, AppError> {
    let r: (i64,) = sqlx::query_as(
        "SELECT EXISTS(SELECT 1 FROM ledger_entry WHERE voided = 0 AND kind <> 'opening')",
    )
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    Ok(r.0 != 0)
}

fn totals(ol: &[OpeningLine]) -> (i64, i64) {
    ol.iter().fold((0, 0), |(d, k), l| match l.side {
        Side::Debit => (d + l.amount.get(), k),
        Side::Credit => (d, k + l.amount.get()),
    })
}

fn input_lines(
    lines: &[OpeningLineInput],
    ctx: &vab_domain::posting::PostingContext,
    warnings: &mut Vec<String>,
) -> Result<Vec<OpeningLine>, AppError> {
    let functional_minor = ctx
        .currencies
        .get(&ctx.settings.functional_currency)
        .map_or(0, |x| x.minor_units);
    let mut ol = Vec::with_capacity(lines.len());
    for (i, l) in lines.iter().enumerate() {
        let n = i + 1;
        let side = match l.side.as_str() {
            "debit" | "D" => Side::Debit,
            "credit" | "C" => Side::Credit,
            s => {
                return Err(AppError::bad_request(
                    "invalid_input",
                    format!("Bên số dư không hợp lệ: {s}"),
                ));
            }
        };
        if let Some(info) = ctx.accounts.get(&l.account) {
            let code = info.account.code.to_string();
            if code.starts_with(['5', '6', '7', '8', '9']) {
                return Err(AppError::bad_request(
                    "opening_account_class",
                    format!(
                        "Dòng {n}: tài khoản {code} thuộc loại 5–9 (doanh thu, chi phí, xác định kết quả) nên không có số dư đầu kỳ; các tài khoản này đã kết chuyển hết về 911 và 421 cuối năm trước."
                    ),
                ));
            }
        }
        let amount = Money::line_amount(l.amount)?;
        let foreign = match (&l.currency, l.original, &l.rate) {
            (Some(cur), Some(orig), Some(rate)) if !cur.is_empty() => {
                let part = ForeignPart {
                    currency: CurrencyCode::new(cur)?,
                    original: Money::line_amount(orig)?,
                    rate: ExchangeRate::parse(rate)?,
                    manual: false,
                    advance: false,
                };
                if let Some(currency) = ctx.currencies.get(&part.currency) {
                    let expected = vab_domain::convert(
                        part.original,
                        currency.minor_units,
                        functional_minor,
                        part.rate,
                        currency.conversion,
                    )?
                    .get();
                    let gap = (l.amount - expected).abs();
                    let dev = rust_decimal::Decimal::from(gap)
                        / rust_decimal::Decimal::from(expected.max(1));
                    if gap > 1 && dev > ctx.settings.rate_tolerance {
                        return Err(AppError::new(
                            vab_app::ErrorKind::Invariant,
                            "fx_amount_mismatch",
                            format!(
                                "Dòng {n}: số tiền quy đổi {} khác nguyên tệ × tỷ giá ({}) quá mức cho phép.",
                                fmt_money(l.amount),
                                fmt_money(expected)
                            ),
                        ));
                    }
                    if gap > 1 {
                        warnings.push(mismatch_warning(n, l.amount, expected, &part, currency));
                    }
                }
                Some(part)
            }
            (Some(cur), _, _) if !cur.is_empty() => {
                return Err(AppError::new(
                    vab_app::ErrorKind::Invariant,
                    "fx_invalid",
                    "Số dư ngoại tệ cần đủ tiền tệ, nguyên tệ và tỷ giá.",
                ));
            }
            _ => None,
        };
        ol.push(OpeningLine {
            account_id: l.account,
            side,
            amount,
            object_id: l.object_id,
            foreign,
            memo: "Số dư đầu kỳ".into(),
        });
    }
    Ok(ol)
}

fn fmt_decimal(d: rust_decimal::Decimal) -> String {
    let s = d.round_dp(6).normalize().to_string();
    let (int, frac) = s.split_once('.').unwrap_or((&s, ""));
    let int = fmt_money(int.parse().unwrap_or(0));
    if frac.is_empty() {
        int
    } else {
        format!("{int},{frac}")
    }
}

fn mismatch_warning(
    n: usize,
    amount: i64,
    expected: i64,
    part: &ForeignPart,
    currency: &Currency,
) -> String {
    let original = rust_decimal::Decimal::new(part.original.get(), u32::from(currency.minor_units));
    let rate: rust_decimal::Decimal = part.rate.to_string().parse().unwrap_or_default();
    let mut msg = format!(
        "Dòng {n}: {} khác {} ({} {} × {}).",
        fmt_money(amount),
        fmt_money(expected),
        fmt_decimal(original),
        part.currency,
        fmt_decimal(rate)
    );
    if currency.conversion == Conversion::Multiply && !original.is_zero() {
        msg.push_str(&format!(
            " Tỷ giá ghi sổ thực tế là {}.",
            fmt_decimal(rust_decimal::Decimal::from(amount) / original)
        ));
    }
    msg
}

async fn removed_lines(
    c: &mut SqliteConnection,
    ctx: &vab_domain::posting::PostingContext,
    replaced: &[OpeningLine],
    after: &[OpeningLine],
) -> Result<Vec<OpeningRemoved>, AppError> {
    let kept: HashSet<Key> = after.iter().map(key_of).collect();
    let mut out = Vec::new();
    for l in replaced {
        let Some(object) = l.object_id else { continue };
        if kept.contains(&key_of(l)) {
            continue;
        }
        let row: Option<(String, String)> =
            sqlx::query_as("SELECT code, name FROM accounting_object WHERE id = ?1")
                .bind(object.as_uuid().as_bytes().to_vec())
                .fetch_optional(&mut *c)
                .await
                .map_err(db)?;
        let (object_code, object_name) = row.unwrap_or_default();
        let side = if l.side == Side::Debit {
            "debit"
        } else {
            "credit"
        };
        out.push(OpeningRemoved {
            account_code: ctx
                .accounts
                .get(&l.account_id)
                .map(|i| i.account.code.to_string())
                .unwrap_or_default(),
            object_code,
            object_name,
            side: side.into(),
            amount: l.amount.get(),
            currency: l.foreign.as_ref().map(|f| f.currency.to_string()),
            original: l.foreign.as_ref().map(|f| f.original.get()),
        });
    }
    Ok(out)
}

async fn affected_vouchers(
    c: &mut SqliteConnection,
    before: &[OpeningLine],
    after: &[OpeningLine],
) -> Result<Vec<OpeningAffected>, AppError> {
    let mut nets: BTreeMap<Key, [i64; 4]> = BTreeMap::new();
    for (at, lines) in [(0, before), (2, after)] {
        for l in lines {
            let Some(f) = &l.foreign else { continue };
            let sign = if l.side == Side::Debit { 1 } else { -1 };
            let n = nets.entry(key_of(l)).or_default();
            n[at] += sign * f.original.get();
            n[at + 1] += sign * l.amount.get();
        }
    }
    let mut found: BTreeMap<(String, i64), OpeningAffected> = BTreeMap::new();
    for ((account, object, currency), n) in nets {
        let Some(currency) = currency else { continue };
        if (n[0], n[1]) == (n[2], n[3]) {
            continue;
        }
        let rows = sqlx::query(
            "SELECT DISTINCT e.entry_no AS entry_no, e.voucher_no AS voucher_no, e.posting_date AS posting_date, \
             (SELECT COALESCE(SUM(CASE x.side WHEN 'C' THEN x.amount ELSE -x.amount END), 0) \
                FROM ledger_line x JOIN account a ON a.id = x.account_id \
               WHERE x.entry_id = e.id AND x.fc_currency IS NULL AND substr(a.code,1,3) IN ('515','635')) AS diff \
             FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id \
             WHERE e.voided = 0 AND e.kind = 'normal' AND l.fc_currency = ?1 AND l.account_id = ?2 \
               AND (?3 IS NULL OR l.object_id = ?3)",
        )
        .bind(currency.to_string())
        .bind(account.as_uuid().as_bytes().to_vec())
        .bind(object.map(|o| o.as_uuid().as_bytes().to_vec()))
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        for r in &rows {
            let date: String = col(r, "posting_date")?;
            found.insert(
                (date.clone(), col(r, "entry_no")?),
                OpeningAffected {
                    voucher_no: col::<Option<String>>(r, "voucher_no")?.unwrap_or_default(),
                    date,
                    currency: currency.to_string(),
                    fx_difference: col(r, "diff")?,
                },
            );
        }
    }
    Ok(found.into_values().collect())
}

pub(super) async fn set_opening_tx(
    c: &mut SqliteConnection,
    actor: &Actor,
    lines: &[OpeningLineInput],
    save: &OpeningSaveInput,
    expected_version: Option<i64>,
) -> Result<OpeningResult, AppError> {
    let settings = load::settings(c).await?;
    let ctx = context_for(c, settings.books_start_date, None).await?;
    let (old_entered, _old_balancing, old_nos) = opening_in_force(c).await?;
    if !old_nos.is_empty() || !lines.is_empty() {
        check_period(&ctx, settings.books_start_date)?;
    }
    if let Some(v) = expected_version
        && v != opening_version(c).await?
    {
        return Err(AppError::conflict(
            "version_conflict",
            "Số dư đầu kỳ vừa được người khác ghi. Tải bản mới rồi sửa tiếp.",
        ));
    }
    let clear = save.replace.as_deref().map(str::trim) == Some("clear");
    if clear && !lines.is_empty() {
        return Err(AppError::bad_request(
            "invalid_input",
            "Xóa toàn bộ số dư đầu kỳ thì không gửi kèm dòng số dư mới.",
        ));
    }
    let scope = match save
        .replace
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some("all") if lines.is_empty() && !old_entered.is_empty() => {
            return Err(AppError::conflict(
                "opening_clear_unconfirmed",
                "Bạn đang xóa toàn bộ số dư đầu kỳ. Xác nhận trước khi ghi.",
            ));
        }
        Some("all" | "clear") => Scope::All,
        Some("accounts") => Scope::Accounts,
        Some("objects") => Scope::Objects,
        Some(s) => {
            return Err(AppError::bad_request(
                "invalid_input",
                format!(
                    "Cách thay số dư đầu không hợp lệ: {s} (chọn all, accounts, objects hoặc clear)."
                ),
            ));
        }
        None if old_entered.is_empty() => Scope::All,
        None => {
            return Err(AppError::conflict(
                "opening_exists",
                format!(
                    "Đã có {} dòng số dư đầu kỳ. Chọn thay toàn bộ, hoặc chỉ thay các tài khoản có trong dữ liệu mới.",
                    old_entered.len()
                ),
            ));
        }
    };
    let mut warnings: Vec<String> = Vec::new();
    let reason = save.reason.as_deref().map(str::trim).unwrap_or("");
    if has_postings(c).await? {
        if !actor.has(Function::OpeningBalance, Action::EDIT) {
            return Err(AppError::new(
                vab_app::ErrorKind::Forbidden,
                "opening_after_postings",
                "Sổ đã có bút toán khác ngoài số dư đầu kỳ: chỉ người có quyền sửa số dư ban đầu (kế toán trưởng, quản trị dữ liệu) mới nhập lại được.",
            ));
        }
        if reason.is_empty() {
            if save.preview {
                warnings.push(
                    "Sổ đã có bút toán khác ngoài số dư đầu kỳ: khi ghi cần nhập lý do thay đổi."
                        .into(),
                );
            } else {
                return Err(AppError::new(
                    vab_app::ErrorKind::Invariant,
                    "opening_reason_required",
                    "Sổ đã có bút toán khác ngoài số dư đầu kỳ: cần ghi lý do khi nhập lại số dư đầu.",
                ));
            }
        }
    }
    let ol = input_lines(lines, &ctx, &mut warnings)?;
    let mut opts = OpeningOptions::default();
    let (allow_missing, _) =
        crate::policy::mode_of(c, vab_app::policy::OPENING_OBJECT_MISSING).await?;
    let missing: Vec<String> = ol
        .iter()
        .filter(|l| l.object_id.is_none())
        .filter_map(|l| ctx.accounts.get(&l.account_id))
        .filter(|i| i.account.object_kind.is_some())
        .map(|i| i.account.code.to_string())
        .collect();
    if allow_missing {
        opts.allow_missing_object = true;
        if !missing.is_empty() {
            warnings.push(format!(
                "{} dòng số dư của tài khoản theo dõi đối tượng ({}) chưa gắn đối tượng: tổng đúng nhưng chưa có chi tiết theo từng đối tượng.",
                missing.len(),
                short_list(&missing)
            ));
        }
    }
    let (allow_abnormal, _) =
        crate::policy::mode_of(c, vab_app::policy::OPENING_ABNORMAL_SIDE).await?;
    let abnormal: Vec<String> = ol
        .iter()
        .filter_map(|l| ctx.accounts.get(&l.account_id).map(|i| (l, &i.account)))
        .filter(|(l, a)| {
            !a.is_contra
                && matches!(
                    (a.nature, l.side),
                    (BalanceNature::Debit, Side::Credit) | (BalanceNature::Credit, Side::Debit)
                )
        })
        .map(|(_, a)| a.code.to_string())
        .collect();
    if !abnormal.is_empty() {
        let msg = format!(
            "Số dư nằm ngược bên với tính chất của tài khoản {}.",
            short_list(&abnormal)
        );
        if allow_abnormal {
            warnings.push(msg);
        } else {
            return Err(AppError::bad_request(
                "opening_abnormal_side",
                format!("{msg} Sửa lại bên Nợ/Có hoặc đặt chính sách tương ứng là cho phép."),
            ));
        }
    }
    let new_accounts: std::collections::HashSet<AccountId> =
        ol.iter().map(|l| l.account_id).collect();
    let (kept, replaced): (Vec<OpeningLine>, Vec<OpeningLine>) = match scope {
        Scope::All => (Vec::new(), old_entered.clone()),
        Scope::Accounts => old_entered
            .iter()
            .cloned()
            .partition(|l| !new_accounts.contains(&l.account_id)),
        Scope::Objects => {
            let new_keys: HashSet<Key> = ol.iter().map(key_of).collect();
            old_entered
                .iter()
                .cloned()
                .partition(|l| !new_keys.contains(&key_of(l)))
        }
    };
    let (old_debit, old_credit) = totals(&old_entered);
    let new_count = ol.len();
    let mut combined = kept.clone();
    combined.extend(ol);
    let (debit_total, credit_total) = totals(&combined);
    let removed = removed_lines(c, &ctx, &replaced, &combined).await?;
    let affected = affected_vouchers(c, &old_entered, &combined).await?;
    if !affected.is_empty() {
        warnings.push(format!(
            "{} chứng từ ngoại tệ đã tính theo số dư đầu cũ. Chứng từ không được tính lại; phần chênh được xử lý ở lần đánh giá lại cuối kỳ kế tiếp.",
            affected.len()
        ));
    }
    let difference = debit_total - credit_total;
    let mut difference_account = None;
    if difference != 0 {
        let (_, code) = crate::policy::mode_of(c, vab_app::policy::OPENING_UNBALANCED).await?;
        let acct = code_map(&ctx.accounts).get(&code).copied().ok_or_else(|| {
            AppError::bad_request(
                "invalid_input",
                format!("Tài khoản ghi chênh lệch số dư đầu kỳ ({code}) không có trong hệ thống."),
            )
        })?;
        warnings.push(format!(
            "Số dư đầu kỳ lệch {} (Nợ {} − Có {}): đã ghi phần chênh lệch vào TK {} để sổ cân. Sửa số dư đầu kỳ cho cân trước khi khóa sổ năm.",
            fmt_money(difference.abs()),
            fmt_money(debit_total),
            fmt_money(credit_total),
            code
        ));
        difference_account = Some(code);
        combined.push(OpeningLine {
            account_id: acct,
            side: if difference > 0 {
                Side::Credit
            } else {
                Side::Debit
            },
            amount: Money::line_amount(difference.abs())?,
            object_id: None,
            foreign: None,
            memo: BALANCING_MEMO.into(),
        });
    }
    let mut result = OpeningResult {
        entry_no: 0,
        difference,
        difference_account,
        warnings,
        preview: save.preview,
        replace: match scope {
            _ if clear => "clear",
            Scope::All => "all",
            Scope::Accounts => "accounts",
            Scope::Objects => "objects",
        }
        .into(),
        replaced_lines: replaced.len(),
        kept_lines: kept.len(),
        new_lines: new_count,
        old_debit,
        old_credit,
        new_debit: debit_total,
        new_credit: credit_total,
        removed,
        affected,
    };
    let n = count_entries(c, "opening", "opening:").await?;
    let draft = if combined.is_empty() {
        if old_entered.is_empty() {
            return Err(AppError::from(vab_domain::DomainError::InvalidLine(
                "chưa có số dư đầu kỳ".into(),
            )));
        }
        None
    } else {
        Some(build_opening_with(
            &combined,
            &ctx,
            &format!("opening:{n}"),
            opts,
        )?)
    };
    if save.preview {
        return Ok(result);
    }
    let old = sqlx::query("SELECT id FROM ledger_entry WHERE kind = 'opening' AND voided = 0")
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
    for r in &old {
        let orig = load_entry(c, get_entry_id(r, "id")?).await?;
        let rev = build_reversal(
            &orig,
            None,
            None,
            orig.draft.period_id,
            orig.draft.posting_date,
            "opening_redo",
            &format!("opening-redo:{}", orig.id),
        );
        let posted = post_draft(c, &rev, actor.user_id, "nhập lại số dư đầu").await?;
        void_pair(c, orig.id, posted.id).await?;
    }
    let entry = match &draft {
        Some(d) => {
            let posted = post_draft(c, d, actor.user_id, reason).await?;
            result.entry_no = posted.entry_no;
            format!("entry {}", posted.entry_no)
        }
        None => "xóa số dư đầu".to_owned(),
    };
    audit::append(
        c,
        &actor.username,
        "opening_set",
        &entry,
        &format!(
            "{} dòng mới, thay {}: {} dòng cũ bị thay, giữ {}; cũ Nợ {} Có {}; mới Nợ {} Có {}{}{}",
            result.new_lines,
            result.replace,
            result.replaced_lines,
            result.kept_lines,
            fmt_money(old_debit),
            fmt_money(old_credit),
            fmt_money(debit_total),
            fmt_money(credit_total),
            if reason.is_empty() {
                String::new()
            } else {
                format!("; lý do: {reason}")
            },
            if result.warnings.is_empty() {
                String::new()
            } else {
                format!(", {} cảnh báo chính sách", result.warnings.len())
            }
        ),
    )
    .await?;
    Ok(result)
}

fn short_list(codes: &[String]) -> String {
    let mut v: Vec<&str> = codes.iter().map(String::as_str).collect();
    v.sort_unstable();
    v.dedup();
    let more = v.len() > 5;
    v.truncate(5);
    format!("{}{}", v.join(", "), if more { ", …" } else { "" })
}
