use crate::AppError;
use vab_domain::permission::{Action, Actor, Function};

pub fn authorize(actor: &Actor, function: Function, action: Action) -> Result<(), AppError> {
    if actor.has(function, action) {
        Ok(())
    } else {
        Err(AppError::forbidden())
    }
}

pub fn authorize_any(actor: &Actor, any: &[(Function, Action)]) -> Result<(), AppError> {
    if any.iter().any(|&(f, a)| actor.has(f, a)) {
        Ok(())
    } else {
        Err(AppError::forbidden())
    }
}

pub fn authorize_all(actor: &Actor, all: &[(Function, Action)]) -> Result<(), AppError> {
    match all.iter().find(|&&(f, a)| !actor.has(f, a)) {
        None => Ok(()),
        Some(&(f, a)) => Err(missing_right(f, a)),
    }
}

fn missing_right(f: Function, a: Action) -> AppError {
    let mut e = AppError::forbidden();
    let module = match f {
        Function::Sale => "Bán hàng",
        Function::Purchase => "Mua hàng",
        _ => return e,
    };
    let action = match a {
        x if x == Action::USE => "Xem",
        x if x == Action::CREATE => "Thêm",
        x if x == Action::EDIT => "Sửa",
        x if x == Action::UNPOST => "Bỏ ghi (hủy ghi sổ)",
        _ => return e,
    };
    e.message_vi = format!(
        "Bạn chưa có quyền {module} – {action}. Nhờ người quản trị cấp quyền này cho vai trò của bạn."
    );
    e
}

macro_rules! define_service {
    (
        $port:ident, $svc:ident;
        $( $name:ident ( $( $arg:ident : $ty:ty ),* ) -> $ret:ty = $( $func:ident . $act:ident )|+ ; )*
        $( @guarded $gname:ident ( $( $garg:ident : $gty:ty ),* ) -> $gret:ty = $( $gfunc:ident . $gact:ident )|+ , $extra:ident ; )*
    ) => {
        pub trait $port: Sync {
            $(
                #[allow(clippy::too_many_arguments)]
                fn $name(&self, actor: &Actor $(, $arg: $ty)*)
                    -> impl Future<Output = Result<$ret, AppError>> + Send;
            )*
            $(
                #[allow(clippy::too_many_arguments)]
                fn $gname(&self, actor: &Actor $(, $garg: $gty)*)
                    -> impl Future<Output = Result<$gret, AppError>> + Send;
                #[allow(clippy::too_many_arguments)]
                fn $extra(&self, actor: &Actor $(, $garg: $gty)*)
                    -> impl Future<Output = Result<Vec<(Function, Action)>, AppError>> + Send;
            )*
        }

        pub struct $svc<'a, S> {
            store: &'a S,
        }

        impl<'a, S> $svc<'a, S> {
            pub fn new(store: &'a S) -> Self {
                Self { store }
            }

            pub const OPS: &'static [(&'static str, &'static [(Function, Action)])] = &[
                $( (stringify!($name), &[ $( (Function::$func, Action::$act) ),+ ]), )*
                $( (stringify!($gname), &[ $( (Function::$gfunc, Action::$gact) ),+ ]), )*
            ];

            pub const GUARDED: &'static [(&'static str, &'static str)] = &[
                $( (stringify!($gname), stringify!($extra)), )*
            ];
        }

        impl<S: $port> $svc<'_, S> {
            $(
                #[allow(clippy::too_many_arguments)]
                pub async fn $name(&self, actor: &Actor $(, $arg: $ty)*) -> Result<$ret, AppError> {
                    $crate::service::authorize_any(actor, &[ $( (Function::$func, Action::$act) ),+ ])?;
                    self.store.$name(actor $(, $arg)*).await
                }
            )*
            $(
                #[allow(clippy::too_many_arguments)]
                pub async fn $gname(&self, actor: &Actor $(, $garg: $gty)*) -> Result<$gret, AppError> {
                    $crate::service::authorize_any(actor, &[ $( (Function::$gfunc, Action::$gact) ),+ ])?;
                    let more = self.store.$extra(actor $(, $garg)*).await?;
                    $crate::service::authorize_all(actor, &more)?;
                    self.store.$gname(actor $(, $garg)*).await
                }
            )*
        }
    };
}

