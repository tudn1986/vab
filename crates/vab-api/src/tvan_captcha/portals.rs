use super::*;

impl Tvan {
    pub(super) async fn abp(
        &self,
        c: &Client,
        p: Provider,
        name: &str,
        host: &str,
        what: &str,
        ask: Value,
    ) -> Result<Value, AppError> {
        let r = self
            .page(
                c,
                p,
                name,
                Call {
                    method: Method::POST,
                    host,
                    path: format!("/api/services/hddt/{what}"),
                    accept: "application/json, text/plain, */*",
                    body: Some((JSON, ask.to_string())),
                    max: MAX_PDF / 3 * 4 + MAX_PAGE,
                    ..Default::default()
                },
            )
            .await?;
        http(name, &r, "tra cứu")?;
        let v: Value = serde_json::from_slice(&r.body).map_err(|_| changed(name))?;
        if v["success"] == Value::Bool(true) {
            Ok(v["result"].clone())
        } else {
            Err(changed(name))
        }
    }

    pub(super) async fn plx(
        &self,
        c: &Client,
        token: &str,
        typed: &str,
        d: &Doc<'_>,
        i: &TvanInfo,
    ) -> Result<Pdf, AppError> {
        let (p, name, page) = (
            Provider::Plx,
            i.name.as_str(),
            format!("https://{PLX}{PLX_FORM}"),
        );
        let post = |path: &str, body: String, ajax: bool| Call {
            method: Method::POST,
            host: PLX,
            path: path.to_owned(),
            accept: if ajax {
                "application/json, */*; q=0.1"
            } else {
                HTML
            },
            origin: true,
            referer: Some(page.clone()),
            body: Some((FORM, body)),
            ajax,
            ..Default::default()
        };
        let body = form(&[
            ("__RequestVerificationToken", token),
            ("tab", "content1"),
            ("strFkey", &i.lookup_code),
            ("captch", typed),
            ("submit", "Tìm kiếm"),
        ]);
        let r = self.page(c, p, name, post(PLX_FORM, body, false)).await?;
        http(name, &r, "tra cứu")?;
        let html = r.text();
        let found = quoted::<1>(&html, "ajxCall4Portal1")
            .or_else(|| quoted(&html, "ajxCall4Portal"))
            .or_else(|| quoted(&html, "download"));
        let Some([check]) = found else {
            return Err(if said_wrong(&visible(&html)) {
                wrong(name)
            } else {
                unclear(name)
            });
        };
        let body = form(&[("checkCode", &check)]);
        let r = self
            .page(
                c,
                p,
                name,
                post("/SearchInvoicebycode/ajxPreview/", body.clone(), true),
            )
            .await?;
        http(name, &r, "lấy bản thể hiện")?;
        let v: Value = serde_json::from_slice(&r.body).map_err(|_| changed(name))?;
        let matched = check_text(name, d, v["str"].as_str().ok_or_else(|| changed(name))?)?;
        Ok(self
            .fetch_pdf(
                c,
                p,
                name,
                PLX,
                format!("/SearchInvoicebycode/Download/?{body}"),
                &page,
            )
            .await?
            .with(matched))
    }

