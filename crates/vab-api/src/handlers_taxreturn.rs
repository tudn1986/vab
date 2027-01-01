use crate::handlers_books::ledger_of;
use crate::{ApiJson, ApiResult, Ctx};
use axum::Json;
use axum::extract::{Path, Query};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use time::{Date, Month};
use vab_app::AppError;
use vab_app::taxreturn::{
    TaxEdits, TaxReturnFile, TaxReturnRecord, TaxReturnSave, TaxReturnSnapshot,
};
use vab_domain::dates::parse_date;
use vab_reports::qtt05::Edit;

mod overrides;
pub(crate) use overrides::{list_overrides, save_overrides};

#[derive(serde::Serialize, utoipa::ToSchema)]
pub struct TaxReturnDetail {
    pub meta: vab_app::taxreturn::TaxReturnMeta,
    #[schema(value_type = Object)]
    pub snapshot: Value,
    #[schema(value_type = Vec<Object>)]
    pub changes: Vec<Value>,
}

type Cx = axum::Extension<Ctx>;
type Q = Query<HashMap<String, String>>;

fn num(s: &str) -> Result<i64, AppError> {
    s.parse()
        .map_err(|_| AppError::bad_request("invalid_input", "Mã tờ khai không hợp lệ."))
}

fn opt_date(q: &HashMap<String, String>, key: &str) -> Result<Option<Date>, AppError> {
    match q.get(key).map(|s| s.trim()).filter(|s| !s.is_empty()) {
        Some(s) => Ok(Some(parse_date(s).map_err(AppError::from)?)),
        None => Ok(None),
    }
}

struct Built {
    manual: BTreeMap<String, i64>,
    form: Value,
    label: String,
    headline_label: String,
    headline_amount: i64,
}

fn as_query(manual: &BTreeMap<String, i64>) -> HashMap<String, String> {
    manual
        .iter()
        .map(|(k, v)| (format!("m{k}"), v.to_string()))
        .collect()
}

fn pl_manual(q: &HashMap<String, String>) -> Result<BTreeMap<String, i64>, AppError> {
    let mut m = BTreeMap::new();
    for code in vab_reports::tax_xml::PL031A_MANUAL {
        let Some(raw) = q.get(&format!("pl{code}")).map(|s| s.trim()) else {
            continue;
        };
        if raw.is_empty() {
            continue;
        }
        let v: i64 = raw.parse().ok().filter(|v| *v >= 0).ok_or_else(|| {
            AppError::bad_request(
                "invalid_input",
                format!("Phụ lục 03-1A chỉ tiêu [{code}]: số tiền không hợp lệ ({raw})."),
            )
        })?;
        m.insert((*code).to_owned(), v);
    }
    Ok(m)
}

struct Changes {
    edits: Vec<Edit>,
    notes: Vec<String>,
}

impl Changes {
    fn cells(&self, sheet: &str) -> BTreeMap<String, i64> {
        self.edits
            .iter()
            .filter(|e| e.sheet == sheet)
            .filter_map(|e| e.value.trim().parse().ok().map(|v| (e.code.clone(), v)))
            .collect()
    }
}

fn vn_date(iso: &str) -> String {
    iso.split('-').rev().collect::<Vec<_>>().join("/")
}

fn notes_of(stored: &TaxEdits) -> Vec<String> {
    let mut notes = Vec::new();
    if let Some(day) = &stored.filed_date
        && !stored.edits.is_empty()
    {
        notes.push(format!(
            "Kỳ này đã có tờ khai đã nộp ngày {}. Bản đã nộp giữ nguyên số; số đang xem là số hiện tại để lập khai bổ sung.",
            vn_date(day)
        ));
    }
    if !stored.other_periods.is_empty() {
        let list: Vec<String> = stored
            .other_periods
            .iter()
            .map(|(a, b)| format!("{} đến {}", vn_date(a), vn_date(b)))
            .collect();
        notes.push(format!(
            "Có số đã sửa ở kỳ khác chồng lên kỳ này ({}), không tính vào kỳ đang xem: sửa đúng kỳ của tờ khai sẽ nộp.",
            list.join("; ")
        ));
    }
    notes
}

