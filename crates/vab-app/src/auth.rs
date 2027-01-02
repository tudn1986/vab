use crate::error::AppError;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::{Algorithm, Argon2, Params, Version};
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use time::{Duration, OffsetDateTime};
use vab_domain::permission::{Action, Actor, Function};

pub const MIN_PASSWORD_LEN: usize = 8;
pub const MAX_FAILED_ATTEMPTS: i64 = 5;
pub const LOCKOUT_MINUTES: i64 = 15;
pub const TRIES_PER_NAME: u32 = 10;
pub const TRIES_PER_SOURCE: u32 = 50;
pub const TRIES_OWN_PASSWORD: u32 = 5;
pub const SESSION_IDLE_HOURS: i64 = 8;
pub const SESSION_MAX_HOURS: i64 = 24;

fn argon2() -> Argon2<'static> {
    let params = Params::new(19 * 1024, 2, 1, None).expect("static argon2 params");
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
}

fn random_bytes<const N: usize>() -> Result<[u8; N], AppError> {
    let mut b = [0u8; N];
    getrandom::fill(&mut b).map_err(AppError::internal)?;
    Ok(b)
}

const COMMON_PASSWORDS: &[&str] = &[
    "12345678",
    "123456789",
    "1234567890",
    "87654321",
    "987654321",
    "12341234",
    "11223344",
    "123123123",
    "password",
    "password1",
    "password123",
    "passw0rd",
    "p@ssw0rd",
    "qwertyui",
    "qwertyuiop",
    "qwerty123",
    "1q2w3e4r",
    "1qaz2wsx",
    "abcd1234",
    "abc12345",
    "abc123456",
    "iloveyou",
    "admin123",
    "admin@123",
    "administrator",
    "matkhau1",
    "matkhau123",
    "matkhau@123",
    "ketoan123",
    "ketoan@123",
    "ketoantruong",
    "quantri123",
    "vietnam123",
    "anhyeuem",
];

fn weak(why: impl Into<String>) -> AppError {
    AppError::new(crate::ErrorKind::Invariant, "weak_password", why)
}

pub fn check_password_policy(pw: &str) -> Result<(), AppError> {
    if pw.chars().count() < MIN_PASSWORD_LEN {
        return Err(weak(format!(
            "Mật khẩu phải có ít nhất {MIN_PASSWORD_LEN} ký tự."
        )));
    }
    let low = pw.to_lowercase();
    let one_character = low
        .chars()
        .next()
        .is_some_and(|c| low.chars().all(|x| x == c));
    if one_character || COMMON_PASSWORDS.contains(&low.as_str()) {
        return Err(weak(
            "Mật khẩu này nhiều người dùng, dễ bị đoán. Chọn mật khẩu khác.",
        ));
    }
    Ok(())
}

pub fn check_password_for(username: &str, pw: &str) -> Result<(), AppError> {
    check_password_policy(pw)?;
    if pw.trim().to_lowercase() == username.trim().to_lowercase() {
        return Err(weak(
            "Mật khẩu không được trùng tên đăng nhập. Chọn mật khẩu khác.",
        ));
    }
    Ok(())
}

pub fn check_new_password(username: &str, old: &str, new: &str) -> Result<(), AppError> {
    check_password_for(username, new)?;
    if old == new {
        return Err(weak("Mật khẩu mới phải khác mật khẩu đang dùng."));
    }
    Ok(())
}

