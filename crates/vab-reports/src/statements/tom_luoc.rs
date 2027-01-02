use super::{StatementResult, StatementRow, run_interim_statement};
use time::Date;
use vab_app::AppError;
use vab_app::ledger_read::LedgerRead;
use vab_catalog::Catalog;

const SHORT_B01: &[(&str, u8, &str)] = &[
    ("100", 1, " (100 = 110 + 120 + 130 + 140 + 150 + 160)"),
    ("110", 2, ""),
    ("120", 2, ""),
    ("130", 2, ""),
    ("140", 2, ""),
    ("150", 2, ""),
    ("160", 2, ""),
    ("200", 1, " (200 = 210 + 220 + 230 + 240 + 250 + 260 + 270)"),
    ("210", 2, ""),
    ("220", 2, ""),
    ("230", 2, ""),
    ("240", 2, ""),
    ("250", 2, ""),
    ("260", 2, ""),
    ("270", 2, ""),
    ("280", 0, ""),
    ("300", 1, " (300 = 310 + 330)"),
    ("310", 2, ""),
    ("330", 2, ""),
    ("400", 1, ""),
    ("440", 0, ""),
];

pub async fn run_interim_short<R: LedgerRead>(
    ledger: &R,
    catalog: &Catalog,
    code: &str,
    from: Date,
    to: Date,
) -> Result<StatementResult, AppError> {
    let full = run_interim_statement(ledger, catalog, code, from, to).await?;
    shorten(full)
}

fn shorten(full: StatementResult) -> Result<StatementResult, AppError> {
    let cols = full.columns.len();
    let find = |c: &str| full.rows.iter().find(|r| r.code == c);
    let get = |c: &str| -> Result<&StatementRow, AppError> {
        find(c)
            .ok_or_else(|| AppError::internal(format!("báo cáo {}: thiếu chỉ tiêu {c}", full.code)))
    };
    let row = |code: &str, name: String, level: u8, values: Vec<i64>| StatementRow {
        code: code.to_owned(),
        name,
        level,
        values,
        hidden: false,
        formula: String::new(),
        trace: Vec::new(),
    };
    let mut rows: Vec<StatementRow> = Vec::new();
    match full.code.as_str() {
        "B01" => {
            for (c, level, extra) in SHORT_B01 {
                let r = get(c)?;
                let name = if extra.is_empty() {
                    r.name.clone()
                } else {
                    format!("{}{extra}", r.name)
                };
                rows.push(row(c, name, *level, r.values.clone()));
            }
        }
        "B02" => {
            rows.push(row(
                "01",
                "1. Doanh thu bán hàng và cung cấp dịch vụ".into(),
                1,
                get("01")?.values.clone(),
            ));
            let (fin, other) = (get("22")?, get("31")?);
            rows.push(row(
                "31",
                "2. Doanh thu hoạt động tài chính và thu nhập khác".into(),
                1,
                (0..cols).map(|i| fin.values[i] + other.values[i]).collect(),
            ));
            rows.push(row(
                "50",
                "3. Tổng lợi nhuận kế toán trước thuế".into(),
                1,
                get("50")?.values.clone(),
            ));
            rows.push(row(
                "60",
                "4. Lợi nhuận sau thuế thu nhập doanh nghiệp".into(),
                1,
                get("60")?.values.clone(),
            ));
        }
        "B03" | "B03G" => {
            let lines: [(&str, &str); 7] = [
                ("20", "1. Lưu chuyển tiền thuần từ hoạt động kinh doanh"),
                ("30", "2. Lưu chuyển tiền thuần từ hoạt động đầu tư"),
                ("40", "3. Lưu chuyển tiền thuần từ hoạt động tài chính"),
                (
                    "50",
                    "4. Lưu chuyển tiền thuần trong kỳ (50 = 20 + 30 + 40)",
                ),
                ("60", "5. Tiền và tương đương tiền đầu kỳ"),
                (
                    "61",
                    "6. Ảnh hưởng của thay đổi tỷ giá hối đoái quy đổi ngoại tệ",
                ),
                (
                    "70",
                    "8. Tiền và tương đương tiền cuối kỳ (70 = 50 + 60 + 61 + 62)",
                ),
            ];
            for (c, name) in lines {
                if c == "70" {
                    rows.push(row(
                        "62",
                        "7. Ảnh hưởng của việc tái phân loại các khoản tương đương tiền cuối kỳ"
                            .into(),
                        1,
                        vec![0; cols],
                    ));
                }
                rows.push(row(c, name.into(), 1, get(c)?.values.clone()));
            }
        }
        other => {
            return Err(AppError::bad_request(
                "invalid_input",
                format!("Báo cáo {other} không có dạng tóm lược giữa niên độ."),
            ));
        }
    }
    Ok(StatementResult {
        name: full.name.replace("(dạng đầy đủ)", "(dạng tóm lược)"),
        rows,
        short: true,
        ..full
    })
}