    pub(super) async fn viettel_pdf(
        &self,
        session: &str,
        c: &Client,
        token: &str,
        d: &Doc<'_>,
        i: &TvanInfo,
    ) -> Result<Pdf, AppError> {
        let (name, seller) = (i.name.as_str(), d.seller_tax_code.trim());
        let r = self
            .page(
                c,
                Provider::Viettel,
                name,
                Call {
                    method: Method::POST,
                    host: VIETTEL,
                    path: format!("/api/services/einvoicequery/sync/utility/downloadPDF?{}", form(&[("taxCode", seller)])),
                    accept: "application/pdf, application/json, */*",
                    referer: Some(VIETTEL_PAGE.into()),
                    body: Some((
                        JSON,
                        json!({ "supplierTaxCode": seller, "reservationCode": i.lookup_code, "recaptcha": token }).to_string(),
                    )),
                    max: MAX_PDF,
                    ..Default::default()
                },
            )
            .await?;
        if matches!(r.status.as_u16(), 401 | 403 | 419 | 422) {
            if let Some(s) = self.waiting.0.lock().await.get_mut(session) {
                s.viettel = None;
            }
            return Err(again(name));
        }
        http(name, &r, "tải PDF")?;
        if let Ok(v) = serde_json::from_slice::<Value>(&r.body) {
            return [
                "data",
                "file",
                "fileData",
                "pdf",
                "pdfData",
                "content",
                "fileToBytes",
            ]
            .iter()
            .filter_map(|k| deep(&v, &[k], 0))
            .filter_map(|s| unb64(&s))
            .find(|b| b.starts_with(b"%PDF-"))
            .map(|bytes| Pdf {
                bytes,
                matched: Match::default(),
            })
            .ok_or_else(|| unclear(name));
        }
        pdf_of(r, name)
    }

    pub(super) async fn pvoil(
        &self,
        c: &Client,
        typed: &str,
        d: &Doc<'_>,
        i: &TvanInfo,
    ) -> Result<Pdf, AppError> {
        let (p, name, page) = (
            Provider::Pvoil,
            i.name.as_str(),
            format!("https://{PVOIL}/Invoice/Search"),
        );
        let post = |path: &str, body: String, ajax: bool| Call {
            method: Method::POST,
            host: PVOIL,
            path: path.to_owned(),
            accept: if ajax {
                "application/json,*/*;q=0.8"
            } else {
                HTML
            },
            origin: true,
            referer: Some(page.clone()),
            body: Some((FORM, body)),
            ajax,
            ..Default::default()
        };
        let body = form(&[("TT78", "true"), ("key", &i.lookup_code), ("captch", typed)]);
        let r = self
            .page(c, p, name, post("/Invoice/Search", body, false))
            .await?;
        http(name, &r, "tra cứu")?;
        let html = r.text();
        let Some([id, pattern]) = quoted(&html, "ajxCall4Portal") else {
            return Err(if said_wrong(&visible(&html)) {
                wrong(name)
            } else {
                unclear(name)
            });
        };
        let r = self
            .page(
                c,
                p,
                name,
                post(
                    "/Invoice/InvPreview/",
                    form(&[("invid", &id), ("pattern", &pattern)]),
                    true,
                ),
            )
            .await?;
        http(name, &r, "lấy bản thể hiện")?;
        let v: Value = serde_json::from_slice(&r.body).map_err(|_| changed(name))?;
        let matched = check_text(name, d, v["data"].as_str().ok_or_else(|| changed(name))?)?;
        let path = format!(
            "/Invoice/DownloadPDF?{}",
            form(&[("id", &id), ("pattern", &pattern)])
        );
        Ok(self
            .fetch_pdf(c, p, name, PVOIL, path, &page)
            .await?
            .with(matched))
    }

    pub(super) async fn fetch_pdf(
        &self,
        c: &Client,
        p: Provider,
        name: &str,
        host: &str,
        path: String,
        referer: &str,
    ) -> Result<Pdf, AppError> {
        let accept = "application/pdf,application/octet-stream,*/*";
        let r = self
            .page(
                c,
                p,
                name,
                Call {
                    host,
                    path,
                    accept,
                    referer: Some(referer.to_owned()),
                    max: MAX_PDF,
                    ..Default::default()
                },
            )
            .await?;
        pdf_of(r, name)
    }

