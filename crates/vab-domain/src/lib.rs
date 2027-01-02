#![forbid(unsafe_code)]

pub mod account;
pub mod aging;
pub mod amortization;
pub mod attendance;
pub mod audit;
pub mod cit;
pub mod closing;
pub mod costing;
pub mod dates;
pub mod dims;
pub mod error;
pub mod fx_reval;
pub mod ids;
pub mod leave;
pub mod ledger;
pub mod money;
pub mod numbering;
pub mod payroll;
pub mod period;
pub mod permission;
pub mod posting;
pub mod prodcost;
pub mod settings;
pub mod stagecost;
pub mod tax;
pub mod voucher;
pub mod workflow;

#[cfg(test)]
mod props;

pub use account::*;
pub use dims::{DimKind, Dims};
pub use error::DomainError;
pub use ids::*;
pub use ledger::*;
pub use money::*;
pub use period::*;
pub use permission::*;
pub use settings::*;
pub use voucher::*;