async fn changes_of(
    cx: &Ctx,
    kind: &str,
    from: Date,
    to: Date,
    under: &BTreeMap<String, i64>,
    over: &BTreeMap<String, i64>,
) -> Result<Changes, AppError> {
    let stored = cx
        .db
        .taxreturn()
        .tax_edits(&cx.session.actor, kind, from, to)
        .await?;
    let mut edits: Vec<Edit> = stored
        .edits
        .iter()
        .filter_map(Edit::from_override)
        .collect();
    for (code, value) in under {
        if !edits.iter().any(|e| e.sheet.is_empty() && &e.code == code) {
            edits.push(Edit::cell(code, *value));
        }
    }
    for (code, value) in over {
        edits.retain(|e| !(e.sheet.is_empty() && &e.code == code));
        edits.push(Edit::cell(code, *value));
    }
    Ok(Changes {
        notes: notes_of(&stored),
        edits,
    })
}

fn year_range(year: i32) -> Result<(Date, Date), AppError> {
    Ok((
        Date::from_calendar_date(year, Month::January, 1)
            .map_err(|_| AppError::bad_request("invalid_input", "Năm không hợp lệ."))?,
        Date::from_calendar_date(year, Month::December, 31)
            .map_err(|_| AppError::bad_request("invalid_input", "Năm không hợp lệ."))?,
    ))
}

async fn gtgt01_of(
    cx: &Ctx,
    from: Date,
    to: Date,
    changes: Changes,
) -> Result<vab_reports::gtgt01::Gtgt01Form, AppError> {
    let mut form =
        vab_reports::gtgt01::build_with(&ledger_of(cx).await?, from, to, &changes.edits).await?;
    form.warnings.extend(changes.notes);
    crate::handlers_core::reviewed(cx, vab_reports::review::GTGT01, form).await
}

async fn tndn03_of(
    cx: &Ctx,
    inp: &vab_app::cit::CitReturnInputs,
    changes: Changes,
) -> Result<vab_reports::tndn03::Tndn03Form, AppError> {
    let mut form = vab_reports::tndn03::build_with(inp, &changes.edits)?;
    form.warnings.extend(changes.notes);
    crate::handlers_core::reviewed(cx, vab_reports::review::TNDN03, form).await
}

async fn kk05_of(
    cx: &Ctx,
    inp: &vab_app::payroll::PitReturnInputs,
    from: Date,
    to: Date,
    changes: Changes,
) -> Result<vab_reports::kk05::Kk05Form, AppError> {
    let mut form = vab_reports::kk05::build_with(inp, from, to, &changes.cells(""))?;
    form.warnings.extend(changes.notes);
    crate::handlers_core::reviewed(cx, vab_reports::review::KK05, form).await
}

async fn qtt05_of(
    cx: &Ctx,
    inp: &vab_app::payroll::QttInputs,
    changes: Changes,
) -> Result<vab_reports::qtt05::QttForm, AppError> {
    let mut form = vab_reports::qtt05::build_with(inp, &changes.edits)?;
    form.warnings.extend(changes.notes);
    crate::handlers_core::reviewed(cx, vab_reports::review::QTT05, form).await
}

pub(crate) async fn gtgt01_form(
    cx: &Ctx,
    from: Date,
    to: Date,
    q: &HashMap<String, String>,
) -> Result<vab_reports::gtgt01::Gtgt01Form, AppError> {
    let typed = vab_reports::gtgt01::parse_manual(q)?;
    let changes = changes_of(cx, "gtgt01", from, to, &BTreeMap::new(), &typed).await?;
    gtgt01_of(cx, from, to, changes).await
}

pub(crate) async fn invoice_list_of(
    cx: &Ctx,
    direction: &str,
    from: Date,
    to: Date,
) -> Result<vab_reports::vat::InvoiceList, AppError> {
    let none = BTreeMap::new();
    let changes = changes_of(cx, "gtgt01", from, to, &none, &none).await?;
    let mut list = vab_reports::vat::invoice_list_with(
        &ledger_of(cx).await?,
        direction,
        from,
        to,
        &changes.edits,
    )
    .await?;
    list.warnings.extend(changes.notes);
    Ok(list)
}

