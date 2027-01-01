use super::*;
use std::collections::BTreeSet;
use vab_app::taxreturn::{TaxOverrideChange, TaxOverrideList, TaxOverrideSave};
use vab_reports::qtt05::EditOp;

#[derive(Default)]
struct Sheet {
    columns: BTreeSet<String>,
    rows: BTreeSet<String>,
    lists: bool,
}

impl Sheet {
    fn cells<S: AsRef<str>>(codes: impl IntoIterator<Item = S>) -> Sheet {
        Sheet {
            columns: codes.into_iter().map(|c| c.as_ref().to_owned()).collect(),
            rows: BTreeSet::from([String::new()]),
            lists: false,
        }
    }

    fn list(columns: &[&str], rows: impl IntoIterator<Item = String>) -> Sheet {
        Sheet {
            columns: columns.iter().map(|c| (*c).to_owned()).collect(),
            rows: rows.into_iter().collect(),
            lists: true,
        }
    }
}

type Shape = BTreeMap<&'static str, Sheet>;

const INVOICE_COLUMNS: [&str; 10] = [
    "posting_date",
    "invoice_date",
    "form_no",
    "series",
    "number",
    "party_tax_code",
    "party_name",
    "vat_code",
    "base",
    "vat",
];
const DEDUCTION_COLUMNS: [&str; 7] = [
    "valid_invoice",
    "non_cash",
    "deferred_contract",
    "deferred_due",
    "taxable_use",
    "looked_up",
    "decision",
];
const PL031A_CODES: [&str; 19] = [
    "01", "02", "03", "04", "05", "06", "07", "08", "09", "10", "11", "12", "13", "14", "15", "16",
    "17", "18", "19",
];

fn bad(msg: impl Into<String>) -> AppError {
    AppError::bad_request("invalid_input", msg)
}

fn check(shape: &mut Shape, ch: &TaxOverrideChange) -> Result<(), AppError> {
    let place = match ch.sheet.as_str() {
        "" => "tờ khai".to_owned(),
        s => format!("bảng {s}"),
    };
    let Some(sheet) = shape.get_mut(ch.sheet.as_str()) else {
        return Err(bad(format!("Tờ khai này không có {place} để sửa.")));
    };
    if ch.value.chars().count() > 500 {
        return Err(bad("Giá trị sửa tối đa 500 ký tự."));
    }
    let known_row = sheet.rows.contains(&ch.row_key);
    let ok = match ch.op.as_str() {
        "set" => known_row && sheet.columns.contains(&ch.code),
        "add" => {
            let key_ok = if ch.sheet == "03-2A" {
                ch.row_key
                    .parse::<i32>()
                    .is_ok_and(|y| (2000..=2100).contains(&y))
            } else {
                ch.row_key.starts_with("tay-") && ch.row_key.len() <= 60
            };
            let ok = sheet.lists && !known_row && key_ok;
            if ok {
                sheet.rows.insert(ch.row_key.clone());
            }
            ok
        }
        "remove" => sheet.lists && known_row,
        "restore" => sheet.lists,
        "reset" => true,
        _ => {
            return Err(bad(
                "Thao tác sửa phải là set, add, remove, restore hoặc reset.",
            ));
        }
    };
    if !ok {
        let what = if ch.code.is_empty() {
            format!("dòng {}", ch.row_key)
        } else {
            format!("chỉ tiêu hoặc cột {}", ch.code)
        };
        return Err(bad(format!(
            "Không sửa được {what} của {place}: tải lại số liệu rồi sửa lại."
        )));
    }
    if ch.op == "set" && matches!(ch.sheet.as_str(), "" | "pl031a") {
        let v: i64 = ch.value.trim().parse().map_err(|_| {
            bad(format!(
                "Chỉ tiêu [{}]: số không hợp lệ ({}).",
                ch.code, ch.value
            ))
        })?;
        if ch.code == "C8a" && !(0..=10_000).contains(&v) {
            return Err(bad(
                "Chỉ tiêu C8a: thuế suất từ 0 đến 100 % (10000 = 100 %).",
            ));
        }
    }
    Ok(())
}

