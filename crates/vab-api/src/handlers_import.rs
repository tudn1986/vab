use crate::{ApiResult, Ctx};
use axum::Json;
use axum::body::Bytes;
use axum::extract::{Path, Query};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::time::Duration;
use tokio::sync::Semaphore;
use vab_app::AppError;
use vab_app::input::{NewObjectInput, OpeningLineInput};
use vab_app::stock::{NewStockItemInput, StockOpeningInput};
use vab_domain::permission::{Action, Function};
use vab_reports::einvoice;
use vab_reports::import::{self, Kind};

#[derive(serde::Serialize, utoipa::ToSchema)]
pub struct ImportedOut {
    pub imported: usize,
    #[serde(default)]
    pub warnings: Vec<String>,
}

#[derive(serde::Serialize, utoipa::ToSchema)]
pub struct OpeningImportedOut {
    pub imported: usize,
    pub entry_no: i64,
    pub difference: i64,
    pub warnings: Vec<String>,
    pub preview: bool,
    pub replace: String,
    pub replaced_lines: usize,
    pub kept_lines: usize,
    pub old_debit: i64,
    pub old_credit: i64,
    pub new_debit: i64,
    pub new_credit: i64,
    pub removed: Vec<vab_app::closing::OpeningRemoved>,
    pub affected: Vec<vab_app::closing::OpeningAffected>,
}

fn minor_amount(text: &str, minor: u8) -> Option<i64> {
    let (int, frac) = text.split_once('.').unwrap_or((text, ""));
    let frac = frac.trim_end_matches('0');
    if frac.len() > usize::from(minor) {
        return None;
    }
    let mut digits = format!("{int}{frac}");
    for _ in frac.len()..usize::from(minor) {
        digits.push('0');
    }
    digits.parse::<i64>().ok().filter(|v| *v > 0)
}

#[derive(serde::Serialize, utoipa::ToSchema)]
pub struct VouchersImportedOut {
    pub imported: usize,
    pub voucher_nos: Vec<String>,
}

#[derive(serde::Serialize, utoipa::ToSchema)]
pub struct EInvoicePreview {
    #[serde(flatten)]
    pub invoice: vab_reports::einvoice::EInvoice,
    pub supplier_code: Option<String>,
}

type Cx = axum::Extension<Ctx>;

pub(crate) const MAX_FILE: usize = 20 * 1024 * 1024;

static READING: Semaphore = Semaphore::const_new(2);
const READ_WAIT: Duration = Duration::from_secs(20);

async fn read_file<T: Send + 'static>(
    body: Bytes,
    parse: impl FnOnce(&[u8]) -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    let slot = tokio::time::timeout(READ_WAIT, READING.acquire())
        .await
        .map_err(|_| {
            AppError::new(
                vab_app::ErrorKind::Busy,
                "database_busy",
                "VAB đang đọc các tệp khác. Đợi vài phút rồi nhập lại.",
            )
        })?
        .map_err(AppError::internal)?;
    tokio::task::spawn_blocking(move || {
        let _slot = slot;
        vab_assistant::files::check_workbook(&body)?;
        parse(&body)
    })
    .await
    .map_err(AppError::internal)?
}

fn problems(errors: Vec<String>) -> AppError {
    let n = errors.len();
    AppError::new(
        vab_app::ErrorKind::BadRequest,
        "import_invalid",
        format!(
            "Tệp có {n} lỗi, chưa ghi gì. {}",
            errors.iter().take(5).cloned().collect::<Vec<_>>().join(" ")
        ),
    )
    .with_details(json!({ "errors": errors }))
}

pub(crate) async fn template(
    axum::Extension(_cx): Cx,
    Path(kind): Path<String>,
) -> Result<Response, crate::ApiError> {
    let k = Kind::parse(&kind).ok_or_else(|| {
        AppError::bad_request(
            "invalid_input",
            "Loại nhập khẩu phải là rates, objects, opening, stock-items, stock-opening, assets, employees, vouchers, bank-statement, dependents, attendance hoặc leaves.",
        )
    })?;
    let bytes = import::template(k)?;
    let disp = format!("attachment; filename=\"mau-nhap-{kind}.xlsx\"");
    Ok((
        [
            (
                header::CONTENT_TYPE,
                "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet".to_owned(),
            ),
            (header::CONTENT_DISPOSITION, disp),
        ],
        bytes,
    )
        .into_response())
}

