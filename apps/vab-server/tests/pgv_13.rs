use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

const PASSWORD: &str = "matkhau-123";
const NAME: &str = "vab.kiem-thu";

fn my_ip() -> IpAddr {
    let s = UdpSocket::bind(("0.0.0.0", 0)).unwrap();
    s.connect(("192.0.2.1", 9)).unwrap();
    let ip = s.local_addr().unwrap().ip();
    assert!(!ip.is_loopback(), "máy kiểm thử cần có một địa chỉ mạng");
    ip
}

fn new_root(tag: &str) -> PathBuf {
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    let d = std::env::temp_dir().join(format!("vab-pgv13-{tag}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

struct Server {
    child: Child,
    root: PathBuf,
    port: u16,
}

impl Server {
    fn start(root: &Path, args: &[&str]) -> Self {
        let _ = std::fs::remove_file(root.join(".vab.lock"));
        let log = std::fs::File::create(root.join("stdout.log")).unwrap();
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_vab"));
        cmd.args(["--root", root.to_str().unwrap(), "--no-browser"])
            .args(args);
        if !args.contains(&"--port") {
            cmd.args(["--port", "0"]);
        }
        let mut child = cmd
            .stdin(Stdio::null())
            .stdout(log.try_clone().unwrap())
            .stderr(log)
            .spawn()
            .unwrap();
        for _ in 0..400 {
            if let Some(s) = child.try_wait().unwrap() {
                panic!("vab thoát {s}: {}", output(root));
            }
            let port = std::fs::read_to_string(root.join(".vab.lock"))
                .ok()
                .and_then(|u| u.trim().rsplit_once(':')?.1.parse().ok());
            if let Some(port) = port {
                return Server {
                    child,
                    root: root.to_owned(),
                    port,
                };
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = child.kill();
        panic!("vab không lên: {}", output(root));
    }

    fn running(&mut self) -> bool {
        self.child.try_wait().unwrap().is_none()
    }

    fn send(
        &self,
        ip: IpAddr,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        body: &[u8],
    ) -> (u16, Value) {
        let mut s = TcpStream::connect(SocketAddr::new(ip, self.port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(120))).unwrap();
        let mut head = format!("{method} {path} HTTP/1.1\r\nConnection: close\r\n");
        if !headers.iter().any(|(k, _)| *k == "Host") {
            head += &format!("Host: 127.0.0.1:{}\r\n", self.port);
        }
        for (k, v) in headers {
            head += &format!("{k}: {v}\r\n");
        }
        head += &format!("Content-Length: {}\r\n\r\n", body.len());
        s.write_all(head.as_bytes()).unwrap();
        let _ = s.write_all(body);
        let mut raw = Vec::new();
        let _ = s.read_to_end(&mut raw);
        let text = String::from_utf8_lossy(&raw).into_owned();
        let status = text
            .split(' ')
            .nth(1)
            .and_then(|c| c.parse().ok())
            .unwrap_or(0);
        let body = text.split_once("\r\n\r\n").map_or("", |x| x.1);
        let json = body
            .find(['{', '['])
            .zip(body.rfind(['}', ']']))
            .and_then(|(a, b)| serde_json::from_str(body.get(a..=b)?).ok());
        (status, json.unwrap_or_else(|| Value::from(body)))
    }

    fn json(
        &self,
        ip: IpAddr,
        method: &str,
        path: &str,
        more: &[(&str, &str)],
        body: &Value,
    ) -> (u16, Value) {
        let mut h = vec![("Content-Type", "application/json")];
        h.extend_from_slice(more);
        self.send(ip, method, path, &h, body.to_string().as_bytes())
    }

    fn here(&self, method: &str, path: &str, body: &Value) -> (u16, Value) {
        self.json(LOCAL, method, path, &[], body)
    }

    fn away(&self, method: &str, path: &str, more: &[(&str, &str)], body: &Value) -> (u16, Value) {
        let mut h = vec![("Host", NAME)];
        h.extend_from_slice(more);
        self.json(my_ip(), method, path, &h, body)
    }

    fn login(&self, code: &str) -> String {
        let (s, v) = self.here(
            "POST",
            "/api/v1/auth/login",
            &json!({"data": code, "username": "admin", "password": PASSWORD}),
        );
        assert_eq!(s, 200, "{v}");
        format!("Bearer {}", v["token"].as_str().unwrap())
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

const LOCAL: IpAddr = IpAddr::V4(std::net::Ipv4Addr::LOCALHOST);

fn output(root: &Path) -> String {
    std::fs::read_to_string(root.join("stdout.log")).unwrap_or_default()
}

fn new_data(code: &str) -> Value {
    json!({
        "code": code, "company_name": format!("Công ty {code}"), "tax_code": "0101234567",
        "books_start_date": "2026-01-01", "admin_username": "admin", "admin_password": PASSWORD
    })
}

fn refused(r: (u16, Value), what: &str) {
    assert_eq!(
        (r.0, r.1["code"].as_str()),
        (403, Some("server_only")),
        "{what}: {}",
        r.1
    );
}

const SETUP: &str = "/api/v1/setup/data-files";
const SHUTDOWN: &str = "/api/v1/system/shutdown";
const DOCKER: [&str; 4] = ["--bind", "0.0.0.0", "--allow-host", NAME];

#[test]
fn sec_001_without_lan_other_machines_cannot_create_data_or_stop_the_server() {
    let mut s = Server::start(&new_root("docker"), &DOCKER);
    refused(
        s.away("POST", SETUP, &[], &new_data("la")),
        "tạo dữ liệu từ máy khác",
    );
    refused(
        s.away(
            "PUT",
            "/api/v1/start/lan",
            &[],
            &json!({"enabled": true, "https": false}),
        ),
        "đổi cấu hình từ máy khác",
    );
    let (_, info) = s.away("GET", "/api/v1/start/info", &[], &json!({}));
    assert_eq!(info["can_setup"], false, "{info}");
    let (st, v) = s.here("POST", SETUP, &new_data("cty"));
    assert_eq!(st, 200, "{v}");
    let token = s.login("cty");
    refused(
        s.away("POST", SHUTDOWN, &[("Authorization", &token)], &json!({})),
        "tắt máy chủ từ máy khác",
    );
    std::thread::sleep(Duration::from_millis(700));
    assert!(s.running());
}

#[test]
fn sec_001_setup_from_lan_opens_data_creation_but_not_shutdown() {
    let mut args = DOCKER.to_vec();
    args.push("--setup-from-lan");
    let mut s = Server::start(&new_root("setup-lan"), &args);
    let (st, v) = s.away("POST", SETUP, &[], &new_data("cty"));
    assert_eq!(st, 200, "{v}");
    let token = s.login("cty");
    refused(
        s.away("POST", SHUTDOWN, &[("Authorization", &token)], &json!({})),
        "tắt máy chủ từ máy khác",
    );
    refused(
        s.away(
            "PUT",
            "/api/v1/start/lan",
            &[],
            &json!({"enabled": true, "https": false}),
        ),
        "đổi cấu hình từ máy khác",
    );
    assert!(s.running());
}

#[test]
fn sec_001_backup_folders_can_be_declared_on_the_command_line() {
    let root = new_root("backup-dir");
    let nas = root.join("nas");
    std::fs::create_dir_all(&nas).unwrap();
    let mut args = DOCKER.to_vec();
    args.extend(["--backup-dir", nas.to_str().unwrap()]);
    let s = Server::start(&root, &args);
    let (st, v) = s.here("POST", SETUP, &new_data("cty"));
    assert_eq!(st, 200, "{v}");
    let token = s.login("cty");
    let set = |dir: &Path| {
        s.away(
            "PUT",
            "/api/v1/system/backup-config",
            &[("Authorization", &token)],
            &json!({"mode": "hours", "every_hours": 1, "daily_time": "18:00", "tz_offset_min": 420, "copy_dir": dir}),
        )
    };
    let (st, v) = set(&nas.join("cty"));
    assert_eq!(st, 200, "{v}");
    let (st, v) = set(&root.join("la"));
    assert_eq!(
        (st, v["code"].as_str()),
        (403, Some("backup_dir_not_allowed")),
        "{v}"
    );
    assert!(!root.join("la").exists());
}

#[test]
fn sec_011_a_request_relayed_by_a_proxy_is_not_from_the_server_itself() {
    let s = Server::start(&new_root("proxy"), &["--allow-host", NAME]);
    let list = "/api/v1/setup/backups";
    let (st, v) = s.here("GET", list, &json!({}));
    assert_eq!(st, 200, "{v}");
    for h in [
        ("X-Forwarded-For", "192.0.2.9"),
        ("Forwarded", "for=192.0.2.9"),
        ("Via", "1.1 proxy"),
        ("X-Real-IP", "192.0.2.9"),
        ("Host", NAME),
    ] {
        refused(s.json(LOCAL, "GET", list, &[h], &json!({})), h.0);
        refused(
            s.json(
                LOCAL,
                "PUT",
                "/api/v1/start/lan",
                &[h],
                &json!({"enabled": true, "https": false}),
            ),
            h.0,
        );
        refused(s.json(LOCAL, "POST", SETUP, &[h], &new_data("la")), h.0);
    }
    assert!(!s.root.join("server-config.json").exists());
}

#[test]
fn sec_011_behind_proxy_nobody_counts_as_the_server_itself() {
    let s = Server::start(&new_root("behind"), &["--behind-proxy"]);
    refused(
        s.here("GET", "/api/v1/setup/backups", &json!({})),
        "sao lưu",
    );
    refused(s.here("POST", SETUP, &new_data("la")), "tạo dữ liệu");
    let (_, info) = s.here("GET", "/api/v1/start/info", &json!({}));
    assert_eq!(info["on_server"], false, "{info}");
}

#[test]
fn sec_014_broken_https_serves_nobody_else() {
    let root = new_root("https");
    let lan = ["--lan", "--port", "0"];
    let first = Server::start(&root, &lan);
    TcpStream::connect(SocketAddr::new(my_ip(), first.port)).unwrap();
    let keep = new_root("https-again");
    std::fs::create_dir_all(keep.join("tls")).unwrap();
    std::fs::copy(root.join("tls/vab-ca.crt"), keep.join("tls/vab-ca.crt")).unwrap();
    std::fs::write(keep.join("tls/vab-ca.key"), "x").unwrap();
    drop(first);

    let s = Server::start(&keep, &lan);
    assert!(
        TcpStream::connect(SocketAddr::new(my_ip(), s.port)).is_err(),
        "máy khác vẫn vào được khi HTTPS hỏng"
    );
    let (st, info) = s.here("GET", "/api/v1/start/info", &json!({}));
    assert_eq!((st, &info["lan"]), (200, &json!(false)), "{info}");
    let why = info["https_error"].as_str().unwrap_or_default();
    assert!(why.contains("vab-ca.key"), "{info}");
    std::thread::sleep(Duration::from_millis(300));
    let out = output(&keep);
    assert!(out.contains("Chỉ phục vụ trên máy này"), "{out}");
    drop(s);

    let http = Server::start(&new_root("http"), &["--lan", "--no-https", "--port", "0"]);
    let host = format!("{}:{}", my_ip(), http.port);
    let (st, _) = http.send(my_ip(), "GET", "/api/v1/health", &[("Host", &host)], b"");
    assert_eq!(st, 200);
}

#[test]
fn sec_014_https_asked_for_but_not_possible_stops_the_start() {
    let root = new_root("https-only");
    let mut c = Command::new(env!("CARGO_BIN_EXE_vab"))
        .args(["--root", root.to_str().unwrap(), "--no-browser", "--https"])
        .args(["--no-lan", "--bind", "0.0.0.0"])
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut code = None;
    for _ in 0..100 {
        code = c.try_wait().unwrap();
        if code.is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = c.kill();
    let _ = c.wait();
    let mut err = String::new();
    c.stderr.take().unwrap().read_to_string(&mut err).unwrap();
    let _ = std::fs::remove_dir_all(&root);
    assert!(code.is_some_and(|s| !s.success()), "{code:?} {err}");
    assert!(err.contains("--lan"), "{err}");
}

#[test]
fn sec_021_a_page_of_another_site_cannot_write() {
    let s = Server::start(&new_root("origin"), &["--allow-host", NAME]);
    let own = format!("http://127.0.0.1:{}", s.port);
    let raw = "application/octet-stream";
    let restore = |h: &[(&str, &str)]| {
        s.send(
            LOCAL,
            "POST",
            "/api/v1/setup/restore?name=x.vab",
            h,
            b"khong phai tep",
        )
    };
    for h in [
        vec![
            ("Origin", "http://evil.example"),
            ("Content-Type", "text/plain"),
        ],
        vec![("Origin", "http://evil.example"), ("Content-Type", raw)],
        vec![("Origin", "null"), ("Content-Type", raw)],
        vec![("Origin", "http://127.0.0.1:1"), ("Content-Type", raw)],
        vec![("Sec-Fetch-Site", "cross-site"), ("Content-Type", raw)],
    ] {
        refused(restore(&h), &format!("{h:?}"));
    }
    let (st, v) = restore(&[("Content-Type", "text/plain")]);
    assert_eq!(
        (st, v["code"].as_str()),
        (400, Some("invalid_input")),
        "{v}"
    );
    let left = std::fs::read_dir(s.root.join("tmp-restore")).map_or(0, Iterator::count);
    assert_eq!(left, 0, "không để lại tệp tạm");
    for h in [
        vec![
            ("Origin", own.as_str()),
            ("Sec-Fetch-Site", "same-origin"),
            ("Content-Type", raw),
        ],
        vec![("Content-Type", raw)],
    ] {
        let (st, v) = restore(&h);
        assert!(st == 400 && v["code"] != "invalid_input", "{h:?}: {st} {v}");
    }
    let (st, v) = s.json(
        LOCAL,
        "POST",
        "/api/v1/auth/login",
        &[("Origin", &format!("https://{NAME}"))],
        &json!({"data": "khong", "username": "a", "password": "b"}),
    );
    assert_ne!((st, v["code"].as_str()), (403, Some("server_only")), "{v}");
    let (st, _) = s.send(LOCAL, "GET", "/", &[("Sec-Fetch-Site", "cross-site")], b"");
    assert_eq!(st, 200);
}

#[cfg(unix)]
fn mode(p: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(p)
        .unwrap_or_else(|e| panic!("{}: {e}", p.display()))
        .permissions()
        .mode()
        & 0o777
}

#[cfg(unix)]
#[test]
fn sec_024_files_and_folders_belong_to_the_account_that_runs_the_server() {
    use std::os::unix::fs::PermissionsExt;
    let root = new_root("umask");
    let ctl = root.join(".vab.ctl");
    std::fs::write(&ctl, "cu").unwrap();
    std::fs::set_permissions(&ctl, std::fs::Permissions::from_mode(0o644)).unwrap();
    let s = Server::start(&root, &[]);
    let (st, v) = s.here("POST", SETUP, &new_data("cty"));
    assert_eq!(st, 200, "{v}");
    let token = s.login("cty");
    let (st, v) = s.json(
        LOCAL,
        "POST",
        "/api/v1/system/backup",
        &[("Authorization", &token)],
        &json!({}),
    );
    assert_eq!(st, 200, "{v}");
    for d in ["data", "backups", "logs"] {
        assert_eq!(mode(&root.join(d)), 0o700, "{d}");
        for e in std::fs::read_dir(root.join(d)).unwrap().flatten() {
            let want = if e.path().is_dir() { 0o700 } else { 0o600 };
            assert_eq!(mode(&e.path()), want, "{}", e.path().display());
        }
    }
    for f in [".vab.ctl", ".vab.lock"] {
        assert_eq!(mode(&root.join(f)), 0o600, "{f}");
    }
}

#[cfg(unix)]
#[test]
fn sec_013_the_private_keys_are_only_for_the_server_account() {
    use std::os::unix::fs::PermissionsExt;
    let root = new_root("tls");
    let lan = ["--lan", "--port", "0"];
    let s = Server::start(&root, &lan);
    let keys = ["tls/vab-ca.key", "tls/server.key"];
    for k in keys {
        assert_eq!(mode(&root.join(k)), 0o600, "{k}");
    }
    assert_eq!(mode(&root.join("tls")), 0o700);
    let old = new_root("tls-old");
    std::fs::create_dir_all(old.join("tls")).unwrap();
    for f in ["vab-ca.crt", "vab-ca.key"] {
        std::fs::copy(root.join("tls").join(f), old.join("tls").join(f)).unwrap();
    }
    let chmod = |p: &Path, m| {
        std::fs::set_permissions(p, std::fs::Permissions::from_mode(m)).unwrap();
    };
    chmod(&old.join("tls"), 0o755);
    chmod(&old.join("tls/vab-ca.key"), 0o644);
    let before = std::fs::read(old.join("tls/vab-ca.crt")).unwrap();
    drop(s);
    let s = Server::start(&old, &lan);
    assert_eq!(mode(&old.join("tls")), 0o700);
    for k in keys {
        assert_eq!(mode(&old.join(k)), 0o600, "{k}");
    }
    assert_eq!(std::fs::read(old.join("tls/vab-ca.crt")).unwrap(), before);
    std::thread::sleep(Duration::from_millis(300));
    let out = output(&old);
    assert!(out.contains("Nên thay chứng chỉ gốc"), "{out}");
    drop(s);
}
