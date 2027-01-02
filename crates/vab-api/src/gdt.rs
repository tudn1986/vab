use reqwest::header::{HeaderMap, HeaderValue};
use reqwest::{Client, Method, StatusCode};
use serde_json::Value;
use std::collections::HashMap;
use std::io::Read;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;
use vab_app::AppError;

pub const ORIGIN: &str = "https://hoadondientu.gdt.gov.vn";
const IDLE: Duration = Duration::from_secs(25 * 60);
const CAPTCHA_TTL: Duration = Duration::from_secs(5 * 60);
const MAX_JSON: usize = 20 * 1024 * 1024;
const MAX_PACKAGE: usize = 50 * 1024 * 1024;

struct Session {
    client: Client,
    challenge: Option<(String, Instant)>,
    token: Option<String>,
    username: String,
    last_used: Instant,
}

pub struct Gdt {
    sessions: Mutex<HashMap<String, Session>>,
    origin: String,
}

impl Default for Gdt {
    fn default() -> Self {
        Gdt {
            sessions: Mutex::default(),
            origin: ORIGIN.to_owned(),
        }
    }
}

pub struct ListPage {
    pub items: Vec<Value>,
    pub total: i64,
    pub next: Option<String>,
}

pub struct Locator<'a> {
    pub seller_tax_code: &'a str,
    pub form_no: &'a str,
    pub series: &'a str,
    pub number: &'a str,
}

fn login_required() -> AppError {
    AppError::conflict(
        "gdt_login_required",
        "Chưa đăng nhập Cổng hóa đơn điện tử, hoặc phiên đã hết hạn. Hãy đăng nhập lại bằng tài khoản của Cổng.",
    )
}

fn portal_message(bytes: &[u8]) -> Option<String> {
    let v: Value = serde_json::from_slice(bytes).ok()?;
    let m = v.get("message").and_then(Value::as_str)?;
    let m: String = m.chars().filter(|c| !c.is_control()).take(300).collect();
    let m = m.trim();
    (!m.is_empty()).then(|| m.to_owned())
}

fn refusal_code(said: Option<&str>) -> &'static str {
    let s = said.unwrap_or("").to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| s.contains(w));
    if has(&["mật khẩu", "tài khoản", "tên đăng nhập", "password"]) {
        "gdt_login_failed"
    } else if has(&["captcha", "mã xác nhận", "mã xác thực"]) {
        "gdt_captcha_wrong"
    } else if has(&["đã bị chặn", "hành vi không hợp lệ"]) {
        "gdt_blocked"
    } else {
        "gdt_login_failed"
    }
}

fn upstream(msg: impl Into<String>) -> AppError {
    AppError::conflict("gdt_unavailable", msg)
}

fn user_agent() -> String {
    std::env::var("VAB_GDT_USER_AGENT")
        .ok()
        .filter(|s| !s.trim().is_empty() && s.is_ascii())
        .unwrap_or_else(|| {
            format!(
                "Mozilla/5.0 (compatible; VAB-AccountingBook/{})",
                env!("CARGO_PKG_VERSION")
            )
        })
}

const GDT_CHAIN_PEM: &str = include_str!("../certs/gsgccr46ovtlsca2025.pem");

fn extra_roots() -> Vec<reqwest::Certificate> {
    let mut out = Vec::new();
    if let Ok(c) = reqwest::Certificate::from_pem(GDT_CHAIN_PEM.as_bytes()) {
        out.push(c);
    }
    if let Some(p) = std::env::var("VAB_GDT_CA_FILE")
        .ok()
        .filter(|p| !p.trim().is_empty())
        && let Ok(pem) = std::fs::read(p.trim())
        && let Ok(c) = reqwest::Certificate::from_pem(&pem)
    {
        out.push(c);
    }
    out
}

fn new_client() -> Result<Client, AppError> {
    let mut b = Client::builder()
        .cookie_store(true)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(40))
        .user_agent(user_agent());
    for c in extra_roots() {
        b = b.add_root_certificate(c);
    }
    b.build()
        .map_err(|_| upstream("Không khởi tạo được kết nối tới Cổng hóa đơn điện tử."))
}