pub(crate) async fn import_rates(
    axum::Extension(cx): Cx,
    body: Bytes,
) -> ApiResult<Json<ImportedOut>> {
    let rows = read_file(body, import::parse_rates).await?;
    let known: HashSet<String> = cx
        .db
        .catalog_ops()
        .list_currencies(&cx.session.actor)
        .await?
        .into_iter()
        .filter(|c| c.active)
        .map(|c| c.code.to_string())
        .collect();
    let errs: Vec<String> = rows
        .iter()
        .filter(|r| !known.contains(&r.currency))
        .map(|r| {
            format!(
                "Dòng {}: tiền tệ {} không có hoặc đã ngừng theo dõi.",
                r.row, r.currency
            )
        })
        .collect();
    if !errs.is_empty() {
        return Err(problems(errs).into());
    }
    let rates: Vec<_> = rows
        .into_iter()
        .map(|r| (r.currency, r.date, r.rate))
        .collect();
    let imported = cx
        .db
        .catalog_ops()
        .set_exchange_rates(&cx.session.actor, &rates)
        .await?;
    Ok(Json(ImportedOut {
        imported,
        warnings: Vec::new(),
    }))
}

pub(crate) async fn import_objects(
    axum::Extension(cx): Cx,
    body: Bytes,
) -> ApiResult<Json<ImportedOut>> {
    let parsed = read_file(body, import::parse_objects).await?;
    let existing: HashSet<String> = cx
        .db
        .catalog_ops()
        .list_objects(&cx.session.actor)
        .await?
        .into_iter()
        .map(|o| o.code)
        .collect();
    let errs: Vec<String> = parsed
        .rows
        .iter()
        .filter(|r| existing.contains(&r.code))
        .map(|r| format!("Mã đối tượng {} đã có trong dữ liệu.", r.code))
        .collect();
    if !errs.is_empty() {
        return Err(problems(errs).into());
    }
    for r in &parsed.rows {
        cx.db
            .catalog_ops()
            .add_object(
                &cx.session.actor,
                &NewObjectInput {
                    code: r.code.clone(),
                    name: r.name.clone(),
                    kind: r.kind.clone(),
                    tax_code: r.tax_code.clone(),
                    address: r.address.clone(),
                    roles: None,
                },
            )
            .await?;
    }
    Ok(Json(ImportedOut {
        imported: parsed.rows.len(),
        warnings: parsed.warnings,
    }))
}

pub(crate) async fn import_opening(
    axum::Extension(cx): Cx,
    Query(q): Query<HashMap<String, String>>,
    body: Bytes,
) -> ApiResult<Json<OpeningImportedOut>> {
    let rows = read_file(body, import::parse_opening).await?;
    let minor: HashMap<String, u8> = cx
        .db
        .catalog_ops()
        .list_currencies(&cx.session.actor)
        .await?
        .into_iter()
        .map(|c| (c.code.to_string(), c.minor_units))
        .collect();
    let accounts: HashMap<String, _> = cx
        .db
        .catalog_ops()
        .list_accounts(&cx.session.actor)
        .await?
        .into_iter()
        .map(|a| (a.code.to_string(), a.id))
        .collect();
    let objects: HashMap<String, _> = cx
        .db
        .catalog_ops()
        .list_objects(&cx.session.actor)
        .await?
        .into_iter()
        .map(|o| (o.code, o.id))
        .collect();
    let (mut lines, mut errs) = (Vec::new(), Vec::new());
    for r in &rows {
        let n = r.row;
        let Some(acct) = accounts.get(&r.account) else {
            errs.push(format!("Dòng {n}: không có tài khoản {}.", r.account));
            continue;
        };
        let object_id = match &r.object {
            Some(code) => match objects.get(code) {
                Some(id) => Some(*id),
                None => {
                    errs.push(format!("Dòng {n}: không có đối tượng {code}."));
                    continue;
                }
            },
            None => None,
        };
        let original = match (&r.currency, &r.original) {
            (Some(cur), Some(text)) => match minor.get(cur) {
                None => {
                    errs.push(format!("Dòng {n}: không có tiền tệ {cur}."));
                    continue;
                }
                Some(m) => match minor_amount(text, *m) {
                    Some(v) => Some(v),
                    None => {
                        errs.push(format!(
                            "Dòng {n}: nguyên tệ {text} không hợp lệ (số dương, tối đa {m} chữ số lẻ)."
                        ));
                        continue;
                    }
                },
            },
            _ => None,
        };
        lines.push(OpeningLineInput {
            account: *acct,
            side: if r.debit { "debit" } else { "credit" }.into(),
            amount: r.amount,
            object_id,
            currency: r.currency.clone(),
            original,
            rate: r.rate.clone(),
        });
    }
    if !errs.is_empty() {
        return Err(problems(errs).into());
    }
    let mut save = vab_app::input::OpeningSaveInput::new();
    save.replace = q.get("replace").cloned();
    save.reason = q.get("reason").cloned();
    save.preview = q
        .get("preview")
        .is_some_and(|v| matches!(v.as_str(), "1" | "true" | "yes"));
    let r = cx
        .db
        .closing_ops()
        .save_opening(&cx.session.actor, &lines, &save)
        .await?;
    Ok(Json(OpeningImportedOut {
        imported: lines.len(),
        entry_no: r.entry_no,
        difference: r.difference,
        warnings: r.warnings,
        preview: r.preview,
        replace: r.replace,
        replaced_lines: r.replaced_lines,
        kept_lines: r.kept_lines,
        old_debit: r.old_debit,
        old_credit: r.old_credit,
        new_debit: r.new_debit,
        new_credit: r.new_credit,
        removed: r.removed,
        affected: r.affected,
    }))
}

