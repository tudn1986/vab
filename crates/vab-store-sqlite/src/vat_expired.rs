use crate::audit;
use crate::codec::IdBlob;
use crate::stock::bad;
use sqlx::SqliteConnection;
use time::Date;
use vab_app::AppError;
use vab_domain::VoucherId;
use vab_domain::tax::{TaxRules, TaxWarning, VAT_RATE_EXPIRED, VatRate};

fn vn(d: Date) -> String {
    format!("{:02}/{:02}/{:04}", d.day(), u8::from(d.month()), d.year())
}

pub(crate) fn rate<'a>(
    rules: &'a TaxRules,
    code: &str,
    date: Date,
    what: &str,
    number: &str,
) -> Result<(&'a VatRate, Option<String>), AppError> {
    let dated = rules.rate_or_expired(code, date).ok_or_else(|| {
        bad(format!(
            "{what}: mã thuế suất {code} không có trong danh mục thuế suất GTGT. Chọn lại thuế suất."
        ))
    })?;
    let warning = dated.expired.then(|| {
        format!(
            "{what}: {} Hóa đơn {number} ghi ngày {}. Người lập kiểm tra căn cứ pháp lý trước khi áp dụng.",
            dated.validity(),
            vn(date)
        )
    });
    Ok((dated.rate, warning))
}

pub(crate) async fn add_flag(
    c: &mut SqliteConnection,
    actor: &str,
    id: VoucherId,
    voucher_no: &str,
    more: &[String],
) -> Result<(), AppError> {
    if more.is_empty() {
        return Ok(());
    }
    let mut detail: Vec<String> = warnings(c, id)
        .await?
        .into_iter()
        .map(|w| w.message)
        .collect();
    for m in more {
        if !detail.iter().any(|d| d.contains(m.as_str())) {
            detail.push(m.clone());
        }
    }
    audit::flag_voucher(
        c,
        actor,
        &id.blob(),
        voucher_no,
        VAT_RATE_EXPIRED,
        Some(&detail.join(" ")),
    )
    .await
}

pub(crate) async fn warnings(
    c: &mut SqliteConnection,
    id: VoucherId,
) -> Result<Vec<TaxWarning>, AppError> {
    crate::invoice_lines::saved_warnings(c, id).await
}
