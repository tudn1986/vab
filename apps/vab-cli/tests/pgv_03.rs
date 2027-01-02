use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use time::macros::date;
use vab_store_sqlite::{Db, create_data, data_path, read_registry};
use vab_testkit::*;

fn command(args: &[&str]) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_vab-cli"));
    c.args(args);
    c
}

fn cli(args: &[&str]) -> (i32, String) {
    let out = command(args).output().expect("run vab-cli");
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    (out.status.code().unwrap_or(-1), text)
}

async fn post(db: &Db, n: usize) {
    let l = db.login("admin", "matkhau-123").await.unwrap();
    let admin = db.authenticate(&l.token).await.unwrap().actor;
    for _ in 0..n {
        let v = voucher(
            "PKT",
            date!(2026 - 03 - 01),
            vec![line("111", "711", 1_000)],
        );
        db.save_and_post(&admin, &v, None).await.unwrap();
    }
}

async fn entries(file: &Path) -> i64 {
    let db = Db::open_file(file).await.unwrap();
    let r = db.verify().await.unwrap();
    db.close().await;
    assert!(r.ok(), "{}: {:?}", file.display(), r.issues);
    r.entries
}

struct Setup {
    root: PathBuf,
    file: PathBuf,
    copy: PathBuf,
}

async fn setup(tag: &str) -> Setup {
    let root = temp_dir(tag);
    let base = root.join("data");
    let db = create_data(&base, &create_input("cty", false))
        .await
        .unwrap();
    post(&db, 1).await;
    let copy = root.join("ban-sao.vab");
    db.backup_to(&copy).await.unwrap();
    post(&db, 2).await;
    db.close().await;
    Setup {
        file: data_path(&base, "cty"),
        root,
        copy,
    }
}

impl Setup {
    fn restore(&self) -> Command {
        command(&[
            "restore",
            "--data",
            self.file.to_str().unwrap(),
            "--from",
            self.copy.to_str().unwrap(),
        ])
    }

    fn run_restore(&self) -> (i32, String) {
        let o = self.restore().output().unwrap();
        (
            o.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr),
        )
    }

    fn safety(&self) -> Vec<PathBuf> {
        std::fs::read_dir(self.root.join("backups"))
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                let n = p.to_string_lossy();
                n.contains("before-restore") && n.ends_with(".vab")
            })
            .collect()
    }
}

#[cfg(unix)]
#[tokio::test]
async fn data_001_restore_stops_while_a_server_has_the_file_open() {
    let s = setup("cli-open").await;
    let server = Db::open_file(&s.file).await.unwrap();
    server.login("admin", "matkhau-123").await.unwrap();
    let read = || Command::new("cat").arg(&s.file).output().unwrap().stdout;
    let before = read();
    let (code, out) = s.run_restore();
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("tắt máy chủ"), "{out}");
    assert!(!before.is_empty() && read() == before, "tệp giữ nguyên");
    post(&server, 1).await;
    server.close().await;
    assert_eq!(entries(&s.file).await, 4);
}

fn answering(answer: &'static str) -> (std::net::TcpListener, String) {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    let served = l.try_clone().unwrap();
    std::thread::spawn(move || {
        while let Ok((mut c, _)) = served.accept() {
            let mut b = [0u8; 512];
            let _ = c.read(&mut b);
            let _ = write!(c, "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n{answer}");
        }
    });
    (l, url)
}

#[tokio::test]
async fn data_001_the_lock_file_counts_only_while_vab_answers() {
    let s = setup("cli-lock").await;
    let lock = s.root.join(".vab.lock");
    let (_vab, url) = answering(r#"{"status":"ok","version":"0.3.0"}"#);
    std::fs::write(&lock, &url).unwrap();
    let (code, out) = s.run_restore();
    assert_eq!(code, 1, "{out}");
    assert!(out.contains(&url), "{out}");
    assert_eq!(entries(&s.file).await, 3);
    let (_other, url) = answering("<html>may in</html>");
    for stale in [url.as_str(), "http://127.0.0.1:1", "khong ro"] {
        std::fs::write(&lock, stale).unwrap();
        let (code, out) = s.run_restore();
        assert_eq!(code, 0, "{stale}: {out}");
        assert_eq!(entries(&s.file).await, 1);
    }
}

#[tokio::test]
async fn data_001_killing_the_restore_never_leaves_a_third_state() {
    let s = setup("cli-kill").await;
    let whole = std::time::Instant::now();
    assert_eq!(s.run_restore().0, 0);
    let whole = whole.elapsed();
    let full = s
        .safety()
        .pop()
        .expect("bản an toàn của lần đầu giữ đủ ba chứng từ");
    assert_eq!(entries(&full).await, 3);
    let (mut old, mut new) = (0, 0);
    for i in 0..24u32 {
        std::fs::copy(&full, &s.file).unwrap();
        for ext in ["-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{ext}", s.file.display()));
        }
        let mut p = s
            .restore()
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        std::thread::sleep(whole * i / 22);
        let _ = p.kill();
        p.wait().unwrap();
        match entries(&s.file).await {
            3 => old += 1,
            1 => new += 1,
            n => panic!("lượt {i}: trạng thái thứ ba, {n} bút toán"),
        }
    }
    assert!(old > 0 && new > 0, "cũ {old}, mới {new}");
    for p in s.safety() {
        assert!(matches!(entries(&p).await, 1 | 3), "{}", p.display());
    }
    let (code, out) = s.run_restore();
    assert_eq!(code, 0, "{out}");
    assert_eq!(entries(&s.file).await, 1);
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn data_009_running_out_of_space_leaves_no_backup_file() {
    let s = setup("cli-full").await;
    let out = s.root.join("backups");
    let o = Command::new("bash")
        .args([
            "-c",
            r#"trap "" XFSZ; ulimit -f 1000; exec "$@""#,
            "x",
            env!("CARGO_BIN_EXE_vab-cli"),
            "backup",
            "--data",
            s.file.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(1), "{o:?}");
    let left: Vec<_> = std::fs::read_dir(&out)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name())
        .collect();
    assert!(left.is_empty(), "{left:?}");
}