pub(crate) async fn import_stock_items(
    axum::Extension(cx): Cx,
    body: Bytes,
) -> ApiResult<Json<ImportedOut>> {
    let rows = read_file(body, import::parse_stock_items).await?;
    let existing: HashSet<String> = cx
        .db
        .stock()
        .list_stock_items(&cx.session.actor)
        .await?
        .into_iter()
        .map(|i| i.code)
        .collect();
    let errs: Vec<String> = rows
        .iter()
        .filter(|r| existing.contains(&r.code))
        .map(|r| format!("Mã hàng {} đã có trong dữ liệu.", r.code))
        .collect();
    if !errs.is_empty() {
        return Err(problems(errs).into());
    }
    let items: Vec<NewStockItemInput> = rows
        .into_iter()
        .map(|r| NewStockItemInput {
            code: r.code,
            name: r.name,
            unit: r.unit,
            method: r.method,
            inventory_account: r.inventory_account,
            cogs_account: r.cogs_account,
        })
        .collect();
    let n = cx
        .db
        .stock()
        .stock_items_import(&cx.session.actor, &items)
        .await?;
    Ok(Json(ImportedOut {
        imported: n,
        warnings: Vec::new(),
    }))
}

#[derive(serde::Deserialize, Default)]
pub(crate) struct StockOpeningQuery {
    #[serde(default)]
    replace: Option<String>,
}

pub(crate) async fn import_stock_opening(
    axum::Extension(cx): Cx,
    Query(sq): Query<StockOpeningQuery>,
    body: Bytes,
) -> ApiResult<Json<ImportedOut>> {
    let replace = matches!(
        sq.replace.as_deref().map(str::trim),
        Some("1" | "true" | "yes")
    );
    let rows = read_file(body, import::parse_stock_opening).await?;
    let items: HashSet<String> = cx
        .db
        .stock()
        .list_stock_items(&cx.session.actor)
        .await?
        .into_iter()
        .map(|i| i.code)
        .collect();
    let whs: HashSet<String> = cx
        .db
        .stock()
        .list_warehouses(&cx.session.actor)
        .await?
        .into_iter()
        .map(|w| w.code)
        .collect();
    let mut errs = Vec::new();
    for r in &rows {
        let n = r.row;
        if !items.contains(&r.item) {
            errs.push(format!("Dòng {n}: không có mặt hàng {}.", r.item));
        }
        if !whs.contains(&r.warehouse) {
            errs.push(format!("Dòng {n}: không có kho {}.", r.warehouse));
        }
    }
    if !errs.is_empty() {
        return Err(problems(errs).into());
    }
    let read_as: Vec<String> = rows
        .iter()
        .filter_map(|r| {
            let t = r.grouped.as_ref()?;
            Some(format!(
                "Dòng {}: số lượng “{t}” được hiểu là {} (dấu chấm là dấu nghìn).",
                r.row, r.qty
            ))
        })
        .collect();
    let mut warnings: Vec<String> = read_as.iter().take(20).cloned().collect();
    if read_as.len() > warnings.len() {
        warnings.push(format!(
            "Còn {} dòng khác cũng đọc dấu chấm là dấu nghìn.",
            read_as.len() - warnings.len()
        ));
    }
    let inputs: Vec<StockOpeningInput> = rows
        .into_iter()
        .map(|r| StockOpeningInput {
            item: r.item,
            warehouse: r.warehouse,
            date: r.date,
            qty: r.qty,
            amount: r.amount,
            memo: "Nhập từ Excel".into(),
            replace,
        })
        .collect();
    let n = cx
        .db
        .stock()
        .stock_openings_import(&cx.session.actor, &inputs)
        .await?;
    Ok(Json(ImportedOut {
        imported: n,
        warnings,
    }))
}