    pub(super) async fn vnpt(
        &self,
        c: &Client,
        (host, page, action, token): (&str, String, &str, &str),
        typed: &str,
        d: &Doc<'_>,
        i: &TvanInfo,
    ) -> Result<Pdf, AppError> {
        let (p, name, code) = (Provider::Vnpt, i.name.as_str(), i.lookup_code.as_str());
        let post = |path: &str, body: String, ajax: bool| Call {
            method: Method::POST,
            host,
            path: path.to_owned(),
            accept: if ajax {
                "application/json, text/javascript, */*; q=0.01"
            } else {
                HTML
            },
            origin: true,
            referer: Some(page.clone()),
            body: Some((FORM, body)),
            ajax,
            ..Default::default()
        };
        let body = if action == VNPT_HOME {
            form(&[
                ("__RequestVerificationToken", token),
                ("isHomepage", "true"),
                ("strFkey", code),
                ("captch", typed),
            ])
        } else {
            form(&[
                ("__RequestVerificationToken", token),
                ("slTracuu", "0"),
                ("Fkey", code),
                ("captch", typed),
                ("checkInvType", "0"),
            ])
        };
        let r = self.page(c, p, name, post(action, body, false)).await?;
        http(name, &r, "tra cứu")?;
        let html = r.text();
        let (path, matched) = if let Some([check]) = quoted(&html, "ajxCall4Portal") {
            let r = self
                .page(
                    c,
                    p,
                    name,
                    post(
                        "/HomeNoLogin/ajxPreview/",
                        form(&[("checkCode", &check), ("fkey", code), ("nameCus", "")]),
                        true,
                    ),
                )
                .await?;
            http(name, &r, "lấy bản thể hiện")?;
            let v: Value = serde_json::from_slice(&r.body).map_err(|_| changed(name))?;
            let matched = check_text(name, d, v["str"].as_str().ok_or_else(|| changed(name))?)?;
            (
                format!(
                    "/HomeNoLogin/downloadPDF?{}",
                    form(&[("checkCode", &check), ("fkey", code), ("nameCus", "")])
                ),
                matched,
            )
        } else if let Some([id, pattern, com]) = quoted(&html, "showDetailInv") {
            let body = form(&[
                ("idInvoice", &id),
                ("pattern", &pattern),
                ("comId", &com),
                ("fkey", code),
            ]);
            let r = self
                .page(c, p, name, post("/Share/ajxPreviewv2", body, true))
                .await?;
            http(name, &r, "lấy bản thể hiện")?;
            let v: Value = serde_json::from_slice(&r.body).map_err(|_| changed(name))?;
            let matched = check_text(name, d, v["result"].as_str().ok_or_else(|| changed(name))?)?;
            let check = scalar(&v["checkCode"]).ok_or_else(|| changed(name))?;
            (
                format!(
                    "/Share/DownloadPDF?{}",
                    form(&[("pattern", &pattern), ("comid", &com), ("id", &check)])
                ),
                matched,
            )
        } else {
            return Err(if said_wrong(&visible(&html)) {
                wrong(name)
            } else {
                unclear(name)
            });
        };
        Ok(self
            .fetch_pdf(c, p, name, host, path, &page)
            .await?
            .with(matched))
    }

    pub(super) async fn fast(
        &self,
        c: &Client,
        typed: &str,
        d: &Doc<'_>,
        i: &TvanInfo,
    ) -> Result<Pdf, AppError> {
        let (p, name) = (Provider::Fast, i.name.as_str());
        let referer = format!(
            "https://{FAST}/index.aspx?{}",
            form(&[("c", &i.lookup_code)])
        );
        let query = form(&[
            ("p", &b64(i.lookup_code.as_bytes())),
            ("t", "2"),
            ("c", typed),
            ("r", "1"),
        ]);
        let r = self
            .page(
                c,
                p,
                name,
                Call {
                    method: Method::POST,
                    host: FAST,
                    path: format!("{FAST_QUERY}?{query}"),
                    accept: "application/json, text/javascript, */*; q=0.01",
                    referer: Some(referer.clone()),
                    body: Some((JSON, String::new())),
                    ..Default::default()
                },
            )
            .await?;
        http(name, &r, "tra cứu")?;
        let v: Value = serde_json::from_slice(&r.body).map_err(|_| changed(name))?;
        let one = |k: &str| scalar(&v[0][k]).unwrap_or_default();
        if one("error") != "1" {
            return Err(if v[0].is_object() {
                unclear(name)
            } else {
                changed(name)
            });
        }
        let (number, file) = (one("invoice"), one("fileName"));
        if number.is_empty() || file.is_empty() {
            return Err(changed(name));
        }
        let matched = check(name, d, "", "", &number)?;
        let query = form(&[
            ("p", &b64(file.as_bytes())),
            ("t", "4"),
            ("c", typed),
            ("n", &number),
            ("r", "2"),
        ]);
        Ok(self
            .fetch_pdf(c, p, name, FAST, format!("{FAST_QUERY}?{query}"), &referer)
            .await?
            .with(matched))
    }