#[tokio::test]
async fn ops_004_verify_does_not_change_the_file() {
    let dir = temp_dir("cli-verify");
    let old = dir.join("old.vab");
    Db::create_file_at_version(&old, 60)
        .await
        .unwrap()
        .close()
        .await;
    let before = std::fs::read(&old).unwrap();
    let (code, out) = cli(&["verify", "--data", old.to_str().unwrap()]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("60") && out.contains("nâng cấp"), "{out}");
    assert_eq!(std::fs::read(&old).unwrap(), before);
    let s = setup("cli-verify-ok").await;
    for f in [&s.file, &s.copy] {
        let before = std::fs::read(f).unwrap();
        let (code, out) = cli(&["verify", "--data", f.to_str().unwrap()]);
        assert_eq!(code, 0, "{}: {out}", f.display());
        assert!(out.contains("Sạch"), "{out}");
        assert_eq!(std::fs::read(f).unwrap(), before);
    }
}

#[tokio::test]
async fn sec_001_create_makes_data_without_the_browser() {
    let root = temp_dir("cli-create");
    let file = root.join("data").join("cty.vab");
    let base = [
        "create",
        "--data",
        file.to_str().unwrap(),
        "--name",
        "Công ty A",
        "--start",
        "2026-01-01",
        "--user",
        "admin",
    ];
    let (code, out) = cli(&base);
    assert_eq!(code, 0, "{out}");
    let temp = out
        .lines()
        .find_map(|l| l.split_once("Mật khẩu tạm của admin: "))
        .expect("in mật khẩu tạm")
        .1
        .trim()
        .to_owned();
    let db = Db::open_file(&file).await.unwrap();
    let l = db.login("admin", &temp).await.unwrap();
    assert!(l.must_change_password);
    db.close().await;
    let reg = read_registry(&root.join("data"));
    assert_eq!(
        reg.iter()
            .map(|e| (e.code.as_str(), e.name.as_str()))
            .collect::<Vec<_>>(),
        [("cty", "Công ty A")]
    );
    let (code, out) = cli(&base);
    assert_eq!(code, 1, "đã có thì từ chối: {out}");

    let second = root.join("data").join("cty-b.vab");
    let mut args = base;
    args[2] = second.to_str().unwrap();
    let mut p = command(&args)
        .arg("--password-stdin")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    p.stdin
        .take()
        .unwrap()
        .write_all("mat-khau-tu-chon-9\n".as_bytes())
        .unwrap();
    let o = p.wait_with_output().unwrap();
    assert!(o.status.success());
    assert!(!String::from_utf8_lossy(&o.stdout).contains("mat-khau-tu-chon-9"));
    let db = Db::open_file(&second).await.unwrap();
    db.login("admin", "mat-khau-tu-chon-9").await.unwrap();
    db.close().await;
    assert_eq!(cli(&["create", "--data", "x.vab"]).0, 2);
}

#[cfg(unix)]
#[tokio::test]
async fn sec_024_files_made_by_the_command_line_are_private() {
    use std::os::unix::fs::PermissionsExt;
    let root = temp_dir("cli-umask");
    let file = root.join("data").join("cty.vab");
    let f = file.to_str().unwrap();
    let (code, out) = cli(&[
        "create",
        "--data",
        f,
        "--name",
        "A",
        "--start",
        "2026-01-01",
        "--user",
        "admin",
    ]);
    assert_eq!(code, 0, "{out}");
    let (code, out) = cli(&["backup", "--data", f]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("registry.json"),
        "nhắc phần phải chép riêng: {out}"
    );
    let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    let mut seen = 0;
    for dir in ["data", "backups"] {
        let dir = root.join(dir);
        assert_eq!(mode(&dir), 0o700, "{}", dir.display());
        for e in std::fs::read_dir(&dir).unwrap().flatten() {
            assert_eq!(mode(&e.path()), 0o600, "{}", e.path().display());
            seen += 1;
        }
    }
    assert!(seen >= 3);
}
