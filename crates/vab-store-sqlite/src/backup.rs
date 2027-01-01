use crate::{Db, codec::now};
use sqlx::sqlite::{SqliteConnectOptions, SqliteConnection, SqliteLockingMode};
use sqlx::{ConnectOptions, Connection};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use time::macros::format_description;
use time::{Date, OffsetDateTime};
use vab_app::AppError;

pub fn stamp_now() -> String {
    stamp(now())
}

fn stamp(t: OffsetDateTime) -> String {
    t.format(format_description!("[year][month][day]-[hour][minute]"))
        .unwrap_or_default()
}

fn parse_name(code: &str, file: &str) -> Option<(String, String)> {
    let rest = file
        .strip_prefix(code)?
        .strip_prefix('-')?
        .strip_suffix(".vab")?;
    let st = rest.get(..13)?;
    if st.as_bytes()[8] != b'-'
        || !st
            .bytes()
            .enumerate()
            .all(|(i, b)| i == 8 || b.is_ascii_digit())
    {
        return None;
    }
    Some((st[..8].to_owned(), rest.to_owned()))
}

pub fn backups_dir(data_dir: &Path) -> PathBuf {
    data_dir
        .parent()
        .map_or_else(|| data_dir.join("backups"), |p| p.join("backups"))
}

pub fn retention(mut stamps: Vec<String>, today: Date) -> Vec<String> {
    stamps.sort();
    stamps.reverse();
    let mut keep: Vec<String> = stamps.iter().take(10).cloned().collect();
    let mut days: std::collections::BTreeSet<String> = Default::default();
    for s in &stamps {
        let day = &s[..8];
        let age = date_of(day).map_or(i64::MAX, |d| (today - d).whole_days());
        if (0..=30).contains(&age) && days.insert(day.to_owned()) && !keep.contains(s) {
            keep.push(s.clone());
        }
    }
    keep
}

fn date_of(yyyymmdd: &str) -> Option<Date> {
    let y: i32 = yyyymmdd.get(..4)?.parse().ok()?;
    let m: u8 = yyyymmdd.get(4..6)?.parse().ok()?;
    let d: u8 = yyyymmdd.get(6..8)?.parse().ok()?;
    Date::from_calendar_date(y, time::Month::try_from(m).ok()?, d).ok()
}

const PART: &str = ".part";

struct Slot {
    part: PathBuf,
    dest: PathBuf,
}

fn claim_file(path: &Path) -> std::io::Result<()> {
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    o.open(path).map(|_| ())
}

fn claim_name(dir: &Path, stem: &str) -> Result<Slot, AppError> {
    std::fs::create_dir_all(dir).map_err(AppError::internal)?;
    let mut n = 1;
    loop {
        let name = if n == 1 {
            format!("{stem}.vab")
        } else {
            format!("{stem}-{n}.vab")
        };
        n += 1;
        let dest = dir.join(&name);
        if dest.exists() {
            continue;
        }
        let part = dir.join(format!("{name}{PART}"));
        match claim_file(&part) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(AppError::internal(e)),
        }
        if dest.exists() {
            let _ = std::fs::remove_file(&part);
            continue;
        }
        return Ok(Slot { part, dest });
    }
}

fn free_backup_name(dir: &Path, code: &str, suffix: &str) -> Result<Slot, AppError> {
    claim_name(dir, &format!("{code}-{}{suffix}", stamp(now())))
}

fn sync_file(path: &Path) -> std::io::Result<()> {
    std::fs::OpenOptions::new()
        .write(true)
        .open(path)?
        .sync_all()
}

pub(crate) fn sync_dir(dir: &Path) {
    #[cfg(unix)]
    if let Ok(d) = std::fs::File::open(dir) {
        let _ = d.sync_all();
    }
    #[cfg(not(unix))]
    let _ = dir;
}

impl Slot {
    async fn seal(self, code: &str, written: Result<(), AppError>) -> Result<PathBuf, AppError> {
        let r = match written {
            Ok(()) => check_new(&self.part, code).await,
            Err(e) => Err(e),
        };
        self.finish(r)
    }

