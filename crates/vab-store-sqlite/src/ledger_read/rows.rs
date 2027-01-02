use super::*;

pub(super) fn vat_lines(rows: Vec<(String, String, i64, i64)>) -> Vec<VatLine> {
    rows.into_iter()
        .map(|(kind, key, base, vat)| VatLine {
            kind,
            key,
            base,
            vat,
        })
        .collect()
}

pub(super) fn month_lines(rows: Vec<(String, String, i64)>) -> Vec<VatLine> {
    rows.into_iter()
        .map(|(kind, key, vat)| VatLine {
            kind,
            key,
            base: 0,
            vat,
        })
        .collect()
}

pub(super) fn movements(
    rows: &[sqlx::sqlite::SqliteRow],
) -> Result<Vec<AccountMovement>, AppError> {
    rows.iter()
        .map(|r| {
            Ok(AccountMovement {
                account: get_account_id(r, "aid")?,
                open_net: col(r, "open_net")?,
                debit: col(r, "pd")?,
                credit: col(r, "pc")?,
            })
        })
        .collect()
}
