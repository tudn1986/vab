use serde::{Deserialize, Serialize};

pub const APP_SETTING_KEYS: &[&str] = &[
    "gdt_lookup",
    "tax_xml_signer",
    "default_accounts",
    crate::suggest::SUGGEST_SETTING,
    KEEP_SESSION,
];

pub const KEEP_SESSION: &str = "keep_session";

pub const USER_PREF_KEYS: &[&str] = &["grid", "period"];
pub const USER_PREF_MAX: usize = 60_000;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct AppSettingView {
    pub key: String,
    pub value: String,
    pub updated_by: String,
    pub updated_at: String,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct AppSettingInput {
    pub value: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct VatPeriodChange {
    pub effective_from: String,
    pub period: String,
    pub reason: String,
    pub changed_by: String,
    pub changed_at: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct VatPeriodView {
    pub initial: String,
    pub books_start_date: String,
    pub current: String,
    pub history: Vec<VatPeriodChange>,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct VatPeriodInput {
    pub period: String,
    pub effective_from: String,
    pub reason: String,
}

pub fn period_on(initial: &str, history: &[VatPeriodChange], on: &str) -> String {
    history
        .iter()
        .filter(|h| h.effective_from.as_str() <= on)
        .max_by(|a, b| a.effective_from.cmp(&b.effective_from))
        .map_or_else(|| initial.to_owned(), |h| h.period.clone())
}

pub fn check_vat_change(
    initial: &str,
    books_start: &str,
    history: &[VatPeriodChange],
    input: &VatPeriodInput,
) -> Option<String> {
    let p = input.period.as_str();
    if !matches!(p, "month" | "quarter") {
        return Some("Kỳ kê khai là tháng hoặc quý.".into());
    }
    let d = input.effective_from.as_str();
    let ok_date = d.len() == 10
        && d.as_bytes()[4] == b'-'
        && d.as_bytes()[7] == b'-'
        && vab_domain::dates::parse_date(d).is_ok();
    if !ok_date {
        return Some("Ngày áp dụng không đúng dạng ngày.".into());
    }
    if !d.ends_with("-01") {
        return Some("Ngày áp dụng là ngày đầu tháng.".into());
    }
    if p == "quarter" && !matches!(&d[5..7], "01" | "04" | "07" | "10") {
        return Some(
            "Kê khai theo quý thì áp dụng từ ngày đầu quý (01/01, 01/04, 01/07 hoặc 01/10).".into(),
        );
    }
    if d <= books_start {
        return Some("Ngày áp dụng phải sau ngày bắt đầu hạch toán; kỳ từ ngày bắt đầu là kỳ chọn khi tạo dữ liệu.".into());
    }
    if let Some(last) = history.iter().map(|h| h.effective_from.as_str()).max()
        && d <= last
    {
        return Some(format!(
            "Đã có lần đổi áp dụng từ {last}. Lần đổi mới phải áp dụng sau ngày đó."
        ));
    }
    if period_on(initial, history, d) == p {
        return Some("Kỳ kê khai từ ngày này đã là kỳ chọn, không cần đổi.".into());
    }
    if input.reason.trim().is_empty() {
        return Some("Ghi lý do đổi kỳ kê khai (ví dụ thông báo của cơ quan thuế).".into());
    }
    if input.reason.chars().count() > 500 {
        return Some("Lý do tối đa 500 ký tự.".into());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ch(d: &str, p: &str) -> VatPeriodChange {
        VatPeriodChange {
            effective_from: d.into(),
            period: p.into(),
            reason: "x".into(),
            changed_by: "a".into(),
            changed_at: "t".into(),
        }
    }
    fn inp(p: &str, d: &str) -> VatPeriodInput {
        VatPeriodInput {
            period: p.into(),
            effective_from: d.into(),
            reason: "Thông báo thuế".into(),
        }
    }
    #[test]
    fn period_follows_the_latest_change_not_after_the_date() {
        let h = vec![ch("2027-01-01", "quarter"), ch("2028-04-01", "month")];
        assert_eq!(period_on("month", &h, "2026-12-31"), "month");
        assert_eq!(period_on("month", &h, "2027-01-01"), "quarter");
        assert_eq!(period_on("month", &h, "2028-03-31"), "quarter");
        assert_eq!(period_on("month", &h, "2028-04-01"), "month");
    }
    #[test]
    fn a_change_starts_at_a_period_boundary_after_the_last_one() {
        let h = vec![ch("2027-01-01", "quarter")];
        assert!(
            check_vat_change("month", "2026-01-01", &[], &inp("quarter", "2027-01-01")).is_none()
        );
        assert!(
            check_vat_change("month", "2026-01-01", &[], &inp("quarter", "2027-02-01")).is_some()
        );
        assert!(
            check_vat_change("month", "2026-01-01", &[], &inp("month", "2027-01-01")).is_some(),
            "no change"
        );
        assert!(
            check_vat_change("month", "2026-01-01", &[], &inp("quarter", "2026-01-01")).is_some(),
            "books start"
        );
        assert!(
            check_vat_change("month", "2026-01-01", &h, &inp("month", "2026-10-01")).is_some(),
            "before last"
        );
        assert!(check_vat_change("month", "2026-01-01", &h, &inp("month", "2027-05-01")).is_none());
        assert!(check_vat_change("month", "2026-01-01", &h, &inp("year", "2027-05-01")).is_some());
        let mut no_reason = inp("quarter", "2027-01-01");
        no_reason.reason = " ".into();
        assert!(check_vat_change("month", "2026-01-01", &[], &no_reason).is_some());
    }
}
