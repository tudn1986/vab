use crate::tvan_captcha::Waiting;
use crate::tvan_known::{KNOWN, Known};
use crate::tvan_page::{Tag, by_id, entities, tags, text};
use reqwest::header::{ACCEPT, CONTENT_TYPE, HeaderMap, HeaderValue, LOCATION, ORIGIN, REFERER};
use reqwest::{Client, Method, StatusCode, Url};
use serde::Serialize;
use serde_json::Value;
use std::time::Duration;
use vab_app::AppError;
use vab_app::listing::fold;

mod fields;
pub(crate) use fields::*;

const STEP: Duration = Duration::from_secs(25);
pub(crate) const TOTAL: Duration = Duration::from_secs(60);
pub(crate) const MAX_PAGE: usize = 4 * 1024 * 1024;
pub(crate) const MAX_PDF: usize = 20 * 1024 * 1024;
pub(crate) const FORM: &str = "application/x-www-form-urlencoded; charset=UTF-8";

const MISA: &str = "www.meinvoice.vn";
const EHOADON: &str = "ehoadondientu.com";
const ACMAN: &str = "hoadondientu.acman.vn";
pub(crate) const PLX: &str = "hoadon.petrolimex.com.vn";
const FPT: &str = "0104128565";
const EVN: &str = "0100100079";
const ACMAN_PATH: &str = "/tra-cuu/hoa-don.html";