    fn finish(self, r: Result<(), AppError>) -> Result<PathBuf, AppError> {
        let r = r.and_then(|()| {
            sync_file(&self.part)
                .and_then(|()| std::fs::rename(&self.part, &self.dest))
                .map_err(AppError::internal)
        });
        match r {
            Ok(()) => {
                if let Some(dir) = self.dest.parent() {
                    sync_dir(dir);
                }
                Ok(self.dest)
            }
            Err(e) => {
                for ext in ["", "-wal", "-shm", "-journal"] {
                    let _ = std::fs::remove_file(format!("{}{ext}", self.part.display()));
                }
                Err(e)
            }
        }
    }
}

async fn check_new(path: &Path, code: &str) -> Result<(), AppError> {
    let mut c = plain(path).await?;
    let r = async {
        let ok: String = sqlx::query_scalar("PRAGMA integrity_check")
            .fetch_one(&mut c)
            .await
            .map_err(crate::db)?;
        if ok != "ok" {
            return Err(AppError::internal(format!(
                "bản sao lưu vừa tạo không nguyên vẹn: {ok}"
            )));
        }
        sqlx::query_scalar::<_, String>("SELECT value FROM meta WHERE key = 'schema_version'")
            .fetch_one(&mut c)
            .await
            .map_err(crate::db)?;
        stamp_code(&mut c, code).await
    }
    .await;
    let _ = c.close().await;
    r
}

async fn stamp_code(c: &mut SqliteConnection, code: &str) -> Result<(), AppError> {
    sqlx::query(
        "INSERT INTO meta (key, value) VALUES ('data_code', ?1) \
         ON CONFLICT (key) DO UPDATE SET value = excluded.value WHERE value <> excluded.value",
    )
    .bind(code)
    .execute(&mut *c)
    .await
    .map_err(crate::db)?;
    Ok(())
}

pub async fn set_data_code(path: &Path, code: &str) -> Result<(), AppError> {
    let mut c = plain(path).await?;
    let r = stamp_code(&mut c, code).await;
    let _ = c.close().await;
    r
}

async fn vacuum_into(c: &mut SqliteConnection, dest: &Path) -> Result<(), AppError> {
    sqlx::query("VACUUM INTO ?1")
        .bind(dest.to_string_lossy().into_owned())
        .execute(&mut *c)
        .await
        .map(|_| ())
        .map_err(crate::db)
}

impl Db {
    pub async fn backup_into(&self, dir: &Path, code: &str) -> Result<PathBuf, AppError> {
        let slot = free_backup_name(dir, code, "")?;
        let written = match self.write_conn().await {
            Ok(mut c) => vacuum_into(&mut c, &slot.part).await,
            Err(e) => Err(e),
        };
        let dest = slot.seal(code, written).await?;
        prune(dir, code, now().date());
        Ok(dest)
    }
}

pub fn copy_backup(file: &Path, dir: &Path) -> std::io::Result<PathBuf> {
    let stem = file
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let other = |e: AppError| std::io::Error::other(e.cause.unwrap_or_default().into_string());
    let slot = claim_name(dir, &stem).map_err(other)?;
    let copied = std::fs::copy(file, &slot.part)
        .and_then(|n| {
            if n == std::fs::metadata(file)?.len() {
                Ok(())
            } else {
                Err(std::io::Error::other("chép thiếu dữ liệu"))
            }
        })
        .map_err(AppError::internal);
    slot.finish(copied).map_err(other)
}

pub const SEPARATE_NOTE: &str = "CHEP-RIENG.txt";

pub fn separate_files(root: &Path, secrets: &Path) -> Vec<(PathBuf, &'static str)> {
    [
        (
            secrets.to_owned(),
            "khóa kết nối của Trợ lý AI và tài khoản Cổng hóa đơn điện tử",
        ),
        (root.join("tls"), "chứng chỉ HTTPS khi chia sẻ trong mạng"),
        (
            root.join("server-config.json"),
            "cách chia sẻ trong mạng, cổng, thư mục chép bản sao lưu được phép",
        ),
        (root.join("backup-config.json"), "lịch sao lưu tự động"),
        (root.join("servers.json"), "các máy chủ VAB đã lưu"),
        (
            root.join("data").join("registry.json"),
            "danh sách dữ liệu và tên hiển thị",
        ),
    ]
    .into_iter()
    .filter(|(p, _)| p.exists())
    .collect()
}

