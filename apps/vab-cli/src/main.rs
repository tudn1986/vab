#![forbid(unsafe_code)]

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;
use vab_store_sqlite::{Db, backup, create_data};

fn usage() -> ! {
    eprintln!(
        "Cách dùng:\n  vab-cli create --data <thư mục data/mã.vab> --name <tên công ty> --start <YYYY-MM-DD> --user <quản trị> [--tax-code <mã số thuế>] [--address <địa chỉ>] [--package <gói quy tắc>] [--password-stdin]\n  vab-cli verify --data <tệp.vab>\n  vab-cli backup --data <tệp.vab> [--out <thư mục>]\n  vab-cli restore --data <tệp.vab> --from <bản sao lưu>\n  vab-cli user reset-password --data <tệp.vab> --user <tên>\n  vab-cli convert-cancelled --data <tệp.vab> --user <tên> [--apply]"
    );
    std::process::exit(2);
}

fn opt(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

fn code_of(p: &Path) -> String {
    p.file_stem()
        .map_or_else(|| "data".into(), |s| s.to_string_lossy().into_owned())
}

fn root_of(data: &Path) -> PathBuf {
    let dir = data.parent().unwrap_or(Path::new("."));
    let dir = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_owned());
    dir.parent().map_or(dir.clone(), Path::to_path_buf)
}

fn server_on(data: &Path) -> Option<String> {
    let url = std::fs::read_to_string(root_of(data).join(".vab.lock")).ok()?;
    let url = url.trim().to_owned();
    let addr = url.strip_prefix("http://")?.to_owned();
    let wait = Duration::from_secs(2);
    let mut s = std::net::TcpStream::connect_timeout(&addr.parse().ok()?, wait).ok()?;
    s.set_read_timeout(Some(wait)).ok()?;
    s.set_write_timeout(Some(wait)).ok()?;
    let ask = format!("GET /api/v1/health HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n");
    s.write_all(ask.as_bytes()).ok()?;
    let mut body = Vec::new();
    let _ = s.take(8192).read_to_end(&mut body);
    String::from_utf8_lossy(&body)
        .contains("\"status\":\"ok\"")
        .then_some(url)
}

fn remind_separate(data: &Path, backups: &Path) {
    let root = root_of(data);
    let secrets = std::env::var_os("VAB_SECRETS_DIR")
        .filter(|d| !d.is_empty())
        .map_or_else(|| root.join("secrets"), PathBuf::from);
    let items = backup::separate_files(&root, &secrets);
    if items.is_empty() {
        return;
    }
    backup::write_separate_note(backups, &items);
    println!("Bản sao lưu không gồm các tệp sau, chép riêng khi chuyển máy:");
    for (p, what) in items {
        println!("  {}: {what}", p.display());
    }
}

async fn create(args: &[String], data: &Path) -> Result<i32, String> {
    let need = |name: &str| opt(args, name).unwrap_or_else(|| usage());
    let user = need("--user");
    let mut input = serde_json::json!({
        "code": code_of(data),
        "company_name": need("--name"),
        "tax_code": opt(args, "--tax-code").unwrap_or_default(),
        "address": opt(args, "--address").unwrap_or_default(),
        "books_start_date": need("--start"),
        "admin_username": user,
        "admin_password": vab_app::auth::temp_password().map_err(|e| e.message_vi)?,
    });
    if let Some(p) = opt(args, "--package") {
        input["rule_package"] = p.into();
    }
    let given = args.iter().any(|a| a == "--password-stdin");
    if given {
        let mut line = String::new();
        std::io::stdin()
            .read_line(&mut line)
            .map_err(|e| e.to_string())?;
        input["admin_password"] = line.trim_end_matches(['\r', '\n']).into();
    }
    let input = serde_json::from_value(input)
        .map_err(|e| format!("Thông tin tạo dữ liệu chưa đúng: {e}"))?;
    let base = data.parent().filter(|p| !p.as_os_str().is_empty());
    let db = create_data(base.unwrap_or(Path::new(".")), &input)
        .await
        .map_err(|e| e.message_vi)?;
    println!("Đã tạo dữ liệu {}.", data.display());
    if !given {
        let temp = db
            .reset_password_cli(&user)
            .await
            .map_err(|e| e.message_vi)?;
        println!("Mật khẩu tạm của {user}: {temp}\nNgười dùng phải đổi mật khẩu khi đăng nhập.");
    }
    db.close().await;
    Ok(0)
}

