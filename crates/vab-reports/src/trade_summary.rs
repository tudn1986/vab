use crate::vat::invoice_list;
use serde::Serialize;
use std::collections::BTreeMap;
use time::Date;
use vab_app::AppError;
use vab_app::ledger_read::TaxRead;
use vab_domain::dates::format_date;

pub const PARTY_MONTH_NOTE: &str = "DRAFT: số theo hóa đơn đã ghi sổ, tiền chưa thuế; chưa trừ hàng bán trả lại, giảm giá (chứng từ điều chỉnh). Đối tác không có mã số thuế được gộp theo tên. Chờ kế toán trưởng duyệt cách trình bày.";

const MAX_MONTHS: usize = 36;

#[derive(Clone, Debug, Serialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct PartyMonthRow {
    pub party_tax_code: String,
    pub party_name: String,
    pub invoices: i64,
    pub base_by_month: Vec<i64>,
    pub total_base: i64,
    pub total_vat: i64,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct PartyMonthSummary {
    pub direction: String,
    pub from: String,
    pub to: String,
    pub months: Vec<String>,
    pub rows: Vec<PartyMonthRow>,
    pub month_totals: Vec<i64>,
    pub invoices: i64,
    pub total_base: i64,
    pub total_vat: i64,
    pub note: String,
}

pub fn month_keys(from: Date, to: Date) -> Vec<String> {
    let mut y = from.year();
    let mut m = u8::from(from.month());
    let ey = to.year();
    let em = u8::from(to.month());
    let mut out = Vec::new();
    while (y, m) <= (ey, em) && out.len() <= MAX_MONTHS {
        out.push(format!("{y:04}-{m:02}"));
        if m == 12 {
            y += 1;
            m = 1;
        } else {
            m += 1;
        }
    }
    out
}

struct Acc {
    tax: String,
    name: String,
    invoices: i64,
    by_month: Vec<i64>,
    vat: i64,
}

pub async fn party_month<R: TaxRead>(
    db_: &R,
    direction: &str,
    from: Date,
    to: Date,
) -> Result<PartyMonthSummary, AppError> {
    let months = month_keys(from, to);
    if months.is_empty() {
        return Err(AppError::bad_request(
            "invalid_input",
            "Ngày bắt đầu phải trước hoặc bằng ngày kết thúc.",
        ));
    }
    if months.len() > MAX_MONTHS {
        return Err(AppError::bad_request(
            "invalid_input",
            "Báo cáo theo tháng chỉ trải tối đa 36 tháng; chọn khoảng ngắn hơn.",
        ));
    }
    let list = invoice_list(db_, direction, from, to).await?;
    let mut by_party: BTreeMap<String, Acc> = BTreeMap::new();
    let mut month_totals = vec![0i64; months.len()];
    for r in &list.rows {
        let key = if r.party_tax_code.trim().is_empty() {
            format!("N:{}", r.party_name.trim())
        } else {
            format!("T:{}", r.party_tax_code.trim())
        };
        let month: String = r.posting_date.chars().take(7).collect();
        let Some(i) = months.iter().position(|m| *m == month) else {
            continue;
        };
        let acc = by_party.entry(key).or_insert_with(|| Acc {
            tax: r.party_tax_code.trim().to_owned(),
            name: r.party_name.trim().to_owned(),
            invoices: 0,
            by_month: vec![0; months.len()],
            vat: 0,
        });
        acc.invoices += 1;
        acc.by_month[i] += r.base;
        acc.vat += r.vat;
        month_totals[i] += r.base;
    }
    let mut rows: Vec<PartyMonthRow> = by_party
        .into_values()
        .map(|a| PartyMonthRow {
            party_tax_code: a.tax,
            party_name: a.name,
            invoices: a.invoices,
            total_base: a.by_month.iter().sum(),
            base_by_month: a.by_month,
            total_vat: a.vat,
        })
        .collect();
    rows.sort_by(|a, b| {
        b.total_base
            .cmp(&a.total_base)
            .then_with(|| a.party_name.cmp(&b.party_name))
    });
    let invoices = rows.iter().map(|r| r.invoices).sum();
    let total_base = rows.iter().map(|r| r.total_base).sum();
    let total_vat = rows.iter().map(|r| r.total_vat).sum();
    Ok(PartyMonthSummary {
        direction: direction.to_owned(),
        from: format_date(from),
        to: format_date(to),
        months,
        rows,
        month_totals,
        invoices,
        total_base,
        total_vat,
        note: PARTY_MONTH_NOTE.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    #[test]
    fn months_run_from_the_first_to_the_last_month_inclusive() {
        assert_eq!(
            month_keys(date!(2026 - 11 - 15), date!(2027 - 02 - 01)),
            vec!["2026-11", "2026-12", "2027-01", "2027-02"]
        );
        assert_eq!(
            month_keys(date!(2026 - 03 - 31), date!(2026 - 03 - 01)),
            vec!["2026-03"]
        );
        assert!(month_keys(date!(2026 - 04 - 01), date!(2026 - 03 - 31)).is_empty());
    }
}