fn pct(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn headers(token: Option<&str>, action: Option<&str>) -> Result<HeaderMap, AppError> {
    let mut h = HeaderMap::new();
    let mut put = |k: &'static str, v: &str| -> Result<(), AppError> {
        h.insert(
            k,
            HeaderValue::from_str(v)
                .map_err(|_| upstream("Tiêu đề yêu cầu tới Cổng không hợp lệ."))?,
        );
        Ok(())
    };
    put("accept", "application/json, text/plain, */*")?;
    put("accept-language", "vi")?;
    put("referer", &format!("{ORIGIN}/vn/tra-cuu/tra-cuu-hoa-don"))?;
    put("end-point", "/tra-cuu/tra-cuu-hoa-don")?;
    put("request-id", &uuid::Uuid::now_v7().to_string())?;
    if let Some(t) = token {
        put("authorization", &format!("Bearer {t}"))?;
    }
    if let Some(a) = action {
        put("action", &pct(a))?;
    }
    Ok(h)
}

fn clean(v: &str, what: &str) -> Result<String, AppError> {
    let t = v.trim();
    if t.contains([';', '=', '\r', '\n', '&']) {
        return Err(AppError::bad_request(
            "gdt_bad_param",
            format!("{what} chứa ký tự không được phép."),
        ));
    }
    Ok(t.to_owned())
}

fn portal_date(iso: &str, end: bool) -> Result<String, AppError> {
    let b = iso.as_bytes();
    let ok = b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && iso
            .chars()
            .enumerate()
            .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit());
    if !ok {
        return Err(AppError::bad_request(
            "gdt_bad_date",
            "Ngày truy vấn phải có dạng năm-tháng-ngày.",
        ));
    }
    Ok(format!(
        "{}/{}/{}T{}",
        &iso[8..10],
        &iso[5..7],
        &iso[0..4],
        if end { "23:59:59" } else { "00:00:00" }
    ))
}

fn captcha_image(content: &str) -> Result<String, AppError> {
    let c = content.trim();
    let bad = || upstream("Ảnh CAPTCHA của Cổng không đúng định dạng hoặc không an toàn.");
    if c.starts_with("<svg") {
        let l = c.to_lowercase();
        if c.len() > 512 * 1024
            || [
                "<script",
                "<foreignobject",
                "<iframe",
                "<object",
                "<embed",
                "javascript:",
                "href=",
                "src=",
            ]
            .iter()
            .any(|k| l.contains(k))
            || l.contains(" onload")
            || l.contains(" onerror")
            || l.contains(" onclick")
        {
            return Err(bad());
        }
        return Ok(format!("data:image/svg+xml;base64,{}", b64(c.as_bytes())));
    }
    if let Some(rest) = c
        .strip_prefix("data:image/png;base64,")
        .or_else(|| c.strip_prefix("data:image/jpeg;base64,"))
    {
        if rest.len() <= 1024 * 1024
            && rest
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='))
        {
            return Ok(c.to_owned());
        }
        return Err(bad());
    }
    if c.len() <= 1024 * 1024
        && c.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='))
    {
        return Ok(format!("data:image/png;base64,{c}"));
    }
    Err(bad())
}

pub(crate) fn b64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for ch in data.chunks(3) {
        let n = (u32::from(ch[0]) << 16)
            | (u32::from(*ch.get(1).unwrap_or(&0)) << 8)
            | u32::from(*ch.get(2).unwrap_or(&0));
        out.push(char::from(T[(n >> 18) as usize & 63]));
        out.push(char::from(T[(n >> 12) as usize & 63]));
        out.push(if ch.len() > 1 {
            char::from(T[(n >> 6) as usize & 63])
        } else {
            '='
        });
        out.push(if ch.len() > 2 {
            char::from(T[n as usize & 63])
        } else {
            '='
        });
    }
    out
}

