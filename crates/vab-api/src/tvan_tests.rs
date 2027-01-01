use crate::{AppState, gdt::Gdt, router, tvan::Tvan};
use axum::Router;
use axum::extract::{Form, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Json, body::Bytes};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

const MST: &str = "0101234567";
type Log = Arc<Mutex<Vec<String>>>;
type Q = HashMap<String, String>;

const PDF: &[u8] = b"%PDF-1.4 ban goc";

fn pdf() -> Response {
    ([(header::CONTENT_TYPE, "application/pdf")], PDF).into_response()
}

fn misa_xml(seller: &str, series: &str, number: &str) -> String {
    let tag = |t: &str, v: &str| {
        if v.is_empty() {
            String::new()
        } else {
            format!("<{t}>{v}</{t}>")
        }
    };
    let seller = if seller.is_empty() {
        String::new()
    } else {
        format!("<NDHDon><NBan><MST>{seller}</MST></NBan></NDHDon>")
    };
    format!(
        "<HDon><DLHDon><TTChung>{}{}</TTChung>{seller}</DLHDon></HDon>",
        tag("KHHDon", series),
        tag("SHDon", number)
    )
}

async fn misa_find(State(l): State<Log>, h: HeaderMap, Form(f): Form<Q>) -> Json<Value> {
    l.lock().unwrap().push(format!(
        "misa {} {}",
        f["transactionID"],
        h["origin"].to_str().unwrap()
    ));
    let ok = |x: String| json!({ "success": true, "data": x, "customData": "1_73XNGR" });
    Json(match f["transactionID"].as_str() {
        "TOT+1" => ok(misa_xml("0202020202", "C26TAA", "12")),
        "VIETKHAC" => ok(misa_xml("0202020202", "c26taa", "0012")),
        "KHACHD" => ok(misa_xml("0202020202", "C26TAA", "99")),
        "KHACKY" => ok(misa_xml("0202020202", "C26TBB", "12")),
        "KHACBAN" => ok(misa_xml("0303030303", "C26TAA", "12")),
        "CHINHANH" => ok(misa_xml("0202020202-001", "C26TAA", "12")),
        "THIEUBAN" => ok(misa_xml("", "C26TAA", "12")),
        "THIEUSO" => ok(misa_xml("0202020202", "C26TAA", "")),
        "TRONG" => ok(misa_xml("", "", "")),
        "KHONGDL" => json!({ "success": true, "data": null, "customData": "1_73XNGR" }),
        "RANGOAI" => json!({ "success": true, "data": null, "customData": "ra-ngoai" }),
        "HTML" => json!({ "success": true, "data": null, "customData": "tra-html" }),
        "DOI" => json!({ "success": true, "data": null, "customData": 1 }),
        _ => {
            json!({ "success": false, "errorCode": "INVOICENOTEXIST", "data": null, "customData": 1 })
        }
    })
}

async fn misa_file(State(l): State<Log>, Query(q): Query<Q>) -> Response {
    l.lock()
        .unwrap()
        .push(format!("tai {} {} {}", q["Type"], q["ext"], q["Code"]));
    match q["ext"].as_str() {
        "ra-ngoai" => Redirect::temporary("https://ke-xau.example/lay.pdf").into_response(),
        "tra-html" => ([(header::CONTENT_TYPE, "text/html")], "<html>Lỗi</html>").into_response(),
        _ => Redirect::temporary("https://download.meinvoice.vn/tep?x=1").into_response(),
    }
}

async fn eh_find(h: HeaderMap, b: Bytes) -> Response {
    if !h
        .get("cookie")
        .is_some_and(|c| c.to_str().unwrap().contains("ASP.NET_SessionId=p1"))
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    let v: Value = serde_json::from_slice(&b).unwrap();
    let d = if v["mahoadon"] == "EH1" {
        "<table><tr><th>Số Seri</th><th>Số hóa đơn</th><th>TT</th></tr><tr><td>C26TAA</td><td>12<span id='lblData' style='x'>55</span></td><td><b id='lblStt'>3</b></td></tr></table>".replace("12<span", "<span hidden></span>12</td><td hidden><span").replace("<th>TT", "<th hidden>D</th><th>TT")
    } else {
        String::new()
    };
    Json(json!({ "d": d })).into_response()
}

