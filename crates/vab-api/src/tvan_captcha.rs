use crate::gdt::b64;
use crate::tvan::{
    Call, Doc, FORM, MAX_PAGE, MAX_PDF, Match, PLX, Pdf, Provider, Reply, Tvan, TvanInfo, changed,
    check, down, easy_host, form, mismatch, need_code, not_found, pdf_of, plain_no, scalar, usable,
    vnpt_hosts, within,
};
use crate::tvan_page::{
    PLX_FORM, VNPT_HOME, by_id, check_text, deep, easy_pages, easy_result, letters, pdf_in_json,
    pdf_in_zip, plx_form, png_size, quoted, said_wrong, tags, thaison_form, thaison_links, unb64,
    visible, vnpt_form,
};
use reqwest::{Client, Method};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use vab_app::AppError;

mod portals;

const TTL: Duration = Duration::from_secs(5 * 60);
const MAX_IMAGE: usize = 1024 * 1024;
const JSON: &str = "application/json; charset=utf-8";
const HTML: &str = "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8";

const VIETTEL: &str = "vinvoice.viettel.vn";
const VIETTEL_PAGE: &str = "https://vinvoice.viettel.vn/utilities/invoice-search";
const VIETTEL_CAPTCHA: &str = "/api/services/einvoiceuaa/api/captcha/";
const PVOIL: &str = "hoadon.pvoil.vn";
const FAST: &str = "einvoice.fast.com.vn";
const FAST_QUERY: &str = "/AppHandler/EInvoiceQuery.ashx";
pub(crate) const THAISON: &str = "einvoice.vn";

#[derive(Clone, Debug, Default, Serialize)]
pub struct Challenge {
    pub ready: bool,
    pub id: String,
    pub kind: &'static str,
    pub image: String,
    pub piece: String,
    pub width: u32,
    pub height: u32,
    pub piece_width: u32,
    pub piece_y: u32,
}

enum Step {
    Viettel {
        token: String,
    },
    Easy {
        host: String,
    },
    Vnpt {
        host: String,
        page: String,
        action: &'static str,
        token: String,
    },
    Pvoil,
    Fast,
    ThaiSon {
        token: String,
    },
    Plx {
        token: String,
    },
    Abp {
        host: &'static str,
        key: String,
    },
}

struct Wait {
    id: String,
    invoice: String,
    client: Client,
    step: Step,
    at: Instant,
}

struct Pass {
    client: Client,
    token: String,
    until: Instant,
}

#[derive(Default)]
struct Slot {
    wait: Option<Wait>,
    viettel: Option<Pass>,
}

#[derive(Default)]
pub struct Waiting(tokio::sync::Mutex<HashMap<String, Slot>>);

pub(crate) fn again(name: &str) -> AppError {
    AppError::conflict(
        "tvan_captcha_needed",
        format!("Cần nhập mã xác nhận của {name} để tải bản gốc."),
    )
}
fn wrong(name: &str) -> AppError {
    AppError::conflict(
        "tvan_captcha_wrong",
        format!("{name} không nhận mã xác nhận vừa nhập. Nhập lại theo ảnh mới."),
    )
}
fn unclear(name: &str) -> AppError {
    AppError::conflict(
        "tvan_not_found",
        format!(
            "{name} không trả hóa đơn: mã xác nhận nhập sai, hoặc trang của họ không có mã tra cứu này."
        ),
    )
}
fn http(name: &str, r: &Reply, what: &str) -> Result<(), AppError> {
    match r.status.as_u16() {
        200..=299 => Ok(()),
        s => Err(down(format!("{name} trả mã lỗi {s} khi {what}."))),
    }
}
fn invoice_key(d: &Doc<'_>, code: &str) -> String {
    [d.seller_tax_code, d.series, plain_no(d.number), code]
        .map(str::trim)
        .join("|")
}

