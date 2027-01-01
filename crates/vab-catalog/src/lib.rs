#![forbid(unsafe_code)]

pub mod mau_chuan;
pub mod trang_thai;

use serde::Deserialize;
use std::collections::{BTreeMap, HashSet};
use thiserror::Error;
use vab_domain::closing::{ClosingRules, TransferRule};
use vab_domain::ids::NumberRuleId;
use vab_domain::numbering::{NumberPattern, NumberRule, ResetCycle};
use vab_domain::posting::VoucherTypeRule;
use vab_domain::tax::VatRate;
use vab_domain::{
    Account, AccountCode, AccountId, AccountKind, BalanceNature, Conversion, Currency,
    CurrencyCode, DomainError, ObjectKind,
};

const ACCOUNTS_JSON: &str = include_str!("../data/tt99_accounts.json");
const PACKAGE_JSON: &str = include_str!("../data/tt99_package.json");
const TT133_ACCOUNTS_JSON: &str = include_str!("../data/tt133_accounts.json");
const TT133_PACKAGE_JSON: &str = include_str!("../data/tt133_package.json");
const TT58_PACKAGE_JSON: &str = include_str!("../data/tt58_package.json");

pub const PACKAGE_CODES: [&str; 3] = ["VN-TT99-2026", "VN-TT133-2016", "VN-TT58-2026"];

#[derive(Debug, Clone, serde::Serialize)]
pub struct PackageInfo {
    pub code: String,
    pub name: String,
    pub regime: String,
    pub version: String,
    pub review_status: String,
}

