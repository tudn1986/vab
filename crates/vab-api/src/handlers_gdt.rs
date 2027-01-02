use crate::gdt::{self, Locator};
use crate::gdt_account::{self, GdtAccountView};
use crate::gdt_rules::{buyer_mismatch, doc_lines, lo103_warnings, refuse_draft};
use crate::handlers_core::date_q;
use crate::handlers_gdt_ds::company_tax;
use crate::{ApiJson, ApiResult, Ctx};
use axum::Json;
use axum::body::Bytes;
use axum::extract::{Path, Query};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use vab_app::AppError;
use vab_app::trade::{
    EinvInboxRow, EinvItemMap, EinvRecord, EinvUpsert, TradeLineRow, einv_doc_kind,
};
use vab_domain::ObjectKind;
use vab_reports::einvoice::{self, EInvoice};

type Cx = axum::Extension<Ctx>;
type Q = Query<HashMap<String, String>>;

#[derive(Serialize)]
pub struct CaptchaOut {
    pub image: String,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct LoginIn {
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub password: String,
    pub captcha: String,
    #[serde(default)]
    pub saved: bool,
}

#[derive(Serialize)]
pub struct GdtStatusOut {
    pub logged_in: bool,
    pub username: String,
    pub saved: GdtAccountView,
}

async fn status_of(cx: &Ctx, user: Option<String>) -> GdtStatusOut {
    let saved =
        gdt_account::view(&cx.state, &cx.code, &company_tax(cx).await).unwrap_or_else(|e| {
            tracing::warn!(code = e.code, "không đọc được tài khoản Cổng đã lưu");
            GdtAccountView {
                state: "unreadable".into(),
                ..Default::default()
            }
        });
    GdtStatusOut {
        logged_in: user.is_some(),
        username: user.unwrap_or_default(),
        saved,
    }
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct SyncIn {
    pub direction: String,
    #[serde(default)]
    pub portal: String,
    #[serde(default)]
    pub status: String,
    pub from: String,
    pub to: String,
    #[serde(default)]
    pub cursor: Option<String>,
}

#[derive(Serialize)]
pub struct ImportOut {
    pub imported: usize,
    pub updated: usize,
    pub skipped: Vec<String>,
}

#[derive(Serialize)]
pub struct DraftLine {
    pub description: String,
    pub seller_item_code: String,
    pub unit: String,
    pub qty: String,
    pub unit_price: String,
    pub amount: i64,
    pub discount: i64,
    pub vat_code: String,
    pub vat_amount: Option<i64>,
    pub item: Option<String>,
    pub item_basis: String,
    pub warehouse: Option<String>,
    pub account: Option<String>,
}

#[derive(Serialize)]
pub struct TradeDraft {
    pub inbox_id: i64,
    pub kind: String,
    pub source: String,
    pub date: Option<String>,
    pub partner: Option<String>,
    pub partner_name: String,
    pub partner_tax_code: String,
    pub seller_tax_code: String,
    pub form_no: String,
    pub series: String,
    pub number: String,
    pub memo: String,
    pub lines: Vec<DraftLine>,
    pub total_net: Option<i64>,
    pub total_vat: Option<i64>,
    pub total_gross: Option<i64>,
    pub warnings: Vec<String>,
    pub decrease: bool,
    pub doc_kind: String,
    pub invoice_status: String,
    pub currency: String,
    pub fx_rate: String,
    pub suggest: String,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct ItemMapIn {
    #[schema(value_type = Vec<Object>)]
    pub rows: Vec<EinvItemMap>,
}

#[derive(Serialize)]
pub struct SavedOut {
    pub saved: usize,
}

pub(crate) async fn captcha(axum::Extension(cx): Cx) -> ApiResult<Json<CaptchaOut>> {
    Ok(Json(CaptchaOut {
        image: cx.state.gdt.captcha(&cx.token).await?,
    }))
}

pub(crate) async fn login(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<LoginIn>,
) -> ApiResult<Json<GdtStatusOut>> {
    let u = if b.saved {
        crate::handlers_gdt_account::login_saved(&cx, &b.captcha).await?
    } else {
        cx.state
            .gdt
            .login(&cx.token, &b.username, &b.password, &b.captcha)
            .await?
    };
    Ok(Json(status_of(&cx, Some(u)).await))
}

pub(crate) async fn logout(axum::Extension(cx): Cx) -> ApiResult<Json<GdtStatusOut>> {
    cx.state.gdt.logout(&cx.token).await;
    Ok(Json(status_of(&cx, None).await))
}

pub(crate) async fn status(axum::Extension(cx): Cx) -> ApiResult<Json<GdtStatusOut>> {
    let u = cx.state.gdt.status(&cx.token).await;
    Ok(Json(status_of(&cx, u).await))
}

fn js(v: &Value, k: &str) -> String {
    match v.get(k) {
        Some(Value::String(s)) => s.trim().to_owned(),
        Some(Value::Number(n)) => n
            .as_i64()
            .map(|i| i.to_string())
            .or_else(|| n.as_f64().map(|f| format!("{f:.0}")))
            .unwrap_or_default(),
        _ => String::new(),
    }
}

fn jm(v: &Value, k: &str) -> Option<i64> {
    match v.get(k) {
        Some(Value::Number(n)) => n.as_i64().or_else(|| n.as_f64().map(|f| f.round() as i64)),
        _ => None,
    }
}

fn iso_date(s: &str) -> String {
    let d = s.get(..10).unwrap_or("");
    let b = d.as_bytes();
    if b.len() == 10 && b[4] == b'-' && b[7] == b'-' {
        d.to_owned()
    } else {
        String::new()
    }
}

pub(crate) fn default_status(portal: &str, status: &str) -> String {
    match status.trim() {
        "" if portal == "pos" => "8".into(),
        "" => "5".into(),
        s => s.to_owned(),
    }
}

pub(crate) fn upsert_of_list(
    direction: &str,
    portal: &str,
    status_hint: &str,
    v: &Value,
) -> Option<EinvUpsert> {
    let purchase = direction == "purchase";
    let form_no = js(v, "khmshdon");
    let ttxly = js(v, "ttxly");
    let tthai = js(v, "tthai");
    let u = EinvUpsert {
        direction: direction.to_owned(),
        source: "gdt".into(),
        portal: portal.to_owned(),
        seller_tax_code: js(v, "nbmst"),
        doc_kind: einv_doc_kind(&form_no).into(),
        form_no,
        series: js(v, "khhdon"),
        number: js(v, "shdon"),
        issue_date: iso_date(&js(v, "tdlap")),
        party_name: js(v, if purchase { "nbten" } else { "nmten" }),
        party_tax_code: js(v, if purchase { "nbmst" } else { "nmmst" }),
        net: jm(v, "tgtcthue"),
        vat: jm(v, "tgtthue"),
        gross: jm(v, "tgtttbso"),
        gdt_status: if ttxly.is_empty() && status_hint != "*" {
            status_hint.to_owned()
        } else {
            ttxly
        },
        xml: None,
        detail_json: None,
        rel_nature: match tthai.as_str() {
            "2" => "1".into(),
            "3" => "2".into(),
            _ => String::new(),
        },
        invoice_status: tthai,
        currency: js(v, "dvtte"),
        fx_rate: js(v, "tgia"),
        buyer_tax_code: js(v, "nmmst"),
        rel_form_no: js(v, "khmshdgoc"),
        rel_series: js(v, "khhdgoc"),
        rel_number: js(v, "shdgoc"),
        rel_date: iso_date(&js(v, "tdlhdgoc")),
    };
    (!u.seller_tax_code.is_empty() && !u.series.is_empty() && !u.number.is_empty()).then_some(u)
}

pub(crate) async fn list(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<Vec<EinvInboxRow>>> {
    let direction = q.get("direction").map(String::as_str).unwrap_or("purchase");
    let from = date_q(&q, "from")?;
    let to = date_q(&q, "to")?;
    let text = q.get("q").map(String::as_str);
    let mut rows = cx.db.einv_list(direction, from, to, text).await?;
    if direction == "purchase" {
        let company = cx
            .db
            .company()
            .await
            .map(|c| c.tax_code)
            .unwrap_or_default();
        for r in &mut rows {
            r.buyer_mismatch = buyer_mismatch(&r.buyer_tax_code, &company);
        }
    }
    Ok(Json(rows))
}

pub(crate) async fn import_xml(
    axum::Extension(cx): Cx,
    Query(q): Q,
    body: Bytes,
) -> ApiResult<Json<ImportOut>> {
    let direction = match q.get("direction").map(String::as_str) {
        Some("sold") => "sold",
        _ => "purchase",
    };
    let source = match q.get("source").map(String::as_str) {
        Some("tvan") => "tvan",
        _ => "xml",
    };
    let files = gdt::xmls_of_package(&body)?;
    let company = cx
        .db
        .company()
        .await
        .map(|c| c.tax_code)
        .unwrap_or_default();
    let mut ups = Vec::new();
    let mut skipped = Vec::new();
    for (name, bytes) in files {
        match einvoice::parse(&bytes) {
            Ok(inv)
                if buyer_mismatch(
                    if direction == "purchase" {
                        &inv.buyer_tax_code
                    } else {
                        &inv.seller_tax_code
                    },
                    &company,
                ) =>
            {
                skipped.push(format!(
                    "{name}: hóa đơn của {} {}, không phải của công ty ({company})",
                    if direction == "purchase" {
                        "người mua MST"
                    } else {
                        "người bán MST"
                    },
                    if direction == "purchase" {
                        &inv.buyer_tax_code
                    } else {
                        &inv.seller_tax_code
                    }
                ));
            }
            Ok(inv) => {
                let purchase = direction == "purchase";
                ups.push(EinvUpsert {
                    direction: direction.to_owned(),
                    source: source.to_owned(),
                    portal: "standard".into(),
                    seller_tax_code: inv.seller_tax_code.clone(),
                    form_no: inv.form_no.clone(),
                    series: inv.series.clone(),
                    number: inv.number.clone(),
                    issue_date: inv.date.clone().unwrap_or_default(),
                    party_name: if purchase {
                        inv.seller_name.clone()
                    } else {
                        inv.buyer_name.clone()
                    },
                    party_tax_code: if purchase {
                        inv.seller_tax_code.clone()
                    } else {
                        inv.buyer_tax_code.clone()
                    },
                    net: inv.total_net,
                    vat: inv.total_vat,
                    gross: inv.total_gross,
                    gdt_status: String::new(),
                    xml: Some(bytes),
                    detail_json: None,
                    doc_kind: einv_doc_kind(&inv.form_no).into(),
                    currency: inv.currency.clone(),
                    buyer_tax_code: inv.buyer_tax_code.clone(),
                    rel_nature: inv
                        .related
                        .as_ref()
                        .map(|r| r.nature.clone())
                        .unwrap_or_default(),
                    rel_form_no: inv
                        .related
                        .as_ref()
                        .map(|r| r.form_no.clone())
                        .unwrap_or_default(),
                    rel_series: inv
                        .related
                        .as_ref()
                        .map(|r| r.series.clone())
                        .unwrap_or_default(),
                    rel_number: inv
                        .related
                        .as_ref()
                        .map(|r| r.number.clone())
                        .unwrap_or_default(),
                    rel_date: inv
                        .related
                        .as_ref()
                        .and_then(|r| r.date.clone())
                        .unwrap_or_default(),
                    ..Default::default()
                });
            }
            Err(e) => skipped.push(format!("{name}: {}", e.message_vi)),
        }
    }
    let mut ok = Vec::new();
    for u in ups {
        let label = format!("{} {}-{}", u.seller_tax_code, u.series, u.number);
        match cx.db.einv_upsert_many(std::slice::from_ref(&u)).await {
            Ok(r) => ok.push(r[0]),
            Err(e) => skipped.push(format!("{label}: {}", e.message_vi)),
        }
    }
    let imported = ok.iter().filter(|(_, new)| *new).count();
    Ok(Json(ImportOut {
        imported,
        updated: ok.len() - imported,
        skipped,
    }))
}

async fn fetch_xml_of(cx: &Ctx, rec: &EinvRecord) -> Result<Vec<u8>, AppError> {
    if rec.row.portal == "pos" {
        return Err(AppError::conflict(
            "gdt_pos_xml",
            "Hóa đơn từ máy tính tiền: chưa xác minh được cách tải XML của Cổng. Dùng \"Tạo chứng từ nháp\" (lấy chi tiết JSON) hoặc nhập tệp XML.",
        ));
    }
    let r = &rec.row;
    let pkg = cx
        .state
        .gdt
        .export_package(
            &cx.token,
            &Locator {
                seller_tax_code: &r.seller_tax_code,
                form_no: &r.form_no,
                series: &r.series,
                number: &r.number,
            },
        )
        .await?;
    let xml = gdt::invoice_xml_of(&pkg)?;
    einvoice::parse(&xml)?;
    cx.db.einv_attach(r.id, Some(&xml), None).await?;
    Ok(xml)
}

pub(crate) async fn fetch_xml(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
) -> ApiResult<Json<EinvInboxRow>> {
    let rec = cx.db.einv_record(id).await?;
    fetch_xml_of(&cx, &rec).await?;
    Ok(Json(cx.db.einv_record(id).await?.row))
}

fn file_name(r: &EinvInboxRow) -> String {
    let t: String = format!("hoadon_{}_{}", r.series, r.number)
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!("{t}.xml")
}

pub(crate) async fn download_xml(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
) -> ApiResult<Response> {
    let rec = cx.db.einv_record(id).await?;
    let xml = match &rec.xml {
        Some(x) => x.clone(),
        None => fetch_xml_of(&cx, &rec).await?,
    };
    Ok((
        [
            (
                header::CONTENT_TYPE,
                "application/xml; charset=utf-8".to_owned(),
            ),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{}\"", file_name(&rec.row)),
            ),
        ],
        xml,
    )
        .into_response())
}

fn tax10(s: &str) -> &str {
    s.trim().split('-').next().unwrap_or("")
}

pub(super) fn norm_name(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn clean_qty(s: &str) -> Option<String> {
    let t = s.trim();
    if t.is_empty() {
        return Some(String::new());
    }
    let (i, f) = t.split_once('.').unwrap_or((t, ""));
    if i.is_empty()
        || !i.bytes().all(|b| b.is_ascii_digit())
        || !f.bytes().all(|b| b.is_ascii_digit())
        || f.len() > 4
    {
        return None;
    }
    Some(t.to_owned())
}

fn show_price(s: &str) -> String {
    match s.trim().parse::<f64>() {
        Ok(f) if f >= 0.0 && f.is_finite() => {
            let t = format!("{f:.4}");
            t.trim_end_matches('0').trim_end_matches('.').to_owned()
        }
        _ => String::new(),
    }
}

pub(crate) async fn draft(
    axum::Extension(cx): Cx,
    Path(id): Path<i64>,
    Query(q): Q,
) -> ApiResult<Json<TradeDraft>> {
    let rec = cx.db.einv_record(id).await?;
    refuse_draft(&rec.row)?;
    let (inv, source): (EInvoice, &str) = match &rec.xml {
        Some(x) => (einvoice::parse(x)?, "xml"),
        None => {
            let v: Value = if rec.detail_json.is_empty() {
                let r = &rec.row;
                let v = cx
                    .state
                    .gdt
                    .detail(
                        &cx.token,
                        &r.portal,
                        &Locator {
                            seller_tax_code: &r.seller_tax_code,
                            form_no: &r.form_no,
                            series: &r.series,
                            number: &r.number,
                        },
                    )
                    .await?;
                cx.db.einv_attach(id, None, Some(&v.to_string())).await?;
                v
            } else {
                serde_json::from_str(&rec.detail_json).map_err(|_| {
                    AppError::bad_request(
                        "einv_detail",
                        "Chi tiết đã lưu không đọc được; tải lại từ Cổng.",
                    )
                })?
            };
            (einvoice::from_gdt_json(&v)?, "gdt_json")
        }
    };
    Ok(Json(
        draft_body(
            &cx,
            &rec.row,
            inv,
            source,
            q.get("allow_decrease").map(String::as_str) == Some("1"),
        )
        .await?,
    ))
}

pub(super) struct KeptLine {
    pub doc: crate::gdt_rules::DocLine,
    pub qty: String,
    pub vat_code: String,
    pub vat_amount: Option<i64>,
}

pub(super) fn kept_lines(
    row: &EinvInboxRow,
    inv: &EInvoice,
    warnings: &mut Vec<String>,
) -> (Vec<KeptLine>, bool) {
    let (src, decrease, notes) = doc_lines(&inv.lines);
    warnings.extend(notes);
    let sales_form = row.doc_kind == "sales" || inv.form_no.trim() == "2";
    let mut out = Vec::new();
    for doc in src {
        let l = &doc.line;
        if l.amount <= 0 {
            warnings.push(format!(
                "Dòng \"{}\" không có tiền: không đưa vào chứng từ nháp. Hàng khuyến mại, biếu tặng: kế toán trưởng quyết cách ghi (đề nghị tạm, chờ duyệt).",
                l.description
            ));
            continue;
        }
        let qty = clean_qty(&l.qty).unwrap_or_else(|| {
            warnings.push(format!(
                "Số lượng \"{}\" của dòng \"{}\" không hợp lệ (tối đa 4 chữ số lẻ); hãy nhập tay.",
                l.qty, l.description
            ));
            String::new()
        });
        if let Some(d) = l.discount.filter(|d| *d > 0) {
            warnings.push(format!("Dòng \"{}\" có chiết khấu {d}: số tiền đã là tiền hàng ghi trên hóa đơn, kiểm lại cách hạch toán.", l.description));
        }
        out.push(KeptLine {
            qty,
            vat_code: if sales_form {
                "KCT".into()
            } else {
                l.vat_code.clone()
            },
            vat_amount: if sales_form { Some(0) } else { l.vat_amount },
            doc,
        });
    }
    (out, decrease)
}

pub(super) async fn draft_body(
    cx: &Ctx,
    row: &EinvInboxRow,
    inv: EInvoice,
    source: &str,
    allow_decrease: bool,
) -> Result<TradeDraft, AppError> {
    let purchase = row.direction == "purchase";
    let actor = &cx.session.actor;
    let objects = cx.db.catalog_ops().list_objects(actor).await?;
    let items = cx.db.stock().list_stock_items(actor).await?;
    let whs = cx.db.stock().list_warehouses(actor).await?;
    let suggest = if purchase {
        cx.db.trade().suggest_config(actor).await?.mode
    } else {
        "off".to_owned()
    };
    let guess = suggest == "off";
    let map = if purchase && guess {
        cx.db.einv_item_map_list(&inv.seller_tax_code).await?
    } else {
        Vec::new()
    };
    let mut warnings = inv.warnings.clone();
    let company_tax = cx
        .db
        .company()
        .await
        .map(|c| c.tax_code)
        .unwrap_or_default();
    lo103_warnings(row, &inv, purchase, &company_tax, &mut warnings);
    if !row.voucher_no.is_empty() {
        warnings.insert(
            0,
            format!(
                "Hóa đơn này đã có chứng từ {} (còn hiệu lực). Lập thêm sẽ bị trùng hóa đơn.",
                row.voucher_no
            ),
        );
    }
    if let Some(r) = &inv.related {
        warnings.insert(
            0,
            format!(
                "Đây là hóa đơn {} hóa đơn {} {}-{}{}: hãy lập ở tab Trả lại/giảm giá hoặc kiểm với kế toán trưởng, không nhập như hóa đơn mới.",
                match r.nature.as_str() {
                    "1" => "thay thế",
                    "2" => "điều chỉnh",
                    _ => "liên quan tới",
                },
                r.form_no,
                r.series,
                r.number,
                r.date.as_deref().map(|d| format!(" ngày {d}")).unwrap_or_default()
            ),
        );
    }
    let (want_kind, tax, pname) = if purchase {
        (
            ObjectKind::Supplier,
            inv.seller_tax_code.as_str(),
            inv.seller_name.as_str(),
        )
    } else {
        (
            ObjectKind::Customer,
            inv.buyer_tax_code.as_str(),
            inv.buyer_name.as_str(),
        )
    };
    let cands: Vec<_> = objects
        .iter()
        .filter(|o| {
            o.active
                && !o.tax_code.is_empty()
                && std::mem::discriminant(&o.kind) == std::mem::discriminant(&want_kind)
        })
        .collect();
    let exact = cands.iter().find(|o| o.tax_code.trim() == tax.trim());
    let loose = cands
        .iter()
        .find(|o| tax10(&o.tax_code) == tax10(tax) && !tax10(tax).is_empty());
    let partner = match (exact, loose) {
        (Some(o), _) => Some(o.code.clone()),
        (None, Some(o)) => {
            warnings.push(format!(
                "Chỉ khớp theo 10 số đầu của mã số thuế: hóa đơn ghi {tax}, danh mục ghi {} ({}). Hóa đơn của chi nhánh cần kế toán trưởng quyết định dùng chung hay tách đối tượng.",
                o.tax_code, o.code
            ));
            Some(o.code.clone())
        }
        _ => {
            if tax.is_empty() {
                warnings.push(format!(
                    "Hóa đơn không ghi mã số thuế của {}.",
                    if purchase {
                        "người bán"
                    } else {
                        "người mua"
                    }
                ));
            } else {
                warnings.push(format!(
                    "Chưa có {} mã số thuế {tax} ({pname}) trong danh mục; bấm F9 ở ô đối tượng để thêm nhanh.",
                    if purchase { "nhà cung cấp" } else { "khách hàng" }
                ));
            }
            None
        }
    };
    if purchase && inv.buyer_tax_code.is_empty() {
        warnings.push(
            "Hóa đơn không ghi mã số thuế người mua: kiểm tra có đúng hóa đơn của công ty không."
                .into(),
        );
    }
    let active_whs: Vec<_> = whs.iter().filter(|w| w.active).collect();
    let sole_wh = (active_whs.len() == 1).then(|| active_whs[0].code.clone());
    let (kept, decrease) = kept_lines(row, &inv, &mut warnings);
    if decrease && !allow_decrease {
        return Err(AppError::conflict(
            "einv_decrease",
            "Hóa đơn điều chỉnh giảm (chỉ có dòng giảm): lập ở tab Trả lại, giảm giá, trỏ tới chứng từ của hóa đơn gốc, không lập như chứng từ mua mới.",
        ));
    }
    let mut lines = Vec::new();
    for k in kept {
        let l = &k.doc.line;
        let mut item = None;
        let mut basis = String::new();
        let mut account = None;
        let key = if l.item_code.is_empty() {
            norm_name(&l.description)
        } else {
            l.item_code.clone()
        };
        if let Some(m) = map.iter().find(|m| m.seller_item_code == key) {
            if !m.item_code.is_empty() && items.iter().any(|i| i.active && i.code == m.item_code) {
                item = Some(m.item_code.clone());
                basis = "map".into();
            }
            if !m.account.is_empty() {
                account = Some(m.account.clone());
            }
        }
        if guess
            && item.is_none()
            && !l.item_code.is_empty()
            && let Some(i) = items
                .iter()
                .find(|i| i.active && i.code.eq_ignore_ascii_case(&l.item_code))
        {
            item = Some(i.code.clone());
            basis = "code".into();
        }
        if guess && item.is_none() {
            let n = norm_name(&l.description);
            if let Some(i) = items.iter().find(|i| i.active && norm_name(&i.name) == n) {
                item = Some(i.code.clone());
                basis = "name".into();
            }
        }
        lines.push(DraftLine {
            description: l.description.clone(),
            seller_item_code: l.item_code.clone(),
            unit: l.unit.clone(),
            qty: k.qty,
            unit_price: show_price(&l.unit_price),
            amount: l.amount,
            discount: k.doc.off,
            vat_code: k.vat_code,
            vat_amount: k.vat_amount,
            warehouse: item.as_ref().and_then(|_| sole_wh.clone()),
            item,
            item_basis: basis,
            account,
        });
    }
    if lines.is_empty() {
        return Err(AppError::bad_request(
            "einv_no_lines",
            "Hóa đơn không có dòng nào có tiền dương để lập chứng từ.",
        ));
    }
    let who = if purchase {
        inv.seller_name.as_str()
    } else {
        inv.buyer_name.as_str()
    };
    let memo = format!(
        "{} {who} theo hóa đơn {}-{}",
        if purchase { "Mua của" } else { "Bán cho" },
        inv.series,
        inv.number
    );
    Ok(TradeDraft {
        inbox_id: row.id,
        kind: if purchase { "purchase" } else { "sale" }.into(),
        source: source.into(),
        date: inv.date.clone(),
        partner,
        partner_name: pname.to_owned(),
        partner_tax_code: tax.to_owned(),
        seller_tax_code: inv.seller_tax_code.clone(),
        form_no: inv.form_no.clone(),
        series: inv.series.clone(),
        number: inv.number.clone(),
        memo,
        lines,
        total_net: inv.total_net,
        total_vat: inv.total_vat,
        total_gross: inv.total_gross,
        warnings,
        decrease,
        doc_kind: row.doc_kind.clone(),
        invoice_status: row.invoice_status.clone(),
        currency: if inv.currency.trim().is_empty() {
            row.currency.clone()
        } else {
            inv.currency.clone()
        },
        fx_rate: row.fx_rate.clone(),
        suggest,
    })
}

pub(crate) async fn item_map_put(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<ItemMapIn>,
) -> ApiResult<Json<SavedOut>> {
    Ok(Json(SavedOut {
        saved: cx.db.einv_item_map_put(&b.rows).await?,
    }))
}

pub(crate) async fn trade_lines(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<(axum::http::HeaderMap, Json<Vec<TradeLineRow>>)> {
    let from = date_q(&q, "from")?;
    let to = date_q(&q, "to")?;
    let get = |k: &str| q.get(k).map(String::as_str).filter(|s| !s.is_empty());
    Ok(crate::handlers_trade::capped(
        cx.db
            .trade_line_report(
                get("kind"),
                from,
                to,
                get("partner"),
                get("item"),
                get("posted") == Some("1"),
                get("order"),
            )
            .await?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_rows_become_inbox_records_by_direction() {
        let v: Value = serde_json::from_str(
            r#"{"nbmst":"0101234567","nbten":"Cty A","nmmst":"0109999999","nmten":"Cty B","khmshdon":1,"khhdon":"C26TAA","shdon":123,
            "tdlap":"2026-03-05T00:00:00Z","tgtcthue":1200000,"tgtthue":116000,"tgtttbso":1316000,"ttxly":5}"#,
        )
        .unwrap();
        let p = upsert_of_list("purchase", "standard", "", &v).unwrap();
        assert_eq!(
            (p.party_name.as_str(), p.party_tax_code.as_str()),
            ("Cty A", "0101234567")
        );
        assert_eq!(
            (p.form_no.as_str(), p.number.as_str(), p.issue_date.as_str()),
            ("1", "123", "2026-03-05")
        );
        let s = upsert_of_list("sold", "standard", "", &v).unwrap();
        assert_eq!(
            (s.party_name.as_str(), s.party_tax_code.as_str()),
            ("Cty B", "0109999999")
        );
        assert_eq!(s.gross, Some(1_316_000));
        assert!(
            upsert_of_list(
                "purchase",
                "standard",
                "",
                &serde_json::json!({"nbmst": "1"})
            )
            .is_none()
        );
    }

    #[test]
    fn quantities_and_prices_are_cleaned_for_the_form() {
        assert_eq!(clean_qty("100").as_deref(), Some("100"));
        assert_eq!(clean_qty("1.5").as_deref(), Some("1.5"));
        assert_eq!(clean_qty("").as_deref(), Some(""));
        assert_eq!(clean_qty("1.23456"), None);
        assert_eq!(clean_qty("1e3"), None);
        assert_eq!(show_price("10000.50"), "10000.5");
        assert_eq!(show_price("10000"), "10000");
        assert_eq!(show_price("x"), "");
        assert_eq!(tax10("0101234567-001"), "0101234567");
    }
}