pub(crate) async fn import_assets(
    axum::Extension(cx): Cx,
    body: Bytes,
) -> ApiResult<Json<ImportedOut>> {
    let rows = read_file(body, import::parse_assets).await?;
    let existing: HashSet<String> = cx
        .db
        .assets()
        .list_assets(&cx.session.actor, None, false)
        .await?
        .into_iter()
        .map(|a| a.code)
        .collect();
    let errs: Vec<String> = rows
        .iter()
        .filter(|r| existing.contains(&r.code))
        .map(|r| format!("Mã thẻ {} đã có trong dữ liệu.", r.code))
        .collect();
    if !errs.is_empty() {
        return Err(problems(errs).into());
    }
    let n = cx
        .db
        .assets()
        .assets_import(&cx.session.actor, &rows)
        .await?;
    Ok(Json(ImportedOut {
        imported: n,
        warnings: Vec::new(),
    }))
}

pub(crate) async fn import_employees(
    axum::Extension(cx): Cx,
    body: Bytes,
) -> ApiResult<Json<ImportedOut>> {
    let rows = read_file(body, import::parse_employees).await?;
    let current = cx
        .db
        .payroll()
        .list_employees(&cx.session.actor, None)
        .await?;
    let codes: HashSet<&str> = current.iter().map(|e| e.code.as_str()).collect();
    let by_bhxh: HashMap<&str, &str> = current
        .iter()
        .map(|e| (e.bhxh_no.as_str(), e.code.as_str()))
        .collect();
    let mut errs: Vec<String> = rows
        .iter()
        .filter(|r| codes.contains(r.code.as_str()))
        .map(|r| format!("Mã nhân viên {} đã có trong dữ liệu.", r.code))
        .collect();
    errs.extend(
        rows.iter()
            .filter(|r| !r.bhxh_no.is_empty())
            .filter_map(|r| {
                by_bhxh
                    .get(r.bhxh_no.as_str())
                    .map(|code| format!("Mã số BHXH {} đã gán cho nhân viên {code}.", r.bhxh_no))
            }),
    );
    if !errs.is_empty() {
        return Err(problems(errs).into());
    }
    let n = cx
        .db
        .payroll()
        .employees_import(&cx.session.actor, &rows)
        .await?;
    Ok(Json(ImportedOut {
        imported: n,
        warnings: Vec::new(),
    }))
}

pub(crate) async fn import_dependents(
    axum::Extension(cx): Cx,
    body: Bytes,
) -> ApiResult<Json<ImportedOut>> {
    let rows = read_file(body, import::parse_dependents).await?;
    let n = cx
        .db
        .payroll()
        .dependents_import(&cx.session.actor, &rows)
        .await?;
    Ok(Json(ImportedOut {
        imported: n,
        warnings: Vec::new(),
    }))
}

pub(crate) async fn import_attendance(
    axum::Extension(cx): Cx,
    body: Bytes,
) -> ApiResult<Json<ImportedOut>> {
    let rows = read_file(body, import::parse_attendance).await?;
    let n = cx
        .db
        .payroll()
        .attendance_import(&cx.session.actor, &rows)
        .await?;
    Ok(Json(ImportedOut {
        imported: n,
        warnings: Vec::new(),
    }))
}

pub(crate) async fn import_leaves(
    axum::Extension(cx): Cx,
    body: Bytes,
) -> ApiResult<Json<ImportedOut>> {
    let rows = read_file(body, import::parse_leaves).await?;
    let n = cx
        .db
        .payroll()
        .leaves_import(&cx.session.actor, &rows)
        .await?;
    Ok(Json(ImportedOut {
        imported: n,
        warnings: Vec::new(),
    }))
}

