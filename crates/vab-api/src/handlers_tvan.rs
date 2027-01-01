use crate::gdt::{self, Locator};
use crate::gdt_rules::buyer_mismatch;
use crate::handlers_gdt_ds::{DsInvoice, company_tax};
use crate::tvan::{self, Doc, TvanInfo, need_xml};
use crate::tvan_captcha::Challenge;
use crate::{ApiError, ApiJson, ApiResult, Ctx};
use axum::Json;
use axum::http::{HeaderName, header};
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use vab_app::AppError;

type Cx = axum::Extension<Ctx>;

const MATCH: &str = "x-vab-match";

#[derive(Deserialize, utoipa::ToSchema)]
pub struct TvanIn {
    pub invoice: DsInvoice,
    #[serde(default)]
    #[schema(value_type = Option<Object>)]
    pub captcha: Option<Typed>,
    #[serde(default)]
    pub lookup_code: Option<String>,
    #[serde(default)]
    pub replace_code: bool,
    #[serde(default)]
    pub read_xml: bool,
}

#[derive(Deserialize)]
pub struct Typed {
    pub id: String,
    pub answer: String,
}

#[derive(Serialize)]
pub struct InfoOut {
    #[serde(flatten)]
    info: TvanInfo,
    #[serde(skip_serializing_if = "Option::is_none")]
    xml: Option<String>,
}

fn doc(d: &DsInvoice) -> Doc<'_> {
    Doc {
        seller_tax_code: d.seller_tax_code.trim(),
        series: d.series.trim(),
        number: d.number.trim(),
        detail: d.detail.as_ref(),
        xml: d.xml.as_deref().filter(|x| !x.trim().is_empty()),
        pos: d.portal == "pos",
    }
}

fn note(i: &TvanInfo, step: &str, reason: &str) {
    let provider = if i.name.is_empty() {
        "(chưa biết)"
    } else {
        i.name.as_str()
    };
    tracing::info!(provider, reason, "tvan {step}");
}

fn failed(i: &TvanInfo, step: &str, code: &'static str) {
    if matches!(code, "tvan_changed" | "tvan_unavailable" | "tvan_host") {
        let provider = if i.name.is_empty() {
            "(chưa biết)"
        } else {
            i.name.as_str()
        };
        tracing::warn!(provider, reason = code, "tvan {step}");
    } else {
        note(i, step, code);
    }
}

async fn own(cx: &Ctx, d: &DsInvoice) -> Result<(), AppError> {
    let company = company_tax(cx).await;
    let own = if d.direction == "sold" {
        &d.seller_tax_code
    } else {
        &d.buyer_tax_code
    };
    if buyer_mismatch(own, &company) {
        return Err(AppError::conflict(
            "gdt_other_company",
            format!(
                "Hóa đơn này của mã số thuế {own}, khác mã số thuế của công ty ({company}), nên VAB không tải bản gốc."
            ),
        ));
    }
    Ok(())
}

async fn read_xml(cx: &Ctx, d: &DsInvoice) -> ApiResult<String> {
    if cx.state.gdt.status(&cx.token).await.is_none() {
        return Err(need_xml().into());
    }
    let at = Locator {
        seller_tax_code: &d.seller_tax_code,
        form_no: &d.form_no,
        series: &d.series,
        number: &d.number,
    };
    let pkg = cx.state.gdt.export_package(&cx.token, &at).await?;
    Ok(String::from_utf8_lossy(&gdt::invoice_xml_of(&pkg)?).into_owned())
}

pub(crate) async fn info(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<TvanIn>,
) -> ApiResult<Json<InfoOut>> {
    let mut d = b.invoice;
    let typed = b.lookup_code.as_deref().map(str::trim).unwrap_or_default();
    let mut i = tvan::info_with(&doc(&d), typed, b.replace_code);
    let mut xml = None;
    if b.read_xml {
        own(&cx, &d).await?;
        if i.why == tvan::NEED_XML {
            match read_xml(&cx, &d).await {
                Ok(x) => {
                    d.xml = Some(x.clone());
                    xml = Some(x);
                    i = tvan::info_with(&doc(&d), typed, b.replace_code);
                }
                Err(e) => note(&i, "đọc XML", e.0.code),
            }
        }
    }
    if !i.why.is_empty() {
        note(&i, "info", i.why);
    }
    Ok(Json(InfoOut { info: i, xml }))
}

async fn ready(
    cx: &Ctx,
    d: &mut DsInvoice,
    code: Option<String>,
    replace: bool,
) -> ApiResult<TvanInfo> {
    own(cx, d).await?;
    let typed = code
        .as_deref()
        .map(str::trim)
        .unwrap_or_default()
        .to_owned();
    let mut i = tvan::info_with(&doc(d), &typed, replace);
    if i.provider.is_some() && i.why == tvan::NEED_XML {
        d.xml = Some(read_xml(cx, d).await?);
        i = tvan::info_with(&doc(d), &typed, replace);
    }
    Ok(i)
}

pub(crate) async fn captcha(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<TvanIn>,
) -> ApiResult<Json<Challenge>> {
    let mut d = b.invoice;
    let i = ready(&cx, &mut d, b.lookup_code, b.replace_code).await?;
    match cx.state.tvan.challenge(&cx.token, &doc(&d), &i).await {
        Ok(c) => Ok(Json(c)),
        Err(e) => {
            failed(&i, "captcha", e.code);
            Err(ApiError(e))
        }
    }
}

pub(crate) async fn pdf(
    axum::Extension(cx): Cx,
    ApiJson(b): ApiJson<TvanIn>,
) -> ApiResult<Response> {
    let mut d = b.invoice;
    let i = ready(&cx, &mut d, b.lookup_code, b.replace_code).await?;
    let out = if i.captcha {
        let typed = b
            .captcha
            .as_ref()
            .map(|c| (c.id.as_str(), c.answer.as_str()));
        cx.state
            .tvan
            .pdf_after(&cx.token, &doc(&d), &i, typed)
            .await
    } else {
        cx.state.tvan.pdf(&doc(&d), &i).await
    };
    let out = match out {
        Ok(p) => p,
        Err(e) => {
            failed(&i, "pdf", e.code);
            return Err(ApiError(e));
        }
    };
    let safe: String = format!(
        "{}_{}_{}",
        d.seller_tax_code.trim(),
        d.series.trim(),
        d.number.trim()
    )
    .chars()
    .map(|c| {
        if c.is_ascii_alphanumeric() || matches!(c, '_' | '-') {
            c
        } else {
            '_'
        }
    })
    .collect();
    Ok((
        [
            (header::CONTENT_TYPE, "application/pdf".to_owned()),
            (
                header::CONTENT_DISPOSITION,
                format!("inline; filename=\"{safe}.pdf\""),
            ),
            (header::CACHE_CONTROL, "no-store".to_owned()),
            (HeaderName::from_static(MATCH), out.matched.header()),
        ],
        out.bytes,
    )
        .into_response())
}