impl Tvan {
    pub async fn challenge(
        &self,
        session: &str,
        d: &Doc<'_>,
        i: &TvanInfo,
    ) -> Result<Challenge, AppError> {
        let p = usable(i)?;
        if i.lookup_code.is_empty() {
            return Err(need_code(&i.name));
        }
        if !p.captcha() || (p == Provider::Viettel && self.pass(session).await.is_some()) {
            return Ok(Challenge {
                ready: true,
                ..Default::default()
            });
        }
        let c = self.client()?;
        let (step, mut ch) = within(&i.name, self.open(&c, p, d, i)).await?;
        ch.id = uuid::Uuid::now_v7().to_string();
        let mut g = self.waiting.0.lock().await;
        g.retain(|_, s| {
            s.wait.take_if(|w| w.at.elapsed() > TTL);
            s.viettel.take_if(|v| v.until <= Instant::now());
            s.wait.is_some() || s.viettel.is_some()
        });
        g.entry(session.to_owned()).or_default().wait = Some(Wait {
            id: ch.id.clone(),
            invoice: invoice_key(d, &i.lookup_code),
            client: c,
            step,
            at: Instant::now(),
        });
        Ok(ch)
    }

    async fn pass(&self, session: &str) -> Option<(Client, String)> {
        let g = self.waiting.0.lock().await;
        let v = g
            .get(session)?
            .viettel
            .as_ref()
            .filter(|v| v.until > Instant::now())?;
        Some((v.client.clone(), v.token.clone()))
    }

    pub async fn pdf_after(
        &self,
        session: &str,
        d: &Doc<'_>,
        i: &TvanInfo,
        answer: Option<(&str, &str)>,
    ) -> Result<Pdf, AppError> {
        let p = usable(i)?;
        let Some((id, typed)) = answer else {
            let pass = if p == Provider::Viettel {
                self.pass(session).await
            } else {
                None
            };
            let (c, token) = pass.ok_or_else(|| again(&i.name))?;
            return within(&i.name, self.viettel_pdf(session, &c, &token, d, i)).await;
        };
        let typed = typed.trim();
        if typed.is_empty() || typed.chars().count() > 32 || typed.chars().any(char::is_control) {
            return Err(AppError::bad_request(
                "tvan_captcha_empty",
                "Chưa nhập mã xác nhận.",
            ));
        }
        let wait = self
            .waiting
            .0
            .lock()
            .await
            .get_mut(session)
            .and_then(|s| s.wait.take_if(|w| w.id == id))
            .filter(|w| w.at.elapsed() <= TTL && w.invoice == invoice_key(d, &i.lookup_code))
            .ok_or_else(|| {
                AppError::conflict(
                    "tvan_captcha_needed",
                    format!("Mã xác nhận của {} đã hết hạn. Nhập theo ảnh mới.", i.name),
                )
            })?;
        within(&i.name, self.answer(session, wait, typed, p, d, i)).await
    }

    async fn page(
        &self,
        c: &Client,
        p: Provider,
        name: &str,
        call: Call<'_>,
    ) -> Result<Reply, AppError> {
        self.send(
            c,
            p,
            name,
            Call {
                accept: if call.accept.is_empty() {
                    HTML
                } else {
                    call.accept
                },
                max: if call.max == 0 { MAX_PAGE } else { call.max },
                ..call
            },
        )
        .await
    }

    async fn picture(
        &self,
        c: &Client,
        p: Provider,
        name: &str,
        host: &str,
        path: String,
        referer: &str,
    ) -> Result<Challenge, AppError> {
        let call = Call {
            host,
            path,
            accept: "image/*,*/*;q=0.8",
            referer: Some(referer.to_owned()),
            max: MAX_IMAGE,
            ..Default::default()
        };
        let r = self.page(c, p, name, call).await?;
        http(name, &r, "lấy ảnh mã xác nhận")?;
        letters(&r.body).ok_or_else(|| changed(name))
    }