#[allow(clippy::too_many_arguments)]
async fn send(
    origin: &str,
    client: &Client,
    method: Method,
    path: &str,
    query: &[(&str, String)],
    token: Option<&str>,
    action: Option<&str>,
    body: Option<Value>,
    max: usize,
) -> Result<(StatusCode, Vec<u8>), AppError> {
    if !path.starts_with("/api/") {
        return Err(upstream("Đường dẫn Cổng không hợp lệ."));
    }
    let mut rb = client
        .request(method, format!("{origin}{path}"))
        .headers(headers(token, action)?);
    if !query.is_empty() {
        rb = rb.query(query);
    }
    if let Some(b) = body {
        rb = rb.json(&b);
    }
    let resp = rb.send().await.map_err(|e| {
        let what = format!("{e:?}").to_lowercase();
        if e.is_timeout() {
            upstream("Cổng hóa đơn điện tử không phản hồi kịp thời.")
        } else if what.contains("certificate") || what.contains("certverification") || what.contains("invalidcert") {
            upstream(
                "Không thiết lập được kết nối an toàn với Cổng: không kiểm chứng được chứng thư của Cổng. Cổng có thể đã \
                 đổi chứng thư; người quản trị chỉ chứng thư trung gian mới qua biến môi trường VAB_GDT_CA_FILE.",
            )
        } else if e.is_connect() {
            upstream("Không kết nối được Cổng hóa đơn điện tử: kiểm tra mạng và tường lửa của máy chủ VAB.")
        } else {
            upstream("Lỗi khi gọi Cổng hóa đơn điện tử.")
        }
    })?;
    let status = resp.status();
    if let Some(len) = resp.content_length()
        && len as usize > max
    {
        return Err(upstream("Cổng trả dữ liệu quá lớn."));
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|_| upstream("Cổng ngắt kết nối khi đang trả dữ liệu."))?;
    if bytes.len() > max {
        return Err(upstream("Cổng trả dữ liệu quá lớn."));
    }
    Ok((status, bytes.to_vec()))
}

fn json_of(status: StatusCode, bytes: &[u8]) -> Result<Value, AppError> {
    if !status.is_success() {
        return Err(upstream(format!(
            "Cổng trả mã lỗi {} cho yêu cầu này.",
            status.as_u16()
        )));
    }
    serde_json::from_slice(bytes).map_err(|_| upstream("Cổng không trả JSON hợp lệ."))
}

impl Gdt {
    #[cfg(test)]
    pub(crate) fn at(origin: &str) -> Self {
        Gdt {
            sessions: Mutex::default(),
            origin: origin.to_owned(),
        }
    }

    async fn with<T>(
        &self,
        key: &str,
        f: impl AsyncFnOnce(&Client, &str) -> Result<T, AppError>,
    ) -> Result<T, AppError> {
        let (client, token) = {
            let mut g = self.sessions.lock().await;
            g.retain(|_, s| s.last_used.elapsed() < IDLE);
            let s = g.get_mut(key).ok_or_else(login_required)?;
            let t = s.token.clone().ok_or_else(login_required)?;
            s.last_used = Instant::now();
            (s.client.clone(), t)
        };
        match f(&client, &token).await {
            Err(e) if e.code == "gdt_session_expired" => {
                self.sessions.lock().await.remove(key);
                Err(login_required())
            }
            r => r,
        }
    }