fn applied(mut edits: Vec<Edit>, changes: &[TaxOverrideChange]) -> Vec<Edit> {
    for ch in changes {
        let here = |e: &Edit| e.sheet == ch.sheet && e.row_key == ch.row_key;
        let op = match ch.op.as_str() {
            "set" => EditOp::Set,
            "add" => EditOp::Add,
            "remove" => EditOp::Remove,
            "restore" => {
                edits.retain(|e| !(here(e) && e.op == EditOp::Remove));
                continue;
            }
            _ => {
                if ch.code.is_empty() && !ch.row_key.is_empty() {
                    edits.retain(|e| !here(e));
                } else {
                    edits.retain(|e| !(here(e) && e.code == ch.code));
                }
                continue;
            }
        };
        let code = if op == EditOp::Set { &ch.code } else { "" };
        edits.retain(|e| !(here(e) && e.code == code && e.op == op));
        edits.push(Edit {
            sheet: ch.sheet.clone(),
            row_key: ch.row_key.clone(),
            code: code.to_owned(),
            op,
            value: ch.value.trim().to_owned(),
        });
    }
    edits
}

fn keys(rows: &[vab_reports::vat::InvoiceRow]) -> impl Iterator<Item = String> {
    rows.iter().map(|r| r.key.clone())
}

fn column_keys(columns: &[vab_reports::qtt05::Column]) -> Vec<&'static str> {
    columns
        .iter()
        .map(|c| c.key)
        .filter(|k| *k != "stt")
        .collect()
}

async fn check_changes(cx: &Ctx, b: &TaxOverrideSave) -> Result<(), AppError> {
    let (from, to) = (b.from, b.to);
    if from > to {
        return Err(bad("Kỳ tờ khai: ngày bắt đầu phải trước ngày kết thúc."));
    }
    if b.changes.is_empty() || b.changes.len() > 500 {
        return Err(bad("Mỗi lần ghi từ 1 đến 500 thay đổi."));
    }
    let none = BTreeMap::new();
    let mut shape = Shape::new();
    match b.kind.as_str() {
        "gtgt01" => {
            let stored = changes_of(cx, "gtgt01", from, to, &none, &none)
                .await?
                .edits;
            let ledger = ledger_of(cx).await?;
            let form = vab_reports::gtgt01::build_with(&ledger, from, to, &stored).await?;
            shape.insert("", Sheet::cells(form.cells().map(|c| c.code.clone())));
            let input =
                vab_reports::vat::invoice_list_with(&ledger, "input", from, to, &stored).await?;
            let mut columns = INVOICE_COLUMNS.to_vec();
            shape.insert(
                "output",
                Sheet::list(&columns, {
                    let out =
                        vab_reports::vat::invoice_list_with(&ledger, "output", from, to, &stored)
                            .await?;
                    keys(&out.rows)
                        .chain(keys(&out.removed))
                        .collect::<Vec<_>>()
                }),
            );
            columns.extend(DEDUCTION_COLUMNS);
            shape.insert(
                "input",
                Sheet::list(&columns, keys(&input.rows).chain(keys(&input.removed))),
            );
            for ch in &b.changes {
                check(&mut shape, ch)?;
            }
            let edits = applied(stored, &b.changes);
            vab_reports::gtgt01::build_with(&ledger, from, to, &edits).await?;
            for direction in ["input", "output"] {
                vab_reports::vat::invoice_list_with(&ledger, direction, from, to, &edits).await?;
            }
        }
        "tndn03" => {
            whole_year("03/TNDN", from, to)?;
            let stored = changes_of(cx, "tndn03", from, to, &none, &none)
                .await?
                .edits;
            let inp = cx
                .db
                .cit()
                .cit_return_inputs(&cx.session.actor, from.year())
                .await?;
            let form = vab_reports::tndn03::build_with(&inp, &stored)?;
            shape.insert(
                "",
                Sheet::cells(
                    form.rows
                        .iter()
                        .filter_map(|r| r.cell.as_ref())
                        .map(|c| c.code.clone()),
                ),
            );
            shape.insert("pl031a", Sheet::cells(PL031A_CODES));
            shape.insert(
                "03-2A",
                Sheet::list(
                    &[
                        "amount",
                        "used_before",
                        "used_now",
                        "remaining",
                        "last_year",
                    ],
                    form.losses
                        .iter()
                        .chain(&form.removed_losses)
                        .map(|l| l.year.to_string()),
                ),
            );
            for ch in &b.changes {
                check(&mut shape, ch)?;
            }
            vab_reports::tndn03::build_with(&inp, &applied(stored, &b.changes))?;
        }
        "kk05" => {
            vab_reports::kk05::period_of(from, to)?;
            let inp = cx
                .db
                .payroll()
                .payroll_pit_return_inputs(&cx.session.actor, from, to)
                .await?;
            let form = vab_reports::kk05::build_with(&inp, from, to, &none)?;
            shape.insert(
                "",
                Sheet::cells(
                    form.rows
                        .iter()
                        .filter_map(|r| r.cell.as_ref())
                        .map(|c| c.code.clone()),
                ),
            );
            for ch in &b.changes {
                check(&mut shape, ch)?;
            }
        }
        "qtt05" => {
            whole_year("05/QTT-TNCN", from, to)?;
            let stored = changes_of(cx, "qtt05", from, to, &none, &none).await?.edits;
            let inp = cx
                .db
                .payroll()
                .payroll_qtt_inputs(&cx.session.actor, from.year())
                .await?;
            let form = vab_reports::qtt05::build_with(&inp, &stored)?;
            shape.insert(
                "",
                Sheet::cells(
                    form.rows
                        .iter()
                        .filter_map(|r| r.cell.as_ref())
                        .map(|c| c.code.clone()),
                ),
            );
            let (a, b2, c) = (&form.appendix1, &form.appendix2, &form.appendix3);
            shape.insert(
                "05-1",
                Sheet::list(
                    &column_keys(&a.columns),
                    a.rows.iter().chain(&a.removed).map(|r| r.key.clone()),
                ),
            );
            shape.insert(
                "05-2",
                Sheet::list(
                    &column_keys(&b2.columns),
                    b2.rows.iter().chain(&b2.removed).map(|r| r.key.clone()),
                ),
            );
            shape.insert(
                "05-3",
                Sheet::list(
                    &column_keys(&c.columns),
                    c.rows.iter().chain(&c.removed).map(|r| r.key.clone()),
                ),
            );
            for ch in &b.changes {
                check(&mut shape, ch)?;
            }
            vab_reports::qtt05::build_with(&inp, &applied(stored, &b.changes))?;
        }
        _ => return Err(bad_kind()),
    }
    Ok(())
}

