use crate::codec::*;
use crate::{Db, audit, db};
use serde::{Deserialize, Serialize};
use sqlx::SqliteConnection;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use vab_app::input::CreateDataInput;
use vab_app::{AppError, auth};
use vab_catalog::Catalog;
use vab_domain::*;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct RegistryEntry {
    pub code: String,
    pub name: String,
    pub file: String,
    pub created_at: String,
}

pub fn data_path(base: &Path, code: &str) -> PathBuf {
    base.join(format!("{code}.vab"))
}

pub(crate) fn valid_code(code: &str) -> bool {
    !code.is_empty()
        && code.len() <= 40
        && code
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

const REGISTRY: &str = "registry.json";
const CREATING: &str = ".vab.creating-";

fn lock<T>(m: &'static Mutex<T>) -> MutexGuard<'static, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

static REGISTRY_LOCK: Mutex<Option<HashSet<PathBuf>>> = Mutex::new(None);
static CLAIMED: Mutex<Option<HashSet<PathBuf>>> = Mutex::new(None);

#[derive(Debug)]
pub(crate) struct CodeClaim(PathBuf);

impl Drop for CodeClaim {
    fn drop(&mut self) {
        if let Some(set) = lock(&CLAIMED).as_mut() {
            set.remove(&self.0);
        }
    }
}

pub(crate) fn claim_code(base: &Path, code: &str) -> Result<CodeClaim, AppError> {
    let path = data_path(base, code);
    if lock(&CLAIMED).get_or_insert_default().insert(path.clone()) {
        Ok(CodeClaim(path))
    } else {
        Err(AppError::conflict(
            "data_exists",
            format!(
                "Dữ liệu mã {code} đang được một yêu cầu khác tạo hoặc phục hồi. Chờ xong rồi tải lại danh sách."
            ),
        ))
    }
}

pub fn load_registry(base: &Path) -> Result<Vec<RegistryEntry>, AppError> {
    let bad = |why: String| {
        AppError::internal(format!(
            "không đọc được danh sách dữ liệu {REGISTRY}: {why}"
        ))
    };
    match std::fs::read_to_string(base.join(REGISTRY)) {
        Ok(s) => serde_json::from_str(&s).map_err(|e| bad(e.to_string())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(bad(e.to_string())),
    }
}

pub fn read_registry(base: &Path) -> Vec<RegistryEntry> {
    let mut seen = lock(&REGISTRY_LOCK);
    current_registry(base, seen.get_or_insert_default())
}

pub(crate) fn update_registry(
    base: &Path,
    change: impl FnOnce(&mut Vec<RegistryEntry>),
) -> Result<(), AppError> {
    let mut seen = lock(&REGISTRY_LOCK);
    let mut reg = current_registry(base, seen.get_or_insert_default());
    change(&mut reg);
    write_registry(base, &reg)
}

fn current_registry(base: &Path, seen: &mut HashSet<PathBuf>) -> Vec<RegistryEntry> {
    let first = seen.insert(base.to_owned());
    let (mut reg, damaged) = match load_registry(base) {
        Ok(r) => (r, false),
        Err(_) => (Vec::new(), true),
    };
    if !first && !damaged {
        return reg;
    }
    drop_stale_parts(base);
    let missing = files_not_listed(base, &reg);
    if !damaged && missing.is_empty() {
        return reg;
    }
    reg.extend(missing);
    if !damaged || keep_aside(&base.join(REGISTRY)).is_ok() {
        let _ = write_registry(base, &reg);
    }
    reg
}

fn keep_aside(path: &Path) -> std::io::Result<()> {
    let at = crate::backup::stamp_now();
    let mut dest = PathBuf::from(format!("{}.hong-{at}", path.display()));
    let mut n = 1;
    while dest.exists() {
        n += 1;
        dest = PathBuf::from(format!("{}.hong-{at}-{n}", path.display()));
    }
    std::fs::rename(path, dest)
}

fn dir_entries(base: &Path) -> impl Iterator<Item = std::fs::DirEntry> {
    std::fs::read_dir(base).into_iter().flatten().flatten()
}

fn drop_stale_parts(base: &Path) {
    for e in dir_entries(base) {
        if e.file_name().to_string_lossy().contains(CREATING)
            && crate::backup::older_than(&e, Duration::from_secs(600))
        {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

fn files_not_listed(base: &Path, reg: &[RegistryEntry]) -> Vec<RegistryEntry> {
    let mut out: Vec<RegistryEntry> = dir_entries(base)
        .filter_map(|e| {
            let file = e.file_name().to_string_lossy().into_owned();
            let code = file.strip_suffix(".vab")?.to_owned();
            if !valid_code(&code) || reg.iter().any(|r| r.code == code) {
                return None;
            }
            let Content::Company(name) = content_of(&e.path()) else {
                return None;
            };
            let made = e.metadata().and_then(|m| m.modified()).ok();
            Some(RegistryEntry {
                name,
                file,
                created_at: t2s(made.map_or_else(now, time::OffsetDateTime::from)),
                code,
            })
        })
        .collect();
    out.sort_by(|a, b| a.code.cmp(&b.code));
    out
}

enum Content {
    Company(String),
    Unfinished,
    Unknown,
}

fn content_of(path: &Path) -> Content {
    if std::fs::metadata(path).is_ok_and(|m| m.len() == 0) {
        return Content::Unfinished;
    }
    std::thread::scope(|s| {
        s.spawn(|| {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_or(Content::Unknown, |rt| rt.block_on(peek(path)))
        })
        .join()
        .unwrap_or(Content::Unknown)
    })
}

async fn peek(path: &Path) -> Content {
    use sqlx::{ConnectOptions, Connection};
    let Ok(mut c) = sqlx::sqlite::SqliteConnectOptions::new()
        .filename(path)
        .read_only(true)
        .busy_timeout(Duration::from_secs(1))
        .connect()
        .await
    else {
        return Content::Unknown;
    };
    let table: Result<i64, _> = sqlx::query_scalar(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'company_profile'",
    )
    .fetch_one(&mut c)
    .await;
    let r = match table {
        Ok(0) => Content::Unfinished,
        Ok(_) => match sqlx::query_scalar("SELECT name FROM company_profile WHERE id = 1")
            .fetch_optional(&mut c)
            .await
        {
            Ok(Some(name)) => Content::Company(name),
            Ok(None) => Content::Unfinished,
            Err(_) => Content::Unknown,
        },
        Err(_) => Content::Unknown,
    };
    let _ = c.close().await;
    r
}

fn write_registry(base: &Path, entries: &[RegistryEntry]) -> Result<(), AppError> {
    let s = serde_json::to_string_pretty(entries).map_err(AppError::internal)?;
    let tmp = base.join(format!("{REGISTRY}.tmp"));
    let write = || -> std::io::Result<()> {
        use std::io::Write;
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(s.as_bytes())?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, base.join(REGISTRY))
    };
    write().map_err(AppError::internal)?;
    crate::backup::sync_dir(base);
    Ok(())
}

fn publish(tmp: &Path, path: &Path) -> Result<(), AppError> {
    let taken = || AppError::conflict("data_exists", "Dữ liệu này đã tồn tại.");
    match std::fs::hard_link(tmp, path) {
        Ok(()) => {
            let _ = std::fs::remove_file(tmp);
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(taken()),
        Err(_) if path.exists() => Err(taken()),
        Err(_) => std::fs::rename(tmp, path).map_err(AppError::internal),
    }
}

pub async fn create_data(base: &Path, input: &CreateDataInput) -> Result<Db, AppError> {
    if !valid_code(&input.code) {
        return Err(AppError::bad_request(
            "invalid_input",
            "Mã dữ liệu chỉ gồm chữ, số, dấu - và _ (tối đa 40 ký tự).",
        ));
    }
    if input.company_name.trim().is_empty() {
        return Err(AppError::bad_request(
            "invalid_input",
            "Tên công ty là bắt buộc.",
        ));
    }
    if input.admin_username.trim().is_empty() {
        return Err(AppError::bad_request(
            "invalid_input",
            "Tên đăng nhập của quản trị là bắt buộc.",
        ));
    }
    if !matches!(input.vat_method.as_str(), "deduction" | "direct") {
        return Err(AppError::bad_request(
            "invalid_input",
            "Phương pháp tính thuế GTGT phải là khấu trừ (deduction) hoặc trực tiếp (direct).",
        ));
    }
    if !matches!(input.vat_period.as_str(), "month" | "quarter") {
        return Err(AppError::bad_request(
            "invalid_input",
            "Kỳ khai thuế GTGT phải là tháng (month) hoặc quý (quarter).",
        ));
    }
    if !(1..=12).contains(&input.fy_start_month) {
        return Err(AppError::bad_request(
            "invalid_input",
            "Tháng bắt đầu năm tài chính phải từ 1 đến 12.",
        ));
    }
    let catalog = Catalog::by_code(input.rule_package.trim()).map_err(|_| {
        AppError::bad_request(
            "invalid_input",
            format!("Chưa có gói quy tắc {}.", input.rule_package),
        )
    })?;
    let hash = auth::hash_password(&input.admin_password)?;
    std::fs::create_dir_all(base).map_err(AppError::internal)?;
    let _claim = claim_code(base, &input.code)?;
    let path = data_path(base, &input.code);
    if path.exists() {
        let listed = read_registry(base).iter().any(|e| e.code == input.code);
        if listed || !matches!(content_of(&path), Content::Unfinished) {
            return Err(AppError::conflict("data_exists", "Dữ liệu này đã tồn tại."));
        }
        for ext in ["-wal", "-shm", ""] {
            let f = PathBuf::from(format!("{}{ext}", path.display()));
            if f.exists() {
                keep_aside(&f).map_err(AppError::internal)?;
            }
        }
    }
    let tmp = base.join(format!("{}{CREATING}{}", input.code, uuid::Uuid::now_v7()));
    let made = async {
        let data = Db::create_file(&tmp).await?;
        let r = fill(&data, input, &catalog, &hash).await;
        data.close().await;
        r?;
        publish(&tmp, &path)
    }
    .await;
    if let Err(e) = made {
        for ext in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{ext}", tmp.display()));
        }
        return Err(e);
    }
    crate::backup::sync_dir(base);
    update_registry(base, |reg| {
        reg.retain(|e| e.code != input.code);
        reg.push(RegistryEntry {
            code: input.code.clone(),
            name: input.company_name.clone(),
            file: format!("{}.vab", input.code),
            created_at: t2s(now()),
        });
    })?;
    Db::open_file(&path).await
}

async fn fill(
    data: &Db,
    input: &CreateDataInput,
    catalog: &Catalog,
    admin_hash: &str,
) -> Result<(), AppError> {
    crate::in_tx!(data, |tx| {
        let c = tx.c();
        fill_tx(c, input, catalog, admin_hash).await
    })
}

async fn fill_tx(
    c: &mut SqliteConnection,
    input: &CreateDataInput,
    catalog: &Catalog,
    admin_hash: &str,
) -> Result<(), AppError> {
    let functional = CurrencyCode::new(&input.functional_currency)?;
    sqlx::query("INSERT INTO company_profile (id, name, tax_code, address) VALUES (1,?1,?2,?3)")
        .bind(&input.company_name)
        .bind(&input.tax_code)
        .bind(&input.address)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    sqlx::query(
        "INSERT INTO accounting_settings (id, regime, rule_package, rule_package_version, fy_start_month, books_start_date, \
         functional_currency, foreign_enabled, book_rate, rate_tolerance, vat_method, vat_period, non_cash_threshold) \
         VALUES (1,?10,?1,?2,?3,?4,?5,?6,'weighted_average','0.01',?7,?8,?9)",
    )
    .bind(&catalog.code)
    .bind(&catalog.version)
    .bind(i64::from(input.fy_start_month))
    .bind(d2s(input.books_start_date))
    .bind(functional.to_string())
    .bind(i64::from(input.foreign_enabled))
    .bind(&input.vat_method)
    .bind(&input.vat_period)
    .bind(catalog.tax_params.non_cash_threshold)
    .bind(&catalog.regime)
    .execute(&mut *c)
    .await
    .map_err(db)?;
    if catalog.regime != "TT99" {
        sqlx::query(
            "UPDATE payroll_setting SET acct_direct = '154', acct_production = '154', acct_selling = '6421', \
             acct_admin = '6422' WHERE id = 1",
        )
        .execute(&mut *c)
        .await
        .map_err(db)?;
    }

    for (k, v) in [
        ("data_code", input.code.as_str()),
        ("special.result", catalog.special.result.as_str()),
        (
            "special.retained_profit",
            catalog.special.retained_profit.as_str(),
        ),
        (
            "special.retained_prev",
            catalog.closing.retained_prev.as_str(),
        ),
        ("special.fx_gain", catalog.special.fx_gain.as_str()),
        ("special.fx_loss", catalog.special.fx_loss.as_str()),
        ("package_review_status", catalog.review_status.as_str()),
    ] {
        sqlx::query("INSERT INTO meta (key, value) VALUES (?1, ?2)")
            .bind(k)
            .bind(v)
            .execute(&mut *c)
            .await
            .map_err(db)?;
    }

    for a in catalog.build_accounts().map_err(AppError::internal)? {
        sqlx::query(
            "INSERT INTO account (id, code, name, parent_id, level, kind, nature, is_contra, object_kind, track_fx, is_system, active) \
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,1,1)",
        )
        .bind(a.id.blob())
        .bind(a.code.as_str())
        .bind(&a.name)
        .bind(a.parent.map(|p| p.blob()))
        .bind(i64::from(a.level))
        .bind(a.kind.as_str())
        .bind(a.nature.as_str())
        .bind(i64::from(a.is_contra))
        .bind(a.object_kind.map(|k| k.as_str()))
        .bind(i64::from(a.track_fx))
        .execute(&mut *c)
        .await
        .map_err(db)?;
    }
    for cur in catalog.build_currencies().map_err(AppError::internal)? {
        sqlx::query("INSERT INTO currency (code, name, minor_units, conversion, active) VALUES (?1,?2,?3,?4,1)")
            .bind(cur.code.to_string())
            .bind(&cur.name)
            .bind(i64::from(cur.minor_units))
            .bind(cur.conversion.as_char().to_string())
            .execute(&mut *c)
            .await
            .map_err(db)?;
    }
    if !catalog
        .currencies
        .iter()
        .any(|x| x.code == input.functional_currency)
    {
        return Err(AppError::bad_request(
            "invalid_input",
            "Đồng tiền hạch toán không có trong gói quy tắc.",
        ));
    }
    let mut rule_ids = std::collections::HashMap::new();
    for r in catalog.build_number_rules().map_err(AppError::internal)? {
        rule_ids.insert(r.code.clone(), r.id);
        sqlx::query("INSERT INTO number_rule (id, code, name, pattern, reset, start_value, active) VALUES (?1,?2,?3,?4,?5,?6,1)")
            .bind(r.id.blob())
            .bind(&r.code)
            .bind(&r.name)
            .bind(r.pattern.as_str())
            .bind(r.reset.as_str())
            .bind(i64::try_from(r.start_value).map_err(AppError::internal)?)
            .execute(&mut *c)
            .await
            .map_err(db)?;
    }
    for t in &catalog.voucher_types {
        let rule = rule_ids
            .get(&t.number_rule)
            .ok_or_else(|| AppError::internal("quy tắc đánh số thiếu"))?;
        sqlx::query(
            "INSERT INTO voucher_type_numbering (voucher_type, name, rule_id, function, debit_prefixes, credit_prefixes) \
             VALUES (?1,?2,?3,?4,?5,?6)",
        )
        .bind(&t.code)
        .bind(&t.name)
        .bind(rule.blob())
        .bind(&t.function)
        .bind(t.debit_prefixes.join(","))
        .bind(t.credit_prefixes.join(","))
        .execute(&mut *c)
        .await
        .map_err(db)?;
    }
    for v in &catalog.vat_rates {
        sqlx::query("INSERT INTO vat_rate (code, name, percent, valid_from, valid_to) VALUES (?1,?2,?3,?4,?5)")
            .bind(&v.code)
            .bind(&v.name)
            .bind(v.percent.to_string())
            .bind(d2s(v.valid_from))
            .bind(v.valid_to.map(d2s))
            .execute(&mut *c)
            .await
            .map_err(db)?;
    }

    let admin_role = crate::users::insert_default_roles(c).await?;
    let admin = UserId::new();
    sqlx::query(
        "INSERT INTO app_user (id, username, display_name, password_hash, is_admin, self_posting, active, must_change_password, created_at) \
         VALUES (?1,?2,?3,?4,1,1,1,0,?5)",
    )
    .bind(admin.blob())
    .bind(input.admin_username.trim())
    .bind(if input.admin_display_name.is_empty() { input.admin_username.trim() } else { &input.admin_display_name })
    .bind(admin_hash)
    .bind(t2s(now()))
    .execute(&mut *c)
    .await
    .map_err(db)?;
    sqlx::query("INSERT INTO user_role (user_id, role_id) VALUES (?1, ?2)")
        .bind(admin.blob())
        .bind(admin_role.blob())
        .execute(&mut *c)
        .await
        .map_err(db)?;

    let year = period::fiscal_year_code_for(input.books_start_date, input.fy_start_month);
    insert_year(c, year, input.fy_start_month).await?;
    audit::append(
        c,
        input.admin_username.trim(),
        "data_created",
        &input.code,
        &format!("package={}", catalog.code),
    )
    .await?;
    Ok(())
}

pub(crate) async fn insert_year(
    c: &mut SqliteConnection,
    year: i32,
    start_month: u8,
) -> Result<FiscalYearId, AppError> {
    let ranges = period::fiscal_year_ranges(year, start_month)?;
    let first = ranges
        .first()
        .ok_or_else(|| AppError::internal("năm tài chính rỗng"))?
        .0;
    let last = ranges
        .last()
        .ok_or_else(|| AppError::internal("năm tài chính rỗng"))?
        .1;
    let fy = FiscalYearId::new();
    sqlx::query(
        "INSERT INTO fiscal_year (id, code, start_date, end_date, closed) VALUES (?1,?2,?3,?4,0)",
    )
    .bind(fy.blob())
    .bind(year.to_string())
    .bind(d2s(first))
    .bind(d2s(last))
    .execute(&mut *c)
    .await
    .map_err(db)?;
    for (i, (s, e)) in ranges.iter().enumerate() {
        sqlx::query("INSERT INTO period (id, fiscal_year_id, number, start_date, end_date, locked) VALUES (?1,?2,?3,?4,?5,0)")
            .bind(PeriodId::new().blob())
            .bind(fy.blob())
            .bind(i64::try_from(i + 1).map_err(AppError::internal)?)
            .bind(d2s(*s))
            .bind(d2s(*e))
            .execute(&mut *c)
            .await
            .map_err(db)?;
    }
    Ok(fy)
}
