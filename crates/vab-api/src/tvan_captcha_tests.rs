use crate::{AppState, gdt::b64, router, tvan::Tvan};
use axum::Router;
use axum::extract::{Form, Path, Query, Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{any, get, post};
use axum::{Json, body::Bytes};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

const MST: &str = "0101234567";
pub(crate) const SHOWN: &str = "<p>MST 0202020202</p><p>1C26TAA</p><p>Số: 00000012</p>";
pub(crate) const PDF: &[u8] = b"%PDF-1.4 ban goc";
type Log = Arc<Mutex<Vec<String>>>;
pub(crate) type Q = HashMap<String, String>;

fn png(w: u32) -> Vec<u8> {
    [
        b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".as_slice(),
        &w.to_be_bytes(),
        &(w / 2).to_be_bytes(),
        b"....",
    ]
    .concat()
}
pub(crate) fn pdf() -> Response {
    ([(header::CONTENT_TYPE, "application/pdf")], PDF).into_response()
}
pub(crate) fn page(s: String) -> Response {
    ([(header::CONTENT_TYPE, "text/html; charset=utf-8")], s).into_response()
}
fn opened(s: &str) -> Response {
    (
        [
            (header::CONTENT_TYPE, "text/html"),
            (header::SET_COOKIE, "phien=1; path=/"),
        ],
        s.to_owned(),
    )
        .into_response()
}
fn same_visit(h: &HeaderMap) {
    assert_eq!(h["cookie"], "phien=1");
}

fn fakes(log: Log) -> Router {
    Router::new()
        .route("/{host}/Captcha/Show", get(|h: HeaderMap| async move { same_visit(&h); png(100) }))
        .route("/hoadon.pvoil.vn/Invoice/Search", get(|| async { opened("<form></form>") }).post(|h: HeaderMap, Form(f): Form<Q>| async move {
            same_visit(&h);
            page(match (f["captch"].as_str(), f["key"].as_str()) {
                ("AB12", "K1") => "<a onclick=\"ajxCall4Portal('9','1/001')\">Xem</a>".into(),
                ("AB12", "K9") => "<a onclick=\"ajxCall4Portal('99','1/001')\">Xem</a>".into(),
                ("AB12", _) => "<p>Không có hóa đơn</p>".into(),
                _ => "<script>function ajxCall4Portal(id, p) {}</script><div class=alert>Nhập sai mã capcha !</div>".to_owned(),
            })
        }))
        .route("/hoadon.pvoil.vn/Invoice/InvPreview/", post(|h: HeaderMap, Form(f): Form<Q>| async move {
            assert_eq!(h["x-requested-with"], "XMLHttpRequest");
            Json(json!({ "success": true, "data": if f["invid"] == "9" { SHOWN.to_owned() } else { SHOWN.replace("12", "13") } }))
        }))
        .route("/hoadon.pvoil.vn/Invoice/DownloadPDF", get(|Query(q): Query<Q>| async move { assert_eq!((q["id"].as_str(), q["pattern"].as_str()), ("9", "1/001")); pdf() }))
        .route("/0202020202-tt78.vnpt-invoice.com.vn/", get(|Query(q): Query<Q>| async move {
            if q["strFkey"] == "CHUNG" { return StatusCode::NOT_FOUND.into_response(); }
            opened("<form action='/Account/LogOn'><input name=__RequestVerificationToken value=khac></form><form id=\"Searchform\" action=\"/HomeNoLogin/SearchByFkey\"><input name='__RequestVerificationToken' value='tk1'></form>")
        }))
        .route("/0202020202-tt78.vnpt-invoice.com.vn/HomeNoLogin/SearchByFkey", post(|h: HeaderMap, Form(f): Form<Q>| async move {
            same_visit(&h);
            assert_eq!(f["__RequestVerificationToken"], "tk1");
            page(if f["captch"] == "AB12" { "<script>ajxCall4Portal(\"ck/1\")</script>".into() } else { "<b>Mã xác thực không đúng</b>".to_owned() })
        }))
        .route("/0202020202-tt78.vnpt-invoice.com.vn/HomeNoLogin/ajxPreview/", post(|Form(f): Form<Q>| async move { assert_eq!((f["checkCode"].as_str(), f["fkey"].as_str()), ("ck/1", "K1")); Json(json!({ "str": SHOWN })) }))
        .route("/0202020202-tt78.vnpt-invoice.com.vn/HomeNoLogin/downloadPDF", get(|Query(q): Query<Q>| async move { assert_eq!(q["checkCode"], "ck/1"); pdf() }))
        .route("/portaltool-miennam.vnpt-invoice.com.vn/Portal/Index", get(|| async { opened("<form id=Searchform action='/Portal/Index'><input name=__RequestVerificationToken value=tk2></form>") }).post(|Form(f): Form<Q>| async move {
            assert_eq!((f["__RequestVerificationToken"].as_str(), f["Fkey"].as_str()), ("tk2", "CHUNG"));
            page("<script>function showDetailInv(invID, pattern, comId) {}</script><a onclick=\"showDetailInv(&#39;7&#39;,&#39;1/001&#39;,&#39;55&#39;)\">".into())
        }))
        .route("/portaltool-miennam.vnpt-invoice.com.vn/Share/ajxPreviewv2", post(|Form(f): Form<Q>| async move { assert_eq!((f["idInvoice"].as_str(), f["comId"].as_str()), ("7", "55")); Json(json!({ "result": SHOWN, "checkCode": 321 })) }))
        .route("/portaltool-miennam.vnpt-invoice.com.vn/Share/DownloadPDF", get(|Query(q): Query<Q>| async move { assert_eq!((q["id"].as_str(), q["comid"].as_str()), ("321", "55")); pdf() }))
        .route("/hoadon.petrolimex.com.vn/SearchInvoicebycode/Index", get(|| async { opened("<form id=SearchformByfkey><input name=__RequestVerificationToken value=tk3></form><form id=SearchformByInfor><input name=__RequestVerificationToken value=khac></form>") }).post(|h: HeaderMap, Form(f): Form<Q>| async move {
            same_visit(&h);
            assert_eq!((f["__RequestVerificationToken"].as_str(), f["tab"].as_str()), ("tk3", "content1"));
            page(if f["captch"] == "AB12" { "<a onclick=\"ajxCall4Portal1('c+5')\">Xem</a>".into() } else { "<script>function ajxCall4Portal1(checkCode) {}</script>Mã xác thực không đúng".to_owned() })
        }))
        .route("/hoadon.petrolimex.com.vn/SearchInvoicebycode/ajxPreview/", post(|Form(f): Form<Q>| async move { assert_eq!(f["checkCode"], "c+5"); Json(json!({ "str": SHOWN })) }))
        .route("/hoadon.petrolimex.com.vn/SearchInvoicebycode/Download/", get(|Query(q): Query<Q>| async move { assert_eq!(q["checkCode"], "c+5"); pdf() }))
        .route("/{host}/api/services/hddt/{service}/{what}", post(|Path((_, _, what)): Path<(String, String, String)>, Json(b): Json<Value>| async move {
            let r = match what.as_str() {
                "RefreshCaptcha" => json!({ "status": 0, "key": "k7", "image": format!("data:image/jpeg;base64,{}", b64(&png(100))) }),
                "TraCuu" => {
                    assert_eq!((&b["key"], &b["doanhNghiep_MST"]), (&json!("k7"), &json!("0202020202")));
                    match (b["captcha"].as_str().unwrap(), b["maSoBiMat"].as_str().unwrap()) {
                        ("AB12", "K1") => json!({ "status": 1, "html": "<p></p>", "hoaDon": { "mau_KyHieu": "C26TAA" }, "fileData": { "fileData": b64(b"<x/>") }, "filePdf": { "fileName": "a.pdf", "fileData": b64(PDF) } }),
                        ("AB12", "KHAC") => json!({ "status": 1, "hoaDon": { "mau_KyHieu": "C26TBB" }, "filePdf": { "fileData": b64(PDF) } }),
                        ("AB12", "HONG") => json!({ "status": 1, "hoaDon": {}, "filePdf": null }),
                        ("AB12", _) => json!({ "status": 3, "message": "Không tìm thấy hóa đơn", "hoaDon": null }),
                        _ => json!({ "status": 2, "message": "Mã xác thực không hợp lệ", "hoaDon": null }),
                    }
                }
                _ => unreachable!(),
            };
            Json(json!({ "result": r, "success": true, "error": null }))
        }))
        .route("/einvoice.fast.com.vn/index.aspx", get(|Query(q): Query<Q>| async move { assert_eq!(q["c"], "K1"); opened("<html></html>") }))
        .route("/einvoice.fast.com.vn/index.aspx/GetData", post(|h: HeaderMap| async move { same_visit(&h); Json(json!({ "d": b64(&png(100)) })) }))
        .route("/einvoice.fast.com.vn/AppHandler/EInvoiceQuery.ashx", any(|h: HeaderMap, Query(q): Query<Q>| async move {
            same_visit(&h);
            match (q["t"].as_str(), q["c"].as_str()) {
                ("2", "AB12") => { assert_eq!(q["p"], b64(b"K1")); Json(json!([{ "error": "1", "invoice": "0000012", "fileName": "f+1" }])).into_response() }
                ("2", _) => Json(json!([{ "error": "0", "invoice": "" }])).into_response(),
                _ => { assert_eq!((q["p"].as_str(), q["n"].as_str(), q["c"].as_str()), (b64(b"f+1").as_str(), "0000012", "AB12")); pdf() }
            }
        }))
        .route("/einvoice.vn/tra-cuu", get(|| async { opened("<form action='/tra-cuu'><input name='MaNhanHoaDon'><img id='CaptchaImage' src='/DefaultCaptcha/Generate?t=z9'><input name='CaptchaDeText' value='z9'></form>") }).post(|h: HeaderMap, Form(f): Form<Q>| async move {
            same_visit(&h);
            assert_eq!((f["CaptchaDeText"].as_str(), f["MaNhanHoaDon"].as_str()), ("z9", "K1"));
            page(if f["CaptchaInputText"] == "AB12" { "<a href='/tra-cuu/tai-hoa-don-dien-tu?id=1&amp;format=pdf'>Tải</a><a href='/tra-cuu/xem-hoa-don?code=K1'>Xem</a>".into() } else { "<div>Mã kiểm tra không đúng.</div>".to_owned() })
        }))
        .route("/einvoice.vn/DefaultCaptcha/Generate", get(|Query(q): Query<Q>| async move { assert_eq!(q["t"], "z9"); b"GIF89a....".to_vec() }))
        .route("/einvoice.vn/tra-cuu/xem-hoa-don", get(|| async { page("<html>khung xem</html>".into()) }))
        .route("/einvoice.vn/tra-cuu/tai-hoa-don-dien-tu", get(|| async { pdf() }))
        .route("/0202020202hd.easyinvoice.vn/Search/Index", get(|| async { opened("<form></form>") }))
        .route("/0202020202hd.easyinvoice.vn/Search/Search", post(|h: HeaderMap, Form(f): Form<Q>| async move {
            same_visit(&h);
            assert_eq!(f["FKey"], "K1");
            if f["Capcha"] != "AB12" { return page("<input id=\"InvData\" value=\"&#x27;&#x27;\"><input id=\"msg\" value=\"Nhập đúng mã capcha\">".into()); }
            let v = json!({ "str": format!("<div class='VATTEMP'>{SHOWN}</div>") }).to_string().replace('"', "&quot;");
            page(format!("<input id=\"InvData\" value=\"{v}\"><script>var model = {{ IsAutoRow: true, toolbarType: '' }}; showInv(data.str, model, 'abcdefghij0123456789xyz');</script>"))
        }))
        .route("/0202020202hd.easyinvoice.vn/Invoice/DownloadPdfAndFileAttachFromAvailableHtml", post(|Form(f): Form<Q>| async move {
            assert_eq!((f["token"].as_str(), f["html"].as_str()), ("abcdefghij0123456789xyz", b64(format!("<div class='VATTEMP'>{SHOWN}</div>").as_bytes()).as_str()));
            Json(json!({ "data": { "FileGuid": "0a1b-2c", "FileName": "hoadon_12.zip" } }))
        }))
        .route("/0202020202hd.easyinvoice.vn/Invoice/Download", get(|Query(q): Query<Q>| async move {
            assert_eq!((q["fileGuid"].as_str(), q["fileName"].as_str()), ("0a1b-2c", "hoadon_12.zip"));
            let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
            for (n, b) in [("dinh-kem.pdf", b"%PDF-khac".as_slice()), ("hoadon_12.pdf", PDF)] {
                z.start_file(n, zip::write::SimpleFileOptions::default()).unwrap();
                std::io::Write::write_all(&mut z, b).unwrap();
            }
            z.finish().unwrap().into_inner()
        }))
        .route("/vinvoice.viettel.vn/api/services/einvoiceuaa/api/captcha/{what}", any(|Path(what): Path<String>, b: Bytes| async move {
            if what == "generate" {
                return Json(json!({ "backgroundUrl": format!("data:image/png;base64,{}", b64(&png(300))), "puzzleUrl": format!("data:image/png;base64,{}", b64(&png(50))), "token": "c1", "offsetY": 43, "offsetX": null }));
            }
            let v: Value = serde_json::from_slice(&b).unwrap();
            assert_eq!(v["token"], "c1");
            Json(if v["offsetX"] == 120 { json!({ "success": true, "token": "vt" }) } else { json!({ "success": false, "token": null }) })
        }))
        .route("/vinvoice.viettel.vn/api/services/einvoicequery/sync/utility/downloadPDF", post(|Query(q): Query<Q>, b: Bytes| async move {
            let v: Value = serde_json::from_slice(&b).unwrap();
            assert_eq!((q["taxCode"].as_str(), &v["supplierTaxCode"], &v["recaptcha"]), ("0202020202", &json!("0202020202"), &json!("vt")));
            match v["reservationCode"].as_str().unwrap() {
                "HETHAN" => StatusCode::UNAUTHORIZED.into_response(),
                "JSON" => Json(json!({ "data": { "fileToBytes": b64(PDF) } })).into_response(),
                _ => pdf(),
            }
        }))
        .merge(crate::tvan_direct_tests::fakes())
        .layer(axum::middleware::from_fn(move |r: Request, n: axum::middleware::Next| {
            log.lock().unwrap().push(format!("{} {}", r.method(), r.uri().path()));
            n.run(r)
        }))
        .fallback(|State(()): State<()>, r: Request| async move { panic!("gọi đường lạ {}", r.uri()) })
}

async fn serve(app: Router) -> String {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    url
}

pub(crate) struct Env {
    root: std::path::PathBuf,
    log: Log,
    vab: String,
    token: String,
    http: reqwest::Client,
}

impl Env {
    pub(crate) async fn new(name: &str) -> Env {
        let root = std::env::temp_dir().join(format!("vab-tvan2-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("data")).unwrap();
        let log: Log = Arc::default();
        let mut st = Arc::into_inner(AppState::new_with_secrets(
            &root.join("data"),
            &root.join("secrets"),
        ))
        .unwrap();
        st.tvan = Tvan::at(&serve(fakes(log.clone())).await);
        let vab = serve(router(Arc::new(st))).await;
        let mut e = Env {
            root,
            log,
            vab,
            token: String::new(),
            http: reqwest::Client::builder().no_proxy().build().unwrap(),
        };
        let r = e
            .raw("/setup/data-files", json!({ "code": "acme", "company_name": "Công ty ACME", "tax_code": MST, "address": "Hà Nội",
                "books_start_date": "2026-01-01", "foreign_enabled": false, "admin_username": "admin", "admin_password": "matkhau-123" }))
            .await;
        assert_eq!(r.0, 200);
        e.token = e.login().await;
        e
    }
    async fn login(&self) -> String {
        self.raw(
            "/auth/login",
            json!({ "data": "acme", "username": "admin", "password": "matkhau-123" }),
        )
        .await
        .1["token"]
            .as_str()
            .unwrap()
            .to_owned()
    }
    pub(crate) async fn raw(&self, path: &str, b: Value) -> (u16, Value) {
        let r = self
            .http
            .post(format!("{}/api/v1{path}", self.vab))
            .bearer_auth(&self.token)
            .json(&b)
            .send()
            .await
            .unwrap();
        let s = r.status().as_u16();
        let b = r.bytes().await.unwrap();
        (
            s,
            serde_json::from_slice(&b).unwrap_or_else(|_| json!(String::from_utf8_lossy(&b))),
        )
    }
    pub(crate) async fn matched(&self, body: Value) -> (u16, Option<String>) {
        let r = self
            .http
            .post(format!("{}/api/v1/gdt/tvan/pdf", self.vab))
            .bearer_auth(&self.token)
            .json(&body)
            .send()
            .await
            .unwrap();
        (
            r.status().as_u16(),
            r.headers()
                .get("x-vab-match")
                .map(|v| v.to_str().unwrap().to_owned()),
        )
    }
    async fn ask(&self, inv: &Value) -> Value {
        let (s, v) = self
            .raw("/gdt/tvan/captcha", json!({ "invoice": inv }))
            .await;
        assert_eq!(s, 200, "{v}");
        v
    }
    async fn pdf(&self, inv: &Value, id: &Value, answer: &str) -> String {
        self.answered(inv, id, answer).await.0
    }
    async fn answered(&self, inv: &Value, id: &Value, answer: &str) -> (String, Option<String>) {
        let body = json!({ "invoice": inv, "captcha": { "id": id, "answer": answer } });
        let r = self
            .http
            .post(format!("{}/api/v1/gdt/tvan/pdf", self.vab))
            .bearer_auth(&self.token)
            .json(&body)
            .send()
            .await
            .unwrap();
        let s = r.status().as_u16();
        let matched = r
            .headers()
            .get("x-vab-match")
            .map(|v| v.to_str().unwrap().to_owned());
        let b = r.bytes().await.unwrap();
        if s == 200 {
            assert_eq!(&b[..], PDF);
            ("ok".into(), matched)
        } else {
            assert_eq!(matched, None, "lỗi thì không có đầu mục");
            (
                serde_json::from_slice::<Value>(&b).unwrap()["code"]
                    .as_str()
                    .unwrap()
                    .to_owned(),
                None,
            )
        }
    }
}
impl Drop for Env {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

pub(crate) fn inv(tvan: &str, code: &str) -> Value {
    json!({ "direction": "purchase", "source": "gdt", "portal": "standard", "seller_tax_code": "0202020202", "buyer_tax_code": MST,
        "form_no": "1", "series": "C26TAA", "number": "12", "detail": { "msttcgp": tvan, "nbten": if tvan == "PLX" { "Công ty Xăng dầu B12 - PETROLIMEX" } else { "Công ty A" }, "cttkhac": [{ "ttruong": "Fkey", "dlieu": code }] } })
}

#[tokio::test]
async fn a_typed_code_opens_the_original_at_each_provider() {
    let e = Env::new("dung").await;
    for (tax, code, want) in [
        ("0305795054", "K1", "seller,series,number"),
        ("0100684378", "K1", "seller,series,number"),
        ("0100684378", "CHUNG", "seller,series,number"),
        ("0100727825", "K1", "number"),
        ("0101300842", "K1", ""),
        ("0105987432", "K1", "seller,series,number"),
        ("0401486901", "K1", "series"),
        ("0105232093", "K1", "series"),
        ("PLX", "K1", "seller,series,number"),
    ] {
        let v = inv(tax, code);
        let (_, i) = e.raw("/gdt/tvan/info", json!({ "invoice": v })).await;
        assert_eq!(
            (&i["pdf"], &i["captcha"]),
            (&json!(true), &json!(true)),
            "{tax}"
        );
        let c = e.ask(&v).await;
        assert_eq!((&c["kind"], &c["ready"]), (&json!("text"), &json!(false)));
        assert!(c["image"].as_str().unwrap().starts_with("data:image/"));
        assert_eq!(
            e.answered(&v, &c["id"], " AB12 ").await,
            ("ok".into(), Some(want.into())),
            "{tax} {code}"
        );
        let n = e.log.lock().unwrap().len();
        assert_eq!(e.pdf(&v, &c["id"], "AB12").await, "tvan_captcha_needed");
        assert_eq!(e.log.lock().unwrap().len(), n);
    }
}

#[tokio::test]
async fn a_wrong_code_an_unknown_invoice_or_another_invoice_is_told_apart() {
    let e = Env::new("sai").await;
    for (tax, code, typed, want) in [
        ("0305795054", "K1", "SAI", "tvan_captcha_wrong"),
        ("0305795054", "LA", "AB12", "tvan_not_found"),
        ("0305795054", "K9", "AB12", "tvan_mismatch"),
        ("0100684378", "K1", "SAI", "tvan_captcha_wrong"),
        ("0100727825", "K1", "SAI", "tvan_not_found"),
        ("0101300842", "K1", "SAI", "tvan_captcha_wrong"),
        ("0105987432", "K1", "SAI", "tvan_captcha_wrong"),
        ("PLX", "K1", "SAI", "tvan_captcha_wrong"),
        ("0105232093", "K1", "SAI", "tvan_captcha_wrong"),
        ("0401486901", "LA", "AB12", "tvan_not_found"),
        ("0401486901", "KHAC", "AB12", "tvan_mismatch"),
        ("0401486901", "HONG", "AB12", "tvan_changed"),
        ("0305795054", "K1", "  ", "tvan_captcha_empty"),
    ] {
        let v = inv(tax, code);
        let c = e.ask(&v).await;
        assert_eq!(
            e.pdf(&v, &c["id"], typed).await,
            want,
            "{tax} {code} {typed}"
        );
    }
    let (a, b) = (inv("0305795054", "K1"), inv("0305795054", "K9"));
    let c = e.ask(&a).await;
    assert_eq!(e.pdf(&b, &c["id"], "AB12").await, "tvan_captcha_needed");
    let old = e.ask(&a).await;
    let new = e.ask(&a).await;
    assert_eq!(e.pdf(&a, &old["id"], "AB12").await, "tvan_captcha_needed");
    assert_eq!(e.pdf(&a, &new["id"], "AB12").await, "ok");
    let n = e.log.lock().unwrap().len();
    assert_eq!(
        e.raw("/gdt/tvan/pdf", json!({ "invoice": a })).await.1["code"],
        "tvan_captcha_needed"
    );
    let mut other = a.clone();
    other["buyer_tax_code"] = json!("0303030303");
    assert_eq!(
        e.raw("/gdt/tvan/captcha", json!({ "invoice": other }))
            .await
            .1["code"],
        "gdt_other_company"
    );
    assert_eq!(
        e.raw(
            "/gdt/tvan/captcha",
            json!({ "invoice": inv("0305795054", "") })
        )
        .await
        .1["code"],
        "tvan_no_code"
    );
    assert_eq!(
        e.raw(
            "/gdt/tvan/captcha",
            json!({ "invoice": inv("0106026495", "M1") })
        )
        .await
        .1["code"],
        "tvan_unsupported"
    );
    assert_eq!(e.ask(&inv("0101243150", "X")).await["ready"], true);
    assert_eq!(e.log.lock().unwrap().len(), n);
}

#[tokio::test]
async fn one_viettel_slide_serves_later_invoices_of_the_same_login_only() {
    let mut e = Env::new("viettel").await;
    let v = inv("0100109106", "V1");
    let c = e.ask(&v).await;
    assert_eq!(
        (
            &c["kind"],
            &c["width"],
            &c["height"],
            &c["piece_width"],
            &c["piece_y"]
        ),
        (
            &json!("slider"),
            &json!(300),
            &json!(150),
            &json!(50),
            &json!(43)
        )
    );
    assert_eq!(e.pdf(&v, &c["id"], "7").await, "tvan_captcha_wrong");
    let c = e.ask(&v).await;
    assert_eq!(e.pdf(&v, &c["id"], "120").await, "ok");
    let w = inv("0100109106", "JSON");
    assert_eq!(e.ask(&w).await["ready"], true);
    assert_eq!(
        e.raw("/gdt/tvan/pdf", json!({ "invoice": w })).await,
        (200, json!(String::from_utf8_lossy(PDF)))
    );
    let first = std::mem::take(&mut e.token);
    e.token = e.login().await;
    assert_eq!(e.ask(&w).await["ready"], false);
    e.token = first;
    assert_eq!(
        e.raw(
            "/gdt/tvan/pdf",
            json!({ "invoice": inv("0100109106", "HETHAN") })
        )
        .await
        .1["code"],
        "tvan_captcha_needed"
    );
    assert_eq!(e.ask(&w).await["ready"], false);
}
