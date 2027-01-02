use std::{env, fs, path::PathBuf};

fn embed_ui(dir: &str, table: &str, out_file: &str) {
    println!("cargo:rerun-if-changed={dir}");
    let root = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join(dir);
    let mut files: Vec<(String, PathBuf)> = Vec::new();
    fn walk(dir: &std::path::Path, base: &std::path::Path, out: &mut Vec<(String, PathBuf)>) {
        let Ok(rd) = fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, base, out);
            } else if p.extension().and_then(|x| x.to_str()) != Some("map") {
                let rel = p
                    .strip_prefix(base)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                out.push((rel, p));
            }
        }
    }
    walk(&root, &root, &mut files);
    files.sort();
    assert!(
        files.iter().any(|(p, _)| p == "index.html"),
        "{dir}/index.html is missing: build the UI first (scripts/build-web.sh)"
    );
    let mut src = format!("pub static {table}: &[(&str, &str, &[u8])] = &[\n");
    for (rel, path) in &files {
        let mime = match rel.rsplit('.').next().unwrap_or("") {
            "html" => "text/html; charset=utf-8",
            "js" => "text/javascript; charset=utf-8",
            "css" => "text/css; charset=utf-8",
            "svg" => "image/svg+xml",
            "png" => "image/png",
            "ico" => "image/x-icon",
            "woff2" => "font/woff2",
            "json" => "application/json",
            _ => "application/octet-stream",
        };
        src.push_str(&format!(
            "    ({rel:?}, {mime:?}, include_bytes!({:?})),\n",
            path.to_string_lossy().replace('\\', "/")
        ));
    }
    src.push_str("];\n");
    fs::write(
        PathBuf::from(env::var("OUT_DIR").unwrap()).join(out_file),
        src,
    )
    .unwrap();
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    embed_ui("ui-web", "UI_WEB", "ui_web.rs");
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
      VALUE "FileDescription", "VAB - accounting software for Vietnamese enterprises"
      VALUE "FileVersion", "{version}"
      VALUE "InternalName", "vab"
      VALUE "OriginalFilename", "vab.exe"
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
    let icon = PathBuf::from(get("CARGO_MANIFEST_DIR"))
        .join("icons")
        .join("vab-1.ico");
    println!("cargo:rerun-if-changed={}", icon.display());
    let rc = if icon.exists() {
        format!(
            "1 ICON \"{}\"\n{rc}",
            icon.to_string_lossy().replace('\\', "/")
        )
    } else {
        rc
    };
    let out = PathBuf::from(get("OUT_DIR")).join("vab-version.rc");
    fs::write(&out, rc).expect("write the version resource script");
    embed_resource::compile(&out, embed_resource::NONE)
        .manifest_optional()
        .expect("embed the version resource");
}
