use axum::extract::{ConnectInfo, Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use vab_api::handlers_start::ClientOrigin;

const CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; connect-src 'self'; object-src 'none'; frame-src 'self' blob:; base-uri 'none'; form-action 'self'; frame-ancestors 'none'";

const RELAYED: [&str; 6] = [
    "x-forwarded-for",
    "x-forwarded-host",
    "x-forwarded-proto",
    "x-real-ip",
    "forwarded",
    "via",
];

#[derive(Clone)]
pub struct Gate {
    pub hosts: Arc<[String]>,
    pub allow_hosts: Arc<[String]>,
    pub allow_setup: bool,
    pub lan: bool,
    pub setup_from_lan: bool,
    pub behind_proxy: bool,
    pub port: u16,
}

impl Gate {
    fn named(list: &[String], host: &str) -> bool {
        list.iter().any(|a| a.eq_ignore_ascii_case(host))
    }

    fn knows(&self, host: &str) -> bool {
        Self::named(&self.hosts, host)
            || Self::named(&self.allow_hosts, host)
            || (self.lan && literal_ip_host(host, self.port))
    }

    fn local(&self, peer: Option<IpAddr>, host: &str, headers: &HeaderMap) -> bool {
        !self.behind_proxy
            && peer.is_some_and(|ip| ip.is_loopback())
            && !RELAYED.iter().any(|h| headers.contains_key(*h))
            && (Self::named(&self.hosts, host) || loopback_name(host))
    }

    fn foreign_page(&self, host: &str, headers: &HeaderMap) -> bool {
        if headers
            .get("sec-fetch-site")
            .is_some_and(|v| v.as_bytes().eq_ignore_ascii_case(b"cross-site"))
        {
            return true;
        }
        let Some(origin) = headers.get(header::ORIGIN) else {
            return false;
        };
        let from = origin
            .to_str()
            .ok()
            .and_then(|o| o.strip_prefix("http://").or(o.strip_prefix("https://")));
        !from.is_some_and(|o| o.eq_ignore_ascii_case(host) || Self::named(&self.allow_hosts, o))
    }
}

pub fn bare(host: &str) -> &str {
    if let Some(v6) = host.strip_prefix('[') {
        return v6.split(']').next().unwrap_or(v6);
    }
    host.rsplit_once(':').map_or(host, |(h, _)| h)
}

fn loopback_name(host: &str) -> bool {
    let h = bare(host);
    h.eq_ignore_ascii_case("localhost") || h.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

fn literal_ip_host(host: &str, port: u16) -> bool {
    host.rsplit_once(':')
        .is_some_and(|(_, p)| p.parse::<u16>().ok() == Some(port))
        && bare(host).parse::<IpAddr>().is_ok()
}

pub async fn guard(State(gate): State<Gate>, mut req: Request, next: Next) -> Response {
    let host = req
        .headers()
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .map(str::to_owned)
        .or_else(|| req.uri().authority().map(|a| a.as_str().to_owned()))
        .unwrap_or_default();
    let peer = req
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|c| c.0.ip());
    let local = gate.local(peer, &host, req.headers());
    req.extensions_mut().insert(ClientOrigin { local });
    let mut res = match refusal(&gate, &host, local, &req) {
        Some(r) => r,
        None => next.run(req).await,
    };
    let h = res.headers_mut();
    h.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(CSP),
    );
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    h.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    h.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    res
}

fn refusal(gate: &Gate, host: &str, local: bool, req: &Request) -> Option<Response> {
    if !gate.knows(host) {
        tracing::warn!("rejected request with an unexpected Host header");
        return Some(
            (
                StatusCode::MISDIRECTED_REQUEST,
                "Địa chỉ không hợp lệ cho VAB.",
            )
                .into_response(),
        );
    }
    let path = req.uri().path();
    let writes = req.method() != Method::GET;
    let safe = matches!(*req.method(), Method::GET | Method::HEAD | Method::OPTIONS);
    if !safe && gate.foreign_page(host, req.headers()) {
        tracing::warn!("rejected a write sent by another site");
        return Some(no(
            StatusCode::FORBIDDEN,
            "server_only",
            "Yêu cầu này do một trang web khác gửi tới VAB nên bị từ chối. Hãy mở thẳng địa chỉ của VAB rồi làm lại.",
        ));
    }
    let setup = writes && path.starts_with("/api/v1/setup");
    if setup && !gate.allow_setup {
        return Some(no(
            StatusCode::FORBIDDEN,
            "setup_blocked",
            "Máy chủ này đang khóa việc tạo dữ liệu kế toán mới.",
        ));
    }
    if !local {
        if setup && !gate.setup_from_lan {
            return Some(only_here(
                "Tạo dữ liệu mới và mở bản sao lưu chỉ làm trên chính máy chủ VAB.",
            ));
        }
        if writes && path.starts_with("/api/v1/start") {
            return Some(only_here("Việc này chỉ làm được trên chính máy chủ VAB."));
        }
        if path.starts_with("/api/v1/system/shutdown") {
            return Some(only_here(
                "Máy khác trong mạng không tắt được máy chủ VAB. Đóng thẻ trình duyệt để thoát; dữ liệu nằm trên máy chủ.",
            ));
        }
    }
    let raw = req
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(';').next())
        .is_some_and(|v| v.trim().eq_ignore_ascii_case("application/octet-stream"));
    if writes && path == "/api/v1/setup/restore" && !raw {
        return Some(no(
            StatusCode::BAD_REQUEST,
            "invalid_input",
            "Tệp sao lưu phải gửi dạng application/octet-stream. Hãy mở tệp ở màn đăng nhập của VAB.",
        ));
    }
    None
}