pub(crate) async fn tndn03_form(
    cx: &Ctx,
    inp: &vab_app::cit::CitReturnInputs,
    q: &HashMap<String, String>,
) -> Result<vab_reports::tndn03::Tndn03Form, AppError> {
    let typed = vab_reports::tndn03::parse_manual(q)?;
    let (from, to) = year_range(inp.year)?;
    let changes = changes_of(cx, "tndn03", from, to, &BTreeMap::new(), &typed).await?;
    tndn03_of(cx, inp, changes).await
}

pub(crate) async fn pl031a_form(
    cx: &Ctx,
    year: i32,
    b02: &vab_reports::statements::StatementResult,
    tb: &vab_reports::books::TrialBalance,
    q: &HashMap<String, String>,
) -> Result<vab_reports::tax_xml::Pl031a, AppError> {
    let typed = pl_manual(q)?;
    let (from, to) = year_range(year)?;
    let none = BTreeMap::new();
    let changes = changes_of(cx, "tndn03", from, to, &none, &none).await?;
    let mut cells = changes.cells("pl031a");
    cells.extend(typed);
    let mut pl = vab_reports::tax_xml::pl031a(year, b02, tb, &cells);
    pl.warnings.extend(changes.notes);
    Ok(pl)
}

pub(crate) async fn kk05_form(
    cx: &Ctx,
    inp: &vab_app::payroll::PitReturnInputs,
    from: Date,
    to: Date,
    q: &HashMap<String, String>,
) -> Result<vab_reports::kk05::Kk05Form, AppError> {
    let typed = vab_reports::kk05::parse_manual(q, from, to)?;
    let changes = changes_of(cx, "kk05", from, to, &BTreeMap::new(), &typed).await?;
    kk05_of(cx, inp, from, to, changes).await
}

pub(crate) async fn qtt05_form(
    cx: &Ctx,
    inp: &vab_app::payroll::QttInputs,
    q: &HashMap<String, String>,
) -> Result<vab_reports::qtt05::QttForm, AppError> {
    let typed = vab_reports::qtt05::parse_manual(q, inp.year)?;
    let (from, to) = year_range(inp.year)?;
    let changes = changes_of(cx, "qtt05", from, to, &BTreeMap::new(), &typed).await?;
    qtt05_of(cx, inp, changes).await
}

fn typed_of(
    kind: &str,
    from: Date,
    to: Date,
    manual: &BTreeMap<String, i64>,
) -> Result<BTreeMap<String, i64>, AppError> {
    let q = as_query(manual);
    match kind {
        "gtgt01" => vab_reports::gtgt01::parse_manual(&q),
        "tndn03" => vab_reports::tndn03::parse_manual(&q),
        "kk05" => vab_reports::kk05::parse_manual(&q, from, to),
        "qtt05" => vab_reports::qtt05::parse_manual(&q, from.year()),
        _ => Err(bad_kind()),
    }
}

fn bad_kind() -> AppError {
    AppError::bad_request(
        "invalid_input",
        "Loại tờ khai phải là gtgt01, tndn03, kk05 hoặc qtt05.",
    )
}

fn whole_year(form: &str, from: Date, to: Date) -> Result<(), AppError> {
    if (from, to) == year_range(from.year())? {
        Ok(())
    } else {
        Err(AppError::bad_request(
            "invalid_input",
            format!("Tờ khai quyết toán {form} phải là cả năm: từ 01/01 đến 31/12."),
        ))
    }
}

