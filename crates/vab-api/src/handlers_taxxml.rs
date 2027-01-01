use crate::handlers_books::{book_opts, ledger_of};
use crate::handlers_core::date_q;
use crate::handlers_taxreturn::{gtgt01_form, pl031a_form, tndn03_form};
use crate::{ApiResult, Ctx};
use axum::Json;
use axum::extract::{Path, Query};
use std::collections::HashMap;
use vab_app::AppError;
use vab_reports::tax_xml as tx;

type Cx = axum::Extension<Ctx>;
type Q = Query<HashMap<String, String>>;

fn year_q(q: &HashMap<String, String>) -> Result<i32, AppError> {
    q.get("year")
        .ok_or_else(|| AppError::bad_request("invalid_input", "Thiếu năm quyết toán."))?
        .parse()
        .map_err(|_| AppError::bad_request("invalid_input", "Năm không hợp lệ."))
}

async fn tndn03_parts(
    cx: &Ctx,
    q: &HashMap<String, String>,
) -> Result<(vab_reports::tndn03::Tndn03Form, tx::Pl031a), AppError> {
    let year = year_q(q)?;
    let inp = cx
        .db
        .cit()
        .cit_return_inputs(&cx.session.actor, year)
        .await?;
    let form = tndn03_form(cx, &inp, q).await?;
    let (from, to) = (tx::form_date(&form.from)?, tx::form_date(&form.to)?);
    let cat = cx.db.rule_catalog().await?;
    let tt58 = cat.regime == "TT58";
    let cat = if tt58 {
        vab_catalog::Catalog::tt133().map_err(AppError::internal)?
    } else {
        cat
    };
    let (b02, tb) = {
        let snap = ledger_of(cx).await?;
        (
            vab_reports::statements::run_statement(&snap, &cat, "B02", from, to).await?,
            vab_reports::books::trial_balance(&snap, from, to, None, book_opts(q)).await?,
        )
    };
    let b02 = if tt58 {
        b02
    } else {
        crate::handlers_core::reviewed(cx, vab_reports::review::PACK, b02).await?
    };
    let pl = pl031a_form(cx, year, &b02, &tb, q).await?;
    Ok((form, pl))
}

pub(crate) async fn tndn03_appendix(
    axum::Extension(cx): Cx,
    Query(q): Q,
) -> ApiResult<Json<tx::Pl031a>> {
    Ok(Json(tndn03_parts(&cx, &q).await?.1))
}

pub(crate) async fn tax_xml(
    axum::Extension(cx): Cx,
    Path(kind): Path<String>,
    Query(q): Q,
) -> Result<axum::response::Response, crate::ApiError> {
    use axum::http::header;
    use axum::response::IntoResponse;
    let c = cx.db.company().await?;
    let times = match q.get("times").map(|s| s.trim()).filter(|s| !s.is_empty()) {
        Some(s) => s.parse::<u32>().map_err(|_| {
            AppError::bad_request("invalid_input", "Lần khai bổ sung không hợp lệ.")
        })?,
        None => 0,
    };
    let payer = tx::Taxpayer {
        tax_code: c.tax_code.clone(),
        name: c.name.clone(),
        address: c.address.clone(),
        signer: q.get("signer").cloned().unwrap_or_default(),
        date: vab_domain::dates::business_today(),
    };
    let (xml, name) = match kind.as_str() {
        "gtgt01" => {
            let (from, to) = (date_q(&q, "from")?, date_q(&q, "to")?);
            let form = gtgt01_form(&cx, from, to, &q).await?;
            (
                tx::gtgt01_xml(&payer, tx::Times(times), &form)?,
                format!("01GTGT-{}", form.from),
            )
        }
        "tndn03" => {
            let (form, pl) = tndn03_parts(&cx, &q).await?;
            (
                tx::tndn03_xml(&payer, tx::Times(times), &form, &pl)?,
                format!("03TNDN-{}", form.year),
            )
        }
        other => {
            return Err(AppError::not_found(&format!("tờ khai {other}")).into());
        }
    };
    Ok((
        [
            (
                header::CONTENT_TYPE,
                "application/xml; charset=utf-8".to_owned(),
            ),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{name}.xml\""),
            ),
        ],
        xml.into_bytes(),
    )
        .into_response())
}