fn only_here(message_vi: &str) -> Response {
    no(StatusCode::FORBIDDEN, "server_only", message_vi)
}

fn no(status: StatusCode, code: &str, message_vi: &str) -> Response {
    (
        status,
        axum::Json(serde_json::json!({"code": code, "message_vi": message_vi})),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gate() -> Gate {
        Gate {
            hosts: Arc::from(vec!["127.0.0.1:8080".to_owned(), "ketoan-pc:8080".into()]),
            allow_hosts: Arc::from(vec!["vab.congty.vn".to_owned(), "localhost:8081".into()]),
            allow_setup: true,
            lan: false,
            setup_from_lan: false,
            behind_proxy: false,
            port: 8080,
        }
    }

    fn headers(list: &[(&'static str, &'static str)]) -> HeaderMap {
        list.iter()
            .map(|(k, v)| {
                (
                    axum::http::HeaderName::from_static(k),
                    HeaderValue::from_static(v),
                )
            })
            .collect()
    }

    #[test]
    fn hosts_are_read_safely() {
        let mut g = gate();
        for h in ["127.0.0.1:8080", "KETOAN-PC:8080", "vab.congty.vn"] {
            assert!(g.knows(h), "{h}");
        }
        for h in ["", "evil.vn", "192.168.1.5:8080", "vab.congty.vn:1"] {
            assert!(!g.knows(h), "{h}");
        }
        g.lan = true;
        assert!(g.knows("192.168.1.5:8080") && g.knows("[fe80::1]:8080"));
        for h in ["192.168.1.5:80", "192.168.1.5", "evil.vn:8080"] {
            assert!(!g.knows(h), "{h}");
        }
    }

    #[test]
    fn sec_011_who_is_the_server_itself() {
        let (mut g, none) = (gate(), HeaderMap::new());
        let here: Option<IpAddr> = Some([127, 0, 0, 1].into());
        for h in ["127.0.0.1:8080", "ketoan-pc:8080", "localhost:8081"] {
            assert!(g.local(here, h, &none), "{h}");
        }
        assert!(!g.local(here, "vab.congty.vn", &none));
        assert!(!g.local(Some([192, 168, 1, 5].into()), "127.0.0.1:8080", &none));
        assert!(!g.local(None, "127.0.0.1:8080", &none));
        for h in RELAYED {
            assert!(
                !g.local(here, "127.0.0.1:8080", &headers(&[(h, "")])),
                "{h}"
            );
        }
        g.behind_proxy = true;
        assert!(!g.local(here, "127.0.0.1:8080", &none));
    }

    #[test]
    fn sec_021_pages_of_other_sites() {
        let g = gate();
        let h = "127.0.0.1:8080";
        assert!(!g.foreign_page(h, &headers(&[])));
        for o in ["http://127.0.0.1:8080", "https://vab.congty.vn"] {
            assert!(!g.foreign_page(h, &headers(&[("origin", o)])), "{o}");
        }
        for o in [
            "null",
            "",
            "http://evil.vn",
            "http://127.0.0.1:8081",
            "http://127.0.0.1:8080.evil.vn",
            "https://sub.vab.congty.vn",
        ] {
            assert!(g.foreign_page(h, &headers(&[("origin", o)])), "{o}");
        }
        let site = |s| headers(&[("origin", "http://127.0.0.1:8080"), ("sec-fetch-site", s)]);
        assert!(g.foreign_page(h, &site("cross-site")));
        assert!(!g.foreign_page(h, &site("same-origin")));
    }
}