pub(crate) const NO_CODE: &str = "no_code";
pub(crate) const NEED_XML: &str = "need_xml";
pub(crate) const UNKNOWN: &str = "unknown";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Provider {
    Misa,
    Ehoadon,
    Acman,
    Viettel,
    EasyInvoice,
    Vnpt,
    Pvoil,
    Fast,
    ThaiSon,
    Plx,
    Abp(&'static str),
    Bkav,
    Win,
    Cloud,
    Kiot,
    Sapo,
    Erp(&'static str, &'static str),
}

impl Provider {
    pub fn captcha(self) -> bool {
        use Provider::*;
        matches!(
            self,
            Viettel | EasyInvoice | Vnpt | Pvoil | Fast | ThaiSon | Plx | Abp(_)
        )
    }
    fn allows(self, start: &str, host: &str) -> bool {
        match self {
            Provider::Misa => [
                MISA,
                "meinvoice.vn",
                "download.meinvoice.vn",
                "meinvoice.misacdn.net",
            ]
            .contains(&host),
            Provider::Vnpt => host.ends_with(".vnpt-invoice.com.vn"),
            _ => host == start,
        }
    }
}

const CODE_NAMES: &[&str] = &[
    "transactionid",
    "keysearch",
    "fkey",
    "hilo searchkey",
    "ma tra cuu",
    "ma tra cuu hoa don",
    "matracuu",
    "ma so bi mat",
    "reservationcode",
    "so bao mat",
    "sobaomat",
    "ma bao mat",
    "lookupcode",
    "mahoadon",
    "ma tc",
];
const LINK_NAMES: &[&str] = &[
    "portallink",
    "link tra cuu nguoi ban",
    "link tra cuu",
    "linktracuu",
    "website tra cuu",
    "trang tra cuu",
    "lookupurl",
    "dc tc",
];

#[derive(Default)]
pub struct Doc<'a> {
    pub seller_tax_code: &'a str,
    pub series: &'a str,
    pub number: &'a str,
    pub detail: Option<&'a Value>,
    pub xml: Option<&'a str>,
    pub pos: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct TvanInfo {
    pub name: String,
    pub tax_code: String,
    pub pdf: bool,
    pub captcha: bool,
    pub lookup_code: String,
    pub page: String,
    pub need: String,
    pub link: String,
    pub others: Vec<(String, String)>,
    pub why: &'static str,
    #[serde(skip)]
    pub provider: Option<Provider>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Match {
    pub seller: bool,
    pub series: bool,
    pub number: bool,
}

impl Match {
    pub fn full(self) -> bool {
        self.seller && self.series && self.number
    }

    pub fn header(self) -> String {
        [
            (self.seller, "seller"),
            (self.series, "series"),
            (self.number, "number"),
        ]
        .into_iter()
        .filter_map(|(on, name)| on.then_some(name))
        .collect::<Vec<_>>()
        .join(",")
    }
}

#[derive(Debug)]
pub struct Pdf {
    pub bytes: Vec<u8>,
    pub matched: Match,
}

impl Pdf {
    pub(crate) fn with(self, matched: Match) -> Pdf {
        Pdf { matched, ..self }
    }
}

pub(crate) fn down(m: impl Into<String>) -> AppError {
    AppError::conflict("tvan_unavailable", m)
}
pub(crate) fn not_found(name: &str) -> AppError {
    AppError::conflict(
        "tvan_not_found",
        format!("{name} không tìm thấy hóa đơn theo mã tra cứu này."),
    )
}
pub(crate) fn changed(name: &str) -> AppError {
    AppError::conflict(
        "tvan_changed",
        format!(
            "Trang tra cứu của {name} trả về dạng VAB chưa biết, có thể trang đã đổi. Mở trang tra cứu để xem bản gốc."
        ),
    )
}
pub(crate) fn mismatch(name: &str) -> AppError {
    AppError::conflict(
        "tvan_mismatch",
        format!(
            "{name} trả về hóa đơn khác ký hiệu, số hoặc người bán so với hóa đơn đang xem, nên VAB không mở."
        ),
    )
}
pub fn need_xml() -> AppError {
    AppError::conflict(
        "tvan_no_code",
        "Dữ liệu Cổng không có mã tra cứu của hóa đơn này. Đăng nhập Cổng thuế để VAB lấy tệp XML, đọc tệp XML của hóa đơn, hoặc nhập mã tra cứu ghi ở thư báo của người bán.",
    )
}

pub(crate) struct Reply {
    pub(crate) status: StatusCode,
    pub(crate) html: bool,
    pub(crate) body: Vec<u8>,
    pub(crate) matched: Match,
}

impl Reply {
    pub(crate) fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

#[derive(Default)]
pub(crate) struct Call<'a> {
    pub(crate) method: Method,
    pub(crate) host: &'a str,
    pub(crate) path: String,
    pub(crate) accept: &'a str,
    pub(crate) origin: bool,
    pub(crate) referer: Option<String>,
    pub(crate) body: Option<(&'a str, String)>,
    pub(crate) ajax: bool,
    pub(crate) max: usize,
}

pub(crate) fn form(items: &[(&str, &str)]) -> String {
    let mut u = Url::parse("https://x.invalid/").expect("địa chỉ cố định");
    u.query_pairs_mut().extend_pairs(items);
    u.query().unwrap_or("").to_owned()
}

#[derive(Default)]
pub struct Tvan {
    pub(crate) test_base: Option<String>,
    pub(crate) waiting: Waiting,
}

impl Tvan {
    #[cfg(test)]
    pub(crate) fn at(base: &str) -> Tvan {
        Tvan {
            test_base: Some(base.to_owned()),
            ..Default::default()
        }
    }

    pub(crate) async fn send(
        &self,
        client: &Client,
        p: Provider,
        name: &str,
        c: Call<'_>,
    ) -> Result<Reply, AppError> {
        let (mut method, mut body) = (c.method, c.body);
        let mut at =
            Url::parse(&format!("https://{}{}", c.host, c.path)).map_err(|_| changed(name))?;
        for _ in 0..=5 {
            let host = at.host_str().unwrap_or("").to_ascii_lowercase();
            if at.scheme() != "https"
                || at.port().is_some()
                || !at.username().is_empty()
                || at.password().is_some()
                || !p.allows(c.host, &host)
            {
                return Err(AppError::conflict(
                    "tvan_host",
                    format!(
                        "{name} chuyển sang địa chỉ ngoài danh sách VAB cho phép, nên VAB dừng."
                    ),
                ));
            }
            let real = match &self.test_base {
                None => at.to_string(),
                Some(b) => format!(
                    "{b}/{host}{}{}",
                    at.path(),
                    at.query().map(|q| format!("?{q}")).unwrap_or_default()
                ),
            };
            let mut h = HeaderMap::new();
            let val = |s: &str| HeaderValue::from_str(s).map_err(|_| changed(name));
            h.insert(ACCEPT, val(c.accept)?);
            if c.origin {
                h.insert(ORIGIN, val(&format!("https://{}", c.host))?);
            }
            if let Some(r) = &c.referer {
                h.insert(REFERER, val(r)?);
            }
            if c.ajax {
                h.insert(
                    "x-requested-with",
                    HeaderValue::from_static("XMLHttpRequest"),
                );
            }
            let mut rb = client.request(method.clone(), real).headers(h);
            if let Some((t, b)) = &body {
                rb = rb.header(CONTENT_TYPE, *t).body(b.clone());
            }
            let mut r = rb.send().await.map_err(|e| {
                if e.is_timeout() {
                    down(format!("{name} không phản hồi kịp thời."))
                } else {
                    down(format!("Không kết nối được {name}: kiểm tra mạng của máy chủ VAB, hoặc trang của họ đang lỗi."))
                }
            })?;
            let status = r.status();
            if matches!(status.as_u16(), 301 | 302 | 303 | 307 | 308)
                && let Some(l) = r.headers().get(LOCATION).and_then(|l| l.to_str().ok())
            {
                at = at.join(l).map_err(|_| changed(name))?;
                if status == StatusCode::SEE_OTHER
                    || (matches!(status.as_u16(), 301 | 302) && method == Method::POST)
                {
                    method = Method::GET;
                    body = None;
                }
                continue;
            }
            let html = r
                .headers()
                .get(CONTENT_TYPE)
                .and_then(|t| t.to_str().ok())
                .is_some_and(|t| t.to_ascii_lowercase().contains("html"));
            let mut out = Vec::new();
            while let Some(chunk) = r
                .chunk()
                .await
                .map_err(|_| down(format!("{name} ngắt giữa chừng khi gửi dữ liệu.")))?
            {
                if out.len() + chunk.len() > c.max {
                    return Err(down(format!(
                        "Dữ liệu của {name} lớn hơn mức VAB cho phép."
                    )));
                }
                out.extend_from_slice(&chunk);
            }
            return Ok(Reply {
                status,
                html,
                body: out,
                matched: Match::default(),
            });
        }
        Err(changed(name))
    }

    pub(crate) fn client(&self) -> Result<Client, AppError> {
        let mut b = Client::builder()
            .cookie_store(true)
            .redirect(reqwest::redirect::Policy::none())
            .timeout(STEP)
            .user_agent(format!("VAB-AccountingBook/{}", env!("CARGO_PKG_VERSION")));
        if self.test_base.is_some() {
            b = b.no_proxy();
        }
        b.build()
            .map_err(|_| down("Không khởi tạo được kết nối tới nhà cung cấp hóa đơn."))
    }

    pub async fn pdf(&self, d: &Doc<'_>, i: &TvanInfo) -> Result<Pdf, AppError> {
        let p = usable(i)?;
        let code = i.lookup_code.as_str();
        let client = self.client()?;
        within(&i.name, async {
            let r = match p {
                Provider::Misa => self.misa(&client, d, code, &i.name).await,
                Provider::Ehoadon => self.ehoadon(&client, d, code, &i.name).await,
                Provider::Acman => self.acman(&client, d, code, &i.name).await,
                _ => self.direct(&client, p, d, code, &i.name).await,
            }?;
            pdf_of(r, &i.name)
        })
        .await
    }

    async fn misa(
        &self,
        c: &Client,
        d: &Doc<'_>,
        code: &str,
        name: &str,
    ) -> Result<Reply, AppError> {
        if code.is_empty() {
            return Err(need_code(name));
        }
        let referer = format!("https://{MISA}/tra-cuu/");
        let r = self
            .send(
                c,
                Provider::Misa,
                name,
                Call {
                    method: Method::POST,
                    host: MISA,
                    path: "/tra-cuu/GetInvoiceDataByTransactionID".into(),
                    accept: "application/json, text/plain, */*",
                    origin: true,
                    referer: Some(referer.clone()),
                    body: Some((FORM, form(&[("transactionID", code)]))),
                    max: MAX_PAGE,
                    ..Default::default()
                },
            )
            .await?;
        if !r.status.is_success() {
            return Err(down(format!(
                "{name} trả mã lỗi {} khi tra cứu.",
                r.status.as_u16()
            )));
        }
        let v: Value = serde_json::from_slice(&r.body).map_err(|_| changed(name))?;
        if v["success"] == Value::Bool(false) {
            return Err(match v["errorCode"].as_str() {
                Some("INVOICENOTEXIST") => not_found(name),
                _ => down(format!("{name} từ chối tra cứu hóa đơn này.")),
            });
        }
        let matched = if let Some(x) = v["data"]
            .as_str()
            .filter(|x| x.trim_start().starts_with('<'))
        {
            let all = tags(x);
            let one = |n: &str| {
                all.iter()
                    .find(|t| t.is(n))
                    .map(|t| text(t.inner))
                    .unwrap_or_default()
            };
            let seller = all
                .iter()
                .find(|t| t.is("NBan"))
                .and_then(|b| {
                    tags(b.inner)
                        .into_iter()
                        .find(|t| t.is("MST"))
                        .map(|t| text(t.inner))
                })
                .unwrap_or_default();
            check(name, d, &seller, &one("KHHDon"), &one("SHDon"))?
        } else {
            Match::default()
        };
        let ext = v["customData"]
            .as_str()
            .map(str::trim)
            .filter(|s| {
                s.len() == 8
                    && s.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
            })
            .ok_or_else(|| changed(name))?;
        self.send(
            c,
            Provider::Misa,
            name,
            Call {
                method: Method::GET,
                host: MISA,
                path: format!(
                    "/tra-cuu/tra-cuu/DownloadHandler.ashx?{}",
                    form(&[
                        ("Type", "pdf"),
                        ("Viewer", "1"),
                        ("ext", ext),
                        ("Code", code)
                    ])
                ),
                accept: "application/pdf,*/*",
                origin: false,
                referer: Some(referer),
                body: None,
                max: MAX_PDF,
                ..Default::default()
            },
        )
        .await
        .map(|r| Reply { matched, ..r })
    }

    async fn ehoadon(
        &self,
        c: &Client,
        d: &Doc<'_>,
        code: &str,
        name: &str,
    ) -> Result<Reply, AppError> {
        let get = |path: String, accept: &'static str, max| Call {
            method: Method::GET,
            host: EHOADON,
            path,
            accept,
            origin: false,
            referer: Some(format!("https://{EHOADON}/Tracuu.aspx")),
            body: None,
            max,
            ..Default::default()
        };
        let from_xml = if code.is_empty() {
            Some(xml_reference(d.xml.ok_or_else(|| {
                if d.pos { need_code(name) } else { need_xml() }
            })?)?)
        } else {
            None
        };
        let first = self
            .send(
                c,
                Provider::Ehoadon,
                name,
                get("/Tracuu.aspx".into(), "text/html,*/*", MAX_PAGE),
            )
            .await?;
        if !first.status.is_success() {
            return Err(down(format!(
                "{name} trả mã lỗi {} khi mở trang tra cứu.",
                first.status.as_u16()
            )));
        }
        let (reference, matched) = match from_xml {
            Some(r) => (r, Match::default()),
            None => {
                let r = self
                    .send(
                        c,
                        Provider::Ehoadon,
                        name,
                        Call {
                            method: Method::POST,
                            host: EHOADON,
                            path: "/Tracuu.aspx/tracuu".into(),
                            accept: "application/json, */*",
                            origin: true,
                            referer: Some(format!("https://{EHOADON}/Tracuu.aspx")),
                            body: Some((
                                "application/json; charset=UTF-8",
                                serde_json::json!({ "mahoadon": code, "loai": "mhd", "lang": "" })
                                    .to_string(),
                            )),
                            max: MAX_PAGE,
                            ..Default::default()
                        },
                    )
                    .await?;
                if !r.status.is_success() {
                    return Err(down(format!(
                        "{name} trả mã lỗi {} khi tra cứu.",
                        r.status.as_u16()
                    )));
                }
                let v: Value = serde_json::from_slice(&r.body).map_err(|_| changed(name))?;
                ehoadon_result(v["d"].as_str().ok_or_else(|| changed(name))?, d, name)?
            }
        };
        let r = self
            .send(
                c,
                Provider::Ehoadon,
                name,
                get(
                    format!(
                        "/Account/GenerateFile.aspx?{}",
                        form(&[("r", &reference), ("type", "pdf")])
                    ),
                    "application/pdf,*/*",
                    MAX_PDF,
                ),
            )
            .await?;
        if r.html {
            Err(changed(name))
        } else {
            Ok(Reply { matched, ..r })
        }
    }

    async fn acman(
        &self,
        c: &Client,
        d: &Doc<'_>,
        code: &str,
        name: &str,
    ) -> Result<Reply, AppError> {
        if code.is_empty() {
            return Err(need_code(name));
        }
        let page = format!("https://{ACMAN}{ACMAN_PATH}");
        let call = |body: Option<String>, accept: &'static str, max| Call {
            method: if body.is_some() {
                Method::POST
            } else {
                Method::GET
            },
            host: ACMAN,
            path: ACMAN_PATH.into(),
            accept,
            origin: body.is_some(),
            referer: body.is_some().then(|| page.clone()),
            body: body.map(|b| (FORM, b)),
            max,
            ..Default::default()
        };
        let post = |html: &str, target: &str| {
            let hidden = hidden_inputs(html);
            let set = [
                (
                    "ctl00$PageContent$txtMaDonViPhatHanh",
                    d.seller_tax_code.trim(),
                ),
                ("ctl00$PageContent$txtMaTraCuuHoaDon", code),
                ("__EVENTTARGET", target),
                ("__EVENTARGUMENT", ""),
            ];
            let mut all: Vec<(&str, &str)> = hidden
                .iter()
                .map(|(k, v)| (k.as_str(), v.as_str()))
                .filter(|(k, _)| !set.iter().any(|(s, _)| s == k))
                .collect();
            all.extend(set);
            form(&all)
        };
        let first = self
            .send(
                c,
                Provider::Acman,
                name,
                call(None, "text/html,*/*", MAX_PAGE),
            )
            .await?;
        if !first.status.is_success() {
            return Err(down(format!(
                "{name} trả mã lỗi {} khi mở trang tra cứu.",
                first.status.as_u16()
            )));
        }
        let b = post(&first.text(), "ctl00$PageContent$btnTraCuu");
        let found = self
            .send(
                c,
                Provider::Acman,
                name,
                call(Some(b), "text/html,*/*", MAX_PAGE),
            )
            .await?;
        if !found.status.is_success() {
            return Err(down(format!(
                "{name} trả mã lỗi {} khi tra cứu.",
                found.status.as_u16()
            )));
        }
        let html = found.text();
        let (target, matched) = acman_button(&html, d, name)?;
        let b = post(&html, &target);
        let r = self
            .send(
                c,
                Provider::Acman,
                name,
                call(
                    Some(b),
                    "application/pdf,application/octet-stream,*/*",
                    MAX_PDF,
                ),
            )
            .await?;
        Ok(Reply { matched, ..r })
    }
}

pub(crate) fn usable(i: &TvanInfo) -> Result<Provider, AppError> {
    let Some(p) = i.provider else {
        return Err(AppError::conflict(
            "tvan_unsupported",
            if i.name.is_empty() {
                "VAB chưa tải được bản gốc của nhà cung cấp hóa đơn này.".to_owned()
            } else {
                format!(
                    "VAB chưa tải được bản gốc của {}. Mở trang tra cứu và nhập mã để xem.",
                    i.name
                )
            },
        ));
    };
    if i.lookup_code.len() > 200 || i.lookup_code.chars().any(char::is_control) {
        return Err(AppError::bad_request(
            "tvan_bad_code",
            "Mã tra cứu trên dữ liệu hóa đơn không hợp lệ.",
        ));
    }
    Ok(p)
}

pub(crate) async fn within<T>(
    name: &str,
    run: impl Future<Output = Result<T, AppError>>,
) -> Result<T, AppError> {
    tokio::time::timeout(TOTAL, run).await.map_err(|_| {
        down(format!(
            "{name} không trả lời xong trong {} giây.",
            TOTAL.as_secs()
        ))
    })?
}

pub(crate) fn pdf_of(r: Reply, name: &str) -> Result<Pdf, AppError> {
    if !r.status.is_success() {
        return Err(down(format!(
            "{name} trả mã lỗi {} khi tải PDF.",
            r.status.as_u16()
        )));
    }
    if r.body.starts_with(b"%PDF-") {
        Ok(Pdf {
            bytes: r.body,
            matched: r.matched,
        })
    } else {
        Err(changed(name))
    }
}

pub(crate) fn need_code(name: &str) -> AppError {
    AppError::conflict(
        "tvan_no_code",
        format!("Dữ liệu hóa đơn không có mã tra cứu của {name}, nên VAB không lấy được bản gốc."),
    )
}

fn same_text(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

pub(crate) fn same_no(a: &str, b: &str) -> bool {
    plain_no(a).eq_ignore_ascii_case(plain_no(b))
}

pub(crate) fn check(
    name: &str,
    d: &Doc<'_>,
    seller: &str,
    series: &str,
    number: &str,
) -> Result<Match, AppError> {
    let one = |given: &str, source: &str, same: fn(&str, &str) -> bool| match (
        given.trim(),
        source.trim(),
    ) {
        ("", _) | (_, "") => Ok(false),
        (g, s) if same(g, s) => Ok(true),
        _ => Err(mismatch(name)),
    };
    Ok(Match {
        seller: one(seller, d.seller_tax_code, same_text)?,
        series: one(series, d.series, same_text)?,
        number: one(number, d.number, same_no)?,
    })
}

fn xml_reference(xml: &str) -> Result<String, AppError> {
    let ids: Vec<String> = tags(xml)
        .iter()
        .filter(|t| t.is("DLHDon"))
        .filter_map(|t| t.attr("Id"))
        .collect();
    match ids.as_slice() {
        [id] if id.len() == 24 && id.bytes().all(|b| b.is_ascii_digit()) => {
            Ok(format!("ct_{}_{}", &id[..14], &id[14..]))
        }
        _ => Err(AppError::conflict(
            "tvan_no_code",
            "Hóa đơn không có mã tra cứu, và tệp XML không có mã tham chiếu của ehoadondientu.com.",
        )),
    }
}

fn ehoadon_result(html: &str, d: &Doc<'_>, name: &str) -> Result<(String, Match), AppError> {
    if html.trim().is_empty() {
        return Err(not_found(name));
    }
    let all = tags(html);
    let digits = |s: &String| (1..=24).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit());
    let (Some(data), Some(stt)) = (by_id(&all, "lblData"), by_id(&all, "lblStt")) else {
        return Err(not_found(name));
    };
    if !digits(&data) || !digits(&stt) {
        return Err(changed(name));
    }
    let rows: Vec<Vec<Tag<'_>>> = all
        .iter()
        .filter(|t| t.is("tr"))
        .map(|r| tags(r.inner))
        .collect();
    let (mut series, mut number) = (String::new(), String::new());
    if let Some(n) = rows.iter().position(|r| by_id(r, "lblData").is_some()) {
        let cells = |r: &[Tag<'_>], tag: &str, all: bool| -> Vec<String> {
            r.iter()
                .filter(|t| t.is(tag) && (all || t.shown()))
                .map(|t| text(t.inner))
                .collect()
        };
        let head = rows[..n]
            .iter()
            .rev()
            .find(|r| r.iter().any(|t| t.is("th")));
        if let Some(h) = head {
            let pair = [false, true]
                .into_iter()
                .map(|a| (cells(h, "th", a), cells(&rows[n], "td", a)))
                .find(|(h, c)| !h.is_empty() && h.len() == c.len())
                .ok_or_else(|| changed(name))?;
            for (h, v) in pair.0.iter().zip(pair.1) {
                match key(h).as_str() {
                    "so seri" | "ky hieu" => series = v,
                    "so hoa don" => number = v,
                    _ => {}
                }
            }
        }
    }
    if series.is_empty() {
        series = by_id(&all, "lblKyHieu").unwrap_or_default();
    }
    if number.is_empty() {
        number = by_id(&all, "lblSoHoaDon").unwrap_or_default();
    }
    let matched = check(name, d, "", &series, &number)?;
    Ok((format!("ct_{data}_{stt}"), matched))
}

pub(crate) fn hidden_inputs(html: &str) -> Vec<(String, String)> {
    tags(html)
        .iter()
        .filter(|t| {
            t.is("input")
                && t.attr("type")
                    .is_some_and(|v| v.eq_ignore_ascii_case("hidden"))
        })
        .filter_map(|t| {
            Some((
                t.attr("name").filter(|n| !n.is_empty())?,
                t.attr("value").unwrap_or_default(),
            ))
        })
        .collect()
}

fn acman_button(html: &str, d: &Doc<'_>, name: &str) -> Result<(String, Match), AppError> {
    let all = tags(html);
    let (want_seller, want_series, want_number) =
        (d.seller_tax_code.trim(), d.series.trim(), d.number.trim());
    let mut some = false;
    let mut rows: Vec<(String, Match)> = Vec::new();
    for r in all.iter().filter(|t| t.is("tr")) {
        let decoded = entities(r.inner);
        let Some(target) = decoded.split("__doPostBack('").skip(1).find_map(|s| {
            let t = &s[..s.find('\'')?];
            t.ends_with("btnDownloadPDF").then(|| t.to_owned())
        }) else {
            continue;
        };
        some = true;
        let cells: Vec<String> = tags(r.inner)
            .iter()
            .filter(|t| t.is("td") || t.is("th"))
            .map(|t| text(t.inner))
            .collect();
        let has = |v: &str| !v.is_empty() && cells.iter().any(|c| c.eq_ignore_ascii_case(v));
        let matched = Match {
            seller: has(want_seller),
            series: has(want_series),
            number: !want_number.is_empty() && cells.iter().any(|c| same_no(c, want_number)),
        };
        let wrong = (!want_seller.is_empty() && !matched.seller)
            || (!want_series.is_empty() && !matched.series)
            || (!want_number.is_empty() && !matched.number);
        if !wrong {
            rows.push((target, matched));
        }
    }
    match rows.len() {
        0 => Err(if some {
            mismatch(name)
        } else {
            not_found(name)
        }),
        1 => Ok(rows.remove(0)),
        _ => rows
            .into_iter()
            .find(|(_, m)| m.full())
            .ok_or_else(|| mismatch(name)),
    }
}

#[cfg(test)]
mod tests;