#[cfg(test)]
macro_rules! impl_fake {
    (
        $port:ident, $svc:ident;
        $( $name:ident ( $( $arg:ident : $ty:ty ),* ) -> $ret:ty = $( $func:ident . $act:ident )|+ ; )*
        $( @guarded $gname:ident ( $( $garg:ident : $gty:ty ),* ) -> $gret:ty = $( $gfunc:ident . $gact:ident )|+ , $extra:ident ; )*
    ) => {
        #[derive(Default)]
        pub struct Fake {
            pub calls: std::sync::Mutex<Vec<&'static str>>,
            #[allow(dead_code)]
            pub extra: std::sync::Mutex<Vec<(Function, Action)>>,
        }

        impl $port for Fake {
            $(
                fn $name(&self, _actor: &Actor $(, $arg: $ty)*)
                    -> impl std::future::Future<Output = Result<$ret, AppError>> + Send {
                    $( let _ = &$arg; )*
                    self.calls.lock().unwrap().push(stringify!($name));
                    async { Err(AppError::internal("fake")) }
                }
            )*
            $(
                fn $gname(&self, _actor: &Actor $(, $garg: $gty)*)
                    -> impl std::future::Future<Output = Result<$gret, AppError>> + Send {
                    $( let _ = &$garg; )*
                    self.calls.lock().unwrap().push(stringify!($gname));
                    async { Err(AppError::internal("fake")) }
                }
                fn $extra(&self, _actor: &Actor $(, $garg: $gty)*)
                    -> impl std::future::Future<Output = Result<Vec<(Function, Action)>, AppError>> + Send {
                    $( let _ = &$garg; )*
                    let more = self.extra.lock().unwrap().clone();
                    async move { Ok(more) }
                }
            )*
        }
    };
}

pub mod payroll;
pub use payroll::{PayrollPort, PayrollService};
pub mod users;
pub use users::{UsersPort, UsersService};
pub mod trade;
pub use trade::{TradePort, TradeService};
pub mod closing_ops;
pub use closing_ops::{ClosingOpsPort, ClosingOpsService};
pub mod catalog_ops;
pub use catalog_ops::{CatalogOpsPort, CatalogOpsService};
pub mod stock;
pub use stock::{StockPort, StockService};
pub mod stock_doc;
pub use stock_doc::{StockDocPort, StockDocService};
pub mod recurring;
pub use recurring::{RecurringPort, RecurringService};
pub mod bank;
pub use bank::{BankPort, BankService};
pub mod vat_ops;
pub use vat_ops::{VatOpsPort, VatOpsService};
pub mod trade_adjust;
pub use trade_adjust::{TradeAdjustPort, TradeAdjustService};
pub mod taxreturn;
pub use taxreturn::{TaxreturnPort, TaxreturnService};
pub mod bankacct;
pub use bankacct::{BankacctPort, BankacctService};
pub mod cashcount;
pub use cashcount::{CashcountPort, CashcountService};
pub mod dimensions;
pub use dimensions::{DimensionsPort, DimensionsService};
pub mod signers;
pub use signers::{SignersPort, SignersService};
pub mod appsettings;
pub use appsettings::{AppsettingsPort, AppsettingsService};
pub mod listing;
pub use listing::{ListingPort, ListingService};
pub mod prodcost;
pub use prodcost::{ProdcostPort, ProdcostService};
pub mod notetext;
pub use notetext::{NotetextPort, NotetextService};
pub mod cit;
pub use cit::{CitPort, CitService};
pub mod assets;
pub use assets::{AssetsPort, AssetsService};
pub mod cashctl;
pub use cashctl::{CashctlPort, CashctlService};
pub mod review;
pub use review::{ReviewPort, ReviewService};
pub mod orders;
pub use orders::{OrdersPort, OrdersService};
pub mod assembly;
pub use assembly::{AssemblyPort, AssemblyService};
pub mod jobcost;
pub use jobcost::{JobcostPort, JobcostService};
pub mod policy;
pub use policy::{PolicyPort, PolicyService};
pub mod catalog_ext;
pub use catalog_ext::{CatalogExtPort, CatalogExtService};
pub mod ext101h;
pub use ext101h::{Ext101hPort, Ext101hService};
pub mod branch;
pub use branch::{BranchPort, BranchService};
pub mod cash_item;
pub use cash_item::{CashItemPort, CashItemService};
pub mod dim_extra;
pub use dim_extra::{DimExtraPort, DimExtraService};
pub mod production;
pub use production::{ProductionPort, ProductionService};
pub mod deferred;
pub use deferred::{DeferredPort, DeferredService};
pub mod loans;
pub use loans::{LoanPort, LoanService};
pub mod contracts;
pub use contracts::{ContractPort, ContractService};
pub mod fx_issue;
pub use fx_issue::{FxIssuePort, FxIssueService};
pub mod fx_reval;
pub use fx_reval::{FxRevalPort, FxRevalService};
pub mod purchase;
pub use purchase::{PurchasePort, PurchaseService};
pub mod advance;
pub use advance::{AdvancePort, AdvanceService};
pub mod cost_alloc;
pub use cost_alloc::{CostAllocPort, CostAllocService};
pub mod comparative;
pub use comparative::{ComparativePort, ComparativeService};
pub mod cash_forecast;
pub use cash_forecast::{CashForecastPort, CashForecastService};
pub mod overhead;
pub use overhead::{OverheadPort, OverheadService};
pub mod stagecost;
pub use stagecost::{StagecostPort, StagecostService};
pub mod pairs;
pub use pairs::{PairsPort, PairsService};
pub mod custody;
pub use custody::{CustodyPort, CustodyService};

