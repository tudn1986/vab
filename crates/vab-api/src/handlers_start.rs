use crate::handlers_backup::{
    UploadRestoreOut, code_for, open_prepared, room_for_upload, sweep, work_dir,
};
use crate::{ApiError, ApiJson, ApiResult, AppState};
use axum::Json;
use axum::extract::{FromRequestParts, Path as UrlPath, State};
use axum::http::request::Parts;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};
use vab_app::{AppError, ErrorKind};
use vab_store_sqlite::read_registry;

type St = State<Arc<AppState>>;

pub const DEFAULT_PORT: u16 = 2945;
pub const FALLBACK_PORT: u16 = 8686;

#[derive(Clone, Copy, Debug)]
pub struct ClientOrigin {
    pub local: bool,
}

#[derive(Clone, Debug, Default)]
pub struct ServerSetup {
    pub lan: bool,
    pub port: u16,
    pub port_warning: Option<String>,
    pub urls: Vec<String>,
    pub allow_setup: bool,
    pub setup_from_lan: bool,
    pub https: bool,
    pub fingerprint: Option<String>,
    pub ca_download: bool,
    pub https_error: Option<String>,
    pub port_fixed: bool,
    pub backup_dirs: Vec<PathBuf>,
}

pub struct Here(pub bool);

impl<S: Send + Sync> FromRequestParts<S> for Here {
    type Rejection = std::convert::Infallible;
    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        Ok(Here(
            parts
                .extensions
                .get::<ClientOrigin>()
                .is_none_or(|o| o.local),
        ))
    }
}

fn only_on_server() -> ApiError {
    ApiError(AppError::new(
        ErrorKind::Forbidden,
        "server_only",
        "Việc này chỉ làm được trên chính máy chủ VAB.",
    ))
}

fn invalid(m: &str) -> ApiError {
    ApiError(AppError::bad_request("invalid_input", m.to_owned()))
}

fn root(st: &AppState) -> PathBuf {
    st.data_dir
        .parent()
        .map_or_else(|| st.data_dir.clone(), Path::to_path_buf)
}

fn secs(t: SystemTime) -> Option<i64> {
    t.duration_since(SystemTime::UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_secs()).ok())
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct ServerConfig {
    #[serde(default)]
    pub lan: bool,
    #[serde(default)]
    pub port: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub https: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<u8>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub backup_dirs: Vec<PathBuf>,
}

impl ServerConfig {
    pub fn https_on(&self) -> bool {
        self.https.unwrap_or(true)
    }
    pub fn icon_no(&self) -> u8 {
        self.icon
            .filter(|n| (1..=crate::desktop::ICONS).contains(n))
            .unwrap_or(1)
    }
}

fn save_config(st: &AppState, cfg: &ServerConfig) -> ApiResult<()> {
    let text = serde_json::to_string_pretty(cfg).map_err(AppError::internal)?;
    std::fs::write(server_config_path(&root(st)), text).map_err(AppError::internal)?;
    Ok(())
}

pub fn server_config_path(root: &Path) -> PathBuf {
    root.join("server-config.json")
}

