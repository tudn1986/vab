use crate::error::DomainError;
use crate::ids::UserId;
use crate::voucher::{Voucher, VoucherType};
use bitflags::bitflags;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

bitflags! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    pub struct Action: u16 {
        const USE = 1;
        const CREATE = 2;
        const EDIT = 4;
        const DELETE = 8;
        const PRINT = 16;
        const APPROVE = 32;
        const POST = 64;
        const UNPOST = 128;
        const UNPOST_ANY = 256;
        const EDIT_ANY = 512;
    }
}

macro_rules! functions {
    ($($var:ident = $s:literal),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum Function { $($var),+ }
        impl Function {
            pub const ALL: &'static [Function] = &[$(Function::$var),+];
            pub fn as_str(self) -> &'static str { match self { $(Self::$var => $s),+ } }
            pub fn parse(s: &str) -> Result<Self, DomainError> {
                match s { $($s => Ok(Self::$var),)+ _ => Err(DomainError::InvalidInput(format!("chức năng không hợp lệ: {s}"))) }
            }
        }
    };
}

functions! {
    Accounts = "accounts", Objects = "objects", Currencies = "currencies", NumberRules = "number_rules",
    CashReceipt = "cash_receipt", CashPayment = "cash_payment", BankCredit = "bank_credit", BankDebit = "bank_debit",
    GeneralJournal = "general_journal", OpeningBalance = "opening_balance", PeriodClosing = "period_closing",
    PeriodLock = "period_lock", PeriodUnlock = "period_unlock", Reports = "reports", FinancialStatements = "financial_statements",
    Settings = "settings", Users = "users", Roles = "roles", AuditLog = "audit_log",
    Stock = "stock", Trade = "trade", Assets = "assets", Payroll = "payroll",
    Sale = "sale", Purchase = "purchase", StockCosting = "stock_costing", Depreciation = "depreciation",
    Employees = "employees", Attendance = "attendance", PitReports = "pit_reports",
    CashBooks = "cash_books", DebtReports = "debt_reports", TaxReports = "tax_reports", TaxReturns = "tax_returns",
    FxRevaluation = "fx_revaluation",
    AiAssistant = "ai_assistant", AiSkills = "ai_skills",
    ViewTemplates = "view_templates",
    AccountOverride = "account_override",
}

impl Function {
    pub fn for_voucher_type(t: &VoucherType) -> Function {
        match t.as_str() {
            "PT" => Function::CashReceipt,
            "PC" => Function::CashPayment,
            "BC" => Function::BankCredit,
            "BN" => Function::BankDebit,
            "KC" | "DG" => Function::PeriodClosing,
            _ => Function::GeneralJournal,
        }
    }
    pub fn parent(self) -> Option<Function> {
        use Function::*;
        Some(match self {
            Sale | Purchase => Trade,
            StockCosting => Stock,
            Depreciation => Assets,
            Employees | Attendance | PitReports => Payroll,
            CashBooks | DebtReports | TaxReports => Reports,
            TaxReturns | FxRevaluation => PeriodClosing,
            _ => return None,
        })
    }

    pub fn is_voucher(self) -> bool {
        matches!(
            self,
            Function::CashReceipt
                | Function::CashPayment
                | Function::BankCredit
                | Function::BankDebit
                | Function::GeneralJournal
        )
    }
}

pub fn resolve_children(grants: &mut HashMap<Function, Action>) {
    for f in Function::ALL {
        if let Some(p) = f.parent()
            && !grants.contains_key(f)
            && let Some(a) = grants.get(&p).copied()
        {
            grants.insert(*f, a);
        }
    }
}

#[derive(Clone, Debug)]
pub struct Actor {
    pub user_id: UserId,
    pub username: String,
    pub is_data_admin: bool,
    pub self_posting: bool,
    grants: HashMap<Function, Action>,
}

impl Actor {
    pub fn new(
        user_id: UserId,
        username: &str,
        is_data_admin: bool,
        self_posting: bool,
        mut grants: HashMap<Function, Action>,
    ) -> Self {
        resolve_children(&mut grants);
        Actor {
            user_id,
            username: username.to_owned(),
            is_data_admin,
            self_posting: self_posting || is_data_admin,
            grants,
        }
    }

    pub fn grants(&self, f: Function) -> Action {
        if self.is_data_admin {
            Action::all()
        } else {
            self.grants.get(&f).copied().unwrap_or(Action::empty())
        }
    }

    pub fn has(&self, f: Function, a: Action) -> bool {
        self.grants(f).contains(a)
    }

    pub fn restricted_to(&self, limit: &HashMap<Function, Action>) -> Actor {
        let grants = Function::ALL
            .iter()
            .map(|f| {
                (
                    *f,
                    self.grants(*f) & limit.get(f).copied().unwrap_or(Action::empty()),
                )
            })
            .filter(|(_, a)| !a.is_empty())
            .collect::<HashMap<_, _>>();
        Actor {
            user_id: self.user_id,
            username: self.username.clone(),
            is_data_admin: false,
            self_posting: false,
            grants,
        }
    }

