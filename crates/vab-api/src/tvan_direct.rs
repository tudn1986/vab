use crate::tvan::{
    Call, Doc, FORM, MAX_PAGE, MAX_PDF, Match, Provider, Reply, Tvan, changed, check, down, form,
    hidden_inputs, not_found, scalar,
};
use crate::tvan_page::{check_text, deep, quoted, tags, unb64, visible};
use reqwest::{Client, Method, StatusCode, Url};
use serde_json::{Value, json};
use vab_app::AppError;
use vab_app::listing::fold;

const HTML: &str = "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8";
const JSON: &str = "application/json; charset=utf-8";
const ANY: &str = "application/pdf,application/octet-stream,*/*";
pub(crate) const BKAV: &str = "tchd.ehoadon.vn";
const WIN: &str = "tracuu.wininvoice.vn";
const CLOUD: &str = "tracuu.cloudinvoice.vn";
const KIOT: &str = "api.einvoice.kiotviet.vn";
const SAPO: &str = "invoice.sapo.vn";

fn part(code: &str) -> String {
    code.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_') {
                char::from(b).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}
fn wall(name: &str) -> AppError {
    down(format!(
        "{name} đang đòi xác nhận người dùng trên chính trang của họ. Mở trang tra cứu để xem bản gốc."
    ))
}
fn says(html: &str, words: &[&str]) -> bool {
    let t = fold(&visible(html));
    words.iter().any(|w| t.contains(&fold(w)))
}

impl Tvan {
    async fn go(
        &self,
        c: &Client,
        p: Provider,
        name: &str,
        call: Call<'_>,
    ) -> Result<Reply, AppError> {
        let call = Call {
            accept: if call.accept.is_empty() {
                HTML
            } else {
                call.accept
            },
            max: if call.max == 0 { MAX_PAGE } else { call.max },
            ..call
        };
        let r = self.send(c, p, name, call).await?;
        if r.status.is_server_error() {
            return Err(down(format!(
                "{name} trả mã lỗi {} khi tra cứu.",
                r.status.as_u16()
            )));
        }
        Ok(r)
    }

    pub(crate) async fn direct(
        &self,
        c: &Client,
        p: Provider,
        d: &Doc<'_>,
        code: &str,
        name: &str,
    ) -> Result<Reply, AppError> {
        match p {
            Provider::Erp(host, base) => self.erp(c, p, (host, base), d, code, name).await,
            Provider::Bkav => self.bkav(c, code, name).await,
            Provider::Win => self.win(c, d, code, name).await,
            Provider::Cloud => self.cloud(c, d, code, name).await,
            Provider::Kiot => self.kiot(c, code, name).await,
            Provider::Sapo => self.sapo(c, d, code, name).await,
            _ => Err(crate::tvan_captcha::again(name)),
        }
    }

    async fn json(
        &self,
        c: &Client,
        p: Provider,
        name: &str,
        host: &str,
        path: String,
        body: Option<Value>,
    ) -> Result<Value, AppError> {
        let r = self
            .go(
                c,
                p,
                name,
                Call {
                    method: if body.is_some() {
                        Method::POST
                    } else {
                        Method::GET
                    },
                    host,
                    path,
                    accept: "application/json, */*;q=0.1",
                    body: body.map(|b| (JSON, b.to_string())),
                    max: MAX_PDF / 3 * 4 + MAX_PAGE,
                    ..Default::default()
                },
            )
            .await?;
        match r.status {
            StatusCode::NOT_FOUND | StatusCode::BAD_REQUEST => Err(not_found(name)),
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN | StatusCode::TOO_MANY_REQUESTS => {
                Err(wall(name))
            }
            s if s.is_success() => serde_json::from_slice(&r.body).map_err(|_| changed(name)),
            s => Err(down(format!(
                "{name} trả mã lỗi {} khi tra cứu.",
                s.as_u16()
            ))),
        }
    }

    async fn erp(
        &self,
        c: &Client,
        p: Provider,
        (host, base): (&str, &str),
        d: &Doc<'_>,
        code: &str,
        name: &str,
    ) -> Result<Reply, AppError> {
        let path = format!("{base}/rest/s1/iam-entry/invoices/{}", part(code));
        let v = self
            .json(c, p, name, host, format!("{path}/header-info"), None)
            .await?;
        let number = deep(&v, &["invoiceNo"], 0).ok_or_else(|| changed(name))?;
        let matched = same_number(name, d, &number)?;
        let r = self
            .go(
                c,
                p,
                name,
                Call {
                    host,
                    path: format!("{path}/pdf"),
                    accept: ANY,
                    max: MAX_PDF,
                    ..Default::default()
                },
            )
            .await?;
        Ok(Reply { matched, ..r })
    }