pub fn write_separate_note(backups: &Path, items: &[(PathBuf, &'static str)]) {
    let mut t = String::from(
        "Mỗi tệp .vab trong thư mục này là toàn bộ sổ sách của một dữ liệu kế toán.\n\
         Khi chuyển sang máy khác, hãy tự chép thêm các tệp, thư mục dưới đây (nằm ngoài bản sao lưu):\n\n",
    );
    for (p, what) in items {
        t.push_str(&format!("- {}: {what}\n", p.display()));
    }
    t.push_str("\nThư mục khóa và chứng chỉ là bí mật: chỉ chép qua ổ đĩa của mình, không gửi qua thư điện tử.\n");
    let path = backups.join(SEPARATE_NOTE);
    if std::fs::read_to_string(&path).is_ok_and(|old| old == t) {
        return;
    }
    let _ = std::fs::write(path, t);
}

pub fn prune(dir: &Path, code: &str, today: Date) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(String, PathBuf)> = Vec::new();
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.contains("-before-") {
            continue;
        }
        if let Some((_, st)) = parse_name(code, &name) {
            files.push((st, e.path()));
        } else if name
            .strip_suffix(PART)
            .is_some_and(|n| parse_name(code, n).is_some())
            && older_than(&e, Duration::from_secs(24 * 3600))
        {
            let _ = std::fs::remove_file(e.path());
        }
    }
    let keep = retention(files.iter().map(|f| f.0.clone()).collect(), today);
    for (st, p) in files {
        if !keep.contains(&st) {
            let _ = std::fs::remove_file(p);
        }
    }
}

pub(crate) fn older_than(e: &std::fs::DirEntry, age: Duration) -> bool {
    e.metadata()
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok())
        .is_some_and(|d| d > age)
}

pub fn list_backups(dir: &Path, code: &str) -> Vec<PathBuf> {
    let mut v: Vec<(String, PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            parse_name(code, &name).map(|(_, st)| (st, e.path()))
        })
        .collect();
    v.sort();
    v.reverse();
    v.into_iter().map(|x| x.1).collect()
}

enum Held {
    Locked(SqliteConnection),
    Damaged,
}

fn sqlite_code(e: &sqlx::Error) -> Option<i64> {
    match e {
        sqlx::Error::Database(d) => d.code()?.parse::<i64>().ok().map(|c| c & 0xff),
        _ => None,
    }
}

async fn hold(file: &Path) -> Result<Held, AppError> {
    let r = async {
        let mut c = SqliteConnectOptions::new()
            .filename(file)
            .create_if_missing(false)
            .locking_mode(SqliteLockingMode::Exclusive)
            .busy_timeout(Duration::from_secs(3))
            .connect()
            .await?;
        for q in ["BEGIN EXCLUSIVE", "COMMIT"] {
            if let Err(e) = sqlx::query(q).execute(&mut c).await {
                let _ = c.close().await;
                return Err(e);
            }
        }
        Ok(c)
    }
    .await;
    match r {
        Ok(c) => Ok(Held::Locked(c)),
        Err(e) => match sqlite_code(&e) {
            Some(5 | 6) => Err(AppError::conflict(
                "data_file_in_use",
                "Dữ liệu đang được máy chủ VAB mở. Hãy tắt máy chủ rồi khôi phục lại.",
            )),
            Some(11 | 26) => Ok(Held::Damaged),
            _ => Err(crate::db(e)),
        },
    }
}

