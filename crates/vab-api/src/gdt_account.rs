use crate::AppState;
use crate::ai_secret::write_secret;
use crate::gdt_rules::buyer_mismatch;
use ring::aead::{AES_256_GCM, Aad, LessSafeKey, NONCE_LEN, Nonce, UnboundKey};
use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::MutexGuard;
use vab_app::AppError;

pub(crate) const MAX_FAILURES: u32 = 3;

#[derive(Clone, Serialize, Deserialize)]
struct Stored {
    v: u32,
    username: String,
    company_tax_code: String,
    updated_by: String,
    updated_at: String,
    failures: u32,
    sealed: String,
}

pub(crate) struct Opened {
    pub username: String,
    pub password: String,
    id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct GdtAccountView {
    pub state: String,
    pub username: String,
    pub updated_by: String,
    pub updated_at: String,
}

fn lock(st: &AppState) -> MutexGuard<'_, ()> {
    st.gdt_account
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn path(st: &AppState, code: &str) -> PathBuf {
    st.secrets_dir.join(format!("gdt-login-{code}"))
}

fn key_path(st: &AppState) -> PathBuf {
    std::env::var_os("VAB_GDT_KEY_FILE")
        .filter(|p| !p.is_empty())
        .map_or_else(|| st.secrets_dir.join("gdt-key"), PathBuf::from)
}

fn io(e: std::io::Error) -> AppError {
    AppError::internal(format!("tệp tài khoản Cổng: {e}"))
}

fn read_opt(p: &std::path::Path) -> Result<Option<String>, AppError> {
    match std::fs::read_to_string(p) {
        Ok(s) => Ok(Some(s)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(io(e)),
    }
}

fn read_key(st: &AppState) -> Result<Option<[u8; 32]>, AppError> {
    let Some(s) = read_opt(&key_path(st))? else {
        return Ok(None);
    };
    let mut k = [0u8; 32];
    hex::decode_to_slice(s.trim(), &mut k).map_err(|_| {
        AppError::conflict(
            "gdt_key_bad",
            "Tệp khóa mã hóa tài khoản Cổng trên máy chủ không đúng dạng (64 ký tự hex). Người quản trị khôi phục đúng tệp, hoặc bỏ tệp đó rồi lưu lại tài khoản Cổng.",
        )
    })?;
    Ok(Some(k))
}

fn random<const N: usize>() -> Result<[u8; N], AppError> {
    let mut b = [0u8; N];
    SystemRandom::new()
        .fill(&mut b)
        .map_err(|_| AppError::internal("không tạo được số ngẫu nhiên"))?;
    Ok(b)
}

fn cipher(key: &[u8; 32]) -> Result<LessSafeKey, AppError> {
    UnboundKey::new(&AES_256_GCM, key)
        .map(LessSafeKey::new)
        .map_err(|_| AppError::internal("khóa mã hóa"))
}

fn aad(code: &str, username: &str, company: &str) -> Vec<u8> {
    format!("vab-gdt-login\n1\n{code}\n{username}\n{company}").into_bytes()
}

fn seal(key: &[u8; 32], aad: &[u8], password: &str) -> Result<String, AppError> {
    let nonce: [u8; NONCE_LEN] = random()?;
    let mut buf = password.as_bytes().to_vec();
    cipher(key)?
        .seal_in_place_append_tag(
            Nonce::assume_unique_for_key(nonce),
            Aad::from(aad),
            &mut buf,
        )
        .map_err(|_| AppError::internal("mã hóa mật khẩu Cổng"))?;
    Ok(format!("{}{}", hex::encode(nonce), hex::encode(buf)))
}

fn unseal(key: &[u8; 32], aad: &[u8], sealed: &str) -> Option<String> {
    let raw = hex::decode(sealed).ok()?;
    let (nonce, body) = raw.split_at_checked(NONCE_LEN)?;
    let mut body = body.to_vec();
    let plain = cipher(key)
        .ok()?
        .open_in_place(
            Nonce::try_assume_unique_for_key(nonce).ok()?,
            Aad::from(aad),
            &mut body,
        )
        .ok()?;
    String::from_utf8(plain.to_vec()).ok()
}

fn read(st: &AppState, code: &str) -> Result<Option<Option<Stored>>, AppError> {
    Ok(read_opt(&path(st, code))?.map(|s| serde_json::from_str(&s).ok()))
}

fn write(st: &AppState, code: &str, s: &Stored) -> Result<(), AppError> {
    let body = serde_json::to_vec(s).map_err(AppError::internal)?;
    write_secret(st, &path(st, code), &body).map_err(io)
}

fn inspect(
    st: &AppState,
    code: &str,
    company: &str,
) -> Result<(GdtAccountView, Option<Opened>), AppError> {
    let s = match read(st, code)? {
        None => {
            return Ok((
                GdtAccountView {
                    state: "none".into(),
                    ..Default::default()
                },
                None,
            ));
        }
        Some(None) => {
            return Ok((
                GdtAccountView {
                    state: "unreadable".into(),
                    ..Default::default()
                },
                None,
            ));
        }
        Some(Some(s)) => s,
    };
    let view = |state: &str| GdtAccountView {
        state: state.into(),
        username: s.username.clone(),
        updated_by: s.updated_by.clone(),
        updated_at: s.updated_at.clone(),
    };
    if s.company_tax_code != company.trim() {
        return Ok((view("company"), None));
    }
    let password = read_key(st)
        .ok()
        .flatten()
        .and_then(|k| unseal(&k, &aad(code, &s.username, &s.company_tax_code), &s.sealed));
    let Some(password) = password else {
        return Ok((view("unreadable"), None));
    };
    if s.failures >= MAX_FAILURES {
        return Ok((view("paused"), None));
    }
    Ok((
        view("ready"),
        Some(Opened {
            username: s.username.clone(),
            password,
            id: s.sealed.clone(),
        }),
    ))
}

pub(crate) fn view(st: &AppState, code: &str, company: &str) -> Result<GdtAccountView, AppError> {
    let _g = lock(st);
    Ok(inspect(st, code, company)?.0)
}

fn check(username: &str, password: &str, company: &str) -> Result<(), AppError> {
    let bad = |m: &str| Err(AppError::bad_request("gdt_account_fields", m.to_owned()));
    if username.is_empty() || password.is_empty() {
        return bad("Nhập đủ tên đăng nhập và mật khẩu của Cổng.");
    }
    if username.chars().count() > 100
        || password.chars().count() > 200
        || username.chars().any(char::is_control)
        || password.chars().any(char::is_control)
    {
        return bad(
            "Tên đăng nhập tối đa 100 ký tự, mật khẩu tối đa 200 ký tự, không có dấu xuống dòng.",
        );
    }
    if company.is_empty() {
        return Err(AppError::conflict(
            "gdt_account_no_company",
            "Khai mã số thuế của công ty ở Thiết lập, Thông tin doanh nghiệp trước khi lưu tài khoản Cổng.",
        ));
    }
    if buyer_mismatch(username, company) {
        return Err(AppError::conflict(
            "gdt_other_company",
            format!(
                "Tài khoản Cổng {username} khác mã số thuế của công ty ({company}): hóa đơn lấy về sẽ là của đơn vị khác, nên VAB không lưu."
            ),
        ));
    }
    Ok(())
}

pub(crate) fn save(
    st: &AppState,
    code: &str,
    company: &str,
    username: &str,
    password: &str,
    by: &str,
    at: &str,
) -> Result<GdtAccountView, AppError> {
    let (username, company) = (username.trim(), company.trim());
    check(username, password, company)?;
    let _g = lock(st);
    let key = match read_key(st)? {
        Some(k) => k,
        None => {
            let k: [u8; 32] = random()?;
            write_secret(st, &key_path(st), hex::encode(k).as_bytes()).map_err(io)?;
            k
        }
    };
    let s = Stored {
        v: 1,
        username: username.to_owned(),
        company_tax_code: company.to_owned(),
        updated_by: by.to_owned(),
        updated_at: at.to_owned(),
        failures: 0,
        sealed: seal(&key, &aad(code, username, company), password)?,
    };
    write(st, code, &s)?;
    Ok(inspect(st, code, company)?.0)
}

pub(crate) fn remove(st: &AppState, code: &str) -> Result<Option<String>, AppError> {
    let _g = lock(st);
    let old = read(st, code)?.map(|s| s.map(|s| s.username).unwrap_or_default());
    match std::fs::remove_file(path(st, code)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(io(e)),
        _ => Ok(old),
    }
}

pub(crate) fn open(st: &AppState, code: &str, company: &str) -> Result<Opened, AppError> {
    let _g = lock(st);
    let (v, opened) = inspect(st, code, company)?;
    opened.ok_or_else(|| refusal(&v.state))
}

fn refusal(state: &str) -> AppError {
    match state {
        "paused" => AppError::conflict(
            "gdt_saved_paused",
            format!(
                "Cổng đã từ chối tài khoản đã lưu {MAX_FAILURES} lần liền, nên VAB tạm ngừng dùng để tránh Cổng khóa tài khoản. Nhập lại mật khẩu ở Thiết lập, Cổng hóa đơn điện tử, hoặc đăng nhập bằng cách nhập tay."
            ),
        ),
        "company" => AppError::conflict(
            "gdt_saved_company",
            "Mã số thuế của công ty đã khác lúc lưu tài khoản Cổng. Lưu lại tài khoản ở Thiết lập, Cổng hóa đơn điện tử, hoặc đăng nhập bằng cách nhập tay.",
        ),
        "unreadable" => AppError::conflict(
            "gdt_saved_unreadable",
            "Không giải mã được tài khoản Cổng đã lưu (khóa của máy chủ đã đổi hoặc bị mất). Lưu lại tài khoản ở Thiết lập, Cổng hóa đơn điện tử, hoặc đăng nhập bằng cách nhập tay.",
        ),
        _ => AppError::conflict(
            "gdt_saved_none",
            "Chưa lưu tài khoản Cổng. Lưu ở Thiết lập, Cổng hóa đơn điện tử, hoặc đăng nhập bằng cách nhập tay.",
        ),
    }
}

pub(crate) fn record(
    st: &AppState,
    code: &str,
    used: &Opened,
    refused: bool,
) -> Result<u32, AppError> {
    let _g = lock(st);
    let Some(Some(mut s)) = read(st, code)? else {
        return Ok(0);
    };
    if s.sealed != used.id {
        return Ok(0);
    }
    let n = if refused {
        s.failures.saturating_add(1)
    } else {
        0
    };
    if n != s.failures {
        s.failures = n;
        write(st, code, &s)?;
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn state(name: &str) -> (Arc<AppState>, PathBuf) {
        let root = std::env::temp_dir().join(format!("vab-gdtacc-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("data")).unwrap();
        (
            AppState::new_with_secrets(&root.join("data"), &root.join("secrets")),
            root,
        )
    }
    const MST: &str = "0101234567";
    fn put(st: &AppState, code: &str, pw: &str) -> GdtAccountView {
        save(
            st,
            code,
            MST,
            " 0101234567 ",
            pw,
            "admin",
            "2026-12-25T10:00:00Z",
        )
        .unwrap()
    }

    #[test]
    fn the_password_round_trips_and_is_not_readable_in_any_file() {
        let (st, root) = state("round");
        assert_eq!(view(&st, "c1", MST).unwrap().state, "none");
        let v = put(&st, "c1", " mật khẩu Cổng-1 ");
        assert_eq!((v.state.as_str(), v.username.as_str()), ("ready", MST));
        let o = open(&st, "c1", MST).unwrap();
        assert_eq!(o.password, " mật khẩu Cổng-1 ", "không cắt khoảng trắng");
        for e in std::fs::read_dir(root.join("secrets")).unwrap() {
            let p = e.unwrap().path();
            let s = std::fs::read_to_string(&p).unwrap();
            assert!(
                !s.contains("Cổng-1") && !s.contains(&hex::encode("Cổng-1")),
                "{p:?}"
            );
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let m = std::fs::metadata(&p).unwrap().permissions().mode();
                assert_eq!(m & 0o777, 0o600, "{p:?}");
            }
        }
        assert_eq!(std::fs::read_dir(root.join("data")).unwrap().count(), 0);
        let a = std::fs::read_to_string(path(&st, "c1")).unwrap();
        put(&st, "c1", " mật khẩu Cổng-1 ");
        assert_ne!(
            a,
            std::fs::read_to_string(path(&st, "c1")).unwrap(),
            "nonce mới mỗi lần"
        );
        assert_eq!(remove(&st, "c1").unwrap().as_deref(), Some(MST));
        assert_eq!(remove(&st, "c1").unwrap(), None);
        assert_eq!(view(&st, "c1", MST).unwrap().state, "none");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_file_moved_edited_or_left_without_its_key_does_not_open() {
        let (st, root) = state("moved");
        put(&st, "c1", "bi-mat");
        std::fs::copy(path(&st, "c1"), path(&st, "c2")).unwrap();
        assert_eq!(
            view(&st, "c2", MST).unwrap().state,
            "unreadable",
            "sang dữ liệu khác"
        );
        let raw = std::fs::read_to_string(path(&st, "c1")).unwrap();
        std::fs::write(path(&st, "c2"), "{hỏng").unwrap();
        assert_eq!(view(&st, "c2", MST).unwrap().state, "unreadable");
        std::fs::write(
            path(&st, "c1"),
            raw.replace(
                "\"username\":\"0101234567\"",
                "\"username\":\"0101234567-ql\"",
            ),
        )
        .unwrap();
        assert_eq!(
            view(&st, "c1", MST).unwrap().state,
            "unreadable",
            "sửa tên đăng nhập"
        );
        std::fs::write(path(&st, "c1"), &raw).unwrap();
        assert_eq!(view(&st, "c1", "0309999999").unwrap().state, "company");
        assert!(open(&st, "c1", "0309999999").is_err());
        std::fs::remove_file(key_path(&st)).unwrap();
        assert_eq!(
            open(&st, "c1", MST).err().unwrap().code,
            "gdt_saved_unreadable"
        );
        assert_eq!(put(&st, "c1", "moi").state, "ready");
        std::fs::write(key_path(&st), "xyz").unwrap();
        assert_eq!(view(&st, "c1", MST).unwrap().state, "unreadable");
        let e = save(&st, "c1", MST, MST, "x", "a", "t").err().unwrap();
        assert_eq!(e.code, "gdt_key_bad");
        assert_eq!(std::fs::read_to_string(key_path(&st)).unwrap(), "xyz");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn three_refusals_in_a_row_pause_the_saved_account_until_it_is_saved_again() {
        let (st, root) = state("pause");
        put(&st, "c1", "cu");
        let o = open(&st, "c1", MST).unwrap();
        assert_eq!(record(&st, "c1", &o, true).unwrap(), 1);
        assert_eq!(record(&st, "c1", &o, true).unwrap(), 2);
        assert_eq!(
            record(&st, "c1", &o, false).unwrap(),
            0,
            "đăng nhập được thì đếm lại"
        );
        for n in 1..=MAX_FAILURES {
            assert_eq!(record(&st, "c1", &o, true).unwrap(), n);
        }
        assert_eq!(view(&st, "c1", MST).unwrap().state, "paused");
        assert_eq!(open(&st, "c1", MST).err().unwrap().code, "gdt_saved_paused");
        assert_eq!(put(&st, "c1", "moi").state, "ready");
        assert_eq!(
            record(&st, "c1", &o, true).unwrap(),
            0,
            "lần sai của mật khẩu cũ không tính"
        );
        assert_eq!(view(&st, "c1", MST).unwrap().state, "ready");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn only_an_account_of_this_company_is_saved() {
        let (st, root) = state("check");
        let e = |u: &str, p: &str, c: &str| save(&st, "c1", c, u, p, "a", "t").err().unwrap().code;
        assert_eq!(e("0309999999", "x", MST), "gdt_other_company");
        assert_eq!(e("", "x", MST), "gdt_account_fields");
        assert_eq!(e(MST, "", MST), "gdt_account_fields");
        assert_eq!(e(MST, "a\nb", MST), "gdt_account_fields");
        assert_eq!(e(MST, "x", " "), "gdt_account_no_company");
        assert!(!root.join("secrets").exists());
        let _ = std::fs::remove_dir_all(root);
    }
}