async fn build(
    cx: &Ctx,
    kind: &str,
    from: Date,
    to: Date,
    under: &BTreeMap<String, i64>,
    over: &BTreeMap<String, i64>,
) -> Result<Built, AppError> {
    match kind {
        "gtgt01" => {
            let changes = changes_of(cx, kind, from, to, under, over).await?;
            let m = changes.cells("");
            let form = gtgt01_of(cx, from, to, changes).await?;
            let due = form.amount("40").unwrap_or(0);
            let (headline_label, headline_amount) = if due > 0 {
                ("Thuế GTGT phải nộp [40]", due)
            } else {
                (
                    "Thuế GTGT còn được khấu trừ chuyển kỳ sau [43]",
                    form.amount("43").unwrap_or(0),
                )
            };
            Ok(Built {
                manual: m,
                label: form.period_label.clone(),
                headline_label: headline_label.to_owned(),
                headline_amount,
                form: serde_json::to_value(&form).map_err(AppError::internal)?,
            })
        }
        "tndn03" => {
            whole_year("03/TNDN", from, to)?;
            let year = from.year();
            let changes = changes_of(cx, kind, from, to, under, over).await?;
            let m = changes.cells("");
            let inp = cx
                .db
                .cit()
                .cit_return_inputs(&cx.session.actor, year)
                .await?;
            let form = tndn03_of(cx, &inp, changes).await?;
            Ok(Built {
                manual: m,
                label: format!("Năm {year}"),
                headline_label: "Thuế TNDN còn phải nộp [I] (âm là nộp thừa)".to_owned(),
                headline_amount: form.amount("I").unwrap_or(0),
                form: serde_json::to_value(&form).map_err(AppError::internal)?,
            })
        }
        "kk05" => {
            vab_reports::kk05::period_of(from, to)?;
            let changes = changes_of(cx, kind, from, to, under, over).await?;
            let m = changes.cells("");
            let inp = cx
                .db
                .payroll()
                .payroll_pit_return_inputs(&cx.session.actor, from, to)
                .await?;
            let form = kk05_of(cx, &inp, from, to, changes).await?;
            let (headline_label, headline_amount) = if form.version == "tt89" {
                (
                    "Thuế TNCN phải khấu trừ trong kỳ [35]",
                    form.amount("35").unwrap_or(0),
                )
            } else {
                ("Thuế TNCN đã khấu trừ [29]", form.amount("29").unwrap_or(0))
            };
            Ok(Built {
                manual: m,
                label: form.period_label.clone(),
                headline_label: headline_label.to_owned(),
                headline_amount,
                form: serde_json::to_value(&form).map_err(AppError::internal)?,
            })
        }
        "qtt05" => {
            whole_year("05/QTT-TNCN", from, to)?;
            let year = from.year();
            let changes = changes_of(cx, kind, from, to, under, over).await?;
            let m = changes.cells("");
            let inp = cx
                .db
                .payroll()
                .payroll_qtt_inputs(&cx.session.actor, year)
                .await?;
            let form = qtt05_of(cx, &inp, changes).await?;
            let (headline_label, headline_amount) = if form.version == "tt89" {
                match form.amount("45").unwrap_or(0) {
                    over if over > 0 => ("Thuế TNCN đã nộp thừa [45]", over),
                    _ => (
                        "Thuế TNCN quyết toán thay còn phải nộp [44]",
                        form.amount("44").unwrap_or(0),
                    ),
                }
            } else {
                match form.amount("41").unwrap_or(0) {
                    over if over > 0 => ("Thuế TNCN đã nộp thừa [41]", over),
                    _ => (
                        "Thuế TNCN quyết toán thay còn phải nộp [40]",
                        form.amount("40").unwrap_or(0),
                    ),
                }
            };
            Ok(Built {
                manual: m,
                label: format!("Năm {year}"),
                headline_label: headline_label.to_owned(),
                headline_amount,
                form: serde_json::to_value(&form).map_err(AppError::internal)?,
            })
        }
        _ => Err(bad_kind()),
    }
}

fn coded_cells(form: &Value) -> Vec<(String, String, i64)> {
    let mut out = Vec::new();
    for row in form["rows"].as_array().map_or(&[][..], Vec::as_slice) {
        let label = row["label"].as_str().unwrap_or_default();
        for key in ["cell", "value", "tax"] {
            let c = &row[key];
            if let (Some(code), Some(amount)) = (c["code"].as_str(), c["amount"].as_i64())
                && !code.is_empty()
            {
                out.push((code.to_owned(), label.to_owned(), amount));
            }
        }
    }
    out
}