async fn save_aside(
    held: Held,
    data_file: &Path,
    backups: &Path,
    code: &str,
) -> Result<(), AppError> {
    let slot = free_backup_name(backups, code, "-before-restore")?;
    match held {
        Held::Locked(mut c) => {
            let written = vacuum_into(&mut c, &slot.part).await;
            let sealed = slot.seal(code, written).await;
            let r = match sealed {
                Ok(_) => sqlx::query_as::<_, (i64, i64, i64)>("PRAGMA wal_checkpoint(TRUNCATE)")
                    .fetch_one(&mut c)
                    .await
                    .map_err(crate::db)
                    .and_then(|(busy, _, _)| {
                        if busy == 0 {
                            Ok(())
                        } else {
                            Err(AppError::busy())
                        }
                    }),
                Err(e) => Err(e),
            };
            let _ = c.close().await;
            r
        }
        Held::Damaged => {
            let copied = std::fs::copy(data_file, &slot.part)
                .map(|_| ())
                .map_err(AppError::internal);
            let dest = slot.finish(copied)?;
            let wal = PathBuf::from(format!("{}-wal", data_file.display()));
            if wal.metadata().is_ok_and(|m| m.len() > 0) {
                std::fs::copy(&wal, format!("{}-wal", dest.display()))
                    .map_err(AppError::internal)?;
            }
            Ok(())
        }
    }
}

async fn swap_file(
    held: Option<Held>,
    ready: &Path,
    target: &Path,
    backups: &Path,
    code: &str,
) -> Result<(), AppError> {
    let mut c = plain(ready).await?;
    let r = async {
        stamp_code(&mut c, code).await?;
        sqlx::query("PRAGMA journal_mode = DELETE")
            .execute(&mut c)
            .await
            .map(|_| ())
            .map_err(crate::db)
    }
    .await;
    let _ = c.close().await;
    r?;
    if std::fs::metadata(format!("{}-wal", ready.display())).is_ok_and(|m| m.len() > 0) {
        return Err(AppError::internal("tệp phục hồi còn phần chưa ghi hết"));
    }
    sync_file(ready).map_err(AppError::internal)?;
    if let Some(held) = held {
        save_aside(held, target, backups, code).await?;
    }
    for ext in ["-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{ext}", target.display()));
    }
    std::fs::rename(ready, target).map_err(AppError::internal)?;
    if let Some(dir) = target.parent() {
        sync_dir(dir);
    }
    Ok(())
}

async fn hold_if_present(target: &Path) -> Result<Option<Held>, AppError> {
    if target.exists() {
        hold(target).await.map(Some)
    } else {
        Ok(None)
    }
}

pub async fn restore(
    data_file: &Path,
    backups: &Path,
    code: &str,
    backup: &Path,
) -> Result<crate::verify::VerifyReport, AppError> {
    if !backup.exists() {
        return Err(AppError::not_found("tệp sao lưu"));
    }
    let held = hold_if_present(data_file).await?;
    let work = data_file
        .parent()
        .unwrap_or(Path::new("."))
        .join(format!("{code}.vab.restoring"));
    let _ = std::fs::remove_dir_all(&work);
    let r = async {
        let (ready, _, _) = prepare_checked(backup, &work).await?;
        swap_file(held, &ready, data_file, backups, code).await
    }
    .await;
    let _ = std::fs::remove_dir_all(&work);
    r?;
    let d = Db::open_file(data_file).await?;
    let report = d.verify().await;
    d.close().await;
    report
}

pub struct Checked {
    pub db: Db,
    copy: Option<PathBuf>,
}