#[derive(Debug, Error)]
pub enum CatalogError {
    #[error("gói quy tắc không đọc được: {0}")]
    Parse(String),
    #[error("gói quy tắc không hợp lệ: {0}")]
    Invalid(String),
    #[error(transparent)]
    Domain(#[from] DomainError),
}

#[derive(Debug, Clone, Deserialize)]
pub struct AccountDef {
    pub code: String,
    pub name: String,
    pub parent: Option<String>,
    pub level: u8,
    pub kind: String,
    pub nature: String,
    pub is_contra: bool,
    pub object_kind: Option<String>,
    pub track_fx: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SpecialAccounts {
    pub result: String,
    pub retained_profit: String,
    pub fx_gain: String,
    pub fx_loss: String,
    pub fx_revaluation: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct VoucherTypeDef {
    pub code: String,
    pub name: String,
    pub function: String,
    pub debit_prefixes: Vec<String>,
    pub credit_prefixes: Vec<String>,
    pub number_rule: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NumberRuleDef {
    pub code: String,
    pub name: String,
    pub pattern: String,
    pub reset: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CurrencyDef {
    pub code: String,
    pub name: String,
    pub minor_units: u8,
    pub conversion: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct IndicatorDef {
    pub code: String,
    pub name: String,
    pub level: u8,
    pub formula: String,
    #[serde(default)]
    pub hide_when_zero: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CheckDef {
    pub name: String,
    pub left: String,
    pub right: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct StatementDef {
    pub name: String,
    pub kind: String,
    pub indicators: Vec<IndicatorDef>,
    pub checks: Vec<CheckDef>,
    #[serde(default)]
    pub form: Option<String>,
    #[serde(default)]
    pub profit: Option<String>,
}

impl StatementDef {
    pub fn profit_code(&self) -> &str {
        self.profit.as_deref().unwrap_or("60")
    }
}

fn default_regime() -> String {
    "TT99".into()
}

#[derive(Debug, Clone, Deserialize)]
pub struct TaxParams {
    pub non_cash_threshold: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TransferDef {
    pub from: Vec<String>,
    pub to: String,
    pub memo: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ClosingDef {
    pub transfers: Vec<TransferDef>,
    pub result: String,
    pub retained: String,
    pub retained_prev: String,
}

#[derive(Debug, Clone, Deserialize)]
struct PackageFile {
    #[serde(default = "default_regime")]
    regime: String,
    vat_rates: Vec<VatRate>,
    tax_params: TaxParams,
    closing: ClosingDef,
    code: String,
    version: String,
    name: String,
    review_status: String,
    special_accounts: SpecialAccounts,
    voucher_types: Vec<VoucherTypeDef>,
    number_rules: Vec<NumberRuleDef>,
    currencies: Vec<CurrencyDef>,
    statements: BTreeMap<String, StatementDef>,
}

#[derive(Debug, Clone)]
pub struct Catalog {
    pub code: String,
    pub regime: String,
    pub version: String,
    pub name: String,
    pub review_status: String,
    pub accounts: Vec<AccountDef>,
    pub special: SpecialAccounts,
    pub voucher_types: Vec<VoucherTypeDef>,
    pub number_rules: Vec<NumberRuleDef>,
    pub currencies: Vec<CurrencyDef>,
    pub statements: BTreeMap<String, StatementDef>,
    pub vat_rates: Vec<VatRate>,
    pub tax_params: TaxParams,
    pub closing: ClosingDef,
}

impl Catalog {
    pub fn tt99() -> Result<Catalog, CatalogError> {
        Self::load(ACCOUNTS_JSON, PACKAGE_JSON)
    }

    pub fn tt133() -> Result<Catalog, CatalogError> {
        Self::load(TT133_ACCOUNTS_JSON, TT133_PACKAGE_JSON)
    }

    pub fn tt58() -> Result<Catalog, CatalogError> {
        Self::load(TT133_ACCOUNTS_JSON, TT58_PACKAGE_JSON)
    }

    pub fn by_code(code: &str) -> Result<Catalog, CatalogError> {
        match code {
            "VN-TT99-2026" => Self::tt99(),
            "VN-TT133-2016" => Self::tt133(),
            "VN-TT58-2026" => Self::tt58(),
            other => Err(CatalogError::Invalid(format!(
                "chưa có gói quy tắc {other}"
            ))),
        }
    }

    pub fn packages() -> Result<Vec<PackageInfo>, CatalogError> {
        PACKAGE_CODES
            .iter()
            .map(|c| {
                Self::by_code(c).map(|p| PackageInfo {
                    code: p.code,
                    name: p.name,
                    regime: p.regime,
                    version: p.version,
                    review_status: p.review_status,
                })
            })
            .collect()
    }

    fn load(accounts_json: &str, package_json: &str) -> Result<Catalog, CatalogError> {
        let accounts: Vec<AccountDef> =
            serde_json::from_str(accounts_json).map_err(|e| CatalogError::Parse(e.to_string()))?;
        let p: PackageFile =
            serde_json::from_str(package_json).map_err(|e| CatalogError::Parse(e.to_string()))?;
        let mut c = Catalog {
            code: p.code,
            regime: p.regime,
            version: p.version,
            name: p.name,
            review_status: p.review_status,
            accounts,
            special: p.special_accounts,
            voucher_types: p.voucher_types,
            number_rules: p.number_rules,
            currencies: p.currencies,
            statements: p.statements,
            vat_rates: p.vat_rates,
            tax_params: p.tax_params,
            closing: p.closing,
        };
        c.validate()?;
        c.review_status = c.cau_trang_thai(&c.review_status);
        Ok(c)
    }

    pub fn doi_chieu(&self) -> Vec<mau_chuan::KetQua> {
        self.statements
            .iter()
            .map(|(khoa, s)| {
                let mau_in = s.form.as_deref().unwrap_or(khoa);
                mau_chuan::doi_chieu_goi(&self.regime, khoa, mau_in, &s.indicators)
            })
            .collect()
    }

    fn cau_trang_thai(&self, ghi_chu: &str) -> String {
        let mau = |khoa: &String| mau_chuan::mau(&self.regime, khoa);
        let ngay = self
            .statements
            .keys()
            .filter_map(mau)
            .map(|m| m.ngay_doi_chieu.as_str())
            .max()
            .map_or_else(|| "chưa có".to_owned(), mau_chuan::ngay_viet);
        let van_ban = self
            .statements
            .keys()
            .find_map(mau)
            .map_or("văn bản", |m| m.van_ban.as_str());
        let ket_qua = self.doi_chieu();
        let tung_mau: Vec<String> = ket_qua.iter().map(mau_chuan::KetQua::cau).collect();
        let goc = if ket_qua
            .iter()
            .all(|k| k.muc == mau_chuan::Muc::KhopVanBanGoc)
        {
            ""
        } else {
            " Chưa đối chiếu với văn bản gốc."
        };
        let dong: Vec<mau_chuan::Dong> = self
            .statements
            .values()
            .flat_map(|s| s.indicators.iter().map(mau_chuan::Dong::cua_goi))
            .collect();
        let dau = &mau_chuan::ma_bam(&dong)[..16];
        let cau = format!(
            "Quy tắc {}, đối chiếu ngày {ngay} với {van_ban}: {}.{goc}",
            self.regime.replacen("TT", "TT ", 1),
            tung_mau.join("; ")
        );
        let cach_lam = format!(
            "{} Máy chỉ so mã, tên và phép cộng giữa các chỉ tiêu; tài khoản lấy số cho từng chỉ tiêu là cách làm của VAB. Dấu nội dung công thức báo cáo: {dau}.",
            trang_thai::noi_dung(ghi_chu)
        );
        trang_thai::dung(&cau, cach_lam.trim())
    }

    fn validate(&self) -> Result<(), CatalogError> {
        let bad = |m: String| Err(CatalogError::Invalid(m));
        let mut seen = HashSet::new();
        for a in &self.accounts {
            AccountCode::new(&a.code)?;
            if !seen.insert(a.code.as_str()) {
                return bad(format!("tài khoản trùng mã {}", a.code));
            }
            AccountKind::parse(&a.kind)?;
            BalanceNature::parse(&a.nature)?;
            if let Some(k) = &a.object_kind {
                ObjectKind::parse(k)?;
            }
        }
        for a in &self.accounts {
            if let Some(p) = &a.parent
                && !seen.contains(p.as_str())
            {
                return bad(format!("TK {} có TK cha {p} không tồn tại", a.code));
            }
        }
        for code in [
            &self.special.result,
            &self.special.retained_profit,
            &self.special.fx_gain,
            &self.special.fx_loss,
            &self.special.fx_revaluation,
        ] {
            if !seen.contains(code.as_str()) {
                return bad(format!("tài khoản đặc biệt {code} không có trong danh mục"));
            }
        }
        let rules: HashSet<&str> = self.number_rules.iter().map(|r| r.code.as_str()).collect();
        for t in &self.voucher_types {
            if !rules.contains(t.number_rule.as_str()) {
                return bad(format!(
                    "loại chứng từ {} trỏ tới quy tắc đánh số {} không tồn tại",
                    t.code, t.number_rule
                ));
            }
        }
        for r in &self.number_rules {
            self.number_rule_from(r)?.validate()?;
        }
        for s in self.statements.values() {
            let codes: HashSet<&str> = s.indicators.iter().map(|i| i.code.as_str()).collect();
            if codes.len() != s.indicators.len() {
                return bad(format!("báo cáo {} có mã chỉ tiêu trùng", s.name));
            }
        }
        Ok(())
    }

    pub fn build_accounts(&self) -> Result<Vec<Account>, CatalogError> {
        let ids: BTreeMap<&str, AccountId> = self
            .accounts
            .iter()
            .map(|a| (a.code.as_str(), AccountId::new()))
            .collect();
        let has_child: HashSet<&str> = self
            .accounts
            .iter()
            .filter_map(|a| a.parent.as_deref())
            .collect();
        let _ = has_child;
        self.accounts
            .iter()
            .map(|a| {
                Ok(Account {
                    id: ids[a.code.as_str()],
                    code: AccountCode::new(&a.code)?,
                    name: a.name.clone(),
                    parent: a.parent.as_deref().map(|p| ids[p]),
                    level: a.level,
                    kind: AccountKind::parse(&a.kind)?,
                    nature: BalanceNature::parse(&a.nature)?,
                    is_contra: a.is_contra,
                    object_kind: a
                        .object_kind
                        .as_deref()
                        .map(ObjectKind::parse)
                        .transpose()?,
                    track_fx: a.track_fx,
                    is_system: true,
                    active: true,
                    dim_required: Vec::new(),
                })
            })
            .collect()
    }

    pub fn build_currencies(&self) -> Result<Vec<Currency>, CatalogError> {
        self.currencies
            .iter()
            .map(|c| {
                Ok(Currency {
                    code: CurrencyCode::new(&c.code)?,
                    name: c.name.clone(),
                    minor_units: c.minor_units,
                    conversion: Conversion::from_char(c.conversion.chars().next().unwrap_or('?'))?,
                    active: true,
                })
            })
            .collect()
    }

    fn number_rule_from(&self, r: &NumberRuleDef) -> Result<NumberRule, CatalogError> {
        Ok(NumberRule {
            id: NumberRuleId::new(),
            code: r.code.clone(),
            name: r.name.clone(),
            pattern: NumberPattern::parse(&r.pattern)?,
            reset: ResetCycle::parse(&r.reset)?,
            start_value: 1,
            active: true,
        })
    }

    pub fn build_number_rules(&self) -> Result<Vec<NumberRule>, CatalogError> {
        self.number_rules
            .iter()
            .map(|r| self.number_rule_from(r))
            .collect()
    }

    pub fn type_rule(&self, voucher_type: &str) -> Option<VoucherTypeRule> {
        self.voucher_types
            .iter()
            .find(|t| t.code == voucher_type)
            .filter(|t| !(t.debit_prefixes.is_empty() && t.credit_prefixes.is_empty()))
            .map(|t| VoucherTypeRule {
                debit_prefixes: t.debit_prefixes.clone(),
                credit_prefixes: t.credit_prefixes.clone(),
            })
    }

    pub fn closing_rules(&self) -> ClosingRules {
        ClosingRules {
            transfers: self
                .closing
                .transfers
                .iter()
                .map(|t| TransferRule {
                    from: t.from.clone(),
                    to: t.to.clone(),
                    memo: t.memo.clone(),
                })
                .collect(),
            result: self.closing.result.clone(),
            retained: self.closing.retained.clone(),
        }
    }

    pub fn voucher_type(&self, code: &str) -> Option<&VoucherTypeDef> {
        self.voucher_types.iter().find(|t| t.code == code)
    }

    pub fn statement(&self, code: &str) -> Option<&StatementDef> {
        self.statements.get(code)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tt99_package_loads_and_matches_the_reviewed_counts() {
        let c = Catalog::tt99().unwrap();
        assert_eq!(c.accounts.len(), 186);
        let by_level = |l: u8| c.accounts.iter().filter(|a| a.level == l).count();
        assert_eq!(
            (by_level(1), by_level(2), by_level(3), by_level(4)),
            (71, 103, 10, 2)
        );
    }

    #[test]
    fn vietnamese_text_round_trips() {
        let c = Catalog::tt99().unwrap();
        assert_eq!(
            c.accounts.iter().find(|a| a.code == "111").unwrap().name,
            "Tiền mặt"
        );
        assert_eq!(
            c.accounts.iter().find(|a| a.code == "131").unwrap().name,
            "Phải thu của khách hàng"
        );
    }

    #[test]
    fn natures_objects_and_contra_flags() {
        let c = Catalog::tt99().unwrap();
        let a = c.build_accounts().unwrap();
        let get = |code: &str| a.iter().find(|x| x.code.as_str() == code).unwrap();
        assert_eq!(get("131").nature, BalanceNature::Both);
        assert_eq!(get("131").object_kind, Some(ObjectKind::Customer));
        assert_eq!(get("331").object_kind, Some(ObjectKind::Supplier));
        assert!(get("214").is_contra && get("214").nature == BalanceNature::Credit);
        assert!(get("521").is_contra && get("521").nature == BalanceNature::Debit);
        assert_eq!(get("511").nature, BalanceNature::Credit);
        assert_eq!(get("632").nature, BalanceNature::Debit);
        assert!(get("111").track_fx);
        assert!(!a.iter().any(|x| x.parent == Some(get("111").id)));
    }

    #[test]
    fn tt133_and_tt58_packages_load() {
        let c = Catalog::tt133().unwrap();
        assert_eq!(
            (c.code.as_str(), c.regime.as_str()),
            ("VN-TT133-2016", "TT133")
        );
        assert_eq!(c.accounts.len(), 125);
        let a = c.build_accounts().unwrap();
        let get = |code: &str| a.iter().find(|x| x.code.as_str() == code).unwrap();
        assert_eq!(get("131").object_kind, Some(ObjectKind::Customer));
        assert!(get("2147").is_contra);
        assert!(
            !a.iter()
                .any(|x| x.code.as_str() == "521" || x.code.as_str() == "641")
        );
        assert!(c.closing.transfers.is_empty());
        assert_eq!(
            c.statement("B01").unwrap().form.as_deref(),
            Some("B01a-DNN")
        );
        assert_eq!(c.statement("B02").unwrap().profit_code(), "60");
        let s = Catalog::tt58().unwrap();
        assert_eq!(s.regime, "TT58");
        assert!(s.statement("B03").is_none());
        assert_eq!(s.statement("B02").unwrap().profit_code(), "20");
        assert_eq!(Catalog::tt99().unwrap().regime, "TT99");
        assert_eq!(Catalog::packages().unwrap().len(), 3);
        assert!(Catalog::by_code("VN-TT48").is_err());
    }

    #[test]
    fn type_rules_p6() {
        let c = Catalog::tt99().unwrap();
        assert_eq!(c.type_rule("PT").unwrap().debit_prefixes, vec!["111"]);
        assert_eq!(c.type_rule("BN").unwrap().credit_prefixes, vec!["112"]);
        assert!(c.type_rule("PKT").is_none());
    }
}