fn changes(saved: &Value, current: &Value) -> Vec<Value> {
    let a = coded_cells(saved);
    let b = coded_cells(current);
    let mut out = Vec::new();
    for (code, label, amount) in &a {
        let now = b.iter().find(|x| &x.0 == code).map(|x| x.2);
        if now != Some(*amount) {
            out.push(json!({ "code": code, "label": label, "saved": amount, "current": now }));
        }
    }
    for (code, label, amount) in &b {
        if !a.iter().any(|x| &x.0 == code) {
            out.push(json!({ "code": code, "label": label, "saved": null, "current": amount }));
        }
    }
    out
}

pub(crate) async fn list(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<vab_app::taxreturn::TaxReturnMeta>>> {
    let kind = q.get("kind").map(String::as_str).filter(|s| !s.is_empty());
    let year = q
        .get("year")
        .filter(|s| !s.is_empty())
        .map(|s| s.parse::<i32>())
        .transpose()
        .map_err(|_| AppError::bad_request("invalid_input", "Năm không hợp lệ."))?;
    Ok(Json(
        cx.db
            .taxreturn()
            .list_tax_returns(
                &cx.session.actor,
                kind,
                opt_date(&q, "from")?,
                opt_date(&q, "to")?,
                year,
            )
            .await?,
    ))
}

pub(crate) async fn get_one(
    axum::Extension(cx): Cx,
    Path(id): Path<String>,
) -> ApiResult<Json<TaxReturnDetail>> {
    let (meta, snapshot) = cx
        .db
        .taxreturn()
        .get_tax_return(&cx.session.actor, num(&id)?)
        .await?;
    let saved: Value = serde_json::from_str(&snapshot).map_err(AppError::internal)?;
    let from = parse_date(&meta.from).map_err(AppError::from)?;
    let to = parse_date(&meta.to).map_err(AppError::from)?;
    let now = build(&cx, &meta.kind, from, to, &meta.manual, &BTreeMap::new()).await?;
    let diff = changes(&saved, &now.form);
    Ok(Json(TaxReturnDetail {
        meta,
        snapshot: saved,
        changes: diff,
    }))
}

pub(crate) async fn save(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<TaxReturnSave>,
) -> ApiResult<Json<vab_app::taxreturn::TaxReturnMeta>> {
    let typed = typed_of(&b.kind, b.from, b.to, &b.manual)?;
    let built = build(&cx, &b.kind, b.from, b.to, &BTreeMap::new(), &typed).await?;
    let rec = TaxReturnRecord {
        kind: b.kind.clone(),
        from: b.from,
        to: b.to,
        label: built.label,
        manual_json: serde_json::to_string(&built.manual).map_err(AppError::internal)?,
        snapshot_json: serde_json::to_string(&built.form).map_err(AppError::internal)?,
        headline_label: built.headline_label,
        headline_amount: built.headline_amount,
        note: b.note.clone(),
    };
    Ok(Json(
        cx.db
            .taxreturn()
            .save_tax_return(&cx.session.actor, &rec)
            .await?,
    ))
}

pub(crate) async fn file(
    axum::Extension(cx): Cx,
    Path(id): Path<String>,
    ApiJson(b): ApiJson<TaxReturnFile>,
) -> ApiResult<Json<vab_app::taxreturn::TaxReturnMeta>> {
    let id = num(&id)?;
    let (meta, _) = cx
        .db
        .taxreturn()
        .get_tax_return(&cx.session.actor, id)
        .await?;
    let from = parse_date(&meta.from).map_err(AppError::from)?;
    let to = parse_date(&meta.to).map_err(AppError::from)?;
    let built = build(&cx, &meta.kind, from, to, &meta.manual, &BTreeMap::new()).await?;
    let snap = TaxReturnSnapshot {
        snapshot_json: serde_json::to_string(&built.form).map_err(AppError::internal)?,
        headline_label: built.headline_label,
        headline_amount: built.headline_amount,
    };
    Ok(Json(
        cx.db
            .taxreturn()
            .file_tax_return(&cx.session.actor, id, &b, &snap)
            .await?,
    ))
}

pub(crate) async fn remove(
    axum::Extension(cx): Cx,
    Path(id): Path<String>,
) -> ApiResult<Json<crate::OkOut>> {
    cx.db
        .taxreturn()
        .delete_tax_return(&cx.session.actor, num(&id)?)
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}