impl Drop for Checked {
    fn drop(&mut self) {
        if let Some(dir) = &self.copy {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

pub async fn open_to_check(path: &Path) -> Result<Checked, AppError> {
    let mut head = [0u8; 20];
    let read = std::fs::File::open(path).and_then(|mut f| f.read_exact(&mut head));
    if read.is_err() || !head.starts_with(b"SQLite format 3\0") || head[18] == 2 {
        let db = Db::open_read_only(path).await?;
        return Ok(Checked { db, copy: None });
    }
    let dir = std::env::temp_dir().join(format!("vab-verify-{}", uuid::Uuid::now_v7()));
    let r = open_copy(path, &dir).await;
    if r.is_err() {
        let _ = std::fs::remove_dir_all(&dir);
    }
    r.map(|db| Checked {
        db,
        copy: Some(dir),
    })
}

async fn open_copy(path: &Path, dir: &Path) -> Result<Db, AppError> {
    std::fs::create_dir_all(dir).map_err(AppError::internal)?;
    let copy = dir.join("kiem.vab");
    claim_file(&copy).map_err(AppError::internal)?;
    let mut from = std::fs::File::open(path).map_err(AppError::internal)?;
    let mut to = std::fs::OpenOptions::new()
        .write(true)
        .open(&copy)
        .map_err(AppError::internal)?;
    std::io::copy(&mut from, &mut to).map_err(AppError::internal)?;
    drop(to);
    let mut c = plain(&copy).await?;
    let r = sqlx::query("PRAGMA journal_mode = WAL")
        .execute(&mut c)
        .await;
    let _ = c.close().await;
    r.map_err(crate::db)?;
    Db::open_read_only(&copy).await
}

pub fn backup_files(dir: &Path, code: &str) -> Vec<(String, u64)> {
    list_backups(dir, code)
        .into_iter()
        .filter_map(|p| {
            let name = p.file_name()?.to_string_lossy().into_owned();
            let size = std::fs::metadata(&p).ok()?.len();
            Some((name, size))
        })
        .collect()
}

fn remove_db_files(p: &Path) {
    for ext in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{ext}", p.display()));
    }
}

pub async fn restore_copy(
    base: &Path,
    backups: &Path,
    code: &str,
    file: &str,
    new_code: &str,
    new_name: &str,
) -> Result<crate::verify::VerifyReport, AppError> {
    let bad = |m: &str| AppError::bad_request("invalid_input", m.to_owned());
    if !crate::setup::valid_code(new_code) {
        return Err(bad(
            "Mã dữ liệu mới chỉ gồm chữ, số, dấu - và _ (tối đa 40 ký tự).",
        ));
    }
    let name = new_name.trim();
    if name.is_empty() || name.chars().count() > 200 {
        return Err(bad("Tên dữ liệu mới là bắt buộc (tối đa 200 ký tự)."));
    }
    let Some(src) = list_backups(backups, code)
        .into_iter()
        .find(|p| p.file_name().is_some_and(|n| n.to_string_lossy() == file))
    else {
        return Err(AppError::not_found("tệp sao lưu"));
    };
    std::fs::create_dir_all(base).map_err(AppError::internal)?;
    let _claim = crate::setup::claim_code(base, new_code)?;
    let target = crate::setup::data_path(base, new_code);
    if target.exists()
        || crate::setup::read_registry(base)
            .iter()
            .any(|e| e.code == new_code)
    {
        return Err(AppError::conflict(
            "data_exists",
            format!("Đã có dữ liệu mã {new_code}. Chọn mã khác."),
        ));
    }
    let work = base.join(format!("{new_code}.vab.restoring"));
    let _ = std::fs::remove_dir_all(&work);
    let r = async {
        let (ready, _, report) = prepare_checked(&src, &work).await?;
        put_in_place(base, &ready, new_code, name).await?;
        Ok(report)
    }
    .await;
    let _ = std::fs::remove_dir_all(&work);
    r
}

pub async fn snapshot(src: &Path, dest: &Path) -> Result<(), AppError> {
    claim_file(dest).map_err(|e| {
        if e.kind() == std::io::ErrorKind::AlreadyExists {
            AppError::conflict("data_exists", "Tệp sao lưu đã tồn tại.")
        } else {
            AppError::internal(e)
        }
    })?;
    let r = snapshot_into(src, dest).await;
    if r.is_err() {
        remove_db_files(dest);
    }
    r
}

async fn snapshot_into(src: &Path, dest: &Path) -> Result<(), AppError> {
    let mut c = SqliteConnectOptions::new()
        .filename(src)
        .create_if_missing(false)
        .busy_timeout(Duration::from_secs(10))
        .connect()
        .await
        .map_err(crate::db)?;
    let r = vacuum_into(&mut c, dest).await;
    let _ = c.close().await;
    r
}

pub async fn backup_file(data_file: &Path, dir: &Path, code: &str) -> Result<PathBuf, AppError> {
    let slot = free_backup_name(dir, code, "")?;
    let written = snapshot_into(data_file, &slot.part).await;
    let dest = slot.seal(code, written).await?;
    prune(dir, code, now().date());
    Ok(dest)
}

pub fn latest_backup(dir: &Path, code: &str) -> Option<(PathBuf, SystemTime)> {
    list_backups(dir, code)
        .into_iter()
        .filter_map(|p| {
            let t = std::fs::metadata(&p).ok()?.modified().ok()?;
            Some((p, t))
        })
        .max_by_key(|x| x.1)
}

pub fn data_modified(data_file: &Path) -> Option<SystemTime> {
    let main = std::fs::metadata(data_file).ok()?.modified().ok()?;
    let wal = std::fs::metadata(format!("{}-wal", data_file.display()))
        .ok()
        .filter(|m| m.len() > 0)
        .and_then(|m| m.modified().ok());
    Some(wal.map_or(main, |w| w.max(main)))
}

#[derive(Debug, Clone)]
pub struct FileInfo {
    pub schema: i64,
    pub company_name: String,
    pub data_code: Option<String>,
    pub vouchers: i64,
    pub last_voucher_date: Option<String>,
}

fn not_vab(why: &str) -> AppError {
    AppError::bad_request(
        "not_vab_file",
        format!("Tệp này không phải dữ liệu VAB hợp lệ ({why})."),
    )
}

async fn plain(path: &Path) -> Result<SqliteConnection, AppError> {
    SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(false)
        .pragma("trusted_schema", "OFF")
        .connect()
        .await
        .map_err(|_| not_vab("không mở được"))
}

pub async fn inspect(path: &Path) -> Result<FileInfo, AppError> {
    let mut head = [0u8; 16];
    std::fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut head))
        .map_err(|_| not_vab("tệp rỗng hoặc quá ngắn"))?;
    if &head != b"SQLite format 3\0" {
        return Err(not_vab("không phải tệp .vab"));
    }
    let mut c = plain(path).await?;
    let r = inspect_on(&mut c).await;
    let _ = c.close().await;
    r
}