fn portal_xml(code: &str) -> String {
    let more = if code.is_empty() {
        String::new()
    } else {
        format!(
            "<TTKhac><TTin><TTruong>Mã tra cứu</TTruong><KDLieu>string</KDLieu><DLieu>{code}</DLieu></TTin></TTKhac>"
        )
    };
    format!(
        "<HDon><DLHDon><TTChung><KHHDon>C26TAA</KHHDon><SHDon>12</SHDon>{more}</TTChung></DLHDon></HDon>"
    )
}

fn portal(log: Log) -> Router {
    Router::new()
        .route("/api/captcha", get(|| async { Json(json!({ "key": "khoa-1", "content": "<svg xmlns=\"http://www.w3.org/2000/svg\"/>" })) }))
        .route("/api/security-taxpayer/authenticate", post(|| async { Json(json!({ "token": "phien-1" })) }))
        .route(
            "/api/query/invoices/export-xml",
            get(|State(l): State<Log>, Query(q): Query<Q>| async move {
                l.lock().unwrap().push(format!("gdt xml {}", q["shdon"]));
                let xml = |code: &str| ([(header::CONTENT_TYPE, "application/xml")], portal_xml(code)).into_response();
                match q["shdon"].as_str() {
                    "12" => xml("TOT+1"),
                    "13" => xml(""),
                    _ => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
                }
            }),
        )
        .with_state(log)
}

const FORM_HTML: &str = "<form><input type=\"hidden\" name=\"__VIEWSTATE\" value=\"vs/1+2=\" /><input type='hidden' name='__EVENTTARGET' value=''/></form>";

async fn acman(State(l): State<Log>, Form(f): Form<Q>) -> Response {
    let g = |k: &str| f.get(k).cloned().unwrap_or_default();
    l.lock()
        .unwrap()
        .push(format!("acman {} {}", g("__EVENTTARGET"), g("__VIEWSTATE")));
    if g("__EVENTTARGET") == "ctl00$PageContent$btnTraCuu" {
        assert_eq!(g("ctl00$PageContent$txtMaDonViPhatHanh"), "0202020202");
        let row = if g("ctl00$PageContent$txtMaTraCuuHoaDon") == "AC1" {
            "<tr><td>0202020202</td><td>C26TAA</td><td>0000012</td><td><a href=\"javascript:__doPostBack(&#39;g$1$btnDownloadPDF&#39;,&#39;&#39;)\">PDF</a></td></tr>"
        } else {
            ""
        };
        return (
            [(header::CONTENT_TYPE, "text/html")],
            format!("{}<table>{row}</table>", FORM_HTML.replace("vs/1", "vs/2")),
        )
            .into_response();
    }
    assert_eq!(
        (g("__EVENTTARGET").as_str(), g("__VIEWSTATE").as_str()),
        ("g$1$btnDownloadPDF", "vs/2+2=")
    );
    pdf()
}

async fn serve(app: Router) -> String {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    url
}

struct Env {
    root: std::path::PathBuf,
    log: Log,
    vab: String,
    token: String,
    http: reqwest::Client,
}

