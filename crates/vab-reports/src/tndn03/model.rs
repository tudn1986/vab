use serde::Serialize;
use std::collections::{BTreeMap, HashMap};
use vab_app::AppError;

pub const MANUAL_CODES: &[&str] = &[
    "B15", "C3b", "C5", "C8", "C8a", "C11", "C12", "C13", "C14", "C15", "C16", "D2a", "D2b", "D4",
    "D7", "E4", "E5", "E6", "G1", "G2", "G3", "G4", "G5",
];

pub type Manual = BTreeMap<String, i64>;

pub fn parse_manual(q: &HashMap<String, String>) -> Result<Manual, AppError> {
    let mut out = Manual::new();
    for code in MANUAL_CODES {
        let Some(raw) = q.get(&format!("m{code}")) else {
            continue;
        };
        let raw = raw.trim();
        if raw.is_empty() {
            continue;
        }
        let v: i64 = raw.parse().map_err(|_| {
            AppError::bad_request(
                "invalid_input",
                format!("Chỉ tiêu {code}: số không hợp lệ ({raw})."),
            )
        })?;
        if v < 0 {
            return Err(AppError::bad_request(
                "invalid_input",
                format!("Chỉ tiêu {code}: số không được âm."),
            ));
        }
        if *code == "C8a" && v > 10_000 {
            return Err(AppError::bad_request(
                "invalid_input",
                "Chỉ tiêu C8a: thuế suất tối đa 100 % (10000 = 100 %).",
            ));
        }
        out.insert((*code).to_owned(), v);
    }
    Ok(out)
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct Tndn03Cell {
    pub code: String,
    pub amount: i64,
    pub unit: &'static str,
    pub source: &'static str,
    pub editable: bool,
    pub overridden: bool,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct Tndn03Row {
    pub stt: String,
    pub label: String,
    pub kind: &'static str,
    pub formula: String,
    pub cell: Option<Tndn03Cell>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct LossRow {
    pub year: i32,
    pub amount: i64,
    pub used_before: i64,
    pub used_now: i64,
    pub remaining: i64,
    pub last_year: i32,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct Tndn03Form {
    pub year: i32,
    pub from: String,
    pub to: String,
    pub form: &'static str,
    pub form_name: &'static str,
    pub rows: Vec<Tndn03Row>,
    pub losses: Vec<LossRow>,
    pub base: BTreeMap<String, i64>,
    pub base_losses: Vec<LossRow>,
    pub removed_losses: Vec<LossRow>,
    pub warnings: Vec<String>,
    pub review: String,
}

impl Tndn03Form {
    pub fn amount(&self, code: &str) -> Option<i64> {
        self.rows
            .iter()
            .filter_map(|r| r.cell.as_ref())
            .find(|c| c.code == code)
            .map(|c| c.amount)
    }
}