async fn inspect_on(c: &mut SqliteConnection) -> Result<FileInfo, AppError> {
    let bad = |_| not_vab("thiếu bảng của VAB");
    let objects: Vec<(String, String, Option<String>)> =
        sqlx::query_as("SELECT type, name, sql FROM sqlite_master")
            .fetch_all(&mut *c)
            .await
            .map_err(bad)?;
    if objects.iter().any(|(k, n, s)| {
        (n == "meta" && k != "table")
            || s.as_deref()
                .is_some_and(|s| s.to_ascii_uppercase().starts_with("CREATE VIRTUAL"))
    }) {
        return Err(not_vab("có đối tượng lạ"));
    }
    let schema: i64 =
        sqlx::query_scalar::<_, String>("SELECT value FROM meta WHERE key = 'schema_version'")
            .fetch_one(&mut *c)
            .await
            .map_err(bad)?
            .parse()
            .map_err(|_| not_vab("không rõ phiên bản cấu trúc"))?;
    if schema > crate::SCHEMA_VERSION {
        return Err(AppError::new(
            vab_app::ErrorKind::Conflict,
            "schema_too_new",
            "Tệp được tạo bởi phiên bản VAB mới hơn. Hãy cập nhật VAB rồi mở lại.",
        ));
    }
    let known = crate::reference_schema(schema).await?;
    for (kind, name, sql) in &objects {
        if (kind == "trigger" || kind == "view")
            && known.get(&(kind.clone(), name.clone())) != Some(sql)
        {
            return Err(not_vab("có trigger hoặc view lạ"));
        }
    }
    let ok: String = sqlx::query_scalar("PRAGMA integrity_check")
        .fetch_one(&mut *c)
        .await
        .map_err(bad)?;
    if ok != "ok" {
        return Err(not_vab("tệp bị hỏng"));
    }
    let company_name: String = sqlx::query_scalar("SELECT name FROM company_profile WHERE id = 1")
        .fetch_one(&mut *c)
        .await
        .map_err(bad)?;
    let data_code: Option<String> =
        sqlx::query_scalar("SELECT value FROM meta WHERE key = 'data_code'")
            .fetch_optional(&mut *c)
            .await
            .map_err(bad)?;
    let (vouchers, last_voucher_date): (i64, Option<String>) =
        sqlx::query_as("SELECT COUNT(*), MAX(posting_date) FROM voucher")
            .fetch_one(&mut *c)
            .await
            .map_err(bad)?;
    Ok(FileInfo {
        schema,
        company_name,
        data_code,
        vouchers,
        last_voucher_date,
    })
}