    async fn sapo(
        &self,
        c: &Client,
        d: &Doc<'_>,
        code: &str,
        name: &str,
    ) -> Result<Reply, AppError> {
        let body = json!({ "invoice": { "reference_code": code } });
        let v = self
            .json(
                c,
                Provider::Sapo,
                name,
                SAPO,
                "/api/invoices/look_up".into(),
                Some(body),
            )
            .await?;
        let i = &v["invoice"];
        let matched = same_number(
            name,
            d,
            &scalar(&i["invoice_no"]).ok_or_else(|| changed(name))?,
        )?;
        inside(name, &i["base64"]).map(|r| Reply { matched, ..r })
    }

    async fn kiot(&self, c: &Client, code: &str, name: &str) -> Result<Reply, AppError> {
        let v = self
            .json(
                c,
                Provider::Kiot,
                name,
                KIOT,
                "/api/einvoice/v2/search".into(),
                Some(json!({ "signature": code })),
            )
            .await?;
        inside(name, &v["data"]["pdfFile"]["content"])
    }

    async fn cloud(
        &self,
        c: &Client,
        d: &Doc<'_>,
        code: &str,
        name: &str,
    ) -> Result<Reply, AppError> {
        let p = Provider::Cloud;
        let r = self
            .go(
                c,
                p,
                name,
                Call {
                    method: Method::POST,
                    host: CLOUD,
                    path: "/Home/ajxPreview/".into(),
                    accept: "application/json, */*;q=0.1",
                    origin: true,
                    referer: Some(format!("https://{CLOUD}/")),
                    body: Some((FORM, form(&[("invoiceCode", code)]))),
                    ajax: true,
                    ..Default::default()
                },
            )
            .await?;
        let v: Value = serde_json::from_slice(&r.body).map_err(|_| changed(name))?;
        if scalar(&v).as_deref() == Some("-1") {
            return Err(not_found(name));
        }
        let matched = check_text(name, d, v["str"].as_str().ok_or_else(|| changed(name))?)?;
        let path = format!("/Home/DownloadPDF/{}", part(code));
        let r = self
            .go(
                c,
                p,
                name,
                Call {
                    host: CLOUD,
                    path,
                    accept: ANY,
                    max: MAX_PDF,
                    ..Default::default()
                },
            )
            .await?;
        if !r.body.starts_with(b"%PDF-") && r.text().contains("alert(") {
            return Err(down(format!(
                "{name} có hóa đơn nhưng chưa có tệp PDF để tải. Mở trang tra cứu để xem."
            )));
        }
        Ok(Reply { matched, ..r })
    }

