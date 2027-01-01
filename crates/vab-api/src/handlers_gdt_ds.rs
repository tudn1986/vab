use crate::gdt::{self, Locator};
use crate::gdt_rules::{buyer_mismatch, refuse_draft};
use crate::handlers_gdt::{
    SyncIn, TradeDraft, default_status, draft_body, kept_lines, norm_name, upsert_of_list,
};
use crate::{ApiJson, ApiResult, Ctx};
use axum::Json;
use axum::body::Bytes;
use axum::extract::Query;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::time::Duration;
use vab_app::AppError;
use vab_app::suggest::{
    ConfirmedLink, MAX_OLD, NewLine, OldInvoice, OldLine, SuggestAnswer, SuggestQuery,
};
use vab_app::trade::{EinvInboxRow, EinvUpsert, einv_doc_kind};
use vab_reports::einvoice::{self, EInvoice};

type Cx = axum::Extension<Ctx>;

#[derive(Clone, Debug, Default, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(default)]
pub struct DsInvoice {
    pub direction: String,
    pub source: String,
    pub portal: String,
    pub seller_tax_code: String,
    pub form_no: String,
    pub series: String,
    pub number: String,
    pub issue_date: String,
    pub party_name: String,
    pub party_tax_code: String,
    pub net_amount: Option<i64>,
    pub vat_amount: Option<i64>,
    pub gross_amount: Option<i64>,
    pub gdt_status: String,
    pub invoice_status: String,
    pub doc_kind: String,
    pub currency: String,
    pub fx_rate: String,
    pub buyer_tax_code: String,
    pub rel_nature: String,
    pub rel_form_no: String,
    pub rel_series: String,
    pub rel_number: String,
    pub rel_date: String,
    #[schema(value_type = Option<Object>)]
    pub detail: Option<Value>,
    pub xml: Option<String>,
}

impl From<EinvUpsert> for DsInvoice {
    fn from(u: EinvUpsert) -> Self {
        DsInvoice {
            direction: u.direction,
            source: u.source,
            portal: u.portal,
            seller_tax_code: u.seller_tax_code,
            form_no: u.form_no,
            series: u.series,
            number: u.number,
            issue_date: u.issue_date,
            party_name: u.party_name,
            party_tax_code: u.party_tax_code,
            net_amount: u.net,
            vat_amount: u.vat,
            gross_amount: u.gross,
            gdt_status: u.gdt_status,
            invoice_status: u.invoice_status,
            doc_kind: u.doc_kind,
            currency: u.currency,
            fx_rate: u.fx_rate,
            buyer_tax_code: u.buyer_tax_code,
            rel_nature: u.rel_nature,
            rel_form_no: u.rel_form_no,
            rel_series: u.rel_series,
            rel_number: u.rel_number,
            rel_date: u.rel_date,
            detail: None,
            xml: u.xml.and_then(|b| String::from_utf8(b).ok()),
        }
    }
}

impl DsInvoice {
    fn read(&self) -> Result<(EInvoice, &'static str), AppError> {
        match (&self.xml, &self.detail) {
            (Some(x), _) if !x.trim().is_empty() => Ok((einvoice::parse(x.as_bytes())?, "xml")),
            (_, Some(v)) => Ok((einvoice::from_gdt_json(v)?, "gdt_json")),
            _ => Err(AppError::bad_request(
                "einv_no_detail",
                "Hóa đơn chưa có chi tiết: lấy chi tiết từ Cổng hoặc đọc tệp XML trước.",
            )),
        }
    }

    fn row(&self) -> EinvInboxRow {
        EinvInboxRow {
            direction: if self.direction == "sold" {
                "sold"
            } else {
                "purchase"
            }
            .into(),
            source: self.source.clone(),
            portal: if self.portal == "pos" {
                "pos"
            } else {
                "standard"
            }
            .into(),
            seller_tax_code: self.seller_tax_code.trim().into(),
            form_no: self.form_no.trim().into(),
            series: self.series.trim().into(),
            number: self.number.trim().into(),
            issue_date: self.issue_date.clone(),
            party_name: self.party_name.clone(),
            party_tax_code: self.party_tax_code.clone(),
            net_amount: self.net_amount,
            vat_amount: self.vat_amount,
            gross_amount: self.gross_amount,
            gdt_status: self.gdt_status.clone(),
            has_xml: self.xml.is_some(),
            has_detail: self.detail.is_some(),
            invoice_status: self.invoice_status.trim().into(),
            doc_kind: if self.doc_kind.trim().is_empty() {
                einv_doc_kind(&self.form_no).into()
            } else {
                self.doc_kind.trim().into()
            },
            currency: self.currency.clone(),
            fx_rate: self.fx_rate.clone(),
            buyer_tax_code: self.buyer_tax_code.clone(),
            rel_nature: self.rel_nature.clone(),
            rel_form_no: self.rel_form_no.clone(),
            rel_series: self.rel_series.clone(),
            rel_number: self.rel_number.clone(),
            rel_date: self.rel_date.clone(),
            ..Default::default()
        }
    }
}