    pub(super) async fn easy(
        &self,
        c: &Client,
        host: &str,
        typed: &str,
        d: &Doc<'_>,
        i: &TvanInfo,
    ) -> Result<Pdf, AppError> {
        let (p, name) = (Provider::EasyInvoice, i.name.as_str());
        let post = |path: &str, referer: &str, body: String, ajax: bool| Call {
            method: Method::POST,
            host,
            path: path.to_owned(),
            accept: if ajax { "*/*" } else { HTML },
            origin: true,
            referer: Some(format!("https://{host}{referer}")),
            body: Some((FORM, body)),
            ajax,
            ..Default::default()
        };
        let body = form(&[
            ("typeSearch", ""),
            ("FKey", &i.lookup_code),
            ("Capcha", typed),
        ]);
        let r = self
            .page(
                c,
                p,
                name,
                post("/Search/Search", "/Search/Index", body, false),
            )
            .await?;
        http(name, &r, "tra cứu")?;
        let html = r.text();
        let Some(found) = easy_result(&html) else {
            let says = by_id(&tags(&html), "msg").unwrap_or_default();
            return Err(if said_wrong(&says) {
                wrong(name)
            } else {
                unclear(name)
            });
        };
        let matched = check_text(name, d, &found.html)?;
        let shown = b64(easy_pages(&found).as_bytes());
        let mut body = vec![("token", found.token.as_str()), ("html", shown.as_str())];
        let path = if found.plain {
            body.push(("isImage", "false"));
            "/Invoice/DownloadFileFromHtml"
        } else {
            "/Invoice/DownloadPdfAndFileAttachFromAvailableHtml"
        };
        let r = self
            .page(c, p, name, post(path, "/Search/Search", form(&body), true))
            .await?;
        http(name, &r, "tạo tệp PDF")?;
        let v: Value = serde_json::from_slice(&r.body).map_err(|_| changed(name))?;
        let (Some(guid), Some(file)) = (
            deep(&v, &["fileGuid", "guid"], 0),
            deep(&v, &["fileName"], 0),
        ) else {
            return Err(down(format!(
                "{name} không tạo được tệp PDF của hóa đơn này."
            )));
        };
        if guid.len() > 128
            || !guid.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            || file.len() > 255
        {
            return Err(changed(name));
        }
        let r = self
            .page(
                c,
                p,
                name,
                Call {
                    host,
                    path: format!(
                        "/Invoice/Download?{}",
                        form(&[("fileGuid", &guid), ("fileName", &file)])
                    ),
                    accept: "application/zip,application/pdf,application/octet-stream,*/*",
                    referer: Some(format!("https://{host}/Search/Search")),
                    max: MAX_PDF,
                    ..Default::default()
                },
            )
            .await?;
        if r.status.is_success() && r.body.starts_with(b"PK") {
            return pdf_in_zip(&r.body, &file)
                .map(|bytes| Pdf { bytes, matched })
                .ok_or_else(|| changed(name));
        }
        pdf_of(Reply { matched, ..r }, name)
    }
}