#[cfg(test)]
mod tests {
    use super::*;

    fn all_ops() -> Vec<(&'static str, &'static [(Function, Action)])> {
        let mut v: Vec<(&'static str, &'static [(Function, Action)])> = Vec::new();
        macro_rules! add { ($($svc:ident),*) => { $( v.extend($svc::<()>::OPS.iter().copied()); )* }; }
        add!(
            AssemblyService,
            AssetsService,
            BankService,
            CatalogExtService,
            CashcountService,
            CashctlService,
            OrdersService,
            PolicyService,
            CatalogOpsService,
            CitService,
            ClosingOpsService,
            JobcostService,
            NotetextService,
            PayrollService,
            ProdcostService,
            RecurringService,
            ReviewService,
            SignersService,
            StockService,
            StockDocService,
            TaxreturnService,
            TradeAdjustService,
            TradeService,
            UsersService,
            VatOpsService,
            Ext101hService,
            BranchService,
            CashItemService,
            DimExtraService,
            ProductionService,
            DeferredService,
            LoanService,
            ContractService,
            FxIssueService,
            PurchaseService,
            AdvanceService,
            CostAllocService,
            ComparativeService,
            CashForecastService,
            OverheadService,
            StagecostService,
            CustodyService,
            PairsService
        );
        v
    }

    #[test]
    fn an_operation_name_belongs_to_one_module_and_each_needs_a_permission() {
        let ops = all_ops();
        let mut names: Vec<&str> = ops.iter().map(|o| o.0).collect();
        let total = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(
            names.len(),
            total,
            "an operation name is used in two modules"
        );
        assert!(ops.iter().all(|o| !o.1.is_empty()));
        assert!(total > 150, "the tables lost operations: {total}");
    }

    #[test]
    fn only_listing_periods_the_review_line_and_the_cash_reads_have_alternative_permissions() {
        let child_and_parent = |p: &[(Function, Action)]| {
            p.len() == 2
                && p[0].1 == p[1].1
                && (p[0].0.parent() == Some(p[1].0) || p[1].0.parent() == Some(p[0].0))
        };
        let alt: Vec<&str> = all_ops()
            .into_iter()
            .filter(|o| o.1.len() > 1 && !child_and_parent(o.1))
            .map(|o| o.0)
            .collect();
        assert_eq!(
            alt,
            [
                "list_catalog",
                "list_ext",
                "get_company",
                "data_rev",
                "list_opening_invoices",
                "list_cash_counts",
                "get_cash_count",
                "cash_book_balance",
                "list_periods",
                "lock_date",
                "review_text",
                "tax_edits",
                "list_merges",
                "voucher_branch",
                "set_voucher_branch",
                "voucher_cash_item",
                "set_voucher_cash_item",
                "list_loans",
                "loan",
                "pair_rules",
                "pair_check"
            ]
        );
    }
}
