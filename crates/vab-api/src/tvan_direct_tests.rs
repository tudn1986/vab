use crate::tvan_captcha_tests::{Env, PDF, Q, SHOWN, inv, page, pdf};
use crate::{gdt::b64, tvan_known::KNOWN};
use axum::extract::{Form, Path, Query};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{Value, json};

const GUID: &str = "0b1e6a52-0000-4a00-8000-000000000012";

async fn erp(Path((code, what)): Path<(String, String)>) -> Response {
    match (code.as_str(), what.as_str()) {
        ("K1", "header-info") => {
            Json(json!({ "referenceNumber": "K1", "invoiceNo": "00000012" })).into_response()
        }
        ("K1", "pdf") => pdf(),
        ("K9", "header-info") => Json(json!({ "invoiceNo": 13 })).into_response(),
        _ => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "errorCode": 400, "errors": "Không tìm thấy hóa đơn" })),
        )
            .into_response(),
    }
}

fn bkav_form(more: &str) -> Response {
    page(format!("<form action='./TCHD'><input type=\"hidden\" name=\"__VIEWSTATE\" value=\"v+1\"/><input name=\"ctl00$bodySearch$lookupBase$txtInvoiceCode\" type=\"text\"/>
        <input type=\"submit\" name=\"ctl00$bodySearch$lookupBase$Button1\" value=\"Tra cứu\"/></form>{more}"))
}

pub(crate) fn fakes() -> Router {
    let mut r = Router::new();
    for h in [
        "tracuu.myinvoice.vn/erp",
        "tracuu.vietinvoice.vn/erp",
        "tracuu.vininvoice.vn/erp",
        "tracuu.kaike.vn/erp",
        "tracuu.homecasta.vn/api",
    ] {
        r = r.route(
            &format!("/{h}/rest/s1/iam-entry/invoices/{{code}}/{{what}}"),
            get(erp),
        );
    }
    r.route("/invoice.sapo.vn/api/invoices/look_up", post(|Json(b): Json<Value>| async move {
        match b["invoice"]["reference_code"].as_str().unwrap() {
            "K1" => Json(json!({ "invoice": { "invoice_no": 12, "base64": b64(PDF) } })).into_response(),
            _ => (StatusCode::NOT_FOUND, Json(json!({ "errors": [{ "code": "not_found" }] }))).into_response(),
        }
    }))
    .route("/api.einvoice.kiotviet.vn/api/einvoice/v2/search", post(|Json(b): Json<Value>| async move {
        match b["signature"].as_str().unwrap() {
            "K1" => Json(json!({ "status": "success", "data": { "pdfFile": { "content": b64(PDF) }, "pdfXmlZip": { "content": "" } } })).into_response(),
            "CHAN" => StatusCode::TOO_MANY_REQUESTS.into_response(),
            _ => (StatusCode::NOT_FOUND, Json(json!({ "code": 404, "data": null }))).into_response(),
        }
    }))
    .route("/tracuu.cloudinvoice.vn/Home/ajxPreview/", post(|Form(f): Form<Q>| async move {
        Json(match f["invoiceCode"].as_str() { "K1" | "CHUA" => json!({ "InvType": false, "str": SHOWN }), "K9" => json!({ "str": SHOWN.replace("12", "13") }), _ => json!("-1") })
    }))
    .route("/tracuu.cloudinvoice.vn/Home/DownloadPDF/{code}", get(|Path(c): Path<String>| async move {
        if c == "K1" { pdf() } else { page("<script>alert('Dữ liệu đang được cập nhật')</script>".into()) }
    }))
    .route("/tchd.ehoadon.vn/TCHD", get(|| async { bkav_form("") }).post(|Form(f): Form<Q>| async move {
        assert_eq!((f["__VIEWSTATE"].as_str(), f["ctl00$bodySearch$lookupBase$Button1"].as_str()), ("v+1", "Tra cứu"));
        bkav_form(&match f["ctl00$bodySearch$lookupBase$txtInvoiceCode"].as_str() {
            "K1" => format!("<script>$(function() {{ ViewInvoice('{GUID}'); }});</script>"),
            "CHAN" => "<div class=\"g-recaptcha center\" style=\"\"></div>".to_owned(),
            _ => "<div class=\"g-recaptcha center\" style=\"display: none\"></div><script>bkav_alert_error('Mã tra cứu Hóa đơn không đúng')</script>".to_owned(),
        })
    }))
    .route("/tchd.ehoadon.vn/Lookup", get(|Query(q): Query<Q>| async move {
        assert_eq!(q["InvoiceGUID"], GUID);
        page("<a id=\"LinkDownXML\" href=\"javascript:__doPostBack(&#39;LinkDownXML&#39;,&#39;&#39;)\">XML</a><a id=\"LinkDownPDF\" href=\"/DownloadFile?FilePath=a%2F1.pdf\">PDF</a>".into())
    }))
    .route("/tchd.ehoadon.vn/DownloadFile", get(|Query(q): Query<Q>| async move { assert_eq!(q["FilePath"], "a/1.pdf"); pdf() }))
    .route("/tracuu.wininvoice.vn/", get(|| async { page("<form action='/khac'></form><form class='login-form' action=\"/bill\" method=post><input name=private_code><input name=cmpn_key><input type=\"text\" hidden=\"\" value=\"submit\" name=\"action\"><input type=\"hidden\" name=\"phtcsrf\" value=\"c1\"></form>".into()) }))
    .route("/tracuu.wininvoice.vn/bill", post(|Form(f): Form<Q>| async move {
        assert_eq!((f["phtcsrf"].as_str(), f["cmpn_key"].as_str(), f["action"].as_str()), ("c1", "0202020202", "submit"));
        page(match f["private_code"].as_str() {
            "K1" => "<a href='/bill/print/12'>In</a><a href='https://ke-xau.example/1.pdf'>x</a><a href='/bill/pdf/12'>Tải PDF</a>".into(),
            "LA2" => "<p>Trang mới</p>".into(),
            _ => "<b>ERROR: </b> Không tìm thấy hóa đơn".to_owned(),
        })
    }))
    .route("/tracuu.wininvoice.vn/bill/pdf/12", get(|| async { pdf() }))
}