pub fn read_server_config(root: &Path) -> ServerConfig {
    std::fs::read_to_string(server_config_path(root))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct StartInfoOut {
    pub version: String,
    pub on_server: bool,
    pub lan: bool,
    pub lan_urls: Vec<String>,
    pub can_setup: bool,
    pub saved_lan: bool,
    pub saved_port: u16,
    pub port: u16,
    pub default_port: u16,
    pub port_warning: Option<String>,
    pub restart_needed: bool,
    pub https: bool,
    pub saved_https: bool,
    pub fingerprint: Option<String>,
    pub ca_download: bool,
    pub https_error: Option<String>,
    pub icon: u8,
    pub windows: bool,
    pub autostart: bool,
}

fn info_out(st: &AppState, here: bool) -> StartInfoOut {
    let s = st.server.get().cloned().unwrap_or(ServerSetup {
        allow_setup: true,
        ..ServerSetup::default()
    });
    let cfg = read_server_config(&root(st));
    let saved_port = cfg.port.unwrap_or(DEFAULT_PORT);
    let restart_needed = here
        && (cfg.lan != s.lan
            || (s.lan && (cfg.https_on() != s.https || (!s.port_fixed && saved_port != s.port))));
    StartInfoOut {
        version: env!("CARGO_PKG_VERSION").into(),
        on_server: here,
        lan: s.lan,
        lan_urls: if here { s.urls.clone() } else { Vec::new() },
        can_setup: s.allow_setup && (here || s.setup_from_lan),
        saved_lan: here && cfg.lan,
        saved_port,
        port: s.port,
        default_port: DEFAULT_PORT,
        port_warning: s.port_warning.clone(),
        restart_needed,
        https: s.https,
        saved_https: here && cfg.https_on(),
        fingerprint: s.fingerprint.clone(),
        ca_download: s.https && s.ca_download,
        https_error: s.https_error.clone().filter(|_| here),
        icon: cfg.icon_no(),
        windows: here && cfg!(windows),
        autostart: here && crate::desktop::autostart_on(),
    }
}

pub(crate) async fn info(State(st): St, Here(here): Here) -> Json<StartInfoOut> {
    Json(info_out(&st, here))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct LanInput {
    pub enabled: bool,
    #[serde(default)]
    pub port: Option<u16>,
    #[serde(default)]
    pub https: Option<bool>,
    #[serde(default)]
    pub autostart: Option<bool>,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct IconInput {
    pub icon: u8,
}

pub(crate) async fn set_lan(
    State(st): St,
    Here(here): Here,
    ApiJson(b): ApiJson<LanInput>,
) -> ApiResult<Json<StartInfoOut>> {
    if !here {
        return Err(only_on_server());
    }
    if b.port.is_some_and(|p| p < 1024) {
        return Err(invalid("Cổng cần từ 1024 đến 65535."));
    }
    let mut cfg = read_server_config(&root(&st));
    cfg.lan = b.enabled;
    cfg.port = b.port;
    if let Some(h) = b.https {
        cfg.https = Some(h);
    }
    save_config(&st, &cfg)?;
    tracing::info!(
        "server config saved: lan={} https={}",
        cfg.lan,
        cfg.https_on()
    );
    if let Some(on) = b.autostart
        && on != crate::desktop::autostart_on()
    {
        let r = root(&st);
        crate::desktop::shortcut(
            crate::desktop::Place::Startup,
            &r,
            &crate::desktop::background_args(&r),
            cfg.icon_no(),
            !on,
        )
        .map_err(|m| invalid(&m))?;
        tracing::info!("autostart: {on}");
    }
    Ok(Json(info_out(&st, here)))
}

pub(crate) async fn set_icon(
    State(st): St,
    Here(here): Here,
    ApiJson(b): ApiJson<IconInput>,
) -> ApiResult<Json<StartInfoOut>> {
    if !here {
        return Err(only_on_server());
    }
    if !(1..=crate::desktop::ICONS).contains(&b.icon) {
        return Err(invalid("Biểu tượng cần từ 1 đến 6."));
    }
    let mut cfg = read_server_config(&root(&st));
    cfg.icon = Some(b.icon);
    save_config(&st, &cfg)?;
    if cfg!(windows) {
        let r = root(&st);
        let args = format!("--root \"{}\"", r.display());
        crate::desktop::shortcut(crate::desktop::Place::Desktop, &r, &args, b.icon, false)
            .map_err(|m| invalid(&m))?;
        if crate::desktop::autostart_on() {
            let _ = crate::desktop::shortcut(
                crate::desktop::Place::Startup,
                &r,
                &crate::desktop::background_args(&r),
                b.icon,
                false,
            );
        }
    }
    Ok(Json(info_out(&st, here)))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct ProbeInput {
    pub address: String,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct ProbeOut {
    pub url: String,
    pub version: String,
    pub same_version: bool,
    pub own_certificate: bool,
}

fn split_address(
    address: &str,
) -> Result<(Option<&'static str>, String, Option<u16>), &'static str> {
    let a = address.trim();
    let (scheme, rest) = if let Some(r) = a.strip_prefix("http://") {
        (Some("http"), r)
    } else if let Some(r) = a.strip_prefix("https://") {
        (Some("https"), r)
    } else if a.contains("://") {
        return Err("Địa chỉ cần bắt đầu bằng http:// hoặc https://.");
    } else {
        (None, a)
    };
    let host_port = rest.split(['/', '?', '#']).next().unwrap_or("");
    if host_port.is_empty() || host_port.len() > 100 {
        return Err("Chưa nhập địa chỉ máy chủ.");
    }
    if host_port.contains('@') {
        return Err("Địa chỉ máy chủ không hợp lệ.");
    }
    let (host, port) = if let Some(v6) = host_port.strip_prefix('[') {
        let (h, after) = v6.split_once(']').ok_or("Địa chỉ IPv6 thiếu dấu ].")?;
        if h.parse::<std::net::Ipv6Addr>().is_err() {
            return Err("Địa chỉ IPv6 không hợp lệ.");
        }
        let port = match after {
            "" => None,
            p => Some(p.strip_prefix(':').ok_or("Địa chỉ máy chủ không hợp lệ.")?),
        };
        (format!("[{h}]"), port)
    } else {
        let (h, p) = match host_port.split_once(':') {
            Some((h, p)) => (h, Some(p)),
            None => (host_port, None),
        };
        let ok = !h.is_empty()
            && h.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_');
        if !ok {
            return Err("Tên máy hoặc địa chỉ IP không hợp lệ.");
        }
        (h.to_ascii_lowercase(), p)
    };
    let port = match port {
        Some(p) => Some(
            p.parse()
                .ok()
                .filter(|&p: &u16| p > 0)
                .ok_or("Cổng không hợp lệ.")?,
        ),
        None => None,
    };
    Ok((scheme, host, port))
}

pub fn normalize_address(address: &str) -> Result<String, &'static str> {
    let (scheme, host, port) = split_address(address)?;
    let port = port.unwrap_or(if scheme == Some("https") {
        443
    } else {
        DEFAULT_PORT
    });
    Ok(format!("{}://{host}:{port}", scheme.unwrap_or("https")))
}

pub fn address_candidates(address: &str) -> Result<Vec<String>, &'static str> {
    let (scheme, host, port) = split_address(address)?;
    let schemes: &[&str] = match scheme {
        Some("http") => &["http"],
        Some(_) => &["https"],
        None => &["https", "http"],
    };
    let mut out = Vec::new();
    for s in schemes {
        let ports: Vec<u16> = match (port, scheme) {
            (Some(p), _) => vec![p],
            (None, Some("https")) => vec![443, DEFAULT_PORT, FALLBACK_PORT],
            (None, Some(_)) => vec![DEFAULT_PORT, FALLBACK_PORT, 80],
            (None, None) => vec![DEFAULT_PORT, FALLBACK_PORT],
        };
        out.extend(ports.iter().map(|p| format!("{s}://{host}:{p}")));
    }
    if scheme.is_none() && port.is_none() {
        out.push(format!("https://{host}:443"));
    }
    Ok(out)
}

#[derive(Deserialize)]
struct RemoteHealth {
    status: String,
    version: String,
}

enum ProbeMiss {
    Unreachable,
    NotVab,
}

fn probe_client(accept_own_certificate: bool) -> Result<reqwest::Client, AppError> {
    reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(3))
        .timeout(Duration::from_secs(5))
        .danger_accept_invalid_certs(accept_own_certificate)
        .build()
        .map_err(AppError::internal)
}

async fn probe_one(base: String) -> Result<(String, bool), ProbeMiss> {
    let health = format!("{base}/api/v1/health");
    let get = |own: bool| {
        let health = health.clone();
        async move {
            probe_client(own)
                .map_err(|_| ProbeMiss::Unreachable)?
                .get(&health)
                .send()
                .await
                .map_err(|_| ProbeMiss::Unreachable)
        }
    };
    let (res, own_certificate) = match get(false).await {
        Ok(r) => (r, false),
        Err(_) if base.starts_with("https://") => (get(true).await?, true),
        Err(e) => return Err(e),
    };
    if !res.status().is_success() {
        return Err(ProbeMiss::NotVab);
    }
    let bytes = res.bytes().await.map_err(|_| ProbeMiss::Unreachable)?;
    if bytes.len() > 4096 {
        return Err(ProbeMiss::NotVab);
    }
    let h: RemoteHealth = serde_json::from_slice(&bytes).map_err(|_| ProbeMiss::NotVab)?;
    if h.status != "ok" || h.version.len() > 40 {
        return Err(ProbeMiss::NotVab);
    }
    Ok((h.version, own_certificate))
}

pub(crate) async fn probe(
    Here(here): Here,
    ApiJson(b): ApiJson<ProbeInput>,
) -> ApiResult<Json<ProbeOut>> {
    if !here {
        return Err(only_on_server());
    }
    let bases = address_candidates(&b.address).map_err(invalid)?;
    let tries: Vec<_> = bases
        .iter()
        .map(|base| (base.clone(), tokio::spawn(probe_one(base.clone()))))
        .collect();
    let mut not_vab = None;
    for (base, t) in tries {
        match t.await.map_err(AppError::internal)? {
            Ok((version, own_certificate)) => {
                let mine = env!("CARGO_PKG_VERSION");
                return Ok(Json(ProbeOut {
                    url: format!("{base}/"),
                    same_version: version == mine,
                    version,
                    own_certificate,
                }));
            }
            Err(ProbeMiss::NotVab) => {
                not_vab.get_or_insert(base);
            }
            Err(ProbeMiss::Unreachable) => {}
        }
    }
    Err(ApiError(match not_vab {
        Some(base) => AppError::bad_request(
            "not_vab_server",
            format!("{base} trả lời nhưng không phải máy chủ VAB."),
        ),
        None => AppError::bad_request(
            "server_unreachable",
            format!(
                "Không kết nối được máy chủ VAB ở “{}”. Đã thử {}. Kiểm tra máy chủ đã bật VAB và chia sẻ trong mạng LAN, đúng địa chỉ, tường lửa cho phép.",
                b.address.trim(),
                bases.join(", ")
            ),
        ),
    }))
}

#[derive(Serialize, Deserialize, Clone, Debug, utoipa::ToSchema)]
pub struct SavedServer {
    pub url: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub last_used: Option<i64>,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct ServersInput {
    pub servers: Vec<SavedServer>,
}

fn servers_path(st: &AppState) -> PathBuf {
    root(st).join("servers.json")
}

pub(crate) async fn servers(State(st): St, Here(here): Here) -> ApiResult<Json<Vec<SavedServer>>> {
    if !here {
        return Ok(Json(Vec::new()));
    }
    let list = std::fs::read_to_string(servers_path(&st))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    Ok(Json(list))
}

pub(crate) async fn save_servers(
    State(st): St,
    Here(here): Here,
    ApiJson(b): ApiJson<ServersInput>,
) -> ApiResult<Json<Vec<SavedServer>>> {
    if !here {
        return Err(only_on_server());
    }
    if b.servers.len() > 20 {
        return Err(invalid("Giữ tối đa 20 máy chủ."));
    }
    let mut out: Vec<SavedServer> = Vec::new();
    for s in b.servers {
        let base = normalize_address(&s.url).map_err(invalid)?;
        let url = format!("{base}/");
        if out.iter().any(|x| x.url == url) {
            continue;
        }
        let name: String = s.name.trim().chars().take(60).collect();
        out.push(SavedServer {
            url,
            name,
            last_used: s.last_used,
        });
    }
    let text = serde_json::to_string_pretty(&out).map_err(AppError::internal)?;
    std::fs::write(servers_path(&st), text).map_err(AppError::internal)?;
    Ok(Json(out))
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct ServerBackupOut {
    pub file: String,
    pub code: String,
    pub name: Option<String>,
    pub size_bytes: u64,
    pub modified_at: Option<i64>,
}

pub fn safe_backup_name(file: &str) -> bool {
    file.len() <= 200
        && file.ends_with(".vab")
        && !file.starts_with('.')
        && !file.contains(['/', '\\', ':', '\0'])
        && !file.contains("..")
}

pub(crate) async fn backups(
    State(st): St,
    Here(here): Here,
) -> ApiResult<Json<Vec<ServerBackupOut>>> {
    if !here {
        return Err(only_on_server());
    }
    let names: std::collections::HashMap<String, String> = read_registry(&st.data_dir)
        .into_iter()
        .map(|e| (e.code, e.name))
        .collect();
    let mut out: Vec<ServerBackupOut> = std::fs::read_dir(st.backups_dir())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let file = e.file_name().to_string_lossy().into_owned();
            let meta = e.metadata().ok()?;
            if !meta.is_file() || !safe_backup_name(&file) {
                return None;
            }
            let code = code_for(None, &file);
            Some(ServerBackupOut {
                name: names.get(&code).cloned(),
                code,
                size_bytes: meta.len(),
                modified_at: meta.modified().ok().and_then(secs),
                file,
            })
        })
        .collect();
    out.sort_by(|a, b| b.modified_at.cmp(&a.modified_at).then(a.file.cmp(&b.file)));
    out.truncate(500);
    Ok(Json(out))
}

pub(crate) async fn open_backup(
    State(st): St,
    Here(here): Here,
    UrlPath(file): UrlPath<String>,
) -> ApiResult<Json<UploadRestoreOut>> {
    if !here {
        return Err(only_on_server());
    }
    if !safe_backup_name(&file) {
        return Err(ApiError(AppError::not_found("bản sao lưu")));
    }
    let source = st.backups_dir().join(&file);
    if !source.is_file() {
        return Err(ApiError(AppError::not_found("bản sao lưu")));
    }
    sweep(&st);
    room_for_upload(&st)?;
    let id = uuid::Uuid::now_v7().to_string();
    let work = work_dir(&st, &id)?;
    if let Err(e) = std::fs::copy(&source, work.join("upload.vab")) {
        let _ = std::fs::remove_dir_all(&work);
        return Err(ApiError(AppError::internal(e)));
    }
    open_prepared(&st, id, work, &file).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_normalized_or_refused() {
        assert_eq!(
            normalize_address("192.168.1.10").unwrap(),
            "https://192.168.1.10:2945"
        );
        assert_eq!(
            normalize_address(" http://May-Chu:9000/ ").unwrap(),
            "http://may-chu:9000"
        );
        assert_eq!(
            normalize_address("https://vab.example.vn/next/").unwrap(),
            "https://vab.example.vn:443"
        );
        assert_eq!(
            normalize_address("[fe80::1]:8686").unwrap(),
            "https://[fe80::1]:8686"
        );
        for bad in [
            "",
            "ftp://x",
            "user@host",
            "a b",
            "host:0",
            "host:99999",
            "[zz]:1",
            "http://",
        ] {
            assert!(normalize_address(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_short_address_tries_https_first_and_both_ports() {
        assert_eq!(
            address_candidates("ketoan-pc").unwrap(),
            [
                "https://ketoan-pc:2945",
                "https://ketoan-pc:8686",
                "http://ketoan-pc:2945",
                "http://ketoan-pc:8686",
                "https://ketoan-pc:443",
            ]
        );
        assert_eq!(
            address_candidates("192.168.1.10:2945").unwrap(),
            ["https://192.168.1.10:2945", "http://192.168.1.10:2945"]
        );
        assert_eq!(
            address_candidates("http://192.168.1.10").unwrap(),
            [
                "http://192.168.1.10:2945",
                "http://192.168.1.10:8686",
                "http://192.168.1.10:80",
            ]
        );
        assert_eq!(
            address_candidates("https://vab.example.vn/").unwrap()[0],
            "https://vab.example.vn:443"
        );
        assert!(address_candidates("a b").is_err());
    }

    #[test]
    fn backup_names_cannot_leave_the_folder() {
        assert!(safe_backup_name("cty-a-20261223-1110.vab"));
        for bad in [
            "../x.vab", "a/b.vab", "a\\b.vab", ".vab", "x.txt", "c:x.vab",
        ] {
            assert!(!safe_backup_name(bad), "{bad}");
        }
    }
}
