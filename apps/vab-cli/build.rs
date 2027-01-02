use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let get = |k: &str| env::var(k).unwrap_or_default();
    let num = |k: &str| get(k).parse::<u16>().unwrap_or(0);
    let (major, minor, patch) = (
        num("CARGO_PKG_VERSION_MAJOR"),
        num("CARGO_PKG_VERSION_MINOR"),
        num("CARGO_PKG_VERSION_PATCH"),
    );
    let version = get("CARGO_PKG_VERSION");
    let flags = if get("CARGO_PKG_VERSION_PRE").is_empty() {
        "0x0L"
    } else {
        "0x2L"
    };
    let rc = format!(
        r#"1 VERSIONINFO
FILEVERSION {major},{minor},{patch},0
PRODUCTVERSION {major},{minor},{patch},0
FILEFLAGSMASK 0x3fL
FILEFLAGS {flags}
FILEOS 0x40004L
FILETYPE 0x1L
FILESUBTYPE 0x0L
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "CompanyName", "VAB"
      VALUE "FileDescription", "VAB command line - verify, backup, restore, reset password"
      VALUE "FileVersion", "{version}"
      VALUE "InternalName", "vab-cli"
      VALUE "OriginalFilename", "vab-cli.exe"
      VALUE "ProductName", "VAB"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x0409, 1200
  END
END
"#
    );
    let out = PathBuf::from(get("OUT_DIR")).join("vab-cli-version.rc");
    fs::write(&out, rc).expect("write the version resource script");
    embed_resource::compile(&out, embed_resource::NONE)
        .manifest_optional()
        .expect("embed the version resource");
}