pub fn hash_password(pw: &str) -> Result<String, AppError> {
    check_password_policy(pw)?;
    let salt_bytes = random_bytes::<16>()?;
    let salt = SaltString::encode_b64(&salt_bytes).map_err(AppError::internal)?;
    argon2()
        .hash_password(pw.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(AppError::internal)
}

pub fn verify_password(pw: &str, stored: &str) -> bool {
    match PasswordHash::new(stored) {
        Ok(h) => argon2().verify_password(pw.as_bytes(), &h).is_ok(),
        Err(_) => false,
    }
}

pub fn new_token() -> Result<String, AppError> {
    Ok(hex::encode(random_bytes::<32>()?))
}

pub fn token_hash(token: &str) -> String {
    vab_domain::audit::sha256_hex(token)
}

pub fn temp_password() -> Result<String, AppError> {
    const ALPHABET: &[u8] = b"abcdefghijkmnpqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    let b = random_bytes::<12>()?;
    Ok(b.iter()
        .map(|x| ALPHABET[usize::from(*x) % ALPHABET.len()] as char)
        .collect())
}

const MAX_TRACKED: usize = 10_000;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TryKey {
    data: String,
    source: String,
    name: Option<String>,
}

impl TryKey {
    pub fn name(data: &str, source: &str, name: &str) -> TryKey {
        let name = name.trim().chars().take(64).collect::<String>();
        TryKey {
            name: Some(name.to_lowercase()),
            ..TryKey::source(data, source)
        }
    }

    pub fn source(data: &str, source: &str) -> TryKey {
        TryKey {
            data: data.to_owned(),
            source: source.to_owned(),
            name: None,
        }
    }
}

struct Tries {
    count: u32,
    until: OffsetDateTime,
}

struct Logged {
    more: u32,
    until: OffsetDateTime,
}

#[derive(Default)]
pub struct Throttle {
    tries: HashMap<TryKey, Tries>,
    logged: HashMap<TryKey, Logged>,
}

pub fn throttle() -> MutexGuard<'static, Throttle> {
    static SHARED: LazyLock<Mutex<Throttle>> = LazyLock::new(|| Mutex::new(Throttle::default()));
    SHARED.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Throttle {
    pub fn is_full(&self, key: &TryKey, limit: u32, now: OffsetDateTime) -> bool {
        let t = self.tries.get(key);
        t.is_some_and(|t| t.until > now && t.count >= limit)
    }

    pub fn admit(&mut self, key: &TryKey, limit: u32, now: OffsetDateTime) -> bool {
        if self.is_full(key, limit, now) {
            return false;
        }
        if !self.tries.contains_key(key) {
            make_room(&mut self.tries, now, |t| t.until);
        }
        let until = now + Duration::minutes(LOCKOUT_MINUTES);
        let t = self
            .tries
            .entry(key.clone())
            .or_insert(Tries { count: 0, until });
        if t.until <= now {
            *t = Tries { count: 0, until };
        }
        t.count += 1;
        true
    }

    pub fn refund(&mut self, key: &TryKey) {
        if let Some(t) = self.tries.get_mut(key) {
            t.count = t.count.saturating_sub(1);
        }
    }

    pub fn clear(&mut self, key: &TryKey) {
        self.tries.remove(key);
    }

    pub fn log_failure(&mut self, key: &TryKey, now: OffsetDateTime) -> Option<u32> {
        let until = now + Duration::minutes(1);
        if let Some(l) = self.logged.get_mut(key) {
            if l.until > now {
                l.more += 1;
                return None;
            }
            l.until = until;
            return Some(std::mem::take(&mut l.more));
        }
        make_room(&mut self.logged, now, |l| l.until);
        self.logged.insert(key.clone(), Logged { more: 0, until });
        Some(0)
    }

    pub fn take_unlogged(&mut self, data: &str, now: OffsetDateTime) -> Vec<(String, String, u32)> {
        let mut out = Vec::new();
        self.logged.retain(|k, l| {
            if k.data != data || l.until > now {
                return true;
            }
            if l.more > 0 {
                let name = k.name.clone().unwrap_or_default();
                out.push((k.source.clone(), name, l.more));
            }
            false
        });
        out
    }

    pub fn forget(&mut self, data: &str, name: &str) {
        let who = TryKey::name(data, "", name);
        self.tries
            .retain(|k, _| k.data != who.data || k.name != who.name);
    }
}

fn make_room<T>(
    map: &mut HashMap<TryKey, T>,
    now: OffsetDateTime,
    until: impl Fn(&T) -> OffsetDateTime,
) {
    if map.len() < MAX_TRACKED {
        return;
    }
    map.retain(|_, v| until(v) > now);
    if map.len() >= MAX_TRACKED {
        let oldest = map.iter().min_by_key(|(_, v)| until(v));
        if let Some(k) = oldest.map(|(k, _)| k.clone()) {
            map.remove(&k);
        }
    }
}

pub fn source_name(ip: IpAddr) -> String {
    let ip = ip.to_canonical();
    if ip.is_loopback() {
        return "127.0.0.1".into();
    }
    match ip {
        IpAddr::V6(a) if !a.is_unicast_link_local() => {
            let s = a.segments();
            format!("{:x}:{:x}:{:x}:{:x}::/64", s[0], s[1], s[2], s[3])
        }
        other => other.to_string(),
    }
}

pub const SELF_POSTING: &str = "Tự ghi sổ chứng từ mình lập";

pub fn exceeding(actor: &Actor, wanted: &HashMap<Function, Action>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for f in Function::ALL {
        let missing = wanted.get(f).copied().unwrap_or(Action::empty()) - actor.grants(*f);
        for name in missing.iter().map(|a| right_name(*f, a)) {
            if !out.contains(&name) {
                out.push(name);
            }
        }
    }
    out
}

pub fn grant_exceeds_own(missing: &[String]) -> AppError {
    exceeds(
        "Bạn không cấp được quyền mà mình không có: ",
        missing,
        "Nhờ người quản trị dữ liệu cấp.",
    )
}

pub fn account_exceeds_own(missing: &[String]) -> AppError {
    exceeds(
        "Tài khoản này có quyền mà bạn không có: ",
        missing,
        "Nhờ người quản trị dữ liệu làm việc này.",
    )
}

fn exceeds(lead: &str, missing: &[String], next: &str) -> AppError {
    let shown = missing.iter().take(3).map(String::as_str);
    let mut list = shown.collect::<Vec<_>>().join("; ");
    if missing.len() > 3 {
        list.push_str(&format!(" và {} quyền khác", missing.len() - 3));
    }
    AppError::new(
        crate::ErrorKind::Forbidden,
        "grant_exceeds_own",
        format!("{lead}{list}. {next}"),
    )
}

fn right_name(f: Function, a: Action) -> String {
    match f {
        Function::PeriodLock => "Khóa sổ – Khóa kỳ".into(),
        Function::PeriodUnlock => "Khóa sổ – Mở khóa kỳ".into(),
        _ => format!("{} – {}", function_name(f), action_names(a)),
    }
}

const ACTION_NAMES: &[(Action, &str)] = &[
    (Action::USE, "Xem"),
    (Action::CREATE, "Thêm"),
    (Action::EDIT, "Sửa"),
    (Action::DELETE, "Xóa"),
    (Action::PRINT, "In"),
    (Action::APPROVE, "Duyệt"),
    (Action::POST, "Ghi sổ"),
    (Action::UNPOST, "Bỏ ghi"),
    (Action::UNPOST_ANY, "Bỏ ghi của người khác"),
    (Action::EDIT_ANY, "Sửa, xóa của người khác"),
];

pub fn action_names(a: Action) -> String {
    let held = ACTION_NAMES.iter().filter(|(x, _)| a.contains(*x));
    held.map(|x| x.1).collect::<Vec<_>>().join("; ")
}

fn function_name(f: Function) -> &'static str {
    use Function::*;
    match f {
        Accounts => "Hệ thống tài khoản",
        Objects => "Danh mục",
        Currencies => "Loại tiền",
        NumberRules => "Đánh số chứng từ",
        CashReceipt => "Thu tiền mặt",
        CashPayment => "Chi tiền mặt",
        BankCredit => "Thu tiền gửi",
        BankDebit => "Chi tiền gửi",
        GeneralJournal => "Chứng từ nghiệp vụ khác",
        OpeningBalance => "Số dư ban đầu",
        PeriodClosing => "Kết chuyển cuối kỳ",
        PeriodLock => "Khóa kỳ",
        PeriodUnlock => "Mở khóa kỳ",
        Reports => "Báo cáo",
        FinancialStatements => "Báo cáo tài chính",
        Settings => "Thiết lập",
        Users => "Người dùng",
        Roles => "Vai trò",
        AuditLog => "Nhật ký truy cập",
        Stock => "Kho",
        Trade => "Mua hàng, bán hàng",
        Assets => "Tài sản, CCDC",
        Payroll => "Tiền lương",
        Sale => "Bán hàng",
        Purchase => "Mua hàng",
        StockCosting => "Tính giá xuất kho",
        Depreciation => "Khấu hao, phân bổ",
        Employees => "Nhân viên, người phụ thuộc",
        Attendance => "Chấm công, nghỉ dài ngày",
        PitReports => "Thuế TNCN, quyết toán",
        CashBooks => "Sổ quỹ, tiền gửi",
        DebtReports => "Công nợ, tuổi nợ",
        TaxReports => "Thuế GTGT, tệp XML tờ khai",
        TaxReturns => "Tờ khai thuế đã lập",
        FxRevaluation => "Đánh giá lại ngoại tệ",
        AiAssistant => "Trợ lý AI",
        AiSkills => "Kỹ năng trợ lý AI",
        ViewTemplates => "Mẫu hiển thị dùng chung",
        AccountOverride => "Đổi tài khoản trên chứng từ",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vab_domain::UserId;

    #[test]
    fn sec_016_common_passwords_and_the_user_name_are_refused() {
        for pw in ["12345678", "MatKhau123", "zzzzzzzzz", "ngan"] {
            let e = check_password_policy(pw).unwrap_err();
            assert_eq!((e.code, e.http_status()), ("weak_password", 422), "{pw}");
        }
        assert!(check_password_for("ketoan.lan", "KeToan.Lan").is_err());
        assert!(check_password_for("ketoan.lan", "matkhau-456").is_ok());
        assert!(check_new_password("lan", "matkhau-456", "matkhau-456").is_err());
        assert!(check_new_password("lan", "matkhau-456", "matkhau-789").is_ok());
        assert!(
            COMMON_PASSWORDS
                .iter()
                .all(|p| p.len() >= MIN_PASSWORD_LEN && *p == p.to_lowercase())
        );
    }

    #[test]
    fn sec_015_tries_are_limited_per_source_and_open_again_later() {
        let mut t = Throttle::default();
        let now = OffsetDateTime::UNIX_EPOCH + Duration::days(20_000);
        let (a, b) = (
            TryKey::name("d", "10.0.0.1", "Admin"),
            TryKey::name("d", "10.0.0.2", "admin"),
        );
        assert!((0..3).all(|_| t.admit(&a, 3, now)));
        assert!(!t.admit(&TryKey::name("d", "10.0.0.1", " admin "), 3, now));
        assert!(t.admit(&b, 3, now), "another machine is not affected");
        t.refund(&a);
        assert!(t.admit(&a, 3, now) && !t.admit(&a, 3, now));
        let later = now + Duration::minutes(LOCKOUT_MINUTES);
        assert!(t.admit(&a, 3, later), "a new window");
        t.forget("d", "ADMIN");
        assert!(t.tries.is_empty());
    }

    #[test]
    fn sec_007_failures_of_one_minute_make_one_row() {
        let mut t = Throttle::default();
        let now = OffsetDateTime::UNIX_EPOCH;
        let k = TryKey::name("d", "10.0.0.1", "admin");
        assert_eq!(t.log_failure(&k, now), Some(0));
        assert!((0..999).all(|_| t.log_failure(&k, now).is_none()));
        assert!(t.take_unlogged("d", now).is_empty(), "still counting");
        let later = now + Duration::minutes(1);
        assert_eq!(t.log_failure(&k, later), Some(999));
        assert_eq!(t.log_failure(&k, later), None);
        let end = later + Duration::minutes(1);
        assert!(t.take_unlogged("another file", end).is_empty());
        assert_eq!(
            t.take_unlogged("d", end),
            [("10.0.0.1".to_owned(), "admin".to_owned(), 1)]
        );
        assert!(t.take_unlogged("d", end).is_empty());
    }

    #[test]
    fn sec_015_the_memory_of_tries_is_bounded() {
        let mut t = Throttle::default();
        let now = OffsetDateTime::UNIX_EPOCH;
        for i in 0..MAX_TRACKED + 50 {
            t.admit(&TryKey::source("d", &i.to_string()), 3, now);
        }
        assert_eq!(t.tries.len(), MAX_TRACKED);
    }

    #[test]
    fn sec_015_a_machine_is_named_by_its_address() {
        let name = |s: &str| source_name(s.parse().unwrap());
        assert_eq!(name("::1"), "127.0.0.1");
        assert_eq!(name("::ffff:192.168.1.5"), "192.168.1.5");
        assert_eq!(name("2001:db8:1:2::7"), name("2001:db8:1:2:9::8"));
        assert_ne!(name("fe80::1"), name("fe80::2"));
    }

    #[test]
    fn sec_003_only_missing_rights_are_named() {
        let mine = HashMap::from([(Function::Reports, Action::USE | Action::PRINT)]);
        let me = Actor::new(UserId::new(), "u", false, false, mine.clone());
        assert!(exceeding(&me, &mine).is_empty());
        let more = HashMap::from([
            (Function::Reports, Action::USE | Action::CREATE),
            (Function::PeriodUnlock, Action::USE | Action::CREATE),
        ]);
        let missing = exceeding(&me, &more);
        assert_eq!(missing, ["Khóa sổ – Mở khóa kỳ", "Báo cáo – Thêm"]);
        let e = grant_exceeds_own(&missing[..1]);
        assert_eq!((e.code, e.http_status()), ("grant_exceeds_own", 403));
        assert!(
            e.message_vi
                .starts_with("Bạn không cấp được quyền mà mình không có: Khóa sổ – Mở khóa kỳ.")
        );
        let admin = Actor::new(UserId::new(), "a", true, true, HashMap::new());
        assert!(exceeding(&admin, &more).is_empty());
    }

    #[test]
    fn hashes_differ_and_verify() {
        let a = hash_password("matkhau-123").unwrap();
        let b = hash_password("matkhau-123").unwrap();
        assert_ne!(a, b, "salted");
        assert!(a.starts_with("$argon2id$"));
        assert!(a.contains("m=19456,t=2,p=1"));
        assert!(verify_password("matkhau-123", &a));
        assert!(!verify_password("matkhau-124", &a));
        assert!(!verify_password("x", "not-a-hash"));
    }

    #[test]
    fn verify_takes_under_a_second() {
        let h = hash_password("matkhau-123").unwrap();
        let t = std::time::Instant::now();
        assert!(verify_password("matkhau-123", &h));
        assert!(t.elapsed().as_secs_f64() < 1.0, "took {:?}", t.elapsed());
    }

    #[test]
    fn policy_and_tokens() {
        assert!(hash_password("short").is_err());
        let t1 = new_token().unwrap();
        let t2 = new_token().unwrap();
        assert_eq!(t1.len(), 64);
        assert_ne!(t1, t2);
        assert_ne!(token_hash(&t1), t1);
        assert_eq!(token_hash(&t1), token_hash(&t1));
        assert_eq!(temp_password().unwrap().len(), 12);
    }
}
