use crate::stock::bad;
use sqlx::SqliteConnection;
use std::collections::BTreeMap;
use vab_app::AppError;
use vab_app::input::VoucherLineInput;
use vab_app::trade::TradeInput;
use vab_domain::tax::{LineTax, TaxRole};

pub(super) fn at_line(n: usize, mut e: AppError) -> AppError {
    e.message_vi = format!("Dòng {n}: {}", e.message_vi);
    e
}

pub(super) fn is_foreign(input: &TradeInput) -> bool {
    input
        .currency
        .as_deref()
        .map(str::trim)
        .is_some_and(|s| !s.is_empty() && !s.eq_ignore_ascii_case("VND"))
}

pub(super) fn or_default(s: &str, d: &str) -> String {
    let t = s.trim();
    if t.is_empty() {
        d.to_owned()
    } else {
        t.to_owned()
    }
}

pub(crate) fn scale(vnd: i64, o: i64, a: i64) -> i64 {
    if a <= 0 || vnd <= 0 {
        return 0;
    }
    let n = i128::from(vnd) * i128::from(o);
    let d = i128::from(a);
    i64::try_from((2 * n + d) / (2 * d)).unwrap_or(i64::MAX)
}

pub(super) async fn import_vat_account(c: &mut SqliteConnection) -> Result<String, AppError> {
    crate::leafpick::pick(c, "33312", None, None, "tài khoản thuế GTGT hàng nhập khẩu").await
}

pub(super) async fn import_vat_into(
    c: &mut SqliteConnection,
    groups: BTreeMap<String, (String, String, i64, i64, i64, i64)>,
    reason: Option<&str>,
    number: &str,
    foreign: bool,
    out: &mut Vec<VoucherLineInput>,
) -> Result<(), AppError> {
    if groups.is_empty() {
        return Ok(());
    }
    let credit = import_vat_account(c).await?;
    for (group, (code, acct, amount, calc, count, vorig)) in groups {
        let gap = amount - calc;
        let tolerance = 10i64.max(count);
        if gap.abs() > tolerance && reason.is_none() {
            return Err(bad(format!(
                "Thuế GTGT nhập khẩu thuế suất {code}: nhập {amount}, tính theo thuế suất {calc}, lệch {gap:+} đồng, vượt mức làm tròn {tolerance} đồng. Nhập lý do sửa thuế."
            )));
        }
        if amount == 0 {
            continue;
        }
        out.push(VoucherLineInput {
            debit_code: Some(acct),
            credit_code: Some(credit.clone()),
            amount: Some(amount),
            original: foreign.then_some(vorig.max(1)),
            memo: format!("Thuế GTGT hàng nhập khẩu {code}, tờ khai {number}"),
            tax: Some(LineTax {
                role: TaxRole::Vat,
                group,
                vat_code: None,
                manual: true,
                invoice: None,
            }),
            ..Default::default()
        });
    }
    Ok(())
}