const DIRECT: [&str; 10] = [
    "0108971656",
    "0106870211",
    "0109282176",
    "0101659906",
    "0201802839",
    "0103243195",
    "0104359717",
    "0105958921",
    "0101360697",
    "0312303803",
];

#[tokio::test]
async fn a_lookup_code_alone_opens_the_original() {
    let e = Env::new("thang").await;
    for tax in DIRECT {
        let v = inv(tax, "K1");
        let (_, i) = e.raw("/gdt/tvan/info", json!({ "invoice": v })).await;
        assert_eq!(
            (&i["pdf"], &i["captcha"]),
            (&json!(true), &json!(false)),
            "{tax}"
        );
        assert_eq!(
            e.raw("/gdt/tvan/pdf", json!({ "invoice": v })).await,
            (200, json!(String::from_utf8_lossy(PDF))),
            "{tax}"
        );
        let (_, r) = e
            .raw("/gdt/tvan/pdf", json!({ "invoice": inv(tax, "LA") }))
            .await;
        assert_eq!(r["code"], "tvan_not_found", "{tax}");
    }
    for (tax, code, want) in [
        ("0108971656", "K9", "tvan_mismatch"),
        ("0105958921", "K9", "tvan_mismatch"),
        ("0105958921", "CHUA", "tvan_unavailable"),
        ("0101360697", "CHAN", "tvan_unavailable"),
        ("0104359717", "CHAN", "tvan_unavailable"),
        ("0312303803", "LA2", "tvan_changed"),
    ] {
        let (_, r) = e
            .raw("/gdt/tvan/pdf", json!({ "invoice": inv(tax, code) }))
            .await;
        assert_eq!(r["code"], want, "{tax} {code}");
    }
    for (tax, all, no_seller, no_series, no_number) in [
        ("0108971656", "number", "number", "number", ""),
        ("0103243195", "number", "number", "number", ""),
        ("0101360697", "", "", "", ""),
        (
            "0105958921",
            "seller,series,number",
            "series,number",
            "seller,number",
            "seller,series",
        ),
    ] {
        assert_eq!(
            e.matched(json!({ "invoice": inv(tax, "K1") })).await,
            (200, Some(all.into())),
            "{tax}"
        );
        for (field, want) in [
            ("seller_tax_code", no_seller),
            ("series", no_series),
            ("number", no_number),
        ] {
            let mut v = inv(tax, "K1");
            v[field] = json!("");
            assert_eq!(
                e.matched(json!({ "invoice": v })).await,
                (200, Some(want.into())),
                "{tax} {field}"
            );
        }
    }
    for (tax, field, other) in [
        ("0105958921", "series", "C26TBB"),
        ("0105958921", "seller_tax_code", "0303030303"),
        ("0108971656", "number", "13"),
    ] {
        let mut v = inv(tax, "K1");
        v[field] = json!(other);
        assert_eq!(
            e.matched(json!({ "invoice": v })).await,
            (409, None),
            "{tax} {field}"
        );
    }
}