#[tokio::main]
async fn main() {
    #[cfg(unix)]
    rustix::process::umask(rustix::fs::Mode::from_raw_mode(0o077));
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match run(&args).await {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Lỗi: {e}");
            1
        }
    };
    std::process::exit(code);
}

async fn run(args: &[String]) -> Result<i32, String> {
    let Some(cmd) = args.first() else { usage() };
    let data = opt(args, "--data").map(PathBuf::from);
    let need_data = || data.clone().unwrap_or_else(|| usage());
    match cmd.as_str() {
        "create" => create(args, &need_data()).await,
        "verify" => {
            let checked = backup::open_to_check(&need_data())
                .await
                .map_err(|e| e.message_vi)?;
            let db = &checked.db;
            let r = db.verify().await.map_err(|e| e.message_vi)?;
            db.close().await;
            for w in &r.warnings {
                println!("CẢNH BÁO: {w}");
            }
            if r.ok() {
                println!(
                    "Sạch: {} bút toán, {} sự kiện nhật ký.",
                    r.entries, r.audit_events
                );
                Ok(0)
            } else {
                for i in &r.issues {
                    println!("LỖI: {i}");
                }
                Ok(1)
            }
        }
        "backup" => {
            let path = need_data();
            let db = Db::open_file(&path).await.map_err(|e| e.message_vi)?;
            let dir = opt(args, "--out").map_or_else(
                || backup::backups_dir(path.parent().unwrap_or(Path::new("."))),
                PathBuf::from,
            );
            let f = db
                .backup_into(&dir, &code_of(&path))
                .await
                .map_err(|e| e.message_vi)?;
            db.close().await;
            println!("Đã sao lưu: {}", f.display());
            remind_separate(&path, &dir);
            Ok(0)
        }
        "restore" => {
            let path = need_data();
            let from = PathBuf::from(opt(args, "--from").unwrap_or_else(|| usage()));
            let dir = backup::backups_dir(path.parent().unwrap_or(Path::new(".")));
            if let Some(url) = server_on(&path) {
                return Err(format!(
                    "Dữ liệu đang được máy chủ VAB mở ({url}). Hãy tắt máy chủ rồi khôi phục lại."
                ));
            }
            let r = backup::restore(&path, &dir, &code_of(&path), &from)
                .await
                .map_err(|e| e.message_vi)?;
            println!(
                "Đã khôi phục từ {} ({} bút toán, kiểm tra sạch). Bản cũ được giữ trong {}.",
                from.display(),
                r.entries,
                dir.display()
            );
            Ok(0)
        }
        "user" if args.get(1).map(String::as_str) == Some("reset-password") => {
            let user = opt(args, "--user").unwrap_or_else(|| usage());
            let db = Db::open_file(&need_data())
                .await
                .map_err(|e| e.message_vi)?;
            let temp = db
                .reset_password_cli(&user)
                .await
                .map_err(|e| e.message_vi)?;
            db.close().await;
            println!(
                "Mật khẩu tạm của {user}: {temp}\nNgười dùng phải đổi mật khẩu khi đăng nhập."
            );
            Ok(0)
        }
        "convert-cancelled" => {
            let user = opt(args, "--user").unwrap_or_else(|| usage());
            let apply = args.iter().any(|a| a == "--apply");
            let db = Db::open_file(&need_data())
                .await
                .map_err(|e| e.message_vi)?;
            let actor = db.cli_actor(&user).await.map_err(|e| e.message_vi)?;
            let r = db
                .convert_cancelled(&actor, apply)
                .await
                .map_err(|e| e.message_vi)?;
            for i in &r.items {
                println!(
                    "{}\t{}\tghi {}\tđảo {}\t{}\t{}",
                    i.voucher_no, i.plan, i.posting_date, i.reversal_date, i.total, i.reason
                );
            }
            for d in &r.deltas {
                println!(
                    "Δ {}\t{}\tNợ {}\tCó {}",
                    d.month, d.account, d.debit, d.credit
                );
            }
            let verify = db.verify().await.map_err(|e| e.message_vi)?;
            db.close().await;
            println!(
                "{} chứng từ, {} bút toán đối ứng {}; kiểm tra toàn vẹn: {}",
                r.items.len(),
                r.new_entries,
                if r.applied {
                    "đã ghi"
                } else {
                    "sẽ ghi (xem trước)"
                },
                if verify.ok() {
                    "sạch".to_owned()
                } else {
                    verify.issues.join("; ")
                }
            );
            Ok(if verify.ok() { 0 } else { 1 })
        }
        _ => usage(),
    }
}
