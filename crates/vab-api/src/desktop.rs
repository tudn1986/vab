use std::path::{Path, PathBuf};

pub const ICONS: u8 = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Desktop,
    Startup,
}

fn exe() -> std::io::Result<PathBuf> {
    std::env::current_exe()
}

pub fn icon_file(n: u8) -> Option<PathBuf> {
    let p = exe()
        .ok()?
        .parent()?
        .join("icons")
        .join(format!("vab-{n}.ico"));
    p.exists().then_some(p)
}

pub fn startup_link() -> Option<PathBuf> {
    let a = std::env::var_os("APPDATA")?;
    Some(
        PathBuf::from(a)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("Startup")
            .join("VAB.lnk"),
    )
}

pub fn autostart_on() -> bool {
    cfg!(windows) && startup_link().is_some_and(|p| p.exists())
}

const SCRIPT: &str = r#"$ErrorActionPreference = 'Stop'
$dir = if ($env:VAB_LNK_PLACE -eq 'startup') { [Environment]::GetFolderPath('Startup') } else { [Environment]::GetFolderPath('Desktop') }
$p = Join-Path $dir 'VAB.lnk'
if ($env:VAB_LNK_REMOVE -eq '1') { if (Test-Path -LiteralPath $p) { Remove-Item -LiteralPath $p }; exit 0 }
$s = (New-Object -ComObject WScript.Shell).CreateShortcut($p)
$s.TargetPath = $env:VAB_LNK_EXE
$s.Arguments = $env:VAB_LNK_ARGS
$s.WorkingDirectory = $env:VAB_LNK_DIR
$s.IconLocation = $env:VAB_LNK_ICON + ',0'
if ($env:VAB_LNK_PLACE -eq 'startup') { $s.WindowStyle = 7 }
$s.Description = 'VAB'
$s.Save()
"#;

pub fn shortcut(
    place: Place,
    root: &Path,
    args: &str,
    icon: u8,
    remove: bool,
) -> Result<(), String> {
    if !cfg!(windows) {
        return Err("Lối tắt chỉ có trên Windows.".into());
    }
    let exe = exe().map_err(|e| e.to_string())?;
    let icon = icon_file(icon).unwrap_or_else(|| exe.clone());
    let mut c = std::process::Command::new("powershell.exe");
    c.args([
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-EncodedCommand",
        encoded(SCRIPT).as_str(),
    ])
    .env(
        "VAB_LNK_PLACE",
        if place == Place::Startup {
            "startup"
        } else {
            "desktop"
        },
    )
    .env("VAB_LNK_REMOVE", if remove { "1" } else { "0" })
    .env("VAB_LNK_EXE", &exe)
    .env("VAB_LNK_ARGS", args)
    .env("VAB_LNK_DIR", root)
    .env("VAB_LNK_ICON", &icon)
    .stdin(std::process::Stdio::null())
    .stdout(std::process::Stdio::null())
    .stderr(std::process::Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    let out = c
        .output()
        .map_err(|e| format!("Không chạy được PowerShell: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!(
            "Không tạo được lối tắt: {}",
            String::from_utf8_lossy(&out.stderr)
                .lines()
                .next()
                .unwrap_or("lỗi không rõ")
        ))
    }
}

fn encoded(script: &str) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut out = String::with_capacity(bytes.len() * 4 / 3 + 4);
    for c in bytes.chunks(3) {
        let n = (u32::from(c[0]) << 16)
            | (u32::from(*c.get(1).unwrap_or(&0)) << 8)
            | u32::from(*c.get(2).unwrap_or(&0));
        for (i, shift) in [18u32, 12, 6, 0].into_iter().enumerate() {
            if i <= c.len() {
                out.push(A[((n >> shift) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

pub fn background_args(root: &Path) -> String {
    format!("--background --root \"{}\"", root.display())
}

#[cfg(test)]
mod tests {
    #[test]
    fn powershell_encoding_is_base64_of_utf16le() {
        assert_eq!(super::encoded("ab"), "YQBiAA==");
        assert_eq!(super::encoded("a"), "YQA=");
        assert_eq!(super::encoded("abc"), "YQBiAGMA");
    }
}
