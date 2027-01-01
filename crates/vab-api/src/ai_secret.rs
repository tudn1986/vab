use crate::{AppState, Ctx};
use std::path::{Path, PathBuf};
use vab_app::AppError;
use vab_store_sqlite::AiSetting;

pub fn secrets_dir(data_dir: &Path) -> PathBuf {
    if let Some(d) = std::env::var_os("VAB_SECRETS_DIR").filter(|d| !d.is_empty()) {
        return PathBuf::from(d);
    }
    data_dir
        .parent()
        .map_or_else(|| data_dir.join("secrets"), |p| p.join("secrets"))
}

fn key_path(st: &AppState, code: &str) -> PathBuf {
    st.secrets_dir.join(format!("ai-key-{code}"))
}

fn io(e: std::io::Error) -> AppError {
    AppError::internal(format!("tệp khóa API: {e}"))
}

pub(crate) fn read_key(st: &AppState, code: &str) -> Result<String, AppError> {
    match std::fs::read_to_string(key_path(st, code)) {
        Ok(s) => Ok(s.trim().to_owned()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(io(e)),
    }
}

pub(crate) fn write_key(st: &AppState, code: &str, key: &str) -> Result<(), AppError> {
    let path = key_path(st, code);
    let key = key.trim();
    if key.is_empty() {
        return match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(io(e)),
            _ => Ok(()),
        };
    }
    write_secret(st, &path, key.as_bytes()).map_err(io)
}

pub(crate) fn write_secret(st: &AppState, path: &Path, body: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let dir = path.parent().unwrap_or(&st.secrets_dir);
    std::fs::create_dir_all(dir)?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let tmp = dir.join(format!(".{name}.tmp"));
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        o.mode(0o600);
        if dir == st.secrets_dir {
            let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
        }
    }
    let mut f = o.open(&tmp)?;
    f.write_all(body)?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&tmp, path)
}

pub(crate) async fn setting_with_key(cx: &Ctx) -> Result<(AiSetting, String), AppError> {
    let (mut s, legacy) = cx.db.ai_setting_with_key().await?;
    let mut key = read_key(&cx.state, &cx.code)?;
    if !legacy.is_empty() {
        if key.is_empty() {
            write_key(&cx.state, &cx.code, &legacy)?;
            key = legacy;
        }
        cx.db.ai_clear_legacy_key().await?;
    }
    s.has_key = !key.is_empty();
    Ok((s, key))
}

pub(crate) async fn setting(cx: &Ctx) -> Result<AiSetting, AppError> {
    Ok(setting_with_key(cx).await?.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_file_round_trip() {
        let root = std::env::temp_dir().join(format!("vab-secret-{}", std::process::id()));
        let data = root.join("data");
        std::fs::create_dir_all(&data).unwrap();
        let st = AppState::new(&data);
        assert_eq!(read_key(&st, "c1").unwrap(), "");
        write_key(&st, "c1", " sk-test ").unwrap();
        assert_eq!(read_key(&st, "c1").unwrap(), "sk-test");
        assert!(root.join("secrets").join("ai-key-c1").exists());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let m = std::fs::metadata(root.join("secrets").join("ai-key-c1"))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(m & 0o777, 0o600);
        }
        write_key(&st, "c1", "").unwrap();
        assert_eq!(read_key(&st, "c1").unwrap(), "");
        let _ = std::fs::remove_dir_all(&root);
    }
}