    async fn open(
        &self,
        c: &Client,
        p: Provider,
        d: &Doc<'_>,
        i: &TvanInfo,
    ) -> Result<(Step, Challenge), AppError> {
        let (name, code) = (i.name.as_str(), i.lookup_code.as_str());
        match p {
            Provider::Viettel => {
                let r = self
                    .page(
                        c,
                        p,
                        name,
                        Call {
                            host: VIETTEL,
                            path: format!("{VIETTEL_CAPTCHA}generate"),
                            accept: "application/json",
                            referer: Some(VIETTEL_PAGE.into()),
                            ..Default::default()
                        },
                    )
                    .await?;
                http(name, &r, "lấy ảnh mã xác nhận")?;
                let v: Value = serde_json::from_slice(&r.body).map_err(|_| changed(name))?;
                let img = |k: &str| {
                    v[k].as_str()
                        .and_then(|s| unb64(s.split_once("base64,").map_or(s, |x| x.1)))
                };
                let (Some(back), Some(piece), Some(token)) =
                    (img("backgroundUrl"), img("puzzleUrl"), v["token"].as_str())
                else {
                    return Err(changed(name));
                };
                let (Some(a), Some(b)) = (png_size(&back), png_size(&piece)) else {
                    return Err(changed(name));
                };
                let ch = Challenge {
                    kind: "slider",
                    image: format!("data:image/png;base64,{}", b64(&back)),
                    piece: format!("data:image/png;base64,{}", b64(&piece)),
                    width: a.0,
                    height: a.1,
                    piece_width: b.0,
                    piece_y: v["offsetY"]
                        .as_u64()
                        .and_then(|y| u32::try_from(y).ok())
                        .unwrap_or(0)
                        .min(a.1),
                    ..Default::default()
                };
                Ok((
                    Step::Viettel {
                        token: token.to_owned(),
                    },
                    ch,
                ))
            }
            Provider::EasyInvoice => {
                let host = easy_host(d.seller_tax_code, &i.link).ok_or_else(|| need_code(name))?;
                let page = format!("https://{host}/Search/Index");
                let r = self
                    .page(
                        c,
                        p,
                        name,
                        Call {
                            host: &host,
                            path: "/Search/Index".into(),
                            ..Default::default()
                        },
                    )
                    .await?;
                http(name, &r, "mở trang tra cứu")?;
                let ch = self
                    .picture(c, p, name, &host, "/Captcha/Show".into(), &page)
                    .await?;
                Ok((Step::Easy { host }, ch))
            }
            Provider::Vnpt => {
                let mut last = changed(name);
                for host in vnpt_hosts(d.seller_tax_code, &i.link) {
                    let path = if host.starts_with("portaltool") {
                        "/Portal/Index".to_owned()
                    } else {
                        format!("/?{}", form(&[("strFkey", code)]))
                    };
                    let page = format!("https://{host}{path}");
                    let r = match self
                        .page(
                            c,
                            p,
                            name,
                            Call {
                                host: &host,
                                path,
                                ..Default::default()
                            },
                        )
                        .await
                    {
                        Ok(r) if r.status.is_success() => r,
                        Ok(r) => {
                            last = down(format!(
                                "{name} trả mã lỗi {} khi mở trang tra cứu.",
                                r.status.as_u16()
                            ));
                            continue;
                        }
                        Err(e) => {
                            last = e;
                            continue;
                        }
                    };
                    let html = r.text();
                    let Some((action, token)) = vnpt_form(&html) else {
                        continue;
                    };
                    let ch = self
                        .picture(c, p, name, &host, "/Captcha/Show".into(), &page)
                        .await?;
                    return Ok((
                        Step::Vnpt {
                            host,
                            page,
                            action,
                            token,
                        },
                        ch,
                    ));
                }
                Err(last)
            }
            Provider::Pvoil => {
                let r = self
                    .page(
                        c,
                        p,
                        name,
                        Call {
                            host: PVOIL,
                            path: "/Invoice/Search".into(),
                            ..Default::default()
                        },
                    )
                    .await?;
                http(name, &r, "mở trang tra cứu")?;
                let ch = self
                    .picture(
                        c,
                        p,
                        name,
                        PVOIL,
                        "/Captcha/Show".into(),
                        &format!("https://{PVOIL}/Invoice/Search"),
                    )
                    .await?;
                Ok((Step::Pvoil, ch))
            }
            Provider::Fast => {
                let path = format!("/index.aspx?{}", form(&[("c", code)]));
                let referer = Some(format!("https://{FAST}{path}"));
                let r = self
                    .page(
                        c,
                        p,
                        name,
                        Call {
                            host: FAST,
                            path,
                            ..Default::default()
                        },
                    )
                    .await?;
                http(name, &r, "mở trang tra cứu")?;
                let r = self
                    .page(
                        c,
                        p,
                        name,
                        Call {
                            method: Method::POST,
                            host: FAST,
                            path: "/index.aspx/GetData".into(),
                            accept: "application/json, */*;q=0.1",
                            referer,
                            body: Some((JSON, "{}".into())),
                            ..Default::default()
                        },
                    )
                    .await?;
                http(name, &r, "lấy ảnh mã xác nhận")?;
                let v: Value = serde_json::from_slice(&r.body).map_err(|_| changed(name))?;
                let img = v["d"]
                    .as_str()
                    .and_then(|s| unb64(s.split_once("base64,").map_or(s, |x| x.1)));
                Ok((
                    Step::Fast,
                    img.and_then(|b| letters(&b)).ok_or_else(|| changed(name))?,
                ))
            }
            Provider::ThaiSon => {
                let r = self
                    .page(
                        c,
                        p,
                        name,
                        Call {
                            host: THAISON,
                            path: "/tra-cuu".into(),
                            ..Default::default()
                        },
                    )
                    .await?;
                http(name, &r, "mở trang tra cứu")?;
                let (token, src) = thaison_form(&r.text()).ok_or_else(|| changed(name))?;
                let ch = self
                    .picture(
                        c,
                        p,
                        name,
                        THAISON,
                        src,
                        &format!("https://{THAISON}/tra-cuu"),
                    )
                    .await?;
                Ok((Step::ThaiSon { token }, ch))
            }
            Provider::Plx => {
                let page = format!("https://{PLX}{PLX_FORM}");
                let r = self
                    .page(
                        c,
                        p,
                        name,
                        Call {
                            host: PLX,
                            path: PLX_FORM.into(),
                            ..Default::default()
                        },
                    )
                    .await?;
                http(name, &r, "mở trang tra cứu")?;
                let token = plx_form(&r.text()).ok_or_else(|| changed(name))?;
                Ok((
                    Step::Plx { token },
                    self.picture(c, p, name, PLX, "/Captcha/Show".into(), &page)
                        .await?,
                ))
            }
            Provider::Abp(host) => {
                let v = self
                    .abp(c, p, name, host, "TraCuuHoaDon/RefreshCaptcha", json!({}))
                    .await?;
                let key = scalar(&v["key"])
                    .filter(|k| !k.is_empty())
                    .ok_or_else(|| changed(name))?;
                let img = v["image"]
                    .as_str()
                    .and_then(|s| unb64(s.split_once("base64,").map_or(s, |x| x.1)));
                Ok((
                    Step::Abp { host, key },
                    img.and_then(|b| letters(&b)).ok_or_else(|| changed(name))?,
                ))
            }
            _ => Err(again(name)),
        }
    }

