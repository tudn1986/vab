use crate::account::Side;
use crate::dates::serde_date;
use crate::error::DomainError;
use crate::ids::{AccountId, LedgerEntryId, ObjectId, PeriodId, UserId, VoucherId};
use crate::money::{CurrencyCode, ExchangeRate, Money};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use time::{Date, OffsetDateTime};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntryKind {
    Normal,
    Reversal,
    Closing,
    Opening,
    FxAdjust,
}
impl EntryKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Reversal => "reversal",
            Self::Closing => "closing",
            Self::Opening => "opening",
            Self::FxAdjust => "fx_adjust",
        }
    }
    pub fn parse(s: &str) -> Result<Self, DomainError> {
        Ok(match s {
            "normal" => Self::Normal,
            "reversal" => Self::Reversal,
            "closing" => Self::Closing,
            "opening" => Self::Opening,
            "fx_adjust" => Self::FxAdjust,
            _ => {
                return Err(DomainError::InvalidInput(format!(
                    "loại bút toán không hợp lệ: {s}"
                )));
            }
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LedgerFx {
    pub currency: CurrencyCode,
    pub original: i64,
    pub rate: Option<ExchangeRate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LedgerLine {
    pub line_no: i32,
    pub account_id: AccountId,
    pub side: Side,
    pub amount: Money,
    pub contra_account_id: Option<AccountId>,
    pub object_id: Option<ObjectId>,
    pub memo: String,
    pub fx: Option<LedgerFx>,
    #[serde(default)]
    pub dims: crate::dims::Dims,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntryDraft {
    pub kind: EntryKind,
    pub voucher_id: Option<VoucherId>,
    pub voucher_no: Option<String>,
    pub period_id: PeriodId,
    #[serde(with = "serde_date")]
    pub posting_date: Date,
    pub source: String,
    pub source_key: String,
    pub reverses: Option<LedgerEntryId>,
    pub lines: Vec<LedgerLine>,
}

impl EntryDraft {
    pub fn totals(&self) -> (i64, i64) {
        let mut d = 0i64;
        let mut c = 0i64;
        for l in &self.lines {
            match l.side {
                Side::Debit => d += l.amount.get(),
                Side::Credit => c += l.amount.get(),
            }
        }
        (d, c)
    }

    pub fn check_balanced(&self) -> Result<(), DomainError> {
        let (debit, credit) = self.totals();
        if debit != credit || self.lines.is_empty() {
            return Err(DomainError::Unbalanced { debit, credit });
        }
        Ok(())
    }

    pub fn balance_deltas(&self) -> Vec<BalanceDelta> {
        let mut m: BTreeMap<(AccountId, String), BalanceDelta> = BTreeMap::new();
        for l in &self.lines {
            let cur = l.fx.as_ref().map(|f| f.currency);
            let key = (l.account_id, cur.map(|c| c.to_string()).unwrap_or_default());
            let e = m.entry(key).or_insert(BalanceDelta {
                account_id: l.account_id,
                currency: cur,
                debit: 0,
                credit: 0,
                debit_fc: 0,
                credit_fc: 0,
            });
            let fc = l.fx.as_ref().map(|f| f.original).unwrap_or(0);
            match l.side {
                Side::Debit => {
                    e.debit += l.amount.get();
                    e.debit_fc += fc;
                }
                Side::Credit => {
                    e.credit += l.amount.get();
                    e.credit_fc += fc;
                }
            }
        }
        m.into_values().collect()
    }

    pub fn object_deltas(&self) -> Vec<ObjectDelta> {
        let mut m: BTreeMap<(AccountId, ObjectId, String), ObjectDelta> = BTreeMap::new();
        for l in &self.lines {
            if let Some(o) = l.object_id {
                let cur = l.fx.as_ref().map(|f| f.currency);
                let key = (
                    l.account_id,
                    o,
                    cur.map(|c| c.to_string()).unwrap_or_default(),
                );
                let e = m.entry(key).or_insert(ObjectDelta {
                    account_id: l.account_id,
                    object_id: o,
                    currency: cur,
                    debit: 0,
                    credit: 0,
                    debit_fc: 0,
                    credit_fc: 0,
                });
                let fc = l.fx.as_ref().map(|f| f.original).unwrap_or(0);
                match l.side {
                    Side::Debit => {
                        e.debit += l.amount.get();
                        e.debit_fc += fc;
                    }
                    Side::Credit => {
                        e.credit += l.amount.get();
                        e.credit_fc += fc;
                    }
                }
            }
        }
        m.into_values().collect()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BalanceDelta {
    pub account_id: AccountId,
    pub currency: Option<CurrencyCode>,
    pub debit: i64,
    pub credit: i64,
    pub debit_fc: i64,
    pub credit_fc: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObjectDelta {
    pub account_id: AccountId,
    pub object_id: ObjectId,
    pub currency: Option<CurrencyCode>,
    pub debit: i64,
    pub credit: i64,
    pub debit_fc: i64,
    pub credit_fc: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LedgerEntry {
    pub id: LedgerEntryId,
    pub entry_no: i64,
    #[serde(flatten)]
    pub draft: EntryDraft,
    pub voided: bool,
    pub posted_by: UserId,
    #[serde(with = "time::serde::rfc3339")]
    pub posted_at: OffsetDateTime,
}