pub(crate) async fn company_tax(cx: &Ctx) -> String {
    cx.db
        .company()
        .await
        .map(|c| c.tax_code)
        .unwrap_or_default()
}

fn other_company(user: &str, company: &str) -> AppError {
    AppError::conflict(
        "gdt_other_company",
        format!(
            "Tài khoản Cổng {user} khác mã số thuế của công ty ({company}): hóa đơn lấy về sẽ là của đơn vị khác. Đăng xuất Cổng và đăng nhập bằng tài khoản của công ty."
        ),
    )
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct QueryIn {
    #[serde(flatten)]
    pub base: SyncIn,
    #[serde(default)]
    pub delay_ms: Option<u64>,
    #[serde(default)]
    pub max_pages: Option<u32>,
}

impl QueryIn {
    fn pace(&self) -> (u64, u32) {
        (
            self.delay_ms.unwrap_or(300).clamp(250, 10_000),
            self.max_pages.unwrap_or(10).clamp(1, 10),
        )
    }
}

#[derive(Serialize)]
pub struct QueryOut {
    pub items: Vec<DsInvoice>,
    pub fetched: usize,
    pub total: i64,
    pub next_cursor: Option<String>,
    pub done: bool,
    pub foreign: usize,
}

pub(crate) async fn query(
    axum::Extension(cx): Cx,
    ApiJson(q): ApiJson<QueryIn>,
) -> ApiResult<Json<QueryOut>> {
    let (delay, pages) = q.pace();
    let b = q.base;
    let portal = if b.portal == "pos" { "pos" } else { "standard" };
    let status = default_status(portal, &b.status);
    let company = company_tax(&cx).await;
    if let Some(user) = cx.state.gdt.status(&cx.token).await
        && buyer_mismatch(&user, &company)
    {
        return Err(other_company(&user, &company).into());
    }
    let purchase = b.direction == "purchase";
    let mut cursor = b.cursor.clone().filter(|c| !c.is_empty());
    let (mut fetched, mut total, mut done, mut foreign) = (0usize, 0i64, false, 0usize);
    let mut items = Vec::new();
    for _ in 0..pages {
        let page = cx
            .state
            .gdt
            .list_page(
                &cx.token,
                &b.direction,
                portal,
                &status,
                &b.from,
                &b.to,
                cursor.as_deref(),
            )
            .await?;
        total = page.total;
        fetched += page.items.len();
        for u in page
            .items
            .iter()
            .filter_map(|it| upsert_of_list(&b.direction, portal, &status, it))
        {
            if buyer_mismatch(
                if purchase {
                    &u.buyer_tax_code
                } else {
                    &u.seller_tax_code
                },
                &company,
            ) {
                foreign += 1;
            } else {
                items.push(DsInvoice::from(u));
            }
        }
        match page.next {
            Some(n) if cursor.as_deref() != Some(n.as_str()) => cursor = Some(n),
            _ => {
                cursor = None;
                done = true;
                break;
            }
        }
        tokio::time::sleep(Duration::from_millis(delay)).await;
    }
    Ok(Json(QueryOut {
        items,
        fetched,
        total,
        next_cursor: cursor,
        done,
        foreign,
    }))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct KeyIn {
    #[serde(default)]
    pub portal: String,
    pub seller_tax_code: String,
    pub form_no: String,
    pub series: String,
    pub number: String,
}

pub(crate) async fn detail_of(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<KeyIn>,
) -> ApiResult<Json<Value>> {
    let company = company_tax(&cx).await;
    if let Some(user) = cx.state.gdt.status(&cx.token).await
        && buyer_mismatch(&user, &company)
    {
        return Err(other_company(&user, &company).into());
    }
    let portal = if b.portal == "pos" { "pos" } else { "standard" };
    let v = cx
        .state
        .gdt
        .detail(
            &cx.token,
            portal,
            &Locator {
                seller_tax_code: &b.seller_tax_code,
                form_no: &b.form_no,
                series: &b.series,
                number: &b.number,
            },
        )
        .await?;
    Ok(Json(v))
}

#[derive(Serialize)]
pub struct ParseOut {
    pub items: Vec<DsInvoice>,
    pub skipped: Vec<String>,
}

pub(crate) async fn parse_files(
    axum::Extension(cx): Cx,
    Query(q): Query<HashMap<String, String>>,
    body: Bytes,
) -> ApiResult<Json<ParseOut>> {
    let direction = if q.get("direction").map(String::as_str) == Some("sold") {
        "sold"
    } else {
        "purchase"
    };
    let source = if q.get("source").map(String::as_str) == Some("tvan") {
        "tvan"
    } else {
        "xml"
    };
    let purchase = direction == "purchase";
    let company = company_tax(&cx).await;
    let (mut items, mut skipped) = (Vec::new(), Vec::new());
    for (name, bytes) in gdt::xmls_of_package(&body)? {
        match einvoice::parse(&bytes) {
            Ok(inv) => {
                let party = if purchase {
                    inv.buyer_tax_code.clone()
                } else {
                    inv.seller_tax_code.clone()
                };
                if buyer_mismatch(&party, &company) {
                    skipped.push(format!(
                        "{name}: hóa đơn của {} {party}, không phải của công ty ({company})",
                        if purchase {
                            "người mua MST"
                        } else {
                            "người bán MST"
                        }
                    ));
                    continue;
                }
                let rel = inv.related.clone().unwrap_or_default();
                items.push(DsInvoice {
                    direction: direction.into(),
                    source: source.into(),
                    portal: "standard".into(),
                    doc_kind: einv_doc_kind(&inv.form_no).into(),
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
                    net_amount: inv.total_net,
                    vat_amount: inv.total_vat,
                    gross_amount: inv.total_gross,
                    currency: inv.currency.clone(),
                    buyer_tax_code: inv.buyer_tax_code.clone(),
                    rel_nature: rel.nature,
                    rel_form_no: rel.form_no,
                    rel_series: rel.series,
                    rel_number: rel.number,
                    rel_date: rel.date.unwrap_or_default(),
                    xml: Some(String::from_utf8_lossy(&bytes).into_owned()),
                    ..Default::default()
                });
            }
            Err(e) => skipped.push(format!("{name}: {}", e.message_vi)),
        }
    }
    Ok(Json(ParseOut { items, skipped }))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct DraftFromIn {
    pub invoice: DsInvoice,
    #[serde(default)]
    pub allow_decrease: bool,
}

pub(crate) async fn draft_from(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<DraftFromIn>,
) -> ApiResult<Json<TradeDraft>> {
    let d = &b.invoice;
    let mut row = d.row();
    refuse_draft(&row)?;
    let (inv, source) = d.read()?;
    let keys = [(
        row.seller_tax_code.clone(),
        row.series.clone(),
        row.number.clone(),
    )];
    row.voucher_no = cx
        .db
        .einv_booked(&row.direction, &keys)
        .await?
        .pop()
        .unwrap_or_default();
    Ok(Json(
        draft_body(&cx, &row, inv, source, b.allow_decrease).await?,
    ))
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct GivenLine {
    pub line_no: usize,
    pub item: Option<String>,
    pub mode: Option<String>,
    pub account: Option<String>,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct SuggestIn {
    pub invoice: DsInvoice,
    #[serde(default)]
    pub old: Vec<DsInvoice>,
    #[serde(default)]
    #[schema(value_type = Vec<Object>)]
    pub confirmed: Vec<ConfirmedLink>,
    #[serde(default)]
    #[schema(value_type = Vec<Object>)]
    pub given: Vec<GivenLine>,
    #[serde(default)]
    pub show_only: bool,
}

fn dec(s: &str) -> f64 {
    s.trim()
        .parse::<f64>()
        .ok()
        .filter(|x| x.is_finite() && *x > 0.0)
        .unwrap_or(0.0)
}

fn old_invoice(d: &DsInvoice) -> Option<OldInvoice> {
    let row = d.row();
    let (inv, _) = d.read().ok()?;
    let (kept, decrease) = kept_lines(&row, &inv, &mut Vec::new());
    if decrease {
        return None;
    }
    Some(OldInvoice {
        series: row.series.clone(),
        number: row.number.clone(),
        date: inv.date.clone().unwrap_or_else(|| row.issue_date.clone()),
        gross: inv.total_gross.or(row.gross_amount).unwrap_or(0),
        void: refuse_draft(&row).is_err(),
        lines: kept
            .into_iter()
            .map(|k| OldLine {
                code: k.doc.line.item_code,
                name: k.doc.line.description,
                unit: k.doc.line.unit,
                qty: dec(&k.qty),
                unit_price: dec(&k.doc.line.unit_price),
                net: k.doc.line.amount - k.doc.off,
                vat_code: k.vat_code,
            })
            .collect(),
    })
}

pub(crate) async fn suggest(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<SuggestIn>,
) -> ApiResult<Json<SuggestAnswer>> {
    let row = b.invoice.row();
    if row.direction != "purchase" {
        return Err(AppError::bad_request(
            "einv_direction",
            "Phần gợi ý chỉ dùng cho hóa đơn mua vào.",
        )
        .into());
    }
    if b.old.len() > MAX_OLD {
        return Err(AppError::bad_request(
            "einv_too_many",
            format!("Tối đa {MAX_OLD} hóa đơn cũ mỗi lần."),
        )
        .into());
    }
    refuse_draft(&row)?;
    let (inv, _) = b.invoice.read()?;
    let actor = &cx.session.actor;
    let svc = cx.db.trade();
    if svc.suggest_config(actor).await?.mode == "off" {
        return Ok(Json(SuggestAnswer {
            mode: "off".into(),
            ..Default::default()
        }));
    }
    let tax = inv.seller_tax_code.trim().to_owned();
    let map = cx.db.einv_item_map_list(&tax).await?;
    let (kept, _) = kept_lines(&row, &inv, &mut Vec::new());
    let lines = kept
        .into_iter()
        .enumerate()
        .map(|(i, k)| {
            let l = k.doc.line;
            let key = if l.item_code.is_empty() {
                norm_name(&l.description)
            } else {
                l.item_code.clone()
            };
            let m = map.iter().find(|m| m.seller_item_code == key);
            let g = b.given.iter().find(|g| g.line_no == i + 1);
            NewLine {
                qty: dec(&k.qty),
                unit_price: dec(&l.unit_price),
                amount: l.amount,
                discount: k.doc.off,
                vat_code: k.vat_code,
                given_item: g.and_then(|g| g.item.clone()),
                given_mode: g.and_then(|g| g.mode.clone()),
                given_account: g.and_then(|g| g.account.clone()),
                map_item: m.map(|m| m.item_code.clone()).unwrap_or_default(),
                map_account: m.map(|m| m.account.clone()).unwrap_or_default(),
                code: l.item_code,
                name: l.description,
                unit: l.unit,
            }
        })
        .collect::<Vec<_>>();
    let currency = if inv.currency.trim().is_empty() {
        row.currency.trim()
    } else {
        inv.currency.trim()
    };
    let q = SuggestQuery {
        old: b
            .old
            .iter()
            .filter(|o| o.row().seller_tax_code == tax)
            .filter_map(old_invoice)
            .collect(),
        net: lines.iter().map(|l| l.amount - l.discount).sum(),
        gross: inv.total_gross.or(row.gross_amount).unwrap_or(0),
        foreign: !matches!(currency, "" | "VND" | "VNĐ"),
        date: inv.date.clone().unwrap_or_else(|| row.issue_date.clone()),
        series: row.series.clone(),
        number: row.number.clone(),
        seller_name: inv.seller_name.clone(),
        seller_tax_code: tax,
        lines,
        confirmed: b.confirmed,
        show_only: b.show_only,
    };
    Ok(Json(svc.purchase_suggest(actor, &q).await?))
}

#[derive(Deserialize)]
pub struct BookedKey {
    pub seller_tax_code: String,
    pub series: String,
    pub number: String,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct BookedIn {
    pub direction: String,
    #[schema(value_type = Vec<Object>)]
    pub keys: Vec<BookedKey>,
}

pub(crate) async fn booked(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<BookedIn>,
) -> ApiResult<Json<Vec<String>>> {
    if b.keys.len() > 5000 {
        return Err(AppError::bad_request("einv_too_many", "Tối đa 5000 hóa đơn mỗi lần.").into());
    }
    let dir = if b.direction == "sold" {
        "sold"
    } else {
        "purchase"
    };
    let keys: Vec<(String, String, String)> = b
        .keys
        .into_iter()
        .map(|k| (k.seller_tax_code, k.series, k.number))
        .collect();
    Ok(Json(cx.db.einv_booked(dir, &keys).await?))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct SkipIn {
    pub direction: String,
    #[schema(value_type = Vec<Object>)]
    pub keys: Vec<BookedKey>,
    #[serde(default)]
    pub reason: Option<String>,
}

type DirKeys = (&'static str, Vec<(String, String, String)>);

fn keys_of(direction: &str, keys: Vec<BookedKey>) -> Result<DirKeys, AppError> {
    if keys.len() > 5000 {
        return Err(AppError::bad_request(
            "einv_too_many",
            "Tối đa 5000 hóa đơn mỗi lần.",
        ));
    }
    let dir = if direction == "sold" {
        "sold"
    } else {
        "purchase"
    };
    Ok((
        dir,
        keys.into_iter()
            .map(|k| (k.seller_tax_code, k.series, k.number))
            .collect(),
    ))
}

pub(crate) async fn skipped(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<BookedIn>,
) -> ApiResult<Json<Vec<Option<vab_app::trade::EinvSkip>>>> {
    let (dir, keys) = keys_of(&b.direction, b.keys)?;
    Ok(Json(cx.db.einv_skipped(dir, &keys).await?))
}

pub(crate) async fn set_skip(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<SkipIn>,
) -> ApiResult<Json<crate::OkOut>> {
    let (dir, keys) = keys_of(&b.direction, b.keys)?;
    cx.db
        .einv_set_skip(&cx.session.actor.username, dir, &keys, b.reason.as_deref())
        .await?;
    Ok(Json(crate::OkOut { ok: true }))
}

pub(crate) async fn sync_disabled(axum::Extension(_cx): Cx) -> ApiResult<Json<QueryOut>> {
    Err(AppError::conflict(
        "einv_store_off",
        "Hóa đơn lấy từ Cổng không còn lưu vào dữ liệu kế toán. Dùng VAB Web: Mua hàng, Hóa đơn chờ nhập (tra cứu, lưu và mở dataset).",
    )
    .into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dataset_invoice_keeps_what_the_draft_rules_need() {
        let u = EinvUpsert {
            direction: "purchase".into(),
            source: "gdt".into(),
            portal: "pos".into(),
            seller_tax_code: "0101234567".into(),
            form_no: "6".into(),
            series: "6K26NAA".into(),
            number: "7".into(),
            invoice_status: "4".into(),
            net: Some(100),
            ..Default::default()
        };
        let d = DsInvoice::from(u);
        let r = d.row();
        assert_eq!(
            (
                r.portal.as_str(),
                r.doc_kind.as_str(),
                r.invoice_status.as_str()
            ),
            ("pos", "delivery", "4")
        );
        assert_eq!((r.net_amount, r.has_detail, r.id), (Some(100), false, 0));
        assert!(refuse_draft(&r).is_err());
    }

    #[test]
    fn the_query_pace_follows_the_settings_within_limits() {
        let q: QueryIn = serde_json::from_str(
            r#"{"direction":"purchase","from":"2026-11-01","to":"2026-11-30"}"#,
        )
        .unwrap();
        assert_eq!(
            (q.pace(), q.base.direction.as_str()),
            ((300, 10), "purchase")
        );
        let q: QueryIn = serde_json::from_str(
            r#"{"direction":"sold","from":"a","to":"b","cursor":"x","delay_ms":50,"max_pages":40}"#,
        )
        .unwrap();
        assert_eq!((q.pace(), q.base.cursor.as_deref()), ((250, 10), Some("x")));
        let q: QueryIn = serde_json::from_str(
            r#"{"direction":"sold","from":"a","to":"b","delay_ms":4000,"max_pages":1}"#,
        )
        .unwrap();
        assert_eq!(q.pace(), (4000, 1));
    }

    #[test]
    fn a_dataset_file_row_with_missing_fields_still_reads() {
        let d: DsInvoice = serde_json::from_str(r#"{"seller_tax_code":"0101234567","form_no":"1","series":"C26TAA","number":"12","detail":{"hdhhdvu":[]}}"#).unwrap();
        assert_eq!(
            (d.row().direction.as_str(), d.row().doc_kind.as_str()),
            ("purchase", "vat")
        );
        assert!(d.row().has_detail);
    }
}
