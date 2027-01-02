#![forbid(unsafe_code)]

mod guard;
mod lan;
mod port_owner;
mod tls;

use anyhow::{Context, Result};
use axum::extract::ConnectInfo;
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use guard::{Gate, guard};
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};
use vab_api::desktop;
use vab_api::handlers_start::{
    DEFAULT_PORT, FALLBACK_PORT, ServerConfig, ServerSetup, read_server_config, server_config_path,
};
use vab_api::{AppState, router};

include!(concat!(env!("OUT_DIR"), "/ui_web.rs"));

type Files = &'static [(&'static str, &'static str, &'static [u8])];

async fn web_asset(path: axum::extract::Path<String>) -> Response {
    embedded(UI_WEB, &format!("assets/{}", path.0))
}

fn web_config(allow_setup: bool) -> Response {
    (
        [
            (header::CONTENT_TYPE, "application/json; charset=utf-8"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        if allow_setup {
            r#"{"allow_setup":true}"#
        } else {
            r#"{"allow_setup":false}"#
        },
    )
        .into_response()
}

fn embedded(files: Files, want: &str) -> Response {
    match files.iter().find(|(p, _, _)| *p == want) {
        Some((p, mime, body)) => {
            let mut r = (*body).into_response();
            r.headers_mut()
                .insert(header::CONTENT_TYPE, HeaderValue::from_static(mime));
            let cache = if p.starts_with("assets/") {
                "public, max-age=31536000, immutable"
            } else {
                "no-store"
            };
            r.headers_mut()
                .insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
            r
        }
        None => (
            StatusCode::NOT_FOUND,
            "Không có tệp này trong giao diện VAB.",
        )
            .into_response(),
    }
}

struct Args {
    root: PathBuf,
    port: u16,
    open_browser: bool,
    bind: std::net::IpAddr,
    allow_hosts: Vec<String>,
    allow_setup: bool,
    lan: Option<bool>,
    bind_given: bool,
    port_given: bool,
    setup_from_lan: bool,
    behind_proxy: bool,
    backup_dirs: Vec<PathBuf>,
    background: bool,
    https: Option<bool>,
    action: Action,
}

enum Action {
    Run,
    Stop,
    Shortcut(u8),
    Autostart(bool),
}

fn parse_args() -> Result<Args> {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."));
    let mut a = Args {
        root: exe_dir,
        port: DEFAULT_PORT,
        open_browser: true,
        bind: std::net::IpAddr::from([127, 0, 0, 1]),
        allow_hosts: Vec::new(),
        allow_setup: true,
        lan: None,
        bind_given: false,
        port_given: false,
        setup_from_lan: false,
        behind_proxy: false,
        backup_dirs: Vec::new(),
        background: false,
        https: None,
        action: Action::Run,
    };
    let mut it = std::env::args().skip(1);
    while let Some(x) = it.next() {
        match x.as_str() {
            "--root" => a.root = PathBuf::from(it.next().context("--root cần một đường dẫn")?),
            "--port" => {
                a.port_given = true;
                a.port = it
                    .next()
                    .context("--port cần một số")?
                    .parse()
                    .context("--port không hợp lệ")?
            }
            "--no-browser" => a.open_browser = false,
            "--no-setup" => a.allow_setup = false,
            "--lan" => a.lan = Some(true),
            "--no-lan" => a.lan = Some(false),
            "--setup-from-lan" => a.setup_from_lan = true,
            "--behind-proxy" => a.behind_proxy = true,
            "--backup-dir" => {
                let d = PathBuf::from(it.next().context("--backup-dir cần một đường dẫn")?);
                anyhow::ensure!(d.is_absolute(), "--backup-dir cần đường dẫn đầy đủ");
                a.backup_dirs.push(d);
            }
            "--background" => {
                a.background = true;
                a.open_browser = false;
            }
            "--https" => a.https = Some(true),
            "--no-https" => a.https = Some(false),
            "--stop" => a.action = Action::Stop,
            "--shortcut" => {
                let n: u8 = it
                    .next()
                    .context("--shortcut cần số biểu tượng 1 đến 6")?
                    .parse()
                    .context("--shortcut cần số biểu tượng 1 đến 6")?;
                anyhow::ensure!(
                    (1..=desktop::ICONS).contains(&n),
                    "--shortcut cần số biểu tượng 1 đến 6"
                );
                a.action = Action::Shortcut(n);
            }
            "--autostart" => {
                a.action = Action::Autostart(match it.next().as_deref() {
                    Some("on") => true,
                    Some("off") => false,
                    _ => anyhow::bail!("--autostart cần on hoặc off"),
                })
            }
            "--bind" => {
                a.bind_given = true;
                a.bind = it
                    .next()
                    .context("--bind cần một địa chỉ IP")?
                    .parse()
                    .context("--bind không hợp lệ")?
            }
            "--allow-host" => a
                .allow_hosts
                .push(it.next().context("--allow-host cần giá trị host[:cổng]")?),
            "--help" | "-h" => {
                println!(
                    "vab [--root <thư mục>] [--port <cổng>] [--no-browser] [--bind <ip>] [--allow-host <host:cổng>]... [--no-setup] [--lan | --no-lan] [--setup-from-lan] [--behind-proxy] [--backup-dir <thư mục>]... [--https | --no-https] [--background]\nvab --stop | --shortcut <1-6> | --autostart on|off\n  --no-setup: khóa việc tạo dữ liệu kế toán mới\n  --lan: cho máy khác trong mạng LAN dùng dữ liệu trên máy này (nghe 0.0.0.0, cổng {DEFAULT_PORT}; cổng bận thì chỉ phục vụ trên máy này và báo lý do)\n  --setup-from-lan: máy khác trong mạng cũng được tạo dữ liệu, mở bản sao lưu\n  --behind-proxy: có proxy (nginx, Caddy, đường hầm SSH) trên cùng máy; không yêu cầu nào được coi là từ chính máy chủ\n  --backup-dir: thư mục mà quản trị dữ liệu ở máy khác được chọn để chép bản sao lưu sang; ghi được nhiều lần\n  --https / --no-https: HTTPS cho máy khác trong mạng LAN (mặc định bật; chứng chỉ ở <root>/tls); không bật được thì VAB chỉ phục vụ trên máy này\n  --background: chạy ngầm, không cửa sổ, không mở trình duyệt; dừng bằng vab --stop\n  --stop: dừng VAB đang chạy trên máy này (sao lưu trước khi dừng)\n  --shortcut <1-6>: lối tắt VAB trên màn hình nền với biểu tượng đã chọn (Windows)\n  --autostart on|off: chạy VAB ngầm khi đăng nhập Windows\n  Dữ liệu: <root>/data, sao lưu: <root>/backups, nhật ký: <root>/logs"
                );
                std::process::exit(0);
            }
            other => anyhow::bail!("tham số không hợp lệ: {other}"),
        }
    }
    Ok(a)
}

fn init_logging(logs: &Path) {
    let _ = std::fs::create_dir_all(logs);
    let today = time::OffsetDateTime::now_utc().date();
    let name = format!(
        "vab-{:04}{:02}{:02}.log",
        today.year(),
        today.month() as u8,
        today.day()
    );
    if let Ok(rd) = std::fs::read_dir(logs) {
        for e in rd.flatten() {
            let old = e
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| SystemTime::now().duration_since(t).ok())
                .is_some_and(|d| d > Duration::from_secs(14 * 86400));
            if old && e.file_name().to_string_lossy().starts_with("vab-") {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    if let Ok(f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(logs.join(name))
    {
        let _ = tracing_subscriber::fmt()
            .with_writer(std::sync::Mutex::new(f))
            .with_ansi(false)
            .with_env_filter(tracing_subscriber::EnvFilter::new("info,tower_http=warn"))
            .try_init();
    }
}

fn running_instance(root: &Path) -> Option<String> {
    let url = std::fs::read_to_string(root.join(".vab.lock")).ok()?;
    let addr = url.trim().trim_start_matches("http://").to_owned();
    std::net::TcpStream::connect_timeout(&addr.parse().ok()?, Duration::from_millis(500)).ok()?;
    Some(url.trim().to_owned())
}

fn open_browser(url: &str) {
    #[cfg(windows)]
    let _ = std::process::Command::new("cmd")
        .args(["/c", "start", "", url])
        .spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
}

enum Stop {
    Button,
    Signal,
}

async fn stop_signal() {
    #[cfg(windows)]
    {
        let close = async {
            match tokio::signal::windows::ctrl_close() {
                Ok(mut s) => {
                    s.recv().await;
                }
                Err(_) => std::future::pending::<()>().await,
            }
        };
        let shutdown = async {
            match tokio::signal::windows::ctrl_shutdown() {
                Ok(mut s) => {
                    s.recv().await;
                }
                Err(_) => std::future::pending::<()>().await,
            }
        };
        let ctrl_c = async {
            if tokio::signal::ctrl_c().await.is_err() {
                std::future::pending::<()>().await;
            }
        };
        tokio::select! {
            () = ctrl_c => {}
            () = close => {}
            () = shutdown => {}
        }
    }
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut term = signal(SignalKind::terminate()).expect("sigterm");
        let mut hup = signal(SignalKind::hangup()).expect("sighup");
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = term.recv() => {}
            _ = hup.recv() => {}
        }
    }
}

fn detach() -> Result<()> {
    let mut c = std::process::Command::new(std::env::current_exe()?);
    c.args(std::env::args_os().skip(1))
        .env("VAB_DETACHED", "1")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0000_0008 | 0x0000_0200);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        c.process_group(0);
    }
    let child = c.spawn().context("không chạy ngầm được")?;
    println!(
        "VAB đang chạy ngầm (tiến trình {}). Nhật ký ở thư mục logs. Dừng: vab --stop",
        child.id()
    );
    Ok(())
}

fn stop_running(root: &Path) -> Result<()> {
    use std::io::{Read, Write};
    let Some(url) = running_instance(root) else {
        println!("Không có VAB nào đang chạy với thư mục {}.", root.display());
        return Ok(());
    };
    let token = std::fs::read_to_string(root.join(".vab.ctl")).context(
        "không đọc được .vab.ctl (VAB đang chạy là bản cũ: đóng cửa sổ của nó hoặc bấm Thoát VAB)",
    )?;
    let addr = url.trim_start_matches("http://").to_owned();
    let mut s = std::net::TcpStream::connect(&addr).context("không kết nối được VAB đang chạy")?;
    s.set_read_timeout(Some(Duration::from_secs(120)))?;
    write!(
        s,
        "POST /vab-control/stop HTTP/1.1\r\nHost: {addr}\r\nX-VAB-Control: {}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        token.trim()
    )?;
    let mut reply = String::new();
    let _ = s.read_to_string(&mut reply);
    anyhow::ensure!(
        reply.starts_with("HTTP/1.1 200"),
        "VAB đang chạy không nhận lệnh dừng"
    );
    for _ in 0..240 {
        if running_instance(root).is_none() {
            println!("VAB đã sao lưu và dừng.");
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    println!("Đã gửi lệnh dừng; VAB đang sao lưu.");
    Ok(())
}

fn same_secret(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |acc, (x, y)| acc | (x ^ y))
            == 0
}

const ICON_SVG: [&[u8]; 6] = [
    include_bytes!("../icons/vab-1.svg"),
    include_bytes!("../icons/vab-2.svg"),
    include_bytes!("../icons/vab-3.svg"),
    include_bytes!("../icons/vab-4.svg"),
    include_bytes!("../icons/vab-5.svg"),
    include_bytes!("../icons/vab-6.svg"),
];

fn icon_svg(n: u8) -> Response {
    let body = ICON_SVG[usize::from(n.clamp(1, 6) - 1)];
    (
        [
            (header::CONTENT_TYPE, "image/svg+xml"),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        body,
    )
        .into_response()
}

async fn icon_file(axum::extract::Path(file): axum::extract::Path<String>) -> Response {
    match file
        .strip_prefix("vab-")
        .and_then(|r| r.strip_suffix(".svg"))
        .and_then(|n| n.parse::<u8>().ok())
        .filter(|n| (1..=desktop::ICONS).contains(n))
    {
        Some(n) => icon_svg(n),
        None => (StatusCode::NOT_FOUND, "Không có biểu tượng này.").into_response(),
    }
}

fn shortcut_action(root: &Path, action: &Action) -> Result<()> {
    let mut cfg: ServerConfig = read_server_config(root);
    match action {
        Action::Shortcut(n) => {
            cfg.icon = Some(*n);
            std::fs::write(
                server_config_path(root),
                serde_json::to_string_pretty(&cfg)?,
            )?;
            desktop::shortcut(
                desktop::Place::Desktop,
                root,
                &format!("--root \"{}\"", root.display()),
                *n,
                false,
            )
            .map_err(anyhow::Error::msg)?;
            println!("Đã đặt lối tắt VAB trên màn hình nền với biểu tượng {n}.");
        }
        Action::Autostart(on) => {
            desktop::shortcut(
                desktop::Place::Startup,
                root,
                &desktop::background_args(root),
                cfg.icon_no(),
                !on,
            )
            .map_err(anyhow::Error::msg)?;
            println!(
                "{}",
                if *on {
                    "VAB sẽ chạy ngầm mỗi khi đăng nhập Windows."
                } else {
                    "Đã bỏ chạy VAB khi đăng nhập Windows."
                }
            );
        }
        _ => {}
    }
    Ok(())
}

fn readable_by_others(root: &Path) -> Vec<PathBuf> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        ["data", "backups", "logs"]
            .iter()
            .map(|d| root.join(d))
            .filter(|d| std::fs::metadata(d).is_ok_and(|m| m.permissions().mode() & 0o077 != 0))
            .collect()
    }
    #[cfg(not(unix))]
    {
        let _ = root;
        Vec::new()
    }
}

async fn local_listener(ip: IpAddr) -> Result<tokio::net::TcpListener> {
    match tokio::net::TcpListener::bind((ip, FALLBACK_PORT)).await {
        Ok(l) => Ok(l),
        Err(_) => tokio::net::TcpListener::bind((ip, 0))
            .await
            .context("không mở được cổng"),
    }
}

fn lan_ip() -> Option<IpAddr> {
    let s = std::net::UdpSocket::bind(("0.0.0.0", 0)).ok()?;
    s.connect(("192.0.2.1", 9)).ok()?;
    let ip = s.local_addr().ok()?.ip();
    (!ip.is_loopback() && !ip.is_unspecified()).then_some(ip)
}

#[tokio::main]
async fn main() -> Result<()> {
    #[cfg(unix)]
    rustix::process::umask(rustix::fs::Mode::from_raw_mode(0o077));
    let mut args = parse_args()?;
    match args.action {
        Action::Stop => return stop_running(&args.root),
        Action::Shortcut(_) | Action::Autostart(_) => {
            return shortcut_action(&args.root, &args.action);
        }
        Action::Run => {}
    }
    let saved = read_server_config(&args.root);
    let mut lan = args.lan.unwrap_or(saved.lan);
    let https = lan && args.https.unwrap_or(saved.https_on());
    if lan {
        if !args.bind_given {
            args.bind = IpAddr::from([0, 0, 0, 0]);
        }
        if !args.port_given {
            args.port = saved.port.unwrap_or(DEFAULT_PORT);
        }
    }
    anyhow::ensure!(
        lan || args.https != Some(true) || args.bind.is_loopback(),
        "--https chỉ có tác dụng cùng --lan. Thêm --lan, hoặc bỏ --https nếu đã có proxy HTTPS đứng trước VAB."
    );
    std::fs::create_dir_all(args.root.join("data")).context("không tạo được thư mục data")?;
    std::fs::create_dir_all(args.root.join("backups")).context("không tạo được thư mục backups")?;
    if let Some(url) = running_instance(&args.root) {
        println!("VAB đã chạy tại {url}");
        if args.open_browser {
            open_browser(&format!("{url}/"));
        }
        return Ok(());
    }
    if args.background && std::env::var_os("VAB_DETACHED").is_none() {
        return detach();
    }
    init_logging(&args.root.join("logs"));
    let state = AppState::new(&args.root.join("data"));
    for d in readable_by_others(&args.root) {
        let line = format!(
            "Tài khoản khác trên máy này đọc được thư mục {0}. Siết lại: chmod -R go-rwx \"{0}\"",
            d.display()
        );
        eprintln!("{line}");
        tracing::warn!("{line}");
    }
    let host = if lan { tls::host_name() } else { None };
    let mut my_ip = if lan { lan_ip() } else { None };
    let mut https_error = None;
    let mut tls = if https {
        let mut dns: Vec<String> = host.iter().cloned().collect();
        let mut ips: Vec<IpAddr> = my_ip.into_iter().collect();
        for h in &args.allow_hosts {
            let name = guard::bare(h);
            match name.parse::<IpAddr>() {
                Ok(ip) => ips.push(ip),
                Err(_) if name != "localhost" => dns.push(name.to_ascii_lowercase()),
                Err(_) => {}
            }
        }
        match tls::load_or_create(&args.root, &dns, &ips) {
            Ok(t) => Some(t),
            Err(e) => {
                let why = format!("Không bật được HTTPS: {e:#}.");
                eprintln!(
                    "{why}\nChỉ phục vụ trên máy này; máy khác trong mạng chưa vào được. Sửa lỗi trên rồi chạy lại VAB. Chỉ khi chấp nhận mật khẩu đi trong mạng không mã hóa mới chạy với --no-https."
                );
                tracing::error!("https unavailable, serving this machine only: {e:#}");
                https_error = Some(why);
                lan = false;
                my_ip = None;
                args.bind = IpAddr::from([127, 0, 0, 1]);
                None
            }
        }
    } else {
        None
    };
    for n in tls.iter().flat_map(|t| &t.notes) {
        eprintln!("{n}");
        tracing::warn!("{n}");
    }
    let mut port_warning: Option<String> = None;
    let listener = match tokio::net::TcpListener::bind((args.bind, args.port)).await {
        Ok(l) => l,
        Err(e) if e.kind() == std::io::ErrorKind::AddrInUse && lan => {
            let why = format!(
                "Cổng {} đang bị {} chiếm. VAB không tự đổi cổng khi làm máy chủ: tắt chương trình đó, hoặc đổi cổng ở Thiết lập LAN.",
                args.port,
                port_owner::describe(args.port)
            );
            eprintln!(
                "{why}\nChỉ phục vụ trên máy này; máy khác trong mạng chưa vào được. Sửa rồi chạy lại VAB."
            );
            tracing::error!("port {} in use, serving this machine only", args.port);
            https_error = Some(why);
            lan = false;
            my_ip = None;
            tls = None;
            args.bind = IpAddr::from([127, 0, 0, 1]);
            local_listener(args.bind).await?
        }
        Err(e) if e.kind() == std::io::ErrorKind::AddrInUse && args.port == DEFAULT_PORT => {
            let msg = format!(
                "Cảnh báo: cổng {DEFAULT_PORT} đang bận. VAB chuyển sang dùng cổng {FALLBACK_PORT}."
            );
            eprintln!("{msg}");
            tracing::warn!("{msg}");
            port_warning = Some(msg);
            local_listener(args.bind).await?
        }
        Err(e) => return Err(e).context("không mở được cổng"),
    };
    let port = listener.local_addr()?.port();
    let mut hosts = vec![format!("127.0.0.1:{port}"), format!("localhost:{port}")];
    if let Some(h) = &host {
        hosts.push(format!("{h}:{port}"));
    }
    let allow_setup = args.allow_setup;
    let in_cert = |h: &str| {
        !tls.as_ref()
            .is_some_and(|t| t.left_out.iter().any(|x| x.eq_ignore_ascii_case(h)))
    };
    let scheme = if tls.is_some() { "https" } else { "http" };
    let urls: Vec<String> = if lan {
        my_ip
            .filter(|ip| in_cert(&ip.to_string()))
            .map(|ip| match ip {
                IpAddr::V4(v4) => format!("{scheme}://{v4}:{port}/"),
                IpAddr::V6(v6) => format!("{scheme}://[{v6}]:{port}/"),
            })
            .into_iter()
            .chain(
                host.iter()
                    .filter(|h| in_cert(h))
                    .map(|h| format!("{scheme}://{h}:{port}/")),
            )
            .chain(
                args.allow_hosts
                    .iter()
                    .filter(|h| !h.starts_with("localhost") && !h.starts_with("127."))
                    .filter(|h| in_cert(guard::bare(h)))
                    .map(|h| format!("{scheme}://{h}/")),
            )
            .collect()
    } else {
        Vec::new()
    };
    let ca_der: Option<Arc<Vec<u8>>> = tls.as_ref().and_then(|t| t.ca_der.clone()).map(Arc::new);
    let _ = state.server.set(ServerSetup {
        lan,
        port,
        port_warning: port_warning.clone(),
        urls: urls.clone(),
        allow_setup,
        setup_from_lan: args.setup_from_lan,
        https: tls.is_some(),
        fingerprint: tls.as_ref().map(|t| t.fingerprint.clone()),
        ca_download: ca_der.is_some(),
        https_error,
        port_fixed: args.port_given,
        backup_dirs: args.backup_dirs.clone(),
    });
    let ctl_token = {
        use ring::rand::SecureRandom;
        let mut b = [0u8; 24];
        ring::rand::SystemRandom::new()
            .fill(&mut b)
            .map_err(|_| anyhow::anyhow!("không tạo được mã điều khiển"))?;
        b.iter().map(|x| format!("{x:02x}")).collect::<String>()
    };
    let ctl_stop = Arc::new(tokio::sync::Notify::new());
    let gate = Gate {
        hosts: Arc::from(hosts),
        allow_hosts: Arc::from(args.allow_hosts.clone()),
        allow_setup,
        lan,
        setup_from_lan: args.setup_from_lan,
        behind_proxy: args.behind_proxy,
        port,
    };
    let app = router(state.clone())
        .route("/", get(|| async { embedded(UI_WEB, "index.html") }))
        .route("/favicon.svg", {
            let root = args.root.clone();
            get(move || {
                let root = root.clone();
                async move { icon_svg(read_server_config(&root).icon_no()) }
            })
        })
        .route("/icons/{file}", get(icon_file))
        .route("/vab-ca.crt", {
            let ca = ca_der.clone();
            get(move || {
                let ca = ca.clone();
                async move {
                    match ca {
                        Some(der) => (
                            [
                                (header::CONTENT_TYPE, "application/x-x509-ca-cert"),
                                (
                                    header::CONTENT_DISPOSITION,
                                    "attachment; filename=\"vab-ca.crt\"",
                                ),
                            ],
                            der.as_ref().clone(),
                        )
                            .into_response(),
                        None => (
                            StatusCode::NOT_FOUND,
                            "Máy chủ này không dùng chứng chỉ riêng của VAB.",
                        )
                            .into_response(),
                    }
                }
            })
        })
        .route("/vab-control/stop", {
            let (ctl, token) = (ctl_stop.clone(), ctl_token.clone());
            post(
                move |ConnectInfo(peer): ConnectInfo<SocketAddr>,
                      headers: axum::http::HeaderMap| {
                    let (ctl, token) = (ctl.clone(), token.clone());
                    async move {
                        let sent = headers
                            .get("x-vab-control")
                            .and_then(|v| v.to_str().ok())
                            .unwrap_or("");
                        if peer.ip().is_loopback() && same_secret(sent, &token) {
                            tracing::info!("stop requested by vab --stop");
                            ctl.notify_one();
                            StatusCode::OK
                        } else {
                            StatusCode::FORBIDDEN
                        }
                    }
                },
            )
        })
        .route("/assets/{*path}", get(web_asset))
        .route(
            "/vab-web/config.json",
            get(move || async move { web_config(allow_setup) }),
        )
        .route(
            "/next",
            get(|| async { axum::response::Redirect::permanent("/") }),
        )
        .route(
            "/next/",
            get(|| async { axum::response::Redirect::permanent("/") }),
        )
        .route(
            "/next/{*path}",
            get(|| async { axum::response::Redirect::permanent("/") }),
        )
        .layer(middleware::from_fn_with_state(gate, guard));
    let url = format!("http://127.0.0.1:{port}");
    std::fs::write(args.root.join(".vab.lock"), &url).ok();
    tls::write_secret(&args.root.join(".vab.ctl"), &ctl_token).ok();
    println!(
        "VAB v{} đang chạy tại {url}/ (cổng sử dụng: {port})\nĐóng cửa sổ này hoặc bấm \"Thoát VAB\" trong chương trình để dừng (dữ liệu được sao lưu tự động).",
        env!("CARGO_PKG_VERSION")
    );
    tracing::info!("started {url}");
    if lan {
        println!(
            "Đang chia sẻ trong mạng LAN. Máy khác mở: {}",
            if urls.is_empty() {
                format!("http://<địa chỉ IP máy này>:{port}/")
            } else {
                urls.join("  ")
            }
        );
        if let Some(t) = &tls {
            println!(
                "HTTPS bật. Dấu vân tay chứng chỉ (SHA-256): {}{}",
                t.fingerprint,
                if t.ca_der.is_some() {
                    format!(
                        "\nMáy khác cài chứng chỉ gốc một lần: http://<địa chỉ IP máy này>:{port}/vab-ca.crt"
                    )
                } else {
                    String::new()
                }
            );
        }
        tracing::info!("lan sharing on port {port}, https={}", tls.is_some());
    }
    if args.open_browser {
        open_browser(&format!("{url}/"));
    }
    let by_button = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (tx, rx) = tokio::sync::oneshot::channel::<()>();
    let (st, flag, ctl) = (state.clone(), by_button.clone(), ctl_stop.clone());
    tokio::spawn(async move {
        let stop = tokio::select! {
            () = st.shutdown.notified() => Stop::Button,
            () = stop_signal() => Stop::Signal,
            () = ctl.notified() => Stop::Signal,
        };
        flag.store(
            matches!(stop, Stop::Button),
            std::sync::atomic::Ordering::SeqCst,
        );
        let _ = tx.send(());
    });
    let auto = state.clone();
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(60)).await;
            auto.auto_backup_tick(SystemTime::now()).await;
        }
    });
    if let Some(t) = tls {
        lan::serve(listener, app, t.acceptor, ca_der, rx).await;
    } else {
        let served = axum::serve(
            listener,
            app.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .with_graceful_shutdown(async {
            let _ = rx.await;
        })
        .await;
        if let Err(e) = served {
            tracing::error!("server: {e}");
        }
    }
    if !by_button.load(std::sync::atomic::Ordering::SeqCst) {
        for (code, r) in state.backup_all().await {
            match r {
                Ok(p) => tracing::info!("backup {code}: {}", p.display()),
                Err(e) => tracing::error!("backup {code} failed: {e}"),
            }
        }
    }
    state.close_all().await;
    let _ = std::fs::remove_file(args.root.join(".vab.lock"));
    let _ = std::fs::remove_file(args.root.join(".vab.ctl"));
    tracing::info!("stopped");
    Ok(())
}