    pub async fn captcha(&self, key: &str) -> Result<String, AppError> {
        let client = new_client()?;
        let (st, bytes) = send(
            &self.origin,
            &client,
            Method::GET,
            "/api/captcha",
            &[],
            None,
            None,
            None,
            MAX_JSON,
        )
        .await?;
        let v = json_of(st, &bytes)?;
        let ckey = v
            .get("key")
            .or_else(|| v.get("ckey"))
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty() && s.len() <= 4096)
            .ok_or_else(|| upstream("Cổng không trả khóa CAPTCHA."))?
            .to_owned();
        let img = captcha_image(
            v.get("content")
                .or_else(|| v.get("image"))
                .or_else(|| v.get("captchaImage"))
                .and_then(Value::as_str)
                .ok_or_else(|| upstream("Cổng không trả ảnh CAPTCHA."))?,
        )?;
        let mut g = self.sessions.lock().await;
        g.retain(|_, s| s.last_used.elapsed() < IDLE);
        g.insert(
            key.to_owned(),
            Session {
                client,
                challenge: Some((ckey, Instant::now())),
                token: None,
                username: String::new(),
                last_used: Instant::now(),
            },
        );
        Ok(img)
    }

    pub async fn login(
        &self,
        key: &str,
        username: &str,
        password: &str,
        captcha: &str,
    ) -> Result<String, AppError> {
        let (client, ckey) = {
            let mut g = self.sessions.lock().await;
            let s = g.get_mut(key).ok_or_else(|| {
                AppError::conflict(
                    "gdt_captcha_missing",
                    "Hãy lấy ảnh CAPTCHA trước khi đăng nhập.",
                )
            })?;
            let (ckey, at) = s.challenge.take().ok_or_else(|| {
                AppError::conflict("gdt_captcha_missing", "CAPTCHA đã dùng; hãy lấy ảnh mới.")
            })?;
            if at.elapsed() > CAPTCHA_TTL {
                return Err(AppError::conflict(
                    "gdt_captcha_expired",
                    "CAPTCHA đã hết hạn; hãy lấy ảnh mới.",
                ));
            }
            (s.client.clone(), ckey)
        };
        let u = username.trim();
        if u.is_empty() || password.is_empty() || captcha.trim().is_empty() {
            return Err(AppError::bad_request(
                "gdt_login_fields",
                "Nhập tên đăng nhập (mã số thuế), mật khẩu và mã CAPTCHA.",
            ));
        }
        let body = serde_json::json!({ "username": u, "password": password, "cvalue": captcha.trim(), "ckey": ckey });
        let (st, bytes) = send(
            &self.origin,
            &client,
            Method::POST,
            "/api/security-taxpayer/authenticate",
            &[],
            None,
            None,
            Some(body),
            MAX_JSON,
        )
        .await?;
        if st == StatusCode::UNAUTHORIZED
            || st == StatusCode::FORBIDDEN
            || st == StatusCode::BAD_REQUEST
        {
            let said = portal_message(&bytes);
            tracing::warn!(status = st.as_u16(), message = %said.as_deref().unwrap_or(""), "Cổng từ chối đăng nhập");
            return Err(AppError::conflict(
                refusal_code(said.as_deref()),
                match said {
                    Some(m) => format!("Cổng từ chối đăng nhập (mã {}): {m}", st.as_u16()),
                    None => format!(
                        "Cổng từ chối đăng nhập (mã {}): kiểm tra mã số thuế, mật khẩu và CAPTCHA (lấy ảnh mới nếu nhập sai).",
                        st.as_u16()
                    ),
                },
            ));
        }
        let v = json_of(st, &bytes)?;
        let token = v
            .get("token")
            .and_then(Value::as_str)
            .filter(|t| !t.is_empty() && t.len() <= 16 * 1024 && !t.contains(['\r', '\n']))
            .ok_or_else(|| upstream("Cổng không trả phiên đăng nhập hợp lệ."))?
            .to_owned();
        let mut g = self.sessions.lock().await;
        if let Some(s) = g.get_mut(key) {
            s.token = Some(token);
            s.username = u.to_owned();
            s.last_used = Instant::now();
        }
        Ok(u.to_owned())
    }

    pub async fn status(&self, key: &str) -> Option<String> {
        let mut g = self.sessions.lock().await;
        g.retain(|_, s| s.last_used.elapsed() < IDLE);
        g.get(key)
            .filter(|s| s.token.is_some())
            .map(|s| s.username.clone())
    }

    pub async fn logout(&self, key: &str) {
        self.sessions.lock().await.remove(key);
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn list_page(
        &self,
        key: &str,
        direction: &str,
        portal: &str,
        status: &str,
        from: &str,
        to: &str,
        cursor: Option<&str>,
    ) -> Result<ListPage, AppError> {
        let path = match (direction, portal) {
            ("purchase", "pos") => "/api/sco-query/invoices/purchase",
            ("purchase", _) => "/api/query/invoices/purchase",
            ("sold", "pos") => {
                return Err(AppError::bad_request(
                    "gdt_pos_sold",
                    "Danh sách bán ra của hóa đơn máy tính tiền chưa được xác minh.",
                ));
            }
            ("sold", _) => "/api/query/invoices/sold",
            _ => {
                return Err(AppError::bad_request(
                    "gdt_direction",
                    "Hướng phải là purchase hoặc sold.",
                ));
            }
        };
        let mut search = format!(
            "tdlap=ge={};tdlap=le={}",
            portal_date(from, false)?,
            portal_date(to, true)?
        );
        let st = clean(status, "Trạng thái")?;
        if !st.is_empty() && st != "*" {
            search.push_str(&format!(";ttxly=={st}"));
        }
        let mut query = vec![
            ("sort", "tdlap:desc".to_owned()),
            ("size", "15".to_owned()),
            ("search", search),
        ];
        if let Some(c) = cursor.filter(|c| !c.is_empty()) {
            query.push(("state", clean(c, "Con trỏ trang")?));
        }
        let action = (portal != "pos").then(|| {
            if direction == "purchase" {
                "Tìm kiếm (hóa đơn mua vào)"
            } else {
                "Tìm kiếm (hóa đơn bán ra)"
            }
        });
        self.with(key, async |client, token| {
            let (st, bytes) = send(
                &self.origin,
                client,
                Method::GET,
                path,
                &query,
                Some(token),
                action,
                None,
                MAX_JSON,
            )
            .await?;
            if st == StatusCode::UNAUTHORIZED || st == StatusCode::FORBIDDEN {
                return Err(AppError::conflict("gdt_session_expired", "hết phiên"));
            }
            let v = json_of(st, &bytes)?;
            let items = v
                .get("datas")
                .or_else(|| v.get("items"))
                .or_else(|| v.get("data"))
                .and_then(Value::as_array)
                .filter(|a| a.len() <= 1000)
                .ok_or_else(|| upstream("Danh sách của Cổng thiếu mảng datas hợp lệ."))?
                .clone();
            let total = v
                .get("total")
                .or_else(|| v.get("totalElements"))
                .and_then(Value::as_i64)
                .unwrap_or(i64::try_from(items.len()).unwrap_or(0));
            let next = v
                .get("state")
                .or_else(|| v.get("nextCursor"))
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty() && !items.is_empty())
                .map(str::to_owned);
            Ok(ListPage { items, total, next })
        })
        .await
    }

    fn locator_query(l: &Locator<'_>) -> Result<Vec<(&'static str, String)>, AppError> {
        Ok(vec![
            ("nbmst", clean(l.seller_tax_code, "MST người bán")?),
            ("khhdon", clean(l.series, "Ký hiệu hóa đơn")?),
            ("shdon", clean(l.number, "Số hóa đơn")?),
            ("khmshdon", clean(l.form_no, "Mẫu số hóa đơn")?),
        ])
    }

    pub async fn detail(
        &self,
        key: &str,
        portal: &str,
        l: &Locator<'_>,
    ) -> Result<Value, AppError> {
        let q = Self::locator_query(l)?;
        let (path, action) = if portal == "pos" {
            ("/api/sco-query/invoices/detail", None)
        } else {
            (
                "/api/query/invoices/detail",
                Some("Xem hóa đơn (hóa đơn điện tử)"),
            )
        };
        self.with(key, async |client, token| {
            let (st, bytes) = send(
                &self.origin,
                client,
                Method::GET,
                path,
                &q,
                Some(token),
                action,
                None,
                MAX_JSON,
            )
            .await?;
            if st == StatusCode::UNAUTHORIZED || st == StatusCode::FORBIDDEN {
                return Err(AppError::conflict("gdt_session_expired", "hết phiên"));
            }
            json_of(st, &bytes)
        })
        .await
    }

    pub async fn export_package(&self, key: &str, l: &Locator<'_>) -> Result<Vec<u8>, AppError> {
        let q = Self::locator_query(l)?;
        self.with(key, async |client, token| {
            let (st, bytes) = send(
                &self.origin,
                client,
                Method::GET,
                "/api/query/invoices/export-xml",
                &q,
                Some(token),
                None,
                None,
                MAX_PACKAGE,
            )
            .await?;
            if st == StatusCode::UNAUTHORIZED || st == StatusCode::FORBIDDEN {
                return Err(AppError::conflict("gdt_session_expired", "hết phiên"));
            }
            if !st.is_success() {
                return Err(upstream(format!(
                    "Cổng trả mã lỗi {} khi tải XML.",
                    st.as_u16()
                )));
            }
            Ok(bytes)
        })
        .await
    }
}