#[tokio::test]
async fn a_code_typed_by_hand_is_used_only_when_the_invoice_has_none() {
    let e = Env::new("tay").await;
    let mut v = inv("0101360697", "");
    v["detail"]["cttkhac"] = json!([{ "ttruong": "Số đơn hàng", "dlieu": "DH-2026-01" }, { "ttruong": "Ghi chú", "dlieu": "x" }]);
    v["detail"]["hdhhdvu"] = json!([{ "ttkhac": [{ "ttruong": "Lô", "dlieu": "LO-0001" }] }]);
    let (_, i) = e.raw("/gdt/tvan/info", json!({ "invoice": v })).await;
    assert_eq!(
        (&i["lookup_code"], &i["others"]),
        (&json!(""), &json!([["Số đơn hàng", "DH-2026-01"]]))
    );
    assert_eq!(
        e.raw(
            "/gdt/tvan/pdf",
            json!({ "invoice": v, "lookup_code": " K1 " })
        )
        .await
        .0,
        200
    );
    assert_eq!(
        e.raw(
            "/gdt/tvan/pdf",
            json!({ "invoice": v, "lookup_code": "a\nb" })
        )
        .await
        .1["code"],
        "tvan_bad_code"
    );
    assert_eq!(
        e.raw(
            "/gdt/tvan/pdf",
            json!({ "invoice": inv("0101360697", "LA"), "lookup_code": "K1" })
        )
        .await
        .1["code"],
        "tvan_not_found"
    );
    let again =
        json!({ "invoice": inv("0101360697", "LA"), "lookup_code": "K1", "replace_code": true });
    assert_eq!(e.raw("/gdt/tvan/pdf", again).await.0, 200);
    let mut w = inv("0305795054", "");
    w["detail"]["cttkhac"] = json!([]);
    let c = e
        .raw(
            "/gdt/tvan/captcha",
            json!({ "invoice": w, "lookup_code": "K1" }),
        )
        .await
        .1;
    let b = json!({ "invoice": w, "lookup_code": "K1", "captcha": { "id": c["id"], "answer": "AB12" } });
    assert_eq!(e.raw("/gdt/tvan/pdf", b).await.0, 200);
}

#[tokio::test]
async fn a_link_only_provider_gets_its_page_and_what_the_page_asks_for() {
    let e = Env::new("trang").await;
    let page = async |v: Value| {
        let (_, i) = e.raw("/gdt/tvan/info", json!({ "invoice": v })).await;
        (
            i["page"].as_str().unwrap().to_owned(),
            i["pdf"].as_bool().unwrap(),
            i["need"].as_str().unwrap().to_owned(),
        )
    };
    let (p, pdf, need) = page(inv("0104128565", "A&B")).await;
    assert_eq!(
        (p.as_str(), pdf),
        (
            "https://tracuuhoadon.fpt.com.vn/search.html?mst=0202020202&sec=A%26B",
            false
        )
    );
    assert!(need.contains("Google"));
    let mut v = inv("0100100079", "K1");
    v["seller_tax_code"] = json!("0100100417-012");
    assert_eq!(page(v).await.0, "https://cskh.npc.com.vn/");
    let mut v = inv("0100684378", "K1");
    v["detail"]["cttkhac"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "ttruong": "PortalLink", "dlieu": "https://hoadon.petrolimex.com.vn/" }));
    assert_eq!(
        page(v).await.0,
        "https://hoadon.petrolimex.com.vn/SearchInvoicebycode/Index"
    );
    let mut v = inv("0100684378", "K1");
    v["detail"]["cttkhac"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "ttruong": "PortalLink", "dlieu": "javascript:alert(1)" }));
    assert_eq!(
        e.raw("/gdt/tvan/info", json!({ "invoice": v })).await.1["link"],
        ""
    );
}

#[test]
fn the_directory_has_one_row_per_tax_code_and_fixed_addresses() {
    for (n, k) in KNOWN.iter().enumerate() {
        assert!(
            (k.tax.len() == 10 && k.tax.bytes().all(|b| b.is_ascii_digit())
                || k.name == "Petrolimex")
                && !k.name.is_empty(),
            "{}",
            k.tax
        );
        assert!(KNOWN[..n].iter().all(|x| x.tax != k.tax), "{} lặp", k.tax);
        assert_eq!(
            k.page.is_empty() && k.how.is_none(),
            k.need.is_empty(),
            "{}",
            k.tax
        );
        if !k.page.is_empty() {
            let u = reqwest::Url::parse(k.page).unwrap();
            assert!(
                u.scheme() == "https" || k.need.contains("(http)"),
                "{}",
                k.page
            );
        }
    }
    assert_eq!(KNOWN[0].tax, "0101243150");
}