    async fn bkav(&self, c: &Client, code: &str, name: &str) -> Result<Reply, AppError> {
        let (p, page) = (Provider::Bkav, format!("https://{BKAV}/TCHD"));
        let r = self
            .go(
                c,
                p,
                name,
                Call {
                    host: BKAV,
                    path: "/TCHD".into(),
                    ..Default::default()
                },
            )
            .await?;
        let html = r.text();
        let field = |end: &str| {
            tags(&html)
                .iter()
                .filter_map(|t| t.attr("name"))
                .find(|n| n.ends_with(end))
                .ok_or_else(|| changed(name))
        };
        let (input, button) = (field("$txtInvoiceCode")?, field("$Button1")?);
        let mut body = hidden_inputs(&html);
        body.push((input, code.to_owned()));
        body.push((button, "Tra cứu".into()));
        let r = self
            .go(c, p, name, bkav_post("/TCHD".into(), &body, &page))
            .await?;
        let html = r.text();
        let Some([guid]) = quoted::<1>(&html, "ViewInvoice") else {
            let asks = tags(&html).iter().any(|t| {
                t.attr("class").is_some_and(|c| c.contains("g-recaptcha"))
                    && !t
                        .attr("style")
                        .is_some_and(|s| s.replace(' ', "").contains("display:none"))
            });
            return Err(if asks {
                wall(name)
            } else if html.contains("không đúng") {
                not_found(name)
            } else {
                changed(name)
            });
        };
        if guid.len() > 64 || !guid.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
            return Err(changed(name));
        }
        let path = format!(
            "/Lookup?{}",
            form(&[("InvoiceGUID", &guid), ("ViewATF", "")])
        );
        let detail = format!("https://{BKAV}{path}");
        let r = self
            .go(
                c,
                p,
                name,
                Call {
                    host: BKAV,
                    path: path.clone(),
                    referer: Some(page),
                    ..Default::default()
                },
            )
            .await?;
        let html = r.text();
        let call = match bkav_pdf(&html).ok_or_else(|| changed(name))? {
            Found::Path(at) => Call {
                host: BKAV,
                path: at,
                referer: Some(detail),
                ..Default::default()
            },
            Found::Post(target) => {
                let mut body: Vec<_> = hidden_inputs(&html)
                    .into_iter()
                    .filter(|(n, _)| !n.starts_with("__EVENT"))
                    .collect();
                body.push(("__EVENTTARGET".into(), target));
                body.push(("__EVENTARGUMENT".into(), String::new()));
                bkav_post(path, &body, &detail)
            }
        };
        self.go(
            c,
            p,
            name,
            Call {
                accept: ANY,
                max: MAX_PDF,
                ..call
            },
        )
        .await
    }

    async fn win(
        &self,
        c: &Client,
        d: &Doc<'_>,
        code: &str,
        name: &str,
    ) -> Result<Reply, AppError> {
        let (p, home) = (Provider::Win, format!("https://{WIN}/"));
        let r = self
            .go(
                c,
                p,
                name,
                Call {
                    host: WIN,
                    path: "/".into(),
                    ..Default::default()
                },
            )
            .await?;
        let html = r.text();
        let all = tags(&html);
        let f = all
            .iter()
            .find(|t| t.is("form") && t.attr("action").as_deref() == Some("/bill"))
            .ok_or_else(|| changed(name))?;
        let mut body = hidden_inputs(f.inner);
        body.retain(|(n, _)| n != "action");
        body.extend(
            [
                ("action", "submit"),
                ("private_code", code),
                ("cmpn_key", d.seller_tax_code.trim()),
            ]
            .map(|(a, b)| (a.to_owned(), b.to_owned())),
        );
        let pairs: Vec<(&str, &str)> = body.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
        let r = self
            .go(
                c,
                p,
                name,
                Call {
                    method: Method::POST,
                    host: WIN,
                    path: "/bill".into(),
                    origin: true,
                    referer: Some(home.clone()),
                    body: Some((FORM, form(&pairs))),
                    max: MAX_PDF,
                    ..Default::default()
                },
            )
            .await?;
        if r.body.starts_with(b"%PDF-") {
            return Ok(r);
        }
        let html = r.text();
        if says(&html, &["không tìm thấy", "không tồn tại"]) {
            return Err(not_found(name));
        }
        for path in pdf_links(&html, WIN, "/bill") {
            let call = Call {
                host: WIN,
                path,
                accept: ANY,
                referer: Some(format!("{home}bill")),
                max: MAX_PDF,
                ..Default::default()
            };
            if let Ok(r) = self.go(c, p, name, call).await
                && r.status.is_success()
                && r.body.starts_with(b"%PDF-")
            {
                return Ok(r);
            }
        }
        Err(changed(name))
    }
}

fn bkav_post<'a>(path: String, body: &[(String, String)], referer: &str) -> Call<'a> {
    let pairs: Vec<(&str, &str)> = body.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    Call {
        method: Method::POST,
        host: BKAV,
        path,
        origin: true,
        referer: Some(referer.to_owned()),
        body: Some((FORM, form(&pairs))),
        ..Default::default()
    }
}

fn same_number(name: &str, d: &Doc<'_>, number: &str) -> Result<Match, AppError> {
    check(name, d, "", "", number)
}

fn inside(name: &str, v: &Value) -> Result<Reply, AppError> {
    let s = v
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| changed(name))?;
    let body = unb64(s.split_once("base64,").map_or(s, |x| x.1))
        .filter(|b| b.len() <= MAX_PDF)
        .ok_or_else(|| changed(name))?;
    Ok(Reply {
        status: StatusCode::OK,
        html: false,
        body,
        matched: Match::default(),
    })
}

fn local_path(at: &str, host: &str, page: &str) -> Option<String> {
    let u = Url::parse(&format!("https://{host}{page}"))
        .ok()?
        .join(at.trim())
        .ok()?;
    (u.scheme() == "https" && u.host_str() == Some(host) && u.port().is_none()).then(|| {
        format!(
            "{}{}",
            u.path(),
            u.query().map(|q| format!("?{q}")).unwrap_or_default()
        )
    })
}

#[derive(Debug, PartialEq)]
enum Found {
    Path(String),
    Post(String),
}