pub fn xmls_of_package(bytes: &[u8]) -> Result<Vec<(String, Vec<u8>)>, AppError> {
    let bad = |m: &str| AppError::bad_request("gdt_package", m.to_owned());
    if !bytes.starts_with(b"PK") {
        let t = bytes
            .iter()
            .find(|b| !(b.is_ascii_whitespace() || **b == 0xEF || **b == 0xBB || **b == 0xBF));
        return if t == Some(&b'<') {
            Ok(vec![("invoice.xml".into(), bytes.to_vec())])
        } else {
            Err(bad("Tệp không phải XML hoặc ZIP."))
        };
    }
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes))
        .map_err(|_| bad("Không đọc được tệp ZIP."))?;
    if zip.len() > 2000 {
        return Err(bad("Gói ZIP có quá nhiều tệp."));
    }
    let mut out = Vec::new();
    let mut total = 0usize;
    for i in 0..zip.len() {
        let mut f = zip
            .by_index(i)
            .map_err(|_| bad("Tệp ZIP bị hỏng hoặc có tệp mã hóa."))?;
        let name = f
            .name()
            .unwrap_or_else(|_| String::from_utf8_lossy(f.name_raw()))
            .into_owned();
        if f.is_dir() || !name.to_lowercase().ends_with(".xml") {
            continue;
        }
        if name.contains("..")
            || name.starts_with('/')
            || name.contains('\\')
            || f.size() > 20 * 1024 * 1024
        {
            return Err(bad(
                "Gói ZIP có tệp với đường dẫn hoặc kích thước không an toàn.",
            ));
        }
        let mut buf = Vec::new();
        f.by_ref()
            .take(20 * 1024 * 1024 + 1)
            .read_to_end(&mut buf)
            .map_err(|_| bad("Không giải nén được một tệp trong gói ZIP."))?;
        total += buf.len();
        if buf.len() > 20 * 1024 * 1024 || total > 200 * 1024 * 1024 {
            return Err(bad("Gói ZIP giải nén quá lớn."));
        }
        out.push((name, buf));
    }
    if out.is_empty() {
        return Err(bad("Gói ZIP không có tệp XML nào."));
    }
    Ok(out)
}