pub(crate) async fn einvoice_preview(
    axum::Extension(cx): Cx,
    body: Bytes,
) -> ApiResult<Json<EInvoicePreview>> {
    let inv = einvoice::parse(&body)?;
    let tax = |s: &str| s.split('-').next().unwrap_or("").to_owned();
    let supplier = cx
        .db
        .catalog_ops()
        .list_objects(&cx.session.actor)
        .await?
        .into_iter()
        .find(|o| {
            o.active
                && !o.tax_code.is_empty()
                && tax(&o.tax_code) == tax(&inv.seller_tax_code)
                && matches!(o.kind, vab_domain::ObjectKind::Supplier)
        })
        .map(|o| o.code);
    Ok(Json(EInvoicePreview {
        invoice: inv,
        supplier_code: supplier,
    }))
}

pub(crate) async fn import_vouchers(
    axum::Extension(cx): Cx,
    body: Bytes,
) -> ApiResult<Json<VouchersImportedOut>> {
    use vab_app::input::{VoucherInput, VoucherLineInput};
    let actor = &cx.session.actor;
    if !Function::ALL
        .iter()
        .any(|f| (f.is_voucher() || *f == Function::PeriodClosing) && actor.has(*f, Action::CREATE))
    {
        return Err(AppError::forbidden().into());
    }
    let rows = read_file(body, import::parse_vouchers).await?;
    let objects: HashMap<String, _> = cx
        .db
        .catalog_ops()
        .list_objects(&cx.session.actor)
        .await?
        .into_iter()
        .map(|o| (o.code, o.id))
        .collect();
    let mut errs = Vec::new();
    let mut groups: Vec<(VoucherInput, usize)> = Vec::new();
    let mut index: HashMap<(String, String), usize> = HashMap::new();
    for r in &rows {
        let mut obj = |code: &Option<String>| match code {
            None => None,
            Some(c) => match objects.get(c) {
                Some(id) => Some(*id),
                None => {
                    errs.push(format!("Dòng {}: không có đối tượng {c}.", r.row));
                    None
                }
            },
        };
        let line = VoucherLineInput {
            dong_only: false,
            debit_account: None,
            credit_account: None,
            debit_code: r.debit.clone(),
            credit_code: r.credit.clone(),
            amount: Some(r.amount),
            original: None,
            rate: None,
            debit_object: obj(&r.debit_object),
            credit_object: obj(&r.credit_object),
            memo: r.line_memo.clone(),
            tax: None,
            dims: vab_domain::Dims::default(),
        };
        let key = (r.voucher_type.clone(), r.number.clone());
        match index.get(&key) {
            Some(&i) => {
                if groups[i].0.voucher_date != r.date {
                    errs.push(format!(
                        "Dòng {}: chứng từ {} {} có ngày khác với các dòng trước của cùng chứng từ.",
                        r.row, r.voucher_type, r.number
                    ));
                }
                groups[i].0.lines.push(line);
            }
            None => {
                index.insert(key, groups.len());
                groups.push((
                    VoucherInput {
                        voucher_no: Some(r.number.clone()),
                        memo: r.memo.clone(),
                        ..VoucherInput::new(r.voucher_type.clone(), r.date, r.date, vec![line])
                    },
                    r.row,
                ));
            }
        }
    }
    if !errs.is_empty() {
        return Err(problems(errs).into());
    }
    let inputs: Vec<VoucherInput> = groups.into_iter().map(|(v, _)| v).collect();
    let numbers = cx.db.vouchers_import(&cx.session.actor, &inputs).await?;
    Ok(Json(VouchersImportedOut {
        imported: numbers.len(),
        voucher_nos: numbers,
    }))
}

pub(crate) async fn import_bank_statement(
    axum::Extension(cx): Cx,
    Query(q): Query<HashMap<String, String>>,
    body: Bytes,
) -> ApiResult<Json<vab_app::bank::BankImportResult>> {
    let account = q
        .get("account")
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            AppError::bad_request("invalid_input", "Thiếu tài khoản ngân hàng (account).")
        })?;
    let currency = q
        .get("currency")
        .map(|s| s.trim().to_uppercase())
        .unwrap_or_default();
    let minor = if currency.is_empty() {
        0
    } else {
        cx.db.currency_minor(&currency).await?.ok_or_else(|| {
            AppError::bad_request("invalid_input", format!("Không có loại tiền {currency}."))
        })?
    };
    let lines = read_file(body, move |b| import::parse_bank_statement(b, minor)).await?;
    let r = cx
        .db
        .bank()
        .bank_import(
            &cx.session.actor,
            &vab_app::bank::BankImportInput {
                account,
                currency,
                lines,
            },
        )
        .await?;
    Ok(Json(r))
}