fn bkav_pdf(html: &str) -> Option<Found> {
    let all = tags(html);
    let at = |s: &str| local_path(s, BKAV, "/Lookup").map(Found::Path);
    if let Some(a) = all
        .iter()
        .find(|t| t.attr("id").as_deref() == Some("LinkDownPDF"))
    {
        let does = [a.attr("href"), a.attr("onclick")]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(";");
        if let Some([path, kind]) = quoted(&does, "DownloadFile") {
            return Some(Found::Path(format!(
                "/DownloadFile?{}",
                form(&[("FilePath", &path), ("BFType", &kind)])
            )));
        }
        if let Some([target]) = quoted(&does, "__doPostBack") {
            return Some(Found::Post(target));
        }
        if let Some(f) = a
            .attr("href")
            .filter(|h| {
                !h.is_empty() && !h.starts_with('#') && !h.to_lowercase().starts_with("javascript")
            })
            .and_then(|h| at(&h))
        {
            return Some(f);
        }
    }
    all.iter()
        .filter(|t| ["object", "iframe", "embed"].iter().any(|n| t.is(n)))
        .filter_map(|t| t.attr("data").or_else(|| t.attr("src")))
        .find(|s| !s.is_empty() && !s.starts_with("about:"))
        .and_then(|s| at(&s))
}

fn pdf_links(html: &str, host: &str, page: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for t in tags(html)
        .iter()
        .filter(|t| !["link", "script", "img"].iter().any(|n| t.is(n)))
    {
        for v in ["src", "data", "href", "data-url", "data-href"]
            .iter()
            .filter_map(|a| t.attr(a))
        {
            let low = v.to_lowercase();
            if !low.starts_with("javascript")
                && ["pdf", "download", "print"].iter().any(|w| low.contains(w))
            {
                out.extend(local_path(&v, host, page).filter(|x| !out.contains(x)));
            }
        }
    }
    out.sort_by_key(|x| !x.to_lowercase().contains("pdf"));
    out.truncate(4);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_and_links_stay_on_the_providers_host() {
        assert_eq!(part("AB-1_/../x?y#Đ"), "AB-1_%2F%2E%2E%2Fx%3Fy%23%C4%90");
        assert_eq!(
            local_path("tep/1.pdf?a=1#x", WIN, "/bill/").unwrap(),
            "/bill/tep/1.pdf?a=1"
        );
        for bad in [
            "https://ke-xau.example/1.pdf",
            "http://tracuu.wininvoice.vn/1.pdf",
            "//ke-xau.example/1.pdf",
            "javascript:alert(1)",
        ] {
            assert!(local_path(bad, WIN, "/bill").is_none(), "{bad}");
        }
        let h = "<link href='/print.css'><a href='/bill/print?id=1'>In</a><a href='https://ke-xau.example/a.pdf'>x</a><iframe src='/bill/view.pdf?id=1'></iframe><a href='javascript:pdf()'>";
        assert_eq!(
            pdf_links(h, WIN, "/bill"),
            ["/bill/view.pdf?id=1", "/bill/print?id=1"]
        );
    }

    #[test]
    fn same_number_compares_only_the_number() {
        let doc = || Doc {
            seller_tax_code: "0101234567",
            series: "C26TAA",
            number: "12",
            ..Default::default()
        };
        let only_number = Match {
            number: true,
            ..Default::default()
        };
        assert_eq!(same_number("S", &doc(), "00000012").unwrap(), only_number);
        assert_eq!(
            same_number("S", &doc(), "13").unwrap_err().code,
            "tvan_mismatch"
        );
        assert_eq!(same_number("S", &doc(), "").unwrap(), Match::default());
        for d in [
            Doc {
                seller_tax_code: "",
                ..doc()
            },
            Doc {
                series: "",
                ..doc()
            },
        ] {
            assert_eq!(same_number("S", &d, "12").unwrap(), only_number);
        }
        assert_eq!(
            same_number(
                "S",
                &Doc {
                    number: "",
                    ..doc()
                },
                "12"
            )
            .unwrap(),
            Match::default()
        );
    }

    #[test]
    fn the_bkav_pdf_button_is_read_in_each_form() {
        let a = |x: &str| {
            bkav_pdf(&format!(
                "<a id=\"LinkDownPDF\" {x}><img src='/i.png'/> PDF</a>"
            ))
        };
        assert_eq!(
            a("href='/Download/1.pdf?k=2'"),
            Some(Found::Path("/Download/1.pdf?k=2".into()))
        );
        assert_eq!(
            a("href=\"javascript:DownloadFile(&#39;a b/1.pdf&#39;,&#39;3&#39;)\""),
            Some(Found::Path(
                "/DownloadFile?FilePath=a+b%2F1.pdf&BFType=3".into()
            ))
        );
        assert_eq!(
            a("href=\"javascript:__doPostBack(&#39;LinkDownPDF&#39;,&#39;&#39;)\""),
            Some(Found::Post("LinkDownPDF".into()))
        );
        assert_eq!(a("href='https://ke-xau.example/1.pdf'"), None);
        assert_eq!(a(""), None);
        assert_eq!(
            bkav_pdf("<a id=LinkDownPDF></a><object data='/tep/1.pdf'></object>"),
            Some(Found::Path("/tep/1.pdf".into()))
        );
    }
}