    pub fn may_touch_others(&self, f: Function) -> bool {
        self.is_data_admin || self.grants(f).contains(Action::EDIT_ANY)
    }

    pub fn can_self_post(&self, v: &Voucher) -> bool {
        let f = Function::for_voucher_type(&v.voucher_type);
        (v.created_by == self.user_id || self.may_touch_others(f))
            && (self.is_data_admin
                || (self.self_posting && self.grants(f).contains(Action::CREATE)))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoleDef {
    pub code: String,
    pub name: String,
    pub description: String,
    pub is_admin: bool,
    pub grants: BTreeMap<Function, Action>,
}

pub fn default_roles() -> Vec<RoleDef> {
    use Function::*;
    let all_vouchers = [
        CashReceipt,
        CashPayment,
        BankCredit,
        BankDebit,
        GeneralJournal,
    ];
    let use_print = Action::USE | Action::PRINT;
    let crud = Action::USE
        | Action::CREATE
        | Action::EDIT
        | Action::DELETE
        | Action::PRINT
        | Action::EDIT_ANY;
    let catalog_edit = Action::USE | Action::CREATE | Action::EDIT;
    let stock_full = crud | Action::POST | Action::UNPOST;

    let mk =
        |code: &str, name: &str, desc: &str, is_admin: bool, grants: Vec<(Function, Action)>| {
            RoleDef {
                code: code.into(),
                name: name.into(),
                description: desc.into(),
                is_admin,
                grants: grants.into_iter().collect(),
            }
        };

    let mut ktt: Vec<(Function, Action)> = vec![
        (Accounts, catalog_edit),
        (Objects, catalog_edit),
        (Currencies, catalog_edit),
        (NumberRules, catalog_edit),
        (OpeningBalance, catalog_edit),
        (PeriodClosing, catalog_edit),
        (
            FxRevaluation,
            Action::USE
                | Action::CREATE
                | Action::EDIT
                | Action::DELETE
                | Action::PRINT
                | Action::POST
                | Action::UNPOST,
        ),
        (PeriodLock, Action::USE | Action::CREATE),
        (PeriodUnlock, Action::USE | Action::CREATE),
        (Reports, use_print),
        (FinancialStatements, use_print | Action::CREATE),
        (Settings, Action::USE),
        (AuditLog, Action::USE),
        (Stock, stock_full),
        (Trade, stock_full),
        (Assets, stock_full),
        (Payroll, stock_full),
        (AiAssistant, Action::USE),
        (AiSkills, Action::USE | Action::CREATE | Action::APPROVE),
        (
            AccountOverride,
            Action::USE | Action::EDIT | Action::APPROVE,
        ),
        (
            ViewTemplates,
            Action::USE | Action::CREATE | Action::EDIT | Action::DELETE | Action::APPROVE,
        ),
    ];
    for f in all_vouchers {
        ktt.push((
            f,
            crud | Action::APPROVE | Action::POST | Action::UNPOST | Action::UNPOST_ANY,
        ));
    }
    let mut kttq: Vec<(Function, Action)> = vec![
        (Accounts, catalog_edit),
        (Objects, catalog_edit),
        (Currencies, catalog_edit),
        (OpeningBalance, Action::USE),
        (Reports, use_print),
        (FinancialStatements, use_print),
        (Stock, stock_full),
        (Trade, stock_full),
        (Assets, stock_full),
        (Payroll, stock_full),
        (AccountOverride, Action::USE | Action::EDIT),
        (
            FxRevaluation,
            Action::USE | Action::CREATE | Action::EDIT | Action::DELETE | Action::PRINT,
        ),
        (AiAssistant, Action::USE),
        (AiSkills, Action::USE | Action::CREATE),
    ];
    for f in all_vouchers {
        kttq.push((f, crud | Action::POST | Action::UNPOST));
    }
    let mut thanhtoan: Vec<(Function, Action)> = vec![
        (Accounts, Action::USE),
        (Objects, Action::USE),
        (Currencies, Action::USE),
        (Reports, Action::USE | Action::PRINT),
        (Stock, Action::USE),
        (AiAssistant, Action::USE),
        (AiSkills, Action::USE | Action::CREATE),
    ];
    for f in [CashReceipt, CashPayment, BankCredit, BankDebit] {
        thanhtoan.push((f, crud));
    }
    let mut thuquy: Vec<(Function, Action)> = vec![
        (Accounts, Action::USE),
        (Objects, Action::USE),
        (Reports, Action::USE),
    ];
    for f in [CashReceipt, CashPayment] {
        thuquy.push((f, use_print));
    }
    let mut xem: Vec<(Function, Action)> = Function::ALL
        .iter()
        .filter(|f| {
            matches!(
                f,
                Accounts
                    | Objects
                    | Currencies
                    | NumberRules
                    | OpeningBalance
                    | Reports
                    | FinancialStatements
                    | Stock
                    | Trade
                    | Assets
            ) || f.is_voucher()
        })
        .map(|f| (*f, use_print))
        .collect();
    xem.sort_by_key(|(f, _)| *f);
    vec![
        mk(
            "QTDL",
            "Quản trị dữ liệu",
            "Toàn quyền trên dữ liệu kế toán",
            true,
            vec![],
        ),
        mk(
            "KTT",
            "Kế toán trưởng",
            "Duyệt, ghi sổ, bỏ ghi mọi chứng từ, khóa và mở khóa sổ",
            false,
            ktt,
        ),
        mk(
            "KTTH",
            "Kế toán tổng hợp",
            "Lập và ghi sổ mọi loại chứng từ",
            false,
            kttq,
        ),
        mk(
            "KTTT",
            "Kế toán thanh toán",
            "Lập phiếu thu, phiếu chi, báo nợ, báo có",
            false,
            thanhtoan,
        ),
        mk(
            "TQ",
            "Thủ quỹ",
            "Xem và in phiếu thu, phiếu chi, sổ quỹ",
            false,
            thuquy,
        ),
        mk("XEM", "Chỉ xem", "Chỉ xem và in", false, xem),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::money::LineAmount;

    #[test]
    fn six_default_roles_and_admin_is_fixed() {
        let r = default_roles();
        assert_eq!(r.len(), 6);
        assert!(r[0].is_admin && r[0].grants.is_empty());
        assert!(r.iter().skip(1).all(|x| !x.is_admin));
    }

    #[test]
    fn function_roundtrip() {
        for f in Function::ALL {
            assert_eq!(Function::parse(f.as_str()).unwrap(), *f);
        }
        let _ = LineAmount::functional;
    }

    #[test]
    fn children_follow_the_parent_unless_set() {
        let mut g = HashMap::new();
        g.insert(Function::Trade, Action::USE | Action::CREATE);
        g.insert(Function::Purchase, Action::USE);
        let a = Actor::new(UserId::new(), "u", false, false, g);
        assert!(a.has(Function::Sale, Action::CREATE));
        assert!(!a.has(Function::Purchase, Action::CREATE));
        assert!(a.has(Function::Purchase, Action::USE));
        assert!(!a.has(Function::Depreciation, Action::USE));
        assert!(
            Function::ALL
                .iter()
                .all(|f| f.parent().is_none_or(|p| p.parent().is_none()))
        );
    }

    #[test]
    fn ai_acts_with_the_intersection_and_never_posts() {
        let mut g = HashMap::new();
        g.insert(
            Function::GeneralJournal,
            Action::USE | Action::CREATE | Action::POST,
        );
        g.insert(Function::Payroll, Action::USE);
        let me = Actor::new(UserId::new(), "u", false, true, g);
        let mut ai = HashMap::new();
        ai.insert(Function::GeneralJournal, Action::USE | Action::CREATE);
        ai.insert(Function::CashReceipt, Action::USE | Action::CREATE);
        let eff = me.restricted_to(&ai);
        assert!(eff.has(Function::GeneralJournal, Action::CREATE));
        assert!(!eff.has(Function::GeneralJournal, Action::POST));
        assert!(
            !eff.has(Function::CashReceipt, Action::CREATE),
            "asker lacks it"
        );
        assert!(!eff.has(Function::Payroll, Action::USE), "AI role lacks it");
        assert!(!eff.self_posting && !eff.is_data_admin);
        let admin = Actor::new(UserId::new(), "a", true, true, HashMap::new());
        assert!(!admin.restricted_to(&ai).has(Function::Payroll, Action::USE));
        let ktt = default_roles()
            .into_iter()
            .find(|r| r.code == "KTT")
            .unwrap();
        assert!(ktt.grants[&Function::AiSkills].contains(Action::APPROVE));
    }

    #[test]
    fn only_the_chief_accountant_locks_the_books() {
        for r in default_roles().iter().filter(|r| !r.is_admin) {
            for f in [Function::PeriodLock, Function::PeriodUnlock] {
                assert_eq!(r.grants.contains_key(&f), r.code == "KTT", "{}", r.code);
            }
        }
    }

    #[test]
    fn kttt_has_no_post_right() {
        let r = default_roles();
        let tt = r.iter().find(|x| x.code == "KTTT").unwrap();
        assert!(!tt.grants[&Function::CashReceipt].contains(Action::POST));
        assert!(!tt.grants.contains_key(&Function::GeneralJournal));
    }
}