pub async fn prepare(source: &Path, work: &Path) -> Result<(PathBuf, FileInfo), AppError> {
    let (ready, info, _) = prepare_checked(source, work).await?;
    Ok((ready, info))
}

async fn prepare_checked(
    source: &Path,
    work: &Path,
) -> Result<(PathBuf, FileInfo, crate::verify::VerifyReport), AppError> {
    let info = inspect(source).await?;
    let dir = work.join("data");
    std::fs::create_dir_all(&dir).map_err(AppError::internal)?;
    let ready = dir.join("restore.vab");
    remove_db_files(&ready);
    std::fs::copy(source, &ready).map_err(AppError::internal)?;
    let d = Db::open_file(&ready).await?;
    let report = d.verify().await;
    d.close().await;
    let report = report?;
    if !report.ok() {
        return Err(AppError::conflict(
            "backup_corrupt",
            format!("Bản sao lưu không toàn vẹn: {}", report.issues.join("; ")),
        ));
    }
    let mut c = plain(&ready).await?;
    let r = sqlx::query("DELETE FROM session").execute(&mut c).await;
    let _ = c.close().await;
    r.map_err(crate::db)?;
    Ok((ready, info, report))
}

pub async fn install(base: &Path, ready: &Path, code: &str, name: &str) -> Result<(), AppError> {
    if !crate::setup::valid_code(code) {
        return Err(AppError::bad_request(
            "invalid_input",
            "Mã dữ liệu không hợp lệ.",
        ));
    }
    std::fs::create_dir_all(base).map_err(AppError::internal)?;
    let _claim = crate::setup::claim_code(base, code)?;
    put_in_place(base, ready, code, name).await
}

async fn put_in_place(base: &Path, ready: &Path, code: &str, name: &str) -> Result<(), AppError> {
    let target = crate::setup::data_path(base, code);
    let held = hold_if_present(&target).await?;
    swap_file(held, ready, &target, &backups_dir(base), code).await?;
    crate::setup::update_registry(base, |reg| match reg.iter_mut().find(|e| e.code == code) {
        Some(e) => e.name = name.to_owned(),
        None => reg.push(crate::setup::RegistryEntry {
            code: code.to_owned(),
            name: name.to_owned(),
            file: format!("{code}.vab"),
            created_at: crate::codec::t2s(now()),
        }),
    })
}

impl Db {
    pub async fn audit_note(
        &self,
        actor: &str,
        kind: &str,
        subject: &str,
        detail: &str,
    ) -> Result<(), AppError> {
        crate::in_tx!(self, |tx| {
            crate::audit::append(tx.c(), actor, kind, subject, detail)
                .await
                .map(|_| ())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    #[test]
    fn names_round_trip() {
        assert!(parse_name("acme", "acme-20261124-0830.vab").is_some());
        assert!(parse_name("acme", "acme-20261124-0830-before-restore.vab").is_some());
        assert!(parse_name("acme", "other-20261124-0830.vab").is_none());
        assert!(parse_name("acme", "acme-2026112-08300.vab").is_none());
        assert!(parse_name("acme", "acme-latest.vab").is_none());
    }

    #[test]
    fn retention_keeps_ten_newest_plus_one_per_day() {
        let mut all = Vec::new();
        for d in 1..=10 {
            for h in [0, 6, 12, 18] {
                all.push(format!("202611{d:02}-{h:02}00"));
            }
        }
        let keep = retention(all.clone(), date!(2026 - 11 - 10));
        assert!(keep.contains(&"20261110-1800".to_owned()), "newest kept");
        for d in 1..=10 {
            assert!(
                keep.iter().any(|k| k.starts_with(&format!("202611{d:02}"))),
                "day {d} has a backup"
            );
        }
        assert_eq!(keep.len(), 10 + 7);
        let old = vec!["20250101-0000".to_owned()];
        assert!(
            retention(old, date!(2026 - 11 - 10)).len() == 1,
            "10 newest rule still keeps it"
        );
        let many: Vec<String> = (1..=12).map(|d| format!("202501{d:02}-0000")).collect();
        assert_eq!(retention(many, date!(2026 - 11 - 10)).len(), 10);
    }
}