    async fn answer(
        &self,
        session: &str,
        w: Wait,
        typed: &str,
        p: Provider,
        d: &Doc<'_>,
        i: &TvanInfo,
    ) -> Result<Pdf, AppError> {
        let (c, name, code) = (&w.client, i.name.as_str(), i.lookup_code.as_str());
        match w.step {
            Step::Viettel { token } => {
                let x: u32 = typed
                    .parse()
                    .ok()
                    .filter(|x| *x <= 4000)
                    .ok_or_else(|| wrong(name))?;
                let r = self
                    .page(
                        c,
                        p,
                        name,
                        Call {
                            method: Method::POST,
                            host: VIETTEL,
                            path: format!("{VIETTEL_CAPTCHA}verify"),
                            accept: "application/json",
                            referer: Some(VIETTEL_PAGE.into()),
                            body: Some((JSON, json!({ "token": token, "offsetX": x }).to_string())),
                            ..Default::default()
                        },
                    )
                    .await?;
                if matches!(r.status.as_u16(), 400 | 401 | 403 | 422) {
                    return Err(wrong(name));
                }
                http(name, &r, "kiểm mã xác nhận")?;
                let v: Value = serde_json::from_slice(&r.body).map_err(|_| changed(name))?;
                let token = match v["token"].as_str() {
                    Some(t) if v["success"] == Value::Bool(true) && !t.is_empty() => t.to_owned(),
                    _ => return Err(wrong(name)),
                };
                let secs = ["expiresIn", "expireIn", "ttl"]
                    .iter()
                    .find_map(|k| v[*k].as_u64())
                    .map_or(TTL, Duration::from_secs)
                    .min(TTL * 6);
                self.waiting
                    .0
                    .lock()
                    .await
                    .entry(session.to_owned())
                    .or_default()
                    .viettel = Some(Pass {
                    client: c.clone(),
                    token: token.clone(),
                    until: Instant::now() + secs,
                });
                self.viettel_pdf(session, c, &token, d, i).await
            }
            Step::Easy { host } => self.easy(c, &host, typed, d, i).await,
            Step::Vnpt {
                host,
                page,
                action,
                token,
            } => {
                self.vnpt(c, (&host, page, action, &token), typed, d, i)
                    .await
            }
            Step::Pvoil => self.pvoil(c, typed, d, i).await,
            Step::Plx { token } => self.plx(c, &token, typed, d, i).await,
            Step::Abp { host, key } => {
                let ask = json!({ "key": key, "captcha": typed, "doanhNghiep_MST": d.seller_tax_code.trim(), "maSoBiMat": code });
                let v = self
                    .abp(c, p, name, host, "TraCuuHoaDon/TraCuu", ask)
                    .await?;
                match v["status"].as_i64() {
                    Some(1) => {
                        let shown = v["hoaDon"]["mau_KyHieu"]
                            .as_str()
                            .unwrap_or_default()
                            .trim()
                            .to_uppercase();
                        let want = d.series.trim().to_uppercase();
                        let series = !shown.is_empty() && !want.is_empty();
                        if series && !shown.contains(&want) {
                            return Err(mismatch(name));
                        }
                        let bytes = pdf_in_json(&v["filePdf"], 0).ok_or_else(|| changed(name))?;
                        Ok(Pdf {
                            bytes,
                            matched: Match {
                                series,
                                ..Default::default()
                            },
                        })
                    }
                    Some(2) => Err(wrong(name)),
                    Some(3) => Err(not_found(name)),
                    _ => Err(changed(name)),
                }
            }
            Step::Fast => self.fast(c, typed, d, i).await,
            Step::ThaiSon { token } => {
                let r = self
                    .page(
                        c,
                        p,
                        name,
                        Call {
                            method: Method::POST,
                            host: THAISON,
                            path: "/tra-cuu".into(),
                            origin: true,
                            referer: Some(format!("https://{THAISON}/tra-cuu")),
                            body: Some((
                                FORM,
                                form(&[
                                    ("MaNhanHoaDon", code),
                                    ("CaptchaDeText", &token),
                                    ("CaptchaInputText", typed),
                                ]),
                            )),
                            ..Default::default()
                        },
                    )
                    .await?;
                http(name, &r, "tra cứu")?;
                let html = r.text();
                let links = thaison_links(&html, code);
                if links.is_empty() {
                    return Err(if said_wrong(&visible(&html)) {
                        wrong(name)
                    } else {
                        unclear(name)
                    });
                }
                let mut last = changed(name);
                for path in links {
                    let r = self
                        .page(
                            c,
                            p,
                            name,
                            Call {
                                host: THAISON,
                                path,
                                accept: "application/pdf,text/html;q=0.9,*/*;q=0.8",
                                referer: Some(format!("https://{THAISON}/tra-cuu")),
                                max: MAX_PDF,
                                ..Default::default()
                            },
                        )
                        .await?;
                    match pdf_of(r, name) {
                        Ok(b) => return Ok(b),
                        Err(e) => last = e,
                    }
                }
                Err(last)
            }
        }
    }
}