impl Env {
    async fn raw(&self, path: &str, token: &str, b: Value) -> reqwest::Response {
        self.http
            .post(format!("{}/api/v1{path}", self.vab))
            .bearer_auth(token)
            .json(&b)
            .send()
            .await
            .unwrap()
    }
    async fn call(&self, inv: Value) -> (u16, String, String) {
        let name = format!(
            "{}_{}_{}",
            inv["seller_tax_code"].as_str().unwrap(),
            inv["series"].as_str().unwrap(),
            inv["number"].as_str().unwrap()
        );
        let r = self
            .raw("/gdt/tvan/pdf", &self.token, json!({ "invoice": inv }))
            .await;
        let s = r.status().as_u16();
        if s == 200 {
            assert_eq!(r.headers()["content-type"], "application/pdf");
            assert_eq!(
                r.headers()["content-disposition"],
                format!("inline; filename=\"{name}.pdf\"")
            );
            assert_eq!(r.headers()["cache-control"], "no-store");
            let matched = r.headers()["x-vab-match"].to_str().unwrap().to_owned();
            assert_eq!(&r.bytes().await.unwrap()[..], PDF);
            return (s, String::new(), matched);
        }
        assert!(
            r.headers().get("x-vab-match").is_none(),
            "tệp lệch hoặc lỗi thì không có đầu mục"
        );
        let v: Value = r.json().await.unwrap();
        (s, v["code"].as_str().unwrap().to_owned(), String::new())
    }
    async fn pdf(&self, inv: Value) -> (u16, String) {
        let (s, code, _) = self.call(inv).await;
        (s, code)
    }
    async fn matched(&self, inv: Value) -> String {
        let (s, code, matched) = self.call(inv).await;
        assert_eq!((s, code.as_str()), (200, ""));
        matched
    }
    async fn info(&self, inv: Value, read_xml: bool) -> Value {
        let r = self
            .raw(
                "/gdt/tvan/info",
                &self.token,
                json!({ "invoice": inv, "read_xml": read_xml }),
            )
            .await;
        assert_eq!(r.status(), 200);
        r.json().await.unwrap()
    }
    fn xml_calls(&self) -> Vec<String> {
        self.log
            .lock()
            .unwrap()
            .iter()
            .filter(|l| l.starts_with("gdt xml"))
            .cloned()
            .collect()
    }
}