pub fn invoice_xml_of(bytes: &[u8]) -> Result<Vec<u8>, AppError> {
    let mut all = xmls_of_package(bytes)?;
    if let Some(i) = all
        .iter()
        .position(|(n, _)| n.eq_ignore_ascii_case("invoice.xml"))
    {
        return Ok(all.swap_remove(i).1);
    }
    if all.len() == 1 {
        return Ok(all.remove(0).1);
    }
    Err(AppError::bad_request(
        "gdt_package",
        "Gói tải từ Cổng có nhiều tệp XML mà không có invoice.xml.".to_owned(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_and_params_are_checked() {
        assert_eq!(
            portal_date("2026-03-05", false).unwrap(),
            "05/03/2026T00:00:00"
        );
        assert_eq!(
            portal_date("2026-03-05", true).unwrap(),
            "05/03/2026T23:59:59"
        );
        assert!(portal_date("05/03/2026", false).is_err());
        assert!(clean("a;b", "x").is_err());
        assert!(clean("a=b", "x").is_err());
        assert_eq!(clean(" 123 ", "x").unwrap(), "123");
    }

    #[test]
    fn the_action_header_is_percent_encoded_ascii() {
        let p = pct("Xem hóa đơn (hóa đơn điện tử)");
        assert!(p.is_ascii());
        assert!(p.starts_with("Xem%20h%C3%B3a"));
    }

    #[test]
    fn unsafe_captcha_svg_is_refused_and_safe_svg_becomes_a_data_uri() {
        assert!(captcha_image("<svg><script>alert(1)</script></svg>").is_err());
        assert!(captcha_image("<svg onload=\"x\"></svg>").is_err());
        let ok =
            captcha_image("<svg xmlns=\"http://www.w3.org/2000/svg\"><path d=\"M0 0\"/></svg>")
                .unwrap();
        assert!(ok.starts_with("data:image/svg+xml;base64,"));
        assert_eq!(b64(b"Man"), "TWFu");
        assert_eq!(b64(b"Ma"), "TWE=");
        assert_eq!(b64(b"M"), "TQ==");
    }

    #[tokio::test]
    #[ignore = "goi Cong that, can mang ra Internet"]
    async fn portal_captcha_can_be_fetched_with_the_bundled_chain() {
        let img = Gdt::default()
            .captcha("kiem-thu")
            .await
            .expect("lấy được CAPTCHA của Cổng");
        assert!(
            img.starts_with("data:image/"),
            "{}",
            &img[..img.len().min(60)]
        );
    }

    #[test]
    fn the_bundled_intermediate_certificate_of_the_portal_parses() {
        assert!(GDT_CHAIN_PEM.contains("BEGIN CERTIFICATE"));
        assert!(reqwest::Certificate::from_pem(GDT_CHAIN_PEM.as_bytes()).is_ok());
    }

    #[test]
    fn a_plain_xml_is_accepted_and_garbage_is_not() {
        assert_eq!(xmls_of_package(b"<HDon/>").unwrap().len(), 1);
        assert!(xmls_of_package(b"hello").is_err());
    }
}

#[cfg(test)]
mod portal_message_tests {
    use super::{portal_message, refusal_code};

    #[test]
    fn only_a_wrong_account_counts_as_a_wrong_account() {
        for (said, code) in [
            (
                Some("Tên đăng nhập hoặc mật khẩu không đúng"),
                "gdt_login_failed",
            ),
            (
                Some("Sai tài khoản, mật khẩu hoặc Captcha"),
                "gdt_login_failed",
            ),
            (Some("Mã captcha không đúng."), "gdt_captcha_wrong"),
            (
                Some("Hệ thống phát hiện hành vi không hợp lệ. Yêu cầu đã bị chặn."),
                "gdt_blocked",
            ),
            (Some("Tài khoản đã bị chặn"), "gdt_login_failed"),
            (None, "gdt_login_failed"),
        ] {
            assert_eq!(refusal_code(said), code, "{said:?}");
        }
    }

    #[test]
    fn reads_portal_message() {
        let b = "{\"status\":403,\"message\":\"Hệ thống phát hiện hành vi không hợp lệ. Yêu cầu đã bị chặn.\"}";
        assert_eq!(
            portal_message(b.as_bytes()).as_deref(),
            Some("Hệ thống phát hiện hành vi không hợp lệ. Yêu cầu đã bị chặn.")
        );
        assert_eq!(portal_message(b"not json"), None);
        assert_eq!(portal_message(b"{\"message\":\"  \"}"), None);
    }
}