fn list_of(kind: &str, from: Date, to: Date, stored: TaxEdits) -> TaxOverrideList {
    TaxOverrideList {
        kind: kind.to_owned(),
        from: vab_domain::dates::format_date(from),
        to: vab_domain::dates::format_date(to),
        locked: stored.locked(),
        filed_date: stored.filed_date,
        edits: stored.edits,
    }
}

pub(crate) async fn list_overrides(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<TaxOverrideList>> {
    let kind = q
        .get("kind")
        .map(String::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or("gtgt01");
    let (Some(from), Some(to)) = (opt_date(&q, "from")?, opt_date(&q, "to")?) else {
        return Err(bad("Thiếu kỳ của tờ khai (từ ngày, đến ngày).").into());
    };
    let stored = cx
        .db
        .taxreturn()
        .list_tax_overrides(&cx.session.actor, kind, from, to)
        .await?;
    Ok(Json(list_of(kind, from, to, stored)))
}

pub(crate) async fn save_overrides(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<TaxOverrideSave>,
) -> ApiResult<Json<TaxOverrideList>> {
    check_changes(&cx, &b).await?;
    cx.db
        .taxreturn()
        .save_tax_overrides(&cx.session.actor, &b.kind, b.from, b.to, &b.changes)
        .await?;
    let stored = cx
        .db
        .taxreturn()
        .tax_edits(&cx.session.actor, &b.kind, b.from, b.to)
        .await?;
    Ok(Json(list_of(&b.kind, b.from, b.to, stored)))
}