async fn env(name: &str) -> Env {
    let root = std::env::temp_dir().join(format!("vab-tvan-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("data")).unwrap();
    let log: Log = Arc::default();
    let base = serve(
        Router::new()
            .route(
                "/www.meinvoice.vn/tra-cuu/GetInvoiceDataByTransactionID",
                post(misa_find),
            )
            .route(
                "/www.meinvoice.vn/tra-cuu/tra-cuu/DownloadHandler.ashx",
                get(misa_file),
            )
            .route("/download.meinvoice.vn/tep", get(|| async { pdf() }))
            .route(
                "/ehoadondientu.com/Tracuu.aspx",
                get(|| async {
                    (
                        [(header::SET_COOKIE, "ASP.NET_SessionId=p1; path=/; HttpOnly")],
                        "<html></html>",
                    )
                }),
            )
            .route("/ehoadondientu.com/Tracuu.aspx/tracuu", post(eh_find))
            .route(
                "/ehoadondientu.com/Account/GenerateFile.aspx",
                get(|Query(q): Query<Q>| async move {
                    match (q["r"].as_str(), q["type"].as_str()) {
                        ("ct_55_3" | "ct_20261110000001_1234567890", "pdf") => pdf(),
                        _ => StatusCode::NOT_FOUND.into_response(),
                    }
                }),
            )
            .route(
                "/hoadondientu.acman.vn/tra-cuu/hoa-don.html",
                get(|| async { FORM_HTML }).post(acman),
            )
            .with_state(log.clone()),
    )
    .await;
    let mut st = Arc::into_inner(AppState::new_with_secrets(
        &root.join("data"),
        &root.join("secrets"),
    ))
    .unwrap();
    st.tvan = Tvan::at(&base);
    st.gdt = Gdt::at(&serve(portal(log.clone())).await);
    let vab = serve(router(Arc::new(st))).await;
    let mut e = Env {
        root,
        log,
        vab,
        token: String::new(),
        http: reqwest::Client::builder().no_proxy().build().unwrap(),
    };
    let r = e
        .raw("/setup/data-files", "", json!({ "code": "acme", "company_name": "Công ty ACME", "tax_code": MST, "address": "Hà Nội",
            "books_start_date": "2026-01-01", "foreign_enabled": false, "admin_username": "admin", "admin_password": "matkhau-123" }))
        .await;
    assert_eq!(r.status(), 200);
    let v: Value = e
        .raw(
            "/auth/login",
            "",
            json!({ "data": "acme", "username": "admin", "password": "matkhau-123" }),
        )
        .await
        .json()
        .await
        .unwrap();
    e.token = v["token"].as_str().unwrap().to_owned();
    e
}

fn inv(tvan: &str, code: &str) -> Value {
    let mut v = json!({ "direction": "purchase", "source": "gdt", "portal": "standard", "seller_tax_code": "0202020202",
        "buyer_tax_code": MST, "form_no": "1", "series": "C26TAA", "number": "12",
        "detail": { "msttcgp": tvan, "cttkhac": [{ "ttruong": "Mã tra cứu", "dlieu": code }] } });
    if code.is_empty() {
        v["detail"]["cttkhac"] = json!([]);
    }
    v
}

#[tokio::test]
async fn the_original_pdf_comes_from_each_provider() {
    let e = env("ok").await;
    assert_eq!(
        e.matched(inv("0101243150", "TOT+1")).await,
        "seller,series,number"
    );
    assert_eq!(
        *e.log.lock().unwrap(),
        [
            "misa TOT+1 https://www.meinvoice.vn",
            "tai pdf 1_73XNGR TOT+1"
        ]
    );
    assert_eq!(e.matched(inv("0314743623", "EH1")).await, "series,number");
    assert_eq!(
        e.matched(inv("0104908371", "AC1")).await,
        "seller,series,number"
    );
    let l = e.log.lock().unwrap().split_off(2);
    assert_eq!(
        l,
        [
            "acman ctl00$PageContent$btnTraCuu vs/1+2=",
            "acman g$1$btnDownloadPDF vs/2+2="
        ]
    );

    let mut v = inv("0314743623", "");
    assert_eq!(e.pdf(v.clone()).await, (409, "tvan_no_code".into()));
    v["xml"] = json!("<HDon><DLHDon Id=\"202611100000011234567890\"></DLHDon></HDon>");
    assert_eq!(e.matched(v).await, "");
    let _ = std::fs::remove_dir_all(&e.root);
}

#[tokio::test]
async fn it_stops_on_a_wrong_invoice_a_foreign_address_or_an_unknown_answer() {
    let e = env("loi").await;
    for (tax, code, want) in [
        ("0101243150", "KHONGCO", "tvan_not_found"),
        ("0101243150", "KHACHD", "tvan_mismatch"),
        ("0101243150", "KHACKY", "tvan_mismatch"),
        ("0101243150", "KHACBAN", "tvan_mismatch"),
        ("0101243150", "CHINHANH", "tvan_mismatch"),
        ("0101243150", "RANGOAI", "tvan_host"),
        ("0101243150", "HTML", "tvan_changed"),
        ("0101243150", "DOI", "tvan_changed"),
        ("0101243150", "", "tvan_no_code"),
        ("0314743623", "KHONGCO", "tvan_not_found"),
        ("0104908371", "KHONGCO", "tvan_not_found"),
        ("0100109106", "V1", "tvan_captcha_needed"),
        ("0106026495", "M1", "tvan_unsupported"),
        ("0999999999", "X", "tvan_unsupported"),
    ] {
        assert_eq!(
            e.pdf(inv(tax, code)).await,
            (409, want.into()),
            "{tax} {code}"
        );
    }
    for (tax, code, field, other) in [
        ("0314743623", "EH1", "series", "C26TBB"),
        ("0314743623", "EH1", "number", "13"),
        ("0104908371", "AC1", "series", "C26TBB"),
        ("0104908371", "AC1", "number", "13"),
    ] {
        let mut v = inv(tax, code);
        v[field] = json!(other);
        assert_eq!(
            e.pdf(v).await,
            (409, "tvan_mismatch".into()),
            "{tax} {field}"
        );
    }
    let mut v = inv("0101243150", "TOT+1");
    v["seller_tax_code"] = json!("0202020202-001");
    assert_eq!(e.pdf(v).await, (409, "tvan_mismatch".into()));
    let before = e.log.lock().unwrap().len();
    let mut v = inv("0101243150", "TOT+1");
    v["buyer_tax_code"] = json!("0303030303");
    assert_eq!(e.pdf(v).await, (409, "gdt_other_company".into()));
    let mut w = inv("0101243150", "TOT+1");
    w["buyer_tax_code"] = json!("0303030303");
    let r = e
        .raw("/gdt/tvan/captcha", &e.token, json!({ "invoice": w }))
        .await;
    assert_eq!(
        (
            r.status().as_u16(),
            r.json::<Value>().await.unwrap()["code"].as_str()
        ),
        (409, Some("gdt_other_company"))
    );
    let v = e.info(inv("0106026495-001", "M1"), false).await;
    assert_eq!(
        v,
        json!({ "name": "M-Invoice", "tax_code": "0106026495-001", "pdf": false, "captcha": false, "lookup_code": "M1",
        "page": "https://tracuuhoadon.minvoice.com.vn/", "need": "Mã số thuế người bán và số bảo mật; trang tự xác nhận qua Google.", "link": "", "others": [],
        "why": "google" })
    );
    assert_eq!(e.log.lock().unwrap().len(), before);
    assert_eq!(
        e.raw(
            "/gdt/tvan/pdf",
            "",
            json!({ "invoice": inv("0101243150", "TOT+1") })
        )
        .await
        .status(),
        401
    );
    let _ = std::fs::remove_dir_all(&e.root);
}

#[tokio::test]
async fn a_missing_field_is_only_not_matched_and_the_file_is_still_shown() {
    let e = env("thieu").await;
    assert_eq!(
        e.matched(inv("0101243150", "VIETKHAC")).await,
        "seller,series,number"
    );
    assert_eq!(
        e.matched(inv("0101243150", "THIEUBAN")).await,
        "series,number"
    );
    assert_eq!(
        e.matched(inv("0101243150", "THIEUSO")).await,
        "seller,series"
    );
    assert_eq!(e.matched(inv("0101243150", "TRONG")).await, "");
    assert_eq!(e.matched(inv("0101243150", "KHONGDL")).await, "");
    for (field, want) in [
        ("seller_tax_code", "series,number"),
        ("series", "seller,number"),
        ("number", "seller,series"),
    ] {
        let mut v = inv("0101243150", "TOT+1");
        v[field] = json!("");
        assert_eq!(e.matched(v).await, want, "{field}");
    }
    let mut v = inv("0101243150", "KHACHD");
    v["seller_tax_code"] = json!("");
    assert_eq!(e.pdf(v).await, (409, "tvan_mismatch".into()));
    let mut w = inv("0101243150", "TOT+1");
    w["number"] = json!("");
    assert_eq!(
        e.raw("/gdt/tvan/captcha", &e.token, json!({ "invoice": w }))
            .await
            .status(),
        200
    );
    let _ = std::fs::remove_dir_all(&e.root);
}

#[tokio::test]
async fn the_portal_xml_is_read_for_a_missing_code_only_when_asked_and_logged_in() {
    let e = env("xml").await;
    let numbered = |tax: &str, n: &str| {
        let mut v = inv(tax, "");
        v["number"] = json!(n);
        v
    };
    let i = e.info(numbered("0101243150", "12"), true).await;
    assert_eq!(
        (&i["why"], i.get("xml"), &i["name"]),
        (&json!("need_xml"), None, &json!("MISA meInvoice"))
    );
    assert_eq!(
        e.pdf(numbered("0101243150", "12")).await,
        (409, "tvan_no_code".into())
    );
    assert!(e.xml_calls().is_empty());

    assert_eq!(
        e.raw("/gdt/captcha", &e.token, json!({})).await.status(),
        200
    );
    let r = e
        .raw(
            "/gdt/login",
            &e.token,
            json!({ "username": MST, "password": "mat-khau-cong", "captcha": "abcd" }),
        )
        .await;
    assert_eq!(r.status(), 200);

    assert_eq!(
        e.info(numbered("0101243150", "12"), false).await["why"],
        "need_xml"
    );
    assert!(e.xml_calls().is_empty());

    let i = e.info(numbered("0101243150", "12"), true).await;
    assert_eq!(
        (&i["why"], &i["lookup_code"]),
        (&json!(""), &json!("TOT+1"))
    );
    let xml = i["xml"].as_str().unwrap().to_owned();
    assert!(xml.contains("<DLieu>TOT+1</DLieu>"));
    assert_eq!(e.xml_calls(), ["gdt xml 12"]);
    let mut v = numbered("0101243150", "12");
    v["xml"] = json!(xml);
    let i = e.info(v.clone(), true).await;
    assert_eq!((&i["why"], i.get("xml")), (&json!(""), None));
    assert_eq!(e.matched(v).await, "seller,series,number");
    assert_eq!(e.xml_calls().len(), 1);
    assert_eq!(
        e.matched(numbered("0101243150", "12")).await,
        "seller,series,number"
    );
    assert_eq!(e.xml_calls().len(), 2);

    let i = e.info(numbered("0106026495", "12"), true).await;
    assert_eq!(
        (&i["why"], &i["lookup_code"], i.get("xml").is_some()),
        (&json!("google"), &json!("TOT+1"), true)
    );
    for tax in ["0101243150", "0106026495", "0102182292"] {
        let i = e.info(numbered(tax, "13"), true).await;
        assert_eq!(
            (&i["why"], i.get("xml").is_some()),
            (&json!("no_code"), true),
            "{tax}"
        );
    }
    let n = e.xml_calls().len();
    let mut v = numbered("0101243150", "13");
    v["xml"] = json!(portal_xml(""));
    assert_eq!(
        (
            e.info(v.clone(), true).await["why"].as_str(),
            e.pdf(v).await
        ),
        (Some("no_code"), (409, "tvan_no_code".into()))
    );
    assert_eq!(e.xml_calls().len(), n);

    let i = e.info(numbered("0101243150", "14"), true).await;
    assert_eq!((&i["why"], i.get("xml")), (&json!("need_xml"), None));
    let n = e.xml_calls().len();
    let mut pos = numbered("0101243150", "12");
    pos["portal"] = json!("pos");
    let i = e.info(pos.clone(), true).await;
    assert_eq!((&i["why"], i.get("xml")), (&json!("no_code"), None));
    assert_eq!(e.pdf(pos).await, (409, "tvan_no_code".into()));
    let i = e.info(numbered("0999999999", "12"), true).await;
    assert_eq!(
        (&i["why"], &i["name"], i.get("xml")),
        (&json!("unknown"), &json!(""), None)
    );
    assert_eq!(e.xml_calls().len(), n);
    let mut other = numbered("0101243150", "12");
    other["buyer_tax_code"] = json!("0303030303");
    let r = e
        .raw(
            "/gdt/tvan/info",
            &e.token,
            json!({ "invoice": other, "read_xml": true }),
        )
        .await;
    assert_eq!(
        (
            r.status().as_u16(),
            r.json::<Value>().await.unwrap()["code"].as_str()
        ),
        (409, Some("gdt_other_company"))
    );
    assert_eq!(e.xml_calls().len(), n);
    let _ = std::fs::remove_dir_all(&e.root);
}
